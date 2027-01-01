//! Flat windings turn by turn: each turn is a ring, or a loop with straight sides, and its copper is cut into
//! threads over width and thickness. That takes milliseconds where [`crate::Coil`] takes a second, and knows
//! thick copper and layers above each other. What is drawn on a board and is no winding goes through that one.

use crate::coil::{FIELD, GAUSS, RESISTANCE, Strip, parallel, seen_from, solve_many};
use ecad_sim::Complex;
use rayon::prelude::*;
use std::f64::consts::PI;

/// The line in the middle of a turn, in millimetres.
#[derive(Clone, PartialEq, Debug)]
pub enum Outline {
    Ring(f64),
    /// Around the middle, against the clock. The corners are not rounded.
    Sides(Vec<[f64; 2]>),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Turn {
    pub outline: Outline,
    pub height: f64,
    pub width: f64,
    pub thickness: f64,
    /// Less than one for a turn that does not go all the way around.
    pub part: f64,
}

/// A flat piece of ferrite as large as one likes, under or over everything.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ferrite {
    /// The face that looks at the turns.
    pub height: f64,
    pub thickness: f64,
    pub permeability: f64,
}

#[derive(Clone, Default, Debug)]
pub struct Turns {
    pub turns: Vec<Turn>,
    pub sheet: Option<Ferrite>,
    /// Against that of copper at 20 °C, for each turn. Empty for copper.
    pub resistance: Vec<f64>,
    /// A few percent off in the losses at high frequencies, but many times faster.
    pub quick: bool,
}

/// More threads than this take too long.
const MOST: usize = 1400;
/// Of copper, for each degree.
pub const WARMER: f64 = 0.003_93;

#[derive(Clone)]
struct Thread {
    turn: usize,
    /// From the line in the middle, outwards and upwards.
    aside: f64,
    height: f64,
    size: [f64; 2],
    length: f64,
}

fn elliptic(k2: f64) -> [f64; 2] {
    let (mut a, mut b, mut sum, mut two) = (1.0, (1.0 - k2).sqrt(), 0.5 * k2, 0.5);
    while (a - b).abs() > 1e-15 * a {
        let c = 0.5 * (a - b);
        (a, b) = (0.5 * (a + b), (a * b).sqrt());
        two *= 2.0;
        sum += two * c * c;
    }
    let whole = PI / (2.0 * a);
    [whole, whole * (1.0 - sum)]
}

/// Two rings around one line, in henries.
fn rings(a: f64, b: f64, up: f64) -> f64 {
    let k2 = 4.0 * a * b / ((a + b).powi(2) + up * up);
    let k = k2.sqrt();
    let [whole, second] = elliptic(k2);
    4.0 * PI * FIELD * (a * b).sqrt() * ((2.0 / k - k) * whole - 2.0 / k * second)
}

impl Outline {
    pub fn length(&self) -> f64 {
        match self {
            Outline::Ring(r) => 2.0 * PI * r,
            Outline::Sides(p) => p.iter().zip(p.iter().cycle().skip(1)).map(|(a, b)| (b[0] - a[0]).hypot(b[1] - a[1])).sum(),
        }
    }

    /// The same so far outside.
    pub fn grown(&self, by: f64) -> Outline {
        match self {
            Outline::Ring(r) => Outline::Ring(r + by),
            Outline::Sides(p) => {
                let n = p.len();
                let out = |i: usize| {
                    let (a, b) = (p[i % n], p[(i + 1) % n]);
                    let long = (b[0] - a[0]).hypot(b[1] - a[1]);
                    [(b[1] - a[1]) / long, (a[0] - b[0]) / long]
                };
                let corner = |i: usize| {
                    let (x, y) = (out(i + n - 1), out(i));
                    let k = by / (1.0 + x[0] * y[0] + x[1] * y[1]);
                    [0, 1].map(|d| p[i][d] + k * (x[d] + y[d]))
                };
                Outline::Sides((0..n).map(corner).collect())
            }
        }
    }

    fn strips(&self, height: f64) -> Vec<Strip> {
        let Outline::Sides(p) = self else { return vec![] };
        let side = |(a, b): (&[f64; 2], &[f64; 2])| {
            let length = (b[0] - a[0]).hypot(b[1] - a[1]);
            let along = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
            Strip { from: [a[0], a[1], height], along, length, width: 0.0 }
        };
        p.iter().zip(p.iter().cycle().skip(1)).map(side).collect()
    }

    /// How many of its sides have to be looked at, as the others are the same.
    fn different(&self) -> usize {
        let Outline::Sides(p) = self else { return 0 };
        let n = p.len();
        let long = |i: usize| (p[(i + 1) % n][0] - p[i][0]).hypot(p[(i + 1) % n][1] - p[i][1]);
        let far = |i: usize| p[i % n][0].hypot(p[i % n][1]);
        let same = |s: &usize| {
            n % s == 0 && (0..n).all(|i| (long(i) - long((i + s) % n)).abs() < 1e-9 && (far(i) - far(i + s)).abs() < 1e-9)
        };
        (1..=n).find(same).unwrap_or(n)
    }

    /// How long a track this wide is for a steady current, which cuts the corners.
    pub fn copper(&self, width: f64) -> f64 {
        self.length() - self.cut() * width
    }

    /// What corners take away from the length of the line in the middle, in widths: the current cuts them.
    fn cut(&self) -> f64 {
        let Outline::Sides(p) = self else { return 0.0 };
        let n = p.len();
        let way = |i: usize| [p[(i + 1) % n][0] - p[i % n][0], p[(i + 1) % n][1] - p[i % n][1]];
        (0..n)
            .map(|i| {
                let (a, b) = (way(i), way(i + 1));
                let bend = (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]).abs();
                0.441 * (bend / (0.5 * PI)).powi(3)
            })
            .sum()
    }
}

/// Two turns in the sense of lines, in henries.
fn lines(a: &Outline, b: &Outline, up: f64) -> f64 {
    match (a, b) {
        (Outline::Ring(a), Outline::Ring(b)) => rings(*a, *b, up),
        (Outline::Ring(r), sides @ Outline::Sides(_)) | (sides @ Outline::Sides(_), Outline::Ring(r)) => {
            // A ring as one with many sides.
            let n = 48;
            let wide = r * (2.0 * PI / f64::from(n) / (2.0 * PI / f64::from(n)).sin()).sqrt();
            let ring = (0..n).map(|i| 2.0 * PI * f64::from(i) / f64::from(n)).map(|v| [wide * v.cos(), wide * v.sin()]);
            lines(&Outline::Sides(ring.collect()), sides, up)
        }
        _ => {
            let (x, y) = (a.strips(0.0), b.strips(up));
            let n = a.different().max(b.different());
            let n = if x.len() == y.len() { n } else { x.len() };
            let sum: f64 = x[..n].iter().map(|x| y.iter().map(|y| between(x, y)).sum::<f64>()).sum();
            sum * x.len() as f64 / n as f64
        }
    }
}

fn between(a: &Strip, b: &Strip) -> f64 {
    let cos = a.along[0] * b.along[0] + a.along[1] * b.along[1];
    if cos.abs() < 1e-9 {
        return 0.0;
    }
    if cos.abs() > 1.0 - 1e-9 {
        let way = [b.from[0] - a.from[0], b.from[1] - a.from[1]];
        let ahead = way[0] * a.along[0] + way[1] * a.along[1];
        let aside = way[0] * a.along[1] - way[1] * a.along[0];
        let ahead = if cos > 0.0 { ahead } else { ahead - b.length };
        let apart = aside.hypot(b.from[2] - a.from[2]).max(1e-9);
        return FIELD * cos.signum() * parallel(a.length, b.length, ahead, apart);
    }
    let cuts = [0.0, 0.1, 0.5, 0.9, 1.0];
    let parts = cuts.windows(2).flat_map(|c| GAUSS.map(|[x, w]| [c[0] + x * (c[1] - c[0]), w * (c[1] - c[0])]));
    FIELD * cos * b.length * parts.map(|[x, w]| w * seen_from(a, b.at(x * b.length))).sum::<f64>()
}

/// The logarithm of the mean distance of all points of two small rectangles.
fn mean_log(far: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let mut sum = 0.0;
    for [x, u] in GAUSS {
        for [y, v] in GAUSS {
            let side = far[0] + (x - 0.5) * a[0] - (y - 0.5) * b[0];
            for [z, s] in GAUSS {
                for [w, t] in GAUSS {
                    let up = far[1] + (z - 0.5) * a[1] - (w - 0.5) * b[1];
                    sum += u * v * s * t * 0.5 * (side * side + up * up).ln();
                }
            }
        }
    }
    sum
}

fn threads_of(a: &Thread, b: &Thread, turns: &[Turn]) -> f64 {
    let (x, y) = (&turns[a.turn].outline.grown(a.aside), &turns[b.turn].outline.grown(b.aside));
    let up = b.height - a.height;
    // How far apart they are where they are closest: a side, or a point of a ring.
    let radius = |o: &Outline| match o {
        Outline::Ring(r) => *r,
        Outline::Sides(p) => {
            let (a, b) = (p[0], p[1]);
            (a[0] * b[1] - a[1] * b[0]).abs() / (b[0] - a[0]).hypot(b[1] - a[1])
        }
    };
    let aside = radius(y) - radius(x);
    let apart = aside.hypot(up);
    let size = a.size[0].max(a.size[1]).max(b.size[0]).max(b.size[1]);
    if apart > 3.0 * size {
        return lines(x, y, up);
    }
    let along = x.length().min(y.length());
    if apart < 1e-9 {
        // The same thread.
        let mean = 0.2235 * (a.size[0] + a.size[1]);
        return lines(x, y, mean);
    }
    lines(x, y, up) + 2.0 * FIELD * along * (apart.ln() - mean_log([aside, up], a.size, b.size))
}

/// How deep a current goes into copper, in millimetres.
pub fn depth(hertz: f64, resistance: f64) -> f64 {
    (RESISTANCE * resistance * 1e-3 / (PI * hertz * 4e-7 * PI)).sqrt() * 1e3
}

/// Cuts from edge to edge, finer towards both.
fn cuts(size: f64, n: usize) -> Vec<[f64; 2]> {
    let edge = |k: usize| -0.5 * size * (PI * k as f64 / n as f64).cos();
    (0..n).map(|k| [0.5 * (edge(k) + edge(k + 1)), edge(k + 1) - edge(k)]).collect()
}

impl Turns {
    fn resistance(&self, turn: usize) -> f64 {
        self.resistance.get(turn).copied().unwrap_or(1.0)
    }

    fn threads(&self, hertz: f64) -> Vec<Thread> {
        let wanted = |t: usize, size: f64, fine: f64| {
            let deep = depth(hertz.max(1.0), self.resistance(t));
            ((fine * (size / deep).sqrt() * 2.0).ceil() as usize).clamp(1, 24)
        };
        let count = |fine: f64| -> Vec<[usize; 2]> {
            let each = |(t, turn): (usize, &Turn)| [wanted(t, turn.width, fine), wanted(t, turn.thickness, 0.7 * fine)];
            self.turns.iter().enumerate().map(each).collect()
        };
        let most = if self.quick { MOST / 4 } else { MOST };
        let mut fine = if self.quick { 1.0 } else { 1.6 };
        let mut counts = count(fine);
        while counts.iter().map(|c| c[0] * c[1]).sum::<usize>() > most && fine > 0.1 {
            fine *= 0.85;
            counts = count(fine);
        }
        let mut out = Vec::new();
        for (i, (t, [wide, high])) in self.turns.iter().zip(counts).enumerate() {
            for [aside, w] in cuts(t.width, wide) {
                for [up, h] in cuts(t.thickness, high) {
                    let length = t.outline.grown(aside).length() - t.outline.cut() * t.width;
                    out.push(Thread { turn: i, aside, height: t.height + up, size: [w, h], length });
                }
            }
        }
        out
    }

    /// What the ferrite adds: the turns are mirrored in both its faces.
    fn mirrored(&self, a: &Thread, b: &Thread) -> f64 {
        let Some(s) = self.sheet else { return 0.0 };
        let (x, y) = (&self.turns[a.turn].outline.grown(a.aside), &self.turns[b.turn].outline.grown(b.aside));
        let to = (a.height - s.height).abs() + (b.height - s.height).abs();
        let back = (s.permeability - 1.0) / (s.permeability + 1.0);
        let size = x.length().max(y.length());
        let mut sum = back * lines(x, y, to);
        // Each further picture is weaker and farther. Many are taken together.
        let mut first = 1usize;
        loop {
            let last = first + first / 6;
            let strong = back.powi(2 * first as i32 - 1) * (1.0 - back.powi(2 * (last - first + 1) as i32));
            let at = to + (first + last) as f64 * s.thickness;
            sum -= strong * lines(x, y, at);
            if at > 4.0 * size || strong < 1e-9 {
                return sum;
            }
            first = last + 1;
        }
    }

    /// Ohms from each turn to each other, if their currents are known and spread as they like.
    pub fn impedance(&self, hertz: f64) -> Vec<Vec<Complex>> {
        let threads = self.threads(hertz);
        let (n, count) = (threads.len(), self.turns.len());
        let whirl = 2.0 * PI * hertz;
        let part = |t: &Thread| self.turns[t.turn].part;
        let mut fields: Vec<Vec<f64>> = (0..n)
            .into_par_iter()
            .map(|i| {
                let a = &threads[i];
                (0..=i)
                    .map(|j| {
                        let b = &threads[j];
                        let share = if a.turn == b.turn { part(a) } else { part(a) * part(b) };
                        share * (threads_of(a, b, &self.turns) + self.mirrored(a, b))
                    })
                    .collect()
            })
            .collect();
        for i in 0..n {
            for j in i + 1..n {
                let v = fields[j][i];
                fields[i].push(v);
            }
        }
        let mut matrix: Vec<Complex> = vec![Complex::from(0.0); n * n];
        for (i, t) in threads.iter().enumerate() {
            for j in 0..n {
                let own = RESISTANCE * self.resistance(t.turn) * t.length * part(t) / (t.size[0] * t.size[1]);
                matrix[i * n + j] = Complex::new(if i == j { own } else { 0.0 }, whirl * fields[i][j]);
            }
        }
        // A volt along one turn at a time, and the currents in all.
        let mut volts = vec![Complex::from(0.0); n * count];
        threads.iter().enumerate().for_each(|(i, t)| volts[i * count + t.turn] = Complex::from(1.0));
        solve_many(&mut matrix, &mut volts, n);
        let mut currents = vec![Complex::from(0.0); count * count];
        for (i, t) in threads.iter().enumerate() {
            for k in 0..count {
                currents[t.turn * count + k] += volts[i * count + k];
            }
        }
        let mut ohms = vec![Complex::from(0.0); count * count];
        (0..count).for_each(|k| ohms[k * count + k] = Complex::from(1.0));
        solve_many(&mut currents, &mut ohms, count);
        ohms.chunks_exact(count).map(<[Complex]>::to_vec).collect()
    }

    /// All turns one after the other.
    pub fn in_series(&self, hertz: f64) -> Complex {
        self.impedance(hertz).iter().flatten().fold(Complex::from(0.0), |s, &v| s + v)
    }
}

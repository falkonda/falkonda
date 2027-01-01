//! A board as a thin plate: how it swings where its screws hold it, and how much it bends below each part.
//!
//! Thin plate after Kirchhoff, in rectangles with four corners and three unknowns at each (height and both slopes; Adini,
//! Clough and Melosh, in every book on finite elements). Copper and parts only add weight, they don't make it stiffer, so
//! that it rather bends too much than too little.

/// Gravity, in m/s².
pub const G: f64 = 9.80665;

/// What a board is made of.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stuff {
    /// In millimetres.
    pub thick: f64,
    /// How stiff it is when bent, in GPa.
    pub young: f64,
    pub poisson: f64,
    /// In kg/m³.
    pub dense: f64,
}

/// What holds it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hold {
    /// A screw that presses on a circle around it, in millimetres.
    Screw { at: [f64; 2], radius: f64 },
    /// Everything within this area rests on something and can still tilt: a rail, a slot.
    Rests { from: [f64; 2], to: [f64; 2] },
    /// Everything within this area is clamped.
    Clamped { from: [f64; 2], to: [f64; 2] },
}

/// A part that weighs something.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Weight {
    pub at: [f64; 2],
    pub half: [f64; 2],
    pub grams: f64,
}

/// How much a place bends, each in 1/m: along x, along y, and the twist.
pub type Bend = [f64; 3];

/// One way to swing.
#[derive(Clone, Debug)]
pub struct Mode {
    /// How often a second.
    pub hertz: f64,
    /// How much of a shake of the screws goes into it, in √kg.
    pub taken: f64,
    /// Height of each corner, by node. Its square times the mass is 1 in all.
    high: Vec<f64>,
    /// How much each rectangle bends in its middle.
    bend: Vec<Bend>,
}

/// A board in rectangles.
pub struct Plate {
    from: [f64; 2],
    step: [f64; 2],
    cells: [usize; 2],
    /// For each rectangle whether the board is there.
    is_there: Vec<bool>,
    pub stuff: Stuff,
    pub modes: Vec<Mode>,
    /// In grams, with the parts.
    pub grams: f64,
    /// How each rectangle bends when one of the screws is pulled out of the plane by 1 mm, in the order of the screws.
    pub lifts: Vec<Vec<Bend>>,
}

/// Points of Gauss on [-1, 1] with their weights.
const GAUSS: [(f64, f64); 4] = [
    (-0.861_136_311_594_052_6, 0.347_854_845_137_453_85),
    (-0.339_981_043_584_856_3, 0.652_145_154_862_546_1),
    (0.339_981_043_584_856_3, 0.652_145_154_862_546_1),
    (0.861_136_311_594_052_6, 0.347_854_845_137_453_85),
];

type Small = [[f64; 12]; 12];

/// The powers of x and y that the height in a rectangle is made of.
const POWERS: [(i32, i32); 12] =
    [(0, 0), (1, 0), (0, 1), (2, 0), (1, 1), (0, 2), (3, 0), (2, 1), (1, 2), (0, 3), (3, 1), (1, 3)];

/// The derivative of x^p, k times.
fn derived(x: f64, p: i32, k: i32) -> f64 {
    if k > p { 0.0 } else { (0..k).map(|i| f64::from(p - i)).product::<f64>() * x.powi(p - k) }
}

fn inverse(mut a: Small) -> Small {
    let mut b: Small = std::array::from_fn(|i| std::array::from_fn(|j| f64::from(u8::from(i == j))));
    for c in 0..12 {
        let best = (c..12).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs())).unwrap_or(c);
        a.swap(c, best);
        b.swap(c, best);
        let by = a[c][c];
        a[c].iter_mut().chain(&mut b[c]).for_each(|v| *v /= by);
        let (own_a, own_b) = (a[c], b[c]);
        for r in (0..12).filter(|r| *r != c) {
            let by = a[r][c];
            (0..12).for_each(|k| {
                a[r][k] -= by * own_a[k];
                b[r][k] -= by * own_b[k];
            });
        }
    }
    b
}

/// A rectangle of this size in metres: its stiffness, and how it bends in its middle.
fn rectangle([a, b]: [f64; 2], stiff: f64, poisson: f64) -> (Small, [[f64; 12]; 3]) {
    let corners = [(0.0, 0.0), (a, 0.0), (0.0, b), (a, b)];
    let mut at: Small = [[0.0; 12]; 12];
    for (c, (x, y)) in corners.into_iter().enumerate() {
        for (k, (p, q)) in POWERS.into_iter().enumerate() {
            at[3 * c][k] = derived(x, p, 0) * derived(y, q, 0);
            at[3 * c + 1][k] = derived(x, p, 1) * derived(y, q, 0);
            at[3 * c + 2][k] = derived(x, p, 0) * derived(y, q, 1);
        }
    }
    let back = inverse(at);
    let bends = |x: f64, y: f64| -> [[f64; 12]; 3] {
        let of = |dx: i32, dy: i32| -> [f64; 12] {
            let raw: [f64; 12] = std::array::from_fn(|k| derived(x, POWERS[k].0, dx) * derived(y, POWERS[k].1, dy));
            std::array::from_fn(|j| (0..12).map(|k| raw[k] * back[k][j]).sum())
        };
        [of(2, 0), of(0, 2), of(1, 1)]
    };
    let mut k: Small = [[0.0; 12]; 12];
    for (gx, wx) in GAUSS {
        for (gy, wy) in GAUSS {
            let [xx, yy, xy] = bends((gx + 1.0) * a / 2.0, (gy + 1.0) * b / 2.0);
            let w = wx * wy * a * b / 4.0 * stiff;
            for (i, row) in k.iter_mut().enumerate() {
                for (j, v) in row.iter_mut().enumerate() {
                    *v += w * (xx[i] * xx[j] + yy[i] * yy[j] + poisson * (xx[i] * yy[j] + yy[i] * xx[j]) + 2.0 * (1.0 - poisson) * xy[i] * xy[j]);
                }
            }
        }
    }
    (k, bends(a / 2.0, b / 2.0))
}

/// A matrix with numbers only near its diagonal, taken apart as L·Lᵀ. Each row holds its last `wide` columns up to itself.
struct Band {
    wide: usize,
    rows: Vec<f64>,
}

impl Band {
    fn at(&mut self, i: usize, j: usize) -> &mut f64 {
        &mut self.rows[i * self.wide + self.wide - 1 - (i - j)]
    }

    fn cut(mut self) -> Option<Band> {
        let (w, n) = (self.wide, self.rows.len() / self.wide);
        for i in 0..n {
            let (before, rest) = self.rows.split_at_mut(i * w);
            let own = &mut rest[..w];
            let first = i.saturating_sub(w - 1);
            for j in first..i {
                let of_j = &before[j * w..(j + 1) * w];
                // Columns first..j, as far as row j has them too.
                let start = first.max(j.saturating_sub(w - 1));
                let (a, b) = (start + w - 1 - i, start + w - 1 - j);
                let n = j - start;
                let sum: f64 = own[a..a + n].iter().zip(&of_j[b..b + n]).map(|(x, y)| x * y).sum();
                own[j + w - 1 - i] = (own[j + w - 1 - i] - sum) / of_j[w - 1];
            }
            let sum: f64 = own[..w - 1].iter().map(|v| v * v).sum();
            let left = own[w - 1] - sum;
            if left <= 0.0 {
                return None;
            }
            own[w - 1] = left.sqrt();
        }
        Some(self)
    }

    fn solve(&self, v: &mut [f64]) {
        let w = self.wide;
        for i in 0..v.len() {
            let row = &self.rows[i * w..(i + 1) * w];
            let first = i.saturating_sub(w - 1);
            let sum: f64 = row[first + w - 1 - i..w - 1].iter().zip(&v[first..i]).map(|(a, b)| a * b).sum();
            v[i] = (v[i] - sum) / row[w - 1];
        }
        for i in (0..v.len()).rev() {
            let row = &self.rows[i * w..(i + 1) * w];
            let first = i.saturating_sub(w - 1);
            v[i] /= row[w - 1];
            let own = v[i];
            v[first..i].iter_mut().zip(&row[first + w - 1 - i..w - 1]).for_each(|(a, b)| *a -= b * own);
        }
    }
}

/// The eigenvalues and vectors of a small symmetric matrix, after Jacobi. The vectors are the columns.
fn turned(mut a: Vec<Vec<f64>>) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = a.len();
    let mut v: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| f64::from(u8::from(i == j))).collect()).collect();
    for _ in 0..60 {
        let off: f64 = (0..n).flat_map(|i| (0..i).map(move |j| (i, j))).map(|(i, j)| a[i][j] * a[i][j]).sum();
        let all: f64 = (0..n).map(|i| a[i][i] * a[i][i]).sum();
        if off <= 1e-24 * all {
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                if a[p][q] == 0.0 {
                    continue;
                }
                let t = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = t.signum() / (t.abs() + t.hypot(1.0));
                let c = 1.0 / t.hypot(1.0);
                let s = t * c;
                for row in a.iter_mut().chain(&mut v) {
                    let (x, y) = (row[p], row[q]);
                    (row[p], row[q]) = (c * x - s * y, s * x + c * y);
                }
                for k in 0..n {
                    let (x, y) = (a[p][k], a[q][k]);
                    (a[p][k], a[q][k]) = (c * x - s * y, s * x + c * y);
                }
            }
        }
    }
    ((0..n).map(|i| a[i][i]).collect(), v)
}

/// The most rectangles along the longer side.
const MOST: f64 = 64.0;
/// A rectangle is no smaller than this, in millimetres.
const LEAST: f64 = 1.0;

impl Plate {
    /// A board between these corners, in millimetres. `is_board` tells whether it is there at a place.
    /// `None` if nothing of it can swing.
    pub fn new(
        corners: [[f64; 2]; 2],
        is_board: impl Fn([f64; 2]) -> bool,
        stuff: Stuff,
        holds: &[Hold],
        weights: &[Weight],
        how_many: usize,
    ) -> Option<Plate> {
        let [from, to] = corners;
        let size = [to[0] - from[0], to[1] - from[1]];
        let fine = (size[0].max(size[1]) / MOST).max(LEAST);
        let cells = size.map(|s| ((s / fine).round() as usize).max(4));
        let step = [size[0] / cells[0] as f64, size[1] / cells[1] as f64];
        let middle = |i: usize, j: usize| [from[0] + (i as f64 + 0.5) * step[0], from[1] + (j as f64 + 0.5) * step[1]];
        let is_there: Vec<bool> = (0..cells[0] * cells[1]).map(|c| is_board(middle(c % cells[0], c / cells[0]))).collect();
        let nodes = [cells[0] + 1, cells[1] + 1];
        let corner_nodes = |c: usize| {
            let (i, j) = (c % cells[0], c / cells[0]);
            [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)].map(|(i, j)| j * nodes[0] + i)
        };
        // Weight, in kg, at each node.
        let mut mass = vec![0.0; nodes[0] * nodes[1]];
        let own = stuff.dense * stuff.thick * 1e-3 * step[0] * step[1] * 1e-6;
        for c in (0..is_there.len()).filter(|c| is_there[*c]) {
            corner_nodes(c).into_iter().for_each(|n| mass[n] += own / 4.0);
        }
        let used: Vec<bool> = mass.iter().map(|m| *m > 0.0).collect();
        let place = |n: usize| [from[0] + (n % nodes[0]) as f64 * step[0], from[1] + (n / nodes[0]) as f64 * step[1]];
        for w in weights {
            let is_below = |n: &usize| (0..2).all(|k| (place(*n)[k] - w.at[k]).abs() <= w.half[k]);
            let mut below: Vec<usize> = (0..mass.len()).filter(|n| used[*n]).filter(is_below).collect();
            if below.is_empty() {
                let far = |n: &usize| (place(*n)[0] - w.at[0]).hypot(place(*n)[1] - w.at[1]);
                below.extend((0..mass.len()).filter(|n| used[*n]).min_by(|a, b| far(a).total_cmp(&far(b))));
            }
            let each = w.grams * 1e-3 / below.len().max(1) as f64;
            below.into_iter().for_each(|n| mass[n] += each);
        }
        // Which unknowns are held.
        let mut is_held = vec![[false; 3]; mass.len()];
        let mut by_screw: Vec<Vec<usize>> = Vec::new();
        for hold in holds {
            let inside = |from: &[f64; 2], to: &[f64; 2], n: usize| {
                (0..2).all(|k| place(n)[k] >= from[k] - step[k] / 2.0 && place(n)[k] <= to[k] + step[k] / 2.0)
            };
            match hold {
                Hold::Screw { at, radius } => {
                    let far = |n: &usize| (place(*n)[0] - at[0]).hypot(place(*n)[1] - at[1]);
                    let near: Vec<usize> = (0..mass.len()).filter(|n| used[*n] && far(n) <= *radius).collect();
                    let nearest = (0..mass.len()).filter(|n| used[*n]).min_by(|a, b| far(a).total_cmp(&far(b)));
                    let own: Vec<usize> = near.into_iter().chain(nearest).collect();
                    own.iter().for_each(|n| is_held[*n] = [true; 3]);
                    by_screw.push(own);
                }
                Hold::Rests { from, to } => (0..mass.len()).filter(|n| inside(from, to, *n)).for_each(|n| is_held[n][0] = true),
                Hold::Clamped { from, to } => (0..mass.len()).filter(|n| inside(from, to, *n)).for_each(|n| is_held[n] = [true; 3]),
            }
        }
        // Numbered along the shorter side, so that the numbers stay near the diagonal.
        let by_row = nodes[0] <= nodes[1];
        let order = (0..mass.len()).map(|k| if by_row { k } else { (k % nodes[1]) * nodes[0] + k / nodes[1] });
        let mut number = vec![[usize::MAX; 3]; mass.len()];
        let mut count = 0;
        for n in order.filter(|n| used[*n]) {
            for d in (0..3).filter(|d| !is_held[n][*d]) {
                number[n][d] = count;
                count += 1;
            }
        }
        let weight: Vec<(usize, f64)> = (0..mass.len()).filter(|n| used[*n] && number[*n][0] != usize::MAX).map(|n| (number[n][0], mass[n])).collect();
        if weight.len() < 4 {
            return None;
        }
        let stiff = stuff.young * 1e9 * (stuff.thick * 1e-3).powi(3) / (12.0 * (1.0 - stuff.poisson * stuff.poisson));
        let (small, bends) = rectangle(step.map(|s| s * 1e-3), stiff, stuff.poisson);
        let unknowns = |c: usize| -> [usize; 12] {
            let n = corner_nodes(c);
            std::array::from_fn(|k| number[n[k / 3]][k % 3])
        };
        let there: Vec<usize> = (0..is_there.len()).filter(|c| is_there[*c]).collect();
        let wide = 1 + there.iter().map(|&c| {
            let own = unknowns(c).into_iter().filter(|u| *u != usize::MAX);
            own.clone().max().unwrap_or(0) - own.min().unwrap_or(0)
        }).max().unwrap_or(0);
        let mut band = Band { wide, rows: vec![0.0; wide * count] };
        for &c in &there {
            let u = unknowns(c);
            for (i, j) in (0..12).flat_map(|i| (0..12).map(move |j| (i, j))) {
                if u[i] != usize::MAX && u[j] != usize::MAX && u[i] >= u[j] {
                    *band.at(u[i], u[j]) += small[i][j];
                }
            }
        }
        // A little on top, as a board that nothing holds can move as a whole.
        let shift = (2.0 * std::f64::consts::PI * 3.0).powi(2);
        weight.iter().for_each(|&(u, m)| *band.at(u, u) += shift * m);
        let band = band.cut()?;
        let lifts = by_screw.iter().map(|own| {
            let moved = |n: usize| if own.contains(&n) { 1e-3 } else { 0.0 };
            let mut v = vec![0.0; count];
            let near = |c: &&usize| corner_nodes(**c).iter().any(|n| own.contains(n));
            for &c in there.iter().filter(near) {
                let (u, nodes) = (unknowns(c), corner_nodes(c));
                for (i, k) in (0..12).filter(|i| u[*i] != usize::MAX).flat_map(|i| (0..4).map(move |k| (i, k))) {
                    v[u[i]] -= small[i][3 * k] * moved(nodes[k]);
                }
            }
            band.solve(&mut v);
            (0..is_there.len()).map(|c| {
                if !is_there[c] {
                    return [0.0; 3];
                }
                let (u, nodes) = (unknowns(c), corner_nodes(c));
                let high = |k: usize| match u[k] {
                    usize::MAX if k % 3 == 0 => moved(nodes[k / 3]),
                    usize::MAX => 0.0,
                    own => v[own],
                };
                bends.map(|row| (0..12).map(|k| row[k] * high(k)).sum())
            }).collect()
        }).collect();
        let found = lowest(&band, &weight, count, how_many);
        let modes = found.into_iter().map(|(value, v)| {
            let get = |u: usize| if u == usize::MAX { 0.0 } else { v[u] };
            let high: Vec<f64> = (0..mass.len()).map(|n| get(number[n][0])).collect();
            let bend = (0..is_there.len()).map(|c| {
                if !is_there[c] {
                    return [0.0; 3];
                }
                let u = unknowns(c).map(get);
                bends.map(|row| row.iter().zip(&u).map(|(a, b)| a * b).sum())
            }).collect();
            let taken = mass.iter().zip(&high).map(|(m, h)| m * h).sum();
            Mode { hertz: (value - shift).max(0.0).sqrt() / (2.0 * std::f64::consts::PI), taken, high, bend }
        }).collect();
        Some(Plate { from, step, cells, is_there, stuff, modes, grams: mass.iter().sum::<f64>() * 1e3, lifts })
    }

    /// How much a mode bends an area, given by its middle and half: where it bends most.
    pub fn bends(&self, mode: &Mode, at: [f64; 2], half: [f64; 2]) -> Vec<(usize, Bend)> {
        self.below(at, half).into_iter().map(|c| (c, mode.bend[c])).collect()
    }

    /// The rectangles below an area.
    pub fn below(&self, at: [f64; 2], half: [f64; 2]) -> Vec<usize> {
        let middle = |c: usize| [0, 1].map(|k| self.from[k] + ([c % self.cells[0], c / self.cells[0]][k] as f64 + 0.5) * self.step[k]);
        let all = || (0..self.is_there.len()).filter(|c| self.is_there[*c]);
        let is_below = |c: &usize| (0..2).all(|k| (middle(*c)[k] - at[k]).abs() <= half[k].max(self.step[k] / 2.0) + 1e-9);
        let out: Vec<usize> = all().filter(is_below).collect();
        if !out.is_empty() {
            return out;
        }
        let far = |c: &usize| (middle(*c)[0] - at[0]).hypot(middle(*c)[1] - at[1]);
        all().min_by(|a, b| far(a).total_cmp(&far(b))).into_iter().collect()
    }

    pub fn bend(&self, mode: &Mode, rectangle: usize) -> Bend {
        mode.bend[rectangle]
    }

    /// How high a mode lifts the corner that is nearest to a place.
    pub fn high(&self, mode: &Mode, at: [f64; 2]) -> f64 {
        let near = |k: usize| (((at[k] - self.from[k]) / self.step[k]).round().max(0.0) as usize).min(self.cells[k]);
        mode.high[near(1) * (self.cells[0] + 1) + near(0)]
    }
}

/// The lowest eigenvalues and their vectors, by iterating with several at once. Only heights have a mass.
fn lowest(band: &Band, weight: &[(usize, f64)], count: usize, how_many: usize) -> Vec<(f64, Vec<f64>)> {
    let many = (how_many * 2).min(how_many + 8).min(weight.len());
    // Anything to begin with, but always the same.
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut any = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as f64 / u64::MAX as f64 - 0.5
    };
    let mut loads: Vec<Vec<f64>> = (0..many).map(|k| {
        let mut v = vec![0.0; count];
        weight.iter().for_each(|&(u, m)| v[u] = m * if k == 0 { 1.0 } else { any() });
        v
    }).collect();
    let mut values = vec![0.0; many];
    let mut shapes = Vec::new();
    for _ in 0..40 {
        let moved: Vec<Vec<f64>> = loads.iter().map(|l| {
            let mut v = l.clone();
            band.solve(&mut v);
            v
        }).collect();
        let dot = |a: &[f64], b: &[f64]| weight.iter().map(|&(u, _)| a[u] * b[u]).sum::<f64>();
        let heavy = |a: &[f64], b: &[f64]| weight.iter().map(|&(u, m)| m * a[u] * b[u]).sum::<f64>();
        let k: Vec<Vec<f64>> = (0..many).map(|i| (0..many).map(|j| dot(&moved[i], &loads[j])).collect()).collect();
        let m: Vec<Vec<f64>> = (0..many).map(|i| (0..many).map(|j| heavy(&moved[i], &moved[j])).collect()).collect();
        // First those with a mass of 1 each, then turned so that the stiffness is apart too.
        let (d, v) = turned(m);
        let keep: Vec<usize> = (0..many).filter(|&i| d[i] > 1e-13 * d.iter().copied().fold(0.0, f64::max)).collect();
        let to = |j: usize, i: usize| v[j][keep[i]] / d[keep[i]].sqrt();
        let part: Vec<Vec<f64>> = (0..keep.len()).map(|a| (0..keep.len()).map(|b| {
            (0..many).map(|i| to(i, a) * (0..many).map(|j| k[i][j] * to(j, b)).sum::<f64>()).sum()
        }).collect()).collect();
        let (e, w) = turned(part);
        let mut order: Vec<usize> = (0..e.len()).collect();
        order.sort_by(|&a, &b| e[a].total_cmp(&e[b]));
        let mut new = Vec::new();
        for &o in &order {
            let mix: Vec<f64> = (0..many).map(|j| (0..keep.len()).map(|i| to(j, i) * w[i][o]).sum()).collect();
            let mut shape = vec![0.0; count];
            moved.iter().zip(&mix).for_each(|(m, x)| shape.iter_mut().zip(m).for_each(|(s, v)| *s += x * v));
            new.push(shape);
        }
        let now: Vec<f64> = order.iter().map(|&o| e[o]).collect();
        let is_done = (0..how_many.min(now.len())).all(|i| (now[i] - values.get(i).copied().unwrap_or(0.0)).abs() < 1e-5 * now[i]);
        loads = new.iter().map(|s| {
            let mut v = vec![0.0; count];
            weight.iter().for_each(|&(u, m)| v[u] = m * s[u]);
            v
        }).collect();
        (values, shapes) = (now, new);
        if is_done || loads.len() < many {
            break;
        }
    }
    values.into_iter().zip(shapes).take(how_many).collect()
}

/// The most that a bend stretches the surface in any direction, and how much it stretches it along a direction (an angle in
/// radians), as parts of 1. `half` is half the thickness in metres.
pub fn stretch([xx, yy, xy]: Bend, half: f64, along: Option<f64>) -> f64 {
    match along {
        Some(a) => half * (xx * a.cos().powi(2) + yy * a.sin().powi(2) + 2.0 * xy * a.sin() * a.cos()),
        None => half * ((xx + yy).abs() / 2.0 + ((xx - yy) / 2.0).hypot(xy)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FR4: Stuff = Stuff { thick: 1.6, young: 19.0, poisson: 0.3, dense: 1900.0 };

    #[test]
    fn a_supported_rectangle_swings_as_the_formula_says() {
        let size = [120.0, 80.0];
        let rim = |from, to| Hold::Rests { from, to };
        let holds = [
            rim([0.0, 0.0], [120.0, 0.0]),
            rim([0.0, 80.0], [120.0, 80.0]),
            rim([0.0, 0.0], [0.0, 80.0]),
            rim([120.0, 0.0], [120.0, 80.0]),
        ];
        let p = Plate::new([[0.0; 2], size], |_| true, FR4, &holds, &[], 4).unwrap();
        let stiff = 19e9 * 1.6e-3_f64.powi(3) / (12.0 * 0.91);
        let of = |m: f64, n: f64| std::f64::consts::FRAC_PI_2 * ((m / 0.12).powi(2) + (n / 0.08).powi(2)) * (stiff / (1900.0 * 1.6e-3)).sqrt();
        for (mode, told) in p.modes.iter().zip([of(1.0, 1.0), of(2.0, 1.0), of(1.0, 2.0), of(3.0, 1.0)]) {
            assert!((mode.hertz / told - 1.0).abs() < 0.01, "{} instead of {told}", mode.hertz);
        }
    }

    #[test]
    fn a_square_clamped_all_around_swings_as_in_the_books() {
        let all = [([0.0, 0.0], [100.0, 0.0]), ([0.0, 100.0], [100.0, 100.0]), ([0.0, 0.0], [0.0, 100.0]), ([100.0, 0.0], [100.0, 100.0])];
        let holds = all.map(|(from, to)| Hold::Clamped { from, to });
        let p = Plate::new([[0.0; 2], [100.0; 2]], |_| true, FR4, &holds, &[], 2).unwrap();
        // Leissa, Vibration of Plates, NASA SP-160: 35.99.
        let stiff = 19e9 * 1.6e-3_f64.powi(3) / (12.0 * 0.91);
        let told = 35.99 / (2.0 * std::f64::consts::PI * 0.01) * (stiff / (1900.0 * 1.6e-3)).sqrt();
        assert!((p.modes[0].hertz / told - 1.0).abs() < 0.01, "{} instead of {told}", p.modes[0].hertz);
    }

    #[test]
    fn a_screw_out_of_the_plane_bends_a_strip_as_a_beam() {
        // Both ends clamped, one of them 1 mm higher: 6 d / L² at the ends, 0 in the middle.
        let holds = [Hold::Screw { at: [0.0, 5.0], radius: 6.0 }, Hold::Screw { at: [100.0, 5.0], radius: 6.0 }];
        let p = Plate::new([[0.0; 2], [100.0, 10.0]], |_| true, Stuff { poisson: 0.0, ..FR4 }, &holds, &[], 1).unwrap();
        let bend = |x: f64| p.lifts[1][p.below([x, 5.0], [0.1; 2])[0]][0];
        let free = 100.0 - 2.0 * 6.0;
        let told = 6.0 * 1e-3 / (free * 1e-3_f64).powi(2);
        assert!(bend(50.0).abs() < 0.03 * told, "{}", bend(50.0));
        assert!((bend(10.0).abs() / told - 1.0).abs() < 0.25, "{} {told}", bend(10.0));
    }

    #[test]
    fn a_free_board_only_moves_as_a_whole_at_first() {
        let p = Plate::new([[0.0; 2], [100.0, 60.0]], |_| true, FR4, &[], &[], 5).unwrap();
        assert!(p.modes[2].hertz < 1.0 && p.modes[3].hertz > 100.0, "{:?}", p.modes.iter().map(|m| m.hertz).collect::<Vec<_>>());
    }
}

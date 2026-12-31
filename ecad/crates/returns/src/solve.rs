//! How a current spreads over areas of copper that are joined by holes, under tracks that carry it the other way.
//!
//! Slow currents go where the resistance is least. For quick ones that hardly counts: they spread so that the
//! magnetic field has the least energy, which is as near to the track above as the copper allows. Each piece of
//! copper between two squares carries a current of its own here. They act on each other as squares with an even
//! current do (partial inductances), and what flows into a square flows out again. Conjugate gradients find the
//! currents with the least energy among those.

use crate::field::{BY, Wire, between_squares, between_upright, between_wires};
use crate::sheet::{Grid, NONE, Sheet};
use crate::wave::{C, Transform};
use ecad_copper::solve::{Solver, Web};
use rayon::prelude::*;

/// Of copper for a layer of 35 micrometres, in milliohms for each square, and of a hole or a part.
const SQUARE: f64 = 0.5;
const HOLE: f64 = 1.0;
/// It ends when the currents are this well known.
const GOOD: f64 = 3e-3;
const MOST: usize = 120;

/// A way from one sheet to another, or to other copper on the same one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Joint {
    /// By sheet and square.
    pub ends: [(usize, usize); 2],
    /// In millimetres.
    pub at: [f64; 2],
    /// How deep it begins and ends, if it is an upright hole. The first is less.
    pub deep: Option<[f64; 2]>,
    /// What it is as a coil on its own, in nanohenries.
    pub coil: f64,
}

/// An upright piece of a signal: where, how deep, its radius, and the current down.
pub type Upright = ([f64; 2], [f64; 2], f64, f64);

/// Currents in the copper.
#[derive(Clone, PartialEq, Debug)]
pub struct Amps {
    /// By sheet and square: to the next one on the right (`re`), and to the next one below (`im`).
    pub flat: Vec<Vec<C>>,
    pub joints: Vec<f64>,
}

impl Amps {
    fn each(&mut self, other: &Amps, f: impl Fn(&mut f64, f64) + Sync) {
        self.flat.par_iter_mut().zip(&other.flat).for_each(|(a, b)| {
            for (a, b) in a.iter_mut().zip(b) {
                f(&mut a.re, b.re);
                f(&mut a.im, b.im);
            }
        });
        self.joints.iter_mut().zip(&other.joints).for_each(|(a, &b)| f(a, b));
    }

    fn times(&self, other: &Amps) -> f64 {
        let one = |(a, b): (&Vec<C>, &Vec<C>)| a.iter().zip(b).map(|(a, b)| a.re * b.re + a.im * b.im).sum::<f64>();
        let flat: Vec<f64> = self.flat.par_iter().zip(&other.flat).map(one).collect();
        flat.iter().sum::<f64>() + self.joints.iter().zip(&other.joints).map(|(a, b)| a * b).sum::<f64>()
    }
}

pub struct Copper<'a> {
    pub grid: Grid,
    pub sheets: &'a [Sheet],
    /// How deep each sheet is, in millimetres.
    pub deep: Vec<f64>,
    pub joints: Vec<Joint>,
    /// The number of each square with copper, by sheet.
    pub nodes: Vec<Vec<u32>>,
    pub count: usize,
}

/// Which of the nodes hang together, by the first of them.
struct Groups(Vec<u32>);

impl Groups {
    fn of(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            self.0[i as usize] = self.0[self.0[i as usize] as usize];
            i = self.0[i as usize];
        }
        i
    }
}

impl<'a> Copper<'a> {
    pub fn new(grid: Grid, sheets: &'a [Sheet], deep: Vec<f64>, joints: Vec<Joint>) -> Copper<'a> {
        let mut count = 0;
        let mut number = |has: bool| {
            count += u32::from(has);
            if has { count - 1 } else { NONE }
        };
        let own = |s: &Sheet| s.nets.iter().map(|n| number(*n != ecad_board::NetId::NONE)).collect();
        let nodes = sheets.iter().map(own).collect();
        Copper { grid, sheets, deep, joints, nodes, count: count as usize }
    }

    /// The side of a square, in millimetres.
    pub fn step(&self) -> f64 {
        self.grid.step / f64::from(ecad_geom::MM)
    }

    pub fn node(&self, (sheet, square): (usize, usize)) -> u32 {
        self.nodes[sheet][square]
    }

    /// Every way from one node to another, with what `flat` and `joint` say about it.
    fn links(&self, flat: f64, joint: impl Fn(&Joint) -> f64) -> Vec<(u32, u32, f64)> {
        let wide = self.grid.count[0];
        let mut out = Vec::new();
        for (sheet, nodes) in self.sheets.iter().zip(&self.nodes) {
            for (i, &[right, below]) in sheet.goes_on.iter().enumerate() {
                out.extend(right.then(|| (nodes[i], nodes[i + 1], flat)));
                out.extend(below.then(|| (nodes[i], nodes[i + wide], flat)));
            }
        }
        out.extend(self.joints.iter().map(|j| (self.node(j.ends[0]), self.node(j.ends[1]), joint(j))));
        out
    }

    /// The group of copper that each node is in.
    pub fn groups(&self) -> Vec<u32> {
        let mut groups = Groups((0..self.count as u32).collect());
        for (a, b, _) in self.links(1.0, |_| 1.0) {
            let (a, b) = (groups.of(a), groups.of(b));
            groups.0[a.max(b) as usize] = a.min(b);
        }
        (0..self.count as u32).map(|i| groups.of(i)).collect()
    }

    /// Ready to find voltages, where each group of copper is held at one place.
    fn solver(&self, flat: f64, joint: impl Fn(&Joint) -> f64) -> Solver {
        let groups = self.groups();
        let ground = groups.iter().enumerate().map(|(i, &g)| if g == i as u32 { flat } else { 0.0 }).collect();
        Solver::new(Web::new(self.count, &self.links(flat, joint), ground))
    }

    /// What voltages drive over each piece of copper.
    fn driven(&self, volts: &[f64]) -> Amps {
        let wide = self.grid.count[0];
        let one = |(sheet, nodes): (&Sheet, &Vec<u32>)| {
            let v = |i: usize| volts[nodes[i] as usize];
            let each = sheet.goes_on.iter().enumerate().map(|(i, &[right, below])| C {
                re: if right { v(i) - v(i + 1) } else { 0.0 },
                im: if below { v(i) - v(i + wide) } else { 0.0 },
            });
            each.collect()
        };
        let flat = self.sheets.par_iter().zip(&self.nodes).map(one).collect();
        let over = |j: &Joint| volts[self.node(j.ends[0]) as usize] - volts[self.node(j.ends[1]) as usize];
        Amps { flat, joints: self.joints.iter().map(over).collect() }
    }

    /// What flows out of each node.
    fn out(&self, amps: &Amps) -> Vec<f64> {
        let wide = self.grid.count[0];
        let mut out = vec![0.0; self.count];
        for ((sheet, nodes), flat) in self.sheets.iter().zip(&self.nodes).zip(&amps.flat) {
            for (i, (&[right, below], c)) in sheet.goes_on.iter().zip(flat).enumerate() {
                if right {
                    out[nodes[i] as usize] += c.re;
                    out[nodes[i + 1] as usize] -= c.re;
                }
                if below {
                    out[nodes[i] as usize] += c.im;
                    out[nodes[i + wide] as usize] -= c.im;
                }
            }
        }
        for (j, &a) in self.joints.iter().zip(&amps.joints) {
            out[self.node(j.ends[0]) as usize] += a;
            out[self.node(j.ends[1]) as usize] -= a;
        }
        out
    }

    /// Where a slow current goes that comes in and leaves at these nodes.
    pub fn slow(&self, feeds: &[(u32, f64)]) -> Amps {
        let (flat, hole) = (1.0 / SQUARE, 1.0 / HOLE);
        let mut into = vec![0.0; self.count];
        feeds.iter().for_each(|&(n, a)| into[n as usize] += a);
        let mut amps = self.driven(&self.solver(flat, |_| hole).solve(&into));
        amps.flat.iter_mut().flatten().for_each(|c| (c.re, c.im) = (c.re * flat, c.im * flat));
        amps.joints.iter_mut().for_each(|a| *a *= hole);
        amps
    }

    /// Where a quick current goes that comes back under these wires, from any that fits what comes in and
    /// leaves.
    pub fn quick(&self, field: &Field, start: Amps, wires: &[Wire], uprights: &[Upright]) -> Amps {
        let own = 1.5 * BY * self.step();
        let solver = self.solver(1.0 / own, |j| 1.0 / j.coil);
        // The nearest currents that let nothing gather anywhere.
        let fit = |rest: &mut Amps| -> Amps {
            let weigh = |a: &mut Amps| {
                a.flat.iter_mut().flatten().for_each(|c| (c.re, c.im) = (c.re / own, c.im / own));
                a.joints.iter_mut().zip(&self.joints).for_each(|(a, j)| *a /= j.coil);
            };
            let mut gives = rest.clone();
            weigh(&mut gives);
            let volts = solver.solve_until(vec![0.0; self.count], &self.out(&gives), 1e-4);
            rest.each(&self.driven(&volts), |a, b| *a -= b);
            let mut out = rest.clone();
            weigh(&mut out);
            out
        };
        let mut amps = start;
        let mut rest = field.of(&amps);
        rest.each(&self.over(wires, uprights), |a, b| *a += b);
        let mut better = fit(&mut rest);
        let mut way = better.clone();
        let mut size = rest.times(&better);
        let enough = size * GOOD * GOOD;
        for _ in 0..MOST {
            if size <= enough || size <= 0.0 {
                break;
            }
            let gives = field.of(&way);
            let length = size / way.times(&gives);
            amps.each(&way, |a, b| *a -= length * b);
            rest.each(&gives, |a, b| *a -= length * b);
            better = fit(&mut rest);
            let next = rest.times(&better);
            let back = next / size;
            size = next;
            way.each(&better, |a, b| *a = b + back * *a);
        }
        amps
    }

    /// The whole loop as a coil, in nanohenries: the signal, and the way back that these currents take.
    pub fn coil(&self, field: &Field, amps: &Amps, wires: &[Wire], uprights: &[Upright]) -> f64 {
        let copper = amps.times(&field.of(amps)) + 2.0 * amps.times(&self.over(wires, uprights));
        copper + own_coil(wires, uprights)
    }

    /// The field of the signal over each piece of copper.
    fn over(&self, wires: &[Wire], uprights: &[Upright]) -> Amps {
        const FINE: usize = 4;
        let step = self.step();
        let corner = [self.grid.corner.x, self.grid.corner.y].map(|v| f64::from(v) / f64::from(ecad_geom::MM));
        let wide = self.grid.count[0];
        let one = |x: f64, y: f64, z: f64, d: usize| -> f64 {
            // The middle of a piece, in millimetres.
            let middle = [corner[0] + (x + 0.5) * step, corner[1] + (y + 0.5) * step, z];
            let mut sum = 0.0;
            for w in wires {
                let along = (w.b[d] - w.a[d]) / w.length().max(1e-9) * w.amps;
                if along == 0.0 {
                    continue;
                }
                let outside = |i: usize| (w.a[i].min(w.b[i]) - middle[i]).max(middle[i] - w.a[i].max(w.b[i])).max(0.0);
                if outside(0).max(outside(1)) > 3.0 * step {
                    sum += along * w.seen_from(middle);
                    continue;
                }
                let off = |i: usize| ((i as f64 + 0.5) / FINE as f64 - 0.5) * step;
                let near = (0..FINE * FINE).map(|i| w.seen_from([middle[0] + off(i % FINE), middle[1] + off(i / FINE), z]));
                sum += along * near.sum::<f64>() / (FINE * FINE) as f64;
            }
            BY * step * sum
        };
        let flat = self.sheets.iter().zip(&self.deep).map(|(sheet, &z)| {
            let each = sheet.goes_on.par_iter().enumerate().map(|(i, &[right, below])| {
                let (x, y) = ((i % wide) as f64, (i / wide) as f64);
                C {
                    re: if right { one(x + 0.5, y, z, 0) } else { 0.0 },
                    im: if below { one(x, y + 0.5, z, 1) } else { 0.0 },
                }
            });
            each.collect()
        });
        let hole = |j: &Joint| {
            let Some(deep) = j.deep else { return 0.0 };
            let of = |u: &Upright| {
                let far = (u.0[0] - j.at[0]).hypot(u.0[1] - j.at[1]).max(u.2);
                u.3 * between_upright(far, u.1, deep)
            };
            uprights.iter().map(of).sum()
        };
        Amps { flat: flat.collect(), joints: self.joints.iter().map(hole).collect() }
    }
}

/// The signal alone, without a way back.
fn own_coil(wires: &[Wire], uprights: &[Upright]) -> f64 {
    let flat = |i: usize| {
        let one = &wires[i];
        let others = wires[i + 1..].iter().map(|w| 2.0 * one.amps * w.amps * between_wires(one, w));
        one.amps * one.amps * between_wires(one, one) + others.sum::<f64>()
    };
    let upright = |a: &Upright| {
        let each = uprights.iter().map(|b| {
            let far = (a.0[0] - b.0[0]).hypot(a.0[1] - b.0[1]).max(a.2);
            a.3 * b.3 * between_upright(far, a.1, b.1)
        });
        each.sum::<f64>()
    };
    (0..wires.len()).into_par_iter().map(flat).sum::<f64>() + uprights.iter().map(upright).sum::<f64>()
}

/// The coil if there were endless whole copper at the depth `planes` gives for each wire: the way back is then the
/// signal as a mirror there would show it.
pub fn least_coil(wires: &[Wire], planes: &[f64], uprights: &[Upright]) -> f64 {
    let mirrored = |w: &Wire, z: f64| {
        let turn = |p: [f64; 3]| [p[0], p[1], 2.0 * z - p[2]];
        Wire { a: turn(w.a), b: turn(w.b), ..*w }
    };
    let flat = |i: usize| {
        let one = &wires[i];
        let each = wires.iter().zip(planes).map(|(w, &z)| {
            // Nothing gets through the copper.
            let is_apart = (one.a[2] - z) * (w.a[2] - z) < 0.0;
            let coil = || between_wires(one, w) - between_wires(one, &mirrored(w, z));
            if is_apart { 0.0 } else { one.amps * w.amps * coil() }
        });
        each.sum::<f64>()
    };
    // A hole comes back through others about a millimetre away.
    let upright = |u: &Upright| between_upright(u.2, u.1, u.1) - between_upright(u.2.max(1.0), u.1, u.1);
    (0..wires.len()).into_par_iter().map(flat).sum::<f64>() + uprights.iter().map(upright).sum::<f64>()
}

/// What currents in the copper do to each other.
pub struct Field<'a> {
    copper: &'a Copper<'a>,
    transform: Transform,
    side: usize,
    /// For each two sheets.
    waves: Vec<Vec<f64>>,
    /// The rooms between one sheet and the next: for each two of them, what upright currents there do to each other.
    rooms: Vec<Vec<f64>>,
    /// For each hole its square and the rooms that it goes through. None for other joints.
    holes: Vec<Option<(usize, std::ops::Range<usize>)>>,
    /// What each joint does to itself beyond that.
    own: Vec<f64>,
}

impl<'a> Field<'a> {
    pub fn new(copper: &'a Copper<'a>) -> Field<'a> {
        let [w, h] = copper.grid.count;
        let side = (2 * w.max(h)).next_power_of_two();
        let (transform, step) = (Transform::new(side), copper.step());
        let many = copper.sheets.len();
        let pair = |i: usize| {
            let (a, b) = (i / many, i % many);
            if b < a {
                return Vec::new();
            }
            let z = (copper.deep[a] - copper.deep[b]).abs() / step;
            // It is the same in all four quarters and with x and y exchanged.
            let half = side / 2 + 1;
            let mut quarter = vec![0.0; half * half];
            for y in 0..half {
                for x in 0..=y {
                    let v = BY * step * between_squares(x as f64, y as f64, z);
                    (quarter[y * half + x], quarter[x * half + y]) = (v, v);
                }
            }
            let turned = |v: usize| v.min(side - v);
            let at = |i: usize| C { re: quarter[turned(i / side) * half + turned(i % side)], im: 0.0 };
            let mut all: Vec<C> = (0..side * side).map(at).collect();
            transform.to_waves(&mut all);
            all.into_iter().map(|c| c.re).collect()
        };
        let waves = (0..many * many).into_par_iter().map(pair).collect();
        // Boards have thousands of holes, so what they do to each other goes over the squares, too.
        let deep = &copper.deep;
        let near = (0.5 * step).max(0.2);
        let of_rooms = |far: f64, a: usize, b: usize| between_upright(far.max(near), [deep[a], deep[a + 1]], [deep[b], deep[b + 1]]);
        let count = many - 1;
        let room = |i: usize| {
            let (a, b) = (i / count, i % count);
            if b < a {
                return Vec::new();
            }
            let turned = |v: usize| v.min(side - v) as f64;
            let at = |i: usize| C { re: of_rooms(step * turned(i / side).hypot(turned(i % side)), a, b), im: 0.0 };
            let mut all: Vec<C> = (0..side * side).map(at).collect();
            transform.to_waves(&mut all);
            all.into_iter().map(|c| c.re).collect()
        };
        let has_holes = copper.joints.iter().any(|j| j.deep.is_some());
        let rooms = (0..if has_holes { count * count } else { 0 }).into_par_iter().map(room).collect();
        let hole = |j: &Joint| {
            j.deep?;
            let (a, b) = (j.ends[0].0, j.ends[1].0);
            Some((j.ends[0].1, a.min(b)..a.max(b)))
        };
        let holes: Vec<_> = copper.joints.iter().map(hole).collect();
        let own = |(j, h): (&Joint, &Option<(usize, std::ops::Range<usize>)>)| {
            let Some((_, r)) = h else { return j.coil };
            j.coil - r.clone().flat_map(|a| r.clone().map(move |b| (a, b))).map(|(a, b)| of_rooms(0.0, a.min(b), a.max(b))).sum::<f64>()
        };
        let own = copper.joints.iter().zip(&holes).map(own).collect();
        Field { copper, transform, side, waves, rooms, holes, own }
    }

    /// What upright currents do to each hole.
    fn of_holes(&self, amps: &[f64]) -> Vec<f64> {
        let mut out: Vec<f64> = amps.iter().zip(&self.own).map(|(a, o)| a * o).collect();
        if self.rooms.is_empty() {
            return out;
        }
        let ([w, _], side) = (self.copper.grid.count, self.side);
        let place = |square: usize| square / w * side + square % w;
        let count = self.copper.sheets.len() - 1;
        let from = |room: usize| {
            let mut all = vec![C::default(); side * side];
            for ((square, _), a) in self.holes.iter().zip(amps).filter_map(|(h, a)| Some((h.as_ref().filter(|h| h.1.contains(&room))?, a))) {
                all[place(*square)].re += a;
            }
            self.transform.to_waves(&mut all);
            all
        };
        let waves: Vec<Vec<C>> = (0..count).into_par_iter().map(from).collect();
        let to = |b: usize| {
            let mut sum = vec![C::default(); side * side];
            for (a, from) in waves.iter().enumerate() {
                let by = &self.rooms[a.min(b) * count + a.max(b)];
                sum.iter_mut().zip(from).zip(by).for_each(|((s, f), k)| {
                    s.re += f.re * k;
                    s.im += f.im * k;
                });
            }
            self.transform.back(&mut sum);
            sum
        };
        let sums: Vec<Vec<C>> = (0..count).into_par_iter().map(to).collect();
        for (o, h) in out.iter_mut().zip(&self.holes) {
            if let Some((square, rooms)) = h {
                *o += rooms.clone().map(|r| sums[r][place(*square)].re).sum::<f64>();
            }
        }
        out
    }

    fn of(&self, amps: &Amps) -> Amps {
        let ([w, _], side) = (self.copper.grid.count, self.side);
        let to_waves = |flat: &Vec<C>| {
            let mut all = vec![C::default(); side * side];
            all.chunks_exact_mut(side).zip(flat.chunks_exact(w)).for_each(|(to, from)| to[..w].copy_from_slice(from));
            self.transform.to_waves(&mut all);
            all
        };
        let waves: Vec<Vec<C>> = amps.flat.par_iter().map(to_waves).collect();
        let many = waves.len();
        let one = |b: usize| {
            let mut sum = vec![C::default(); side * side];
            for (a, from) in waves.iter().enumerate() {
                let by = &self.waves[a.min(b) * many + a.max(b)];
                sum.iter_mut().zip(from).zip(by).for_each(|((s, f), k)| {
                    s.re += f.re * k;
                    s.im += f.im * k;
                });
            }
            self.transform.back(&mut sum);
            let rows = sum.chunks_exact(side).flat_map(|r| &r[..w]);
            let only = |(c, &[right, below]): (&C, &[bool; 2])| C {
                re: if right { c.re } else { 0.0 },
                im: if below { c.im } else { 0.0 },
            };
            rows.zip(&self.copper.sheets[b].goes_on).map(only).collect()
        };
        let flat = (0..many).into_par_iter().map(one).collect();
        Amps { flat, joints: self.of_holes(&amps.joints) }
    }
}

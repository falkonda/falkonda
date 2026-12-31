//! The room in and around a case, cut into small cubes: what is material, what is outside and what is inside.
//!
//! A case has openings, so no surface tells where its inside ends. Here a ball decides: what a ball of 20 mm reaches
//! from outside is outside, and what is behind openings that it doesn't fit through is inside.

use crate::tree::{P, Tree, grown, size};
use rayon::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Air {
    /// Material, or shut in by it.
    None,
    Outside,
    Inside,
}

/// Half as wide as the ball, in millimetres.
pub const BALL: f64 = 10.0;

#[derive(Clone, Debug)]
pub struct Grid {
    pub from: P,
    /// The side of a cube, in millimetres.
    pub step: f64,
    pub count: [usize; 3],
    pub air: Vec<Air>,
    /// How far the next material is from the middle of each cube, in millimetres.
    pub free: Vec<f32>,
}

const MOST: f64 = 2.5e6;

impl Grid {
    /// `seeds` are places inside, such as those beside the board.
    pub fn new(tree: &Tree, seeds: &[P]) -> Grid {
        let room = grown(tree.room(), BALL + 2.0);
        let wide = size(room);
        let step = (wide.iter().product::<f64>() / MOST).cbrt().clamp(0.5, 5.0);
        let count = wide.map(|w| (w / step).ceil() as usize + 1);
        let mut out = Grid { from: room[0], step, count, air: Vec::new(), free: Vec::new() };
        let marked = out.marks(tree);
        out.free = far(&marked, count, step as f32);
        // Where the middle of the ball gets to from outside.
        let ball = out.flood([0].into_iter(), |i| f64::from(out.free[i]) > BALL);
        // And what the ball covers then.
        let near = far(&ball, count, step as f32);
        out.air = (0..marked.len()).map(|i| if !marked[i] && f64::from(near[i]) <= BALL + 0.5 * step { Air::Outside } else { Air::None }).collect();
        let seeds: Vec<usize> = seeds.iter().filter_map(|p| out.beside(*p, |i| !marked[i])).collect();
        let inside = out.flood(seeds.into_iter(), |i| !marked[i] && out.air[i] != Air::Outside);
        for (air, _) in out.air.iter_mut().zip(inside).filter(|a| a.1) {
            *air = Air::Inside;
        }
        out
    }

    pub fn index(&self, [x, y, z]: [usize; 3]) -> usize {
        (z * self.count[1] + y) * self.count[0] + x
    }

    pub fn middle(&self, i: usize) -> P {
        let [x, y, z] = [i % self.count[0], i / self.count[0] % self.count[1], i / self.count[0] / self.count[1]];
        [x, y, z].iter().zip(self.from).map(|(n, f)| f + (*n as f64 + 0.5) * self.step).collect::<Vec<_>>().try_into().unwrap_or_default()
    }

    pub fn at(&self, p: P) -> Option<usize> {
        let mut n = [0; 3];
        for k in 0..3 {
            let v = (p[k] - self.from[k]) / self.step;
            if v < 0.0 || v >= self.count[k] as f64 {
                return None;
            }
            n[k] = v as usize;
        }
        Some(self.index(n))
    }

    /// What air is at a place. What is nowhere near the case is outside.
    pub fn air(&self, p: P) -> Air {
        self.at(p).map_or(Air::Outside, |i| self.air[i])
    }

    /// The air at a place, or right beside it where the cube holds material as well.
    pub fn air_near(&self, p: P) -> Air {
        self.beside(p, |i| self.air[i] != Air::None).map_or(Air::None, |i| self.air[i])
    }

    /// The nearest cube around a place for which something holds.
    fn beside(&self, p: P, holds: impl Fn(usize) -> bool) -> Option<usize> {
        let mut best: Option<(f64, usize)> = None;
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let d = [dx, dy, dz].map(f64::from);
                    let Some(i) = self.at(std::array::from_fn(|k| p[k] + d[k] * self.step)) else { continue };
                    let far = crate::tree::length(crate::tree::sub(self.middle(i), p));
                    if holds(i) && best.is_none_or(|b| far < b.0) {
                        best = Some((far, i));
                    }
                }
            }
        }
        best.map(|b| b.1)
    }

    /// Cubes that hold a surface or are inside of material. Nothing gets through a wall, however thin it is.
    fn marks(&self, tree: &Tree) -> Vec<bool> {
        let mut out = vec![false; self.count.iter().product()];
        for k in 0..3 {
            let (a, b) = ((k + 1) % 3, (k + 2) % 3);
            let way: P = std::array::from_fn(|i| if i == k { 1.0 } else { 0.0 });
            let found: Vec<Vec<usize>> = (0..self.count[a] * self.count[b])
                .into_par_iter()
                .map(|n| {
                    let (i, j) = (n % self.count[a], n / self.count[a]);
                    let mut from = self.from;
                    // Not right in the middle, where flat faces and their edges often are.
                    from[a] += (i as f64 + 0.5013) * self.step;
                    from[b] += (j as f64 + 0.4987) * self.step;
                    let mut own = Vec::new();
                    let mut mark = |far: f64| {
                        let mut at = [0; 3];
                        (at[k], at[a], at[b]) = (((far / self.step) as usize).min(self.count[k] - 1), i, j);
                        own.push(self.index(at));
                    };
                    for h in tree.all(from, way, f64::INFINITY) {
                        mark(h.far);
                    }
                    for (_, c, d) in tree.inside(from, way, f64::INFINITY) {
                        let mut far = c;
                        while far < d {
                            mark(far);
                            far += self.step;
                        }
                    }
                    own
                })
                .collect();
            found.iter().flatten().for_each(|&i| out[i] = true);
        }
        out
    }

    /// Everything that hangs together with some cubes, over their faces.
    pub fn flood(&self, from: impl Iterator<Item = usize>, goes: impl Fn(usize) -> bool) -> Vec<bool> {
        let mut out = vec![false; self.count.iter().product()];
        let mut open: Vec<usize> = from.filter(|&i| goes(i)).collect();
        open.iter().for_each(|&i| out[i] = true);
        while let Some(i) = open.pop() {
            for j in self.around(i).into_iter().flatten() {
                if !out[j] && goes(j) {
                    out[j] = true;
                    open.push(j);
                }
            }
        }
        out
    }

    /// The cubes at its six faces.
    pub fn around(&self, i: usize) -> [Option<usize>; 6] {
        let [w, h, d] = self.count;
        let (x, y, z) = (i % w, i / w % h, i / w / h);
        [
            (x > 0).then(|| i - 1),
            (x + 1 < w).then(|| i + 1),
            (y > 0).then(|| i - w),
            (y + 1 < h).then(|| i + w),
            (z > 0).then(|| i - w * h),
            (z + 1 < d).then(|| i + w * h),
        ]
    }
}

/// How far each cube is from the next one that is marked, exactly. (P. Felzenszwalb, D. Huttenlocher, Distance
/// transforms of sampled functions, 2012.)
fn far(marked: &[bool], [w, h, d]: [usize; 3], step: f32) -> Vec<f32> {
    const NEVER: f32 = 1e12;
    let mut out: Vec<f32> = marked.iter().map(|m| if *m { 0.0 } else { NEVER }).collect();
    out.par_chunks_mut(w).for_each(|row| line(row));
    out.par_chunks_mut(w * h).for_each(|floor| {
        let mut own = vec![0.0; h];
        for x in 0..w {
            (0..h).for_each(|y| own[y] = floor[y * w + x]);
            line(&mut own);
            (0..h).for_each(|y| floor[y * w + x] = own[y]);
        }
    });
    let columns: Vec<Vec<f32>> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let mut own: Vec<f32> = (0..d).map(|z| out[z * w * h + i]).collect();
            line(&mut own);
            own
        })
        .collect();
    out.par_chunks_mut(w * h).enumerate().for_each(|(z, floor)| floor.iter_mut().zip(&columns).for_each(|(v, c)| *v = c[z].sqrt() * step));
    out
}

/// One line of squares of distances.
fn line(all: &mut [f32]) {
    let n = all.len();
    let own = all.to_vec();
    let (mut at, mut ends) = (vec![0usize; n], vec![0.0f32; n + 1]);
    let mut k = 0;
    ends[0] = f32::NEG_INFINITY;
    ends[1] = f32::INFINITY;
    for q in 1..n {
        loop {
            let p = at[k];
            let s = ((own[q] + (q * q) as f32) - (own[p] + (p * p) as f32)) / (2 * (q - p)) as f32;
            if s <= ends[k] && k > 0 {
                k -= 1;
                continue;
            }
            k += 1;
            (at[k], ends[k], ends[k + 1]) = (q, s, f32::INFINITY);
            break;
        }
    }
    k = 0;
    for (q, v) in all.iter_mut().enumerate() {
        while ends[k + 1] < q as f32 {
            k += 1;
        }
        let d = q as f32 - at[k] as f32;
        *v = d * d + own[at[k]];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fitted::cube;

    /// A box with walls of 2 mm, and with a square hole of this size in its lid.
    fn grid(hole: f64) -> Grid {
        let mut all = cube([[0.0; 3], [60.0, 40.0, 2.0]], 0);
        for r in [[[0.0, 0.0, 2.0], [2.0, 40.0, 20.0]], [[58.0, 0.0, 2.0], [60.0, 40.0, 20.0]], [[2.0, 0.0, 2.0], [58.0, 2.0, 20.0]], [[2.0, 38.0, 2.0], [58.0, 40.0, 20.0]]] {
            all.extend(cube(r, all.len() as u32));
        }
        let (a, b, c, d) = (30.0 - hole / 2.0, 30.0 + hole / 2.0, 20.0 - hole / 2.0, 20.0 + hole / 2.0);
        for r in [[[0.0, 0.0, 20.0], [a, 40.0, 22.0]], [[b, 0.0, 20.0], [60.0, 40.0, 22.0]], [[a, 0.0, 20.0], [b, c, 22.0]], [[a, d, 20.0], [b, 40.0, 22.0]]] {
            all.extend(cube(r, all.len() as u32));
        }
        Grid::new(&Tree::new(all), &[[10.0, 10.0, 8.0]])
    }

    #[test]
    fn a_ball_tells_what_is_inside() {
        let small = grid(12.0);
        assert_eq!([[30.0, 20.0, 10.0], [5.0, 5.0, 5.0], [30.0, 20.0, 28.0], [1.0, 20.0, 10.0], [30.0, 20.0, 1.0]].map(|p| small.air(p)), [Air::Inside, Air::Inside, Air::Outside, Air::None, Air::None]);
        let volume = small.air.iter().filter(|a| **a == Air::Inside).count() as f64 * small.step.powi(3);
        assert!((volume / (56.0 * 36.0 * 18.0) - 1.0).abs() < 0.08, "{volume}");
        // Without most of its lid it is a tray.
        let large = grid(30.0);
        assert_eq!(large.air([30.0, 20.0, 10.0]), Air::Outside);
    }
}

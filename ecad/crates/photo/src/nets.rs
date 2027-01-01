//! What hangs together. Points are joined from the surest copper down to the least sure, so each place where two
//! pieces meet says by itself how sure the connection is, or how near to one a gap comes.

use crate::pic::Gray;
use rayon::prelude::*;

/// A hole with copper through all layers.
#[derive(Clone, Copy, Debug)]
pub struct Joint {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub sure: f64,
}

/// Two nets that may be one, or one that may be two.
#[derive(Clone, Copy, Debug)]
pub struct Doubt {
    pub layer: usize,
    pub x: f64,
    pub y: f64,
    /// From 0 to 1: how likely they are connected.
    pub level: f64,
    /// Places of copper on both sides of it.
    pub between: [u32; 2],
}

pub struct Nets {
    w: usize,
    h: usize,
    root: Vec<u32>,
    pub doubts: Vec<Doubt>,
}

/// From here on two pieces count as connected.
pub const LINE: f32 = 0.5;
/// How far from it there is doubt.
pub const UNSURE: f32 = 0.16;

fn find(up: &mut [u32], mut i: u32) -> u32 {
    while up[i as usize] != i {
        up[i as usize] = up[up[i as usize] as usize];
        i = up[i as usize];
    }
    i
}

/// Joins all layers. The ends are places that matter, such as pads: layer, and where.
pub fn join(layers: &[&Gray], joints: &[Joint], ends: &[(usize, f64, f64)]) -> Nets {
    let (w, h) = (layers[0].w, layers[0].h);
    let size = w * h;
    let lowest = LINE - UNSURE;
    const STEPS: usize = 200;
    let step = |v: f32| ((1.0 - v.clamp(0.0, 1.0)) * STEPS as f32) as usize;
    let last = step(lowest);
    // Sorted by counting.
    let order: Vec<Vec<u32>> = {
        let mut all: Vec<Vec<u32>> = vec![Vec::new(); last + 1];
        for (l, g) in layers.iter().enumerate() {
            for (i, v) in g.v.iter().enumerate() {
                let s = step(*v);
                if s <= last {
                    all[s].push((l * size + i) as u32);
                }
            }
        }
        all
    };
    let mut up: Vec<u32> = (0..(layers.len() * size) as u32).collect();
    let mut there = vec![false; layers.len() * size];
    let mut has_end = vec![false; layers.len() * size];
    for (l, x, y) in ends {
        if *x >= 0.0 && *y >= 0.0 && (*x as usize) < w && (*y as usize) < h {
            has_end[l * size + *y as usize * w + *x as usize] = true;
        }
    }
    let mut doubts = Vec::new();
    let mut at_line: Option<Vec<u32>> = None;
    let mut by_step: Vec<Vec<&Joint>> = vec![Vec::new(); last + 1];
    joints.iter().for_each(|j| {
        if let Some(s) = by_step.get_mut(step(j.sure as f32)) {
            s.push(j);
        }
    });
    let line = step(LINE);
    for (s, points) in order.iter().enumerate() {
        let level = 1.0 - s as f64 / STEPS as f64;
        if s > line && at_line.is_none() {
            at_line = Some(up.clone());
        }
        let is_doubt = (level - f64::from(LINE)).abs() < f64::from(UNSURE);
        let mut meet = |up: &mut Vec<u32>, a: u32, b: u32, at: usize| {
            let (a, b) = (find(up, a), find(up, b));
            if a == b {
                return;
            }
            let (ea, eb) = (has_end[a as usize], has_end[b as usize]);
            if ea && eb && is_doubt {
                let p = at % size;
                doubts.push(Doubt { layer: at / size, x: (p % w) as f64 + 0.5, y: (p / w) as f64 + 0.5, level, between: [a, b] });
            }
            let (low, high) = (a.min(b), a.max(b));
            up[high as usize] = low;
            has_end[low as usize] = ea || eb;
        };
        for p in points {
            let p = *p as usize;
            there[p] = true;
            let (l, i) = (p / size, p % size);
            let (x, y) = (i % w, i / w);
            let mut side = |q: usize| {
                if there[l * size + q] {
                    meet(&mut up, p as u32, (l * size + q) as u32, p);
                }
            };
            if x > 0 {
                side(i - 1);
            }
            if x + 1 < w {
                side(i + 1);
            }
            if y > 0 {
                side(i - w);
            }
            if y + 1 < h {
                side(i + w);
            }
        }
        for j in &by_step[s] {
            // The copper that stands around the hole on each layer.
            let mut first: Option<u32> = None;
            for l in 0..layers.len() {
                let around = (0..24).flat_map(|k| {
                    let (sin, cos) = (f64::from(k) * std::f64::consts::TAU / 24.0).sin_cos();
                    [0.5, 1.5, 2.5].map(|d| (j.x + (j.r + d) * cos, j.y + (j.r + d) * sin))
                });
                for (x, y) in around.chain([(j.x, j.y)]) {
                    if x < 0.0 || y < 0.0 || x as usize >= w || y as usize >= h {
                        continue;
                    }
                    let p = l * size + y as usize * w + x as usize;
                    if layers[l].v[p - l * size] > LINE {
                        match first {
                            None => first = Some(p as u32),
                            Some(f) => meet(&mut up, f, p as u32, p),
                        }
                    }
                }
            }
        }
    }
    let mut root = at_line.unwrap_or(up);
    (0..root.len()).for_each(|i| {
        let r = find(&mut root, i as u32);
        root[i] = r;
    });
    lonely(&mut root, &doubts, layers, ends);
    doubts.sort_by(|a, b| (a.level - 0.5).abs().total_cmp(&(b.level - 0.5).abs()));
    Nets { w, h, root, doubts }
}

/// A pad with a track that leads nowhere goes on somewhere: it gets the likeliest of its questions.
fn lonely(root: &mut [u32], doubts: &[Doubt], layers: &[&Gray], ends: &[(usize, f64, f64)]) {
    let (w, h) = (layers[0].w, layers[0].h);
    let mut pads: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    for (l, x, y) in ends.iter().filter(|(_, x, y)| *x >= 0.0 && *y >= 0.0 && (*x as usize) < w && (*y as usize) < h) {
        *pads.entry(root[l * w * h + *y as usize * w + *x as usize]).or_default() += 1;
    }
    // Which net each one has become a part of.
    let mut up: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    fn top(up: &std::collections::HashMap<u32, u32>, mut i: u32) -> u32 {
        while let Some(n) = up.get(&i) {
            i = *n;
        }
        i
    }
    let mut below: Vec<&Doubt> = doubts.iter().filter(|d| d.level <= f64::from(LINE)).collect();
    below.sort_by(|a, b| b.level.total_cmp(&a.level));
    for d in below {
        let [a, b] = d.between.map(|p| top(&up, root[p as usize]));
        let count = |n: u32| pads.get(&n).copied().unwrap_or(0);
        if a != b && (count(a) == 1 || count(b) == 1) {
            let (from, to) = if count(a) < count(b) { (a, b) } else { (b, a) };
            up.insert(from, to);
            *pads.entry(to).or_default() += count(from);
        }
    }
    if !up.is_empty() {
        root.par_iter_mut().for_each(|r| *r = top(&up, *r));
    }
}

impl Nets {
    /// No net at all.
    pub const NONE: u32 = u32::MAX;

    /// The net of the copper at a place, or near to it.
    pub fn at(&self, layers: &[&Gray], layer: usize, x: f64, y: f64, near: f64) -> Option<u32> {
        let r = near.ceil() as isize;
        let (cx, cy) = (x.floor() as isize, y.floor() as isize);
        let mut best: Option<(isize, u32)> = None;
        for dy in -r..=r {
            for dx in -r..=r {
                let (px, py) = (cx + dx, cy + dy);
                let d = dx * dx + dy * dy;
                if px < 0 || py < 0 || px as usize >= self.w || py as usize >= self.h || d as f64 > near * near + 1.0 {
                    continue;
                }
                let i = py as usize * self.w + px as usize;
                if layers[layer].v[i] > LINE && best.is_none_or(|b| d < b.0) {
                    best = Some((d, self.root[layer * self.w * self.h + i]));
                }
            }
        }
        best.map(|b| b.1)
    }

    pub fn of(&self, place: u32) -> u32 {
        self.root[place as usize]
    }

    /// Whether a place is copper for sure enough, for a layer.
    pub fn roots(&self, layer: usize) -> &[u32] {
        &self.root[layer * self.w * self.h..(layer + 1) * self.w * self.h]
    }

    /// How many points each net has.
    pub fn sizes(&self) -> std::collections::HashMap<u32, usize> {
        self.root.par_chunks(1 << 20).map(|c| {
            let mut out = std::collections::HashMap::new();
            c.iter().for_each(|r| *out.entry(*r).or_default() += 1);
            out
        }).reduce(std::collections::HashMap::new, |mut a, b| {
            b.into_iter().for_each(|(k, v)| *a.entry(k).or_default() += v);
            a
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_weak_bridge_is_a_doubt_and_a_strong_one_is_none() {
        let mut g = Gray::new(40, 5, 0.0);
        let row = |g: &mut Gray, from: usize, to: usize, v: f32| (from..to).for_each(|x| g.v[2 * 40 + x] = v);
        row(&mut g, 0, 10, 1.0);
        row(&mut g, 10, 12, 0.95);
        row(&mut g, 12, 20, 1.0);
        row(&mut g, 20, 22, 0.45);
        row(&mut g, 22, 30, 1.0);
        row(&mut g, 30, 32, 0.1);
        row(&mut g, 32, 40, 1.0);
        let ends = [3.5, 15.5, 25.5, 35.5].map(|x| (0, x, 2.5));
        let n = join(&[&g], &[], &ends);
        let net = |x: f64| n.at(&[&g], 0, x, 2.5, 0.0).unwrap();
        assert_eq!(net(3.5), net(15.5));
        assert_ne!(net(15.5), net(25.5));
        assert_ne!(net(25.5), net(35.5));
        assert_eq!(n.doubts.len(), 1);
        assert!((n.doubts[0].x - 20.5).abs() < 2.0 && n.doubts[0].level < 0.5);
    }
}

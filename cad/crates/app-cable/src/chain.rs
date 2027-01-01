//! A cable as a chain of short straight pieces that would rather be straight: it bends as little as its length allows, never tighter than it
//! may, and lies on what it touches. Solved with Newton's method, all pieces at once.
//!
//! Two ways to ask: [`Goal::Short`] pulls it as short as its smallest bend and the things in its way allow, [`Goal::Long`] keeps the length of
//! every span and finds the shape that a cable of that length takes by itself.
use crate::band::Band;
use crate::world::{Stand, Wall};
use kern_math::{Aabb3, Point3, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal { Short, Long }

/// What holds for the whole cable, in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// Half its thickness.
    pub r: f64,
    /// The smallest bend, measured at its middle.
    pub bend: f64,
    /// How far it stays away from everything.
    pub gap: f64,
    /// Which way and how strongly it is pulled down: its weight for each mm, divided by its stiffness. Zero if it does not sag.
    pub sag: Vec3,
}
impl Limits { /** From its middle to the next surface. */ pub fn clear(&self) -> f64 { self.r + self.gap } }

/// The place of a cable between two or more points that hold it.
#[derive(Clone, Debug)]
pub struct Chain {
    pub x: Vec<Point3>,
    /// The nodes that are held; the first and the last one always are.
    pub held: Vec<usize>,
    /// How long one piece is, for each span between two that are held.
    pub h: Vec<f64>,
    /// Which way it leaves the first point, and which way it comes into the last one. `None` where it is free.
    pub ends: [Option<Vec3>; 2],
    /// How far each held point is from the next surface, as far as that is less than the clearance: nearby less is asked for.
    pub low: Vec<f64>,
    pull: Vec<f64>,
    push: Vec<f64>,
}

/// How a chain came out.
#[derive(Clone, Copy, Debug, Default)]
pub struct Settled { /** It came to rest. */ pub still: bool, pub steps: usize }

struct Asked<'a> { stand: &'a Stand<'a>, needs: Vec<f64>, tight: f64, pull: f64, wall: f64, tension: f64, sag: Vec3 }

/// Where a cable is worst.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tight { /** From the skin of the cable to the surface; below zero it is caught. */ pub gap: f64, /** What is missing to the distance it should keep there. */ pub lacks: f64, pub at: Point3, pub node: usize, pub body: usize }

fn outer(m: &mut Band, i: usize, j: usize, k: f64, u: Vec3, cross: f64) {
    // k * u uᵀ + cross * (1 - u uᵀ)
    let u = [u.x, u.y, u.z];
    for a in 0..3 { for b in 0..3 { m.add(3 * i + a, 3 * j + b, (k - cross) * u[a] * u[b] + if a == b { cross } else { 0.0 }); } }
}
fn force(m: &mut Band, i: usize, f: Vec3) { m.b[3 * i] += f.x; m.b[3 * i + 1] += f.y; m.b[3 * i + 2] += f.z; }

impl Chain {
    /// Along the given lines, one for each span. Every line begins where the one before it ended.
    pub fn along(lines: &[Vec<Point3>], ends: [Option<Vec3>; 2], piece: f64) -> Self {
        let (mut x, mut held, mut h) = (vec![], vec![0], vec![]);
        for l in lines {
            let long = length(l).max(1e-6);
            let n = ((long / piece).ceil() as usize).clamp(6, 400);
            let p = spread(l, n);
            if x.is_empty() { x.push(p[0]); }
            x.extend(&p[1..]);
            held.push(x.len() - 1);
            h.push(long / n as f64);
        }
        let n = x.len();
        Self { low: vec![f64::INFINITY; held.len()], x, held, h, ends, pull: vec![0.0; n], push: vec![0.0; n] }
    }
    pub fn length(&self) -> f64 { length(&self.x) }
    pub fn span(&self, s: usize) -> f64 { length(&self.x[self.held[s]..=self.held[s + 1]]) }
    pub fn bounds(&self) -> Aabb3 { Aabb3::from_points(self.x.iter().copied()) }
    /// Which way it runs at a node.
    pub fn way(&self, i: usize) -> Vec3 {
        let n = self.x.len();
        if i == 0 && let Some(d) = self.ends[0] { return d; }
        if i + 1 == n && let Some(d) = self.ends[1] { return d; }
        (self.x[(i + 1).min(n - 1)] - self.x[i.saturating_sub(1)]).normalized().unwrap_or(Vec3::Z)
    }
    /// The length of every piece of a span, for [`Goal::Long`].
    pub fn set_span(&mut self, s: usize, long: f64) { self.h[s] = long / (self.held[s + 1] - self.held[s]) as f64; }
    fn piece(&self) -> Vec<f64> { let mut out = Vec::with_capacity(self.x.len()); for (s, w) in self.held.windows(2).enumerate() { out.extend(std::iter::repeat_n(self.h[s], w[1] - w[0])); } out }

    /// What distance from its middle to a surface is asked for at each node: less where a point that holds it is close to something itself.
    pub fn needs(&self, l: &Limits) -> Vec<f64> {
        let mut out = vec![l.clear(); self.x.len()];
        for (k, s) in self.held.windows(2).enumerate() {
            let h = self.h[k];
            for i in s[0]..=s[1] {
                let (a, b) = ((i - s[0]) as f64 * h, (s[1] - i) as f64 * h);
                // it can not leave a face it runs along faster than it bends
                let up = |s: f64| (0.7 * s).min(s * s / (2.6 * l.bend.max(1e-3)));
                out[i] = out[i].min(self.low[k] + up(a)).min(self.low[k + 1] + up(b));
            }
        }
        out
    }
    /// Measures how close the points that hold it are to the things around.
    pub fn look(&mut self, l: &Limits, stand: &Stand) { for (k, i) in self.held.iter().enumerate() { self.low[k] = stand.nearest(self.x[*i], l.clear()).map_or(f64::INFINITY, |w| w.d - 1e-3); } }

    /// What it would rather not be, summed up, and everything it touches: of two shapes the one with less is nearer to rest.
    fn unrest(&self, k: &Asked, touched: &mut Vec<(usize, Wall, f64)>) -> f64 {
        let n = self.x.len();
        let h = self.piece();
        let mut e = 0.0;
        for i in 0..n {
            let (v, wide) = self.turn(i, &h);
            let f = (self.push[i] + 40.0 / wide * (v - k.tight * wide)).max(0.0);
            e += 0.5 * v * v / wide + (f * f - self.push[i] * self.push[i]) * wide / 80.0;
        }
        for i in 0..n - 1 { let d = self.x[i + 1].dist(self.x[i]) - h[i]; e += 0.5 * k.pull * d * d + self.pull[i] * d + k.tension * (d + h[i]); }
        if k.sag != Vec3::ZERO { for i in 1..n - 1 { e -= k.sag.dot(self.x[i]) * 0.5 * (h[i - 1] + h[i]); } }
        touched.clear();
        if !k.stand.is_empty() {
            let mut walls = vec![];
            for i in 1..n - 1 {
                walls.clear();
                k.stand.walls(self.x[i], k.needs[i], &mut walls);
                for w in &walls { let deep = k.needs[i] - w.d; if deep > 0.0 { e += 0.5 * k.wall * deep * deep; touched.push((i, *w, deep)); } }
            }
        }
        e
    }
    /// What the turns from one node to another cost with pieces of these lengths.
    fn turned(&self, from: usize, to: usize, h: &[f64], tight: f64) -> f64 {
        (from..=to).map(|i| { let (v, wide) = self.turn(i, h); let f = (self.push[i] + 40.0 / wide * (v - tight * wide)).max(0.0); 0.5 * v * v / wide + (f * f - self.push[i] * self.push[i]) * wide / 80.0 }).sum()
    }
    fn means(&mut self) { for (s, w) in self.held.windows(2).enumerate() { self.h[s] = length(&self.x[w[0]..=w[1]]) / (w[1] - w[0]) as f64; } }

    /// Brings it to rest, in at most so many steps.
    pub fn settle(&mut self, goal: Goal, l: &Limits, stand: &Stand, rounds: usize) -> Settled {
        let n = self.x.len();
        let mut m = Band::new(3 * n);
        let cap = if stand.is_empty() { 0.1 * self.length() } else { (0.6 * l.clear()).max(0.2) };
        let tight = 1.0 / (1.015 * l.bend.max(1e-3));
        if goal == Goal::Short { self.means(); }
        let fine = self.h.iter().copied().fold(f64::MAX, f64::min).max(1e-6);
        let stiff = 1.0 / fine.powi(3);
        let mut k = Asked { stand, needs: self.needs(l), tight, pull: 30.0 * stiff, wall: 10.0 * stiff.min(64.0 / l.clear().powi(3)), tension: if goal == Goal::Short { 12.0 * tight * tight } else { 0.0 }, sag: if goal == Goal::Long { l.sag } else { Vec3::ZERO } };
        let mut touched = vec![];
        let mut unrest = self.unrest(&k, &mut touched);
        let (mut damp, mut full, mut calm) = (0.0f64, true, 0);
        for step in 0..rounds {
            let h = self.piece();
            m.clear(stiff * (1e-9 + damp));
            // turns
            let turn = |m: &mut Band, push: f64, nodes: &[(usize, f64)], c: Vec3, wide: f64| {
                for (i, a) in nodes { force(m, *i, c * (-a / wide)); for (j, b) in nodes { outer(m, *i, *j, a * b / wide, Vec3::X, a * b / wide); } }
                let (v, k) = (c.norm(), 40.0 / wide);
                let f = push + k * (v - tight * wide);
                if f > 0.0 && let Some(u) = c.normalized() { for (i, a) in nodes { force(m, *i, u * (-a * f)); for (j, b) in nodes { outer(m, *i, *j, a * b * k, u, a * b * f / v); } } }
            };
            if let Some(d) = self.ends[0] { turn(&mut m, self.push[0], &[(1, 1.0 / h[0])], (self.x[1] - self.x[0]) * (1.0 / h[0]) - d, 0.5 * h[0]); }
            if let Some(d) = self.ends[1] { let b = h[n - 2]; turn(&mut m, self.push[n - 1], &[(n - 2, 1.0 / b)], d - (self.x[n - 1] - self.x[n - 2]) * (1.0 / b), 0.5 * b); }
            for i in 1..n - 1 {
                let (a, b) = (1.0 / h[i - 1], 1.0 / h[i]);
                turn(&mut m, self.push[i], &[(i - 1, a), (i, -a - b), (i + 1, b)], (self.x[i + 1] - self.x[i]) * b - (self.x[i] - self.x[i - 1]) * a, 0.5 * (h[i - 1] + h[i]));
            }
            // the pieces of a span share one length, so what a longer one would do to the turns pulls at all of them
            let mut pulled = vec![k.tension; n - 1];
            if goal == Goal::Short { for (s, w) in self.held.windows(2).enumerate() { let d = 1e-5 * self.h[s]; let at = |by: f64| { let mut h = h.clone(); for v in &mut h[w[0]..w[1]] { *v += by; } self.turned(w[0], w[1], &h, tight) }; let more = (at(d) - at(-d)) / (2.0 * d) / (w[1] - w[0]) as f64; for p in &mut pulled[w[0]..w[1]] { *p += more; } } }
            // how long each piece is
            for i in 0..n - 1 {
                let e = self.x[i + 1] - self.x[i];
                let Some(u) = e.normalized() else { continue };
                let v = e.norm();
                let f = k.pull * (v - h[i]) + self.pull[i] + pulled[i];
                force(&mut m, i, u * f);
                force(&mut m, i + 1, u * -f);
                // pushed together it gives way to the side. That is only left in while the whole still stands firm
                let c = if full { f } else { f.max(0.0) } / v;
                for (a, b, s) in [(i, i, 1.0), (i + 1, i + 1, 1.0), (i, i + 1, -1.0), (i + 1, i, -1.0)] { outer(&mut m, a, b, s * k.pull, u, s * c); }
            }
            if k.sag != Vec3::ZERO { for i in 1..n - 1 { force(&mut m, i, k.sag * (0.5 * (h[i - 1] + h[i]))); } }
            for (i, w, deep) in &touched { force(&mut m, *i, w.n * (k.wall * deep)); outer(&mut m, *i, *i, k.wall, w.n, 0.0); }
            for i in &self.held { for a in 0..3 { m.hold(3 * i + a); } }
            if !(if goal == Goal::Short { self.shrink(&mut m, k.pull) } else { m.solve() }) { if full { full = false; } else { damp = (damp * 4.0).max(1e-2); } continue; }
            full = true;
            let d: Vec<Vec3> = (0..n).map(|i| Vec3::new(m.b[3 * i], m.b[3 * i + 1], m.b[3 * i + 2])).collect();
            let most = d.iter().map(|v| v.norm()).fold(0.0, f64::max);
            // a piece that turns far in one step would get longer by it
            let swing = d.windows(2).zip(&h).map(|(d, h)| d[0].dist(d[1]) / h).fold(0.0, f64::max);
            let mut part = (cap / most.max(1e-300)).min(0.5 / swing.max(1e-300)).min(1.0);
            let (x, lens) = (self.x.clone(), self.h.clone());
            let mut next = vec![];
            let mut took = false;
            for _ in 0..7 {
                for ((x, o), v) in self.x.iter_mut().zip(&x).zip(&d) { *x = *o + *v * part; }
                if goal == Goal::Short { self.means(); }
                let e = self.unrest(&k, &mut next);
                if e <= unrest + 1e-12 * unrest.abs() { calm = if unrest - e < 1e-7 * unrest.abs() { calm + 1 } else { 0 }; unrest = e; took = true; break; }
                part *= 0.4;
            }
            if took { std::mem::swap(&mut touched, &mut next); damp = if part < 0.1 { (damp * 3.0).max(1e-4) } else { damp * 0.3 }; }
            else { (self.x, self.h) = (x, lens); calm += 1; damp = (damp * 10.0).max(1e-4); }
            let gone = most * part;
            if gone < 0.03 * fine || calm > 1 {
                // what still gives way gets pushed harder
                let h = self.piece();
                let lim = 1e3 * tight * tight;
                let mut more = 0.0f64;
                if goal == Goal::Long { for i in 0..n - 1 { let e = (self.x[i + 1] - self.x[i]).norm() - h[i]; more = more.max(e.abs() / h[i]); self.pull[i] = (self.pull[i] + k.pull * e).clamp(-lim, lim); } }
                for i in 0..n { let (v, wide) = self.turn(i, &h); let was = self.push[i]; self.push[i] = (was + 40.0 / wide * (v - tight * wide)).clamp(0.0, 30.0 * tight); if self.push[i] > was { more = more.max((v / (tight * wide) - 1.0) * 0.1); } }
                if (gone < 3e-3 * fine || calm > 1) && more < 5e-4 { return Settled { still: true, steps: step + 1 }; }
                k.needs = self.needs(l);
                unrest = self.unrest(&k, &mut touched);
                if calm > 6 { return Settled { still: false, steps: step + 1 }; }
            }
        }
        Settled { still: false, steps: rounds }
    }
    /// Solves with the length of the pieces of each span as one more unknown, so that it gets shorter in a few steps and not in hundreds.
    fn shrink(&self, m: &mut Band, k: f64) -> bool {
        if !m.factor() { return false; }
        let mut b = std::mem::take(&mut m.b);
        m.with(&mut b);
        let (spans, n) = (self.h.len(), self.x.len());
        let g: Vec<Vec<f64>> = (0..spans).map(|s| {
            let mut g = vec![0.0; 3 * n];
            for i in self.held[s]..self.held[s + 1] { let u = (self.x[i + 1] - self.x[i]).normalized().unwrap_or(Vec3::ZERO); for (j, s) in [(i, -1.0), (i + 1, 1.0)] { g[3 * j] += s * u.x; g[3 * j + 1] += s * u.y; g[3 * j + 2] += s * u.z; } }
            for i in &self.held { g[3 * i..3 * i + 3].fill(0.0); }
            g
        }).collect();
        let z: Vec<Vec<f64>> = g.iter().map(|g| { let mut z = g.clone(); m.with(&mut z); z }).collect();
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let mut c: Vec<Vec<f64>> = (0..spans).map(|s| { let mut r: Vec<f64> = (0..spans).map(|t| -dot(&g[s], &z[t])).collect(); r[s] += (self.held[s + 1] - self.held[s]) as f64 / k * (1.0 + 1e-6); r.push(dot(&g[s], &b)); r }).collect();
        for i in 0..spans {
            let Some(p) = (i..spans).max_by(|p, q| c[*p][i].abs().total_cmp(&c[*q][i].abs())) else { break };
            c.swap(i, p);
            if c[i][i].abs() < 1e-300 { m.b = b; return true; }
            for r in 0..spans { if r != i { let q = c[r][i] / c[i][i]; for j in i..=spans { c[r][j] -= q * c[i][j]; } } }
        }
        for s in 0..spans { let y = c[s][spans] / c[s][s]; for (b, z) in b.iter_mut().zip(&z[s]) { *b += y * z; } }
        m.b = b;
        true
    }
    /// Forgets how hard it was pushed: for a new question about the same chain.
    pub fn ease(&mut self) { self.pull.fill(0.0); self.push.fill(0.0); }
    /// How much it turns at a node, and over which length.
    fn turn(&self, i: usize, h: &[f64]) -> (f64, f64) {
        let n = self.x.len();
        if i == 0 { return self.ends[0].map_or((0.0, 0.5 * h[0]), |d| (((self.x[1] - self.x[0]) * (1.0 / h[0]) - d).norm(), 0.5 * h[0])); }
        if i + 1 == n { let b = h[n - 2]; return self.ends[1].map_or((0.0, 0.5 * b), |d| ((d - (self.x[n - 1] - self.x[n - 2]) * (1.0 / b)).norm(), 0.5 * b)); }
        (((self.x[i + 1] - self.x[i]) * (1.0 / h[i]) - (self.x[i] - self.x[i - 1]) * (1.0 / h[i - 1])).norm(), 0.5 * (h[i - 1] + h[i]))
    }
    /// The tightest bend, looked at over three pieces so that one node alone does not decide, and where it is.
    pub fn bend(&self) -> (f64, usize) {
        let h = self.piece();
        let t: Vec<(f64, f64)> = (0..self.x.len()).map(|i| self.turn(i, &h)).collect();
        let (mut worst, mut at) = (0.0, 0);
        for i in 0..t.len() { let w = &t[i.saturating_sub(1)..(i + 2).min(t.len())]; let k = w.iter().map(|t| t.0).sum::<f64>() / w.iter().map(|t| t.1).sum::<f64>(); if k > worst { (worst, at) = (k, i); } }
        (if worst > 1e-9 { 1.0 / worst } else { f64::INFINITY }, at)
    }
    /// How much longer its pieces are than they should be, as a share: above zero it is pulled.
    pub fn strain(&self) -> f64 { (0..self.held.len() - 1).map(|s| self.span(s) / (self.h[s] * (self.held[s + 1] - self.held[s]) as f64) - 1.0).fold(0.0, f64::max) }
    /// The place where it is nearest to something, judged by what is asked for there.
    pub fn tightest(&self, l: &Limits, stand: &Stand) -> Option<Tight> {
        let (needs, mut walls, mut worst) = (self.needs(l), vec![], None::<Tight>);
        for (i, need) in needs.iter().enumerate() {
            if self.held.contains(&i) { continue; }
            walls.clear();
            stand.walls(self.x[i], *need, &mut walls);
            for w in &walls { let lacks = need - w.d; if worst.is_none_or(|b| lacks > b.lacks) { worst = Some(Tight { gap: w.d - l.r.min(*need), lacks, at: self.x[i], node: i, body: w.body }); } }
        }
        worst
    }
}

pub fn length(p: &[Point3]) -> f64 { p.windows(2).map(|w| w[0].dist(w[1])).sum() }
/// `n + 1` points along a line, all equally far from each other along it.
pub fn spread(p: &[Point3], n: usize) -> Vec<Point3> {
    let all = length(p);
    let (mut out, mut i, mut gone) = (Vec::with_capacity(n + 1), 0, 0.0);
    for k in 0..=n {
        let want = all * k as f64 / n as f64;
        while i + 2 < p.len() && gone + p[i].dist(p[i + 1]) < want { gone += p[i].dist(p[i + 1]); i += 1; }
        let d = p[i].dist(p[(i + 1).min(p.len() - 1)]);
        out.push(if k == n { p[p.len() - 1] } else if d > 0.0 { p[i].lerp(p[i + 1], ((want - gone) / d).clamp(0.0, 1.0)) } else { p[i] });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::World;
    use std::f64::consts::PI;

    fn free() -> World { World::default() }
    fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }
    fn limits(bend: f64) -> Limits { Limits { r: 2.0, bend, gap: 1.0, sag: Vec3::ZERO } }

    #[test]
    fn a_quarter_turn_is_two_straights_and_an_arc() {
        let w = free();
        let s = w.stand(&[], Aabb3::EMPTY);
        // from (0,0) along x to (100,80) along y: 100-20 + 80-20 + a quarter of a circle of 20
        let mut c = Chain::along(&[vec![v(0.0, 0.0, 0.0), v(90.0, 0.0, 0.0), v(100.0, 80.0, 0.0)]], [Some(Vec3::X), Some(Vec3::Y)], 1.5);
        println!("{} nodes {:?}", c.x.len(), c.h); let r = c.settle(Goal::Short, &limits(20.0), &s, 400);
        // the shortest way is not along the corner, so by hand it is shorter than that: straight pieces only where the ends ask for them
        let corner = 80.0 + 60.0 + 20.0 * PI / 2.0;
        println!("{r:?} {} {corner} {:?}", c.length(), c.bend());
        assert!(r.still && c.length() < corner && c.bend().0 > 19.8);
        // two arcs and the straight line between them, worked out by hand (Dubins)
        let (c1, c2, r0) = (v(0.0, 20.0, 0.0), v(80.0, 80.0, 0.0), 20.0);
        let d = c1.dist(c2);
        let a = ((c2 - c1).y / d).asin();
        let hand = d + r0 * a + r0 * (PI / 2.0 - a);
        println!("by hand {hand}");
        assert!((c.length() / hand - 1.0).abs() < 0.01, "{} {hand}", c.length());
    }

    /// Up out of a plug, over and down again onto a board: two arcs that turn against each other.
    #[test]
    fn over_and_down_again() {
        let w = free();
        let s = w.stand(&[], Aabb3::EMPTY);
        for piece in [0.4, 0.8, 1.25] {
            let mut c = Chain::along(&[vec![v(0.0, 0.0, 13.6), v(0.0, 0.0, 19.6), v(0.0, 21.0, 9.0), v(0.0, 27.0, 9.0)]], [Some(Vec3::Z), Some(Vec3::Y)], piece);
            let r = c.settle(Goal::Short, &limits(7.5), &s, 250);
            // by hand: the line that touches both circles on opposite sides
            let (d, r0) = (v(0.0, 19.5, 2.9), 7.5);
            let down = (2.0 * r0 / d.norm()).asin() - (d.z / d.norm()).asin();
            let hand = (d.norm2() - 4.0 * r0 * r0).sqrt() + r0 * (PI / 2.0 + down) + r0 * down;
            println!("{r:?} {} by hand {hand} {:?}", c.length(), c.bend());
            assert!(r.still && (c.length() / hand - 1.0).abs() < 0.01 && c.bend().0 > 7.5);
        }
    }

    #[test]
    fn a_bow_has_the_form_that_euler_found() {
        let w = free();
        let s = w.stand(&[], Aabb3::EMPTY);
        // both ends look up, 1 apart: a bow of a length where the ends push by themselves
        let mut c = Chain::along(&[vec![v(0.0, 0.0, 0.0), v(0.0, 0.0, 60.0), v(60.0, 0.0, 60.0), v(60.0, 0.0, 0.0)]], [Some(Vec3::Z), Some(-Vec3::Z)], 1.0);
        c.set_span(0, 60.0 * PI / 2.0);
        let r = c.settle(Goal::Long, &limits(5.0), &s, 400);
        // half a circle fits exactly, and nothing bends less over the same turn
        println!("{r:?} {} {:?} {}", c.length(), c.bend(), c.strain());
        assert!(r.still && (c.bend().0 / 30.0 - 1.0).abs() < 0.01);
        assert!((c.length() - 60.0 * PI / 2.0).abs() < 0.05);
    }

    #[test]
    fn a_circle_of_its_own_length() {
        // three quarters of a circle from one end to the other
        let w = free();
        let s = w.stand(&[], Aabb3::EMPTY);
        let r = 25.0;
        let line = vec![v(0.0, 0.0, 0.0), v(30.0, -5.0, 0.0), v(30.0, 40.0, 0.0), v(-20.0, 45.0, 0.0), v(-r, r, 0.0)];
        let mut c = Chain::along(&[line], [Some(Vec3::X), Some(-Vec3::Y)], 1.0);
        c.set_span(0, 1.5 * PI * r);
        let q = c.settle(Goal::Long, &limits(5.0), &s, 600);
        let off = c.x.iter().map(|p| (p.dist(v(0.0, r, 0.0)) - r).abs()).fold(0.0, f64::max);
        println!("{q:?} off {off}");
        assert!(q.still && off < 0.05);
    }
}

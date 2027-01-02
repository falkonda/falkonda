//! Lays the pieces of a skin flat, all at once, so that both sides of every seam come out equally long.
use crate::cut::{Piece, pieces};
use crate::relax::{Aim, Flat, Law, Pair, Rest, round};
use crate::skin::{Skin, Tri, long};
use kern_math::{Vec2, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;

/// Which way the thread, the grain or the spine of a hide runs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Thread { /** Along each piece, where it is longest. */ #[default] Long, /** As a direction in space says in the middle of each piece. */ Way(Vec3) }
/// What it is cut from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stuff {
    pub law: Law,
    /// So far it stretches or gives way without trouble, as a part of its length, and so far it can be pulled slanted, in radians.
    pub give: f64, pub lean: f64,
    /// How far the middle of it lies from the shape: half its thickness outside, less than zero for a lining.
    pub off: f64,
    pub thread: Thread,
    /// The thread is turned by this, radians.
    pub turn: f64,
}
/// What happens to the stuff at a place once it lies on the shape.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Strain { /** The longest and the shortest a step becomes: 0.02 is 2 % longer. */ pub most: f64, pub least: f64, /** Along the thread and across it. */ pub along: f64, pub across: f64, /** How far thread and weft are from square, radians. */ pub slant: f64 }
impl Strain {
    fn of([a, b, c, d]: [f64; 4]) -> Self {
        let det = (a * d - b * c).abs().max(1e-300);
        let (s, t) = (0.5 * (a * a + b * b + c * c + d * d), det);
        let r = (s * s - t * t).max(0.0).sqrt();
        let (big, small) = ((s + r).sqrt(), (s - r).max(1e-300).sqrt());
        Self { most: 1.0 / small - 1.0, least: 1.0 / big - 1.0, along: (a * a + b * b).sqrt() / det - 1.0, across: (c * c + d * d).sqrt() / det - 1.0, slant: ((a * c + b * d).abs() / det).atan() }
    }
    fn add(&mut self, o: &Self, k: f64) { self.most += o.most * k; self.least += o.least * k; self.along += o.along * k; self.across += o.across * k; self.slant += o.slant * k; }
    /// The larger of stretching and giving way, with its sign.
    pub fn worst(&self, s: &Stuff) -> f64 { let (a, b) = if s.law.even { (self.most, self.least) } else { (self.along, self.across) }; if a.abs() >= b.abs() { a } else { b } }
    /// How much of what the stuff can take is used up: more than 1 is too much.
    pub fn load(&self, s: &Stuff) -> f64 { let w = self.worst(s).abs() / s.give.max(1e-6); if s.law.even { w } else { w.max(self.slant / s.lean.max(1e-6)) } }
}
/// A piece as it lies flat.
#[derive(Clone, Debug)]
pub struct Laid {
    pub piece: Piece,
    /// Where each of its corners lies, the thread along y, seen from outside. Empty while it cannot lie flat.
    pub at: Vec<Vec2>,
    pub strain: Vec<Strain>,
    pub area: f64,
    /// It lies over itself somewhere.
    pub over: bool,
    /// What stretching it costs, about the square of the usual stretch times the area.
    pub cost: f64,
}
impl Laid {
    pub fn lies(&self) -> bool { !self.at.is_empty() }
    pub fn load(&self, s: &Stuff) -> f64 { heavy(self.at.len(), self.piece.tri.iter().map(|t| { let [a, b, c] = t.v.map(|v| self.at[v as usize]); (t.v, (b - a).cross(c - a).abs()) }), |v| self.strain[v].load(s)) }
    pub fn peak(&self, s: &Stuff) -> f64 { self.strain.iter().map(|x| x.load(s)).fold(0.0, f64::max) }
}
/// What is not exceeded on more than half a hundredth of the area. Where a seam ends within a piece or has a corner the stretch grows the closer
/// one looks, on a spot as small as a stitch. But nowhere may it be twice as much.
pub(crate) fn heavy(n: usize, tri: impl Iterator<Item = ([u32; 3], f64)>, load: impl Fn(usize) -> f64) -> f64 {
    let mut w = vec![0.0; n];
    for (t, a) in tri { for v in t { w[v as usize] += a; } }
    let mut l: Vec<(f64, f64)> = w.into_iter().enumerate().map(|(v, a)| (load(v), a)).collect();
    l.sort_by(|a, b| b.0.total_cmp(&a.0));
    let Some(top) = l.first().map(|l| l.0) else { return 0.0 };
    let mut left = 0.005 * l.iter().map(|l| l.1).sum::<f64>();
    l.iter().find(|q| { left -= q.1; left < 0.0 }).map_or(top, |q| q.0).max(0.5 * top)
}

/// The sides of a triangle as the stuff feels them.
fn rest(s: &Skin, t: &Tri, of: &[u32], off: f64) -> Rest {
    let p = [0, 1, 2].map(|k| s.at[of[t.v[k] as usize] as usize] + t.n[k] * off);
    let l = |a: usize, b: usize| long(p[a], p[b], t.n[a], t.n[b]).max(1e-9);
    Rest::new(t.v, l(0, 1), l(1, 2), l(2, 0))
}
/// What a direction in space becomes in the flat triangle, seen from its first side.
fn inside(s: &Skin, t: &Tri, of: &[u32], d: Vec3) -> Option<Vec2> {
    let [a, b, c] = t.v.map(|k| s.at[of[k as usize] as usize]);
    let n = (b - a).cross(c - a).normalized()?;
    let x = (b - a).normalized()?;
    let y = n.cross(x);
    Some(Vec2::new(d.dot(x), d.dot(y)))
}
fn turned(p: Vec2, w: f64) -> Vec2 { let (s, c) = w.sin_cos(); Vec2::new(p.x * c - p.y * s, p.x * s + p.y * c) }

/// One piece by itself, as even stuff. None if it is wrapped around or closed.
pub fn alone(s: &Skin, p: &Piece, off: f64, most: usize, stop: &(dyn Fn() -> bool + Sync)) -> Option<(Vec<Vec2>, Vec<Rest>)> { onward(s, p, off, most, None, stop) }
/// The same from where its corners lie about already, if no triangle is turned over there.
pub(crate) fn onward(s: &Skin, p: &Piece, off: f64, most: usize, from: Option<Vec<Vec2>>, stop: &(dyn Fn() -> bool + Sync)) -> Option<(Vec<Vec2>, Vec<Rest>)> {
    if !p.open { return None; }
    let tri: Vec<Rest> = p.tri.iter().map(|t| rest(s, t, &p.of, off)).collect();
    let at: Vec<Vec3> = p.of.iter().map(|i| s.at[*i as usize]).collect();
    let rims: Vec<Vec<u32>> = p.rims.iter().map(|r| r.iter().map(|r| r.a).collect()).collect();
    let good = |x: &Vec<Vec2>| p.tri.iter().zip(&tri).all(|(t, r)| { let [a, b, c] = t.v.map(|v| x[v as usize]); (b - a).cross(c - a) > 0.1 * r.area });
    let mut x = match from.filter(good) { Some(x) => x, None => round(at.len(), &tri, &rims, &at)? };
    Flat { law: Law::EVEN, tri: &tri, pairs: &[], aims: &[], at: &at }.relax(&mut x, most, stop);
    Some((x, tri))
}
pub(crate) fn strains(n: usize, tri: &[Rest], x: &[Vec2], rims: &[Vec<crate::cut::Rim>]) -> Vec<Strain> {
    let each: Vec<(Strain, Vec2)> = tri.iter().map(|t| (Strain::of(t.bent(x)), t.v.iter().fold(Vec2::ZERO, |s, v| s + x[*v as usize]) * (1.0 / 3.0))).collect();
    let (mut l, mut w) = (vec![Strain::default(); n], vec![0.0; n]);
    let mut around: Vec<Vec<u32>> = vec![vec![]; n];
    for (i, (t, (s, _))) in tri.iter().zip(&each).enumerate() { for v in t.v { l[v as usize].add(s, t.area); w[v as usize] += t.area; around[v as usize].push(i as u32); } }
    for (s, w) in l.iter_mut().zip(w) { let k: f64 = if w > 0.0 { 1.0 / w } else { 0.0 }; *s = Strain { most: s.most * k, least: s.least * k, along: s.along * k, across: s.across * k, slant: s.slant * k }; }
    // on the border all triangles lie on one side, so their mean is that of a place further in: a plane through them says what it is at the border
    for v in rims.iter().flatten().map(|r| r.a as usize) {
        let mut near: Vec<u32> = around[v].iter().flat_map(|i| tri[*i as usize].v).flat_map(|v| around[v as usize].iter().copied()).collect();
        near.sort_unstable();
        near.dedup();
        let a: f64 = near.iter().map(|i| tri[*i as usize].area).sum();
        let (mut m, mut mid) = (Vec2::ZERO, Strain::default());
        for i in &near { let k = tri[*i as usize].area / a; m = m + each[*i as usize].1 * k; mid.add(&each[*i as usize].0, k); }
        let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
        for i in &near { let (d, k) = (each[*i as usize].1 - m, tri[*i as usize].area / a); xx += k * d.x * d.x; xy += k * d.x * d.y; yy += k * d.y * d.y; }
        let det = xx * yy - xy * xy;
        if near.len() < 5 || det < 1e-3 * (xx + yy) * (xx + yy) { continue; }
        let d = x[v] - m;
        let (gx, gy) = ((yy * d.x - xy * d.y) / det, (xx * d.y - xy * d.x) / det);
        let mut out = mid;
        for i in &near { let q = each[*i as usize].1 - m; out.add(&each[*i as usize].0, tri[*i as usize].area / a * (q.x * gx + q.y * gy)); }
        // measured on a band of a ball: the plane says as much too much as the mean says too little
        let old = std::mem::take(&mut l[v]);
        out.slant = out.slant.max(0.0);
        for s in [old, out] { l[v].add(&s, 0.5); }
    }
    l
}
/// How far the thread is from where it should run, radians.
fn astray(s: &Skin, p: &Piece, tri: &[Rest], x: &[Vec2], how: &Stuff, first: bool) -> f64 {
    let up = std::f64::consts::FRAC_PI_2 + how.turn;
    if let Thread::Way(d) = how.thread {
        let (mut sum, mut all) = (Vec2::ZERO, 0.0);
        for (t, r) in p.tri.iter().zip(tri) { if let Some(q) = inside(s, t, &p.of, d) { let j = r.bent(x); sum = sum + Vec2::new(j[0] * q.x + j[1] * q.y, j[2] * q.x + j[3] * q.y) * r.area; all += r.area; } }
        if sum.norm() > 0.15 * all { return up - sum.y.atan2(sum.x); }
    }
    if !first { return 0.0; }
    // the narrowest box around it
    let h = app_nest::nest::hull(x);
    let mut best = (f64::INFINITY, 0.0);
    for i in 0..h.len() {
        let Some(d) = (h[(i + 1) % h.len()] - h[i]).normalized() else { continue };
        let (mut a, mut b) = ((f64::INFINITY, f64::NEG_INFINITY), (f64::INFINITY, f64::NEG_INFINITY));
        for p in &h { let (u, v) = (p.dot(d), d.cross(*p)); a = (a.0.min(u), a.1.max(u)); b = (b.0.min(v), b.1.max(v)); }
        let (w, h) = (a.1 - a.0, b.1 - b.0);
        if w * h < best.0 * (1.0 - 1e-6) { let along = d.y.atan2(d.x); best = (w * h, if w >= h { along } else { along + std::f64::consts::FRAC_PI_2 }); }
    }
    // along the longest straight side, if one runs that way: waves far too small to be seen do not count
    let size = h.iter().fold(0.0f64, |m, p| m.max(p.dist(h[0])));
    let mut side = (0.25 * size, best.1);
    for q in 0..4 {
        let d = Vec2::new((best.1 + q as f64 * std::f64::consts::FRAC_PI_2).cos(), (best.1 + q as f64 * std::f64::consts::FRAC_PI_2).sin());
        let low = h.iter().map(|p| d.cross(*p)).fold(f64::INFINITY, f64::min);
        let on = || h.iter().filter(|p| d.cross(**p) < low + 3e-3 * size);
        let (Some(a), Some(b)) = (on().min_by(|a, b| a.dot(d).total_cmp(&b.dot(d))), on().max_by(|a, b| a.dot(d).total_cmp(&b.dot(d)))) else { continue };
        if a.dist(*b) > side.0 { side = (a.dist(*b), (*b - *a).y.atan2((*b - *a).x) - q as f64 * std::f64::consts::FRAC_PI_2); }
    }
    // the shorter turn: up and down are the same
    let t = up - side.1;
    t - (t / std::f64::consts::PI).round() * std::f64::consts::PI
}

/// All pieces at once. `open` tells which lines of the skin are seams.
pub fn lay(s: &Skin, open: &[bool], how: &Stuff, stop: &(dyn Fn() -> bool + Sync)) -> Vec<Laid> {
    let all = pieces(s, open);
    let flat: Vec<Option<(Vec<Vec2>, Vec<Rest>)>> = all.par_iter().map(|p| alone(s, p, how.off, 200, stop)).collect();
    // everything that lies flat stands in one list
    let (mut x, mut tri, mut at, mut from): (Vec<Vec2>, Vec<Rest>, Vec<Vec3>, Vec<usize>) = (vec![], vec![], vec![], vec![]);
    let mut sides: HashMap<(u32, u32), Vec<([u32; 2], f64)>> = HashMap::new();
    for (p, f) in all.iter().zip(&flat) {
        from.push(x.len());
        let Some((y, t)) = f else { continue };
        let k = x.len() as u32;
        let w = astray(s, p, t, y, how, true);
        x.extend(y.iter().map(|q| turned(*q, w)));
        at.extend(p.of.iter().map(|i| s.at[*i as usize]));
        for (r, q) in t.iter().zip(&p.tri) {
            tri.push(Rest { v: r.v.map(|v| v + k), ..*r });
            for i in 0..3 {
                let (a, b) = (q.v[i], q.v[(i + 1) % 3]);
                let e = crate::skin::key(p.of[a as usize], p.of[b as usize]);
                if s.on.get(&e).is_some_and(|l| open.get(*l as usize).copied().unwrap_or(false)) {
                    let (g, h) = (s.at[e.0 as usize] + q.n[if p.of[a as usize] == e.0 { i } else { (i + 1) % 3 }] * how.off, s.at[e.1 as usize] + q.n[if p.of[a as usize] == e.0 { (i + 1) % 3 } else { i }] * how.off);
                    let (ng, nh) = if p.of[a as usize] == e.0 { (q.n[i], q.n[(i + 1) % 3]) } else { (q.n[(i + 1) % 3], q.n[i]) };
                    sides.entry(e).or_default().push((if p.of[a as usize] == e.0 { [a + k, b + k] } else { [b + k, a + k] }, long(g, h, ng, nh).max(1e-9)));
                }
            }
        }
    }
    let mean = tri.iter().map(|t| t.area).sum::<f64>() / tri.len().max(1) as f64;
    let mut pairs: Vec<((u32, u32), Pair)> = sides.into_iter().filter(|(_, l)| l.len() == 2).map(|(e, l)| {
        // around a sharp rim thick stuff is longer on one side than on the other. What is sewn together has to be equally long all the same
        let long = 0.5 * (l[0].1 + l[1].1);
        (e, Pair { a: l[0].0, b: l[1].0, la: long, lb: long, area: mean })
    }).collect();
    pairs.sort_by_key(|p| p.0);
    let pairs: Vec<Pair> = pairs.into_iter().map(|p| p.1).collect();
    let range = |i: usize| from[i]..from.get(i + 1).copied().unwrap_or(x.len());
    let ranges: Vec<std::ops::Range<usize>> = (0..all.len()).map(range).collect();
    let mut tilt = vec![0.0; all.len()];
    for round in 0..3 {
        if x.is_empty() || stop() { break; }
        let aims: Vec<Aim> = ranges.iter().zip(&tilt).filter(|(r, _)| !r.is_empty()).filter_map(|(r, w)| {
            let l = &x[r.clone()];
            let c = l.iter().fold(Vec2::ZERO, |s, p| s + *p) * (1.0 / l.len() as f64);
            let far = |k: f64| (0..l.len()).max_by(|a, b| { let f = |i: usize| k * l[i].y - 2.0 * (l[i].x - c.x).abs(); f(*a).total_cmp(&f(*b)) });
            let (a, b) = (far(-1.0)?, far(1.0)?);
            let d = l[b] - l[a];
            let size = tri.iter().filter(|t| r.contains(&(t.v[0] as usize))).map(|t| t.area).sum::<f64>();
            (a != b).then(|| { let n = turned(d.normalized().unwrap_or(Vec2::new(0.0, 1.0)).perp(), *w); Aim { a: (r.start + a) as u32, b: (r.start + b) as u32, n, off: 0.0, w: 10.0 * size / d.norm2().max(1e-12) } })
        }).collect();
        Flat { law: how.law, tri: &tri, pairs: &pairs, aims: &aims, at: &at }.relax(&mut x, 200, stop);
        // the thread is where it should be
        let mut off = 0.0f64;
        for (i, (p, f)) in all.iter().zip(&flat).enumerate() { if let Some((_, t)) = f { tilt[i] = astray(s, p, t, &x[ranges[i].clone()], how, false); off = off.max(tilt[i].abs()); if how.law.even { for q in &mut x[ranges[i].clone()] { *q = turned(*q, tilt[i]); } } } }
        if how.law.even || off < 2e-3 || round == 2 { break; }
    }
    all.into_par_iter().zip(flat).enumerate().map(|(i, (piece, f))| {
        let Some((_, t)) = f else { return Laid { area: piece.tri.iter().map(|t| rest(s, t, &piece.of, how.off).area).sum(), piece, at: vec![], strain: vec![], over: false, cost: f64::INFINITY } };
        let mut at = x[ranges[i].clone()].to_vec();
        if how.law.even { let w = astray(s, &piece, &t, &at, how, true); for q in &mut at { *q = turned(*q, w); } }
        // its corner lies in the beginning
        let lo = at.iter().fold(Vec2::new(f64::INFINITY, f64::INFINITY), |a, p| a.min(*p));
        for p in &mut at { *p = *p - lo; }
        let cost = t.iter().map(|r| { let s = Strain::of(r.bent(&at)); r.area * (s.most * s.most + s.least * s.least) }).sum();
        Laid { strain: strains(at.len(), &t, &at, &piece.rims), area: t.iter().map(|t| t.area).sum(), over: overlaps(&piece, &at), piece, at, cost }
    }).collect()
}

/// Whether the border of a flat piece crosses itself.
pub fn overlaps(p: &Piece, at: &[Vec2]) -> bool {
    let l: Vec<(Vec2, Vec2, u32, u32)> = p.rims.iter().flatten().map(|r| (at[r.a as usize], at[r.b as usize], r.a, r.b)).collect();
    let Some(wide) = l.iter().map(|s| (s.1.x - s.0.x).abs()).reduce(f64::max) else { return false };
    let mut o: Vec<usize> = (0..l.len()).collect();
    let left = |i: usize| l[i].0.x.min(l[i].1.x);
    o.sort_by(|a, b| left(*a).total_cmp(&left(*b)));
    for (k, i) in o.iter().enumerate() {
        let (a, b, ia, ib) = l[*i];
        for j in &o[k + 1..] {
            if left(*j) > a.x.max(b.x) || left(*j) > left(*i) + wide { break; }
            let (c, d, ic, id) = l[*j];
            if ia == ic || ia == id || ib == ic || ib == id || a.y.max(b.y) < c.y.min(d.y) || c.y.max(d.y) < a.y.min(b.y) { continue; }
            let s = |p: Vec2, q: Vec2, r: Vec2| (q - p).cross(r - p);
            if s(a, b, c) * s(a, b, d) < 0.0 && s(c, d, a) * s(c, d, b) < 0.0 { return true; }
        }
    }
    false
}

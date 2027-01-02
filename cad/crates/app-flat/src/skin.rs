//! The skin that is laid flat, as triangles that know which way the true surface looks at their corners. So lengths are those on the
//! surface and not those of straight chords, and what can be unrolled comes out exact.
use kern_math::Vec3;
use std::collections::{HashMap, HashSet};

/// What comes in: the triangles of the chosen faces, and the lines between and around them.
#[derive(Clone, Debug, Default)]
pub struct Input { pub at: Vec<Vec3>, /** Out of the material, at every corner. */ pub out: Vec<Vec3>, /** Counter-clockwise as seen from there, and the face it belongs to. */ pub tri: Vec<([u32; 3], u32)>, pub edges: Vec<Edge> }
/// An edge of the shape: places along it that are corners of triangles too.
#[derive(Clone, Debug)]
pub struct Edge { /** What the caller knows it by. */ pub no: u32, pub at: Vec<Vec3>, /** Its faces meet at an angle there. */ pub sharp: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Is { /** An edge of the shape, by its number. */ Edge(u32), /** A seam that was drawn, by its place in the list. */ Cut(u32) }
/// A line in the skin. It is there whether or not it is cut open.
#[derive(Clone, Debug)]
pub struct Line { pub is: Is, pub sharp: bool }

#[derive(Clone, Copy, Debug)]
pub struct Tri { pub v: [u32; 3], pub n: [Vec3; 3], pub face: u32 }
#[derive(Clone, Debug, Default)]
pub struct Skin { pub at: Vec<Vec3>, pub tri: Vec<Tri>, /** Sides of triangles that lie on a line. */ pub on: HashMap<(u32, u32), u32>, pub lines: Vec<Line> }

pub fn key(a: u32, b: u32) -> (u32, u32) { if a < b { (a, b) } else { (b, a) } }
const NONE: u32 = u32::MAX;

/// How long the way on the surface is between two places that look along `n` and `m`. Exact on a circle and on a helix up to the fourth power of
/// the turn between them.
pub fn long(p: Vec3, q: Vec3, n: Vec3, m: Vec3) -> f64 {
    let d = q - p;
    let c = d.norm();
    if c < 1e-300 { return 0.0; }
    let (a, b) = ((n.dot(d) / c).clamp(-0.9, 0.9).asin(), (m.dot(d) / c).clamp(-0.9, 0.9).asin());
    let e = ((2.0 * a * a - a * b + 2.0 * b * b) / 5.0).sqrt();
    if e < 1e-9 { c } else { c * e / e.sin() }
}
/// A place on the surface between two others, and the way out there.
fn between(p: Vec3, q: Vec3, n: Vec3, m: Vec3, t: f64) -> (Vec3, Vec3) {
    let d = q - p;
    let (a, b) = (d - n * d.dot(n), d - m * d.dot(m));
    // the direction at both ends, as long as the way is
    let l = long(p, q, n, m);
    let (a, b) = (a.normalized().unwrap_or(Vec3::ZERO) * l, b.normalized().unwrap_or(Vec3::ZERO) * l);
    let (t2, t3) = (t * t, t * t * t);
    let at = p * (2.0 * t3 - 3.0 * t2 + 1.0) + a * (t3 - 2.0 * t2 + t) + q * (3.0 * t2 - 2.0 * t3) + b * (t3 - t2);
    let out = (n * (1.0 - t) + m * t).normalized().unwrap_or(n);
    (at, out)
}
/// The two triangles at every side.
pub type Sides = HashMap<(u32, u32), [u32; 2]>;

impl Skin {
    /// Corners in the same place become one. Edges of the shape are lines from the beginning.
    pub fn new(i: &Input) -> Self {
        let (lo, hi) = i.at.iter().fold((Vec3::new(1e300, 1e300, 1e300), Vec3::new(-1e300, -1e300, -1e300)), |b, p| (b.0.min(*p), b.1.max(*p)));
        let tol = (1e-7 * (hi - lo).norm()).max(1e-6);
        let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
        let mut at: Vec<Vec3> = vec![];
        let mut place = |p: Vec3, at: &mut Vec<Vec3>, make: bool| -> u32 {
            let c = [p.x, p.y, p.z].map(|v| (v / (4.0 * tol)).round() as i64);
            for dx in -1..=1 { for dy in -1..=1 { for dz in -1..=1 { if let Some(l) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) { for k in l { if at[*k as usize].dist(p) <= tol { return *k; } } } } } }
            if !make { return NONE; }
            at.push(p);
            grid.entry(c).or_default().push(at.len() as u32 - 1);
            at.len() as u32 - 1
        };
        let of: Vec<u32> = i.at.iter().map(|p| place(*p, &mut at, true)).collect();
        let tri: Vec<Tri> = i.tri.iter().map(|(t, f)| Tri { v: t.map(|k| of[k as usize]), n: t.map(|k| i.out[k as usize]), face: *f }).filter(|t| t.v[0] != t.v[1] && t.v[1] != t.v[2] && t.v[2] != t.v[0]).collect();
        let has: HashSet<(u32, u32)> = tri.iter().flat_map(|t| (0..3).map(|k| key(t.v[k], t.v[(k + 1) % 3]))).collect();
        let (mut on, mut lines) = (HashMap::new(), vec![]);
        for e in &i.edges {
            let l: Vec<u32> = e.at.iter().map(|p| place(*p, &mut at, false)).collect();
            let no = lines.len() as u32;
            let mut any = false;
            for w in l.windows(2) { if w[0] != NONE && w[1] != NONE && w[0] != w[1] && has.contains(&key(w[0], w[1])) { on.insert(key(w[0], w[1]), no); any = true; } }
            if any { lines.push(Line { is: Is::Edge(e.no), sharp: e.sharp }); }
        }
        Self { at, tri, on, lines }
    }
    pub fn sides(&self) -> Sides {
        let mut s: Sides = HashMap::with_capacity(self.tri.len() * 3 / 2);
        for (i, t) in self.tri.iter().enumerate() { for k in 0..3 { let e = s.entry(key(t.v[k], t.v[(k + 1) % 3])).or_insert([NONE; 2]); if e[0] == NONE { e[0] = i as u32; } else if e[1] == NONE { e[1] = i as u32; } } }
        s
    }
    pub fn area(&self) -> f64 { self.tri.iter().map(|t| self.size(t)).sum() }
    fn size(&self, t: &Tri) -> f64 { let [a, b, c] = t.v.map(|i| self.at[i as usize]); 0.5 * (b - a).cross(c - a).norm() }
    fn nose(&self, v: [u32; 3]) -> Vec3 { let [a, b, c] = v.map(|i| self.at[i as usize]); (b - a).cross(c - a) }

    /// The neighbours of every place along its line, to follow bent edges.
    pub(crate) fn along(&self) -> HashMap<(u32, u32), Vec<u32>> {
        let mut m: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
        for ((a, b), l) in &self.on { m.entry((*a, *l)).or_default().push(*b); m.entry((*b, *l)).or_default().push(*a); }
        m
    }
    /// The place at `t` of a side, and the way out there as seen from a triangle. `next` leads along lines.
    pub(crate) fn mid(&self, e: (u32, u32), t: f64, next: &HashMap<(u32, u32), Vec<u32>>, tri: Option<&Tri>) -> Vec3 {
        let (p, q) = (self.at[e.0 as usize], self.at[e.1 as usize]);
        let Some(l) = self.on.get(&key(e.0, e.1)) else {
            let Some(t3) = tri else { return p.lerp(q, t) };
            let n = |v: u32| t3.n[t3.v.iter().position(|x| *x == v).unwrap_or(0)];
            return between(p, q, n(e.0), n(e.1), t).0;
        };
        // a curve through the next places on the same line; only one that goes on smoothly says something
        let beside = |a: u32, b: u32| { let l = next.get(&(a, *l))?; if l.len() != 2 { return None; } let c = l.iter().copied().find(|c| *c != b)?; let (x, y, z) = (self.at[c as usize], self.at[a as usize], self.at[b as usize]); ((y - x).normalized()?.dot((z - y).normalized()?) > 0.8).then_some(x) };
        let (b, a) = (beside(e.0, e.1), beside(e.1, e.0));
        if b.is_none() && a.is_none() {
            let Some(t3) = tri else { return p.lerp(q, t) };
            let n = |v: u32| t3.n[t3.v.iter().position(|x| *x == v).unwrap_or(0)];
            return between(p, q, n(e.0), n(e.1), t).0;
        }
        let d = p.dist(q);
        let mut k: Vec<(f64, Vec3)> = vec![(0.0, p), (d, q)];
        if let Some(b) = b { k.push((-b.dist(p), b)); }
        if let Some(a) = a { k.push((d + a.dist(q), a)); }
        let x = t * d;
        k.iter().enumerate().fold(Vec3::ZERO, |s, (i, (u, v))| s + *v * k.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, (w, _))| (x - w) / (u - w)).product::<f64>())
    }

    /// Divides a side at a place on it. Both its triangles become two.
    pub(crate) fn split(&mut self, e: (u32, u32), at: Vec3, t: f64, sides: &[u32; 2]) -> u32 {
        let m = self.at.len() as u32;
        self.at.push(at);
        for i in sides { if *i != NONE {
            let q = self.tri[*i as usize];
            let Some(k) = (0..3).find(|k| key(q.v[*k], q.v[(*k + 1) % 3]) == key(e.0, e.1)) else { continue };
            let (a, b) = (k, (k + 1) % 3);
            let s = if q.v[a] == e.0 { t } else { 1.0 - t };
            let n = (q.n[a] * (1.0 - s) + q.n[b] * s).normalized().unwrap_or(q.n[a]);
            let (mut x, mut y) = (q, q);
            (x.v[b], x.n[b]) = (m, n);
            (y.v[a], y.n[a]) = (m, n);
            self.tri[*i as usize] = x;
            self.tri.push(y);
        } }
        if let Some(l) = self.on.remove(&key(e.0, e.1)) { self.on.insert(key(e.0, m), l); self.on.insert(key(m, e.1), l); }
        m
    }

    /// Triangles of about the same size, `h` along each side, and well shaped. Lines and the places on them stay.
    pub fn even(&mut self, h: f64) {
        for _ in 0..14 {
            let next = self.along();
            let s = self.sides();
            let mut l: Vec<(f64, (u32, u32))> = s.keys().map(|e| (self.at[e.0 as usize].dist(self.at[e.1 as usize]), *e)).filter(|l| l.0 > 1.45 * h).collect();
            if l.is_empty() { break; }
            l.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
            let mut used = vec![false; self.tri.len()];
            for (_, e) in l {
                let q = s[&e];
                if q.iter().any(|i| *i != NONE && used[*i as usize]) { continue; }
                for i in q { if i != NONE { used[i as usize] = true; } }
                let t = self.tri[q[0] as usize];
                let p = self.mid(e, 0.5, &next, Some(&t));
                self.split(e, p, 0.5, &q);
            }
            self.flip();
        }
        self.join(0.45 * h);
        self.flip();
    }
    /// Turns sides over where that makes better triangles.
    fn flip(&mut self) {
        for _ in 0..8 {
            let s = self.sides();
            let mut l: Vec<(&(u32, u32), &[u32; 2])> = s.iter().filter(|(e, q)| q[1] != NONE && !self.on.contains_key(e)).collect();
            l.sort_unstable();
            let mut used = vec![false; self.tri.len()];
            let mut fresh: HashSet<(u32, u32)> = HashSet::new();
            let mut any = false;
            let l: Vec<((u32, u32), [u32; 2])> = l.into_iter().map(|(e, q)| (*e, *q)).collect();
            for (e, [i, j]) in l {
                if used[i as usize] || used[j as usize] { continue; }
                let (a, b) = (self.tri[i as usize], self.tri[j as usize]);
                if a.face != b.face { continue; }
                let far = |t: &Tri| (0..3).find(|k| t.v[*k] != e.0 && t.v[*k] != e.1);
                let (Some(p), Some(q)) = (far(&a), far(&b)) else { continue };
                // from p around: p, x, q, y
                let (x, y) = ((p + 1) % 3, (p + 2) % 3);
                let angle = |t: &Tri, k: usize| { let [u, v, w] = [k, (k + 1) % 3, (k + 2) % 3].map(|k| self.at[t.v[k] as usize]); (v - u).cross(w - u).norm().atan2((v - u).dot(w - u)) };
                if angle(&a, p) + angle(&b, q) <= std::f64::consts::PI + 1e-6 || a.v[p] == b.v[q] { continue; }
                let c = key(a.v[p], b.v[q]);
                if s.contains_key(&c) || fresh.contains(&c) { continue; }
                let (m, n) = (Tri { v: [a.v[p], a.v[x], b.v[q]], n: [a.n[p], a.n[x], b.n[q]], face: a.face }, Tri { v: [a.v[p], b.v[q], a.v[y]], n: [a.n[p], b.n[q], a.n[y]], face: a.face });
                let fine = |t: &Tri| { let d = self.nose(t.v); let k = d.norm(); k > 1e-12 && t.n.iter().all(|o| o.dot(d) > 0.3 * k) };
                if !fine(&m) || !fine(&n) { continue; }
                fresh.insert(c);
                (used[i as usize], used[j as usize], any) = (true, true, true);
                (self.tri[i as usize], self.tri[j as usize]) = (m, n);
            }
            if !any { break; }
        }
    }
    /// Takes out places that stand very close beside others. Those on lines stay.
    fn join(&mut self, least: f64) {
        for _ in 0..6 {
            let s = self.sides();
            let mut fixed = vec![false; self.at.len()];
            for (a, b) in self.on.keys() { fixed[*a as usize] = true; fixed[*b as usize] = true; }
            for (e, q) in &s { if q[1] == NONE { fixed[e.0 as usize] = true; fixed[e.1 as usize] = true; } }
            let mut around: Vec<Vec<u32>> = vec![vec![]; self.at.len()];
            for (i, t) in self.tri.iter().enumerate() { for v in t.v { around[v as usize].push(i as u32); } }
            // along a line too, where a cut passed close beside a place of it, but never its ends or where it meets others
            let mut at_line: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
            for (e, l) in &self.on { for v in [e.0, e.1] { at_line.entry(v).or_default().push((if v == e.0 { e.1 } else { e.0 }, *l)); } }
            let mut rim: HashMap<u32, Vec<u32>> = HashMap::new();
            for (e, q) in &s { if q[1] == NONE { rim.entry(e.0).or_default().push(e.1); rim.entry(e.1).or_default().push(e.0); } }
            let free = |out: u32, to: u32| -> bool {
                let Some([a, b]) = at_line.get(&out).map(Vec::as_slice) else { return false };
                let other = if a.0 == to { b.0 } else if b.0 == to { a.0 } else { return false };
                if a.1 != b.1 || rim.get(&out).is_some_and(|r| r.len() != 2 || !r.contains(&to) || !r.contains(&other)) { return false; }
                let (u, v) = (self.at[to as usize] - self.at[out as usize], self.at[out as usize] - self.at[other as usize]);
                u.cross(v).norm() < 0.35 * u.dot(v)
            };
            let mut near: Vec<(f64, (u32, u32))> = self.on.keys().filter(|e| s.contains_key(e)).map(|e| (self.at[e.0 as usize].dist(self.at[e.1 as usize]), *e)).filter(|l| l.0 < 0.3 * least).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let mut used = vec![false; self.tri.len()];
            let mut gone = vec![false; self.tri.len()];
            let mut any = false;
            let mut lines: Vec<(u32, u32, u32)> = vec![];
            for (_, e) in near {
                let (out, to) = if free(e.0, e.1) { (e.0, e.1) } else if free(e.1, e.0) { (e.1, e.0) } else { continue };
                let (x, y) = (&around[out as usize], &around[to as usize]);
                if x.iter().chain(y).any(|i| used[*i as usize]) { continue; }
                let ring = |l: &[u32]| l.iter().flat_map(|i| self.tri[*i as usize].v).collect::<HashSet<u32>>();
                if ring(x).intersection(&ring(y)).count() != if s[&e][1] == NONE { 3 } else { 4 } { continue; }
                let mut moved: Vec<(u32, Tri)> = vec![];
                let fits = x.iter().filter(|i| !self.tri[**i as usize].v.contains(&to)).all(|i| {
                    let mut t = self.tri[*i as usize];
                    let Some(k) = t.v.iter().position(|v| *v == out) else { return false };
                    // how the same face stands there
                    let Some(n) = y.iter().map(|i| &self.tri[*i as usize]).filter(|q| q.face == t.face).filter_map(|q| Some(q.n[q.v.iter().position(|v| *v == to)?])).max_by(|a, b| a.dot(t.n[k]).total_cmp(&b.dot(t.n[k]))) else { return false };
                    (t.v[k], t.n[k]) = (to, n);
                    let d = self.nose(t.v);
                    moved.push((*i, t));
                    d.norm() > 1e-12 && t.n.iter().all(|o| o.dot(d) > 0.3 * d.norm())
                });
                if !fits { continue; }
                for i in x.iter().chain(y) { used[*i as usize] = true; }
                for i in x { if self.tri[*i as usize].v.contains(&to) { gone[*i as usize] = true; } }
                for (i, t) in moved { self.tri[i as usize] = t; }
                lines.push((out, to, at_line[&out].iter().find(|l| l.0 != to).map_or(to, |l| l.0)));
                any = true;
            }
            for (out, to, far) in lines { self.on.remove(&key(out, to)); if let Some(l) = self.on.remove(&key(out, far)) && far != to { self.on.insert(key(to, far), l); } }
            let mut l: Vec<(f64, (u32, u32))> = s.iter().filter(|(e, q)| q[1] != NONE && !(fixed[e.0 as usize] && fixed[e.1 as usize])).map(|(e, _)| (self.at[e.0 as usize].dist(self.at[e.1 as usize]), *e)).filter(|l| l.0 < least).collect();
            l.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for (_, e) in l {
                let (out, to) = if fixed[e.0 as usize] { (e.1, e.0) } else { (e.0, e.1) };
                let (x, y) = (&around[out as usize], &around[to as usize]);
                if x.iter().chain(y).any(|i| used[*i as usize]) { continue; }
                // both may share only the two places beside them
                let ring = |l: &[u32]| l.iter().flat_map(|i| self.tri[*i as usize].v).collect::<HashSet<u32>>();
                if ring(x).intersection(&ring(y)).count() != 4 { continue; }
                let Some(n) = y.iter().map(|i| &self.tri[*i as usize]).find(|t| x.iter().any(|i| self.tri[*i as usize].face == t.face && self.tri[*i as usize].v.contains(&to))).and_then(|t| Some(t.n[t.v.iter().position(|v| *v == to)?])) else { continue };
                let moved: Vec<(u32, Tri)> = x.iter().filter(|i| !self.tri[**i as usize].v.contains(&to)).map(|i| { let mut t = self.tri[*i as usize]; for k in 0..3 { if t.v[k] == out { (t.v[k], t.n[k]) = (to, n); } } (*i, t) }).collect();
                if moved.iter().any(|(_, t)| { let d = self.nose(t.v); let k = d.norm(); k < 1e-12 || t.n.iter().any(|o| o.dot(d) < 0.3 * k) }) { continue; }
                for i in x.iter().chain(y) { used[*i as usize] = true; }
                for i in x { if self.tri[*i as usize].v.contains(&to) { gone[*i as usize] = true; } }
                for (i, t) in moved { self.tri[i as usize] = t; }
                any = true;
            }
            if !any { break; }
            let mut k = 0;
            self.tri.retain(|_| { k += 1; !gone[k - 1] });
            self.flip();
        }
    }

    /// The place on the skin that is nearest to `p`: its triangle, the place, and the way out there.
    pub fn nearest(&self, p: Vec3) -> Option<(usize, Vec3, Vec3)> {
        let mut best: Option<(f64, usize, [f64; 3])> = None;
        for (i, t) in self.tri.iter().enumerate() {
            let w = closest(p, t.v.map(|k| self.at[k as usize]));
            let q = t.v.iter().zip(w).fold(Vec3::ZERO, |s, (k, w)| s + self.at[*k as usize] * w);
            let d = q.dist(p);
            if best.is_none_or(|b| d < b.0) { best = Some((d, i, w)); }
        }
        let (_, i, w) = best?;
        let t = &self.tri[i];
        let sum = |l: [Vec3; 3]| l[0] * w[0] + l[1] * w[1] + l[2] * w[2];
        Some((i, sum(t.v.map(|k| self.at[k as usize])), sum(t.n).normalized().unwrap_or(t.n[0])))
    }
}

/// How much of each corner the nearest place of a triangle has.
pub fn closest(p: Vec3, [a, b, c]: [Vec3; 3]) -> [f64; 3] {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 { return [1.0, 0.0, 0.0]; }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 { return [0.0, 1.0, 0.0]; }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { let v = d1 / (d1 - d3); return [1.0 - v, v, 0.0]; }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 { return [0.0, 0.0, 1.0]; }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { let w = d2 / (d2 - d6); return [1.0 - w, 0.0, w]; }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 { let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)); return [0.0, 1.0 - w, w]; }
    let s = va + vb + vc;
    if s <= 0.0 { return [1.0, 0.0, 0.0]; }
    [va / s, vb / s, vc / s]
}

//! The part as it lies on the machine: what covers what from above, its flat floors, upright walls and round holes.
use crate::cutter::{Cutter, P3, cross, dot, len, sub};
use app_print::area::{Area, Ring, U, and, clean, has, or, total};
use rayon::prelude::*;

/// Triangles as they come, each with the number of its face.
#[derive(Clone, Copy, Debug)]
pub struct Shape<'a> { pub points: &'a [[f64; 3]], pub tri: &'a [[u32; 3]], pub face: &'a [u32] }
/// Turns and moves: three rows of turn and shift.
pub type Place = [f64; 12];
pub const AS_DRAWN: Place = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
pub fn at(m: &Place, p: P3) -> P3 { [0, 1, 2].map(|k| m[4 * k] * p[0] + m[4 * k + 1] * p[1] + m[4 * k + 2] * p[2] + m[4 * k + 3]) }
/// First `a`, then `b`.
pub fn after(a: &Place, b: &Place) -> Place {
    let mut m = [0.0; 12];
    for r in 0..3 { for c in 0..4 { m[4 * r + c] = (0..3).map(|k| b[4 * r + k] * a[4 * k + c]).sum::<f64>() + if c == 3 { b[4 * r + 3] } else { 0.0 }; } }
    m
}

/// How a triangle lies for a tool from above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lies { Flat, Wall, /** It leans and is seen from above. */ Slope, Under }
/// The lower rim of an upright wall, with the material at its left, and from where to where it goes up.
#[derive(Clone, Copy, Debug)]
pub struct Wall { pub a: [f64; 2], pub b: [f64; 2], pub lo: f64, pub hi: f64, pub hole: Option<usize> }
/// A round upright hole that is open above.
#[derive(Clone, Debug, PartialEq)]
pub struct Hole { pub mid: [f64; 2], pub r: f64, pub top: f64, /** Where its round wall ends. */ pub low: f64, pub through: bool, /** The tip of a drilled bottom. */ pub tip: Option<f64>, pub faces: Vec<u32> }

pub struct Part {
    pub p: Vec<P3>, pub tri: Vec<[u32; 3]>, pub face: Vec<u32>, pub n: Vec<P3>, pub lies: Vec<Lies>,
    /// From the origin to here.
    pub size: P3,
    pub walls: Vec<Wall>, /** Height and outline of every flat floor, the highest first. */ pub floors: Vec<(f64, Area)>, pub holes: Vec<Hole>, /** The round inside corners, mm. */ pub bends: Vec<f64>,
    /// Which triangles are over a square of the ground.
    cell: f64, nx: usize, ny: usize, over: Vec<Vec<u32>>,
    /// Around each triangle seen from above: x and y from and to, and how high it gets.
    about: Vec<[f64; 5]>, beside: Vec<[u32; 3]>,
    /// How high the highest triangle over each square gets.
    high: Vec<f64>,
}
pub fn pt(x: f64, y: f64) -> [i64; 2] { [(x * U).round() as i64, (y * U).round() as i64] }
pub fn mm(p: [i64; 2]) -> [f64; 2] { [p[0] as f64 / U, p[1] as f64 / U] }
pub fn disc(m: [f64; 2], r: f64) -> Ring { let n = (std::f64::consts::PI / (1.0 - 0.001 / r.max(0.002)).acos()).ceil().clamp(16.0, 720.0) as usize; (0..n).map(|i| { let (s, c) = (i as f64 / n as f64 * std::f64::consts::TAU).sin_cos(); pt(m[0] + c * r, m[1] + s * r) }).collect() }
pub fn oblong(lo: [f64; 2], hi: [f64; 2]) -> Ring { vec![pt(lo[0], lo[1]), pt(hi[0], lo[1]), pt(hi[0], hi[1]), pt(lo[0], hi[1])] }
/// Lower and upper corner once it is placed.
pub fn reach(s: Shape, m: &Place) -> (P3, P3) { let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]); for t in s.tri { for i in t { let q = at(m, s.points[*i as usize]); for k in 0..3 { lo[k] = lo[k].min(q[k]); hi[k] = hi[k].max(q[k]); } } } (lo, hi) }

const NONE: u32 = u32::MAX;
/// The triangle on the other side of each edge, among those that are seen from above.
fn beside(tri: &[[u32; 3]], lies: &[Lies]) -> Vec<[u32; 3]> {
    let mut o = vec![[NONE; 3]; tri.len()];
    let mut l: Vec<(u32, u32, u32, u8)> = (0..tri.len()).filter(|i| matches!(lies[*i], Lies::Flat | Lies::Slope)).flat_map(|i| (0..3).map(move |k| (i, k))).map(|(i, k)| { let (a, b) = (tri[i][k], tri[i][(k + 1) % 3]); (a.min(b), a.max(b), i as u32, k as u8) }).collect();
    l.par_sort_unstable();
    for q in l.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
        // two that go along it in opposite ways
        if let [a, b] = q && tri[a.2 as usize][a.3 as usize] != tri[b.2 as usize][b.3 as usize] { o[a.2 as usize][a.3 as usize] = b.2; o[b.2 as usize][b.3 as usize] = a.2; }
    }
    o
}
/// Edges that go around something, put together to loops.
fn loops(l: &[[[i64; 2]; 2]]) -> Area {
    let mut l = l.to_vec();
    l.sort_unstable();
    let mut used = vec![false; l.len()];
    let mut next: Vec<usize> = (0..l.len()).collect();
    let mut o = vec![];
    for i in 0..l.len() {
        if used[i] { continue; }
        let mut r = vec![];
        let mut at = i;
        loop {
            used[at] = true;
            r.push(l[at][0]);
            let to = l[at][1];
            if to == l[i][0] { break; }
            let first = l.partition_point(|e| e[0] < to);
            if first == l.len() || l[first][0] != to { break; }
            let k = next[first].max(first);
            if k >= l.len() || l[k][0] != to { break; }
            // each start is used one after another
            next[first] = k + 1;
            if used[k] { let Some(j) = (k..l.len()).take_while(|j| l[*j][0] == to).find(|j| !used[*j]) else { break }; next[first] = j + 1; at = j; } else { at = k; }
        }
        if r.len() > 2 { o.push(r); }
    }
    o
}

impl Part {
    /// Turned as `m` says, with its lower corner at the origin. None if nothing is left of it.
    pub fn new(s: Shape, m: &Place) -> Option<Self> {
        let (lo, hi) = reach(s, m);
        if !lo[0].is_finite() || (0..3).any(|k| hi[k] - lo[k] < 1e-6) { return None; }
        let p: Vec<P3> = s.points.iter().map(|q| sub(at(m, *q), lo)).collect();
        let size = sub(hi, lo);
        let (mut tri, mut face, mut n, mut lies) = (vec![], vec![], vec![], vec![]);
        for (i, t) in s.tri.iter().enumerate() {
            let [a, b, c] = t.map(|i| p[i as usize]);
            let v = cross(sub(b, a), sub(c, a));
            let l = len(v);
            if l < 1e-12 { continue; }
            let v = v.map(|q| q / l);
            tri.push(*t);
            face.push(s.face.get(i).copied().unwrap_or(0));
            lies.push(if v[2].abs() < 2e-3 { Lies::Wall } else if v[2] > 1.0 - 1e-7 { Lies::Flat } else if v[2] > 0.0 { Lies::Slope } else { Lies::Under });
            n.push(v);
        }
        if tri.is_empty() { return None; }
        let cell = (size[0].max(size[1]) / 220.0).max(0.4);
        let (nx, ny) = ((size[0] / cell) as usize + 1, (size[1] / cell) as usize + 1);
        let mut over = vec![vec![]; nx * ny];
        for (i, t) in tri.iter().enumerate() {
            if matches!(lies[i], Lies::Under) { continue; }
            let q = t.map(|k| p[k as usize]);
            let f = |k: usize, m: usize| { let (a, b) = q.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |s, p| (s.0.min(p[k]), s.1.max(p[k]))); (((a / cell) as usize).min(m - 1), ((b / cell) as usize).min(m - 1)) };
            let ((x0, x1), (y0, y1)) = (f(0, nx), f(1, ny));
            // the squares that its outline or inside really meets, seen from above: a thin one that lies askew would fill many others
            let away = |x: usize, y: usize| {
                let m = [(x as f64 + 0.5) * cell, (y as f64 + 0.5) * cell];
                (0..3).any(|k| {
                    let (a, b, c) = (q[k], q[(k + 1) % 3], q[(k + 2) % 3]);
                    let n = [a[1] - b[1], b[0] - a[0]];
                    let of = |p: [f64; 2]| (p[0] - a[0]) * n[0] + (p[1] - a[1]) * n[1];
                    let (h, w) = (of([c[0], c[1]]), (n[0].abs() + n[1].abs()) * cell * 0.5 + 1e-9);
                    let v = of(m);
                    if h >= 0.0 { v + w < 0.0 || v - w > h } else { v - w > 0.0 || v + w < h }
                })
            };
            // what lies beyond the rim belongs to the last square
            for y in y0..=y1 { for x in x0..=x1 { if (x0 == x1 && y0 == y1) || x + 1 == nx || y + 1 == ny || !away(x, y) { over[y * nx + x].push(i as u32); } } }
        }
        let about: Vec<[f64; 5]> = tri.iter().map(|t| { let q = t.map(|k| p[k as usize]); let f = |k: usize| q.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |s, p| (s.0.min(p[k]), s.1.max(p[k]))); let (x, y) = (f(0), f(1)); [x.0, x.1, y.0, y.1, f(2).1] }).collect();
        let beside = beside(&tri, &lies);
        let high = over.iter().map(|l: &Vec<u32>| l.iter().map(|i| about[*i as usize][4]).fold(f64::NEG_INFINITY, f64::max)).collect();
        let mut s = Self { p, tri, face, n, lies, size, walls: vec![], floors: vec![], holes: vec![], bends: vec![], cell, nx, ny, over, about, beside, high };
        s.find_floors();
        s.find_holes();
        s.find_walls();
        Some(s)
    }
    pub fn t(&self, i: usize) -> [P3; 3] { self.tri[i].map(|k| self.p[k as usize]) }
    /// The outlines of these triangles from `z` upwards. Where two of them meet nothing is written, so there are few lines also for a fine mesh.
    fn over_it(&self, z: f64, of: impl Fn(usize) -> bool) -> Area {
        let mut l: Vec<[[i64; 2]; 2]> = vec![];
        for i in 0..self.tri.len() {
            if self.about[i][4] <= z || !of(i) { continue; }
            let t = self.t(i);
            // from which place on the rim it comes in, and where it goes out
            let (mut into, mut out) = (None, None);
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let (up, on) = (a[2] > z, b[2] > z);
                if !up && !on { continue; }
                let cut = || {
                    // the same from both sides, so that neighbours meet exactly
                    let (a, b) = if (a[2], a[0], a[1]) < (b[2], b[0], b[1]) { (a, b) } else { (b, a) };
                    let k = (z - a[2]) / (b[2] - a[2]);
                    pt(a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k)
                };
                let (p, q) = (if up { pt(a[0], a[1]) } else { let c = cut(); into = Some(c); c }, if on { pt(b[0], b[1]) } else { let c = cut(); out = Some(c); c });
                let n = self.beside[i][k];
                if p != q && (n == NONE || !of(n as usize)) { l.push([p, q]); }
            }
            if let (Some(a), Some(b)) = (out, into) && a != b { l.push([a, b]); }
        }
        loops(&l)
    }
    /// All that lies higher than `z`, seen from above.
    pub fn shadow(&self, z: f64) -> Area {
        clean(&self.over_it(z + 1e-4, |i| matches!(self.lies[i], Lies::Flat | Lies::Slope)))
    }
    /// Everything seen from above that leans.
    pub fn slopes(&self, but: &[Ring]) -> Area {
        app_print::area::sub(&clean(&self.over_it(-1.0, |i| self.lies[i] == Lies::Slope)), but)
    }
    fn find_floors(&mut self) {
        let mut l: Vec<(f64, Ring)> = (0..self.tri.len()).filter(|i| self.lies[*i] == Lies::Flat).map(|i| { let t = self.t(i); (t.iter().map(|p| p[2]).sum::<f64>() / 3.0, t.iter().map(|p| pt(p[0], p[1])).collect()) }).collect();
        l.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut i = 0;
        while i < l.len() {
            let z = l[i].0;
            let mut j = i;
            while j < l.len() && z - l[j].0 < 1e-3 { j += 1; }
            // what something stands over is no floor for a tool from above
            let a = clean(&l[i..j].iter().map(|q| q.1.clone()).collect::<Vec<_>>());
            let open = app_print::area::sub(&a, &self.shadow(z));
            if total(&open) > 0.01 * U * U { self.floors.push((z, open)); }
            i = j;
        }
    }
    fn find_holes(&mut self) {
        // upright round faces that look inwards
        let mut by: std::collections::BTreeMap<u32, Vec<usize>> = Default::default();
        for i in 0..self.tri.len() { if self.lies[i] == Lies::Wall { by.entry(self.face[i]).or_default().push(i); } }
        struct Round { mid: [f64; 2], r: f64, lo: f64, hi: f64, turn: Vec<(f64, f64)>, faces: Vec<u32> }
        let mut l: Vec<Round> = vec![];
        for (f, t) in by {
            let v: Vec<P3> = t.iter().flat_map(|i| self.t(*i)).collect();
            // a circle through all corners, by least squares
            let k = v.len() as f64;
            let (mx, my) = (v.iter().map(|p| p[0]).sum::<f64>() / k, v.iter().map(|p| p[1]).sum::<f64>() / k);
            let mut s = [0.0; 7];
            for p in &v { let (x, y) = (p[0] - mx, p[1] - my); let q = x * x + y * y; for (a, b) in s.iter_mut().zip([x * x, x * y, y * y, x * q, y * q, q, 0.0]) { *a += b; } }
            let d = s[0] * s[2] - s[1] * s[1];
            if d.abs() < 1e-9 { continue; }
            let (a, b) = ((s[3] * s[2] - s[4] * s[1]) / d / 2.0, (s[4] * s[0] - s[3] * s[1]) / d / 2.0);
            let r = (s[5] / k + a * a + b * b).sqrt();
            let mid = [a + mx, b + my];
            if r > 60.0 || v.iter().any(|p| ((p[0] - mid[0]).hypot(p[1] - mid[1]) - r).abs() > 0.004 + r * 2e-4) { continue; }
            if t.iter().any(|i| { let p = self.t(*i)[0]; dot(self.n[*i], [p[0] - mid[0], p[1] - mid[1], 0.0]) > 0.0 }) { continue; }
            // how far it goes around: every triangle covers its own stretch
            let turn = t.iter().map(|i| { let q = self.t(*i).map(|p| (p[1] - mid[1]).atan2(p[0] - mid[0])); let d = q.map(|a| { let d = a - q[0]; d - (d / std::f64::consts::TAU).round() * std::f64::consts::TAU }); (q[0] + d.iter().copied().fold(0.0, f64::min), q[0] + d.iter().copied().fold(0.0, f64::max)) }).collect();
            let (lo, hi) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |s, p| (s.0.min(p[2]), s.1.max(p[2])));
            match l.iter_mut().find(|h| (h.mid[0] - mid[0]).hypot(h.mid[1] - mid[1]) < 0.005 && (h.r - r).abs() < 0.005 && (h.lo - lo).abs() < 0.01 && (h.hi - hi).abs() < 0.01) { Some(h) => { h.turn.extend::<Vec<_>>(turn); h.faces.push(f); } None => l.push(Round { mid, r, lo, hi, turn, faces: vec![f] }) }
        }
        let ground = self.shadow(-1.0);
        let mut found: Vec<Hole> = vec![];
        for h in l {
            const N: usize = 360;
            let mut seen = [false; N];
            for (a, b) in &h.turn { let (a, b) = (a.to_degrees(), b.to_degrees()); let (i, j) = (a.ceil() as i64, b.floor() as i64); for k in i..=j { seen[k.rem_euclid(N as i64) as usize] = true; } }
            if seen.iter().filter(|s| **s).count() < N - 12 { self.bends.push(h.r); continue; }
            if h.r < 0.05 { continue; }
            let d = vec![disc(h.mid, h.r * 0.97)];
            let full = total(&d);
            let part = |a: &Area| total(&and(a, &d)) / full;
            if part(&self.shadow(h.lo + 0.02)) > 0.01 { continue; }
            let through = part(&ground) < 0.01;
            // its bottom: a cone that a drill leaves, or something flat
            let tip = (!through).then(|| {
                let mut z = (f64::INFINITY, true);
                for i in 0..self.tri.len() { if self.lies[i] == Lies::Slope || self.lies[i] == Lies::Flat { let t = self.t(i); let c = [0, 1].map(|k| t.iter().map(|p| p[k]).sum::<f64>() / 3.0); if (c[0] - h.mid[0]).hypot(c[1] - h.mid[1]) < h.r && t.iter().all(|p| p[2] < h.lo + 0.01) { z.0 = t.iter().map(|p| p[2]).fold(z.0, f64::min); z.1 &= self.lies[i] == Lies::Slope; } } }
                (z.1 && z.0 < h.lo - 0.02).then_some(z.0)
            }).flatten();
            found.push(Hole { mid: h.mid, r: h.r, top: h.hi, low: h.lo, through, tip, faces: h.faces });
        }
        found.sort_by(|a, b| a.r.total_cmp(&b.r).then((a.mid[1], a.mid[0]).partial_cmp(&(b.mid[1], b.mid[0])).unwrap_or(std::cmp::Ordering::Equal)));
        self.holes = found;
    }
    fn find_walls(&mut self) {
        let of: std::collections::HashMap<u32, usize> = self.holes.iter().enumerate().flat_map(|(i, h)| h.faces.iter().map(move |f| (*f, i))).collect();
        for i in 0..self.tri.len() {
            if self.lies[i] != Lies::Wall { continue; }
            let t = self.t(i);
            let along = [-self.n[i][1], self.n[i][0]];
            let k = t.map(|p| p[0] * along[0] + p[1] * along[1]);
            let (mut a, mut b) = (0, 0);
            for j in 1..3 { if k[j] < k[a] { a = j; } if k[j] > k[b] { b = j; } }
            if k[b] - k[a] < 1e-6 { continue; }
            let (lo, hi) = t.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |s, p| (s.0.min(p[2]), s.1.max(p[2])));
            self.walls.push(Wall { a: [t[a][0], t[a][1]], b: [t[b][0], t[b][1]], lo, hi, hole: of.get(&self.face[i]).copied() });
        }
    }
    fn near(&self, x: f64, y: f64, r: f64, mut f: impl FnMut(usize)) {
        let c = |v: f64, m: usize| ((v / self.cell).floor().max(0.0) as usize).min(m - 1);
        if x + r < 0.0 || y + r < 0.0 || x - r > self.size[0] || y - r > self.size[1] { return; }
        let (x0, x1, y0, y1) = (c(x - r, self.nx), c(x + r, self.nx), c(y - r, self.ny), c(y + r, self.ny));
        for j in y0..=y1 { for i in x0..=x1 { for t in &self.over[j * self.nx + i] { f(*t as usize); } } }
    }
    /// Which squares of the ground are within `r` of these triangles, for `is_near`.
    pub fn around(&self, r: f64, of: impl Fn(usize) -> bool) -> Vec<bool> {
        let mut l = vec![false; self.nx * self.ny];
        let c = |v: f64, m: usize| ((v / self.cell).floor().max(0.0) as usize).min(m - 1);
        // square by square, as a long triangle that lies askew is far from most of its box
        for j in 0..self.ny { for i in 0..self.nx { if self.over[j * self.nx + i].iter().any(|t| of(*t as usize)) {
            let (x, y) = (i as f64 * self.cell, j as f64 * self.cell);
            for b in c(y - r, self.ny)..=c(y + self.cell + r, self.ny) { let q = b * self.nx; l[q + c(x - r, self.nx)..=q + c(x + self.cell + r, self.nx)].fill(true); }
        } } }
        l
    }
    pub fn is_near(&self, l: &[bool], x: f64, y: f64) -> bool { let c = |v: f64, m: usize| ((v / self.cell).floor().max(0.0) as usize).min(m - 1); l[c(y, self.ny) * self.nx + c(x, self.nx)] }
    /// How low the tip of a cutter gets here, and the triangle that holds it. The walls count by their upper rims, which the floors around them have too.
    pub fn drop(&self, c: &Cutter, x: f64, y: f64) -> (f64, Option<usize>) {
        let mut best = (f64::NEG_INFINITY, None);
        let mut look = |i: usize| {
            let [x0, x1, y0, y1, z] = self.about[i];
            if z <= best.0 { return; }
            // it can't hold the cutter higher than its highest point would at its nearest place
            let d = (x0 - x).max(x - x1).max(0.0).hypot((y0 - y).max(y - y1).max(0.0));
            if d > c.r + 1e-9 || z - c.rise(d.min(c.r)) <= best.0 { return; }
            let z = c.drop(x, y, &self.t(i), self.n[i]);
            if z > best.0 { best = (z, Some(i)); }
        };
        // what is right below comes first, and spares most of the rest
        self.near(x, y, 0.0, &mut look);
        if x + c.r < 0.0 || y + c.r < 0.0 || x - c.r > self.size[0] || y - c.r > self.size[1] { return best; }
        let sq = |v: f64, m: usize| ((v / self.cell).floor().max(0.0) as usize).min(m - 1);
        let (x0, x1) = (sq(x - c.r, self.nx), sq(x + c.r, self.nx));
        for j in sq(y - c.r, self.ny)..=sq(y + c.r, self.ny) {
            // (the last squares hold what lies on the rim, too)
            let v = (j as f64 * self.cell - y).max(if j + 1 < self.ny { y - (j + 1) as f64 * self.cell } else { 0.0 }).max(0.0);
            for i in x0..=x1 {
                let k = j * self.nx + i;
                let u = (i as f64 * self.cell - x).max(if i + 1 < self.nx { x - (i + 1) as f64 * self.cell } else { 0.0 }).max(0.0);
                let d = u.hypot(v);
                if d > c.r + 1e-9 || self.high[k] - c.rise(d.min(c.r)) <= best.0 { continue; }
                for t in &self.over[k] {
                    let i = *t as usize;
                    let [x0, x1, y0, y1, z] = self.about[i];
                    if z <= best.0 { continue; }
                    let d = (x0 - x).max(x - x1).max(0.0).hypot((y0 - y).max(y - y1).max(0.0));
                    if d > c.r + 1e-9 || z - c.rise(d.min(c.r)) <= best.0 { continue; }
                    let z = c.drop(x, y, &self.t(i), self.n[i]);
                    if z > best.0 { best = (z, Some(i)); }
                }
            }
        }
        best
    }
    /// The highest place of the part on this vertical line.
    pub fn top(&self, x: f64, y: f64) -> f64 {
        let mut z = f64::NEG_INFINITY;
        self.near(x, y, 0.0, |i| {
            if self.lies[i] == Lies::Wall { return; }
            let t = self.t(i);
            let side = |a: &P3, b: &P3| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
            if side(&t[0], &t[1]) >= -1e-9 && side(&t[1], &t[2]) >= -1e-9 && side(&t[2], &t[0]) >= -1e-9 { z = z.max(t[0][2] - ((x - t[0][0]) * self.n[i][0] + (y - t[0][1]) * self.n[i][1]) / self.n[i][2]); }
        });
        z
    }
    /// Where the part is hollow below something: a tool from above never gets there. mm³ that lie between material, mm³ that are open from
    /// below, and a place in the highest gap of each.
    pub fn hidden(&self) -> [(f64, Option<P3>); 2] {
        let step = (self.size[0].max(self.size[1]) / 160.0).max(0.2);
        let (nx, ny) = ((self.size[0] / step) as usize + 1, (self.size[1] / step) as usize + 1);
        let mut rows = vec![vec![]; nx * ny];
        for i in 0..self.tri.len() {
            if self.lies[i] == Lies::Wall { continue; }
            let t = self.t(i);
            let f = |k: usize, m: usize| { let (a, b) = t.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |s, p| (s.0.min(p[k]), s.1.max(p[k]))); (((a / step - 0.5).ceil().max(0.0) as usize).min(m), ((b / step - 0.5).floor() + 1.0).max(0.0) as usize) };
            let ((x0, x1), (y0, y1)) = (f(0, nx), f(1, ny));
            for j in y0..y1.min(ny) { for q in x0..x1.min(nx) {
                // a little off the grid, so that no line runs exactly along an edge
                let (x, y) = ((q as f64 + 0.5003) * step, (j as f64 + 0.5007) * step);
                let s = [0, 1, 2].map(|k| { let (a, b) = (t[k], t[(k + 1) % 3]); (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]) });
                if s.iter().all(|v| *v > 0.0) || s.iter().all(|v| *v < 0.0) { rows[j * nx + q].push((t[0][2] - ((x - t[0][0]) * self.n[i][0] + (y - t[0][1]) * self.n[i][1]) / self.n[i][2], self.n[i][2] > 0.0)); }
            } }
        }
        let mut out = [(0.0, 0.05, None); 2];
        for (i, r) in rows.iter_mut().enumerate() {
            if r.is_empty() { continue; }
            r.sort_by(|a, b| b.0.total_cmp(&a.0));
            // from above: into the part, out of it below, and whatever is hollow until the next time in, or the ground
            let mut low: Option<f64> = None;
            let mut deep = 0i32;
            let mut hole = |z0: f64, z1: f64, k: usize| { let (h, o) = (z0 - z1, &mut out[k]); if h > 0.02 { o.0 += h * step * step; if h > o.1 { (o.1, o.2) = (h, Some([(i % nx) as f64 * step + step / 2.0, (i / nx) as f64 * step + step / 2.0, (z0 + z1) / 2.0])); } } };
            for (z, up) in r.iter() { if *up { if deep == 0 && let Some(l) = low { hole(l, *z, 0); } deep += 1; } else { deep -= 1; if deep == 0 { low = Some(*z); } } }
            if let Some(l) = low { hole(l, 0.0, 1); }
        }
        out.map(|o| (o.0, o.2))
    }
}
/// Whether a place lies in it, in mm.
pub fn inside(a: &[Ring], x: f64, y: f64) -> bool { has(a, x * U, y * U) }
pub fn join(l: &[&[Ring]]) -> Area { or(l) }

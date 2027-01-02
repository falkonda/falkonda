//! Walls: loops that follow the outline, one inside the other, and strands along the middle of places too thin for them.
use crate::area::{Area, Ring, Pt, U, and, around, back_to, has, islands, offset, open, or, size, sub, total};
use crate::fill::{P2, dist, points, slim, thin, tour};
use crate::motion::along as seconds;
use crate::near::Near;
use crate::settings::{Kind, Settings, bead, pitch};
use crate::spine::spines;
use std::sync::Arc;

/// One strand, laid without a stop.
#[derive(Clone, Debug)]
pub struct Run {
    pub kind: Kind, /** On the plate, in mm. */ pub p: Vec<[f32; 2]>, /** Its width at every point, empty if it is the same all along. */ pub ws: Vec<f32>,
    pub closed: bool, /** Hangs free between two ends. */ pub bridge: bool, /** Width and height. */ pub w: f64, pub h: f64,
    /// mm, mm³, mm/s, seconds.
    pub len: f64, pub vol: f64, pub v: f64, pub time: f64,
}
impl Run {
    pub fn start(&self) -> [f32; 2] { self.p[0] }
    pub fn end(&self) -> [f32; 2] { if self.closed { self.p[0] } else { self.p[self.p.len() - 1] } }
    /// Drawn the other way round.
    pub fn turned(&self) -> Self { let mut r = self.clone(); r.p.reverse(); r.ws.reverse(); r }
    /// A ring that begins at its corner nearest to this place.
    pub fn begun(&self, at: [f32; 2]) -> Self {
        let far = |p: &[f32; 2]| (p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2);
        let k = (0..self.p.len()).min_by(|a, b| far(&self.p[*a]).total_cmp(&far(&self.p[*b]))).unwrap_or(0);
        let mut r = self.clone();
        r.p.rotate_left(k);
        if r.ws.len() == r.p.len() { r.ws.rotate_left(k); }
        r
    }
}

/// A place too thin for two loops, mm.
#[derive(Clone, Copy, Debug)]
pub struct Slender { pub t: f64, pub long: f64, pub at: [f64; 2], /** Nothing can be laid there. */ pub lost: bool }

/// The walls of one outline, in the order they are laid, and the room they leave for the filling.
#[derive(Default)]
pub struct Shell { pub runs: Vec<Arc<Run>>, pub room: Area, pub slender: Vec<Slender> }

/// Between two rows of smoothing, mm.
pub const IRON: f64 = 0.12;
/// Makes strands.
#[derive(Clone, Copy)]
pub struct Bench<'a> { pub o: &'a Settings, /** The first layer. */ pub first: bool, /** How thick it is, mm. */ pub h: f64, /** Where its loops begin. */ pub seam: Start }
/// Where the loops of a layer begin: as set, or near a place, or anywhere by a number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Start { Hidden, Back, Near([f64; 2], f64), Any(u32) }
type Line = Vec<(P2, f64)>;

impl Bench<'_> {
    pub fn h(&self) -> f64 { self.h }
    /// The width of a strand, and how far apart they lie, in steps of the grid.
    pub fn w(&self) -> f64 { self.o.width * U }
    pub fn gap(&self) -> f64 { pitch(self.o.width, self.h()) * U }
    pub fn run(&self, kind: Kind, p: &[P2], closed: bool) -> Run { self.lay(kind, p.iter().map(|q| [(q[0] / U) as f32, (q[1] / U) as f32]).collect(), vec![], closed, self.o.width, false) }
    pub fn bridge(&self, p: &[P2]) -> Run { self.lay(Kind::Solid, p.iter().map(|q| [(q[0] / U) as f32, (q[1] / U) as f32]).collect(), vec![], false, self.o.width, true) }
    fn lay(&self, kind: Kind, p: Vec<[f32; 2]>, ws: Vec<f32>, closed: bool, w: f64, bridge: bool) -> Run {
        let d = |a: [f32; 2], b: [f32; 2]| ((a[0] - b[0]) as f64).hypot((a[1] - b[1]) as f64);
        let len = p.windows(2).map(|q| d(q[0], q[1])).sum::<f64>() + if closed { d(p[0], p[p.len() - 1]) } else { 0.0 };
        let (h, o) = (self.h(), self.o);
        let a = bead(w, h);
        let v = if bridge { o.speed.bridge } else { o.speed_of(kind, self.first) }.min(o.flow / a);
        Run { time: seconds(&p, closed, v, o.accel_of(kind, self.first), o.corner), kind, p, ws, closed, bridge, w, h, len, vol: len * a, v }
    }
    /// Goes over a finished top with hardly any plastic: it melts the ridges down.
    pub fn iron(&self, p: &[P2]) -> Run { let mut r = self.run(Kind::Iron, p, false); (r.w, r.vol) = (IRON, r.len * IRON * self.h * 0.15); r }
    /// A loop, begun where it shows least.
    pub fn ring(&self, kind: Kind, r: &Ring) -> Run { let mut p = thin(&points(r), true, 60.0); begin(&mut p, self.seam); self.run(kind, &p, true) }

    /// Wide places (at least 2 × half) and narrow ones.
    fn split(&self, r: &[Ring], half: f64, least: f64) -> (Area, Area) {
        let w = self.w();
        let wide = |core: &[Ring]| and(&back_to(core, half, r), r);
        let rest = |t: &[Ring]| { let mut n = open(&sub(r, &offset(t, 60.0, 20.0)), 0.05 * w, 20.0); n.retain(|r| { let s = size(r); s < 0.0 || s > least * w * w }); n };
        let mut core = offset(r, -half, 100.0);
        let mut t = wide(&core);
        let mut n = rest(&t);
        // small rounds in the corners and crossings of thin walls belong to those walls
        if !n.is_empty() {
            let k = core.len();
            core.retain(|r| !(size(r) > 0.0 && around(r) < 4.0 * w && !and(&offset(std::slice::from_ref(r), half + 300.0, 100.0), &n).is_empty()));
            if core.len() < k { t = wide(&core); n = rest(&t); }
        }
        (t, n)
    }

    /// Strands along the middle of thin places: as many side by side as the thickness asks for, each as wide as needed. Level 0 lies
    /// between two free faces, whose round sides are lost, deeper levels between other strands.
    fn beads(&self, l: &[Ring], kind: Kind, level: usize, slender: &mut Vec<Slender>) -> Vec<Run> {
        let (w, sp, lo) = (self.w(), self.gap(), self.h() * 1.02 * U);
        let extra = w - sp;
        let free = if level > 0 { 0.0 } else { extra };
        let least = lo - extra + free;
        let count = |t: f64| ((t - free) / sp).round().clamp(1.0, 2.0) as usize;
        let wide = |t: f64, c: usize| ((t - free) / c as f64 + extra).clamp(lo, 1.6 * w);
        let (isl, lines) = spines(l, 3500.0, 1.1 * w);
        let mut out = vec![];
        for s in lines {
            let mut p: Line = s.p.into_iter().zip(s.t).collect();
            let (mut shut, long) = (s.closed, length(&p));
            let (at, mid) = (p[p.len() / 2].0, { let mut t: Vec<f64> = p.iter().map(|q| q.1).collect(); t.sort_by(f64::total_cmp); t[t.len() / 2] });
            let even = p.iter().filter(|q| (q.1 - mid).abs() < 0.2 * mid).count() as f64 > 0.6 * p.len() as f64;
            if !shut {
                for leave in [s.b, s.a] { p.reverse(); if leave > 0.0 { crop(&mut p, leave); } else { reach(&isl[s.isl].0, &mut p, mid, |t| wide(t, count(t)) / 2.0); } }
                // nothing is laid where the place is thinner than the flattest strand
                for _ in 0..2 {
                    p.reverse();
                    let k = p.windows(2).take_while(|q| q[1].1 < least).count();
                    p.drain(..k);
                    if p.len() > 1 && p[0].1 < least { let (a, b) = (p[0], p[1]); let f = (least - a.1) / (b.1 - a.1); p[0] = (between(a.0, b.0, f), least); }
                }
            }
            let lost = p.len() < 2 || p.iter().map(|q| q.1).fold(0.0, f64::max) < least * 0.98;
            if level == 0 && mid > 300.0 && (shut || even && long > 3.0 * mid) { slender.push(Slender { t: mid / U, long: long / U, at: [at[0] / U, at[1] / U], lost }); }
            if lost || length(&p) < 0.15 * w { continue; }
            // split where the number of strands changes, but not for short stretches
            let mut c: Vec<usize> = p.iter().map(|q| count(q.1)).collect();
            let (mut a, m) = (0, p.len());
            while a < m {
                let mut b = a;
                while b < m && c[b] == c[a] { b += 1; }
                if (a > 0 || b < m) && dist(p[a].0, p[b - 1].0) < 2.0 * w { let v = if a > 0 { c[a - 1] } else { c[b] }; c[a..b].fill(v); }
                a = b;
            }
            let mut ring = false;
            if shut && let Some(k) = c.iter().position(|v| *v != c[0]) { p.rotate_left(k); c.rotate_left(k); p.push(p[0]); c.push(c[m - 1]); shut = false; ring = true; }
            let (mut a, m) = (0, p.len());
            while a + 1 < m {
                let n = c[a];
                let mut b = a + 1;
                while b < m && c[b] == n { b += 1; }
                let mut q: Line = p[a..(b + 1).min(m)].to_vec();
                if a > 0 || ring { let t = q[0].1; crop(&mut q, 0.45 * wide(t, n)); }
                if b < m || ring { q.reverse(); let t = q[0].1; crop(&mut q, 0.45 * wide(t, n)); q.reverse(); }
                a = b;
                if q.len() < 2 || length(&q) < 0.1 * w { continue; }
                for j in 0..n {
                    let z = slim(&beside(&q, shut, n, j, free, &wide), shut, 60.0);
                    // the mean width along it
                    let (mut len, mut sum) = (0.0, 0.0);
                    for k in 0..if shut { z.len() } else { z.len() - 1 } { let (u, v) = (z[k], z[(k + 1) % z.len()]); let d = dist(u.0, v.0); len += d; sum += d * (u.1 + v.1) / 2.0; }
                    if len > 0.0 { out.push(self.lay(kind, z.iter().map(|q| [(q.0[0] / U) as f32, (q.0[1] / U) as f32]).collect(), z.iter().map(|q| (q.1 / U) as f32).collect(), shut, sum / len / U, false)); }
                }
            }
        }
        out
    }

    /// Support in places too narrow for rows: one strand around each, or along its middle. The rim of the area is the middle of a strand.
    pub fn slats(&self, l: &[Ring]) -> Vec<Run> {
        islands(l).iter().filter(|i| total(i) > 0.5 * U * U).flat_map(|i| {
            if offset(i, -0.2 * U, 50.0).is_empty() { self.beads(&offset(i, self.w() / 2.0, 50.0), Kind::Support, 1, &mut vec![]) } else { i.iter().map(|r| self.ring(Kind::Support, r)).collect() }
        }).collect()
    }
    /// Lines that follow the outline, one inside the other: for solid places too narrow for rows side by side.
    pub fn rows(&self, l: &[Ring]) -> Vec<Run> {
        let (w, sp, lo) = (self.w(), self.gap(), self.h() * 1.02 * U);
        let (mut r, mut out) = (offset(l, sp / 2.0, 100.0), vec![]);
        while !r.is_empty() {
            let (t, n) = self.split(&r, sp + (lo - w + sp) / 2.0, 0.35);
            if !n.is_empty() { out.extend(self.beads(&n, Kind::Solid, 1, &mut vec![])); }
            out.extend(offset(&t, -sp / 2.0, 100.0).iter().map(|r| self.ring(Kind::Solid, r)));
            r = offset(&t, -sp, 100.0);
        }
        out
    }

    /// The outline of the first layer, drawn in a little: it is squeezed onto the plate and spreads. Thin places keep their width.
    fn foot(&self, l: &[Ring]) -> Area {
        let (f, w) = (self.o.foot * U, self.w());
        if f <= 0.0 { return l.to_vec(); }
        let mut n = sub(l, &offset(&open(l, w * 0.8 + f, 50.0), 60.0, 20.0));
        n.retain(|r| size(r) < 0.0 || size(r) > 0.3 * w * w);
        let s = offset(l, -f, 20.0);
        if n.is_empty() { s } else { or(&[&s, &n]) }
    }

    pub fn shell(&self, l: &[Ring], corner: [f32; 2]) -> Shell {
        let drawn;
        let l = if self.first { drawn = self.foot(l); &drawn } else { l };
        let (w, sp, lo, walls, tol) = (self.w(), self.gap(), self.h() * 1.02 * U, self.o.walls, 100.0);
        // where the inner side of the last wall lies, and how far the filling reaches into it
        let (inset, lap) = (w / 2.0 + (walls as f64 - 0.5) * sp, 0.1 * U);
        let (mut loops, mut small, mut s): (Vec<Area>, Vec<Run>, Shell) = (vec![], vec![], Shell::default());
        if self.roomy(l, inset + 1.2 * sp, tol) {
            for k in 0..walls { loops.push(offset(l, -(w / 2.0 + k as f64 * sp), tol)); }
            s.room = offset(l, -(inset + sp / 2.0 - lap), tol);
        } else {
            let mut r = l.to_vec();
            for k in 0..walls {
                if r.is_empty() { break; }
                let own = if k > 0 { sp } else { w };
                let (t, n) = self.split(&r, (own + sp) / 2.0 + (lo - w + sp) / 2.0, 0.35);
                if !n.is_empty() { small.extend(self.beads(&n, if k > 0 { Kind::Inner } else { Kind::Outer }, k, &mut s.slender)); }
                loops.push(offset(&t, -own / 2.0, tol));
                r = offset(&t, -(own + sp) / 2.0, tol);
            }
            if !r.is_empty() { let (t, n) = self.split(&r, 0.85 * sp, 0.5); if !n.is_empty() { small.extend(self.beads(&n, Kind::Inner, walls, &mut s.slender)); } s.room = offset(&t, -(sp / 2.0 - lap), tol); }
        }
        // each contour with the walls behind it: inside first, the one that is seen last
        let outer = loops.first().cloned().unwrap_or_default();
        let near = Near::new(&outer);
        let mut groups: Vec<Vec<Run>> = vec![vec![]; outer.len()];
        for l in loops.iter().skip(1).rev() { for r in l { if let Some(g) = groups.get_mut(near.find(r[0][0] as f64, r[0][1] as f64).1) { g.push(self.ring(Kind::Inner, r)); } } }
        for (g, r) in groups.iter_mut().zip(&outer) { g.push(self.ring(Kind::Outer, r)); }
        let ends: Vec<_> = groups.iter().map(|g| (g[0].start(), g[g.len() - 1].start(), false)).collect();
        let mut at = corner;
        for (k, _) in tour(&ends, at) { at = ends[k].1; s.runs.extend(std::mem::take(&mut groups[k]).into_iter().map(Arc::new)); }
        let ends: Vec<_> = small.iter().map(|r| (r.start(), r.end(), !r.closed)).collect();
        for (k, back) in tour(&ends, at) { s.runs.push(Arc::new(if back { small[k].turned() } else { small[k].clone() })); }
        s
    }
    /// Shrinks by a little more than all walls. If the area is exactly what a shape without narrow places would keep, there are none.
    fn roomy(&self, l: &[Ring], d: f64, tol: f64) -> bool {
        let step = 2.0 * (1.0 - tol / d).acos();
        let (mut long, mut turn) = (0.0, 0.0);
        for r in l {
            long += around(r);
            for i in 0..r.len() { let w = bend(r[(i + r.len() - 1) % r.len()].map(|v| v as f64), r[i].map(|v| v as f64), r[(i + 1) % r.len()].map(|v| v as f64)); if w > 2.2 { return false; } turn += if w > 0.0 || -w < step { (w / 2.0).tan() } else { w / 2.0 }; }
        }
        !l.is_empty() && (total(&offset(l, -d, tol)) - (total(l) - long * d + turn * d * d)).abs() < 2e-4 * long * d + 1e4
    }
}

/// How far the line turns at b, above 0 to the left.
fn bend(a: P2, b: P2, c: P2) -> f64 { let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]); (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]) }
/// Turns a loop so that it begins where it should. In the middle of a straight side it gets a corner there.
fn begin(p: &mut Vec<P2>, at: Start) {
    let n = p.len();
    let side = |i: usize| (p[i], p[(i + 1) % n]);
    let to = match at {
        Start::Near(q, r) => (0..n).map(|i| { let (a, b) = side(i); let d = [b[0] - a[0], b[1] - a[1]]; let t = (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-9)).clamp(0.0, 1.0); let c = between(a, b, t); (dist(c, q), i, c) }).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|m| m.0 < r).map(|m| (m.1, m.2)),
        Start::Any(s) => {
            let all: f64 = (0..n).map(|i| { let (a, b) = side(i); dist(a, b) }).sum();
            let mut left = all * ((u64::from(s) * 2_654_435_761 % 1000) as f64 / 1000.0);
            (0..n).find_map(|i| { let (a, b) = side(i); let d = dist(a, b); if left <= d { Some((i, between(a, b, left / d.max(1e-9)))) } else { left -= d; None } })
        }
        _ => None,
    };
    let k = match to { Some((i, c)) => { let (a, b) = side(i); if dist(a, c) < 500.0 { i } else if dist(b, c) < 500.0 { (i + 1) % n } else { p.insert(i + 1, c); i + 1 } } None => seam(p, at) };
    p.rotate_left(k);
}
/// Where a loop starts: at a corner if it has one (those that point inwards hide the seam best), else always at the same side.
fn seam(p: &[P2], at: Start) -> usize {
    let n = p.len();
    let best = |v: &dyn Fn(usize) -> f64| (0..n).max_by(|a, b| v(*a).total_cmp(&v(*b)).then(b.cmp(a))).unwrap_or(0);
    if at == Start::Back { return best(&|i| p[i][1] + p[i][0] * 1e-3); }
    let v = |i: usize| { let w = bend(p[(i + n - 1) % n], p[i], p[(i + 1) % n]); (if w < -0.45 { 4e7 } else if w > 0.45 { 2e7 } else { 0.0 }) + p[i][1] + p[i][0] * 0.3 };
    best(&v)
}
fn between(a: P2, b: P2, f: f64) -> P2 { [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f] }
fn length(p: &Line) -> f64 { p.windows(2).map(|q| dist(q[0].0, q[1].0)).sum() }
/// Takes d off the front of a line.
fn crop(p: &mut Line, mut d: f64) {
    while p.len() > 2 && d >= dist(p[0].0, p[1].0) { d -= dist(p[0].0, p[1].0); p.remove(0); }
    if p.len() < 2 { return; }
    let (a, b) = (p[0], p[1]);
    let f = (d / dist(a.0, b.0).max(1e-9)).min(0.95);
    p[0] = (between(a.0, b.0, f), a.1 + (b.1 - a.1) * f);
}
/// Carries the front of a line on, straight ahead, until its round end touches the outline. `mid` = the usual thickness, `end` = how long the round end is for a thickness.
fn reach(isl: &[Ring], p: &mut Line, mid: f64, end: impl Fn(f64) -> f64) {
    let m = p.len();
    if m < 2 { return; }
    let e = p[0].0;
    let mut k = 1;
    while k < m - 1 && dist(p[k].0, e) < 0.8 * p[k].1 { k += 1; }
    let d = dist(e, p[k].0).max(1e-9);
    let u = [(e[0] - p[k].0[0]) / d, (e[1] - p[k].0[1]) / d];
    let g = if has(isl, e[0], e[1]) { ahead(isl, e, u).min(3.0 * mid + 4000.0) } else { 0.0 };
    // close to a blunt end the end face is the nearest wall, so the thickness is taken from further back
    let mut r = 0;
    while r < m - 1 && p[r].1 > 1.8 * (g + dist(p[r].0, e)) { r += 1; }
    let mut q = r;
    while q < m - 1 && dist(p[q].0, p[r].0) < 0.8 * p[r].1 { q += 1; }
    let slope = if q > r { ((p[r].1 - p[q].1) / dist(p[r].0, p[q].0).max(1e-9)).min(0.0) } else { 0.0 };
    for j in 0..r { p[j].1 = (p[r].1 + slope * dist(p[j].0, p[r].0)).max(0.0); }
    let add = g - if slope < -0.05 { 0.0 } else { end((p[0].1 + slope * g).max(0.0)) };
    if add > 0.0 { p.insert(0, ([e[0] + u[0] * add, e[1] + u[1] * add], (p[0].1 + slope * add).max(0.0))); } else { crop(p, -add); }
}
/// How far it is to the outline in one direction.
fn ahead(l: &[Ring], o: P2, u: P2) -> f64 {
    let mut best = f64::INFINITY;
    let c = |p: Pt| { let v = [p[0] as f64 - o[0], p[1] as f64 - o[1]]; (u[0] * v[1] - u[1] * v[0], u[0] * v[0] + u[1] * v[1]) };
    for r in l { let mut a = c(r[r.len() - 1]); for q in r { let b = c(*q); if (a.0 > 0.0) != (b.0 > 0.0) { let t = a.1 + (b.1 - a.1) * a.0 / (a.0 - b.0); if t > 0.0 && t < best { best = t; } } a = b; } }
    if best.is_finite() { best } else { 0.0 }
}
/// One of n strands side by side, the j-th from the right: moved sideways from the middle line, corners stay sharp.
fn beside(p: &Line, shut: bool, n: usize, j: usize, free: f64, wide: &impl Fn(f64, usize) -> f64) -> Line {
    let m = p.len();
    (0..m).map(|k| {
        let (o, t) = p[k];
        let (u, v) = ((shut || k > 0).then(|| p[(k + m - 1) % m].0), (shut || k + 1 < m).then(|| p[(k + 1) % m].0));
        let mut d = [0.0; 2];
        if let Some(u) = u { let l = dist(o, u).max(1e-9); d[0] += (o[0] - u[0]) / l; d[1] += (o[1] - u[1]) / l; }
        if let Some(v) = v { let l = dist(o, v).max(1e-9); d[0] += (v[0] - o[0]) / l; d[1] += (v[1] - o[1]) / l; }
        let l = dist(d, [0.0; 2]).max(1e-9);
        let f = (j as f64 - (n as f64 - 1.0) / 2.0) * (t - free) / n as f64 / if u.is_some() && v.is_some() { (l / 2.0).max(0.5) } else { 1.0 };
        ([o[0] - d[1] / l * f, o[1] + d[0] / l * f], wide(t, n))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::area::clean;
    fn mm(p: &[(f64, f64)]) -> Ring { p.iter().map(|p| [(p.0 * U).round() as i64, (p.1 * U).round() as i64]).collect() }
    /// Paints every strand on a fine grid: how much of the area is covered (1 = all), how much lies outside of it, and how much is laid compared with what is needed.
    pub fn painted(l: &[Ring], runs: &[Arc<Run>], room: &[Ring], step: f64) -> (f64, f64) {
        let b = crate::area::box_of(l);
        // the lines of the filling end at the rim of the room, with half their width beyond it
        let room = &offset(room, 0.225 * U, 50.0);
        let (x0, y0) = (b[0] as f64 / U - 1.0, b[1] as f64 / U - 1.0);
        let (nx, ny) = (((b[2] as f64 / U - x0 + 1.0) / step) as usize, ((b[3] as f64 / U - y0 + 1.0) / step) as usize);
        let mut g = vec![false; nx * ny];
        for r in runs { let m = r.p.len(); for i in 0..if r.closed { m } else { m - 1 } {
            let (a, c) = (r.p[i].map(|v| v as f64), r.p[(i + 1) % m].map(|v| v as f64));
            let (wa, wc) = if r.ws.is_empty() { (r.w, r.w) } else { (r.ws[i] as f64, r.ws[(i + 1) % m] as f64) };
            let w = wa.max(wc) / 2.0;
            let f = |v: f64, o: f64, n: usize| (((v - o) / step).max(0.0) as usize).min(n - 1);
            for y in f(a[1].min(c[1]) - w, y0, ny)..=f(a[1].max(c[1]) + w, y0, ny) { for x in f(a[0].min(c[0]) - w, x0, nx)..=f(a[0].max(c[0]) + w, x0, nx) {
                let q = [x0 + (x as f64 + 0.5) * step, y0 + (y as f64 + 0.5) * step];
                let e = [c[0] - a[0], c[1] - a[1]];
                let t = (((q[0] - a[0]) * e[0] + (q[1] - a[1]) * e[1]) / (e[0] * e[0] + e[1] * e[1]).max(1e-12)).clamp(0.0, 1.0);
                if dist(q, [a[0] + e[0] * t, a[1] + e[1] * t]) <= (wa + (wc - wa) * t) / 2.0 { g[y * nx + x] = true; }
            } }
        } }
        let (mut all, mut hit, mut out) = (0.0, 0.0, 0.0);
        for y in 0..ny { for x in 0..nx { let q = [(x0 + (x as f64 + 0.5) * step) * U, (y0 + (y as f64 + 0.5) * step) * U]; let (i, c) = (has(l, q[0], q[1]), g[y * nx + x]); if i && !has(room, q[0], q[1]) { all += 1.0; if c { hit += 1.0; } } if c && !i { out += 1.0; } } }
        (hit / all, out / all)
    }

    #[test]
    fn walls_of_a_block() {
        let o = Settings::default();
        let l = vec![mm(&[(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)])];
        let s = Bench { o: &o, first: false, h: o.thick(false), seam: Start::Hidden }.shell(&l, [0.0, 0.0]);
        assert_eq!(s.runs.iter().map(|r| r.kind).collect::<Vec<_>>(), [Kind::Inner, Kind::Inner, Kind::Outer]);
        // the outer strand touches the face with its side
        assert!((s.runs[2].len - (2.0 * (39.55 + 19.55))).abs() < 1e-3 && s.slender.is_empty());
        let (hit, out) = painted(&l, &s.runs, &s.room, 0.02);
        assert!(hit > 0.995 && out == 0.0, "{hit} {out}");
        // the first layer is drawn in by 0.15 mm
        let f = Bench { o: &o, first: true, h: o.thick(true), seam: Start::Hidden }.shell(&l, [0.0, 0.0]);
        assert!((f.runs[2].len - 2.0 * (39.25 + 19.25)).abs() < 1e-3, "{}", f.runs[2].len);
    }
    #[test]
    fn thin_walls_are_filled_and_nothing_sticks_out() {
        let o = Settings::default();
        let bench = Bench { o: &o, first: false, h: o.thick(false), seam: Start::Hidden };
        let mut worst = (1.0f64, 0.0f64);
        for k in 0..24 {
            let t = 0.35 + k as f64 * 0.157;
            // a wall with a corner, one that gets thicker, and one that is round
            let shapes = [vec![mm(&[(0.0, 0.0), (30.0, 0.0), (30.0, 25.0), (30.0 - t, 25.0), (30.0 - t, t), (0.0, t)])], vec![mm(&[(0.0, 0.0), (30.0, 0.0), (30.0, 2.0 * t), (0.0, t)])], {
                let c = |r: f64| (0..160).map(|i| { let a = i as f64 / 160.0 * std::f64::consts::TAU; [((20.0 + r * a.cos()) * U) as i64, ((20.0 + r * a.sin()) * U) as i64] }).collect::<Ring>(); let mut h = c(12.0 - t); h.reverse(); vec![c(12.0), h] }];
            for (i, l) in shapes.iter().enumerate() {
                let l = clean(l);
                let s = bench.shell(&l, [0.0, 0.0]);
                let (hit, out) = painted(&l, &s.runs, &s.room, 0.05);
                let vol: f64 = s.runs.iter().map(|r| r.vol).sum();
                assert!(hit > 0.9 && out < 0.012, "{t:.2} mm, shape {i}: {hit:.3} covered, {out:.3} outside, {vol:.2} mm³");
                worst = (worst.0.min(hit), worst.1.max(out));
                // what is laid is what is needed, give or take the round sides at the faces
                let need = (total(&l) - total(&and(&l, &s.room))) / U / U * o.layer;
                assert!((vol / need - 1.0).abs() < 0.16, "{t:.2} mm, shape {i}: {vol:.2} laid, {need:.2} needed");
            }
        }
        println!("at least {:.1} % covered, at most {:.2} % outside", worst.0 * 100.0, worst.1 * 100.0);
    }
}

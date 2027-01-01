//! What the tool does, move by move. A way is put together from short straight pieces, cuts the block as it goes, and becomes lines and arcs
//! at the end.
use crate::block::Block;
use crate::cutter::{Cutter, P3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Go { /** As fast as the machine can, through air only. */ Rapid, Line, /** Around `mid`, to the left or to the right. */ Arc { mid: [f64; 2], left: bool } }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move { pub to: P3, pub go: Go, /** mm/min */ pub feed: f64 }

/// How far an arc may be off the pieces it stands for, mm.
pub const ARC: f64 = 0.004;

/// A place where the outline is not cut through, so that the part stays in the plate: middle, direction of the outline, half as long and half as wide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tab { pub mid: [f64; 2], pub way: [f64; 2], pub half: f64, pub side: f64, pub top: f64 }
impl Tab {
    /// The stretch of a straight way on which a tool of this radius would cut it.
    fn on(&self, a: [f64; 2], b: [f64; 2], r: f64) -> Option<(f64, f64)> {
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        for (w, h) in [(self.way, self.half + r), ([-self.way[1], self.way[0]], self.side)] {
            let f = |p: [f64; 2]| (p[0] - self.mid[0]) * w[0] + (p[1] - self.mid[1]) * w[1];
            let (p, q) = (f(a), f(b));
            if (q - p).abs() < 1e-12 { if p.abs() > h { return None; } continue; }
            let (u, v) = ((-h - p) / (q - p), (h - p) / (q - p));
            (t0, t1) = (t0.max(u.min(v)), t1.min(u.max(v)));
        }
        (t0 < t1).then_some((t0, t1))
    }
}

pub struct Trail<'a> {
    pub block: &'a mut Block, pub cutter: Cutter, pub moves: Vec<Move>, pub at: Option<P3>,
    /// Here nothing is in the way.
    pub safe: f64, pub down: f64, pub tabs: &'a [Tab],
    /// The top of what holds the part, and how fast it goes through air.
    pub least: f64, pub quick: f64,
    /// Pieces that are not lines and arcs yet, with their feed.
    raw: Vec<(P3, f64)>,
}
pub fn far(a: [f64; 2], b: [f64; 2]) -> f64 { (a[0] - b[0]).hypot(a[1] - b[1]) }
fn flat(p: P3) -> [f64; 2] { [p[0], p[1]] }

impl<'a> Trail<'a> {
    pub fn new(block: &'a mut Block, cutter: Cutter, safe: f64, down: f64, tabs: &'a [Tab]) -> Self { Self { block, cutter, moves: vec![], at: None, safe, down, tabs, least: crate::block::GONE.into(), quick: 1000.0, raw: vec![] } }
    fn rapid(&mut self, to: P3) { self.flush(); if self.at != Some(to) { self.moves.push(Move { to, go: Go::Rapid, feed: 0.0 }); self.at = Some(to); } }
    /// Straight on, cutting.
    fn cut(&mut self, to: P3, feed: f64) {
        let Some(a) = self.at else { return };
        if a == to { return; }
        // on a gentle slope as if it were level, a hair too high: much faster, and never less than what is there
        let gentle = self.cutter.round == 0.0 && self.cutter.cone.is_none() && a[2] != to[2] && (a[2] - to[2]).abs() < 0.12 && far(flat(a), flat(to)) > 1e-6;
        if gentle { let z = a[2].max(to[2]); self.block.cut(&self.cutter, [a[0], a[1], z], [to[0], to[1], z]); } else { self.block.cut(&self.cutter, a, to); }
        if self.raw.is_empty() { self.raw.push((a, feed)); }
        self.raw.push((to, feed));
        self.at = Some(to);
    }
    pub fn to(&mut self, to: P3, feed: f64) {
        let Some(a) = self.at else { return };
        // over what holds the part, up and down its sides at 45°
        let low = a[2].min(to[2]);
        let near: Vec<&Tab> = self.tabs.iter().filter(|t| low < t.top - 1e-6 && t.on(flat(a), flat(to), self.cutter.r + t.top - low).is_some()).collect();
        if near.is_empty() { self.cut(to, feed); return; }
        let mut at: Vec<f64> = vec![0.0, 1.0];
        for t in &near { for r in [self.cutter.r, self.cutter.r + t.top - low] { if let Some((u, v)) = t.on(flat(a), flat(to), r) { at.extend([u, v]); } } }
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        let r = self.cutter.r;
        for w in at.windows(2) {
            // both ends as seen from the middle of the stretch, as it may begin or end beside a bridge
            let m = (w[0] + w[1]) / 2.0;
            let p = |t: f64| [0, 1, 2].map(|k| a[k] + (to[k] - a[k]) * t);
            let (mut u, mut v) = (p(w[0]), p(w[1]));
            let q = p(m);
            for t in &near {
                if t.on(flat(q), flat(q), r + t.top - low).is_none() { continue; }
                let up = |p: P3| t.top - (((p[0] - t.mid[0]) * t.way[0] + (p[1] - t.mid[1]) * t.way[1]).abs() - t.half - r).max(0.0);
                u[2] = u[2].max(up(u));
                v[2] = v[2].max(up(v));
            }
            self.cut(u, if self.at.is_some_and(|a| u[2] < a[2]) { self.down } else { feed });
            self.cut(v, feed);
        }
    }
    pub fn lift(&mut self) { if let Some(a) = self.at && a[2] < self.safe { self.rapid([a[0], a[1], self.safe]); } }
    /// Over this place, and down to just above what is left of the block there.
    pub fn over(&mut self, p: [f64; 2], z: f64) {
        self.lift();
        self.rapid([p[0], p[1], self.safe]);
        let near = (self.block.highest(p[0], p[1], self.cutter.r + self.block.c).max(z) + 1.0).min(self.safe);
        self.rapid([p[0], p[1], near]);
    }
    /// To another place and to just above what is left there: only as high as it has to be, if it isn't far.
    pub fn hop(&mut self, p: [f64; 2], z: f64) {
        let Some(a) = self.at else { return self.over(p, z) };
        let d = far(flat(a), p);
        if d < 1e-9 && a[2] >= self.block.highest(p[0], p[1], self.cutter.r + self.block.c) { return; }
        let h = (self.block.highest_along(flat(a), p, self.cutter.r + 1.5 * self.block.c + 0.1).max(self.least).max(a[2]).max(z) + 1.0).min(self.safe);
        if d > 60.0 || h > self.safe - 1.0 { return self.over(p, z); }
        self.rapid([a[0], a[1], h]);
        // not as a rapid: many machines don't go straight then
        self.cut([p[0], p[1], h], self.quick);
        let near = (self.block.highest(p[0], p[1], self.cutter.r + self.block.c).max(z) + 1.0).min(h);
        self.rapid([p[0], p[1], near]);
    }
    /// Straight up and down in a hole, always as fast as is safe.
    pub fn plumb(&mut self, z: f64) { if let Some(a) = self.at { self.rapid([a[0], a[1], z]); } }
    pub fn flush(&mut self) {
        let l = std::mem::take(&mut self.raw);
        if l.len() < 2 { return; }
        let mut i = 0;
        while i + 1 < l.len() {
            let f = l[i + 1].1;
            let mut j = i + 1;
            while j + 1 < l.len() && l[j + 1].1 == f { j += 1; }
            // pieces of the same feed; those at one height may be arcs
            let p: Vec<P3> = l[i..=j].iter().map(|q| q.0).collect();
            fit(&p, f, &mut self.moves);
            i = j;
        }
    }
    pub fn done(mut self) -> Vec<Move> { self.lift(); self.flush(); self.moves }
}

/// The circle through three places.
fn circle(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> Option<([f64; 2], f64)> {
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
    let d = 2.0 * (u[0] * v[1] - u[1] * v[0]);
    if d.abs() < 1e-9 { return None; }
    let (p, q) = (u[0] * u[0] + u[1] * u[1], v[0] * v[0] + v[1] * v[1]);
    let m = [(v[1] * p - u[1] * q) / d, (u[0] * q - v[0] * p) / d];
    Some(([a[0] + m[0], a[1] + m[1]], m[0].hypot(m[1])))
}
/// Whether these pieces are one arc, and which.
fn arc(p: &[P3]) -> Option<([f64; 2], bool)> {
    let n = p.len();
    if n < 4 { return None; }
    let (a, b, c) = (flat(p[0]), flat(p[n / 2]), flat(p[n - 1]));
    let (m, r) = circle(a, b, c)?;
    if !(0.05..=1500.0).contains(&r) { return None; }
    let turn = |a: [f64; 2], b: [f64; 2]| { let (u, v) = ([a[0] - m[0], a[1] - m[1]], [b[0] - m[0], b[1] - m[1]]); (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]) };
    let left = turn(a, flat(p[1])) > 0.0;
    let mut all = 0.0;
    for w in p.windows(2) {
        let (a, b) = (flat(w[0]), flat(w[1]));
        let t = turn(a, b);
        // each corner on it, and each piece no further inside than the same measure
        if (t > 0.0) != left || t.abs() > 0.6 || (far(b, m) - r).abs() > ARC || r * (1.0 - (t / 2.0).cos()) > ARC * 2.0 { return None; }
        all += t.abs();
    }
    (all < 3.0).then_some((m, left))
}
/// Lines and arcs for a row of places.
fn fit(p: &[P3], feed: f64, out: &mut Vec<Move>) {
    let mut i = 0;
    while i + 1 < p.len() {
        let level = |j: usize| (p[j][2] - p[i][2]).abs() < 1e-9;
        // as long as it stays one arc: doubling, then halving
        let mut most = i + 1;
        let mut best = None;
        if i + 3 < p.len() && level(i + 1) && level(i + 2) && level(i + 3) {
            let mut end = i + 1;
            while end + 1 < p.len() && level(end + 1) { end += 1; }
            if let Some(q) = arc(&p[i..=i + 3]) {
                let (mut lo, mut step) = (i + 3, 4);
                best = Some(q);
                while step > 0 { let t = (lo + step).min(end); if t > lo && let Some(q) = arc(&p[i..=t]) { (lo, best) = (t, Some(q)); step *= 2; } else { step /= 2; } }
                most = lo;
            }
        }
        if let Some((mid, left)) = best { out.push(Move { to: p[most], go: Go::Arc { mid, left }, feed }); i = most; continue; }
        // a straight line over as many as lie on it
        let mut j = i + 1;
        while j + 1 < p.len() && j - i < 400 && straight(&p[i..=j + 1]) { j += 1; }
        out.push(Move { to: p[j], go: Go::Line, feed });
        i = j;
    }
}
fn straight(p: &[P3]) -> bool {
    let (a, b) = (p[0], p[p.len() - 1]);
    let d = [0, 1, 2].map(|k| b[k] - a[k]);
    let l2 = d.iter().map(|v| v * v).sum::<f64>();
    if l2 < 1e-12 { return false; }
    let mut last = 0.0;
    p[1..].iter().all(|q| { let v = [0, 1, 2].map(|k| q[k] - a[k]); let t = (0..3).map(|k| v[k] * d[k]).sum::<f64>() / l2; let off = (0..3).map(|k| (v[k] - d[k] * t).powi(2)).sum::<f64>(); let ok = off < 0.002f64.powi(2) && t >= last; last = t; ok })
}

/// An arc as short straight pieces, no further off than `tol`.
pub fn trace(a: P3, m: &Move, tol: f64) -> Vec<P3> {
    let Go::Arc { mid, left } = m.go else { return vec![m.to] };
    let (u, v) = ([a[0] - mid[0], a[1] - mid[1]], [m.to[0] - mid[0], m.to[1] - mid[1]]);
    let r = u[0].hypot(u[1]);
    let r2 = v[0].hypot(v[1]);
    let mut t = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
    // from a place to itself is once around
    if left && t <= 1e-9 { t += std::f64::consts::TAU; } else if !left && t >= -1e-9 { t -= std::f64::consts::TAU; }
    let n = (t.abs() / (2.0 * (1.0 - tol / r.max(tol * 2.0)).acos())).ceil().max(1.0) as usize;
    (1..=n).map(|i| {
        if i == n { return m.to; }
        let k = i as f64 / n as f64;
        let (s, c) = (t * k).sin_cos();
        let q = 1.0 + (r2 / r.max(1e-9) - 1.0) * k;
        [mid[0] + (u[0] * c - u[1] * s) * q, mid[1] + (u[1] * c + u[0] * s) * q, a[2] + (m.to[2] - a[2]) * k]
    }).collect()
}

/// Seconds for each move. The machine speeds up, slows down and goes around corners as a usual controller does.
pub fn times(from: P3, l: &[Move], rapid: f64, accel: f64) -> Vec<f64> {
    let n = l.len();
    let (mut long, mut v, mut ends) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    let mut a = from;
    for m in l {
        let d = [0, 1, 2].map(|k| m.to[k] - a[k]);
        let s = d.iter().map(|v| v * v).sum::<f64>().sqrt();
        let (len, u, w) = match m.go {
            Go::Arc { mid, left } => {
                let t = |p: P3| { let (x, y) = (p[0] - mid[0], p[1] - mid[1]); let r = x.hypot(y).max(1e-9); if left { [-y / r, x / r, 0.0] } else { [y / r, -x / r, 0.0] } };
                let p = trace(a, m, 0.05);
                let mut q = a;
                (p.iter().map(|p| { let l = (0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f64>().sqrt(); q = *p; l }).sum(), t(a), t(m.to))
            }
            _ => { let u = d.map(|v| v / s.max(1e-12)); (s, u, u) }
        };
        let top = if m.go == Go::Rapid { rapid } else { m.feed } / 60.0;
        // round a tight arc no faster than the acceleration holds it
        let top = if let Go::Arc { mid, .. } = m.go { top.min((accel * far(flat(m.to), mid)).sqrt()) } else { top };
        long.push(len);
        v.push(top.max(1e-3));
        ends.push((u, w));
        a = m.to;
    }
    let mut j = vec![0.0f64; n + 1];
    for i in 1..n {
        if long[i] < 1e-9 || long[i - 1] < 1e-9 || (l[i].go == Go::Rapid) != (l[i - 1].go == Go::Rapid) { continue; }
        let c = (0..3).map(|k| ends[i - 1].1[k] * ends[i].0[k]).sum::<f64>();
        let s = (0.5 * (1.0 + c)).max(0.0).sqrt();
        // a hundredth of a millimetre beside the corner
        j[i] = if c > 0.999_99 { f64::INFINITY } else { accel * 0.01 * s / (1.0 - s).max(1e-9) }.min(v[i].min(v[i - 1]).powi(2));
    }
    for i in (0..n).rev() { j[i] = j[i].min(j[i + 1] + 2.0 * accel * long[i]); }
    for i in 0..n { j[i + 1] = j[i + 1].min(j[i] + 2.0 * accel * long[i]); }
    (0..n).map(|i| {
        let (p, q) = (j[i], j[i + 1]);
        let top = ((2.0 * accel * long[i] + p + q) / 2.0).sqrt();
        let u = p.sqrt() + q.sqrt();
        if top <= v[i] { (2.0 * top - u).max(0.0) / accel } else { (2.0 * v[i] - u).max(0.0) / accel + (long[i] - (2.0 * v[i] * v[i] - p - q) / (2.0 * accel)) / v[i] }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn trail(b: &mut Block) -> Trail<'_> { Trail::new(b, Cutter::flat(4.0), 20.0, 50.0, &[]) }
    #[test]
    fn rings_become_arcs() {
        let mut b = Block::new([0.0; 3], [40.0, 40.0, 10.0], 0.5, 10_000);
        let mut t = trail(&mut b);
        t.over([30.0, 20.0], 9.0);
        t.to([30.0, 20.0, 9.0], 50.0);
        for i in 1..=200 { let (s, c) = (f64::from(i) / 200.0 * std::f64::consts::TAU).sin_cos(); t.to([20.0 + 10.0 * c, 20.0 + 10.0 * s, 9.0], 300.0); }
        t.to([30.0, 25.0, 9.0], 300.0);
        let l = t.done();
        let arcs: Vec<_> = l.iter().filter_map(|m| if let Go::Arc { mid, left } = m.go { Some((mid, left)) } else { None }).collect();
        assert!((2..=4).contains(&arcs.len()) && arcs.iter().all(|a| a.1 && far(a.0, [20.0, 20.0]) < 0.01), "{l:?}");
        assert!(l.len() < 12);
        // back to pieces, all on the circle
        let mut a = l[2].to;
        for m in &l[3..] { if matches!(m.go, Go::Arc { .. }) { for p in trace(a, m, 0.001) { assert!((far([p[0], p[1]], [20.0, 20.0]) - 10.0).abs() < 0.005); } } a = m.to; }
    }
    #[test]
    fn it_hops_over_tabs() {
        let mut b = Block::new([0.0; 3], [40.0, 20.0, 5.0], 0.2, 100_000);
        let tabs = [Tab { mid: [20.0, 10.0], way: [1.0, 0.0], half: 2.0, side: 3.0, top: 1.5 }];
        let mut t = Trail::new(&mut b, Cutter::flat(4.0), 20.0, 50.0, &tabs);
        t.over([2.0, 10.0], -0.3);
        t.to([2.0, 10.0, -0.3], 50.0);
        t.to([38.0, 10.0, -0.3], 300.0);
        t.done();
        assert!((b.highest(20.0, 10.0, 1.7) - 1.5).abs() < 1e-6 && b.highest(13.0, 10.0, 1.5) < 0.0 && b.highest(27.5, 10.0, 1.5) < 0.0);
    }
    #[test]
    fn time() {
        // 60 mm at 600 mm/min with 100 mm/s²: 6 s, and a tenth for speeding up and slowing down
        let l = [Move { to: [60.0, 0.0, 0.0], go: Go::Line, feed: 600.0 }];
        assert!((times([0.0; 3], &l, 1000.0, 100.0)[0] - 6.1).abs() < 1e-9);
        // a stop in the middle of a straight line is none
        let l = [Move { to: [30.0, 0.0, 0.0], go: Go::Line, feed: 600.0 }, Move { to: [60.0, 0.0, 0.0], go: Go::Line, feed: 600.0 }];
        assert!((times([0.0; 3], &l, 1000.0, 100.0).iter().sum::<f64>() - 6.1).abs() < 1e-9);
    }
}

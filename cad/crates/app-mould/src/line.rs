//! A line between the halves that goes up and down: seen from one side it is a path, the same all the way through the block.
//!
//! All that counts is the edge of the part's shadow. Right inside of it the part stands from one height to another, and the line has to pass between these two.
//! So every place along the path gives a corridor, and the path is laid through it: level as long as it can be, with slopes as gentle as there is room for.
use crate::see::{Skin, View};
use crate::slide::Slide;
use kern_math::{Vec2, Vec3};

/// Heights along a direction that lies square to the way the mould opens. One point is level everywhere.
#[derive(Clone, Debug)]
pub struct Line { pub along: Vec2, pub pts: Vec<Vec2> }

impl Line {
    pub fn level(h: f64) -> Self { Self { along: Vec2::new(1.0, 0.0), pts: vec![Vec2::new(0.0, h)] } }
    pub fn is_level(&self) -> bool { self.pts.len() == 1 }
    pub fn at(&self, p: Vec2) -> f64 { self.high(p.dot(self.along)) }
    fn high(&self, u: f64) -> f64 {
        let p = &self.pts;
        let i = p.partition_point(|p| p.x < u);
        if i == 0 { return p[0].y; }
        let Some(b) = p.get(i) else { return p[i - 1].y };
        let a = p[i - 1];
        if b.x - a.x < 1e-12 { b.y } else { a.y + (b.y - a.y) * (u - a.x) / (b.x - a.x) }
    }
    /// The height that most of it lies at, and the lowest and the highest one.
    pub fn span(&self) -> (f64, f64) { self.pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p.y), a.1.max(p.y))) }
}

/// A place at the edge of the shadow, and the heights the line may have there.
#[derive(Clone, Copy, Debug)]
pub struct Rim { pub p: Vec2, pub lo: f64, pub hi: f64 }

/// The edge of the shadow of a part, by the opening that it lies at.
pub fn rims(v: &View, s: &Skin, of: &[u32], n: usize, slides: &[Slide]) -> Vec<Vec<Rim>> {
    let (bottom, top) = s.reach(v.f.z());
    let steps = 200;
    let held = |p: Vec2, h: f64| { let q = v.f.to_world(Vec3::new(p.x, p.y, h)); slides.iter().any(|s| s.holds(q)) };
    let mut out = vec![vec![]; n];
    for c in (0..v.len()).filter(|c| !v.on(*c).is_empty()) {
        for d in v.beside(c).filter(|d| of[*d] != u32::MAX) {
            // exactly where it ends between these two cells
            let (mut a, mut b) = (v.mid(c), v.mid(d));
            for _ in 0..30 { let m = (a + b) / 2.0; if v.stands(m).is_empty() { b = m; } else { a = m; } }
            let Some(back) = (a - b + (v.mid(c) - v.mid(d)) * 1e-9).normalized() else { continue };
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for off in [0.0, 2.5e-4, 2.0 * s.chord] { let t = v.stands(a + back * off); if let (Some(f), Some(l)) = (t.first(), t.last()) { lo = lo.min(f[0]); hi = hi.max(l[1]); } }
            if lo > hi { continue; }
            if !slides.is_empty() {
                // where a slide stands the halves have nothing to part
                let step = (top - bottom) / steps as f64;
                while lo > bottom && held(b, lo - step / 2.0) { lo -= step; }
                while hi < top && held(b, hi + step / 2.0) { hi += step; }
            }
            // above and below the part there is nothing to be in the way of
            out[of[d] as usize].push(Rim { p: b, lo: if lo <= bottom + 1e-6 { f64::NEG_INFINITY } else { lo }, hi: if hi >= top - 1e-6 { f64::INFINITY } else { hi } });
        }
    }
    out
}
/// Whether the line passes everywhere, but for so much.
pub fn passes(l: &Line, rims: &[Rim], slack: f64) -> bool { rims.iter().all(|r| { let h = l.at(r.p); h > r.lo - slack && h < r.hi + slack }) }

/// The corridor along one direction: where each piece of it begins and ends, and between which heights it is free.
struct Hall { edge: Vec<f64>, at: Vec<(f64, f64)>, /** Places at which the part itself is a wall from one height to the next. There the line may jump. */ cliff: Vec<f64> }
const WIDE: (f64, f64) = (f64::NEG_INFINITY, f64::INFINITY);
fn both(l: &[&Rim]) -> (f64, f64) { l.iter().fold(WIDE, |q, r| (q.0.max(r.lo), q.1.min(r.hi))) }
impl Hall {
    fn new(rims: &[Rim], along: Vec2, step: f64, walls: &[f64], slack: f64) -> Option<Self> {
        let (a, b) = rims.iter().map(|r| r.p.dot(along)).fold((f64::INFINITY, f64::NEG_INFINITY), |s, u| (s.0.min(u), s.1.max(u)));
        if a > b { return None; }
        let n = ((b - a) / step) as usize + 1;
        let mut of: Vec<Vec<&Rim>> = vec![vec![]; n];
        for r in rims { of[((r.p.dot(along) - a) / step) as usize].push(r); }
        let mut w = Self { edge: vec![a], at: vec![], cliff: vec![] };
        for (i, l) in of.iter().enumerate() {
            let (from, to) = (a + i as f64 * step, a + (i + 1) as f64 * step);
            let q = both(l);
            if q.0 <= q.1 + slack { w.at.push(q); w.edge.push(to); continue; }
            // one side of a wall of the part needs another height than the other
            let (u, p, q) = walls.iter().filter(|u| **u > from - 1e-5 && **u < to + 1e-5).find_map(|u| {
                let side = |s: f64| both(&l.iter().copied().filter(|r| (r.p.dot(along) - u) * s > 1e-5).collect::<Vec<_>>());
                let (p, q) = (side(-1.0), side(1.0));
                (p.0 <= p.1 + slack && q.0 <= q.1 + slack).then_some((*u, p, q))
            })?;
            w.at.extend([p, q]);
            w.edge.extend([u, to]);
            w.cliff.push(u);
        }
        Some(w)
    }
    fn mid(&self, i: usize) -> f64 { (self.edge[i] + self.edge[i + 1]) / 2.0 }
    fn jumps(&self, u: f64) -> bool { self.cliff.iter().any(|c| (c - u).abs() < 1e-9) }
    /// Whether the straight line between two points stays inside.
    fn holds(&self, a: Vec2, b: Vec2, slack: f64) -> bool {
        (0..self.at.len()).filter(|k| self.edge[*k] < b.x - 1e-9 && self.edge[k + 1] > a.x + 1e-9).all(|k| {
            let (lo, hi) = self.at[k];
            [self.edge[k], self.edge[k + 1]].iter().all(|u| { let t = ((u - a.x) / (b.x - a.x).max(1e-12)).clamp(0.0, 1.0); let h = a.y + (b.y - a.y) * t; h > lo - slack && h < hi + slack })
        })
    }
}

/// A path through the corridors of the edge, if there is one that is the same all the way through.
pub fn through(rims: &[Rim], levels: &[f64], along: Vec2, walls: &[f64], step: f64, slack: f64) -> Option<Line> {
    let w = Hall::new(rims, along, step, walls, slack)?;
    let n = w.at.len();
    let fits = |i: usize, h: f64| h > w.at[i].0 - 1e-6 && h < w.at[i].1 + 1e-6;
    // level, where most of it can be
    let (base, count) = levels.iter().map(|h| (*h, (0..n).filter(|i| fits(*i, *h)).count())).max_by(|a, b| a.1.cmp(&b.1).then(b.0.total_cmp(&a.0)))?;
    if count * 4 > n && let Some(l) = bumps(&w, base, levels, along, step) { return Some(l); }
    // else the shortest way through
    let mut pts = vec![];
    let (lo, hi): (Vec<f64>, Vec<f64>) = { let m = |v: f64, o: f64| if v.is_finite() { v } else { o }; w.at.iter().map(|(a, b)| { let (a, b) = (m(*a, levels[0]), m(*b, levels[levels.len() - 1])); if a > b { ((a + b) / 2.0, (a + b) / 2.0) } else { let g = (0.1 * (b - a)).min(0.2); (a + g, b - g) } }).unzip() };
    let mut i = 0;
    // from each point as far as a straight line goes: the directions that are left get fewer with every place
    let first = { let far = (1..=n).take_while(|k| { let (a, b) = (lo[..*k].iter().copied().fold(f64::NEG_INFINITY, f64::max), hi[..*k].iter().copied().fold(f64::INFINITY, f64::min)); a <= b }).last().unwrap_or(1); (lo[..far].iter().copied().fold(f64::NEG_INFINITY, f64::max) + hi[..far].iter().copied().fold(f64::INFINITY, f64::min)) / 2.0 };
    let mut h = first;
    pts.push(Vec2::new(w.mid(0), h));
    while i + 1 < n {
        let (mut a, mut b, mut j) = (f64::NEG_INFINITY, f64::INFINITY, i);
        for k in i + 1..n { if w.jumps(w.edge[k]) { break; } let d = w.mid(k) - w.mid(i); let (p, q) = (a.max((lo[k] - h) / d), b.min((hi[k] - h) / d)); if p > q { break; } (a, b, j) = (p, q, k); }
        if j == i {
            if !w.jumps(w.edge[i + 1]) { return None; }
            pts.push(Vec2::new(w.edge[i + 1], h));
            i += 1;
            h = (lo[i] + hi[i]) / 2.0;
            pts.push(Vec2::new(w.edge[i], h));
            if i + 1 < n { pts.push(Vec2::new(w.mid(i), h)); }
            continue;
        }
        let slope = if a <= 0.0 && b >= 0.0 { 0.0 } else { (a + b) / 2.0 };
        h += slope * (w.mid(j) - w.mid(i));
        i = j;
        pts.push(Vec2::new(w.mid(i), h));
    }
    (pts.len() < 120).then_some(Line { along, pts })
}

/// Level, with a bump or a dent at every place where that does not pass.
fn bumps(w: &Hall, base: f64, levels: &[f64], along: Vec2, step: f64) -> Option<Line> {
    let n = w.at.len();
    let bad: Vec<bool> = (0..n).map(|i| base < w.at[i].0 - 1e-6 || base > w.at[i].1 + 1e-6).collect();
    let mut pts = vec![];
    let mut i = 0;
    while i < n {
        if !bad[i] { i += 1; continue; }
        let j = (i..n).take_while(|k| bad[*k]).last()?;
        let (lo, hi) = w.at[i..=j].iter().fold((f64::NEG_INFINITY, f64::INFINITY), |a, s| (a.0.max(s.0), a.1.min(s.1)));
        if lo > hi + 1e-9 || (lo > base) == (hi < base) { return None; }
        // a bit past what has to be closed, so that nothing only just touches
        let (near, far) = if lo > base { (lo, hi) } else { (hi, lo) };
        let more = if far.is_finite() { (0.25 * (far - near).abs()).min(1.0) } else { 1.0 };
        let h = if more > 0.02 { near + more * (near - base).signum() } else { levels.iter().copied().filter(|h| (lo - 1e-6..=hi + 1e-6).contains(h)).min_by(|a, b| (a - near).abs().total_cmp(&(b - near).abs())).unwrap_or((lo + hi) / 2.0) };
        let rise = (h - base).abs();
        let (u0, u1) = (w.edge[i], w.edge[j + 1]);
        // the gentlest slopes that there is room for, down to 5° from upright
        let slope = |u: f64, out: f64| [1.0, 0.577, 0.268, 0.176, 0.0875, 0.0].into_iter().filter(|t| *t > 0.0 || w.jumps(u)).flat_map(|t| [step, 0.0].map(|g| (t, g))).find_map(|(t, gap)| {
            let top = Vec2::new(u + out * gap, h);
            let low = Vec2::new(top.x + out * rise * t, base);
            let (a, b) = if out < 0.0 { (low, top) } else { (top, low) };
            // it may run out beside the part, but not into the next bump
            w.holds(a, b, 1e-6).then_some(low)
        }.map(|low| (Vec2::new(u + out * gap, h), low)));
        let (a, b) = (slope(u0, -1.0)?, slope(u1, 1.0)?);
        pts.extend([a.1, a.0, b.0, b.1]);
        i = j + 1;
    }
    // two bumps that run into each other
    for k in 1..pts.len() { if pts[k].x < pts[k - 1].x { return None; } }
    Some(if pts.is_empty() { Line::level(base) } else { Line { along, pts } })
}

//! What a cam does to its follower: for every angle, how far the follower has to go until both just touch.
//!
//! Both outlines are lines through places on the true surface. Where such a line bends softly it is rounded out first, so that a circle of
//! straight pieces is a circle again: else the follower would tremble from piece to piece.
use crate::view::Line;
use kern_math::Vec2;

/// Bends of less than this many degrees are the pieces of a curve, not corners.
const SOFT: f64 = 16.0;
/// And no piece of what is left turns more than this: at a radius of 20 mm that is less than 0.00001 mm from the curve.
const FINE: f64 = 0.1;

/// A line as pieces that are short enough to be the curve itself: no piece turns more than `turn` degrees.
pub fn smooth(l: &Line, turn: f64) -> Vec<Vec2> {
    // what lies on a straight line between its neighbours says nothing, and may be off by the width of a rounding
    let mut p = l.pts.clone();
    let mut i = 0;
    while p.len() > 3 && i < p.len() {
        let n = p.len();
        let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
        let d = c - a;
        if d.norm() < 1e-9 || d.cross(b - a).abs() / d.norm() < 2e-5 && (b - a).dot(d) > 0.0 && (c - b).dot(d) > 0.0 { p.remove(i); i = i.saturating_sub(1); } else { i += 1; }
    }
    let n = p.len();
    if n < 3 { return p; }
    // the direction at a corner: of the circle through it and its neighbours. None where it is sharp
    let way: Vec<Option<Vec2>> = (0..n).map(|i| {
        let (u, w) = (p[i] - p[(i + n - 1) % n], p[(i + 1) % n] - p[i]);
        let (a, b) = (u.norm(), w.norm());
        if u.cross(w).atan2(u.dot(w)).to_degrees().abs() > SOFT { return None; }
        (u * (b / a) + w * (a / b)).normalized()
    }).collect();
    let mut out = vec![];
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let d = b - a;
        let l = d.norm();
        out.push(a);
        let line = d * (1.0 / l);
        // next to a straight piece the curve begins along it
        let (s, e) = (way[i].unwrap_or(line), way[(i + 1) % n].unwrap_or(line));
        let bend = s.cross(line).asin().abs() + line.cross(e).asin().abs();
        let steps = (bend.to_degrees() / turn).ceil().clamp(1.0, 64.0) as usize;
        if steps < 2 { continue; }
        // as long as an arc with this bend is
        let m = l * 2.0 / (1.0 + (bend / 2.0).cos());
        for k in 1..steps {
            let t = k as f64 / steps as f64;
            let (t2, t3) = (t * t, t * t * t);
            out.push(a * (2.0 * t3 - 3.0 * t2 + 1.0) + s * (m * (t3 - 2.0 * t2 + t)) + b * (3.0 * t2 - 2.0 * t3) + e * (m * (t3 - t2)));
        }
    }
    out
}

/// The side of the follower that leans on the cam, as `across → along`: pieces and corners sorted into columns, so that only few are looked at.
struct Under { from: f64, wide: f64, of: Vec<Column> }
#[derive(Clone)]
struct Column { pieces: Vec<(Vec2, Vec2)>, corners: Vec<Vec2>, /** Nothing in it is lower. */ low: f64 }
impl Under {
    fn new(f: &[(Vec2, Vec2)], n: usize) -> Option<Self> {
        let (lo, hi) = f.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.0.x).min(p.1.x), b.max(p.0.x).max(p.1.x)));
        if !(hi > lo) { return None; }
        let mut u = Self { from: lo, wide: (hi - lo) / n as f64, of: vec![Column { pieces: vec![], corners: vec![], low: f64::INFINITY }; n] };
        for &(a, b) in f {
            let i = u.at(a.x);
            u.of[i].corners.push(a);
            let (a, b) = if a.x <= b.x { (a, b) } else { (b, a) };
            for i in u.at(a.x)..=u.at(b.x) { let c = &mut u.of[i]; c.pieces.push((a, b)); c.low = c.low.min(a.y).min(b.y); }
        }
        Some(u)
    }
    fn at(&self, x: f64) -> usize { (((x - self.from) / self.wide).max(0.0) as usize).min(self.of.len() - 1) }
    fn has(&self, x: f64) -> bool { x >= self.from && x <= self.from + self.wide * self.of.len() as f64 }
    /// How far a piece of the cam pushes it, if that is more than `best`.
    fn push(&self, a: Vec2, b: Vec2, best: &mut f64) {
        if self.has(a.x) {
            let c = &self.of[self.at(a.x)];
            if a.y - c.low > *best {
                let low = c.pieces.iter().filter(|(p, q)| p.x <= a.x && a.x <= q.x).map(|(p, q)| if q.x - p.x < 1e-12 { p.y.min(q.y) } else { p.y + (q.y - p.y) * (a.x - p.x) / (q.x - p.x) }).fold(f64::INFINITY, f64::min);
                if low.is_finite() { *best = best.max(a.y - low); }
            }
        }
        let (p, q) = if a.x <= b.x { (a, b) } else { (b, a) };
        let to = self.from + self.wide * self.of.len() as f64;
        if q.x < self.from || p.x > to { return; }
        let top = p.y.max(q.y);
        for c in &self.of[self.at(p.x)..=self.at(q.x)] {
            if top - c.low <= *best { continue; }
            for e in c.corners.iter().filter(|e| p.x <= e.x && e.x <= q.x) { let y = if q.x - p.x < 1e-12 { top } else { p.y + (q.y - p.y) * (e.x - p.x) / (q.x - p.x) }; *best = best.max(y - e.y); }
        }
    }
}

/// How a follower goes: along a direction, or around a pin. Seen in the plane of the cam, whose axis is at 0.
#[derive(Clone, Copy, Debug)]
pub enum Way { Along(Vec2), Around(Vec2) }
impl Way {
    /// Where a place is across the way and along it. Around a pin: how far from it, and the angle from the line to the axis of the cam, in degrees.
    fn see(self, p: Vec2) -> Vec2 {
        match self {
            Self::Along(d) => Vec2::new(d.cross(p), d.dot(p)),
            Self::Around(o) => { let (q, c) = (p - o, -o); Vec2::new(q.norm(), c.cross(q).atan2(c.dot(q)).to_degrees()) }
        }
    }
}
pub(crate) fn around(l: &Line, p: Vec2) -> bool { (0..l.pts.len()).filter(|i| { let (a, b) = (l.pts[*i], l.pts[(i + 1) % l.pts.len()]); (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) }).count() % 2 == 1 }

/// For `n` angles of the cam, evenly all around and counted ahead from how it stands now: how far the follower goes from where it is now,
/// in mm or in degrees ahead, until it lies on the cam. An angle at which they miss each other is none.
/// `up`: the follower leans on the cam from the far side of its way, else from the near one.
pub fn lift(cam: &[Line], follower: &[Line], way: Way, up: bool, n: usize) -> Option<Vec<Option<f64>>> {
    let s = if up { 1.0 } else { -1.0 };
    let mut f: Vec<(Vec2, Vec2)> = vec![];
    for l in follower.iter().filter(|l| l.area > 0.0) {
        let p = smooth(l, FINE);
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            // a straight piece is none any more, seen from a pin
            let k = if let Way::Around(o) = way { ((b - a).norm() / ((a - o).norm() * 0.005).max(0.01)).ceil().clamp(1.0, 400.0) as usize } else { 1 };
            for j in 0..k { let q = |j: usize| { let q = way.see(a.lerp(b, j as f64 / k as f64)); Vec2::new(q.x, s * q.y) }; f.push((q(j), q(j + 1))); }
        }
    }
    // only the side of the follower that is on this side of the cam: a frame around the cam has two
    let mid = |p: &(Vec2, Vec2)| (p.0.y + p.1.y) / 2.0;
    if f.iter().any(|p| mid(p) > 0.0) { f.retain(|p| mid(p) > 0.0); }
    if let Way::Around(_) = way { f.retain(|p| (p.0.y - p.1.y).abs() < 180.0); }
    let under = Under::new(&f, (f.len() / 4).clamp(64, 4096))?;
    let one = |cam: &[Vec2], i: usize| {
        let (sin, cos) = (std::f64::consts::TAU * i as f64 / n as f64).sin_cos();
        let turned: Vec<Vec2> = cam.iter().map(|p| Vec2::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos)).collect();
        let see = |p: Vec2| { let q = way.see(p); Vec2::new(q.x, s * q.y) };
        let c: Vec<Vec2> = if let Way::Around(o) = way {
            // seen from a pin a long straight side is bent
            (0..turned.len()).flat_map(|i| {
                let (a, b) = (turned[i], turned[(i + 1) % turned.len()]);
                let m = ((b - a).norm() / ((a - o).norm() * 0.005).max(0.01)).ceil().clamp(1.0, 400.0) as usize;
                (0..m).map(move |j| see(a.lerp(b, j as f64 / m as f64)))
            }).collect()
        } else { turned.into_iter().map(see).collect() };
        let mut best = f64::NEG_INFINITY;
        // some of them first: once it is known roughly, most others need no look
        for step in [37, 1] { for i in (0..c.len()).step_by(step) {
            let (a, b) = (c[i], c[(i + 1) % c.len()]);
            if (a.y - b.y).abs() > 180.0 && matches!(way, Way::Around(_)) { continue; }
            under.push(a, b, &mut best);
        } }
        best.is_finite().then_some(s * best)
    };
    // the pin in the groove of a cam runs on the island in the middle, not on the rim around it: on whatever it is nearest to now
    let mut all: Vec<&Line> = cam.iter().filter(|l| l.area > 0.0 && around(l, Vec2::ZERO)).collect();
    if all.is_empty() { all.extend(cam.iter().filter(|l| l.area > 0.0)); }
    let cam = all.into_iter().map(|l| smooth(l, FINE)).min_by(|a, b| { let far = |c: &[Vec2]| one(c, 0).map_or(f64::INFINITY, f64::abs); far(a).total_cmp(&far(b)) })?;
    Some((0..n).map(|i| one(&cam, i)).collect())
}

//! Lines in space, exact where they are exact, and what they look like from somewhere.

use crate::solid::{Curve, Sits};
use crate::tools::{turns, wrap};
use crate::trace::Trace;
use kern_math::{Vec2, Vec3};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

/// Where somebody stands who looks at a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// What is right and what is up on the paper.
    pub right: Vec3,
    pub up: Vec3,
    /// Leads from the part to the eye.
    pub to: Vec3,
}

impl Look {
    /// From the direction `to`, with `up` upwards as far as that goes. `None` if there is no such view.
    pub fn new(to: Vec3, up: Vec3) -> Option<Self> {
        let to = to.is_finite().then(|| to.normalized())??;
        let right = up.cross(to).is_finite().then(|| up.cross(to).normalized())??;
        Some(Self { right, up: to.cross(right), to })
    }
    const fn plain(right: Vec3, up: Vec3, to: Vec3) -> Self { Self { right, up, to } }
    /// Z is up, X leads to the right, and the eye is on the side of minus Y.
    pub const FRONT: Look = Look::plain(Vec3::X, Vec3::Z, Vec3::new(0.0, -1.0, 0.0));
    pub const BACK: Look = Look::plain(Vec3::new(-1.0, 0.0, 0.0), Vec3::Z, Vec3::Y);
    pub const LEFT: Look = Look::plain(Vec3::new(0.0, -1.0, 0.0), Vec3::Z, Vec3::new(-1.0, 0.0, 0.0));
    pub const RIGHT: Look = Look::plain(Vec3::Y, Vec3::Z, Vec3::X);
    pub const ABOVE: Look = Look::plain(Vec3::X, Vec3::Y, Vec3::Z);
    pub const BELOW: Look = Look::plain(Vec3::X, Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, 0.0, -1.0));
    pub const SIX: [Look; 6] = [Look::FRONT, Look::ABOVE, Look::RIGHT, Look::LEFT, Look::BELOW, Look::BACK];

    /// All three directions equally short, from the front, the right and above.
    pub fn iso() -> Self {
        let (s, t) = (0.5f64.sqrt(), 6f64.sqrt().recip());
        Self { right: Vec3::new(s, s, 0.0), up: Vec3::new(-t, t, 2.0 * t), to: Vec3::new(1.0, -1.0, 1.0) * 3f64.sqrt().recip() }
    }

    /// The same view turned on the paper, counter-clockwise by an angle.
    pub fn turned(&self, w: f64) -> Self { let (s, c) = w.sin_cos(); Self { right: self.right * c - self.up * s, up: self.up * c + self.right * s, to: self.to } }

    /// Where a point appears in the view, in the millimetres of the part.
    pub fn at(&self, p: Vec3) -> Vec2 { Vec2::new(p.dot(self.right), p.dot(self.up)) }
    /// How near to the eye it is.
    pub fn near(&self, p: Vec3) -> f64 { p.dot(self.to) }
    /// The point in space for a place in the view and a depth.
    pub fn space(&self, p: Vec2, near: f64) -> Vec3 { self.right * p.x + self.up * p.y + self.to * near }
    pub(crate) fn sound(&self) -> bool {
        let one = |v: Vec3| (v.norm() - 1.0).abs() < 1e-6;
        one(self.right) && one(self.up) && one(self.to) && self.right.cross(self.up).dist(self.to) < 1e-6
    }
}

/// A line in space. Places on it are told by a number between 0 and 1.
#[derive(Clone, Debug)]
pub(crate) enum Space {
    Line { a: Vec3, b: Vec3 },
    /// `o + p cos t + q sin t`: a circle if `p` and `q` are as long as each other, else an ellipse.
    Round { o: Vec3, p: Vec3, q: Vec3, from: f64, sweep: f64 },
    /// Points, and what the line between them really follows if that is known.
    Run { pts: Arc<[Vec3]>, on: Option<On> },
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum On {
    /// Two surfaces that cross.
    Both([Sits; 2]),
    /// Where a ring turns away from a direction.
    Turn { o: Vec3, axis: Vec3, major: f64, minor: f64, to: Vec3 },
}

impl On {
    /// The place of the line that is nearest to a point beside it.
    fn pull(&self, p: Vec3) -> Vec3 {
        match *self {
            On::Both(on) => settle(p, &on),
            On::Turn { o, axis, major, minor, to } => {
                let y = p - o;
                let Some(e) = (y - axis * y.dot(axis)).normalized() else { return p };
                let (c, s) = (to.dot(axis), -to.dot(e));
                let k = minor / c.hypot(s);
                if !k.is_finite() { return p; }
                let d = e * (c * k) + axis * (s * k);
                o + e * major + if (y - e * major).dot(d) < 0.0 { -d } else { d }
            }
        }
    }
}

/// Pulls a point onto both surfaces, or onto one if they touch there.
pub(crate) fn settle(mut p: Vec3, on: &[Sits; 2]) -> Vec3 {
    for _ in 0..6 {
        let (a, b, m, n) = (on[0].off(p), on[1].off(p), on[0].away(p), on[1].away(p));
        if a.abs() + b.abs() < 1e-13 * (1.0 + p.norm()) { break; }
        let c = m.dot(n);
        let k = 1.0 - c * c;
        p = if k > 1e-6 { p - m * ((a - c * b) / k) - n * ((b - c * a) / k) } else { p - m * a };
    }
    p
}

impl Space {
    /// The piece of `o + p cos t + q sin t` that runs from the first of these points to the last, past those in between.
    pub(crate) fn round(o: Vec3, p: Vec3, q: Vec3, pts: &[Vec3], closed: bool) -> Option<Self> {
        let (pp, qq) = (p.norm2(), q.norm2());
        if !(pp > 0.0 && qq > 0.0) || pts.len() < 2 { return None; }
        let angle = |x: Vec3| ((x - o).dot(q) / qq).atan2((x - o).dot(p) / pp);
        let from = angle(pts[0]);
        let sweep = if closed {
            // which way around tells the second point
            if pts.len() == 3 || wrap(angle(pts[1]) - from) <= PI { TAU } else { -TAU }
        } else {
            let (mid, end) = (wrap(angle(pts[pts.len() / 2]) - from), wrap(angle(pts[pts.len() - 1]) - from));
            if pts.len() == 2 { if end <= PI { end } else { end - TAU } } else if mid <= end { end } else { end - TAU }
        };
        Some(Space::Round { o, p, q, from, sweep })
    }

    /// The exact line through an edge's points. `fits` is how far they may be off what the edge is said to be, `fine` how far a chord may
    /// be off a line that is only known by the two surfaces beside it.
    pub(crate) fn of(pts: &[Vec3], curve: Curve, on: [Sits; 2], fits: f64, fine: f64) -> Option<(Self, Curve)> {
        let (a, b) = (*pts.first()?, *pts.last()?);
        let closed = pts.len() > 2 && a.dist(b) <= fits;
        let round = |o: Vec3, p: Vec3, q: Vec3| {
            let (pp, qq) = (p.norm2(), q.norm2());
            let on = |x: &Vec3| { let t = ((*x - o).dot(q) / qq).atan2((*x - o).dot(p) / pp); (o + p * t.cos() + q * t.sin()).dist(*x) <= fits };
            if pts.iter().all(on) { Self::round(o, p, q, pts, closed) } else { None }
        };
        let exact = match curve {
            Curve::Line => { let d = b - a; (pts.iter().all(|p| (*p - a).cross(d).norm() <= fits * d.norm()) && !closed).then_some(Space::Line { a, b }) }
            Curve::Circle { o, axis, r } if o.is_finite() && r.is_finite() && r > 0.0 => axis.normalized().and_then(|z| { let p = a - o; let p = (p - z * p.dot(z)).normalized()? * r; round(o, p, z.cross(p)) }),
            Curve::Ellipse { o, p, q } if o.is_finite() && p.is_finite() && q.is_finite() => round(o, p, q),
            _ => None,
        };
        if let Some(s) = exact { return Some((s, curve)); }
        if !closed && pts.len() == 2 { return Some((Space::Line { a, b }, Curve::Line)); }
        // between two known surfaces that cross, every point can be made exact
        let on = (on[0].known() && on[1].known() && on[0] != on[1]).then_some(on).filter(|on| pts.iter().all(|p| settle(*p, on).dist(*p) <= fits));
        let mut out: Vec<Vec3> = Vec::with_capacity(pts.len());
        out.push(a);
        for w in pts.windows(2) {
            if let Some(on) = &on { finer(w[0], w[1], on, fine, 5, &mut out); }
            if w[1] != out[out.len() - 1] { out.push(w[1]); }
        }
        (out.len() > 1).then(|| (Space::Run { pts: out.into(), on: on.map(On::Both) }, Curve::Other))
    }

    pub(crate) fn at(&self, t: f64) -> Vec3 {
        match self {
            Space::Line { a, b } => if t == 1.0 { *b } else { *a + (*b - *a) * t },
            Space::Round { o, p, q, from, sweep } => { let w = from + sweep * t; *o + *p * w.cos() + *q * w.sin() }
            Space::Run { pts, on } => {
                let (i, k) = split(pts.len(), t);
                if k == 0.0 { return pts[i]; }
                if k == 1.0 { return pts[i + 1]; }
                let p = pts[i].lerp(pts[i + 1], k);
                on.as_ref().map_or(p, |on| { let q = on.pull(p); if q.dist(p) <= pts[i].dist(pts[i + 1]) { q } else { p } })
            }
        }
    }
    pub(crate) fn speed(&self, t: f64) -> Vec3 {
        match self {
            Space::Line { a, b } => *b - *a,
            Space::Round { p, q, from, sweep, .. } => { let w = from + sweep * t; (*q * w.cos() - *p * w.sin()) * *sweep }
            Space::Run { pts, .. } => { let (i, _) = split(pts.len(), t); (pts[i + 1] - pts[i]) * (pts.len() - 1) as f64 }
        }
    }
    pub(crate) fn is_closed(&self) -> bool { match self { Space::Line { .. } => false, Space::Round { sweep, .. } => sweep.abs() >= TAU - 1e-9, Space::Run { pts, .. } => pts.len() > 3 && pts[0] == pts[pts.len() - 1] } }

    /// Numbers at which straight pieces between them are never further off than `tol`, between `a` and `b`.
    pub(crate) fn steps(&self, a: f64, b: f64, tol: f64) -> Vec<f64> {
        match self {
            Space::Line { .. } => vec![a, b],
            Space::Round { p, q, sweep, .. } => {
                let r = p.norm().max(q.norm());
                let one = (2.0 * (2.0 * tol / r).min(1.0).sqrt()).clamp(1e-3, 0.21);
                let n = ((sweep * (b - a)).abs() / one).ceil().max(1.0) as usize;
                (0..=n).map(|i| if i == n { b } else { a + (b - a) * i as f64 / n as f64 }).collect()
            }
            Space::Run { pts, .. } => {
                let n = (pts.len() - 1) as f64;
                let mut v = vec![a];
                for i in (a * n).floor() as usize + 1..pts.len() { let t = i as f64 / n; if t >= b { break; } if t > a { v.push(t); } }
                v.push(b);
                v
            }
        }
    }

    /// Where `x·n` is `c`.
    pub(crate) fn crossings(&self, n: Vec3, c: f64, out: &mut Vec<f64>) {
        match self {
            Space::Line { a, b } => { let (x, y) = (a.dot(n) - c, b.dot(n) - c); if (x > 0.0) != (y > 0.0) { out.push((x / (x - y)).clamp(0.0, 1.0)); } }
            Space::Round { o, p, q, from, sweep } => for w in turns(p.dot(n), q.dot(n), c - o.dot(n)).into_iter().flatten() {
                let t = if *sweep >= 0.0 { wrap(w - from) } else { wrap(from - w) } / sweep.abs();
                if t <= 1.0 { out.push(t); }
            },
            Space::Run { pts, .. } => {
                let m = (pts.len() - 1) as f64;
                let mut last = pts[0].dot(n) - c;
                for i in 1..pts.len() {
                    let now = pts[i].dot(n) - c;
                    if (last > 0.0) != (now > 0.0) { out.push(crate::tools::root((i - 1) as f64 / m, i as f64 / m, |t| self.at(t).dot(n) - c)); }
                    last = now;
                }
            }
        }
    }

    /// Where a circle seen edge-on turns back on the paper.
    pub(crate) fn turning(&self, l: &Look, out: &mut Vec<f64>) {
        let Space::Round { p, q, from, sweep, .. } = self else { return };
        let Some((_, _, at)) = flat_axes(l.at(*p), l.at(*q)).filter(|(p, q, _)| q.norm() <= 1e-7 * p.norm()) else { return };
        for w in [at, at + PI] { let t = if *sweep >= 0.0 { wrap(w - from) } else { wrap(from - w) } / sweep.abs(); if t <= 1.0 { out.push(t); } }
    }

    /// The piece between two numbers as it is seen. Nothing if it only shows as a point.
    pub(crate) fn seen(&self, l: &Look, a: f64, b: f64, tiny: f64) -> Option<Trace> {
        let (x, y) = (l.at(self.at(a)), l.at(self.at(b)));
        match self {
            Space::Line { .. } => (x.dist(y) > tiny).then_some(Trace::Line { a: x, b: y }),
            Space::Round { o, p, q, from, sweep } => {
                let c = l.at(*o);
                let (p, q, at) = flat_axes(l.at(*p), l.at(*q))?;
                let (r, s) = (p.norm(), q.norm());
                let (from, sweep) = (from + sweep * a - at, sweep * (b - a));
                if r <= tiny || r * sweep.abs() <= tiny { return None; }
                if s <= 1e-7 * r { return (x.dist(y) > tiny).then_some(Trace::Line { a: x, b: y }); }
                if r - s <= 1e-9 * r { let k = p.cross(q).signum(); return Some(Trace::Arc { c, r, from: p.y.atan2(p.x) + k * from, sweep: k * sweep }); }
                Some(Trace::Ellipse { c, p, q, from, sweep })
            }
            Space::Run { .. } => {
                let mut v: Vec<Vec2> = vec![];
                for t in self.steps(a, b, 0.0) { let p = l.at(self.at(t)); if v.last().is_none_or(|q| q.dist(p) > tiny) { v.push(p); } }
                if v.len() < 2 { return None; }
                let n = v.len() - 1;
                if n > 1 && v[0].dist(y) > tiny { v[n] = y; }
                if self.is_closed() && a == 0.0 && b == 1.0 { if v[0].dist(v[n]) <= tiny { v[n] = v[0]; } else { v.push(v[0]); } }
                // many points may still lie in one line
                if let Some(d) = (v[v.len() - 1] - v[0]).normalized() && v.iter().all(|p| (*p - v[0]).cross(d).abs() <= tiny) && v.windows(2).all(|w| (w[1] - w[0]).dot(d) > 0.0) { return Some(Trace::Line { a: v[0], b: v[v.len() - 1] }); }
                Some(Trace::Run(v))
            }
        }
    }
}

fn split(n: usize, t: f64) -> (usize, f64) { let x = t.clamp(0.0, 1.0) * (n - 1) as f64; let i = (x as usize).min(n - 2); (i, x - i as f64) }

fn finer(a: Vec3, b: Vec3, on: &[Sits; 2], fine: f64, deep: u32, out: &mut Vec<Vec3>) {
    let m = a.lerp(b, 0.5);
    let q = settle(m, on);
    if deep == 0 || q.dist(m) <= fine || q.dist(m) > 0.5 * a.dist(b) { return; }
    finer(a, q, on, fine, deep - 1, out);
    out.push(q);
    finer(q, b, on, fine, deep - 1, out);
}

/// Turns the two halves of an ellipse so that they stand at right angles, the longer one first. Also gives the angle they were turned by.
pub(crate) fn flat_axes(p: Vec2, q: Vec2) -> Option<(Vec2, Vec2, f64)> {
    if !(p.norm2() + q.norm2() > 0.0) { return None; }
    let mut t = 0.5 * (2.0 * p.dot(q)).atan2(p.norm2() - q.norm2());
    let round = (p.norm2() - q.norm2()).abs() + p.dot(q).abs() <= 1e-12 * (p.norm2() + q.norm2());
    if round { t = 0.0; }
    let (s, c) = t.sin_cos();
    let (mut m, mut n) = (p * c + q * s, q * c - p * s);
    if n.norm2() > m.norm2() && !round { (m, n) = (n, -m); t += FRAC_PI_2; }
    Some((m, n, t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_are_right_handed() {
        for l in Look::SIX.into_iter().chain([Look::iso(), Look::iso().turned(0.7), Look::new(Vec3::new(0.3, -0.5, 0.2), Vec3::Z).unwrap()]) {
            assert!(l.sound(), "{l:?}");
            let p = Vec3::new(3.0, -4.0, 5.0);
            assert!(l.space(l.at(p), l.near(p)).dist(p) < 1e-12);
        }
        assert!(Look::new(Vec3::Z, Vec3::Z).is_none() && Look::new(Vec3::ZERO, Vec3::Z).is_none() && Look::new(Vec3::new(f64::NAN, 0.0, 1.0), Vec3::Y).is_none());
    }

    #[test]
    fn a_tilted_circle_is_an_exact_ellipse() {
        let r = 5.0;
        let pts: Vec<Vec3> = (0..=24).map(|i| { let t = TAU * (i % 24) as f64 / 24.0; Vec3::new(r * t.cos(), r * t.sin(), 2.0) }).collect();
        let (s, c) = Space::of(&pts, Curve::Circle { o: Vec3::new(0.0, 0.0, 2.0), axis: Vec3::Z, r }, [Sits::Other; 2], 1e-6, 1e-3).unwrap();
        assert!(s.is_closed() && matches!(c, Curve::Circle { .. }));
        assert!(matches!(s.seen(&Look::ABOVE, 0.0, 1.0, 1e-6), Some(Trace::Arc { .. })));
        let l = Look::new(Vec3::new(0.0, -1.0, 1.0), Vec3::Z).unwrap();
        let Some(Trace::Ellipse { p, q, .. }) = s.seen(&l, 0.0, 1.0, 1e-6) else { panic!() };
        assert!((p.norm() - 5.0).abs() < 1e-12 && (q.norm() - 5.0 * 0.5f64.sqrt()).abs() < 1e-12);
        for t in [0.1, 0.4, 0.8] { assert!(s.seen(&l, 0.0, 1.0, 1e-6).unwrap().at(t).dist(l.at(s.at(t))) < 1e-12); }
        // from the side it is a line that turns back at both ends
        let mut t = vec![];
        s.turning(&Look::FRONT, &mut t);
        assert_eq!(t.len(), 2);
        assert!(t.iter().all(|t| (s.at(*t).x.abs() - 5.0).abs() < 1e-12));
    }

    #[test]
    fn a_line_between_two_cylinders_is_made_exact() {
        // a thin pipe that runs into a thick one
        let on = [Sits::Cylinder { o: Vec3::ZERO, axis: Vec3::Z, r: 10.0 }, Sits::Cylinder { o: Vec3::ZERO, axis: Vec3::X, r: 4.0 }];
        let pts: Vec<Vec3> = (0..=16).map(|i| { let t = TAU * (i % 16) as f64 / 16.0; let (y, z) = (4.0 * t.cos(), 4.0 * t.sin()); Vec3::new((100.0 - y * y).sqrt(), y, z) }).collect();
        let (s, _) = Space::of(&pts, Curve::Other, on, 1e-6, 1e-3).unwrap();
        for i in 0..200 { let p = s.at(i as f64 / 199.0); assert!(on[0].off(p).abs() < 1e-9 && on[1].off(p).abs() < 1e-9); }
        let Space::Run { pts, .. } = s else { panic!() };
        assert!(pts.windows(2).all(|w| settle(w[0].lerp(w[1], 0.5), &on).dist(w[0].lerp(w[1], 0.5)) < 1.1e-3));
    }
}

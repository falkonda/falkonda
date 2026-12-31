//! Plain geometry in the plane: straight pieces, arcs and free curves, and where they meet.

use crate::cross::{meetings, own};
use crate::curve::{Curve, Recipe, Shape, bounds, summed};
use kern_math::{Point2, Vec2};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

/// One radian in degrees.
pub const DEG: f64 = 180.0 / PI;

/// Rounds halves up.
pub fn round(x: f64) -> f64 { let f = x.floor(); if x - f >= 0.5 { f + 1.0 } else { f } }
/// A size as a whole number, to sort by. So of two that are equal but for rounding, the first one stays first.
pub fn rank(x: f64, unit: f64) -> i64 { (x / unit).round() as i64 }
/// An angle brought to -180..180 degrees, in radians.
pub fn wrap(w: f64) -> f64 { w - TAU * round(w / TAU) }
/// Not zero, so that one can divide by it.
fn or1(l: f64) -> f64 { if l == 0.0 { 1.0 } else { l } }

/// How far `p` is to the left of the line from `a` to `b`.
pub fn left_of(p: Point2, a: Point2, b: Point2) -> f64 { (b - a).cross(p - a) / or1(a.dist(b)) }

/// The centre of the circle through three points, `None` when they are in one line.
pub fn through(a: Point2, b: Point2, c: Point2) -> Option<Point2> {
    let (u, v) = (b - a, c - a);
    let (d, p, q) = (2.0 * u.cross(v), u.norm2(), v.norm2());
    if !(d.abs() > 1e-12 * (p + q)) { return None; }
    Some(Point2::new(a.x + (v.y * p - u.y * q) / d, a.y + (u.x * q - v.x * p) / d))
}

/// A piece of an outline, the way it runs.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Line { a: Point2, b: Point2 },
    /// Around `c`, counter-clockwise if `left`. `full` goes all the way round, then `a` and `b` are the same place.
    Arc { a: Point2, b: Point2, c: Point2, r: f64, left: bool, full: bool },
    /// All of an ellipse or a spline, or a part of it.
    Free(Free),
}

/// A part of a free curve: it runs from `from` to `to`, backwards if that is less. `a` and `b` are its ends, and `full` goes all the way
/// round a closed one.
#[derive(Clone, Debug, PartialEq)]
pub struct Free {
    pub a: Point2,
    pub b: Point2,
    pub full: bool,
    pub(crate) curve: Arc<Curve>,
    pub(crate) from: f64,
    pub(crate) to: f64,
}

/// What a free piece is exactly, for those who build with it.
#[derive(Clone, Debug, PartialEq)]
pub enum Exact {
    /// `c + u·cos t + v·sin t` for `t` from `from` up to `to`. `u` and `v` are the half axes, square to each other.
    Ellipse { c: Point2, u: Vec2, v: Vec2, from: f64, to: f64 },
    /// The knots at both ends stand `degree + 1` times. Without weights all poles pull equally.
    Spline { degree: usize, knots: Vec<f64>, poles: Vec<Point2>, weights: Vec<f64> },
}

impl Exact {
    /// The same as a piece of an outline.
    pub fn piece(&self) -> Piece {
        Piece::Free(match self.clone() {
            Self::Ellipse { c, u, v, from, to } => {
                let curve = Curve::new(Shape::Ellipse { c, u, v });
                let turn = (from.min(to) / TAU + 1e-12).floor() * TAU;
                let full = (to - from).abs() > TAU - 1e-9;
                let a = curve.at(from);
                Free { a, b: if full { a } else { curve.at(to) }, full, from: from - turn, to: to - turn, curve: Arc::new(curve) }
            }
            Self::Spline { degree, knots, poles, weights } => {
                let ends = (poles[0], poles[poles.len() - 1]);
                Free { a: ends.0, b: ends.1, ..Free::whole(Curve::new(Shape::Spline { degree, knots, poles, weights })) }
            }
        })
    }
}

impl Free {
    /// All of a curve. Its ends are given where they are known better.
    pub(crate) fn whole(curve: Curve) -> Self {
        let ([from, to], full) = (curve.domain(), curve.round().is_some());
        let a = curve.at(from);
        Self { a, b: if full { a } else { curve.at(to) }, full, from, to, curve: Arc::new(curve) }
    }
    /// Only the part of an ellipse that runs counter-clockwise from one place to another.
    pub(crate) fn cut_round(&mut self, p: Point2, q: Point2, full: bool) {
        let Shape::Ellipse { c, u, v } = self.curve.shape else { return };
        let d = or1(u.cross(v));
        let at = |p: Point2| { let w = p - c; (u.cross(w) / d).atan2(w.cross(v) / d) };
        let (from, mut to, s) = (at(p), at(q), if d < 0.0 { -1.0 } else { 1.0 });
        while (to - from) * s <= 1e-9 { to += s * TAU; }
        if full { to = from + s * TAU; }
        // the lower end in the first round
        let turn = (from.min(to) / TAU + 1e-12).floor() * TAU;
        (self.a, self.b, self.from, self.to, self.full) = (p, q, from - turn, to - turn, full);
    }
    /// The lower and the higher end.
    fn range(&self) -> [f64; 2] { [self.from.min(self.to), self.from.max(self.to)] }
    fn sign(&self) -> f64 { if self.to < self.from { -1.0 } else { 1.0 } }
    /// From 0..1 along the piece to a number on its curve, and back.
    fn t(&self, f: f64) -> f64 { self.from + (self.to - self.from) * f }
    fn f(&self, t: f64) -> f64 { (t - self.from) / (self.to - self.from) }
    pub fn is_ellipse(&self) -> bool { matches!(self.curve.shape, Shape::Ellipse { .. }) }

    /// The nearest place on it or on how it goes on: an ellipse all the way round, a spline straight on from its ends. Also the direction
    /// there, and how far along that is.
    fn near(&self, p: Point2) -> (Point2, Vec2, f64) {
        let ([lo, hi], s) = (self.range(), self.sign());
        if self.is_ellipse() {
            let t = self.curve.nearest(p, 0.0, TAU);
            let t = t + TAU * round(((lo + hi) / 2.0 - t) / TAU);
            return (self.curve.at(t), self.curve.way(t) * s, self.f(t));
        }
        let t = self.curve.nearest(p, lo, hi);
        let (q, u) = (self.curve.at(t), self.curve.way(t));
        let w = (p - q).dot(u);
        if !self.full && (t <= lo && w < 0.0 || t >= hi && w > 0.0) { return (q + u * w, u * s, self.f(t) + s * w / or1(self.curve.reach())); }
        (q, u * s, self.f(t))
    }

    /// Where a line from a place touches it, or stands square on it, and how far along that is.
    pub(crate) fn seen_from(&self, p: Point2, touch: bool) -> Vec<(Point2, f64)> {
        let [a, b] = self.range();
        let f = |t: f64| { let [q, d, _] = self.curve.eval(t); if touch { (q - p).cross(d) } else { (q - p).dot(d) } };
        let mut out = vec![];
        for g in self.curve.beads_in(a, b) {
            for k in 0..4 {
                let [mut s, mut e] = [k, k + 1].map(|k| g.t[0] + (g.t[1] - g.t[0]) * f64::from(k) / 4.0);
                let low = f(s) > 0.0;
                if (f(e) > 0.0) == low { continue; }
                for _ in 0..60 { let m = (s + e) / 2.0; if (f(m) > 0.0) == low { s = m; } else { e = m; } }
                out.push((self.curve.at(s), self.f(s)));
            }
        }
        out
    }

    /// How far its direction turns, to the left.
    fn turn(&self) -> f64 {
        let [a, b] = self.range();
        let part = |[a, b]: [f64; 2]| { let h = 1e-9 * (b - a); let (u, v) = (self.curve.way(a + h), self.curve.way(b - h)); u.cross(v).atan2(u.dot(v)) };
        self.sign() * self.curve.beads_in(a, b).iter().map(|g| part(g.t)).sum::<f64>()
    }

    /// Points along it from `t0` to `t1`.
    fn trace(&self, t0: f64, t1: f64) -> Vec<Point2> {
        let (s, e) = (self.t(t0), self.t(t1));
        let mut l = vec![if t0 == 0.0 { self.a } else { self.curve.at(s) }];
        let mut beads = self.curve.beads_in(s.min(e), s.max(e));
        if e < s { beads.reverse(); }
        for g in &beads {
            let ([mut a, mut b], h) = (g.t, 1e-9 * (g.t[1] - g.t[0]));
            let n = (self.curve.way(a + h).dot(self.curve.way(b - h)).clamp(-1.0, 1.0).acos() / 0.06).ceil().max(1.0) as usize;
            if e < s { (a, b) = (b, a); }
            l.extend((1..=n).map(|i| self.curve.at(a + (b - a) * i as f64 / n as f64)));
        }
        if t1 == 1.0 && let Some(p) = l.last_mut() { *p = self.b; }
        l
    }

    /// Twice the area between it and a place.
    fn swept(&self, o: Point2) -> f64 {
        let [s, e] = self.range();
        let bend = |t: f64| { let [p, d, _] = self.curve.eval(t); (p - o).cross(d) };
        // both ends as they are, so that a row of pieces closes
        (self.a - o).cross(self.curve.at(self.from) - o) + (self.curve.at(self.to) - o).cross(self.b - o) + self.sign() * self.curve.beads_in(s, e).iter().map(|g| summed(g.t[0], g.t[1], &bend)).sum::<f64>()
    }

    /// See [`level`].
    fn level(&self, y: f64, mut f: impl FnMut(f64)) {
        let [s, e] = self.range();
        let beads = self.curve.beads_in(s, e);
        let (first, last) = if self.to < self.from { (self.b, self.a) } else { (self.a, self.b) };
        let mut low = first.y;
        for (i, g) in beads.iter().enumerate() {
            let high = if i + 1 == beads.len() { last.y } else { g.b.y };
            if (low > y) != (high > y) { // in here it only rises or only falls
                let [mut a, mut b] = g.t;
                let mut t = a + (b - a) * ((y - low) / (high - low)).clamp(0.0, 1.0);
                for _ in 0..60 {
                    let [p, d, _] = self.curve.eval(t);
                    if (p.y > y) == (low > y) { a = t; } else { b = t; }
                    let n = t - (p.y - y) / d.y;
                    let n = if n > a && n < b { n } else { (a + b) / 2.0 };
                    if (n - t).abs() <= 1e-15 * (1.0 + t.abs()) { break; }
                    t = n;
                }
                f(self.curve.at(t).x);
            }
            low = high;
        }
    }

    /// The heights at which it turns between up and down.
    pub(crate) fn turns(&self) -> Vec<f64> {
        let [a, b] = self.range();
        self.curve.beads_in(a, b).windows(2).filter(|w| (w[0].b.y - w[0].a.y) * (w[1].b.y - w[1].a.y) <= 0.0).map(|w| w[1].a.y).collect()
    }
    /// Where a point on it lies a little way out from its beginning, or from its end: the direction to there.
    pub(crate) fn leaving(&self, back: bool, far: f64) -> Vec2 {
        let (o, at) = (if back { self.b } else { self.a }, |t: f64| self.curve.at(self.t(if back { 1.0 - t } else { t })));
        let (mut lo, mut hi) = (0.0, 0.5);
        // from here on it is further away for good
        let mut t = 1e-3;
        while t < 0.5 { if at(t).dist(o) > far { hi = t; break; } lo = t; t *= 1.3; }
        for _ in 0..40 { let m = (lo + hi) / 2.0; if at(m).dist(o) > far { hi = m; } else { lo = m; } }
        at(hi) - o
    }
    /// Whether another part of the same curve begins where this one ends.
    pub(crate) fn goes_on(&self, next: &Self) -> bool {
        let (d, w) = (next.from - self.to, self.curve.round());
        let near = |d: f64| d.abs() < 1e-9 * (1.0 + self.to.abs());
        near(d) || w.is_some_and(|w| near(d - w) || near(d + w))
    }
    pub(crate) fn is_same(&self, o: &Piece) -> bool { matches!(o, Piece::Free(f) if f.full && f.curve.shape == self.curve.shape) }

    /// All there is to know to build it somewhere else, the way it runs.
    pub fn exact(&self) -> Exact {
        let [a, b] = self.range();
        let back = self.to < self.from;
        match self.curve.part(a, b) {
            Shape::Ellipse { c, u, v } => if back { Exact::Ellipse { c, u, v: -v, from: -self.from, to: -self.to } } else { Exact::Ellipse { c, u, v, from: self.from, to: self.to } },
            Shape::Spline { degree, mut knots, mut poles, mut weights } => {
                if back {
                    knots = knots.iter().rev().map(|k| a + b - k).collect();
                    poles.reverse();
                    weights.reverse();
                }
                let l = poles.len() - 1;
                (poles[0], poles[l]) = (self.a, self.b);
                Exact::Spline { degree, knots, poles, weights }
            }
        }
    }
}

impl Piece {
    /// A full circle, counter-clockwise from its right.
    pub fn circle(c: Point2, r: f64) -> Self { let a = Point2::new(c.x + r, c.y); Self::Arc { a, b: a, c, r, left: true, full: true } }

    pub fn start(&self) -> Point2 { match *self { Self::Line { a, .. } | Self::Arc { a, .. } | Self::Free(Free { a, .. }) => a } }
    pub fn end(&self) -> Point2 { match *self { Self::Line { b, .. } | Self::Arc { b, .. } | Self::Free(Free { b, .. }) => b } }
    /// Moves its end, only to where it is anyway but for rounding.
    pub(crate) fn end_at(&mut self, p: Point2) { match self { Self::Line { b, .. } | Self::Arc { b, .. } | Self::Free(Free { b, .. }) => *b = p } }
    pub fn is_full(&self) -> bool { matches!(self, Self::Arc { full: true, .. } | Self::Free(Free { full: true, .. })) }
    pub fn is_line(&self) -> bool { matches!(self, Self::Line { .. }) }
    pub fn is_free(&self) -> bool { matches!(self, Self::Free(_)) }

    /// A box around it. For an arc that of its circle.
    pub fn bounds(&self) -> (Point2, Point2) {
        match *self {
            Self::Line { a, b } => (a.min(b), a.max(b)),
            Self::Arc { c, r, .. } => (c - Vec2::new(r, r), c + Vec2::new(r, r)),
            Self::Free(ref f) => { let [a, b] = f.range(); bounds(f.curve.beads_in(a, b).iter().flat_map(|g| [g.a, g.b])) }
        }
    }

    /// The angle an arc runs through, with a minus when it runs clockwise. 0 for a line, and for a free curve how far it turns.
    pub fn sweep(&self) -> f64 {
        if let Self::Free(f) = self { return f.turn(); }
        let Self::Arc { a, b, c, left, full, .. } = *self else { return 0.0 };
        let s = if left { 1.0 } else { -1.0 };
        if full { return s * TAU; }
        let mut d = ((b.y - c.y).atan2(b.x - c.x) - (a.y - c.y).atan2(a.x - c.x)) * s;
        while d <= 1e-9 { d += TAU; }
        while d > TAU + 1e-9 { d -= TAU; }
        s * d
    }

    pub fn length(&self) -> f64 {
        match *self { Self::Line { a, b } => a.dist(b), Self::Arc { r, .. } => self.sweep().abs() * r, Self::Free(ref f) => { let [a, b] = f.range(); f.curve.length(a, b) } }
    }

    /// The `t` that lies this far along the piece from its beginning. A line and an arc go on beyond their ends.
    pub fn after(&self, s: f64) -> f64 {
        let whole = or1(self.length());
        let Self::Free(f) = self else { return s / whole };
        if s <= 0.0 || s >= whole { return if s <= 0.0 { 0.0 } else { 1.0 }; }
        let (mut lo, mut hi, mut t) = (0.0, 1.0, s / whole);
        for _ in 0..60 {
            let (a, b) = (f.from, f.t(t));
            let off = f.curve.length(a.min(b), a.max(b)) - s;
            if off.abs() < 1e-10 * whole { break; }
            if off > 0.0 { hi = t; } else { lo = t; }
            let next = t - off / or1(f.curve.eval(b)[1].norm() * (f.to - f.from).abs());
            t = if next > lo && next < hi { next } else { (lo + hi) / 2.0 };
        }
        t
    }

    /// Place and direction at `t`, 0 at its beginning and 1 at its end. A free curve is not equally fast everywhere.
    pub fn at(&self, t: f64) -> (Point2, Vec2) {
        match *self {
            Self::Line { a, b } => (Point2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t), (b - a) / or1(a.dist(b))),
            Self::Arc { a, c, r, left, .. } => {
                let (y, x) = ((a.y - c.y).atan2(a.x - c.x) + self.sweep() * t).sin_cos();
                (Point2::new(c.x + r * x, c.y + r * y), if left { Vec2::new(-y, x) } else { Vec2::new(y, -x) })
            }
            Self::Free(ref f) => (if t == 0.0 { f.a } else if t == 1.0 { f.b } else { f.curve.at(f.t(t)) }, f.curve.way(f.t(t)) * f.sign()),
        }
    }

    /// How far a place is to the left of its line, circle or curve.
    pub fn left_of(&self, p: Point2) -> f64 {
        match *self {
            Self::Line { a, b } => left_of(p, a, b),
            Self::Arc { c, r, left, .. } => if left { r - p.dist(c) } else { p.dist(c) - r },
            Self::Free(ref f) => { let (q, u, _) = f.near(p); let d = p.dist(q); if u.cross(p - q) < 0.0 { -d } else { d } }
        }
    }
    /// The direction in which that grows.
    fn left_way(&self, p: Point2) -> Vec2 {
        match *self {
            Self::Line { a, b } => (b - a).perp() / or1(a.dist(b)),
            Self::Arc { c, left, .. } => { let v = (p - c) / or1(p.dist(c)); if left { -v } else { v } }
            Self::Free(ref f) => f.near(p).1.perp(),
        }
    }

    /// The nearest place on its line, circle or curve, also beyond its ends. From the centre of a circle all are equally near: the one to
    /// the right is taken.
    pub fn foot(&self, p: Point2) -> Point2 {
        match *self {
            Self::Line { .. } => p - self.left_way(p) * self.left_of(p),
            Self::Arc { c, r, .. } => c + (p - c).normalized().unwrap_or(Vec2::new(1.0, 0.0)) * r,
            Self::Free(ref f) => f.near(p).0,
        }
    }

    /// Where along it a place of its line, circle or curve lies: 0 at its beginning, 1 at its end.
    pub fn along(&self, p: Point2) -> f64 {
        match *self {
            Self::Line { a, b } => (p - a).dot(b - a) / or1((b - a).norm2()),
            Self::Arc { a, c, .. } => {
                let w = self.sweep();
                let mut d = (p.y - c.y).atan2(p.x - c.x) - (a.y - c.y).atan2(a.x - c.x);
                while d - w / 2.0 > PI { d -= TAU; }
                while d - w / 2.0 < -PI { d += TAU; }
                d / w
            }
            Self::Free(ref f) => f.near(p).2,
        }
    }
    /// The same, held between its ends.
    pub fn nearest(&self, p: Point2) -> f64 {
        if let Self::Free(f) = self { let [a, b] = f.range(); return f.f(f.curve.nearest(p, a, b)).clamp(0.0, 1.0); }
        if self.is_full() { (self.along(p) % 1.0 + 1.0) % 1.0 } else { self.along(p).clamp(0.0, 1.0) }
    }

    /// How strongly it bends to the left at `t`: 0 for a line, one over its radius for an arc.
    pub fn bend(&self, t: f64) -> f64 { match *self { Self::Line { .. } => 0.0, Self::Arc { r, left, .. } => if left { 1.0 / r } else { -1.0 / r }, Self::Free(ref f) => f.curve.bend(f.t(t)) * f.sign() } }

    /// How far a place is from it.
    pub fn distance(&self, p: Point2) -> f64 {
        match *self { Self::Arc { c, r, full: true, .. } => (p.dist(c) - r).abs(), _ => self.at(self.nearest(p)).0.dist(p) }
    }

    /// Whether a place of its line, circle or curve is between its ends, give or take `tol`.
    pub fn within(&self, p: Point2, tol: f64) -> bool {
        if self.is_full() { return true; }
        if let Self::Free(f) = self {
            let t = self.nearest(p);
            // beyond an end it goes straight on
            let (q, u) = self.at(t);
            let w = (p - q).dot(u);
            return if f.is_ellipse() && self.foot(p).dist(p) < self.distance(p) - tol { false } else if t <= 0.0 { w >= -tol } else if t >= 1.0 { w <= tol } else { true };
        }
        let l = self.length();
        let t = self.along(p) * l;
        t >= -tol && t <= l + tol
    }

    /// The smooth curve through these places, one end after the other or closed. It needs two of them, or three to close.
    pub fn through(p: &[Point2], closed: bool) -> Self { Self::Free(Free::whole(Recipe::Through { n: p.len(), handle: vec![None; p.len()], bend: [None; 2], closed }.curve(p))) }

    /// The same piece in another place, turned as it may be, and `k` times as large. `to` says where each place goes.
    pub fn moved(&self, k: f64, to: impl Fn(Point2) -> Point2) -> Self {
        match *self {
            Self::Line { a, b } => Self::Line { a: to(a), b: to(b) },
            Self::Arc { a, b, c, r, left, full } => Self::Arc { a: to(a), b: to(b), c: to(c), r: r * k, left, full },
            Self::Free(ref f) => {
                let shape = match &f.curve.shape {
                    Shape::Ellipse { c, u, v } => { let m = to(*c); Shape::Ellipse { c: m, u: to(*c + *u) - m, v: to(*c + *v) - m } }
                    Shape::Spline { degree, knots, poles, weights } => Shape::Spline { degree: *degree, knots: knots.clone(), poles: poles.iter().map(|p| to(*p)).collect(), weights: weights.clone() },
                };
                Self::Free(Free { a: to(f.a), b: to(f.b), curve: Arc::new(Curve::new(shape)), ..f.clone() })
            }
        }
    }

    /// The same piece the other way round.
    pub fn flip(&self) -> Self {
        match *self {
            Self::Line { a, b } => Self::Line { a: b, b: a },
            Self::Arc { a, b, c, r, left, full } => Self::Arc { a: b, b: a, c, r, left: !left, full },
            Self::Free(ref f) => Self::Free(Free { a: f.b, b: f.a, from: f.to, to: f.from, ..f.clone() }),
        }
    }

    /// The same line or circle between two other places. On a free curve these have to lie on the piece.
    pub fn between(&self, p: Point2, q: Point2) -> Self {
        match *self {
            Self::Line { .. } => Self::Line { a: p, b: q },
            Self::Arc { c, r, left, full, .. } => Self::Arc { a: p, b: q, c, r, left, full },
            Self::Free(_) => self.part(self.nearest(p), self.nearest(q), p, q),
        }
    }
    /// The part from `t0` to `t1`, which begins at `p` and ends at `q`. Of a closed one it goes over the seam if `t1` is not beyond `t0`.
    pub(crate) fn part(&self, t0: f64, t1: f64, p: Point2, q: Point2) -> Self {
        let Self::Free(f) = self else { return self.between(p, q) };
        let over = f.full && t1 <= t0 + 1e-12;
        let (from, to) = (f.t(t0), f.t(if over { t1 + 1.0 } else { t1 }));
        // counted from the round in which the lower end lies
        let turn = if f.full { let [a, b] = f.curve.domain(); ((from.min(to) - a) / (b - a) + 1e-12).floor() * (b - a) } else { 0.0 };
        Self::Free(Free { a: p, b: q, full: over && (t1 - t0).abs() < 1e-12, curve: f.curve.clone(), from: from - turn, to: to - turn })
    }
    /// Lets a part of a curve go on to the end of another part that follows on the same one.
    pub(crate) fn go_on(&mut self, next: &Self) {
        if let (Self::Free(f), Self::Free(g)) = (&mut *self, next) {
            f.to += g.to - g.from;
            if f.curve.round().is_some_and(|w| (f.to - f.from).abs() > w * (1.0 - 1e-9)) { f.full = true; }
        }
        self.end_at(next.end());
    }

    /// Where it crosses itself: how far along the first and the second time, and the place.
    pub(crate) fn crosses_itself(&self, tol: f64) -> Vec<(f64, f64, Point2)> {
        let Self::Free(f) = self else { return vec![] };
        if f.is_ellipse() { return vec![]; }
        own(&f.curve, f.range(), tol).into_iter().map(|m| (f.f(m.t), f.f(m.s), m.p)).collect()
    }
    /// The whole line or circle as a curve, a line as far as it can matter to something in this box. Of a free curve only the piece.
    fn as_curve(&self, (lo, hi): (Point2, Point2)) -> (Arc<Curve>, [f64; 2]) {
        match *self {
            Self::Free(ref f) => (f.curve.clone(), f.range()),
            Self::Arc { c, r, .. } => (Arc::new(Curve::new(Shape::Ellipse { c, u: Vec2::new(r, 0.0), v: Vec2::new(0.0, r) })), [0.0, TAU]),
            Self::Line { a, b } => {
                let (u, mid, l) = ((b - a) / or1(a.dist(b)), lo.lerp(hi, 0.5), lo.dist(hi) + 1.0);
                let m = a + u * (mid - a).dot(u);
                (Arc::new(Curve::new(Shape::Spline { degree: 1, knots: vec![0.0, 0.0, 1.0, 1.0], poles: vec![m - u * l, m + u * l], weights: vec![] })), [0.0, 1.0])
            }
        }
    }

    /// Points along it from `t0` to `t1`, fine enough to look round. Its ends are exactly where they are, so that the next piece goes
    /// on from there.
    pub fn trace(&self, t0: f64, t1: f64) -> Vec<Point2> {
        if let Self::Free(f) = self { return f.trace(t0, t1); }
        let n = if self.is_line() { 1 } else { ((self.sweep() * (t1 - t0)).abs() / 0.06).ceil().max(2.0) as usize };
        let at = |t: f64| if t == 0.0 { self.start() } else if t == 1.0 { self.end() } else { self.at(t).0 };
        (0..=n).map(|i| at(if i == n { t1 } else { t0 + (t1 - t0) * i as f64 / n as f64 })).collect()
    }
}

/// The place at distance `u` to the left of one piece and `v` to the left of another, near `x`.
pub fn meet(g: &Piece, h: &Piece, u: f64, v: f64, mut x: Point2) -> Option<Point2> {
    for _ in 0..40 {
        let (e, f) = (g.left_of(x) - u, h.left_of(x) - v);
        if e.abs() + f.abs() < 1e-11 { return Some(x); }
        let (a, b) = (g.left_way(x), h.left_way(x));
        let d = a.cross(b);
        if !(d.abs() >= 1e-9) { return None; }
        let mut step = Vec2::new((e * b.y - f * a.y) / d, (a.x * f - b.x * e) / d);
        let l = step.norm();
        if l > 40.0 { step = step * (40.0 / l); }
        x -= step;
    }
    None
}

/// The places where two pieces cross. Touching counts once; how near counts as touching is `tol`.
pub fn meets(g: &Piece, h: &Piece, tol: f64) -> impl Iterator<Item = Point2> + use<> {
    let ends = (g.clone(), h.clone());
    crossings(g, h, tol).filter(move |&p| ends.0.within(p, tol) && ends.1.within(p, tol))
}

/// The same for the whole lines and circles, but only for the piece itself of a free curve.
pub fn crossings(g: &Piece, h: &Piece, tol: f64) -> impl Iterator<Item = Point2> + use<> {
    let free = if g.is_free() || h.is_free() {
        let ((c, a), (d, b)) = (g.as_curve(h.bounds()), h.as_curve(g.bounds()));
        meetings(&c, a, &d, b, tol)
    } else { vec![] };
    plain(g, h, tol).into_iter().flatten().chain(free.into_iter().map(|m| m.p))
}

fn plain(g: &Piece, h: &Piece, tol: f64) -> [Option<Point2>; 2] {
    let none = [None; 2];
    match (g, h) {
        (Piece::Free(_), _) | (_, Piece::Free(_)) => none,
        (Piece::Arc { .. }, Piece::Line { .. }) => plain(h, g, tol),
        (&Piece::Line { a, b }, &Piece::Line { a: c, b: d }) => {
            let l = a.dist(b);
            if l < 1e-12 { return none; }
            let (u, v) = ((b - a) / l, d - c);
            let (m, k) = (v.norm(), u.cross(v));
            if m < 1e-12 || k.abs() < 1e-9 * m { return none; }
            [Some(a + u * ((c - a).cross(v) / k)), None]
        }
        (&Piece::Line { a, b }, &Piece::Arc { c, r, .. }) => {
            let l = a.dist(b);
            if l < 1e-12 { return none; }
            let (u, w) = ((b - a) / l, c - a);
            let (t, d) = (w.dot(u), u.cross(w));
            let depth = r - d.abs();
            if depth < -tol { return none; }
            let f = a + u * t;
            if depth <= tol { return [Some(f), None]; }
            let k = (r * r - d * d).sqrt();
            [Some(f - u * k), Some(f + u * k)]
        }
        (&Piece::Arc { c, r, .. }, &Piece::Arc { c: o, r: s, .. }) => {
            let d = c.dist(o);
            if d < tol { return none; }
            let u = (o - c) / d;
            let (out, depth) = (r + s - d, d - (r - s).abs());
            if out < -tol || depth < -tol { return none; }
            if out <= tol { return [Some(c + u * r), None]; }
            if depth <= tol { return [Some(c + u * if r >= s { r } else { -r }), None]; }
            let a = (d * d + r * r - s * s) / (2.0 * d);
            let (k, m) = ((r * r - a * a).max(0.0).sqrt(), c + u * a);
            [Some(m + u.perp() * k), Some(m - u.perp() * k)]
        }
    }
}

/// The area inside a closed row of pieces, below zero if it runs clockwise.
pub fn area<'a>(row: impl Iterator<Item = &'a Piece>) -> f64 {
    let (mut o, mut twice) = (None, 0.0);
    for g in row {
        let o = *o.get_or_insert(g.start());
        twice += match *g {
            Piece::Line { a, b } => (a - o).cross(b - o),
            Piece::Free(ref f) => f.swept(o),
            Piece::Arc { a, b, c, r, .. } => r * r * g.sweep() + (c - o).cross(b - a),
        };
    }
    twice / 2.0
}

/// Whether a place is inside a closed row of pieces. Exact for arcs and free curves too.
pub fn inside<'a>(row: impl Iterator<Item = &'a Piece>, p: Point2) -> bool {
    let mut inside = false;
    for g in row { level(g, p.y, |x| if x > p.x { inside = !inside; }); }
    inside
}

/// Gives every place where a piece crosses the level line at `y`. An end that lies on it counts as above, so that a row of
/// pieces crosses it in an even number of places.
pub fn level(g: &Piece, y: f64, mut f: impl FnMut(f64)) {
    match *g {
        Piece::Line { a, b } => if (a.y > y) != (b.y > y) { f(a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y)); },
        Piece::Free(ref free) => free.level(y, f),
        Piece::Arc { a, b, c, r, .. } => {
            if (y - c.y).abs() > r && (a.y > y) == (b.y > y) { return; }
            let w = (a.y - c.y).atan2(a.x - c.x);
            let end = w + g.sweep();
            let (lo, hi) = (w.min(end), w.max(end));
            // in parts that only rise or only fall
            let mut before = (lo, if lo == w { a.y } else { b.y });
            let mut turn = ((lo - FRAC_PI_2) / PI).ceil() * PI + FRAC_PI_2;
            loop {
                if turn <= lo { turn += PI; continue; }
                let last = !(turn < hi);
                let now = if last { (hi, if hi == w { a.y } else { b.y }) } else { (turn, c.y + r * turn.sin()) };
                if (before.1 > y) != (now.1 > y) {
                    let half = (r * r - (y - c.y) * (y - c.y)).max(0.0).sqrt();
                    f(if ((before.0 + now.0) / 2.0).cos() > 0.0 { c.x + half } else { c.x - half });
                }
                if last { return; }
                before = now;
                turn += PI;
            }
        }
    }
}

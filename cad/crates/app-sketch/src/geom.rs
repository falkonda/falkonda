//! Plain geometry in the plane: straight pieces and arcs, and where they meet.

use kern_math::{Point2, Vec2};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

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
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Line { a: Point2, b: Point2 },
    /// Around `c`, counter-clockwise if `left`. `full` goes all the way round, then `a` and `b` are the same place.
    Arc { a: Point2, b: Point2, c: Point2, r: f64, left: bool, full: bool },
}

impl Piece {
    /// A full circle, counter-clockwise from its right.
    pub fn circle(c: Point2, r: f64) -> Self { let a = Point2::new(c.x + r, c.y); Self::Arc { a, b: a, c, r, left: true, full: true } }

    pub fn start(&self) -> Point2 { match *self { Self::Line { a, .. } | Self::Arc { a, .. } => a } }
    pub fn end(&self) -> Point2 { match *self { Self::Line { b, .. } | Self::Arc { b, .. } => b } }
    pub fn is_full(&self) -> bool { matches!(self, Self::Arc { full: true, .. }) }
    pub fn is_line(&self) -> bool { matches!(self, Self::Line { .. }) }

    /// The angle an arc runs through, with a minus when it runs clockwise. 0 for a line.
    pub fn sweep(&self) -> f64 {
        let Self::Arc { a, b, c, left, full, .. } = *self else { return 0.0 };
        let s = if left { 1.0 } else { -1.0 };
        if full { return s * TAU; }
        let mut d = ((b.y - c.y).atan2(b.x - c.x) - (a.y - c.y).atan2(a.x - c.x)) * s;
        while d <= 1e-9 { d += TAU; }
        while d > TAU + 1e-9 { d -= TAU; }
        s * d
    }

    pub fn length(&self) -> f64 {
        match *self { Self::Line { a, b } => a.dist(b), Self::Arc { r, .. } => self.sweep().abs() * r }
    }

    /// Place and direction at `t`, 0 at its beginning and 1 at its end.
    pub fn at(&self, t: f64) -> (Point2, Vec2) {
        match *self {
            Self::Line { a, b } => (Point2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t), (b - a) / or1(a.dist(b))),
            Self::Arc { a, c, r, left, .. } => {
                let (y, x) = ((a.y - c.y).atan2(a.x - c.x) + self.sweep() * t).sin_cos();
                (Point2::new(c.x + r * x, c.y + r * y), if left { Vec2::new(-y, x) } else { Vec2::new(y, -x) })
            }
        }
    }

    /// How far a place is to the left of its line or circle.
    pub fn left_of(&self, p: Point2) -> f64 {
        match *self {
            Self::Line { a, b } => left_of(p, a, b),
            Self::Arc { c, r, left, .. } => if left { r - p.dist(c) } else { p.dist(c) - r },
        }
    }
    /// The direction in which that grows.
    fn left_way(&self, p: Point2) -> Vec2 {
        match *self {
            Self::Line { a, b } => (b - a).perp() / or1(a.dist(b)),
            Self::Arc { c, left, .. } => { let v = (p - c) / or1(p.dist(c)); if left { -v } else { v } }
        }
    }

    /// The nearest place on its line or circle, also beyond its ends. From the centre of a circle all are equally near: the one to
    /// the right is taken.
    pub fn foot(&self, p: Point2) -> Point2 {
        match *self {
            Self::Line { .. } => p - self.left_way(p) * self.left_of(p),
            Self::Arc { c, r, .. } => c + (p - c).normalized().unwrap_or(Vec2::new(1.0, 0.0)) * r,
        }
    }

    /// Where along it a place of its line or circle lies: 0 at its beginning, 1 at its end.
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
        }
    }
    /// The same, held between its ends.
    pub fn nearest(&self, p: Point2) -> f64 { if self.is_full() { (self.along(p) % 1.0 + 1.0) % 1.0 } else { self.along(p).clamp(0.0, 1.0) } }

    /// How strongly it bends to the left: 0 for a line, one over its radius for an arc.
    pub fn bend(&self) -> f64 { match *self { Self::Line { .. } => 0.0, Self::Arc { r, left, .. } => if left { 1.0 / r } else { -1.0 / r } } }

    /// How far a place is from it.
    pub fn distance(&self, p: Point2) -> f64 {
        match *self { Self::Arc { c, r, full: true, .. } => (p.dist(c) - r).abs(), _ => self.at(self.nearest(p)).0.dist(p) }
    }

    /// Whether a place of its line or circle is between its ends, give or take `tol`.
    pub fn within(&self, p: Point2, tol: f64) -> bool {
        if self.is_full() { return true; }
        let l = self.length();
        let t = self.along(p) * l;
        t >= -tol && t <= l + tol
    }

    /// The same piece the other way round.
    pub fn flip(&self) -> Self {
        match *self { Self::Line { a, b } => Self::Line { a: b, b: a }, Self::Arc { a, b, c, r, left, full } => Self::Arc { a: b, b: a, c, r, left: !left, full } }
    }

    /// The same line or circle between two other places.
    pub fn between(&self, p: Point2, q: Point2) -> Self {
        match *self { Self::Line { .. } => Self::Line { a: p, b: q }, Self::Arc { c, r, left, full, .. } => Self::Arc { a: p, b: q, c, r, left, full } }
    }

    /// Points along it from `t0` to `t1`, fine enough to look round. Its ends are exactly where they are, so that the next piece goes
    /// on from there.
    pub fn trace(&self, t0: f64, t1: f64) -> Vec<Point2> {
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
    let (g, h) = (*g, *h);
    crossings(&g, &h, tol).into_iter().flatten().filter(move |&p| g.within(p, tol) && h.within(p, tol))
}

/// The same for the whole lines and circles.
pub fn crossings(g: &Piece, h: &Piece, tol: f64) -> [Option<Point2>; 2] {
    let none = [None; 2];
    match (*g, *h) {
        (Piece::Arc { .. }, Piece::Line { .. }) => crossings(h, g, tol),
        (Piece::Line { a, b }, Piece::Line { a: c, b: d }) => {
            let l = a.dist(b);
            if l < 1e-12 { return none; }
            let (u, v) = ((b - a) / l, d - c);
            let (m, k) = (v.norm(), u.cross(v));
            if m < 1e-12 || k.abs() < 1e-9 * m { return none; }
            [Some(a + u * ((c - a).cross(v) / k)), None]
        }
        (Piece::Line { a, b }, Piece::Arc { c, r, .. }) => {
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
        (Piece::Arc { c, r, .. }, Piece::Arc { c: o, r: s, .. }) => {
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
            Piece::Arc { a, b, c, r, .. } => r * r * g.sweep() + (c - o).cross(b - a),
        };
    }
    twice / 2.0
}

/// Whether a place is inside a closed row of pieces. Exact for arcs too.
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

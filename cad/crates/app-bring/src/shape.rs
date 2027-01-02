//! Exact shapes in the plane, and how they look after they were moved, turned, stretched or mirrored.
use app_sketch::{Exact, Piece, Point2};
use kern_math::Vec2;
use std::f64::consts::TAU;

/// One line of a drawing.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Line { a: Point2, b: Point2 },
    Circle { c: Point2, r: f64 },
    /// Counter-clockwise from `a` to `b`.
    Arc { c: Point2, r: f64, a: Point2, b: Point2 },
    /// `c + u·cos t + v·sin t` from `from` to `to`: `u` and `v` are square to each other, `v` to the left. All of it when that is a whole turn.
    Ellipse { c: Point2, u: Vec2, v: Vec2, from: f64, to: f64 },
    /// Its poles pull it. Without weights all of them equally.
    Spline { degree: usize, knots: Vec<f64>, poles: Vec<Point2>, weights: Vec<f64> },
    /// Smoothly through points.
    Through { pts: Vec<Point2>, closed: bool },
}

/// `p` goes to `x·p.x + y·p.y + o`.
#[derive(Clone, Copy, Debug)]
pub struct Place { pub x: Vec2, pub y: Vec2, pub o: Vec2 }
impl Place {
    pub const HERE: Self = Self { x: Vec2::new(1.0, 0.0), y: Vec2::new(0.0, 1.0), o: Vec2::ZERO };
    pub fn way(&self, v: Vec2) -> Vec2 { self.x * v.x + self.y * v.y }
    pub fn at(&self, p: Point2) -> Point2 { self.way(p) + self.o }
    /// First `o`, then this.
    pub fn after(&self, o: &Self) -> Self { Self { x: self.way(o.x), y: self.way(o.y), o: self.at(o.o) } }
}

pub fn spot(c: Point2, u: Vec2, v: Vec2, t: f64) -> Point2 { let (s, k) = t.sin_cos(); c + u * k + v * s }

/// `c + u·cos t + v·sin t` as what it really is. `u` and `v` may stand in any way to each other. None if it is flat.
pub fn round(c: Point2, u: Vec2, v: Vec2, from: f64, to: f64) -> Option<Shape> {
    let (mut u, mut v, mut from, mut to) = (u, v, from, to);
    if from > to { (v, from, to) = (v * -1.0, -from, -to); }
    if u.cross(v) < 0.0 { (v, from, to) = (v * -1.0, -to, -from); }
    let big = u.norm().max(v.norm());
    if !(big > 0.0) || !big.is_finite() || !(u.cross(v) > 1e-12 * big * big) || !(to > from) { return None; }
    let whole = to - from > TAU - 1e-9;
    let (a, b) = (spot(c, u, v, from), spot(c, u, v, to));
    if (u.norm() - v.norm()).abs() < 1e-7 * big && u.dot(v).abs() < 1e-7 * big * big {
        let r = (u.norm() + v.norm()) / 2.0;
        return Some(if whole { Shape::Circle { c, r } } else { Shape::Arc { c, r, a, b } });
    }
    // the half axes: where the way out from the middle is square to the way along
    let turn = (2.0 * u.dot(v)).atan2(u.norm2() - v.norm2()) / 2.0;
    if turn != 0.0 { let (s, k) = turn.sin_cos(); (u, v) = (u * k + v * s, v * k - u * s); (from, to) = (from - turn, to - turn); }
    let lift = (from / TAU).floor() * TAU;
    Some(Shape::Ellipse { c, u, v, from: from - lift, to: if whole { from - lift + TAU } else { to - lift } })
}

/// A line whose way from `a` to `b` bulges to the right by this much of half its length, as in DXF files. 1 is half a circle.
pub fn bulged(a: Point2, b: Point2, bulge: f64, at: &Place) -> Option<Shape> {
    if a == b { return None; }
    if bulge.abs() < 1e-9 { return Some(Shape::Line { a: at.at(a), b: at.at(b) }); }
    let d = b - a;
    let c = (a + b) * 0.5 + d.perp() * ((1.0 / bulge - bulge) / 4.0);
    let u = a - c;
    round(at.at(c), at.way(u), at.way(u.perp()), 0.0, 4.0 * bulge.atan())
}

impl Shape {
    /// The same where `at` puts it.
    pub fn moved(&self, at: &Place) -> Option<Self> {
        Some(match self {
            Self::Line { a, b } => Self::Line { a: at.at(*a), b: at.at(*b) },
            Self::Circle { c, r } => round(at.at(*c), at.x * *r, at.y * *r, 0.0, TAU)?,
            Self::Arc { c, r, a, b } => {
                let u = *a - *c;
                let mut turn = u.cross(*b - *c).atan2(u.dot(*b - *c));
                if turn <= 0.0 { turn += TAU; }
                let mut s = round(at.at(*c), at.way(u), at.way(u.perp()), 0.0, turn)?;
                // its ends stay exactly where they meet others
                if let Self::Arc { r: k, a: p, b: q, .. } = &mut s { let (x, y) = (at.at(*a), at.at(*b)); (*p, *q) = if at.x.cross(at.y) < 0.0 { (y, x) } else { (x, y) }; *k = at.x.norm() * r; }
                s
            }
            Self::Ellipse { c, u, v, from, to } => round(at.at(*c), at.way(*u), at.way(*v), *from, *to)?,
            Self::Spline { degree, knots, poles, weights } => Self::Spline { degree: *degree, knots: knots.clone(), poles: poles.iter().map(|p| at.at(*p)).collect(), weights: weights.clone() },
            Self::Through { pts, closed } => Self::Through { pts: pts.iter().map(|p| at.at(*p)).collect(), closed: *closed },
        })
    }

    /// Both ends, if it has any.
    pub fn ends(&self) -> Option<[Point2; 2]> {
        match self {
            Self::Line { a, b } | Self::Arc { a, b, .. } => Some([*a, *b]),
            Self::Circle { .. } => None,
            Self::Ellipse { c, u, v, from, to } => (to - from < TAU - 1e-9).then(|| [spot(*c, *u, *v, *from), spot(*c, *u, *v, *to)]),
            Self::Spline { poles, .. } => Some([poles[0], poles[poles.len() - 1]]),
            Self::Through { pts, closed } => (!closed).then(|| [pts[0], pts[pts.len() - 1]]),
        }
    }

    /// The same as a piece of a sketch, which can measure and draw.
    pub fn piece(&self) -> Option<Piece> {
        Some(match self {
            Self::Line { a, b } => Piece::Line { a: *a, b: *b },
            Self::Circle { c, r } => Piece::circle(*c, *r),
            Self::Arc { c, r, a, b } => Piece::Arc { a: *a, b: *b, c: *c, r: *r, left: true, full: false },
            Self::Through { pts, closed } => Piece::through(pts, *closed),
            Self::Ellipse { c, u, v, from, to } => Exact::Ellipse { c: *c, u: *u, v: *v, from: *from, to: *to }.piece(),
            Self::Spline { degree, knots, poles, weights } => Exact::Spline { degree: *degree, knots: knots.clone(), poles: poles.clone(), weights: weights.clone() }.piece(),
        })
    }

    pub fn bounds(&self) -> (Point2, Point2) {
        match self {
            Self::Line { a, b } => (a.min(*b), a.max(*b)),
            _ => self.piece().map_or((Point2::ZERO, Point2::ZERO), |p| p.bounds()),
        }
    }
    /// Whether all of it lies where it can be measured. 1e300 is a number too, but nothing can be worked out with it.
    pub fn is_finite(&self) -> bool {
        let (near, one) = (|p: &Point2| p.x.abs() < 1e9 && p.y.abs() < 1e9, |n: &f64| n.abs() < 1e9);
        match self {
            Self::Line { a, b } => near(a) && near(b),
            Self::Circle { c, r } => near(c) && one(r),
            Self::Arc { c, r, a, b } => near(c) && one(r) && near(a) && near(b),
            Self::Ellipse { c, u, v, from, to } => near(c) && near(u) && near(v) && one(from) && one(to),
            Self::Spline { knots, poles, weights, .. } => poles.iter().all(near) && knots.iter().all(|k| k.is_finite()) && weights.iter().all(|w| w.is_finite()),
            Self::Through { pts, .. } => pts.iter().all(near),
        }
    }
}

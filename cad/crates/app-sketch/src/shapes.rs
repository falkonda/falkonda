//! Ready-made shapes: rectangles, slots, polygons, and an arc through three places. Each is held together by constraints.

use crate::geom::{left_of, through};
use crate::model::{Ask, ConId, ConKind as K, Entity, EntityId, NO_NUMBER, Place, PointId, Sketch, Span, check_size};
use crate::words::{Refusal, say};
use kern_math::{Point2, Vec2};
use std::f64::consts::{PI, TAU};

/// What a tool has drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Made {
    /// The new lines, arcs and circles, in the order they run.
    pub ents: Vec<EntityId>,
    /// Helper lines that hold it together.
    pub help: Vec<EntityId>,
    /// Its points. Each tool tells which ones these are.
    pub pts: Vec<PointId>,
    pub cons: Vec<ConId>,
    /// The middle of a shape that was drawn around one.
    pub centre: Option<PointId>,
    /// The circle that tells how big a polygon is.
    pub round: Option<EntityId>,
    /// The size that drives all of it: the radius of a round, the distance of a copy.
    pub size: Option<ConId>,
}

impl Sketch {
    /// Everything that was added since number `n`.
    pub(crate) fn since(&self, n: u32, pts: Vec<PointId>) -> Made {
        let new = |help: bool| self.ents.iter().filter(|e| e.id.0 > n && e.help == help).map(|e| e.id).collect();
        Made { ents: new(false), help: new(true), pts, cons: self.cons.iter().map(|c| c.id).filter(|c| c.0 > n).collect(), ..Made::default() }
    }

    /// Closes a row of points with lines.
    fn ring(&mut self, p: &[PointId]) -> Vec<EntityId> { (0..p.len()).map(|i| self.put(Entity::Line { a: p[i], b: p[(i + 1) % p.len()] }, false)).collect() }

    /// A rectangle from corner to corner. Its lines come in the order level, upright, level, upright; `pts` are the corners,
    /// beginning with `a`.
    pub fn rect(&mut self, a: impl Into<Place>, b: impl Into<Place>) -> Result<Made, Refusal> { self.box_from(a.into(), b.into(), false) }
    /// A rectangle from its middle to a corner. Its diagonal holds the middle, as a helper line. `pts` are the corners.
    pub fn rect_around(&mut self, centre: impl Into<Place>, corner: impl Into<Place>) -> Result<Made, Refusal> { self.box_from(centre.into(), corner.into(), true) }

    fn box_from(&mut self, a: Place, b: Place, around: bool) -> Result<Made, Refusal> {
        let (p, q, n) = (self.see(a)?, self.see(b)?, self.n);
        if (p.x - q.x).abs() < 1e-9 || (p.y - q.y).abs() < 1e-9 { return Err(say("A rectangle needs a width and a height.")); }
        let o = if around { p * 2.0 - q } else { p };
        let a = self.take(a);
        let first = if around { self.push(o) } else { a };
        let c = [first, self.push(Point2::new(q.x, o.y)), self.take(b), self.push(Point2::new(o.x, q.y))];
        for (i, e) in self.ring(&c).into_iter().enumerate() { self.bind(if i % 2 == 0 { K::Level(Span::Line(e)) } else { K::Upright(Span::Line(e)) }); }
        if around {
            let e = self.put(Entity::Line { a: c[0], b: c[2] }, true);
            self.bind(K::Middle(a, e));
        }
        Ok(Made { centre: around.then_some(a), ..self.since(n, c.to_vec()) })
    }

    /// A long hole with round ends about `a` and `b`; `r` is half its width. `pts` are the two centres, then the four places
    /// where straight and round meet.
    pub fn slot(&mut self, a: impl Into<Place>, b: impl Into<Place>, r: f64) -> Result<Made, Refusal> {
        let (a, b) = (a.into(), b.into());
        let (p, q, n) = (self.see(a)?, self.see(b)?, self.n);
        let l = p.dist(q);
        if l < 1e-9 { return Err(say("Pull the two ends of the slot apart.")); }
        check_size(r)?;
        let v = (q - p).perp() / l * r;
        let (a, b) = (self.take(a), self.take(b));
        let c = [p - v, q - v, q + v, p + v].map(|p| self.push(p));
        let e = [
            self.put(Entity::Line { a: c[0], b: c[1] }, false),
            self.put(Entity::Arc { c: b, a: c[1], b: c[2] }, false),
            self.put(Entity::Line { a: c[2], b: c[3] }, false),
            self.put(Entity::Arc { c: a, a: c[3], b: c[0] }, false),
        ];
        for i in 0..4 { self.bind(K::Tangent(e[i], e[(i + 1) % 4])); }
        self.bind(K::Equal(e[1], e[3]));
        Ok(self.since(n, [a, b].into_iter().chain(c).collect()))
    }

    /// Equal sides around a middle. `p` is a corner, or with `flats` the middle of a side, as for the size of a spanner.
    /// `pts` are the corners. The corners lie on a helper circle, and with `flats` the sides touch a second one.
    pub fn polygon(&mut self, centre: impl Into<Place>, p: impl Into<Place>, sides: u32, flats: bool) -> Result<Made, Refusal> {
        let (centre, p) = (centre.into(), p.into());
        let (c, q, before) = (self.see(centre)?, self.see(p)?, self.n);
        if !(3..=64).contains(&sides) { return Err(say("A polygon has 3 to 64 sides.")); }
        let (r, half) = (c.dist(q), PI / f64::from(sides));
        if r < 1e-9 { return Err(say("Pull the corner away from the middle.")); }
        let centre = self.take(centre);
        let w = (q.y - c.y).atan2(q.x - c.x) - if flats { half } else { 0.0 };
        let big = if flats { r / half.cos() } else { r };
        let pts: Vec<PointId> = (0..sides).map(|i| {
            if i == 0 && !flats { return self.take(p); }
            let (y, x) = (w + f64::from(i) * TAU / f64::from(sides)).sin_cos();
            self.push(c + Vec2::new(x, y) * big)
        }).collect();
        let l = self.ring(&pts);
        let around = self.put(Entity::Circle { c: centre, r: big }, true);
        for &q in &pts { self.bind(K::On(q, around)); }
        for &e in &l[1..] { self.bind(K::Equal(l[0], e)); }
        let mut round = around;
        if flats {
            round = self.put(Entity::Circle { c: centre, r }, true);
            self.bind(K::Tangent(l[0], round));
        }
        Ok(Made { centre: Some(centre), round: Some(round), ..self.since(before, pts) })
    }

    /// An arc from `a` to `b` through a third place. A point that is there already is held on it. `pts` are both ends and the centre.
    pub fn arc_through(&mut self, a: impl Into<Place>, b: impl Into<Place>, mid: impl Into<Place>) -> Result<Made, Refusal> {
        let (a, b, mid) = (a.into(), b.into(), mid.into());
        let (p, q, m, n) = (self.see(a)?, self.see(b)?, self.see(mid)?, self.n);
        let l = p.dist(q);
        if l < 1e-9 { return Err(say("The two ends of an arc need some distance.")); }
        let Some(c) = through(p, q, m).filter(|c| c.dist(p) <= 1e5 * l) else { return Err(say("Three points in one line make no arc.")) };
        let (a, b, c) = (self.take(a), self.take(b), self.push(c));
        // counter-clockwise from its beginning an arc bulges to the right
        let right = left_of(m, p, q) < 0.0;
        let id = self.put(if right { Entity::Arc { c, a, b } } else { Entity::Arc { c, a: b, b: a } }, false);
        if let Place::Point(m) = mid { self.bind(K::On(m, id)); }
        Ok(self.since(n, vec![a, b, c]))
    }
}

/// Whether a distance can be used that may point either way.
pub(crate) fn check_way(d: f64) -> Result<(), Refusal> { if d.is_nan() { Err(say(NO_NUMBER)) } else { check_size(d.abs()) } }

/// A size that takes its number from another one if there is one.
pub(crate) fn led(kind: K, v: f64, leader: Option<ConId>) -> Ask { Ask { leader, ..kind.value(v) } }

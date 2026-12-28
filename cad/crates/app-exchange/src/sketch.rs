//! Drawings: lines, arcs, circles and points of a sketch in the file become a sketch of the part, with the rules and sizes that
//! hold it together.
//!
//! Other programs let a sketch look in any direction; a sketch of the part always stands upright in its plane. So everything is
//! turned, and mirrored where the two look at the plane from opposite sides.
use crate::sums::{Said, Sums};
use app_sketch::{Added, Ask, Axis, ConId, ConKind as K, EntityId, Point2, PointId, Sketch, Span};
use cadmpeg_ir::CadIr;
use cadmpeg_ir::design::construction::FrameValue;
use cadmpeg_ir::design::ids::{SketchEntityId, SketchId};
use cadmpeg_ir::design::ops::sketch::{AngleOperands, DefiningRole, DistanceAxis, EntityDefinition, EntityForm, Operand, PlanarCurve, RadialMeasure, SketchRelation};
use cadmpeg_ir::design::selection::PrincipalEntity;
use kern_math::{Frame, Vec3};
use std::collections::HashMap;

pub fn vec3(p: &cadmpeg_ir::math::Vector3) -> Vec3 { Vec3::new(p.x, p.y, p.z) }
pub fn point3(p: cadmpeg_ir::units::FinitePoint3) -> Vec3 { let p = p.get(); Vec3::new(p.x, p.y, p.z) }

/// From the plane of a sketch in the file to the plane of the part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn { o: [f64; 2], x: [f64; 2], y: [f64; 2] }
impl Turn {
    /// `None` when the two do not lie in the same plane.
    pub fn new(from: &FrameValue, to: &Frame) -> Option<Self> {
        let (o, x, y) = (to.to_local(point3(from.origin)), to.dir_to_local(vec3(from.x_axis.as_raw())), to.dir_to_local(vec3(from.y_axis.as_raw())));
        if o.z.abs() > 1e-6 || x.z.abs() > 1e-9 || y.z.abs() > 1e-9 { return None; }
        let c = |v: f64| if (v - v.round()).abs() < 1e-12 { v.round() + 0.0 } else { v };
        Some(Self { o: [c(o.x), c(o.y)], x: [c(x.x), c(x.y)], y: [c(y.x), c(y.y)] })
    }
    pub fn at(&self, u: f64, v: f64) -> Point2 { Point2::new(self.o[0] + self.x[0] * u + self.y[0] * v, self.o[1] + self.x[1] * u + self.y[1] * v) }
    pub fn mirrors(&self) -> bool { self.x[0] * self.y[1] - self.x[1] * self.y[0] < 0.0 }
    /// Which axis of the part a level line of the drawing runs along.
    fn level(&self) -> Option<Axis> { if self.x[1].abs() < 1e-9 { Some(Axis::X) } else if self.x[0].abs() < 1e-9 { Some(Axis::Y) } else { None } }
}

/// What became of a drawing.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub sketch: Sketch,
    pub turn: Turn,
    pub lines: HashMap<SketchEntityId, EntityId>,
    /// Curves that a sketch of the part has no word for, such as splines.
    pub missing: Vec<&'static str>,
    /// Rules and sizes that were left out. The drawing has the right shape without them.
    pub left: usize,
    pub kept: usize,
}

const SAME: f64 = 1e-6;

struct Pen<'a> { s: Sketch, turn: Turn, points: HashMap<SketchEntityId, PointId>, lines: HashMap<SketchEntityId, EntityId>, spots: HashMap<(SketchEntityId, u8), PointId>, sums: &'a Sums }

pub fn draw(ir: &CadIr, id: &SketchId, turn: Turn, sums: &Sums) -> Drawn {
    let mut pen = Pen { s: Sketch::new(), turn, points: HashMap::new(), lines: HashMap::new(), spots: HashMap::new(), sums };
    let all: Vec<_> = ir.design.sketch_entities.iter().filter(|e| e.sketch == *id).collect();
    let mut missing = vec![];
    for e in &all {
        let Some(PlanarCurve::Point(p)) = curve(&e.definition) else { continue };
        let q = pen.at(p.get());
        let alone = e.roles.is_empty() && !matches!(e.definition, EntityDefinition::Defined { .. });
        let Some(n) = pen.point(q) else { continue };
        if alone && n != PointId::ORIGIN && let Ok(d) = pen.s.dot(n) { if e.construction == Some(true) { pen.s.set_help(d, true); } }
        pen.points.insert(e.id.clone(), n);
        for r in &e.roles { let k = match r.role { DefiningRole::Start => 0, DefiningRole::End => 1, DefiningRole::Center => 2, _ => continue }; pen.spots.insert((r.of.clone(), k), n); }
    }
    for e in &all {
        let help = e.construction == Some(true) || e.centerline == Some(true);
        let Some(c) = curve(&e.definition) else { missing.push("a curve without a shape"); continue };
        let made = match c {
            PlanarCurve::Point(_) => continue,
            PlanarCurve::Line { start, end } => {
                let (a, b) = (pen.at(start.get()), pen.at(end.get()));
                let (Some(a), Some(b)) = (pen.end(&e.id, [0, 1], a), pen.end(&e.id, [1, 0], b)) else { continue };
                pen.s.line(a, b)
            }
            PlanarCurve::Circle { center, radius } => { let c = pen.at(center.get()); let Some(c) = pen.end(&e.id, [2, 2], c) else { continue }; pen.s.circle(c, radius.get()) }
            PlanarCurve::Arc { center, radius, start, end } => {
                let (m, r) = (center.get(), radius.get());
                let on = |w: f64| pen.turn.at(m.u + r * w.cos(), m.v + r * w.sin());
                let (a, b, c) = (on(start.get()), on(end.get()), pen.at(m));
                let (Some(c), Some(a), Some(b)) = (pen.end(&e.id, [2, 2], c), pen.end(&e.id, [0, 1], a), pen.end(&e.id, [1, 0], b)) else { continue };
                if pen.turn.mirrors() { pen.s.arc(c, b, a) } else { pen.s.arc(c, a, b) }
            }
            PlanarCurve::InfiniteLine { .. } => { missing.push("a line without ends"); continue }
            PlanarCurve::Ellipse { .. } => { missing.push("an ellipse"); continue }
            PlanarCurve::Nurbs(_) => { missing.push("a spline"); continue }
            PlanarCurve::Parabola { .. } | PlanarCurve::Hyperbola { .. } => { missing.push("a conic"); continue }
            PlanarCurve::Spatial(_) => { missing.push("a curve in space"); continue }
        };
        match made {
            Ok(n) => {
                if help { pen.s.set_help(n, true); }
                // What was projected from a solid does not move.
                if let EntityDefinition::Defined { form, .. } = &e.definition && matches!(**form, EntityForm::Derived(_)) { for p in pen.s.entity(n).into_iter().flat_map(|e| e.points()).collect::<Vec<_>>() { pen.s.set_fixed(p, true); } }
                pen.lines.insert(e.id.clone(), n);
            }
            Err(_) => missing.push("a line without length"),
        }
    }
    // Rules first, so that a size never has to hold what a rule says anyway.
    let (mut left, mut kept) = (0, 0);
    let rules: Vec<_> = ir.design.sketch_constraints.iter().filter(|c| c.sketch == *id && c.active.as_ref().is_none_or(|a| sums.is(a))).collect();
    let is_size = |r: &SketchRelation<_>| matches!(r, SketchRelation::Distance { .. } | SketchRelation::Angle { .. } | SketchRelation::Radial { .. } | SketchRelation::Length { .. } | SketchRelation::Offset(_));
    let mut seen: Vec<String> = vec![];
    for size in [false, true] {
        for c in rules.iter().filter(|c| is_size(&c.relation) == size) {
            // Some are written down twice.
            let same = format!("{:?}", c.relation);
            if seen.contains(&same) { continue; }
            seen.push(same);
            if pen.hold(&c.relation) { kept += 1; } else {
                left += 1;
                if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("{id}: left out {:?}", c.relation); }
            }
        }
    }
    missing.dedup();
    Drawn { sketch: pen.s, turn, lines: pen.lines, missing, left, kept }
}

fn curve(d: &EntityDefinition<cadmpeg_ir::design::ops::sketch::Planar>) -> Option<&PlanarCurve> { match d { EntityDefinition::Free(c) => Some(c), EntityDefinition::Defined { solved, .. } => solved.as_ref() } }

/// What a rule speaks about.
#[derive(Clone, Copy)]
enum Thing { P(PointId), E(EntityId) }

impl Pen<'_> {
    fn at(&self, p: cadmpeg_ir::math::Point2) -> Point2 { self.turn.at(p.u, p.v) }
    fn point(&mut self, q: Point2) -> Option<PointId> {
        // The middle of the drawing is there already, and it stays.
        if q.norm() < 1e-9 { return Some(PointId::ORIGIN); }
        let n = self.s.add_point(q).ok()?;
        if q.dist(self.turn.at(0.0, 0.0)) < 1e-9 { self.s.set_fixed(n, true); }
        Some(n)
    }
    /// The point of the file at an end of a curve, which others may share, or a new one.
    fn end(&mut self, of: &SketchEntityId, which: [u8; 2], q: Point2) -> Option<PointId> {
        for k in which { if let Some(p) = self.spots.get(&(of.clone(), k)) && self.s.point(*p).is_some_and(|p| p.dist(q) < SAME) { return Some(*p); } }
        self.point(q)
    }
    fn thing(&self, o: &Operand<cadmpeg_ir::design::ops::sketch::Planar>) -> Option<Thing> {
        match o {
            Operand::Entity(e) => self.entity(e),
            Operand::Frame(p) => {
                let origin = self.turn.at(0.0, 0.0).norm() < 1e-9;
                match (p, self.turn.level()?) { (PrincipalEntity::Origin, _) if origin => Some(Thing::P(PointId::ORIGIN)), (PrincipalEntity::XAxis, Axis::X) | (PrincipalEntity::YAxis, Axis::Y) if origin => Some(Thing::E(EntityId::X)), (PrincipalEntity::XAxis | PrincipalEntity::YAxis, _) if origin => Some(Thing::E(EntityId::Y)), _ => None }
            }
            Operand::Model(_) => None,
        }
    }
    fn entity(&self, e: &SketchEntityId) -> Option<Thing> { self.points.get(e).map(|p| Thing::P(*p)).or_else(|| self.lines.get(e).map(|l| Thing::E(*l))) }
    fn line(&self, e: EntityId) -> bool { self.s.entity(e).is_some_and(|e| e.is_line()) }

    /// Adds a rule if it is true as things stand.
    fn add(&mut self, a: impl Into<Ask>) -> Option<ConId> {
        let was = self.s.clone();
        match self.s.add(a) {
            Ok(Added::Follows { id, .. }) => Some(id),
            // It holds already, so nothing may move.
            Ok(Added::Holds { id, moved }) if moved < SAME => Some(id),
            Ok(_) => { self.s = was; None }
            Err(e) => { self.s = was; e.already.then_some(ConId::new(0)) }
        }
    }
    fn all(&mut self, list: impl IntoIterator<Item = K>) -> bool { let mut ok = true; let mut n = 0; for k in list { ok &= self.add(k).is_some(); n += 1; } ok && n > 0 }
    fn sized(&mut self, k: K, s: &Said) -> Option<ConId> {
        let v = s.v.abs();
        // A size of the file that does not fit the drawing would tear it apart.
        let now = self.s.measure(&k)?;
        if (now - v).abs() > 1e-5 && !(matches!(k, K::Angle(..)) && (180.0 - now - v).abs() < 1e-5) { return None; }
        let s = if s.v < 0.0 { s.minus() } else { s.clone() };
        self.add(match &s.sum { Some(t) => k.sum(v, t.clone()), None => k.value(v) })
    }

    fn hold(&mut self, r: &SketchRelation<cadmpeg_ir::design::ops::sketch::Planar>) -> bool { self.held(r).unwrap_or(false) }
    fn held(&mut self, r: &SketchRelation<cadmpeg_ir::design::ops::sketch::Planar>) -> Option<bool> {
        use SketchRelation as R;
        use Thing::{E, P};
        let flat = |s: &Self, level: bool, a: Thing, b: Option<Thing>| -> Option<K> {
            let span = match (a, b) { (E(e), None) => Span::Line(e), (P(p), Some(P(q))) => Span::Points(p, q), _ => return None };
            Some(if (s.turn.level()? == Axis::X) == level { K::Level(span) } else { K::Upright(span) })
        };
        let one = match r {
            R::Coincident { a, b } => match (self.thing(a)?, self.thing(b)?) { (P(p), P(q)) if p == q => return Some(true), (P(p), P(q)) => K::Together(p, q), (P(p), E(e)) | (E(e), P(p)) => { if self.s.entity(e)?.points().any(|q| q == p) { return Some(true); } K::On(p, e) } _ => return None },
            R::Concentric { a, b } => match (self.thing(a)?, self.thing(b)?) { (E(a), E(b)) => { if self.s.entity(a)?.centre() == self.s.entity(b)?.centre() { return Some(true); } K::Concentric(a, b) } (P(p), E(e)) | (E(e), P(p)) => { let c = self.s.entity(e)?.centre()?; if c == p { return Some(true); } K::Together(p, c) } _ => return None },
            R::Collinear { a, b } => { let (E(a), E(b)) = (self.thing(a)?, self.thing(b)?) else { return None }; K::Inline(a, b) }
            R::Parallel { a, b } => { let (E(a), E(b)) = (self.thing(a)?, self.thing(b)?) else { return None }; K::Parallel(a, b) }
            R::Perpendicular { a, b } => { let (E(a), E(b)) = (self.thing(a)?, self.thing(b)?) else { return None }; K::Square(a, b) }
            R::Tangent { a, b, .. } => { let (E(a), E(b)) = (self.thing(a)?, self.thing(b)?) else { return None }; K::Tangent(a, b) }
            R::Horizontal { a, b } => flat(self, true, self.thing(a)?, b.as_ref().and_then(|b| self.thing(b)))?,
            R::Vertical { a, b } => flat(self, false, self.thing(a)?, b.as_ref().and_then(|b| self.thing(b)))?,
            R::Midpoint { point, of } => { let (P(p), E(e)) = (self.entity(point)?, self.thing(of)?) else { return None }; K::Middle(p, e) }
            R::Fixed { of } => { let l: Vec<K> = match self.thing(of)? { P(p) => vec![K::Fix(p)], E(e) => self.s.entity(e)?.points().map(K::Fix).collect() }; return Some(self.all(l)); }
            R::Equal { members } => { let m: Vec<EntityId> = members.iter().filter_map(|m| match self.thing(m) { Some(E(e)) => Some(e), _ => None }).collect(); return (m.len() == members.len()).then(|| self.all(m.windows(2).map(|w| K::Equal(w[0], w[1])))); }
            R::Symmetric { a, b, about } => {
                let E(l) = self.thing(about)? else { return None };
                let list = match (self.thing(a)?, self.thing(b)?) { (P(p), P(q)) => vec![K::Alike(p, q, l)], (E(a), E(b)) => self.alike(a, b, l)?, _ => return None };
                return Some(self.all(list));
            }
            R::Distance { a, b, along, doubled, value } => {
                let mut v = self.sums.len(value)?;
                if *doubled == Some(true) { v = v.times(0.5); }
                let k = match (self.thing(a)?, self.thing(b)?) {
                    (P(p), P(q)) => {
                        let along = match along { None | Some(DistanceAxis::Aligned) => None, Some(DistanceAxis::Horizontal) => Some(self.turn.level()?), Some(DistanceAxis::Vertical) => Some(if self.turn.level()? == Axis::X { Axis::Y } else { Axis::X }), Some(DistanceAxis::Along(_)) => return None };
                        let whole = self.s.entities().iter().find(|e| e.what.is_line() && e.what.ends().is_some_and(|w| w == [p, q] || w == [q, p])).map(|e| e.id);
                        match whole { Some(e) if along.is_none() => K::Len(e), _ => K::Dist { p, q, along } }
                    }
                    (P(p), E(e)) | (E(e), P(p)) if self.line(e) => K::Gap(p, e),
                    (P(p), E(e)) | (E(e), P(p)) => K::Dist { p, q: self.s.entity(e)?.centre()?, along: None },
                    (E(a), E(b)) if self.line(a) == self.line(b) && self.line(a) => K::Apart(a, b),
                    (E(a), E(b)) => match (self.s.entity(a)?.centre(), self.s.entity(b)?.centre()) { (Some(p), Some(q)) => K::Dist { p, q, along: None }, (Some(p), None) => K::Gap(p, b), (None, Some(p)) => K::Gap(p, a), _ => return None },
                };
                return Some(self.sized(k, &v).is_some());
            }
            R::Angle { between, value, .. } => { let AngleOperands::Between([a, b]) = between else { return None }; let (E(a), E(b)) = (self.thing(a)?, self.thing(b)?) else { return None }; let v = self.sums.angle(value)?; return Some(self.sized(K::Angle(a, b), &v).is_some()); }
            R::Radial { of, measure, value } => { let E(e) = self.entity(of)? else { return None }; let v = self.sums.len(value)?; let k = match measure { RadialMeasure::Radius => K::Rad(e), RadialMeasure::Diameter => K::Dia(e), _ => return None }; return Some(self.sized(k, &v).is_some()); }
            R::Length { of, value } => { let [e] = &of[..] else { return None }; let E(e) = self.entity(e)? else { return None }; let v = self.sums.len(value)?; return Some(self.sized(K::Len(e), &v).is_some()); }
            R::Offset(o) => {
                // The first pair has the number, the others take it from there.
                let v = self.sums.len(&o.distance)?;
                let mut first: Option<ConId> = None;
                let mut ok = true;
                for [a, b] in &o.pairs {
                    let (Some(E(a)), Some(E(b))) = (self.entity(a), self.entity(b)) else { ok = false; continue };
                    if self.line(a) { ok &= self.add(K::Parallel(a, b)).is_some(); } else if self.s.entity(a)?.centre() != self.s.entity(b)?.centre() { ok &= self.add(K::Concentric(a, b)).is_some(); }
                    let k = K::Apart(a, b);
                    match first.filter(|f| self.s.constraint(*f).is_some_and(|c| !c.driven)) {
                        None => { first = self.sized(k, &v); ok &= first.is_some(); }
                        Some(f) => { let near = self.s.measure(&k).is_some_and(|m| (m - v.v.abs()).abs() < 1e-5); ok &= near && self.add(Ask::from(k).leader(f)).is_some(); }
                    }
                }
                return Some(ok);
            }
            R::Polygon(p) => {
                let mut l: Vec<EntityId> = vec![];
                for e in &p.edges { let E(e) = self.entity(e)? else { return None }; l.push(e); }
                let mut list: Vec<K> = l.windows(2).map(|w| K::Equal(w[0], w[1])).collect();
                if let Some(c) = &p.circle && let Some(E(c)) = self.entity(c) { for e in &l { if p.inscribed == Some(false) { list.push(K::Tangent(*e, c)); } else if let Some([a, _]) = self.s.entity(*e)?.ends() { list.push(K::On(a, c)); } } }
                return Some(self.all(list));
            }
            // Rules of SolidWorks that were not understood keep their number. With all they refer to at hand they can be tried.
            R::Native { kind, operands, .. } => {
                let code: u32 = kind.as_str().strip_prefix("sldprt:sketch-relation:")?.parse().ok()?;
                let known: Vec<Thing> = operands.iter().filter_map(|o| self.thing(o)).collect();
                match (code, &known[..]) {
                    (17, [E(e)]) => { let l: Vec<K> = self.s.entity(*e)?.points().map(K::Fix).collect(); return Some(self.all(l)); }
                    (17, [P(p)]) => K::Fix(*p),
                    // A point on something unknown that is at the middle of the drawing is on that.
                    (9, [P(p)]) if operands.len() == 2 && self.turn.at(0.0, 0.0).norm() < 1e-9 && self.s.point(*p)?.norm() < 1e-9 => { if *p == PointId::ORIGIN { return Some(true); } K::Together(*p, PointId::ORIGIN) }
                    _ if known.len() < operands.len() => return None,
                    (4 | 25, [a]) => flat(self, true, *a, None)?,
                    (5 | 26, [a]) => flat(self, false, *a, None)?,
                    (4 | 25, [a, b]) => flat(self, true, *a, Some(*b))?,
                    (5 | 26, [a, b]) => flat(self, false, *a, Some(*b))?,
                    (7, [E(a), E(b)]) => K::Parallel(*a, *b),
                    (8, [E(a), E(b)]) => K::Square(*a, *b),
                    (9, [P(p), P(q)]) => { if p == q { return Some(true); } K::Together(*p, *q) }
                    (9, [P(p), E(e)] | [E(e), P(p)]) => { if self.s.entity(*e)?.points().any(|q| q == *p) { return Some(true); } K::On(*p, *e) }
                    (10, [E(a), E(b)]) => { if self.s.entity(*a)?.centre() == self.s.entity(*b)?.centre() { return Some(true); } K::Concentric(*a, *b) }
                    (12, [P(p), E(e)] | [E(e), P(p)]) => K::Middle(*p, *e),
                    (14, [E(a), E(b)]) => K::Equal(*a, *b),
                    (27, [E(a), E(b)]) => K::Inline(*a, *b),
                    _ => return None,
                }
            }
            _ => return None,
        };
        Some(self.add(one).is_some())
    }
    /// Two lines or arcs that mirror each other, by their points.
    fn alike(&self, a: EntityId, b: EntityId, l: EntityId) -> Option<Vec<K>> {
        let (ea, eb) = (self.s.entity(a)?, self.s.entity(b)?);
        let mut out = vec![];
        if let (Some(p), Some(q)) = (ea.centre(), eb.centre()) { if p != q { out.push(K::Alike(p, q, l)); } if ea.ends().is_none() { out.push(K::Equal(a, b)); return Some(out); } }
        let ([a0, a1], [b0, b1]) = (ea.ends()?, eb.ends()?);
        let line = match l.axis() { Some(Axis::X) => [Point2::ZERO, Point2::new(1.0, 0.0)], Some(Axis::Y) => [Point2::ZERO, Point2::new(0.0, 1.0)], None => { let [p, q] = self.s.entity(l)?.ends()?; [self.s.point(p)?, self.s.point(q)?] } };
        let d = (line[1] - line[0]).normalized()?;
        let over = |p: Point2| { let v = p - line[0]; line[0] + d * (2.0 * v.dot(d)) - v };
        let (b0, b1) = if over(self.s.point(a0)?).dist(self.s.point(b0)?) < SAME { (b0, b1) } else { (b1, b0) };
        for (p, q) in [(a0, b0), (a1, b1)] { if p != q { out.push(K::Alike(p, q, l)); } }
        Some(out)
    }
}

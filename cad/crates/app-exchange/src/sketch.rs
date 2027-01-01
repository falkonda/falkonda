//! Drawings: lines, arcs, circles and points of a sketch in the file become a sketch of the part, with the rules and sizes that
//! hold it together.
//!
//! Other programs let a sketch look in any direction; a sketch of the part always stands upright in its plane. So everything is
//! turned, and mirrored where the two look at the plane from opposite sides.
use ecad_say::word;
use crate::sums::{Said, Sums};
use app_sketch::{Added, Ask, Axis, ConId, ConKind as K, EntityId, Exact, Piece, Point2, PointId, Sketch, Span};
use cadmpeg_ir::CadIr;
use cadmpeg_ir::design::construction::FrameValue;
use cadmpeg_ir::design::ids::{SketchEntityId, SketchId};
use cadmpeg_ir::design::ops::sketch::{AngleOperands, DefiningRole, DistanceAxis, EntityDefinition, EntityForm, Operand, PlanarCurve, RadialMeasure, SketchRelation};
use cadmpeg_ir::design::selection::PrincipalEntity;
use kern_math::{Frame, Vec3};
use kern_script::kernel::Nurbs;
use std::collections::HashMap;
use std::f64::consts::TAU;

pub fn vec3(p: &cadmpeg_ir::math::Vector3) -> Vec3 { Vec3::new(p.x, p.y, p.z) }
pub fn point3(p: cadmpeg_ir::scalar::FinitePoint3) -> Vec3 { let p = p.get(); Vec3::new(p.x, p.y, p.z) }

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
        let Some(c) = curve(&e.definition) else { missing.push(word!("a curve without a shape")); continue };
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
            PlanarCurve::InfiniteLine { .. } => { missing.push(word!("a line without ends")); continue }
            c @ (PlanarCurve::Ellipse { .. } | PlanarCurve::Nurbs(_) | PlanarCurve::Parabola { .. } | PlanarCurve::Hyperbola { .. }) => match free(c, &pen.turn) {
                Some(g) => {
                    let Piece::Free(f) = g.piece() else { continue };
                    let made = if f.full && f.is_ellipse() { pen.s.free_piece(&g, f.a, f.b) } else {
                        let Some(a) = pen.end(&e.id, [0, 1], f.a) else { continue };
                        let b = if f.full { a } else { let Some(b) = pen.end(&e.id, [1, 0], f.b) else { continue }; b };
                        pen.s.free_piece(&g, a, b)
                    };
                    made.map(|m| m.ents[0])
                }
                None => { missing.push(if matches!(c, PlanarCurve::Nurbs(_)) { word!("a spline") } else { word!("a conic without ends") }); continue }
            },
            PlanarCurve::Spatial(_) => { missing.push(word!("a curve in space")); continue }
        };
        match made {
            Ok(n) => {
                if help { pen.s.set_help(n, true); }
                // What was projected from a solid does not move.
                if let EntityDefinition::Defined { form, .. } = &e.definition && matches!(**form, EntityForm::Derived(_)) { for p in pen.s.entity(n).into_iter().flat_map(|e| e.points()).collect::<Vec<_>>() { pen.s.set_fixed(p, true); } }
                pen.lines.insert(e.id.clone(), n);
            }
            Err(_) => missing.push(if matches!(c, PlanarCurve::Line { .. } | PlanarCurve::Circle { .. } | PlanarCurve::Arc { .. }) { word!("a line without length") } else { word!("a curve that is only a point") }),
        }
    }
    pen.ellipses(&all);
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

/// A free curve of the file in the plane of the part.
fn free(c: &PlanarCurve, turn: &Turn) -> Option<Exact> {
    // a direction, and a place `x` along it and `y` along the one to its left
    let on = |o: cadmpeg_ir::math::Point2, [u, v]: [f64; 2], x: f64, y: f64| turn.at(o.u + u * x - v * y, o.v + v * x + u * y);
    let three = |p: [Point2; 3], weights: Vec<f64>| (p[0].dist(p[2]) > 0.0).then(|| Exact::Spline { degree: 2, knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], poles: p.to_vec(), weights });
    match c {
        PlanarCurve::Ellipse { center, major, radii, range } => {
            let (o, d, [a, b]) = (center.get(), major.get(), radii.map(|r| r.get()));
            let c = turn.at(o.u, o.v);
            let [from, to] = range.map_or([0.0, TAU], |r| r.map(|w| w.get()));
            Some(Exact::Ellipse { c, u: on(o, d, a, 0.0) - c, v: on(o, d, 0.0, b) - c, from, to: from + if range.is_none() || (to - from).abs() > TAU - 1e-9 { TAU } else { (to - from).rem_euclid(TAU) } })
        }
        PlanarCurve::Parabola { vertex, axis, focal, range } => {
            let ([s, e], f) = (range.as_ref()?.map(|t| t.get()), focal.get());
            let at = |x: f64, y: f64| on(vertex.get(), axis.get(), x / (4.0 * f), y);
            three([at(s * s, s), at(s * e, (s + e) / 2.0), at(e * e, e)], vec![])
        }
        PlanarCurve::Hyperbola { center, major, radii, range } => {
            let ([s, e], [a, b]) = (range.as_ref()?.map(|t| t.get()), radii.map(|r| r.get()));
            let (m, w) = ((s + e) / 2.0, ((e - s) / 2.0).cosh());
            let at = |t: f64, w: f64| on(center.get(), major.get(), a * t.cosh() / w, b * t.sinh() / w);
            three([at(s, 1.0), at(m, w), at(e, 1.0)], vec![1.0, w, 1.0])
        }
        PlanarCurve::Nurbs(c) => {
            let weights: Vec<f64> = c.weights().map_or(vec![], |w| w.iter().map(|w| w.get()).collect());
            let c = Nurbs { degree: c.degree() as usize, knots: c.knots().iter().map(|k| f64::from(*k)).collect(), poles: c.control_points().iter().map(|p| { let p = p.get(); turn.at(p.u, p.v) }).collect::<Vec<_>>(), weights };
            let c = held(held(c)?.reversed())?.reversed();
            c.wrong().is_none().then(|| Exact::Spline { degree: c.degree, knots: c.knots, poles: c.poles, weights: c.weights })
        }
        _ => None,
    }
}
/// A curve whose first knots hold it at a pole. Other programs let one that closes run on beyond its ends.
fn held(c: Nurbs<Point2>) -> Option<Nurbs<Point2>> {
    let (d, n) = (c.degree, c.poles.len());
    if d == 0 || n <= d || c.knots.len() != n + d + 1 { return None; }
    Some(if c.knots[d] > c.knots[0] { c.split(c.knots[d]).1 } else { c })
}

/// What a rule speaks about.
#[derive(Clone, Copy)]
enum Thing { P(PointId), E(EntityId) }

impl Pen<'_> {
    fn at(&self, p: cadmpeg_ir::math::Point2) -> Point2 { self.turn.at(p.u, p.v) }
    /// SolidWorks keeps five points with a whole ellipse, its centre and then its four tips, and only these come out of the file.
    /// Whether the guess is right shows later: a solid that is not the one of the file is not taken.
    fn ellipses(&mut self, all: &[&cadmpeg_ir::design::ops::sketch::SketchEntity<cadmpeg_ir::design::ops::sketch::Planar>]) {
        let lone: Vec<(&SketchEntityId, PointId, Point2)> = all.iter().filter(|e| e.roles.is_empty() && matches!(e.definition, EntityDefinition::Free(PlanarCurve::Point(_)))).filter_map(|e| { let p = *self.points.get(&e.id)?; Some((&e.id, p, self.s.point(p)?)) }).collect();
        let mut i = 0;
        while i + 4 <= lone.len() {
            let [a, b, a2, b2] = [0, 1, 2, 3].map(|k| lone[i + k].2);
            let c = (a + a2) * 0.5;
            let (u, v) = (a - c, b - c);
            let (l, w) = (u.norm(), v.norm());
            let is = c.dist((b + b2) * 0.5) < SAME && l > SAME && w > SAME && (l - w).abs() > SAME && u.dot(v).abs() < SAME * l.max(w);
            let Some(mid) = lone[..i].iter().find(|p| is && p.2.dist(c) < SAME) else { i += 1; continue };
            let Ok(made) = self.s.free_piece(&Exact::Ellipse { c, u, v, from: 0.0, to: TAU }, a, a) else { i += 1; continue };
            // the points were only there for it: its own take their place
            let gone: Vec<PointId> = lone[i..i + 4].iter().map(|p| p.1).chain([mid.1]).filter(|p| *p != PointId::ORIGIN).collect();
            let dots: Vec<EntityId> = self.s.entities().iter().filter(|e| matches!(e.what, app_sketch::Entity::Dot { p } if gone.contains(&p))).map(|e| e.id).collect();
            self.s.remove(&dots, &[]);
            if let Some(app_sketch::Entity::Ellipse { c, a, b, .. }) = self.s.entity(made.ents[0]) {
                for (id, p) in [(mid.0, c), (lone[i].0, a), (lone[i + 1].0, b)] { self.points.insert(id.clone(), p); }
                for p in &lone[i + 2..i + 4] { self.points.remove(p.0); }
            }
            i += 4;
        }
    }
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
            R::Curvature { a, b, .. } => { let (E(a), E(b)) = (self.thing(a)?, self.thing(b)?) else { return None }; K::Curvature(a, b) }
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

#[cfg(test)]
mod tests {
    use super::*;
    use cadmpeg_ir::geometry::pcurve::{PcurveNurbs, PcurveNurbsPoles, WeightedPole2};
    use cadmpeg_ir::math::Point2 as Raw;
    use cadmpeg_ir::scalar::{Angle, FinitePoint2, FiniteReal, NonZeroReal, PositiveLength, UnitVector2};

    /// A curve that came in is the same as the one of the file: `at` gives that one between `from` and `to`, worked out another way.
    fn same(c: &PlanarCurve, [from, to]: [f64; 2], at: impl Fn(f64) -> (f64, f64)) {
        for t in [Turn { o: [0.0, 0.0], x: [1.0, 0.0], y: [0.0, 1.0] }, Turn { o: [3.0, -2.0], x: [0.6, 0.8], y: [0.8, -0.6] }] {
            let g = free(c, &t).expect("the app has this curve").piece();
            let p = |s: f64| { let (x, y) = at(from + (to - from) * s); t.at(x, y) };
            assert!(g.start().dist(p(0.0)) < 1e-9 && g.end().dist(p(1.0)) < 1e-9, "{:?} {:?}", g.start(), p(0.0));
            let mut last = -1e-9;
            for i in 0..=40 { let q = p(f64::from(i) / 40.0); assert!(g.foot(q).dist(q) < 1e-7, "{c:?}: {q:?}"); if i % 40 > 0 { let l = g.nearest(q); assert!(l > last); last = l; } }
            // and it can be drawn
            let mut s = Sketch::new();
            assert!(s.free_piece(&free(c, &t).unwrap(), g.start(), g.end()).is_ok());
        }
    }
    fn weight(k: &[f64], i: usize, d: usize, t: f64) -> f64 {
        if d == 0 { return f64::from(u8::from(k[i] <= t && t < k[i + 1])); }
        let part = |a: f64, b: f64, w: f64| if b > a { (t - a) / (b - a) * w } else { 0.0 };
        part(k[i], k[i + d], weight(k, i, d - 1, t)) + part(k[i + d + 1], k[i + 1], 0.0) + if k[i + d + 1] > k[i + 1] { (k[i + d + 1] - t) / (k[i + d + 1] - k[i + 1]) * weight(k, i + 1, d - 1, t) } else { 0.0 }
    }

    #[test]
    fn free_curves_of_a_file() {
        let at = |x: f64, y: f64| FinitePoint2::new(Raw { u: x, v: y }).unwrap();
        let way = |x: f64, y: f64| UnitVector2::new([x, y]).unwrap();
        let long = |v: f64| PositiveLength::new(v).unwrap();
        let (turned, upright) = (|x: f64, y: f64| (1.0 + 0.8 * x - 0.6 * y, 2.0 + 0.6 * x + 0.8 * y), way(0.8, 0.6));
        for r in [[0.0, TAU - 0.5], [-1.0, 1.5], [2.0, 7.0]] {
            let range = Some(r.map(|w| Angle::new(w).unwrap()));
            same(&PlanarCurve::Ellipse { center: at(1.0, 2.0), major: upright, radii: [long(9.0), long(4.0)], range }, r, |w| turned(9.0 * w.cos(), 4.0 * w.sin()));
        }
        let some = |r: [f64; 2]| Some(r.map(|w| FiniteReal::new(w).unwrap()));
        for r in [[-6.0, 9.0], [2.0, 5.0]] { same(&PlanarCurve::Parabola { vertex: at(1.0, 2.0), axis: upright, focal: long(2.0), range: some(r) }, r, |t| turned(t * t / 8.0, t)); }
        for r in [[-1.0, 1.4], [0.3, 2.0]] { same(&PlanarCurve::Hyperbola { center: at(1.0, 2.0), major: upright, radii: [long(5.0), long(3.0)], range: some(r) }, r, |t| turned(5.0 * t.cosh(), 3.0 * t.sinh())); }

        // splines: held at their ends, running on beyond them, and with weights
        let l = [(0.0, 0.0), (4.0, 9.0), (11.0, 8.0), (15.0, -2.0), (22.0, 1.0), (27.0, 9.0)];
        for (knots, w) in [(vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.5, 4.0, 4.0, 4.0, 4.0], [1.0; 6]), ((0..10).map(f64::from).collect(), [1.0; 6]), ((0..10).map(f64::from).collect(), [1.0, 2.0, 0.5, 1.0, 3.0, 1.0])] {
            let points: Vec<Raw> = l.iter().map(|p| Raw { u: p.0, v: p.1 }).collect();
            let poles = if w == [1.0; 6] { PcurveNurbsPoles::Polynomial { points } } else { PcurveNurbsPoles::Rational { points: points.into_iter().zip(w).map(|(point, w)| WeightedPole2 { point, weight: NonZeroReal::new(w).unwrap() }).collect() } };
            let c = PlanarCurve::Nurbs(PcurveNurbs::new(3, knots.clone(), poles, false).unwrap());
            same(&c, [knots[3], knots[6] - 1e-12], |t| {
                let k: Vec<f64> = (0..6).map(|i| weight(&knots, i, 3, t) * w[i]).collect();
                let all: f64 = k.iter().sum();
                (k.iter().zip(l).map(|(k, p)| k * p.0).sum::<f64>() / all, k.iter().zip(l).map(|(k, p)| k * p.1).sum::<f64>() / all)
            });
        }
    }
}

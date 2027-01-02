//! Plastic parts that fit together: bosses, hooks, lips, hinges, vents and feet, each with its counterpart in the other half. What they need
//! to know (walls, room, where the halves meet) is measured on the bodies as they are; the sizes come from `app_doc::plastic`.
use ecad_say::{Said, say};
use super::*;
use crate::metal::{Bit, border};
use app_doc::plastic::{self as rules, Hold, Holes, Plastic, Room, Stuff, What};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Good { Fine, Note, Bad }
/// A line about what it came to: what, and the value.
#[derive(Clone, Debug, PartialEq)]
pub struct Say { pub what: Said, pub is: Said, pub good: Good }
/// What its sizes came to, and what there is to say about them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Worked { pub sizes: Vec<(&'static str, f64)>, pub says: Vec<Say>, /** The material it counts with, and whether none was chosen. */ pub stuff: Option<(Said, bool)>, /** The bodies it works on. */ pub bodies: Vec<Name> }
impl Worked {
    pub fn size(&self, k: &str) -> Option<f64> { self.sizes.iter().find(|s| s.0 == k).map(|s| s.1) }
    fn say(&mut self, what: Said, is: impl Into<Said>, good: Good) { self.says.push(Say { what, is: is.into(), good }); }
}

/// Where hooks stand, so that a lip that comes later leaves room for them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stood { /** X along the edge, Y into the part, Z out of the half that holds it; its origin lies between the halves. */ at: Frame, wide: f64, on: Name }

/// What is done to a body, in this order.
struct Job { body: usize, cut: bool, tools: Vec<Made> }

fn p2(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
fn round(v: f64) -> f64 { (v * 100.0).round() / 100.0 }
// a number and its unit stay on one line
fn percent(v: f64) -> String { format!("{}\u{a0}%", app_doc::sums::number((v * 1000.0).round() / 10.0)) }
fn mm(v: f64) -> String { super::mm(v).replace(' ', "\u{a0}") }
fn newtons(v: f64) -> Said { Said::measure(format!("{}\u{a0}N", app_doc::sums::number(if v < 10.0 { (v * 10.0).round() / 10.0 } else { v.round() }))) }

/// A closed shape out of lines and arcs, one after the other.
struct Pen { at: Point2, row: Vec<(u32, Piece)>, first: Point2 }
impl Pen {
    fn new(x: f64, y: f64) -> Self { let p = p2(x, y); Self { at: p, row: vec![], first: p } }
    fn to(mut self, x: f64, y: f64) -> Self { let q = p2(x, y); if self.at.dist(q) > 1e-7 { self.row.push((self.row.len() as u32 + 1, Piece::Line { a: self.at, b: q })); self.at = q; } self }
    /// Around a middle, to the left or to the right.
    fn arc(mut self, x: f64, y: f64, c: Point2, left: bool) -> Self { let q = p2(x, y); let r = self.at.dist(c); if self.at.dist(q) > 1e-7 { self.row.push((self.row.len() as u32 + 1, Piece::Arc { a: self.at, b: q, c, r, left, full: false })); self.at = q; } self }
    fn close(self) -> Shape {
        let Point2 { x, y } = self.first;
        let mut row = self.to(x, y).row;
        let area: f64 = row.iter().flat_map(|(_, p)| { let t = p.trace(0.0, 1.0); t.windows(2).map(|w| w[0].cross(w[1])).collect::<Vec<_>>() }).sum();
        if area < 0.0 { row.reverse(); for (_, q) in &mut row { *q = q.flip(); } }
        Shape { outer: row, holes: vec![] }
    }
}

/// The border of a flat face, seen in its frame.
struct Rings(Vec<Vec<Point2>>);
impl Rings {
    fn has(&self, q: Point2) -> bool { self.0.iter().filter(|r| crate::metal::within(r, q)).count() % 2 == 1 }
    fn away(&self, q: Point2) -> f64 { self.0.iter().flat_map(|r| (0..r.len()).map(|i| crate::metal::apart(r[i], r[(i + 1) % r.len()], q))).fold(f64::INFINITY, f64::min) }
    /// Whether there is a face around a place as far as this.
    fn free(&self, q: Point2, r: f64) -> bool { self.has(q) && self.away(q) >= r - 1e-6 }
    fn size(&self) -> (Point2, Point2) { self.0.iter().flatten().fold((p2(f64::INFINITY, f64::INFINITY), p2(f64::NEG_INFINITY, f64::NEG_INFINITY)), |(a, b), q| (a.min(*q), b.max(*q))) }
}

/// A wall, or a plate, as it is beside a place where two halves meet.
#[derive(Clone, Copy, Debug)]
struct Side { plate: bool, /** From where to where it reaches, across the edge. */ wall: (f64, f64), /** The way into the part, along or against that. */ into: f64 }

/// Where a hook should stand.
struct Stand { at: Frame, holder: usize, catcher: usize, room: Room, long: f64, bow: f64 }

impl Run<'_> {
    pub(super) fn plastic(&mut self, s: &Step, q: &Plastic) -> Do<()> {
        if self.bodies.is_empty() { return no(say!("There is no part yet to put this on")); }
        let mut typed: Vec<(&'static str, f64)> = vec![];
        for o in &q.sizes {
            let k = rules::key(&o.of);
            if !q.has(k) { continue; }
            let v = self.num(&o.to)?;
            if v < 1e-6 && !matches!(k, "n" | "lean" | "shadow" | "dip" | "turn") || v < 0.0 && k != "turn" { return Err(Fault::new(say!("{}: the size has to be more than zero", q.about(k).0)).into()); }
            typed.push((k, v));
        }
        let own = |k: &str| typed.iter().find(|t| t.0 == k).map(|t| t.1);
        match q.what {
            What::Lip => self.lip(s, q, &own), What::Snap => self.snap(s, q, &own), What::Boss => self.bosses(s, q, &own),
            What::Hinge => self.living(s, q, &own), What::Vent => self.vent(s, q, &own), What::Foot => self.feet(s, q, &own),
        }
    }

    // ---- looking at what is there ----
    /// From where to where there is material along a line, in millimetres from `o`.
    fn runs(&self, b: usize, o: Vec3, d: Vec3, lo: f64, hi: f64, step: f64) -> Do<Vec<(f64, f64)>> {
        let body = &self.bodies[b].body;
        let n = ((hi - lo) / step).ceil().clamp(1.0, 4000.0) as usize;
        let at = |i: usize| lo + (hi - lo) * (i as f64 + 0.5) / n as f64;
        let is = kern_occt::inside(body, &(0..n).map(|i| o + d * at(i)).collect::<Vec<_>>())?;
        // where it changes, halved until it is exact
        let mut cuts: Vec<(f64, f64, bool)> = (1..n).filter(|i| is[*i] != is[*i - 1]).map(|i| (at(i - 1), at(i), is[i - 1])).collect();
        for _ in 0..18 {
            if cuts.is_empty() { break; }
            let mid = kern_occt::inside(body, &cuts.iter().map(|c| o + d * (0.5 * (c.0 + c.1))).collect::<Vec<_>>())?;
            for (c, m) in cuts.iter_mut().zip(mid) { let h = 0.5 * (c.0 + c.1); if m == c.2 { c.0 = h; } else { c.1 = h; } }
        }
        let mut ends: Vec<f64> = cuts.iter().map(|c| ((c.0 + c.1) * 5e4).round() / 1e5).collect();
        if is[0] { ends.insert(0, lo); }
        if is[n - 1] { ends.push(hi); }
        Ok(ends.chunks(2).map(|c| (c[0], c[1])).collect())
    }
    fn solid_at(&self, b: usize, p: Vec3) -> Do<bool> { Ok(kern_occt::inside(&self.bodies[b].body, &[p])?[0]) }
    /// How thick a body is behind a place on a face.
    fn behind(&self, b: usize, p: Vec3, n: Vec3) -> Do<f64> {
        let reach = Self::bounds(&self.bodies[b].body)?.size().norm() + 1.0;
        let r = self.runs(b, p, -n, 0.01, reach.min(200.0), 0.1)?;
        r.first().filter(|r| r.0 < 0.1).map(|r| r.1).ok_or_else(|| Fault::new(say!("This place lies beside the face")).at(p).into())
    }
    fn plastic_of(&self, b: usize, q: &Plastic) -> Stuff { rules::stuff(self.part.material_of(self.bodies[b].id), &q.way) }
    /// The sizes are known before anything is built with them, and stay to be read when that fails.
    fn came_to(&mut self, l: &[(&'static str, f64)]) { self.did.worked = Some(Arc::new(Worked { sizes: l.to_vec(), ..Worked::default() })); }
    fn told(&self, on: &[usize], stuff: Option<&Stuff>) -> Worked { Worked { bodies: on.iter().map(|b| self.bodies[*b].id).collect(), stuff: stuff.map(|s| (Said::from(s.is.name), s.guessed)), ..Worked::default() } }

    /// The flat face it was put on: the body, the face, and its frame.
    fn ground(&self, q: &Plastic) -> Do<(usize, usize, Frame)> {
        let On::Face(f) = &q.on else { return no(match q.what { What::Lip => say!("Click the rim where the two halves meet"), What::Boss => say!("Click the floor where the screw boss should stand"), What::Hinge => say!("Click the plate where it should fold"), What::Vent => say!("Click the wall where air should go through"), _ => say!("Click the face that should get feet") }) };
        let (b, i) = self.face(f)?;
        if self.bodies[b].body.sheet { return no(say!("This is a surface. Give it a thickness first")); }
        let Sits::Plane { o, n } = lies(&self.bodies[b].body)?[i].sits else { return no(say!("This works on a flat face only. Click a flat one")) };
        Ok((b, i, crate::place::flat(o, n)))
    }
    fn marks(&self, q: &Plastic) -> Do<Vec<Point2>> {
        let v = q.spots.iter().map(|p| Ok(p2(self.num(&p.x)?, self.num(&p.y)?))).collect::<Do<Vec<_>>>()?;
        if v.is_empty() { return no(say!("Click the place where it should be")); }
        Ok(v)
    }
    fn rings(&self, b: usize, f: usize, frame: &Frame) -> Do<Vec<Vec<Bit>>> {
        let body = &self.bodies[b].body;
        let all = border(body, frame).filter(|r| !r.is_empty()).ok_or_else(|| Fault::new(say!("The border of this face cannot be followed")))?;
        // other faces may lie in the same plane: only those rings count that the face itself has
        let rim: Vec<Point2> = body.parts.edges.iter().enumerate().filter(|(_, e)| e.sides.iter().any(|s| s.face == f)).filter_map(|(i, _)| { let t = trace(body, i); Some(frame.to_local(if t.len() == 2 { (t[0] + t[1]) * 0.5 } else { *t.get(t.len() / 2)? })) }).map(|p| p2(p.x, p.y)).collect();
        let near = |r: &[Bit]| { let p = crate::metal::points(r, 0.01); rim.iter().any(|q| (0..p.len()).any(|i| crate::metal::apart(p[i], p[(i + 1) % p.len()], *q) < 0.02)) };
        let mut v: Vec<Vec<Bit>> = all.into_iter().filter(|r| near(r)).collect();
        v.sort_by(|a, b| { let s = |r: &[Bit]| crate::metal::area(&crate::metal::points(r, 0.05)).abs(); s(b).total_cmp(&s(a)) });
        if v.is_empty() { return no(say!("The border of this face cannot be followed")); }
        Ok(v)
    }

    /// Where a body lies flat against others: which one, the way out of the first body, and how far along that.
    fn partings(&self, a: usize, with: Option<&Name>) -> Do<Vec<(usize, Vec3, f64)>> {
        let only = match with { Some(w) => Some(self.bodies.iter().position(|b| b.id == *w).ok_or_else(|| Fault::new(say!("The other half is gone")))?), None => None };
        let flat = |b: usize| -> Do<Vec<(Vec3, f64, Aabb3)>> { let body = &self.bodies[b].body; let info = body.faces()?; Ok(lies(body)?.iter().zip(info).filter_map(|(l, i)| match l.sits { Sits::Plane { o, n } => Some((n, o.dot(n), i.bounds)), _ => None }).collect()) };
        let mine = flat(a)?;
        let mut out: Vec<(usize, Vec3, f64)> = vec![];
        for k in 0..self.bodies.len() {
            if k == a || self.bodies[k].body.sheet || only.is_some_and(|o| o != k) { continue; }
            for (m, e, x) in flat(k)? { for (n, d, y) in &mine {
                if n.dot(m) < -1.0 + 1e-9 && (d + e).abs() < 2e-3 && x.inflate(1e-3).intersects(y) && !out.iter().any(|o| o.0 == k && o.1.dot(*n) > 1.0 - 1e-9 && (o.2 - d).abs() < 1e-6) { out.push((k, *n, *d)); }
            } }
        }
        Ok(out)
    }

    // ---- making it ----
    fn drawn_up(&self, f: u32, frame: &Frame, shape: &Shape, lo: f64, hi: f64) -> Do<Made> {
        let base = frame.with_origin(frame.origin() + frame.z() * lo);
        let dir = frame.z() * (hi - lo);
        self.one(shape.mix(Mix::new("pull").frame(&base).vec(dir).int(f)).done(), f, |cx| Occt.extrude(cx, &shape.profile(base), dir))
    }
    /// Turned about the normal of a frame; X of the shape leads outwards and Y along the normal.
    fn spun(&self, f: u32, at: &Frame, shape: &Shape) -> Do<Made> {
        let side = Frame::new(at.origin(), at.x().cross(at.z()), at.x()).unwrap_or(*at);
        self.one(shape.mix(Mix::new("turn").frame(&side).vec(at.origin()).vec(at.z()).num(TAU).int(f)).done(), f, |cx| Occt.revolve(cx, &shape.profile(side), at.origin(), at.z(), TAU))
    }
    /// Does all of it, and puts the bodies in place.
    fn carry_out(&mut self, s: &Step, jobs: Vec<Job>) -> Do<()> {
        let f = self.eng.own(s.id, 0);
        let mut by: BTreeMap<usize, Made> = BTreeMap::new();
        for j in jobs {
            if j.tools.is_empty() { continue; }
            let is = by.get(&j.body).cloned().unwrap_or_else(|| Made { body: self.bodies[j.body].body.clone(), key: self.bodies[j.body].key });
            let key = j.tools.iter().fold(Mix::new("plastic").text(if j.cut { "cut" } else { "join" }).key(is.key), |m, t| m.key(t.key)).int(f).done();
            let out = self.op(key, f, |cx| Occt.boolean(cx, if j.cut { BoolOp::Difference } else { BoolOp::Union }, &[&is.body], &j.tools.iter().map(|t| &t.body).collect::<Vec<_>>()))?;
            let [one] = &out[..] else { return no(if out.is_empty() { say!("Nothing would be left of the part") } else if j.cut { say!("It would cut the part in pieces. Make it smaller, or move it") } else { say!("It does not touch the part. Move it") }) };
            let how = if j.cut { Blend::Cut } else { Blend::Join };
            self.tools.entry(s.id).or_default().extend(j.tools.iter().map(|t| Tool { body: t.body.clone(), key: t.key, how: how.clone() }));
            self.did.met.push((how, vec![self.bodies[j.body].id]));
            by.insert(j.body, one.clone());
        }
        self.settle(s.id, by.into_iter().map(|(b, m)| (b, vec![m])).collect(), vec![])
    }

    // ---- lip and groove ----
    fn lip(&mut self, s: &Step, q: &Plastic, own: rules::Typed) -> Do<()> {
        let (a, i, frame) = self.ground(q)?;
        let n = frame.z();
        let here = frame.origin().dot(n);
        let other = self.partings(a, q.with.as_ref())?.into_iter().find(|p| p.1.dot(n) > 1.0 - 1e-9 && (p.2 - here).abs() < 1e-3).map(|p| p.0);
        if other.is_none() && q.mate { return Err(Fault::new(say!("No other half lies against this face. Cut a closed hollow part in two with Split, or build the lid so that it lies on the rim")).into()); }
        let rings = self.rings(a, i, &frame)?;
        if rings.len() < 2 { return no(say!("This face has no opening. Click the rim of a hollow part, where the two halves meet")); }
        // they follow the border of the opening, or the one outside; the wall lies to the left of both
        let way = |r: &[Bit]| -> Vec<(u32, Piece)> { r.iter().enumerate().map(|(i, b)| (i as u32 + 1, match b { Bit::One(p) => p.clone(), Bit::Run(p) => Piece::through(if r.len() == 1 && p.len() > 2 && p[0].dist(p[p.len() - 1]) < 1e-6 { &p[..p.len() - 1] } else { p }, r.len() == 1) })).collect() };
        let (out, inn) = (way(&rings[0]), way(&rings[1]));
        // the thinnest place of the wall decides
        let wall = inn.iter().flat_map(|(_, p)| (0..=8).map(|k| p.at(k as f64 / 8.0).0)).map(|q| out.iter().map(|(_, p)| p.distance(q)).fold(f64::INFINITY, f64::min)).fold(f64::INFINITY, f64::min);
        let wall = (wall * 1e6).round() / 1e6;
        let l = rules::lip(q, own, wall);
        self.came_to(&[("h", l.h), ("t", l.t), ("gap", l.gap), ("lean", l.lean), ("shadow", l.shadow)]);
        if l.t + l.gap > wall - 0.25 { let t = ((wall - l.gap) * 50.0).floor() / 100.0; return Err(if t > 0.3 { Fault::new(say!("A lip of {} and its gap leave nothing of the other wall, which is {} thick", mm(round(l.t)), mm(round(wall)))).fix(say!("Use {}", mm(t)), Mend::Set(at(s.id, "t"), t)) } else { Fault::new(say!("The wall is only {} thick, too thin for a lip and a groove", mm(round(wall)))) }.into()); }
        if l.lean > 10.0 { return Err(Fault::new(say!("A lip leans by 10° at most")).fix(say!("Use 1°"), Mend::Set(at(s.id, "lean"), 1.0)).into()); }
        let along = if q.flip { &out } else { &inn };
        let band = |line: &[(u32, Piece)], left: f64, right: f64| -> Do<Vec<Shape>> {
            let v = app_sketch::wall(line, left, right).filter(|v| !v.is_empty()).ok_or_else(|| Fault::new(say!("The rim is too tightly curved for this lip. Use a thinner one")))?;
            Ok(v.iter().map(Shape::of).collect())
        };
        let inner = crate::metal::points(&rings[if q.flip { 0 } else { 1 }], 0.01);
        let lean = |run: &Self, m: Made, f: u32| -> Do<Made> {
            if l.lean < 1e-6 { return Ok(m); }
            run.one(Mix::new("taper").key(m.key).num(l.lean).done(), f, |cx| {
                let away = |p: Vec3| { let p = frame.to_local(p); let p = p2(p.x, p.y); (0..inner.len()).map(|i| crate::metal::apart(inner[i], inner[(i + 1) % inner.len()], p)).fold(f64::INFINITY, f64::min) };
                // only the side that slides along the other half leans
                let walls: Vec<usize> = lies(&m.body)?.iter().enumerate().filter(|(_, l2)| !matches!(l2.sits, Sits::Plane { n: k, .. } if k.cross(n).norm() < 1e-6) && l2.rim.iter().all(|p| away(*p) > l.gap + 0.01)).map(|l| l.0).collect();
                Occt.draft(cx, &m.body, &walls, &frame, l.lean.to_radians())
            })
        };
        let (f, g, h) = (self.eng.own(s.id, 0), self.eng.own(s.id, 1), self.eng.own(s.id, 2));
        let shapes = band(along, l.t, 0.0)?;
        let mut lips = shapes.iter().map(|q| lean(self, self.drawn_up(f, &frame, q, 0.0, l.h)?, f)).collect::<Do<Vec<_>>>()?;
        let mut grooves = band(along, l.t + l.gap, l.gap)?.iter().map(|q| lean(self, self.drawn_up(g, &frame, q, 0.0, l.h + l.gap)?, g)).collect::<Do<Vec<_>>>()?;
        // hooks that stand there already go through it
        let stood: Vec<Stood> = self.hooks.iter().filter(|k| k.at.z().cross(n).norm() < 1e-6 && (k.at.origin().dot(n) - here).abs() < 1e-3).copied().collect();
        if !stood.is_empty() {
            let boxes = |run: &Self, all: &[&Stood], more: f64, f: u32| all.iter().map(|k| run.drawn_up(f, &k.at, &Shape::rect(p2(0.0, 0.0), k.wide + 2.0 * more, 4.0 * wall + 8.0, 0.0), -l.h - 2.0, l.h + 2.0)).collect::<Do<Vec<_>>>();
            let less = |run: &Self, v: Vec<Made>, by: Vec<Made>, f: u32| -> Do<Vec<Made>> {
                if by.is_empty() { return Ok(v); }
                let key = v.iter().chain(&by).fold(Mix::new("without"), |m, t| m.key(t.key)).int(f).done();
                run.op(key, f, |cx| Occt.boolean(cx, BoolOp::Difference, &v.iter().map(|m| &m.body).collect::<Vec<_>>(), &by.iter().map(|m| &m.body).collect::<Vec<_>>()))
            };
            let by = boxes(self, &stood.iter().collect::<Vec<_>>(), l.gap, f)?;
            lips = less(self, lips, by, f)?;
            let on: Vec<&Stood> = stood.iter().filter(|k| other.is_some_and(|o| self.bodies[o].id == k.on)).collect();
            let by = boxes(self, &on, 0.0, g)?;
            grooves = less(self, grooves, by, g)?;
        }
        self.know_pieces(f, &lips)?;
        self.know_pieces(g, &grooves)?;
        let mut told = self.told(&std::iter::once(a).chain(other).collect::<Vec<_>>(), None);
        told.sizes = vec![("h", l.h), ("t", l.t), ("gap", l.gap), ("lean", l.lean), ("shadow", l.shadow)];
        told.say(say!("Wall"), mm(round(wall)), Good::Fine);
        told.say(say!("Left beside the groove"), mm(round(wall - l.t - l.gap)), if wall - l.t - l.gap < 0.6 { Good::Note } else { Good::Fine });
        if !stood.is_empty() { told.say(say!("Hooks"), say!("It leaves room for {n} hook|It leaves room for {n} hooks", n = stood.len()), Good::Fine); }
        let (lo, hi) = (wall - l.t - l.gap, wall);
        self.did = Did { frame: Some(frame), shapes, span: Some((0.0, l.h)), worked: Some(Arc::new(told)), ..Did::default() };
        let mut jobs = vec![Job { body: a, cut: false, tools: lips }];
        if let Some(o) = other {
            jobs.push(Job { body: o, cut: true, tools: grooves });
            if l.shadow > 1e-6 {
                if l.shadow > l.h - 0.3 { return Err(Fault::new(say!("The shadow gap is as high as the lip, so one could look in")).fix(say!("Use 0.5 mm"), Mend::Set(at(s.id, "shadow"), 0.5)).into()); }
                let far = if q.flip { &inn } else { &out };
                let tools = band(far, lo + 0.5 * (hi - lo - l.t).min(l.gap), 1.0)?.iter().map(|q| self.drawn_up(h, &frame, q, 0.0, l.shadow)).collect::<Do<Vec<_>>>()?;
                self.know_pieces(h, &tools)?;
                jobs.push(Job { body: o, cut: true, tools });
            }
        }
        self.carry_out(s, jobs)
    }

    // ---- hooks ----
    /// The wall of a body beside a place, `u` leads into the body.
    fn beside_it(&self, b: usize, o: Vec3, d: Vec3, u: Vec3) -> Do<Option<Side>> {
        let size = Self::bounds(&self.bodies[b].body)?.size().norm();
        let mut best: Option<Side> = None;
        for level in [0.4, 1.5, 3.0, 6.0] {
            let at = o + u * level;
            let all = self.runs(b, at, d, -15.0, 15.0, 0.15)?;
            let Some(w) = all.iter().min_by(|x, y| { let far = |r: &(f64, f64)| r.0.max(-r.1).max(0.0); far(x).total_cmp(&far(y)) }).filter(|r| r.0.max(-r.1) < 4.0) else { continue };
            if w.1 - w.0 > 8.0 { if best.is_none() { return Ok(Some(Side { plate: true, wall: *w, into: 1.0 })); } continue; }
            if best.is_some_and(|k| k.wall.1 - k.wall.0 > w.1 - w.0 - 1e-3) { continue; }
            // the part is where more material follows
            let far = self.runs(b, at, d, -size, size, 0.4)?;
            let (left, right) = (far.iter().any(|r| r.1 < w.0 - 0.3), far.iter().any(|r| r.0 > w.1 + 0.3));
            let mid = (Self::bounds(&self.bodies[b].body)?.center() - at).dot(d);
            best = Some(Side { plate: false, wall: *w, into: if left == right { if mid < 0.5 * (w.0 + w.1) { -1.0 } else { 1.0 } } else if right { 1.0 } else { -1.0 } });
        }
        Ok(best)
    }
    fn stand(&self, s: &Step, q: &Plastic, i: usize) -> Do<(Stand, Option<Said>)> {
        let seat = &q.seats[i];
        let (b, e) = self.edge(&seat.edge)?;
        let body = &self.bodies[b].body;
        if body.sheet { return no(say!("This is a surface. Give it a thickness first")); }
        let info = &body.edges()?[e];
        let along = self.num(&seat.along)?;
        let long = info.len;
        if along.abs() > 0.5 * long - 1.0 { return Err(Fault::new(say!("The edge is {} long, so the hook can be {} from its middle at most", mm(round(long)), mm(round((0.5 * long - 1.0).max(0.0))))).fix(say!("Put it in the middle"), Mend::Set(At::Step(s.id, Which("along", i as u32)), 0.0)).into()); }
        let (p, t, bow) = match info.kind {
            EdgeKind::Line { dir } => (info.mid + dir * along, dir, 0.0),
            EdgeKind::Circle { center, axis, r } => {
                let t = trace(body, e);
                let m = if t.len() > 2 { t[t.len() / 2] } else { info.mid };
                let turn = Transform::rotation(center, axis, along / r).ok_or_else(|| Fault::new(say!("This edge cannot be followed")))?;
                let p = turn.point(m);
                (p, axis.cross(p - center).normalized().ok_or_else(|| Fault::new(say!("This edge cannot be followed")))?, 1.0 / r)
            }
            EdgeKind::Other => return no(say!("A hook stands on a straight or a round edge. Click another one")),
        };
        // the plane between the halves that is nearest to the edge
        let (k, n, far) = self.partings(b, q.with.as_ref())?.into_iter().filter(|c| c.1.dot(t).abs() < 1e-6).map(|c| (c.0, c.1, c.2 - p.dot(c.1))).min_by(|x, y| x.2.abs().total_cmp(&y.2.abs())).filter(|c| c.2.abs() < 8.0)
            .ok_or_else(|| Fault::new(if self.bodies.len() < 2 { say!("Hooks need two halves. Cut the part in two with Split first, then click the inner edge of the rim") } else { say!("No other half lies against the part here. Click the inner edge of the rim where the halves meet") }).at(p))?;
        let o = p + n * far;
        let d = n.cross(t).normalized().ok_or_else(|| Fault::new(say!("This edge cannot be followed")))?;
        let mine = self.beside_it(b, o, d, -n)?.ok_or_else(|| Fault::new(say!("There is no wall here to stand on")).at(o))?;
        let yours = self.beside_it(k, o, d, n)?.ok_or_else(|| Fault::new(say!("The other half has no wall here to take hold in")).at(o))?;
        if mine.plate && yours.plate { return Err(Fault::new(say!("Both halves are solid here, so a hook has no room. Hollow one of them with Shell")).at(o).into()); }
        let try_it = |swap: bool| -> Do<Result<Stand, f64>> {
            let ((h, hs, c, cs), up) = if swap { ((k, yours, b, mine), -n) } else { ((b, mine, k, yours), n) };
            if cs.plate { return Ok(Err(f64::INFINITY)); }
            // where the inner face of the wall is that it takes hold in
            let x = if cs.into > 0.0 { cs.wall.1 } else { cs.wall.0 };
            let root = o + d * x;
            let into = d * cs.into;
            let fr = Frame::new(root, up, into.cross(up)).ok_or_else(|| Fault::new(say!("This edge cannot be followed")))?;
            let size = Self::bounds(&self.bodies[c].body)?.size().norm();
            let high = self.runs(c, root + into * 2.0, up, 0.02, size, 0.2)?.first().map_or(size, |r| r.0);
            let from = self.runs(c, root - into * 0.25, up, 0.02, 12.0, 0.1)?.first().map_or(0.0, |r| r.0);
            Ok(Ok(Stand { at: fr, holder: h, catcher: c, long, bow, room: Room { wall: if hs.plate { self.behind(h, root + into * 2.0, up).unwrap_or(2.0) } else { hs.wall.1 - hs.wall.0 }, other: cs.wall.1 - cs.wall.0, up: high, from: if from < 0.05 { 0.0 } else { from }, long, plate: hs.plate } }))
        };
        let none = |_: &str| None;
        let works = |t: &Stand| rules::hook(q, &none, &self.plastic_of(t.holder, q), &t.room).is_ok();
        let (first, second) = (try_it(q.flip)?, try_it(!q.flip)?);
        Ok(match (first, second) {
            (Ok(t), Ok(u)) => if !works(&t) && works(&u) { (u, Some(say!("The other half, because there is more room on that side"))) } else { (t, None) },
            (Ok(t), _) => (t, None),
            (_, Ok(u)) => (u, Some(say!("The other half, because the other half is flat"))),
            _ => return Err(Fault::new(say!("There is no room for a hook here")).at(o).into()),
        })
    }
    fn snap(&mut self, s: &Step, q: &Plastic, own: rules::Typed) -> Do<()> {
        if q.seats.is_empty() { return no(say!("Click the inner edge of the rim, where a hook should be")); }
        let mut jobs: [Vec<Job>; 4] = [vec![], vec![], vec![], vec![]];
        let mut told: Option<Worked> = None;
        let (mut shapes, mut on, mut checks) = (vec![], vec![], vec![]);
        let mut worst: Option<(rules::Hook, f64, f64)> = None;
        let mut swaps: Vec<Said> = vec![];
        for i in 0..q.seats.len() {
            let (t, why) = self.stand(s, q, i)?;
            if let Some(w) = why && !swaps.contains(&w) { swaps.push(w); }
            let stuff = self.plastic_of(t.holder, q);
            let here = t.at.origin();
            let h = rules::hook(q, own, &stuff, &t.room).map_err(|need| Fault::new(say!("A hook needs {} of height inside the other half, and there are only {}. Make that half higher, or put the hook on the other one", mm((need * 2.0).ceil() / 2.0), mm(round(t.room.up)))).at(here))?;
            self.came_to(&[("w", h.w), ("l", h.l), ("t", h.t), ("y", h.y), ("gap", h.gap), ("off", h.off), ("lead", h.lead), ("back", h.back)]);
            if h.w > t.long - 0.2 { return Err(Fault::new(say!("The edge is only {} long", mm(round(t.long)))).fix(say!("Use {}", mm(((t.long - 1.0).max(1.0) * 2.0).floor() / 2.0)), Mend::Set(at(s.id, "w"), ((t.long - 1.0).max(1.0) * 2.0).floor() / 2.0)).into()); }
            if !(10.0..=70.0).contains(&h.lead) { return Err(Fault::new(say!("The slope to push it in has to be between 10° and 70°")).fix(say!("Use 30°"), Mend::Set(at(s.id, "lead"), 30.0)).into()); }
            if !(20.0..=90.0).contains(&h.back) { return Err(Fault::new(say!("The slope to pull it out has to be between 20° and 90°")).fix(say!("Use 90°"), Mend::Set(at(s.id, "back"), 90.0)).into()); }
            if h.off < h.gap { return Err(Fault::new(say!("The arm stands closer to the wall than the gap allows")).fix(say!("Use {}", mm(h.gap)), Mend::Set(at(s.id, "off"), h.gap)).into()); }
            if h.t / 2.0 < 0.2 { return Err(Fault::new(say!("The arm is too thin to be made")).fix(say!("Use 1 mm"), Mend::Set(at(s.id, "t"), 1.0)).into()); }
            let limit = t.room.up - h.gap;
            if h.top > limit + 1e-6 { let l = ((h.l - (h.top - limit)) * 10.0).floor() / 10.0; let f = Fault::new(say!("The hook ends {} over the plane between the halves, and the other half is only {} high inside", mm(round(h.top)), mm(round(t.room.up)))).at(here); return Err(if l > 1.0 { f.fix(say!("Use an arm of {}", mm(l)), Mend::Set(at(s.id, "l"), l)) } else { f }.into()); }
            let u = |k: usize| self.eng.own(s.id, number(8 * i + k));
            let (hook_f, catch_f, notch_f) = (u(0), u(1), u(2));
            // seen from the side: X into the part, Y towards the other half
            let side = Frame::new(here, t.at.x(), t.at.y()).ok_or_else(|| Fault::new(say!("This edge cannot be followed")))?;
            let cot = |a: f64| if a > 89.0 { 0.0 } else { 1.0 / a.to_radians().tan() };
            let (kb, kl) = (cot(h.back), cot(h.lead));
            let tip = h.hold + (h.off + h.y) * kb;
            let sag = t.bow * h.w * h.w / 8.0;
            let wall_at = |run: &Self, b: usize, level: f64| -> Do<f64> { Ok(run.runs(b, here + t.at.z() * level, -t.at.y(), 0.0, t.room.wall + t.room.other + 2.0, 0.05)?.first().map_or(0.0, |r| r.0)) };
            let shape = if t.room.plate {
                let sink = (0.5 * t.room.wall).min(0.3);
                Pen::new(h.gap, -sink).to(h.gap, 0.0).arc(h.off, h.r, p2(h.gap, h.r), true).to(h.off, h.hold).to(-h.y, tip).to(-h.y, tip + rules::TIP).to(h.off, h.top).to(h.off + h.t / 2.0, h.top).to(h.off + h.t / 2.0, h.hold)
                    .to(h.off + h.t, h.r).arc(h.off + h.t + h.r, 0.0, p2(h.off + h.t + h.r, h.r), true).to(h.off + h.t + h.r, -sink).close()
            } else {
                // it grows out of the wall, and holds on to what a groove has left of that
                let m = wall_at(self, t.holder, -h.r - 0.5 * h.t)?.max(0.0) + sag + 0.2;
                let size = Self::bounds(&self.bodies[t.holder].body)?.size().norm();
                let ground = self.runs(t.holder, here + t.at.y() * (h.off + 0.5 * h.t), -t.at.z(), h.r, size, 0.2)?.first().copied();
                let low = -h.r - h.t;
                let foot = low - (h.off + h.t + m);
                let deepest = ground.map_or(f64::NEG_INFINITY, |g| -(g.0 + 0.5 * (g.1 - g.0)));
                let pen = Pen::new(-m, -h.r).to(h.gap, -h.r).arc(h.off, 0.0, p2(h.gap, 0.0), true).to(h.off, h.hold).to(-h.y, tip).to(-h.y, tip + rules::TIP).to(h.off, h.top).to(h.off + h.t / 2.0, h.top).to(h.off + h.t / 2.0, h.hold).to(h.off + h.t, 0.0);
                // it ends in the floor where that comes first
                if deepest > low { pen.to(h.off + h.t, deepest).to(-m, deepest).close() } else if deepest > foot { pen.to(h.off + h.t, low).to(h.off + h.t - (low - deepest), deepest).to(-m, deepest).close() } else { pen.to(h.off + h.t, low).to(-m, foot).close() }
            };
            let arm = self.drawn_up(hook_f, &side, &shape, -h.w / 2.0, h.w / 2.0)?;
            // the same way all round: every line of the hook moved out by the gap
            let (gb, gl) = (h.gap / h.back.to_radians().sin(), h.gap / h.lead.to_radians().sin());
            let low = |x: f64| h.hold + (h.off - x) * kb - gb;
            let high = |x: f64| tip + rules::TIP + (x + h.y) * kl + gl;
            let (x0, x1) = (0.5 * h.off, -h.y - h.gap - sag);
            let hole = if h.window { let x2 = -t.room.other - sag - 1.0; Pen::new(x0, low(x0)).to(x1, low(x1)).to(x2, low(x1)).to(x2, high(x1)).to(x1, high(x1)).to(x0, high(x0)).close() } else { Pen::new(x0, low(x0)).to(x1, low(x1)).to(x1, high(x1)).to(x0, high(x0)).close() };
            let wide = h.w + 2.0 * h.gap;
            let catch = self.drawn_up(catch_f, &side, &hole, -wide / 2.0, wide / 2.0)?;
            self.know_pieces(hook_f, std::slice::from_ref(&arm))?;
            self.know_pieces(catch_f, std::slice::from_ref(&catch))?;
            // a lip that is there already makes room
            for (b, up, slot) in [(t.holder, 1.0, 0), (t.catcher, -1.0, 1)] {
                if slot == 1 && t.room.plate { continue; }
                let Some(w) = self.runs(b, here + t.at.z() * (0.3 * up), -t.at.y(), -0.02, t.room.other.max(t.room.wall) + 1.0, 0.05)?.first().copied().filter(|r| r.0 < 0.15) else { continue };
                let tall = self.runs(b, here - t.at.y() * (0.5 * (w.0 + w.1)).max(0.05), t.at.z() * up, 0.05, 12.0, 0.1)?.first().filter(|r| r.0 < 0.2).map_or(2.0, |r| r.1);
                let cut = Shape::rect(p2(0.0, 0.5 * (h.off + h.t) - 0.5 * (w.1 + h.gap + sag)), wide, h.off + h.t + w.1 + h.gap + sag, 0.0);
                let m = self.drawn_up(notch_f, &t.at, &cut, 0.0, up * (tall + 0.5))?;
                self.know_pieces(notch_f, std::slice::from_ref(&m))?;
                jobs[slot].push(Job { body: b, cut: true, tools: vec![m] });
            }
            jobs[2].push(Job { body: t.holder, cut: false, tools: vec![arm] });
            jobs[3].push(Job { body: t.catcher, cut: true, tools: vec![catch] });
            // where it is, and where it is while it bends
            let (b, c) = (t.holder, t.catcher);
            let place = move |x: f64, y: f64, e: f64| side.to_world(Vec3::new(x, y, e));
            let half = h.w / 2.0 - 0.02;
            let inner = h.off + h.t / 2.0;
            checks.push((i, b, c, [-half, 0.0, half].into_iter().flat_map(|e| [(h.off + 0.02, 0.5 * h.hold), (-h.y + 0.02, tip + 0.5 * rules::TIP), (-h.y + 0.05, tip + 0.08), (inner - 0.02, h.top - 0.02), (inner - 0.02, h.hold), (h.off + 0.25 * h.t, 0.5 * h.hold), (h.off + 0.02, h.hold - 0.05)].map(|(x, y)| place(x, y, e))).collect::<Vec<_>>(),
                [-half, 0.0, half].into_iter().flat_map(|e| [(inner + h.y, h.top - 0.02), (inner + h.y, h.hold), (inner + 0.5 * h.y, 0.7 * h.hold)].map(|(x, y)| place(x, y, e))).collect::<Vec<_>>()));
            self.hooks.push(Stood { at: t.at, wide: h.w, on: self.bodies[t.holder].id });
            on.push(here);
            shapes.push(shape);
            if worst.is_none_or(|w| h.strain / h.most > w.0.strain / w.0.most) { worst = Some((h, t.room.wall, t.room.other)); }
            if told.is_none() { let mut w = self.told(&[t.holder, t.catcher], Some(&stuff)); w.sizes = vec![("w", h.w), ("l", h.l), ("t", h.t), ("y", h.y), ("gap", h.gap), ("off", h.off), ("lead", h.lead), ("back", h.back)]; told = Some(w); }
        }
        let (Some(mut told), Some((h, _, other))) = (told, worst) else { return no(say!("Click the inner edge of the rim, where a hook should be")) };
        let part = h.strain / h.most;
        told.say(say!("Bends by"), mm(round(h.y)), Good::Fine);
        told.say(say!("Stretches its root by"), say!("{} of the {} it may", percent(h.strain), percent(h.most)), if part > 1.0 { Good::Bad } else if part > 0.9 { Good::Note } else { Good::Fine });
        told.say(say!("Push to close"), say!("{} a hook", newtons(h.push)), if h.push > 60.0 { Good::Note } else { Good::Fine });
        told.say(say!("Pull to open"), match h.pull { Some(v) => say!("{} a hook", newtons(v)), None => say!("Stays shut. Only a tool opens it") }, Good::Fine);
        told.say(say!("Takes hold in"), if h.window { say!("A window through the wall of {}", mm(round(other))) } else { say!("A pocket, not seen from outside") }, Good::Fine);
        if !swaps.is_empty() { told.say(say!("Stands on"), Said::join(swaps, ". "), Good::Note); }
        if q.way == rules::Way::Moulded && !h.window { told.say(say!("In the mould"), say!("The pocket needs a slide. A window does not"), Good::Note); }
        if part > 1.0 {
            // what would help: a longer arm
            let l = ((h.y * h.t / (1.09 * h.most * 0.9)).sqrt() * 2.0).ceil() / 2.0;
            self.remark(Fault::new(say!("This hook stretches its root by {}, and {} stands {} once. It may break", percent(h.strain), told.stuff.as_ref().map_or(say!("the plastic"), |s| s.0.clone()), percent(h.most))).at(on[0]).fix(say!("Make the arm {} long", mm(l)), Mend::Set(at(s.id, "l"), l)));
        }
        self.did = Did { shapes: vec![], middle: on.first().copied(), worked: Some(Arc::new(told)), ..Did::default() };
        self.carry_out(s, jobs.into_iter().flatten().collect())?;
        let lost = self.bodies.len();
        for (i, b, c, still, bent) in checks {
            if b.max(c) >= lost { continue; }
            let n = i + 1;
            if kern_occt::inside(&self.bodies[c].body, &still)?.contains(&true) { self.remark(Fault::new(say!("Hook {n} runs into the other half. Move it along the edge")).at(still[0])); }
            else { for k in [b, c] { if kern_occt::inside(&self.bodies[k].body, &bent)?.contains(&true) { self.remark(Fault::new(say!("Hook {n} has no room to bend: something stands behind it. Move it along the edge")).at(bent[0])); break; } } }
        }
        Ok(())
    }

    // ---- bosses ----
    /// A round post that stands on a face, seen from the side: `r` at its top, and wider at its foot, where it would break.
    fn post(r: f64, h: f64, lean: f64, foot: f64, sink: f64) -> Shape {
        let t = lean.to_radians().tan();
        let f = foot.min(0.4 * h);
        let (low, up) = (r + h * t + f, r + (h - f) * t);
        Pen::new(0.0, -sink).to(low, -sink).to(low, 0.0).to(up, f).to(r, h).to(0.0, h).close()
    }
    fn bosses(&mut self, s: &Step, q: &Plastic, own: rules::Typed) -> Do<()> {
        let (a, _, frame) = self.ground(q)?;
        let spots = self.marks(q)?;
        let n = frame.z();
        let world = |p: Point2| frame.to_world(Vec3::new(p.x, p.y, 0.0));
        let wall = self.behind(a, world(spots[0]), n)?;
        let here = frame.origin().dot(n);
        let halves: Vec<(usize, f64)> = self.partings(a, q.with.as_ref())?.into_iter().filter(|p| p.1.dot(n) > 1.0 - 1e-9 && p.2 > here + 1.0).map(|p| (p.0, p.2 - here)).collect();
        let (mut jobs, mut told, mut first) = ([vec![], vec![], vec![], vec![]], None, None);
        let mut lone = 0;
        for (i, p) in spots.iter().enumerate() {
            let o = world(*p);
            if !self.solid_at(a, o - n * 0.02)? { return Err(Fault::new(say!("Boss {} stands beside the face", i + 1)).at(o).into()); }
            // what of the other half is over it, and where that begins
            let mut over: Option<(usize, f64, f64, f64)> = None;
            for k in 0..self.bodies.len() {
                if k == a || self.bodies[k].body.sheet || q.with.is_some_and(|w| w != self.bodies[k].id) { continue; }
                let far = Self::bounds(&self.bodies[k].body)?.size().norm() + Self::bounds(&self.bodies[a].body)?.size().norm();
                let Some(r) = self.runs(k, o, n, 0.5, far, 0.2)?.first().copied() else { continue };
                let plane = halves.iter().filter(|h| h.0 == k && h.1 <= r.0 + 1e-3).map(|h| h.1).fold(f64::NAN, f64::max);
                let plane = if plane.is_nan() { r.0 } else { plane };
                if over.is_none_or(|v| r.0 < v.2) { over = Some((k, plane, r.0, r.1)); }
            }
            let b = rules::boss(q, own, wall, over.map(|v| v.1)).map_err(Fault::new)?;
            self.came_to(&[("h", b.h), ("d", b.d), ("n", b.n as f64), ("bore", b.bore), ("deep", b.deep), ("rib", b.rib), ("reach", b.reach), ("lean", b.lean), ("gap", b.gap)]);
            if b.bore > b.d - 1.2 { return Err(Fault::new(say!("A hole of {} leaves no wall in a boss of {}", mm(b.bore), mm(b.d))).fix(say!("Use {}", mm((b.bore + 3.2).ceil())), Mend::Set(at(s.id, "d"), (b.bore + 3.2).ceil())).into()); }
            if b.h < 1.0 { return Err(Fault::new(say!("There is no room for a boss between the floor and the other half")).at(o).into()); }
            if let Some(v) = over && b.h > v.2 + 1e-6 { return Err(Fault::new(say!("The boss runs into the other half")).at(o).fix(say!("Use {}", mm(round(v.1 - b.gap))), Mend::Set(at(s.id, "h"), round(v.1 - b.gap))).into()); }
            if b.deep > b.h + wall - 0.6 { let v = round(b.h + wall - 1.0); return Err(Fault::new(say!("The hole goes through the floor")).at(o).fix(say!("Use {}", mm(v)), Mend::Set(at(s.id, "deep"), v)).into()); }
            if !(0.0..=5.0).contains(&b.lean) { return Err(Fault::new(say!("The draft of a boss is 5° at most")).fix(say!("Use 0.5°"), Mend::Set(at(s.id, "lean"), 0.5)).into()); }
            let u = |k: usize| self.eng.own(s.id, number(8 * i + k));
            let (post_f, bore_f, rib_f, mate_f, through_f) = (u(0), u(1), u(2), u(3), u(4));
            let at_o = frame.with_origin(o);
            let sink = (0.5 * wall).min(0.3);
            let (r, rb) = (b.d / 2.0, b.bore / 2.0);
            let foot = (0.25 * wall).clamp(0.2, 0.6);
            let post = self.spun(post_f, &at_o, &Self::post(r, b.h, b.lean, foot, sink))?;
            let ease = 0.3f64.min(0.3 * (r - rb));
            let bore = self.spun(bore_f, &at_o, &Pen::new(0.0, b.h + 0.5).to(rb + ease, b.h + 0.5).to(rb + ease, b.h).to(rb, b.h - ease).to(rb, b.h - b.deep).to(0.0, b.h - b.deep).close())?;
            self.know_pieces(post_f, std::slice::from_ref(&post))?;
            self.know_pieces(bore_f, std::slice::from_ref(&bore))?;
            // the ribs: the first one leads to the nearest wall
            let mut ribs = vec![];
            if b.n > 0 {
                let way = |w: f64| at_o.x() * w.cos() + at_o.y() * w.sin();
                let z = o + n * (0.35 * b.h);
                let free = |w: f64| -> Do<f64> { Ok(self.runs(a, z + way(w) * (r + 0.05), way(w), 0.0, 1.5 * b.d, 0.2)?.first().map_or(f64::INFINITY, |r| r.0)) };
                let look = (0..8).map(|k| { let w = k as f64 * PI / 4.0; free(w).map(|f| (w, f)) }).collect::<Do<Vec<_>>>()?;
                let start = look.iter().filter(|l| l.1.is_finite()).min_by(|x, y| x.1.total_cmp(&y.1)).map_or(PI / 4.0, |l| l.0);
                for k in 0..b.n {
                    let w = start + TAU * k as f64 / b.n as f64;
                    let gap = free(w)?;
                    let hr = 0.75 * b.h;
                    let low = r + b.h * b.lean.to_radians().tan();
                    // a wall that is near is taken along
                    let (reach, end) = if gap < b.reach + 1.0 { (gap + 0.1, 0.5 * hr) } else { (b.reach, (0.1 * hr).min(0.5)) };
                    let plane = Frame::new(o, way(w).cross(n), way(w)).unwrap_or(at_o);
                    let shape = Pen::new(0.5 * r, -sink).to(low + reach, -sink).to(low + reach, end).to(r, hr).to(0.5 * r, hr).close();
                    ribs.push(self.drawn_up(rib_f, &plane, &shape, -b.rib / 2.0, b.rib / 2.0)?);
                }
                self.know_pieces(rib_f, &ribs)?;
            }
            jobs[0].push(Job { body: a, cut: false, tools: std::iter::once(post).chain(ribs).collect() });
            jobs[1].push(Job { body: a, cut: true, tools: vec![bore] });
            let mut seat = 0.0;
            let mut clamp = b.clamp;
            if let (Some((k, plane, from, to)), true) = (over, q.mate) {
                let (c, thick) = (from - plane, to - from);
                let whole = c + thick;
                clamp = b.clamp.min(whole);
                let (hw, hh) = b.screw.sunk;
                // the head goes in where the plastic over it is thick enough
                if whole - clamp >= b.screw.head.1 { seat = whole - clamp; } else { clamp = whole; }
                let rm = (b.screw.clear / 2.0 + 1.2).max(r).max(if seat > thick - 0.8 { hw / 2.0 + 1.6 } else { 0.0 });
                let top = o + n * plane;
                if c > 0.05 {
                    let hang = Frame::new(o + n * from, -n, frame.x()).unwrap_or(at_o);
                    let post = self.spun(mate_f, &hang, &Self::post(rm, c, b.lean, foot.min(0.25 * thick.max(0.8)), (0.5 * thick).min(0.3)))?;
                    self.know_pieces(mate_f, std::slice::from_ref(&post))?;
                    jobs[2].push(Job { body: k, cut: false, tools: vec![post] });
                }
                let rc = b.screw.clear / 2.0;
                let pen = Pen::new(0.0, -0.5).to(rc, -0.5);
                let shape = if seat > 0.0 { pen.to(rc, clamp).to(hw / 2.0, clamp).to(hw / 2.0, whole + 0.5).to(0.0, whole + 0.5) } else { pen.to(rc, whole + 0.5).to(0.0, whole + 0.5) }.close();
                let hole = self.spun(through_f, &frame.with_origin(top), &shape)?;
                self.know_pieces(through_f, std::slice::from_ref(&hole))?;
                jobs[3].push(Job { body: k, cut: true, tools: vec![hole] });
                let _ = hh;
            } else if over.is_none() { lone += 1; }
            if told.is_none() {
                first = Some(o);
                let mut w = self.told(&std::iter::once(a).chain(over.map(|v| v.0)).collect::<Vec<_>>(), None);
                w.sizes = vec![("h", b.h), ("d", b.d), ("n", b.n as f64), ("bore", b.bore), ("deep", b.deep), ("rib", b.rib), ("reach", b.reach), ("lean", b.lean), ("clamp", clamp), ("gap", b.gap)];
                let mate = over.is_some() && q.mate;
                if mate {
                    let least = if q.hold == Hold::Insert { b.screw.insert.map_or(b.grip, |i| 0.6 * i.1) } else { 1.5 * b.screw.d };
                    match rules::screw_for(clamp + b.gap, b.deep, if q.hold == Hold::Insert { least } else { b.grip }) {
                        Some(l) => { let holds = l - clamp - b.gap;
                            w.say(say!("Screw"), format!("{} × {}", b.screw.name, app_doc::sums::number(l)), Good::Fine);
                            w.say(say!("Holds on"), mm(round(holds)), if holds < least { Good::Bad } else { Good::Fine }); }
                        None => w.say(say!("Screw"), say!("None is short enough. Make the hole deeper"), Good::Bad),
                    }
                    w.say(say!("Screw head"), if seat > 0.0 { say!("Goes into the part") } else { say!("Stands on the part") }, Good::Fine);
                }
                w.say(say!("The hole is for"), match q.hold { Hold::Insert => say!("A brass insert {}, melted in", b.screw.name), Hold::Direct => say!("An {} screw that cuts its own thread", b.screw.name) }, Good::Fine);
                if q.hold == Hold::Insert && b.deep < b.grip - 1e-6 { w.say(say!("The insert"), say!("Needs a hole of {}", mm(b.grip)), Good::Bad); }
                if q.way == rules::Way::Moulded && (b.d - b.bore) / 2.0 > 0.65 * wall { w.say(say!("In the mould"), say!("Its wall of {} may sink in outside. 60 % of the floor is {}", mm(round((b.d - b.bore) / 2.0)), mm(round(0.6 * wall))), Good::Note); }
                told = Some(w);
            }
        }
        if lone > 0 && q.mate && self.bodies.len() > 1 { self.remark(Fault::new(say!("Nothing of the other half lies over {lone} boss, so it has no counterpart|Nothing of the other half lies over {lone} bosses, so they have no counterpart"))); }
        self.did = Did { frame: Some(frame), middle: first, worked: told.map(Arc::new), ..Did::default() };
        self.carry_out(s, jobs.into_iter().flatten().collect())
    }

    // ---- hinge ----
    fn living(&mut self, s: &Step, q: &Plastic, own: rules::Typed) -> Do<()> {
        let (a, _, frame) = self.ground(q)?;
        let p = self.marks(q)?[0];
        let n = frame.z();
        let o = frame.to_world(Vec3::new(p.x, p.y, 0.0));
        let wall = self.behind(a, o, n)?;
        let stuff = self.plastic_of(a, q);
        let h = rules::hinge(q, own, &stuff);
        self.came_to(&[("film", h.film), ("land", h.land), ("angle", h.angle), ("dip", h.dip)]);
        let size = Self::bounds(&self.bodies[a].body)?.size().norm();
        let chord = |w: f64| -> Do<(f64, f64)> {
            let d = frame.x() * w.cos() + frame.y() * w.sin();
            self.runs(a, o - n * 0.05, d, -size, size, 0.25)?.into_iter().find(|r| r.0 <= 0.0 && r.1 >= 0.0).ok_or_else(|| Fault::new(say!("This place lies beside the face")).at(o).into())
        };
        // it folds along the shorter way across
        let turn = match own("turn") { Some(v) => v, None => { let (x, y) = (chord(0.0)?, chord(PI / 2.0)?); if x.1 - x.0 < y.1 - y.0 - 1e-6 { 0.0 } else { 90.0 } } };
        let w = f64::to_radians(turn);
        let (lo, hi) = chord(w)?;
        if h.film > wall - h.dip - 0.2 { let v = ((0.3 * wall).min(0.4) * 100.0).round() / 100.0; return Err(Fault::new(say!("The plate is only {} thick, so there is nothing to make thinner", mm(round(wall)))).fix(say!("Use {}", mm(v)), Mend::Set(at(s.id, "film"), v)).into()); }
        let e = frame.x() * w.cos() + frame.y() * w.sin();
        // seen along the hinge: X across it, Y out of the face
        let side = Frame::new(o, e, n.cross(e)).ok_or_else(|| Fault::new(say!("This direction does not work")))?;
        // Y of that frame is e × x; it has to lead out of the face
        let up = side.y().dot(n).signum();
        let d = wall - h.film - h.dip;
        let r = (d / 3.0).min(0.5);
        let t = r * (PI / 8.0).tan();
        let (k, l) = (std::f64::consts::FRAC_1_SQRT_2, h.land / 2.0);
        let y = |v: f64| up * v;
        let over = 0.5;
        // the sides lean by 45 degrees, so that it folds both ways, and the corners are round, so that it does not tear there
        let shape = Pen::new(-l - d - over, y(over)).to(-l - t * k, y(-d + t * k)).arc(-l + t, y(-d), p2(-l + t, y(-d + r)), up > 0.0).to(l - t, y(-d)).arc(l + t * k, y(-d + t * k), p2(l - t, y(-d + r)), up > 0.0).to(l + d + over, y(over)).close();
        let f = self.eng.own(s.id, 0);
        let mut tools = vec![self.drawn_up(f, &side, &shape, lo - 0.5, hi + 0.5)?];
        if h.dip > 1e-6 { let z = wall; tools.push(self.drawn_up(f, &side, &Pen::new(-h.land, y(-z - 0.5)).to(h.land, y(-z - 0.5)).to(h.land, y(-z + h.dip)).to(-h.land, y(-z + h.dip)).close(), lo - 0.5, hi + 0.5)?); }
        self.know_pieces(f, &tools)?;
        let mut told = self.told(&[a], Some(&stuff));
        told.sizes = vec![("film", h.film), ("land", h.land), ("angle", h.angle), ("turn", turn), ("dip", h.dip)];
        told.say(say!("Plate"), mm(round(wall)), Good::Fine);
        told.say(say!("Stretches outside by"), percent(h.strain), Good::Fine);
        let soft = stuff.is.care == app_doc::materials::Care::Soft;
        if stuff.hinges && (soft || h.strain < 0.5) { told.say(say!("Lasts"), if soft { say!("Soft enough to bend again and again") } else if q.way == rules::Way::Printed { say!("Bends often. Print the film flat on the bed, and fold it right away") } else { say!("Bends thousands of times if it is folded right after it was moulded") }, Good::Fine); }
        else if !stuff.hinges && h.strain <= stuff.most { told.say(say!("Lasts"), say!("Stays under the {} this plastic stands", percent(stuff.most)), Good::Fine); }
        else { told.say(say!("Lasts"), if stuff.hinges { say!("Too thick for its width. It may crack") } else { say!("Only a few times: this plastic stands {}. Use PP, or a wider film", percent(stuff.most)) }, Good::Bad); }
        if h.film < 0.4 - 1e-9 && q.way == rules::Way::Printed { told.say(say!("Printing"), say!("Two layers of 0.2 mm are the least"), Good::Note); }
        self.did = Did { frame: Some(side), span: Some((lo, hi)), axes: vec![(o, e)], middle: Some(o), worked: Some(Arc::new(told)), ..Did::default() };
        self.carry_out(s, vec![Job { body: a, cut: true, tools }])
    }

    // ---- vents ----
    fn vent(&mut self, s: &Step, q: &Plastic, own: rules::Typed) -> Do<()> {
        let (a, i, frame) = self.ground(q)?;
        let p = self.marks(q)?[0];
        let n = frame.z();
        let rings = Rings(self.rings(a, i, &frame)?.iter().map(|r| crate::metal::points(r, 0.02)).collect());
        let wall = self.behind(a, frame.to_world(Vec3::new(p.x, p.y, 0.0)), n)?;
        let (lo, hi) = rings.size();
        let v = rules::vent(q, own, (hi.x - lo.x, hi.y - lo.y), wall);
        self.came_to(&[("w", v.w), ("l", v.l), ("s", v.s), ("bar", v.bar), ("edge", v.edge), ("turn", v.turn)]);
        let (sn, cs) = v.turn.to_radians().sin_cos();
        let place = |x: f64, y: f64| p2(p.x + x * cs - y * sn, p.y + x * sn + y * cs);
        let free = |x: f64, y: f64, r: f64| rings.free(place(x, y), r + v.edge);
        let (half, pitch) = (v.s / 2.0, v.s + v.bar);
        let mut all: Vec<(Shape, f64, Point2)> = vec![];
        let (rows, cols) = (|p: f64, l: f64| ((l - v.s) / p + 1e-9).floor().max(0.0) as i32, |m: i32| m as f64 / 2.0);
        match q.holes {
            Holes::Slot => {
                // slots lie along the longer side, in pieces that stay stiff
                let long = v.w >= v.l;
                let (w, l) = if long { (v.w, v.l) } else { (v.l, v.w) };
                let m = rows(pitch, l);
                for k in 0..=m {
                    let y = (k as f64 - cols(m)) * pitch;
                    let at = |x: f64| if long { (x, y) } else { (-y, x) };
                    let steps = ((w - v.s) / 0.25).floor().max(0.0) as i32;
                    let mut run: Option<f64> = None;
                    let mut found = vec![];
                    for j in 0..=steps + 1 {
                        let x = -(w - v.s) / 2.0 + j as f64 * 0.25;
                        let ok = j <= steps && { let (x, y) = at(x); free(x, y, half) };
                        match (ok, run) { (true, None) => run = Some(x), (false, Some(b)) => { found.push((b, x - 0.25)); run = None; } _ => {} }
                    }
                    for (b, e) in found {
                        let parts = ((e - b + v.s) / 40.0).ceil().max(1.0);
                        let one = (e - b + v.s + v.bar) / parts - v.bar - v.s;
                        if one < v.s { continue; }
                        for j in 0..parts as i32 {
                            let c = b + one / 2.0 + j as f64 * (one + v.s + v.bar);
                            let (x, y) = at(c);
                            let m = place(x, y);
                            let (sn, cs) = (v.turn + if long { 0.0 } else { 90.0 }).to_radians().sin_cos();
                            all.push((Shape::slot(Point2::ZERO, one, v.s).moved(1.0, |p| p2(m.x + p.x * cs - p.y * sn, m.y + p.x * sn + p.y * cs)), one * v.s + PI * half * half, m));
                        }
                    }
                }
            }
            Holes::Round | Holes::Hex => {
                let hex = q.holes == Holes::Hex;
                let high = pitch * 0.75f64.sqrt();
                let m = rows(high, v.l);
                let r = if hex { half / (PI / 6.0).cos() } else { half };
                for k in 0..=m {
                    let odd = k % 2 == 1;
                    let c = rows(pitch, v.w - if odd { pitch } else { 0.0 });
                    for j in 0..=c {
                        let (x, y) = ((j as f64 - cols(c)) * pitch, (k as f64 - cols(m)) * high);
                        if !free(x, y, r) { continue; }
                        let m = place(x, y);
                        let shape = if hex { let p = |k: i32| { let w = (v.turn + 30.0 + 60.0 * k as f64).to_radians(); p2(m.x + r * w.cos(), m.y + r * w.sin()) }; (1..6).fold(Pen::new(p(0).x, p(0).y), |t, k| t.to(p(k).x, p(k).y)).close() } else { Shape::circle(m, v.s) };
                        all.push((shape, if hex { 1.5 * 3f64.sqrt() * r * r } else { PI * half * half }, m));
                    }
                }
            }
        }
        if all.len() > 600 { return no(say!("That would be {} openings. Make them larger, or the field smaller", all.len())); }
        // something that stands behind the wall stays whole
        let up = |p: Point2, z: f64| frame.to_world(Vec3::new(p.x, p.y, z));
        let (deep, air) = (kern_occt::inside(&self.bodies[a].body, &all.iter().map(|o| up(o.2, -0.5 * wall)).collect::<Vec<_>>())?, kern_occt::inside(&self.bodies[a].body, &all.iter().map(|o| up(o.2, -wall - 0.1)).collect::<Vec<_>>())?);
        let was = all.len();
        let mut k = 0..;
        all.retain(|_| { let k = k.next().unwrap_or(0); deep[k] && !air[k] });
        if all.is_empty() { return Err(Fault::new(if was > 0 { say!("Something stands behind this wall. Click another place") } else { say!("No opening fits here. Make them smaller, or click further from the edge") }).at(up(p, 0.0)).into()); }
        let open: f64 = all.iter().map(|o| o.1).sum();
        let f = self.eng.own(s.id, 0);
        let tools = all.par_iter().map(|o| self.drawn_up(f, &frame, &o.0, 0.5, -wall - 0.05)).collect::<Do<Vec<_>>>()?;
        self.know_pieces(f, &tools)?;
        let mut told = self.told(&[a], None);
        told.sizes = vec![("w", v.w), ("l", v.l), ("s", v.s), ("bar", v.bar), ("edge", v.edge), ("turn", v.turn)];
        told.say(say!("Openings"), all.len().to_string(), Good::Fine);
        told.say(say!("Air goes through"), say!("{} mm², {} of the field", app_doc::sums::number(open.round()), percent(open / (v.w * v.l))), Good::Fine);
        if was > all.len() { told.say(say!("Left out"), say!("{n} with something behind it|{n} with something behind them", n = was - all.len()), Good::Note); }
        told.say(say!("Keeps out"), if v.s < 1.0 { say!("Wires of 1 mm") } else if v.s < 2.5 { say!("Tools and wires of 2.5 mm") } else if v.s < 12.5 { say!("Fingers, but not small tools") } else { say!("Nothing small: a finger fits through") }, if v.s < 12.5 { Good::Fine } else { Good::Note });
        self.did = Did { frame: Some(frame), shapes: all.into_iter().map(|o| o.0).collect(), span: Some((0.0, -wall)), worked: Some(Arc::new(told)), ..Did::default() };
        self.carry_out(s, vec![Job { body: a, cut: true, tools }])
    }

    // ---- feet ----
    fn feet(&mut self, s: &Step, q: &Plastic, own: rules::Typed) -> Do<()> {
        let (a, i, frame) = self.ground(q)?;
        let rings = Rings(self.rings(a, i, &frame)?.iter().map(|r| crate::metal::points(r, 0.02)).collect());
        let (lo, hi) = rings.size();
        let mid = lo.lerp(hi, 0.5);
        let first = rules::foot(own, (hi.x - lo.x, hi.y - lo.y), 2.0);
        // from each corner towards the middle, until there is room
        let r = first.d / 2.0 + first.edge;
        let long = hi.x - lo.x >= hi.y - lo.y;
        let want: Vec<Point2> = match first.n {
            1 => vec![mid],
            2 => if long { vec![p2(lo.x, mid.y), p2(hi.x, mid.y)] } else { vec![p2(mid.x, lo.y), p2(mid.x, hi.y)] },
            n => { let (low, high) = (n.div_ceil(2), n / 2); let row = |c: u32, far: bool| (0..c).map(move |k| { let t = if c == 1 { 0.5 } else { k as f64 / (c - 1) as f64 }; (t, far) }); row(low, false).chain(row(high, true)).map(|(t, far)| if long { p2(lo.x + t * (hi.x - lo.x), if far { hi.y } else { lo.y }) } else { p2(if far { hi.x } else { lo.x }, lo.y + t * (hi.y - lo.y)) }).collect() }
        };
        let mut spots: Vec<Point2> = vec![];
        for w in &want {
            let d = mid - *w;
            let start = p2(w.x + d.x.signum() * r.min(d.x.abs()), w.y + d.y.signum() * r.min(d.y.abs()));
            let steps = (start.dist(mid) / 0.25).ceil().max(1.0) as i32;
            let q = (0..=steps).map(|k| start.lerp(mid, k as f64 / steps as f64)).find(|q| rings.free(*q, r) && spots.iter().all(|o| o.dist(*q) > first.d + 1.0));
            match q { Some(q) => spots.push(q), None => return Err(Fault::new(say!("The feet do not fit on this face")).fix(say!("Use {}", mm((first.d * 1.5).round() / 2.0 - 0.5)), Mend::Set(at(s.id, "d"), ((first.d * 1.5).round() / 2.0 - 0.5).max(2.0))).into()) }
        }
        let up = |p: Point2| frame.to_world(Vec3::new(p.x, p.y, 0.0));
        let wall = spots.iter().map(|p| self.behind(a, up(*p), frame.z())).collect::<Do<Vec<_>>>()?.into_iter().fold(f64::INFINITY, f64::min);
        let v = rules::foot(own, (hi.x - lo.x, hi.y - lo.y), wall);
        self.came_to(&[("n", v.n as f64), ("d", v.d), ("h", v.h), ("deep", v.deep), ("edge", v.edge)]);
        if q.pit && v.deep > wall - 0.6 { let d = round((wall - 0.8).max(0.3)); return Err(Fault::new(say!("The floor is only {} thick", mm(round(wall)))).fix(say!("Use {}", mm(d)), Mend::Set(at(s.id, "deep"), d)).into()); }
        let f = self.eng.own(s.id, 0);
        let (r, sink) = (v.d / 2.0, (0.5 * wall).min(0.3));
        let ease = (0.25 * v.h).min(0.25 * v.d).min(1.0);
        let shape = if q.pit { Pen::new(0.0, 0.5).to(r, 0.5).to(r, -v.deep).to(0.0, -v.deep).close() } else { Pen::new(0.0, -sink).to(r, -sink).to(r, v.h - ease).to(r - ease, v.h).to(0.0, v.h).close() };
        let tools = spots.iter().map(|p| self.spun(f, &frame.with_origin(up(*p)), &shape)).collect::<Do<Vec<_>>>()?;
        self.know_pieces(f, &tools)?;
        let mut told = self.told(&[a], None);
        told.sizes = vec![("n", v.n as f64), ("d", v.d), ("h", v.h), ("deep", v.deep), ("edge", v.edge)];
        if q.pit { told.say(say!("For"), say!("Feet of ⌀{} that are stuck on", app_doc::sums::number(round(v.d - 0.5))), Good::Fine); told.say(say!("Floor left"), mm(round(wall - v.deep)), if wall - v.deep < 0.8 { Good::Note } else { Good::Fine }); }
        if v.n == 3 { told.say(say!("Stands"), say!("On three feet it never rocks"), Good::Fine); }
        self.did = Did { frame: Some(frame), shapes: spots.iter().map(|p| Shape::circle(*p, v.d)).collect(), span: Some((0.0, if q.pit { -v.deep } else { v.h })), worked: Some(Arc::new(told)), ..Did::default() };
        self.carry_out(s, vec![Job { body: a, cut: q.pit, tools }])
    }
}

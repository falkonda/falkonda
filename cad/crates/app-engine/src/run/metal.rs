//! Sheet metal. Every bend is built from what it is: a piece of a tube between two flat pieces. What it takes away from the sheet, what it
//! needs beside it so that nothing tears, and how two sides meet in a corner follow from the sheet as it is.
use ecad_say::say;
use super::*;
use crate::metal::Metal;
use app_doc::metal::{Corner, Curl, Flange, Fold, Form, Hem, Relief, Rule, Seat, Plate};
use kern_math::Vec2;
use kern_occt::show::Lie;
use std::f64::consts::FRAC_PI_2;

/// A straight piece of metal: a flat shape pulled along the normal of its frame.
#[derive(Clone, Debug)]
pub struct Prism { pub frame: Frame, pub shape: Shape, pub lo: f64, pub hi: f64, pub how: Blend }

/// How a strip of sheet goes on.
#[derive(Clone, Copy, Debug)]
pub(super) enum Go { Line(f64), /** The angle, to the left when above zero, and the radius of the side that is followed. */ Arc(f64, f64) }
/// A strip seen from the side. `left` says on which side of the way the metal lies. Its numbers: 2 and 3 for the ends, and for the piece `n`
/// 4n on the way and 4n + 1 on the other side.
pub(super) fn ribbon(at: Point2, dir: Vec2, moves: &[(u32, Go)], t: f64, left: bool) -> (Shape, Point2, Vec2) {
    let off = |d: Vec2| if left { d.perp() * t } else { -d.perp() * t };
    let turn = |d: Vec2, w: f64| { let (s, c) = w.sin_cos(); Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c) };
    let (mut p, mut d) = (at, dir);
    let (mut near, mut far) = (vec![], vec![]);
    for (n, g) in moves {
        match *g {
            Go::Line(l) => {
                let q = p + d * l;
                near.push((4 * n, Piece::Line { a: p, b: q }));
                far.push((4 * n + 1, Piece::Line { a: q + off(d), b: p + off(d) }));
                p = q;
            }
            Go::Arc(w, r) => {
                let s = w.signum();
                let c = p + d.perp() * (r * s);
                let e = turn(d, w);
                let q = c - e.perp() * (r * s);
                let o = if left == (w > 0.0) { r - t } else { r + t };
                near.push((4 * n, Piece::Arc { a: p, b: q, c, r, left: w > 0.0, full: false }));
                far.push((4 * n + 1, Piece::Arc { a: q + off(e), b: p + off(d), c, r: o, left: w < 0.0, full: false }));
                (p, d) = (q, e);
            }
        }
    }
    let mut outer = near;
    outer.push((3, Piece::Line { a: p, b: p + off(d) }));
    far.reverse();
    outer.extend(far);
    outer.push((2, Piece::Line { a: at + off(dir), b: at }));
    // the metal lies inside, on the left of its border
    if !left { outer.reverse(); for (_, q) in &mut outer { *q = back(q); } }
    (Shape { outer, holes: vec![] }, p, d)
}
fn back(p: &Piece) -> Piece { match *p { Piece::Line { a, b } => Piece::Line { a: b, b: a }, Piece::Arc { a, b, c, r, left, full } => Piece::Arc { a: b, b: a, c, r, left: !left, full }, ref p => p.clone() } }
/// A closed shape through these places, its sides numbered from 1.
pub(super) fn poly(p: &[Point2]) -> Shape {
    let area: f64 = (0..p.len()).map(|i| p[i].cross(p[(i + 1) % p.len()])).sum();
    let p: Vec<Point2> = if area < 0.0 { p.iter().rev().copied().collect() } else { p.to_vec() };
    Shape { outer: (0..p.len()).map(|i| (i as u32 + 1, Piece::Line { a: p[i], b: p[(i + 1) % p.len()] })).collect(), holes: vec![] }
}
/// What is left of a shape where `g · p ≤ c`.
fn clip(p: &[Point2], g: Vec2, c: f64) -> Vec<Point2> {
    let mut out: Vec<Point2> = vec![];
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (x, y) = (g.dot(a) - c, g.dot(b) - c);
        if x <= 0.0 { out.push(a); }
        if x < 0.0 && y > 0.0 || x > 0.0 && y < 0.0 { out.push(a + (b - a) * (x / (x - y))); }
    }
    out.dedup_by(|a, b| a.dist(*b) < 1e-9);
    if out.len() > 1 && out[0].dist(out[out.len() - 1]) < 1e-9 { out.pop(); }
    out
}

/// An edge of a sheet that something is bent from. `u` leads out of the sheet, `n` to the side it is bent to, `e` along the edge from `o` on.
#[derive(Clone, Copy, Debug)]
struct Rim { body: usize, face: usize, o: Vec3, e: Vec3, u: Vec3, n: Vec3, len: f64 }
/// A bend and the flat piece behind it. The bend begins `d0` before the edge.
#[derive(Clone, Copy, Debug)]
struct Turned { rim: Rim, t: f64, r: f64, th: f64, d0: f64, leg: f64 }
impl Turned {
    /// The way of the flat piece, and out of its outer face.
    fn along(&self) -> Vec3 { self.rim.u * self.th.cos() + self.rim.n * self.th.sin() }
    fn out(&self) -> Vec3 { self.rim.u * self.th.sin() - self.rim.n * self.th.cos() }
    /// Where the bend ends, on its inner face.
    fn foot(&self) -> Vec3 { self.rim.o + self.rim.u * (self.d0 + self.r * self.th.sin()) + self.rim.n * (self.r - self.r * self.th.cos()) }
}
/// How much of an outside size lies in the bend.
pub(crate) fn setback(th: f64, r: f64, t: f64) -> f64 { (th / 2.0).tan().clamp(0.0, 1.0) * (r + t) }

/// What stands at an end of an edge.
#[derive(Clone, Copy, Debug)]
enum End {
    Free,
    /// Another edge of the same step, by its place in the list.
    New { j: usize, same: bool },
    /// A bend that was there before.
    Old(Before),
    /// A side of the same step that comes to lie beside this one, though it grows from another part of the sheet: where their bends meet,
    /// and the way of the other one.
    Beside { at: Vec3, way: Vec3 },
}
#[derive(Clone, Copy, Debug)]
struct Before {
    /// Its middle line, along `e`; `u` leads out of the sheet at its beginning.
    c: Vec3, e: Vec3, u: Vec3, r: f64, th: f64,
    /// To which side of the sheet it goes, along the normal of the face it was seen on.
    up: bool,
    /// How far it reaches along `e` from `c`.
    span: (f64, f64),
    /// The inner face of what stands behind it: a point and the way out of the metal.
    inner: Option<(Vec3, Vec3)>,
}

/// Border lines of a face, seen in a rim: along the edge and out of the sheet.
pub(super) struct Border(Vec<Vec<Vec2>>);
impl Border {
    fn cross(&self, p: f64) -> Vec<f64> {
        let mut v: Vec<f64> = self.0.iter().flat_map(|l| l.windows(2)).filter(|w| (w[0].y > p) != (w[1].y > p)).map(|w| w[0].x + (w[1].x - w[0].x) * (p - w[0].y) / (w[1].y - w[0].y)).collect();
        v.sort_by(f64::total_cmp);
        v
    }
    /// From where to where there is metal around `s`, so far out.
    fn around(&self, s: f64, p: f64) -> Option<(f64, f64)> { self.cross(p).chunks(2).find(|c| c.len() == 2 && c[0] <= s && s <= c[1]).map(|c| (c[0], c[1])) }
    pub(super) fn has(&self, s: f64, p: f64) -> bool { self.around(s, p).is_some() }
}

impl Run<'_> {
    pub(crate) fn rule(&self, id: u32, q: &Rule, body: Name) -> Do<Metal> {
        let t = self.size(id, "t", &q.t, 2.0)?;
        let m = Metal { t, r: self.bend_radius(id, &q.r, t)?, k: self.num(&q.k)?, relief: q.relief.clone(), slot: match &q.slot { Some(n) => self.size(id, "slot", n, t)?, None => t }, gap: self.num(&q.gap)?, chart: Metal::chart_of(self.part, body, t), by: id };
        if !(0.0..=1.0).contains(&m.k) { return Err(Fault::new(say!("The K factor lies between 0 and 1, usually between 0.3 and 0.5")).fix(say!("Use 0.44"), Mend::Set(at(id, "k"), 0.44)).into()); }
        if m.gap < 0.05 { return Err(Fault::new(say!("Two sides need at least 0.05 mm between them, or they become one")).fix(say!("Use 0.5 mm"), Mend::Set(at(id, "gap"), 0.5)).into()); }
        Ok(m)
    }
    fn bend_radius(&self, id: u32, q: &Num, t: f64) -> Do<f64> {
        let r = self.num(q)?;
        if r < 0.01 { return Err(Fault::new(say!("No press bends without a radius: it has to be at least 0.01 mm")).fix(say!("Use {}", mm(t)), Mend::Set(at(id, "r"), t)).into()); }
        Ok(r)
    }

    pub(super) fn prism(&self, f: u32, q: &Prism) -> Do<Made> {
        let base = q.frame.with_origin(q.frame.origin() + q.frame.z() * q.lo);
        let dir = q.frame.z() * (q.hi - q.lo);
        self.one(q.shape.mix(Mix::new("pull").frame(&base).vec(dir).int(f)).done(), f, |cx| Occt.extrude(cx, &q.shape.profile(base), dir))
    }

    // ---- the first sheet ----
    pub(super) fn plate(&mut self, s: &Step, q: &Plate) -> Do<()> {
        let rule = self.rule(s.id, &q.rule, Name { step: s.id, piece: 0 })?;
        let f = self.eng.own(s.id, 0);
        let (frame, shapes, span) = match q.form {
            Form::Rect => (self.frame(&q.on)?, vec![Shape::rect(Point2::new(self.num(&q.x)?, self.num(&q.y)?), self.size(s.id, "w", &q.w, 80.0)?, self.size(s.id, "l", &q.l, 50.0)?, 0.0)], if q.flip { (0.0, -rule.t) } else { (0.0, rule.t) }),
            Form::Drawn => { let flat = self.flat(q.of)?; (flat.frame, self.shapes(s.id, &flat.plan, &q.shapes)?, if q.flip { (0.0, -rule.t) } else { (0.0, rule.t) }) }
            Form::Path => {
                let flat = self.flat(q.of)?;
                let w = self.size(s.id, "wide", &q.wide, 50.0)?;
                (flat.frame, vec![self.bent(s.id, &flat.plan, q, &rule)?], (-w / 2.0, w / 2.0))
            }
        };
        let (lines, caps) = Self::caps(&shapes);
        self.know(f, Knows::Pull { frame, lines, caps, lo: span.0, hi: span.1 });
        let all: Vec<Prism> = shapes.iter().map(|q| Prism { frame, shape: q.clone(), lo: span.0, hi: span.1, how: Blend::New }).collect();
        let made = all.par_iter().map(|q| self.prism(f, q)).collect::<Do<Vec<_>>>()?;
        self.did = Did { frame: Some(frame), shapes, span: Some(span), prisms: all.into_iter().map(|p| (Name { step: s.id, piece: 0 }, p)).collect(), ..Did::default() };
        self.blend(s, made, &Blend::New)?;
        for b in self.bodies.iter().filter(|b| b.id.step == s.id) { self.metals.insert(b.id, rule.clone()); }
        Ok(())
    }
    /// An open line, made thick, with a bend in every corner.
    fn bent(&self, id: u32, plan: &Plan, q: &Plate, m: &Metal) -> Do<Shape> {
        let of: Vec<(u32, Piece)> = plan.lines.iter().filter(|l| q.lines.is_empty() || q.lines.contains(&l.0)).cloned().collect();
        if of.is_empty() { return no(say!("Its sketch is empty. Draw the sheet as it is seen from the side")); }
        if of.iter().any(|p| p.1.is_free()) { return no(say!("A sheet is bent along straight lines and arcs, not along a free curve")); }
        let mut row = chain(&of.iter().map(|p| p.1.clone()).collect::<Vec<_>>(), |p| p.x + 1e-3 * p.y).ok_or_else(|| Fault::new(say!("The lines do not form one way")))?;
        let ends = |p: &Piece| (p.start(), p.end());
        // it runs the way its first line was drawn, so that the metal stays on its side when a point is moved
        let first = of.iter().min_by_key(|p| p.0).map(|p| ends(&p.1));
        if first.is_some_and(|(a, b)| row.iter().any(|p| p.start().dist(b) < 1e-6 && p.end().dist(a) < 1e-6)) { row = row.iter().rev().map(back).collect(); }
        if row.len() > 1 && ends(&row[0]).0.dist(ends(&row[row.len() - 1]).1) < 1e-6 { return no(say!("The line is closed. Leave a gap where the sheet should end")); }
        let number = |p: &Piece| of.iter().find(|q| { let (a, b) = ends(&q.1); let (c, d) = ends(p); (a.dist(c) < 1e-6 && b.dist(d) < 1e-6 || a.dist(d) < 1e-6 && b.dist(c) < 1e-6) && q.1.at(0.5).0.dist(p.at(0.5).0) < 1e-6 }).map_or(1, |q| q.0);
        let left = !q.flip;
        let dir = |p: &Piece, last: bool| match *p { Piece::Line { a, b } => (b - a) / a.dist(b), Piece::Arc { c, r, left, .. } => { let v = (if last { p.end() } else { p.start() }) - c; if left { v.perp() / r } else { -v.perp() / r } } _ => Vec2::new(1.0, 0.0) };
        // what every corner takes from the lines beside it
        let mut corner = vec![None; row.len()];
        for i in 0..row.len() - 1 {
            let (a, b) = (dir(&row[i], true), dir(&row[i + 1], false));
            let w = a.cross(b).atan2(a.dot(b));
            if w.abs() < 1e-6 { continue; }
            if !row[i].is_line() || !row[i + 1].is_line() { return no(say!("An arc has to run into the next line without a corner")); }
            if w.abs() > PI - 1e-3 { return no(say!("The line runs back on itself. Use a hem for that")); }
            let r = if (w > 0.0) == left { m.r + m.t } else { m.r };
            corner[i] = Some((w, r, r * (w.abs() / 2.0).tan()));
        }
        let mut moves = vec![];
        for (i, p) in row.iter().enumerate() {
            let n = 2 * number(p);
            match *p {
                Piece::Line { a, b } => {
                    let l = a.dist(b) - corner[i].map_or(0.0, |c: (f64, f64, f64)| c.2) - if i > 0 { corner[i - 1].map_or(0.0, |c| c.2) } else { 0.0 };
                    if l < 1e-4 { return Err(Fault::new(say!("A line of {} is too short for the bends beside it", mm((a.dist(b) * 100.0).round() / 100.0))).fix(say!("Bend with {}", mm(m.t / 2.0)), Mend::Set(at(id, "r"), m.t / 2.0)).into()); }
                    moves.push((n, Go::Line(l)));
                }
                Piece::Arc { r, left: turn, .. } => {
                    if turn == left && r - m.t < 0.01 { return no(say!("An arc of {} is too tight for a sheet of {}", mm(r), mm(m.t))); }
                    let w = { let (a, b) = (dir(p, false), dir(p, true)); let w = a.cross(b).atan2(a.dot(b)); if turn { w.rem_euclid(TAU) } else { -(-w).rem_euclid(TAU) } };
                    moves.push((n, Go::Arc(w, r)));
                }
                Piece::Free(_) => {}
            }
            if let Some((w, r, _)) = corner[i] { moves.push((n + 1, Go::Arc(w, r))); }
        }
        Ok(ribbon(row[0].start(), dir(&row[0], false), &moves, m.t, left).0)
    }

    // ---- what is there ----
    /// How thick a body is behind a flat face: the nearest face that looks the other way.
    pub(super) fn thick(all: &[Lie], f: usize) -> Option<f64> {
        let Sits::Plane { o, n } = all[f].sits else { return None };
        all.iter().filter_map(|l| match l.sits { Sits::Plane { o: p, n: k } if n.dot(k) < -1.0 + 1e-9 => Some((o - p).dot(n)), _ => None }).filter(|d| *d > 1e-6).min_by(f64::total_cmp)
    }
    /// What holds for a body: what its first step said, or what can be seen on it.
    pub(crate) fn metal_of(&self, b: usize, seen: Option<f64>) -> Do<Metal> {
        if let Some(m) = self.metals.get(&self.bodies[b].id) { return Ok(m.clone()); }
        let t = seen.or_else(|| Metal::guess(&self.bodies[b].body)).ok_or_else(|| Fault::new(say!("This is not a sheet: it has no two sides that lie close to each other")))?;
        Ok(Metal { t, r: t, slot: t, chart: Metal::chart_of(self.part, self.bodies[b].id, t), ..Metal::default() })
    }
    pub(super) fn border(&self, b: usize, f: usize, o: Vec3, e: Vec3, u: Vec3) -> Do<Border> {
        let body = &self.bodies[b].body;
        let info = body.edges()?;
        Ok(Border(body.parts.edges.iter().enumerate().filter(|(i, q)| !info[*i].inner && q.sides.iter().any(|s| s.face == f)).map(|(i, _)| trace(body, i).iter().map(|p| Vec2::new((*p - o).dot(e), (*p - o).dot(u))).collect()).collect()))
    }

    /// The edge to bend from, and which of its two faces is the sheet.
    fn rim(&self, b: usize, i: usize, flip: bool, t: Option<f64>) -> Do<(Rim, f64)> {
        let body = &self.bodies[b].body;
        if body.sheet { return no(crate::metal::SKIN); }
        let q = &body.edges()?[i];
        let EdgeKind::Line { .. } = q.kind else { return no(say!("Only a straight edge can be bent")) };
        let all = lies(body)?;
        let plane = |f: usize| match all[f].sits { Sits::Plane { n, .. } => Some(n), _ => None };
        let (Some(p), Some(k)) = (plane(q.faces[0]), plane(q.faces[1])) else { return no(say!("The sheet has to be flat beside the edge")) };
        if p.dot(k).abs() > 1e-6 { return no(say!("The edge of the sheet is slanted here. Bend first and bevel it afterwards")); }
        let area = body.faces()?;
        let t = match t { Some(t) => t, None => q.faces.iter().filter_map(|f| Self::thick(all, *f)).min_by(f64::total_cmp).ok_or_else(|| Fault::new(say!("This is not a sheet: nothing lies behind this edge")))? };
        let broad = |f: usize| { let Sits::Plane { o, n } = all[f].sits else { return false }; all.iter().any(|l| matches!(l.sits, Sits::Plane { o: p, n: k } if n.dot(k) < -1.0 + 1e-9 && ((o - p).dot(n) - t).abs() < 1e-5)) };
        let Some(face) = q.faces.into_iter().filter(|f| broad(*f)).max_by(|a, b| area[*a].area.total_cmp(&area[*b].area)) else { return no(say!("Pick a long edge of the sheet, not one across its thickness")) };
        let side = q.faces[usize::from(q.faces[0] == face)];
        let (Some(mut n), Some(u)) = (plane(face), plane(side)) else { return no(say!("The sheet has to be flat beside the edge")) };
        let ends = trace(body, i);
        let (mut face, mut lift) = (face, Vec3::ZERO);
        if flip {
            // the same place on the other side of the sheet
            let under = |f: usize| matches!(all[f].sits, Sits::Plane { o, n: k } if n.dot(k) < -1.0 + 1e-9 && ((q.mid - o).dot(n) - t).abs() < 1e-5);
            face = body.edges()?.iter().filter(|e| e.faces.contains(&side)).flat_map(|e| e.faces.map(|f| (f, e.mid.dist(q.mid - n * t)))).filter(|f| f.0 != side && under(f.0)).min_by(|a, b| a.1.total_cmp(&b.1)).ok_or_else(|| Fault::new(say!("The other side of the sheet does not reach this edge")))?.0;
            (lift, n) = (n * -t, -n);
        }
        let e = u.cross(n).normalized().unwrap_or(Vec3::X);
        let (a, z) = if (ends[1] - ends[0]).dot(e) > 0.0 { (ends[0], ends[1]) } else { (ends[1], ends[0]) };
        Ok((Rim { body: b, face, o: a + lift, e, u, n, len: a.dist(z) }, t))
    }

    /// The bend that already stands at this corner of a sheet.
    fn before(&self, rim: &Rim, v: Vec3, t: f64) -> Do<Option<Before>> {
        let body = &self.bodies[rim.body].body;
        let (all, info) = (lies(body)?, body.edges()?);
        for (i, q) in info.iter().enumerate() {
            if q.bend != kern_script::kernel::Bend::Smooth || !q.faces.contains(&rim.face) { continue; }
            let other = q.faces[usize::from(q.faces[0] == rim.face)];
            let Sits::Cylinder { o, axis, r } = all[other].sits else { continue };
            let ends = trace(body, i);
            if ends.len() != 2 || !ends.iter().any(|p| p.dist(v) < 1e-5) { continue; }
            let u = outward(body, i, rim.face, rim.n);
            let (c, e) = (o + axis * (ends[0] - o).dot(axis), if axis.dot(u.cross(rim.n)) > 0.0 { axis } else { -axis });
            let up = (c - v).dot(rim.n) > 0.0;
            let r = if up { r } else { r - t };
            let along: Vec<f64> = body.parts.edges.iter().enumerate().filter(|q| q.1.sides.iter().any(|s| s.face == other)).flat_map(|q| trace(body, q.0)).map(|p| (p - c).dot(e)).collect();
            let (mut th, mut inner) = (0.0f64, None);
            for (k, w) in info.iter().enumerate() {
                if k == i || !w.faces.contains(&other) || !matches!(w.kind, EdgeKind::Line { .. }) { continue; }
                // how far round it is, from the sheet on
                let s = if up { rim.n } else { -rim.n };
                let out = (w.mid - c) - e * (w.mid - c).dot(e);
                th = th.max(out.dot(u).atan2(-out.dot(s)).rem_euclid(TAU));
                // the flat piece behind it
                let leg = w.faces[usize::from(w.faces[0] == other)];
                if let Sits::Plane { o, n } = all[leg].sits && w.bend == kern_script::kernel::Bend::Smooth && leg != rim.face && up { inner = Some((o, n)); }
            }
            if th < 1e-6 { th = FRAC_PI_2; }
            return Ok(Some(Before { c, e, u, r, th, up, span: along.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| (s.0.min(*v), s.1.max(*v))), inner }));
        }
        Ok(None)
    }

    // ---- sides and hems ----
    pub(super) fn flange(&mut self, s: &Step, q: &Flange) -> Do<()> {
        let w = self.num(&q.angle)?;
        if !(0.5..=179.0).contains(&w) { return Err(Fault::new(if w >= 180.0 { say!("To fold it all the way back use a hem") } else { say!("The angle has to be between 0.5° and 179°") }).fix(say!("Use 90°"), Mend::Set(at(s.id, "angle"), 90.0)).into()); }
        let (h, from, upto) = (self.size(s.id, "h", &q.h, 20.0)?, self.num(&q.from)?, self.num(&q.upto)?);
        let own = q.r.as_ref().map(|r| self.num(r)).transpose()?;
        let th = w.to_radians();
        self.turn_up(s, &q.edges, q.flip, (from, upto), &q.corner, &|run, rim, m| {
            let r = match own { Some(_) => run.bend_radius(s.id, q.r.as_ref().unwrap_or(&q.h), m.t)?, None => m.r };
            let sb = setback(th, r, m.t);
            let leg = h - sb;
            if leg < 1e-3 { let least = ((sb + 2.0 * m.t) * 2.0).ceil() / 2.0; return Err(Fault::new(say!("The side ends within its own bend, which is {} high", mm((sb * 100.0).round() / 100.0))).fix(say!("Use {}", mm(least)), Mend::Set(at(s.id, "h"), least)).into()); }
            let d0 = match q.seat { Seat::Inside => -sb, Seat::Outside => -(th / 2.0).tan().clamp(0.0, 1.0) * r, Seat::Beyond => 0.0 };
            Ok(Turned { rim, t: m.t, r, th, d0, leg })
        })
    }
    pub(super) fn hem(&mut self, s: &Step, q: &Hem) -> Do<()> {
        let l = if q.curl == Curl::Rolled { 0.0 } else { self.size(s.id, "l", &q.l, 8.0)? };
        let d = if q.curl == Curl::Closed { 0.0 } else { self.size(s.id, "d", &q.d, 3.0)? };
        let w = if q.curl == Curl::Rolled { self.num(&q.angle)? } else { 180.0 };
        self.turn_up(s, &q.edges, q.flip, (0.0, 0.0), &Corner::Mitre, &|_, rim, m| {
            let t = m.t;
            let short = |least: f64| { let least = (least * 2.0).ceil() / 2.0; Fault::new(say!("The hem has to reach back at least {}", mm(least))).fix(say!("Use {}", mm(least)), Mend::Set(at(s.id, "l"), least)) };
            let (r, th, leg) = match q.curl {
                Curl::Closed | Curl::Open => { let r = if q.curl == Curl::Closed { 0.05f64.max(0.025 * t) } else { d / 2.0 }; if l < r + 1.5 * t { return Err(short(r + 1.5 * t).into()); } (r, PI, l - r - t) }
                Curl::Drop => {
                    let (r, g) = (d / 2.0, 0.05);
                    let leg = |w: f64| (r * (1.0 - w.cos()) - g) / -w.sin();
                    let long = |w: f64| r + t - r * w.sin() - leg(w) * w.cos();
                    let (mut a, mut b) = (PI + 1e-3, 1.5 * PI - 1e-3);
                    if l < long(b) + 0.5 * t { return Err(short(long(b) + 0.5 * t).into()); }
                    for _ in 0..80 { let c = 0.5 * (a + b); if long(c) > l { a = c; } else { b = c; } }
                    (r, a, leg(a))
                }
                Curl::Rolled => {
                    let r = d / 2.0;
                    let most = (360.0 - (r / (r + t)).acos().to_degrees()).floor() - 1.0;
                    if w < 5.0 || w > most { return Err(Fault::new(say!("A roll goes round between 5° and {most}°, then it meets the sheet")).fix(say!("Use 270°"), Mend::Set(at(s.id, "angle"), 270.0f64.min(most))).into()); }
                    (r, w.to_radians(), 0.0)
                }
            };
            Ok(Turned { rim, t, r, th, d0: -setback(th.min(PI), r, t).max(if th > FRAC_PI_2 { r + t } else { 0.0 }), leg })
        })
    }

    #[expect(clippy::type_complexity)]
    fn turn_up(&mut self, s: &Step, edges: &[Edge], flip: bool, free: (f64, f64), corner: &Corner, how: &dyn Fn(&Self, Rim, &Metal) -> Do<Turned>) -> Do<()> {
        let picks: Vec<app_doc::steps::Pick> = edges.iter().map(|e| app_doc::steps::Pick::Edge(*e)).collect();
        let found = self.edges(s.id, &picks)?;
        self.did.on = found.iter().map(|(b, e)| (self.bodies[*b].id, e.clone())).collect();
        if free.0 < 0.0 || free.1 < 0.0 { return Err(Fault::new(say!("What stays free of an edge cannot be less than nothing")).fix(say!("Use the whole edge"), Mend::Set(at(s.id, if free.0 < 0.0 { "from" } else { "upto" }), 0.0)).into()); }
        // in the order they were picked, for the first one covers the others
        let mut order: Vec<(usize, usize, u32)> = vec![];
        for e in edges { if let Ok((b, i)) = self.edge(e) && !order.iter().any(|o| (o.0, o.1) == (b, i)) {
            let mut no = mark(&[&e.a, &e.b]) & 0x3fff_ffff;
            while order.iter().any(|o| o.2 == no) { no += 1; }
            order.push((b, i, no));
        } }
        let mut all: Vec<(Turned, u32, Metal)> = vec![];
        for (b, i, no) in &order {
            let known = self.metals.get(&self.bodies[*b].id).map(|m| m.t);
            let (rim, t) = self.rim(*b, *i, flip, known)?;
            let m = self.metal_of(*b, Some(t))?;
            all.push((how(self, rim, &m)?, *no, m));
        }
        let cut = self.eng.own(s.id, 0);
        self.know(cut, Knows::Slice { n: all[0].0.rim.e });
        let mut plans: BTreeMap<usize, (Vec<Prism>, Vec<(u32, Prism)>)> = BTreeMap::new();
        for i in 0..all.len() {
            let f = self.eng.own(s.id, all[i].1);
            let q = all[i].0;
            let (cuts, adds, mid) = self.one_side(s.id, &all, i, free, corner)?;
            self.know(f, Knows::Bent { foot: q.foot(), e: q.rim.e, along: q.along(), out: q.out(), r: q.r, t: q.t, mid });
            let p = plans.entry(q.rim.body).or_default();
            p.0.extend(cuts);
            p.1.extend(adds.into_iter().map(|a| (f, a)));
        }
        let mut change = vec![];
        for (b, (cuts, adds)) in plans {
            let id = self.bodies[b].id;
            let mut is = Made { body: self.bodies[b].body.clone(), key: self.bodies[b].key };
            for (how, list) in [(Blend::Cut, cuts.into_iter().map(|c| (cut, c)).collect::<Vec<_>>()), (Blend::Join, adds)] {
                if list.is_empty() { continue; }
                let tools = list.par_iter().map(|(f, p)| self.prism(*f, p)).collect::<Do<Vec<_>>>()?;
                let op = if how == Blend::Cut { BoolOp::Difference } else { BoolOp::Union };
                let key = tools.iter().fold(Mix::new("bend").text(if how == Blend::Cut { "cut" } else { "join" }).key(is.key), |m, t| m.key(t.key)).int(cut).done();
                let out = self.op(key, cut, |cx| Occt.boolean(cx, op, &[&is.body], &tools.iter().map(|t| &t.body).collect::<Vec<_>>()))?;
                let [one] = &out[..] else { return no(if out.is_empty() { say!("Nothing would be left of the sheet") } else { say!("The bend would cut the sheet in pieces") }) };
                if how == Blend::Join {
                    let size = |b: &Body| -> Do<f64> { Ok(b.mass()?.volume) };
                    let want = tools.iter().try_fold(size(&is.body)?, |a, t| Ok::<_, crate::fault::Stop>(a + size(&t.body)?))?;
                    if want - size(&one.body)? > 1e-4 * want.max(1.0) { return no(say!("A new side runs into metal that is already there. Leave a part of the edge free, make it lower, or bend it the other way")); }
                }
                is = one.clone();
                self.tools.entry(s.id).or_default().extend(tools.iter().map(|t| Tool { body: t.body.clone(), key: t.key, how: how.clone() }));
                self.did.met.push((how, vec![id]));
                self.did.prisms.extend(list.into_iter().map(|p| (id, p.1)));
            }
            let m = all.iter().find(|a| a.0.rim.body == b).map(|a| a.2.clone()).unwrap_or_default();
            self.metals.entry(id).or_insert(m);
            change.push((b, vec![is]));
        }
        self.settle(s.id, change, vec![])
    }

    /// What one side takes from the sheet and what it adds, and the middle of it along the edge.
    #[expect(clippy::type_complexity)]
    fn one_side(&self, id: u32, all: &[(Turned, u32, Metal)], i: usize, free: (f64, f64), corner: &Corner) -> Do<(Vec<Prism>, Vec<Prism>, f64)> {
        let (q, _, m) = &all[i];
        let (rim, t, d0) = (q.rim, q.t, q.d0.min(0.0));
        let border = self.border(rim.body, rim.face, rim.o, rim.e, rim.u)?;
        let margin = 0.1 * t.min(q.r);
        let narrow = || Fault::new(say!("The sheet is too narrow here for this bend"));
        let near = d0 - 1e-6;
        let half = border.around(0.5 * rim.len, near).ok_or_else(narrow)?;
        let (mut a, mut b) = (free.0.max(half.0), (rim.len - free.1).min(half.1));
        let slot = if m.relief == Relief::Tear { 0.0 } else { m.slot };
        let (mut cuts, mut ends, mut old) = (vec![], [End::Free, End::Free], vec![]);
        let plate = |shape: Shape| -> Do<Prism> { Ok(Prism { frame: Frame::new(rim.o, rim.n, rim.e).ok_or_else(narrow)?, shape, lo: -t - margin, hi: margin, how: Blend::Cut }) };
        for side in 0..2 {
            if [free.0, free.1][side] > 0.0 { continue; }
            let (sv, sign) = if side == 0 { (0.0, -1.0) } else { (rim.len, 1.0) };
            let v = rim.o + rim.e * sv;
            // another edge of this step that meets it here
            let new = all.iter().enumerate().filter(|(j, o)| *j != i && o.0.rim.body == rim.body).find_map(|(j, o)| {
                let k = o.0.rim;
                [(0.0, 1.0), (k.len, -1.0)].into_iter().find_map(|(at, way)| {
                    let w = k.o + k.e * at - v;
                    let up = w.dot(rim.n);
                    let same = k.n.dot(rim.n) > 0.0;
                    if (w - rim.n * up).norm() > 1e-5 || (up - if same { 0.0 } else { -t }).abs() > 1e-5 && (up - if same { 0.0 } else { t }).abs() > 1e-5 { return None; }
                    // only where the sheet is pointed here, not in a corner that goes in
                    if (k.e * way).dot(rim.u) > -1e-6 { return None; }
                    Some((j, same, k.u, o.0.d0.min(0.0)))
                })
            });
            let (ub, db) = match new {
                Some((j, same, u, d)) => { ends[side] = End::New { j, same }; (u, d) }
                None => match self.before(&rim, v, t)? {
                    Some(o) if o.u.dot(rim.e).abs() > 1e-6 => { ends[side] = End::Old(o); (o.u, 0.0) }
                    _ => {
                        let near = all.iter().enumerate().filter(|(j, o)| *j != i && o.0.rim.body == rim.body && q.leg > 0.0 && o.0.leg > 0.0).find_map(|(_, (o, ..))| {
                            let (x, y) = (q.foot(), o.foot());
                            if o.out().dot(q.out()) < 1.0 - 1e-6 || (x - y).dot(q.out()).abs() > t { return None; }
                            // only where the other one comes over
                            let k = o.along().dot(rim.e);
                            if k * -sign < 1e-3 { return None; }
                            let s = (y - x).dot(o.along()) / k;
                            let at = x + rim.e * s;
                            let far = 2.0 * (q.r + o.r + 2.0 * t) + m.gap;
                            let end = [0.0, o.rim.len].into_iter().map(|p| ((y + o.rim.e * p) - at).norm()).fold(f64::INFINITY, f64::min);
                            ((s - sv).abs() < far && end < far).then_some((at, o.along(), s))
                        });
                        if let Some((at, way, s)) = near { ends[side] = End::Beside { at, way }; let s = s - 0.5 * m.gap / (q.along() - way).normalized().map_or(-sign, |g| g.dot(rim.e)); if side == 0 { a = a.max(s); } else { b = b.min(s); } }
                        continue;
                    }
                },
            };
            let (be, bu) = (ub.dot(rim.e), ub.dot(rim.u));
            if be * sign < 1e-6 { ends[side] = End::Free; continue; }
            // where the two bends would meet
            let meet = |back: f64, own: f64| sv + (db - back - own * bu) / be;
            let none = d0 > -1e-9 && db > -1e-9;
            let w = if none { 0.0 } else { slot / 2.0 };
            let c = Point2::new(meet(0.0, d0), d0);
            let end = if m.relief == Relief::Square { meet(w, d0) } else { c.x - sign * w };
            if side == 0 { a = a.max(end); } else { b = b.min(end); }
            // what comes back over the sheet needs its corner: both stop where they would meet
            let deep = |th: f64, r: f64| if th > PI { (r + t) * -th.min(1.5 * PI).sin() } else { 0.0 };
            let (own, other) = match ends[side] { End::New { j, .. } => (deep(q.th, q.r), deep(all[j].0.th, all[j].0.r)), End::Old(o) => (0.0, deep(o.th, o.r)), _ => (0.0, 0.0) };
            if other > 0.0 { let end = meet(other + 0.5 * m.gap, d0 - own); if side == 0 { a = a.max(end); } else { b = b.min(end); } }
            let first = match ends[side] { End::New { j, .. } => i < j, _ => true };
            if w > 0.0 && first {
                cuts.push(plate(if m.relief == Relief::Square {
                    let x = Point2::new(meet(w, d0 - w), d0 - w);
                    let (p, z) = (Point2::new(meet(0.0, d0 - w), d0 - w) - x, Point2::new(meet(w, d0), d0) - x);
                    poly(&[x, x + p * 2.0, x + p * 2.0 + z * 2.0, x + z * 2.0])
                } else { Shape::circle(c, 2.0 * w) })?);
            }
            // a bend that was there goes through to the end of the sheet: it is opened, or both would be in one place
            if let End::Old(o) = ends[side] && !none { old.push((o, c, w)); }
        }
        if b - a < 0.5 * t { return Err(narrow().into()); }
        for (o, c, w) in old {
            // from where the new bend begins to beyond its end
            let p = rim.o + rim.e * c.x + rim.u * c.y;
            let way = if o.e.dot(rim.u) > 0.0 { 1.0 } else { -1.0 };
            let k = (p - o.c).dot(o.e) - way * w / o.e.dot(rim.u).abs().max(1e-6).min(1.0);
            let z = if way > 0.0 { o.span.1 + margin } else { o.span.0 - margin };
            if (z - k) * way <= 1e-9 { continue; }
            let up = if o.up { rim.n } else { -rim.n };
            let (Some(frame), lo, hi) = (Frame::new(o.c, o.u.cross(up), o.u), o.r - margin.min(0.5 * o.r), o.r + t + margin) else { continue };
            let flat = frame.z().dot(o.e);
            let at = |r: f64, w: f64| Point2::new(r * w.sin(), -r * w.cos());
            let (from, to) = if flat > 0.0 { (k.min(z), k.max(z)) } else { (-k.max(z), -k.min(z)) };
            let arc = |r: f64, p: f64, q: f64, left: bool| Piece::Arc { a: at(r, p), b: at(r, q), c: Point2::ZERO, r, left, full: false };
            let shape = Shape { outer: vec![(1, arc(hi, 0.0, o.th, true)), (2, Piece::Line { a: at(hi, o.th), b: at(lo, o.th) }), (3, arc(lo, o.th, 0.0, false)), (4, Piece::Line { a: at(lo, 0.0), b: at(hi, 0.0) })], holes: vec![] };
            cuts.push(Prism { frame, shape, lo: from, hi: to, how: Blend::Cut });
        }

        // what the bend takes from the sheet, and the relief where the sheet goes on beside it
        let m2 = Point2::new;
        let beside = |s: f64| if d0 < 0.0 { [d0 + 1e-4, 0.5 * d0, -1e-4].iter().any(|p| border.has(s, *p)) } else { border.has(s, -1e-4) };
        let width = if m.relief == Relief::Tear { 0.1f64.min(0.1 * t) } else { m.slot };
        // around the end of a slot from its left to its right side
        let bottom = |x: f64| -> Vec<Piece> { match m.relief {
            Relief::Round => vec![Piece::Arc { a: m2(x, d0), b: m2(x + width, d0), c: m2(x + 0.5 * width, d0), r: 0.5 * width, left: true, full: false }],
            Relief::Square => { let y = d0 - 0.5 * width; vec![Piece::Line { a: m2(x, d0), b: m2(x, y) }, Piece::Line { a: m2(x, y), b: m2(x + width, y) }, Piece::Line { a: m2(x + width, y), b: m2(x + width, d0) }] }
            Relief::Tear => vec![Piece::Line { a: m2(x, d0), b: m2(x + width, d0) }],
        } };
        let line = |a: Point2, b: Point2| Piece::Line { a, b };
        let need = [matches!(ends[0], End::Free) && beside(a - 1e-4), matches!(ends[1], End::Free) && beside(b + 1e-4)];
        let mut row: Vec<Piece> = vec![];
        let mut close = |l: Vec<Piece>| -> Do<()> { cuts.push(plate(Shape { outer: l.into_iter().filter(|p| p.start().dist(p.end()) > 1e-9).zip(1..).map(|(p, n)| (n, p)).collect(), holes: vec![] })?); Ok(()) };
        if d0 < 0.0 {
            let left = if need[0] { a - width } else if matches!(ends[0], End::Old(_)) { 0.0 } else { a.min(0.0) - margin };
            let right = if need[1] { b + width } else if matches!(ends[1], End::Old(_)) { rim.len } else { b.max(rim.len) + margin };
            row.push(line(m2(left, margin), m2(left, d0)));
            let mut x = left;
            if need[0] { row.extend(bottom(a - width)); x = a; }
            row.push(line(m2(x, d0), m2(if need[1] { b } else { right }, d0)));
            if need[1] { row.extend(bottom(b)); }
            row.push(line(m2(right, d0), m2(right, margin)));
            row.push(line(m2(right, margin), m2(left, margin)));
            close(row)?;
        } else if m.relief != Relief::Tear {
            for x in [need[0].then_some(a - width), need[1].then_some(b)].into_iter().flatten() {
                row = vec![line(m2(x, margin), m2(x, d0))];
                row.extend(bottom(x));
                row.extend([line(m2(x + width, d0), m2(x + width, margin)), line(m2(x + width, margin), m2(x, margin))]);
                close(std::mem::take(&mut row))?;
            }
        }

        // ---- the metal ----
        let (along, out, foot) = (q.along(), q.out(), q.foot());
        let mid = 0.5 * (a + b);
        let side = Frame::new(rim.o, rim.e, rim.u).ok_or_else(narrow)?;
        let strip = |moves: &[(u32, Go)]| Prism { frame: side, shape: ribbon(m2(q.d0, 0.0), Vec2::new(1.0, 0.0), moves, t, false).0, lo: a, hi: b, how: Blend::Join };
        let bend = (1, Go::Arc(q.th, q.r));
        if q.leg <= 0.0 { return Ok((cuts, vec![strip(&[bend])], mid)); }
        // the flat piece: as wide as its bend, and in a corner up to the other side
        let far = 4.0 * (rim.len + q.leg + q.r + t);
        let mut lims: Vec<(Vec2, f64)> = vec![];
        let (mut x, mut y) = (a, b);
        // both faces of the piece have to keep to one side of a plane: `g · p ≤ c` in space
        let keep = |lims: &mut Vec<(Vec2, f64)>, g: Vec3, c: f64| for d in [0.0, t] { lims.push((Vec2::new(g.dot(rim.e), g.dot(along)), c - g.dot(foot + out * d))); };
        for k in 0..2 {
            let mut widen = || if k == 0 { x = -far } else { y = rim.len + far };
            match ends[k] {
                End::New { j, same: true } => {
                    let o = &all[j].0;
                    let (on, op) = (o.out(), o.foot());
                    let flat = out.cross(on).norm() < 0.2 || q.th > 2.6 || o.th > 2.6 || o.leg <= 0.0;
                    if *corner == Corner::Mitre || flat {
                        // the plane in which both of them end: through the lines where their faces meet, or half way round
                        let v = rim.o + rim.e * if k == 0 { 0.0 } else { rim.len };
                        let dir = out.cross(on).normalized();
                        let joint = |h: f64| -> Option<Vec3> { let (p, r) = (foot + out * h, op + on * h); let (c, s) = (out.dot(on), out.cross(on).norm2()); let (x, y) = (p.dot(out), r.dot(on)); (s > 1e-6).then(|| (out * (x - y * c) + on * (y - x * c)) / s) };
                        let way = rim.e * if k == 0 { 1.0 } else { -1.0 };
                        let other = o.rim.e * if (o.rim.o - v).norm() < (o.rim.o + o.rim.e * o.rim.len - v).norm() { 1.0 } else { -1.0 };
                        let (g, p) = match (dir, joint(0.0), joint(t)) {
                            (Some(d), Some(p), Some(r)) if !flat && (r - p).norm() > 1e-9 => { let g = d.cross(r - p).normalized().unwrap_or(way); (if g.dot(way) > 0.0 { g } else { -g }, p) }
                            _ => ((way - other).normalized().unwrap_or(way), { let (d1, d2, c) = (q.d0.min(0.0), o.d0.min(0.0), rim.u.dot(o.rim.u)); v + (rim.u * (d1 - c * d2) + o.rim.u * (d2 - c * d1)) / (1.0 - c * c).max(1e-6) }),
                        };
                        widen();
                        keep(&mut lims, -g, -g.dot(p) - 0.5 * m.gap);
                    } else {
                        if *corner == Corner::Over { widen(); }
                        if i < j { keep(&mut lims, on, on.dot(op + on * t)); } else { keep(&mut lims, on, on.dot(op) - m.gap); }
                    }
                }
                End::Old(o) if o.up => {
                    let flat = o.th > 2.6 || q.th > 2.6;
                    match o.inner { Some((p, n)) if !flat => { if *corner != Corner::Open { widen(); } keep(&mut lims, -n, -n.dot(p) - m.gap); } _ => keep(&mut lims, o.u, o.u.dot(o.c) - m.gap) }
                }
                End::Beside { at, way } => if let Some(g) = (along - way).normalized() { keep(&mut lims, g, g.dot(at) - 0.5 * m.gap); },
                _ => {}
            }
        }
        let mut p = vec![m2(x, 0.0), m2(y, 0.0), m2(y, q.leg), m2(x, q.leg)];
        for (g, c) in &lims { p = clip(&p, *g, *c); }
        if p.len() < 3 { return Err(Fault::new(say!("Nothing is left of the side between the others beside it")).fix(say!("Use 10 mm"), Mend::Set(at(id, if q.th > 3.0 { "l" } else { "h" }), 10.0)).into()); }
        let plain = p.len() == 4 && [m2(a, 0.0), m2(b, 0.0), m2(b, q.leg), m2(a, q.leg)].iter().all(|c| p.iter().any(|v| v.dist(*c) < 1e-7));
        if plain { return Ok((cuts, vec![strip(&[bend, (2, Go::Line(q.leg))])], mid)); }
        let wall = Frame::new(foot, rim.e.cross(along), rim.e).ok_or_else(narrow)?;
        let inwards = wall.z().dot(out) < 0.0;
        Ok((cuts, vec![strip(&[bend]), Prism { frame: wall, shape: poly(&p), lo: if inwards { -t } else { 0.0 }, hi: if inwards { 0.0 } else { t }, how: Blend::Join }], mid))
    }

    // ---- along a line ----
    pub(super) fn fold(&mut self, s: &Step, q: &Fold) -> Do<()> {
        let flat = self.flat(q.of)?;
        let lines: Vec<(u32, Point2, Point2)> = flat.plan.lines.iter().filter(|l| q.lines.is_empty() || q.lines.contains(&l.0)).filter_map(|l| if let Piece::Line { a, b } = l.1 { Some((l.0, a, b)) } else { None }).collect();
        if lines.is_empty() { return no(say!("Draw a straight line across the sheet, where it should be bent")); }
        self.did.frame = Some(flat.frame);
        let w = self.num(&q.angle)?;
        if !(0.5..=179.0).contains(&w) { return Err(Fault::new(say!("The angle has to be between 0.5° and 179°")).fix(say!("Use 90°"), Mend::Set(at(s.id, "angle"), 90.0)).into()); }
        // what was bent takes the other lines along
        let mut carry: Vec<(Vec3, Vec3, Vec3)> = lines.iter().map(|l| { let up = |p: Point2| flat.frame.to_world(Vec3::new(p.x, p.y, 0.0)); (up(l.1), up(l.2), flat.frame.z()) }).collect();
        for i in 0..carry.len() {
            let t = self.fold_one(s, q, lines[i].0, carry[i], w.to_radians())?;
            for c in &mut carry[i + 1..] { let mid = (c.0 + c.1) * 0.5; if (mid - t.1).dot(t.2) > 0.0 { *c = (t.0.point(c.0), t.0.point(c.1), t.0.direction(c.2)); } }
        }
        Ok(())
    }
    /// Gives how the moved part went, a point of the line and the way to what moved.
    fn fold_one(&mut self, s: &Step, q: &Fold, line: u32, (p0, p1, z): (Vec3, Vec3, Vec3), th: f64) -> Do<(Transform, Vec3, Vec3)> {
        let e0 = (p1 - p0).normalized().ok_or_else(|| Fault::new(say!("The line it is bent along has no length")))?;
        let mid = (p0 + p1) * 0.5;
        // the sheet that it lies on
        let (mut hit, mut skin) = (None, false);
        for (b, body) in self.bodies.iter().enumerate() {
            for (f, l) in lies(&body.body)?.iter().enumerate() {
                let Sits::Plane { o, n } = l.sits else { continue };
                if n.cross(z).norm() > 1e-6 || (mid - o).dot(n).abs() > 1e-5 { continue; }
                if body.body.sheet { skin |= self.border(b, f, mid, e0, e0.cross(n))?.has(0.0, 1e-7); continue; }
                let known = self.metals.get(&body.id).map(|m| m.t);
                let Some(t) = Self::thick(lies(&body.body)?, f).filter(|t| known.is_none_or(|k| (k - t).abs() < 1e-5)) else { continue };
                let u = e0.cross(n);
                if self.border(b, f, mid, e0, u)?.has(0.0, 1e-7) { hit = Some((b, f, n, t)); }
            }
        }
        let Some((b, mut f, mut n, t)) = hit else { return no(if skin { crate::metal::SKIN } else { say!("The line does not lie on the sheet. Draw it on a flat face of the sheet") }) };
        let m = self.metal_of(b, Some(t))?;
        let r = match &q.r { Some(r) => self.bend_radius(s.id, r, t)?, None => m.r };
        let mut o = mid;
        if q.down {
            o = o - n * t;
            n = -n;
            f = lies(&self.bodies[b].body)?.iter().position(|l| matches!(l.sits, Sits::Plane { o: p, n: k } if k.dot(n) > 1.0 - 1e-9 && (p - o).dot(n).abs() < 1e-5)).unwrap_or(f);
        }
        let mut u = e0.cross(z);
        if q.flip { u = -u; }
        let e = u.cross(n).normalized().unwrap_or(e0);
        let ba = m.allowance(th, r);
        let (from, moves) = match &q.jog {
            None => (-0.5 * ba, vec![(1, Go::Arc(th, r))]),
            Some(h) => {
                let h = self.size(s.id, "jog", h, 5.0)?;
                let l = (h - (2.0 * r + t) * (1.0 - th.cos())) / th.sin();
                if l < 1e-3 {
                    let least = (((2.0 * r + t) * (1.0 - th.cos()) + 0.1 * t) * 2.0).ceil() / 2.0;
                    return Err(Fault::new(say!("A step of {} is too low for two bends of {} with R{}", mm(h), app_doc::sums::number(th.to_degrees().round()), app_doc::sums::number(r))).fix(say!("Use {}", mm(least)), Mend::Set(at(s.id, "jog"), least)).into());
                }
                (-0.5 * ba, vec![(1, Go::Arc(th, r)), (2, Go::Line(l)), (3, Go::Arc(-th, r + t))])
            }
        };
        let used: f64 = moves.iter().map(|g| match g.1 { Go::Line(l) => l, Go::Arc(..) => ba }).sum();
        let upto = from + used;
        let border = self.border(b, f, o, e, u)?;
        let eps = 1e-6;
        let (Some(x), Some(y)) = (border.around(0.0, from - eps), border.around(0.0, upto + eps)) else { return Err(Fault::new(say!("The bend does not fit between the line and the end of the sheet")).into()) };
        if (x.0 - y.0).abs() > 1e-4 || (x.1 - y.1).abs() > 1e-4 { return no(say!("The sides of the sheet have to be square to the line where it is bent. Cut them square there, or put the line elsewhere")); }
        let margin = 0.1 * t.min(r);
        let (cut, bent) = (self.eng.own(s.id, 0), self.eng.own(s.id, line));
        let plate = Frame::new(o, n, e).ok_or_else(|| Fault::new(say!("The line it is bent along has no length")))?;
        let at2 = Point2::new;
        let gone = Prism { frame: plate, shape: poly(&[at2(x.0 - margin, from), at2(x.1 + margin, from), at2(x.1 + margin, upto), at2(x.0 - margin, upto)]), lo: -t - margin, hi: margin, how: Blend::Cut };
        self.know(cut, Knows::Slice { n: u });
        let tool = self.prism(cut, &gone)?;
        let was = Made { body: self.bodies[b].body.clone(), key: self.bodies[b].key };
        let out = self.op(Mix::new("fold").key(was.key).key(tool.key).int(cut).done(), cut, |cx| Occt.boolean(cx, BoolOp::Difference, &[&was.body], &[&tool.body]))?;
        let lost = was.body.mass()?.volume - out.iter().map(|m| Ok(m.body.mass()?.volume)).sum::<Do<f64>>()?;
        if (lost - used * (x.1 - x.0) * t).abs() > 1e-5 * lost.max(1.0) { return no(say!("A hole or a cut lies in the bend. Bend first and cut it afterwards, or move it away")); }
        let holds = |p: f64| -> Do<Option<usize>> { let v = o + u * p - n * (0.5 * t); for (i, m) in out.iter().enumerate() { if Occt.contains(&m.body, v)? { return Ok(Some(i)); } } Ok(None) };
        let (Some(rest), Some(moving)) = (holds(from - 1e-3)?, holds(upto + 1e-3)?) else { return no(say!("The bend does not fit on the sheet")) };
        if rest == moving { return no(say!("Both sides of the line hang together elsewhere, so it cannot be bent. Cut the sheet free beside the line")); }
        // the strip from the side, and where the rest goes
        let side = Frame::new(o, e, u).ok_or_else(|| Fault::new(say!("The line it is bent along has no length")))?;
        let (shape, end, way) = ribbon(at2(from, 0.0), Vec2::new(1.0, 0.0), &moves, t, false);
        let strip = Prism { frame: side, shape: shape.clone(), lo: x.0, hi: x.1, how: Blend::Join };
        let (rows, caps) = Self::caps(std::slice::from_ref(&shape));
        self.know(bent, Knows::Pull { frame: side, lines: rows, caps, lo: x.0, hi: x.1 });
        let turn = Transform::rotation(o + u * upto, e, way.y.atan2(way.x)).unwrap_or(Transform::IDENTITY);
        let go = turn.then(&Transform::translation(u * (end.x - upto) + n * end.y));
        let map: Vec<(u32, u32)> = features(&out[moving].body).into_iter().map(|f| (f, self.eng.moved(s.id, f))).collect();
        for (a, c) in &map { if let Some(k) = self.knows.get(a).cloned() { self.know(*c, Knows::Copy { of: k, back: go.inverse() }); } }
        let moved = self.moved(&out[moving], &go, &map)?;
        let strip_made = self.prism(bent, &strip)?;
        let key = Mix::new("folded").key(out[rest].key).key(strip_made.key).key(moved.key).int(cut).done();
        let all = self.op(key, cut, |cx| Occt.boolean(cx, BoolOp::Union, &[&out[rest].body], &[&strip_made.body, &moved.body]))?;
        if all.len() != 1 { return no(say!("The bend does not hold together")); }
        let id = self.bodies[b].id;
        self.did.met.push((Blend::Join, vec![id]));
        self.metals.entry(id).or_insert(m);
        self.settle(s.id, vec![(b, all)], out.iter().enumerate().filter(|(i, _)| *i != rest && *i != moving).map(|m| m.1.clone()).collect())?;
        Ok((go, o, u))
    }
}
/// Out of a face at one of its edges, along the face.
pub(crate) fn outward(b: &Body, edge: usize, face: usize, n: Vec3) -> Vec3 {
    let p = trace(b, edge);
    let k = p.len() / 2;
    let d = if p.len() == 2 { p[1] - p[0] } else { p[k] - p[k - 1] };
    let turned = b.parts.edges[edge].sides.iter().find(|s| s.face == face).is_some_and(|s| s.reversed);
    (if turned { -d } else { d }).cross(n).normalized().unwrap_or(Vec3::X)
}

//! A drawing cast straight onto the part. Its lines come out as curves on the faces they meet; its shapes can also be let
//! into these faces or raised from them, and then their floor has the form of the face.
//!
//! A line is found exactly: a thin wall stands on it, and where that is cut out of the part, the border of the wall lies on the part.
//! A floor is the part itself, moved a little along the way everything is projected. What of the shape is left before it
//! is what has to go.
use ecad_say::say;
use super::{Fault, Knows, Made, Mend, Mix, Run, no};
use crate::fault::Do;
use crate::shape::Shape;
use crate::{Did, fine_for};
use app_doc::names::Face;
use app_doc::steps::{Blend, Print, Project};
use app_doc::Step;
use app_sketch::{Piece, Point2};
use app_stage::mesh::{Mesh, Ray};
use kern_math::{Frame, Transform, Vec3};
use kern_occt::show::{Lie, features, lies, trace};
use kern_occt::Occt;
use kern_script::kernel::{BoolOp, KResult};
use kern_script::Kernel;
use rayon::prelude::*;
use std::sync::Arc;

/// A line of a drawing where it lies on the part: places along it, only the two ends where it is straight.
pub type Trail = (u32, Vec<Vec3>);

/// How far before the drawing everything begins, so that a drawing on a face counts as being before it.
const BEFORE: f64 = 0.01;
/// How thick the wall on a line is.
const WALL: f64 = 1.0;
/// How deep a raised shape is let in, so that it grows together with what is below.
const ROOT: f64 = 0.05;

/// Where a straight way meets the part.
struct Hit { t: f64, body: usize, face: usize, /** It comes out of the material there. */ out: bool }

/// All bodies in triangles, for looking along a way. What it finds only says which one is first; every shape comes from the bodies themselves.
struct Sight { all: Vec<Arc<Mesh>> }
impl Sight {
    fn along(&self, o: Vec3, d: Vec3) -> Vec<Hit> {
        let mut v = vec![];
        for (body, m) in self.all.iter().enumerate() {
            let mut from = 0.0;
            for _ in 0..64 {
                let Some(h) = m.ray(Ray { o: o + d * from, d }, None) else { break };
                from += h.t;
                v.push(Hit { t: from, body, face: h.face as usize, out: h.normal.dot(d) > 0.0 });
                from += 1e-5;
            }
        }
        v.sort_by(|a, b| a.t.total_cmp(&b.t));
        v
    }
}

fn up(f: &Frame, p: Point2) -> Vec3 { f.to_world(Vec3::new(p.x, p.y, 0.0)) }
/// Places on a line that are not its ends.
fn inner(p: &Piece) -> impl Iterator<Item = Point2> + '_ { (0..5).map(|i| p.at((i as f64 + 0.5) / 5.0).0) }
/// Places in a shape, from its triangles.
fn spread(q: &Shape) -> Vec<Point2> {
    let ring = |r: &Vec<(u32, Piece)>| -> Vec<Point2> { r.iter().flat_map(|p| { let mut v = p.1.trace(0.0, 1.0); v.pop(); v }).collect() };
    let mut t: Vec<(f64, Point2)> = app_stage::fill::triangles(&ring(&q.outer), &q.holes.iter().map(ring).collect::<Vec<_>>()).into_iter().map(|[a, b, c]| ((b - a).cross(c - a).abs(), (a + b + c) / 3.0)).collect();
    t.sort_by(|a, b| b.0.total_cmp(&a.0));
    t.into_iter().take(24).map(|t| t.1).collect()
}
/// A thin shape with a line as one of its sides.
fn thin(p: &Piece, left: bool) -> Shape {
    let line = |a, b| Piece::Line { a, b };
    // beside a free curve one through places next to it, and not so far that it would fold
    let beside = |p: &Piece| {
        const N: usize = 48;
        let bend = (0..=4 * N).map(|i| p.bend(i as f64 / (4 * N) as f64) * if left { 1.0 } else { -1.0 }).fold(0.0, f64::max);
        let w = WALL.min(0.5 / bend.max(1e-9)) * if left { 1.0 } else { -1.0 };
        let l: Vec<Point2> = (0..if p.is_full() { N } else { N + 1 }).map(|i| { let (q, u) = p.at(i as f64 / N as f64); q + u.perp() * w }).collect();
        Piece::through(&l, p.is_full())
    };
    let outer = match *p {
        Piece::Free(ref f) if f.full => vec![p.clone()],
        Piece::Free(ref f) => { let q = beside(p).flip(); vec![p.clone(), line(f.b, q.start()), q.clone(), line(q.end(), f.a)] }
        Piece::Line { a, b } => { let n = (b - a).normalized().map_or(Point2::ZERO, |d| d.perp()) * if left { WALL } else { -WALL }; vec![p.clone(), line(b, b + n), line(b + n, a + n), line(a + n, a)] }
        Piece::Arc { full: true, .. } => vec![p.clone()],
        Piece::Arc { a, b, c, r, left: ccw, .. } => {
            let k = if left { (r + WALL) / r } else { (r - WALL.min(r / 2.0)) / r };
            let (x, y) = (c + (a - c) * k, c + (b - c) * k);
            vec![p.clone(), line(b, y), Piece::Arc { a: y, b: x, c, r: r * k, left: !ccw, full: false }, line(x, a)]
        }
    };
    let mut ring: Vec<(u32, Piece)> = outer.into_iter().zip(1..).map(|(p, n)| (n, p)).collect();
    // an outline has to run counter-clockwise
    if ring.len() > 1 && app_sketch::area(ring.iter().map(|p| &p.1)) < 0.0 { ring = ring.into_iter().rev().map(|(n, p)| (n, p.flip())).collect(); }
    // a full circle stands in a larger one the second time
    match *p {
        Piece::Free(ref f) if f.full => {
            let (q, inside) = (beside(p), (p.sweep() > 0.0) == left);
            let holds = |a: Piece, b: Vec<(u32, Piece)>| Shape { outer: vec![(2, a)], holes: vec![b] };
            if inside { Shape { outer: ring, holes: vec![] } } else { holds(q, ring) }
        }
        Piece::Arc { c, r, full: true, .. } if !left => Shape { outer: vec![(2, Piece::circle(c, r + WALL))], holes: vec![ring] }, _ => Shape { outer: ring, holes: vec![] } }
}

impl Run<'_> {
    pub(super) fn project(&mut self, s: &Step, e: &Project) -> Do<()> {
        let flat = self.flat(e.of)?;
        let (frame, plan) = (flat.frame, &flat.plan);
        if self.bodies.is_empty() { return no(say!("There is nothing solid to project onto yet")); }
        if plan.lines.is_empty() { return no(say!("Its sketch is empty")); }
        let lined = matches!(e.how, Print::Lines);
        let shapes = if lined && e.shapes.is_empty() { vec![] } else { self.shapes(s.id, plan, &e.shapes)? };
        let lines: Vec<(u32, Piece)> = if shapes.is_empty() { plan.lines.to_vec() } else { Self::caps(&shapes).0.to_vec() };
        let onto: Vec<Face> = self.faces(s.id, &e.onto)?.into_iter().flat_map(|(b, l)| l.into_iter().map(move |i| (b, i))).map(|(b, i)| self.bodies[b].faces[i]).collect();
        let sight = Sight { all: self.bodies.par_iter().map(|b| { let q = Self::bounds(&b.body)?; Ok(self.eng.seen(b, fine_for(q.size().norm()))?.mesh.clone()) }).collect::<Do<Vec<_>>>()? };
        let wanted = |h: &Hit| onto.is_empty() || onto.iter().any(|f| same(f, &self.bodies[h.body].faces[h.face]));
        // It goes to the side it is drawn on where the part is there too, else to the other one.
        let look: Vec<Point2> = if lined { lines.iter().flat_map(|l| inner(&l.1).collect::<Vec<_>>()).collect() } else { shapes.iter().flat_map(spread).collect() };
        let meets = |d: Vec3, least: f64| look.iter().any(|p| sight.along(up(&frame, *p) - d * BEFORE, d).iter().any(|h| h.t > least && wanted(h)));
        // The face it may be drawn on itself says nothing about that.
        let sign = if meets(frame.z(), 3.0 * BEFORE) != e.flip { 1.0 } else { -1.0 };
        let d = frame.z() * sign;
        let beside = || Fault::new(if onto.is_empty() { say!("The drawing meets nothing on this side") } else { say!("The drawing does not meet these faces on this side") }).fix(say!("Other way"), Mend::Flip(s.id));
        if !meets(d, 0.0) { return Err(if meets(-d, 0.0) { beside() } else { Fault::new(if onto.is_empty() { say!("The drawing lies beside the part") } else { say!("The drawing does not meet these faces") }) }.into()); }
        let far = self.far(&frame, d)?.max(1.0) + 1.0;
        if lined { return self.trails(s, &frame, &lines, &onto, &sight, sign, far); }

        let h = self.size(s.id, "h", &e.h, 0.5)?;
        let raise = matches!(e.how, Print::Out);
        // Seen from inside the part everything is the other way round.
        let first: Vec<Hit> = look.iter().filter_map(|p| sight.along(up(&frame, *p) - d * BEFORE, d).into_iter().find(wanted)).collect();
        let inside = 2 * first.iter().filter(|h| h.out).count() > first.len();
        let into = d * if inside { -1.0 } else { 1.0 };
        let start = if raise != inside { -h - 2.0 * BEFORE } else { -BEFORE };
        let span = (start * sign, (far + h + 1.0) * sign);
        let rods = self.pull(s, &frame, &shapes, span, 0.0, 0.0)?;
        let floor = self.sunk(s, into * if raise { -h } else { h })?;
        let root = if raise { self.sunk(s, into * ROOT.min(h / 2.0))? } else { Default::default() };
        let left = |run: &Self, rods: &[Made], by: &[Made], what: &str| -> Do<Vec<Made>> {
            let f = run.eng.own(s.id, 0);
            Ok(rods.par_iter().map(|r| {
                let q = Self::bounds(&r.body)?;
                let by: Vec<&Made> = by.iter().map(|b| Ok((Self::bounds(&b.body)?.inflate(1e-6).intersects(&q), b))).collect::<Do<Vec<_>>>()?.into_iter().filter(|b| b.0).map(|b| b.1).collect();
                if by.is_empty() { return Ok(vec![]); }
                run.op(by.iter().fold(Mix::new(what).key(r.key), |m, b| m.key(b.key)).int(f).done(), f, |cx| Occt.boolean(cx, BoolOp::Difference, &[&r.body], &by.iter().map(|b| &b.body).collect::<Vec<_>>()))
            }).collect::<Do<Vec<_>>>()?.into_iter().flatten().collect())
        };
        let all = left(self, &rods, &floor.0, "before a floor")?;
        // from inside the material whatever still holds on to the drawing is behind it
        let begins = |m: &Made| -> KResult<bool> { Ok(lies(&m.body)?.iter().flat_map(|l| &l.rim).any(|p| (*p - frame.origin()).dot(d) < start + 1e-5)) };
        let mine = |m: &Made, marks: &[(u32, (u32, u32))]| -> KResult<bool> { Ok((!inside || !begins(m)?) && (onto.is_empty() || lies(&m.body)?.iter().any(|l| marks.iter().any(|(f, was)| l.from.first() == Some(f) && self.knows.get(f).is_some_and(|k| onto.iter().any(|o| (o.step, o.copy) == *was && k.side(l).alike(o.side))))))) };
        let before = self.front(all, up(&frame, look[0]), d, |m| mine(m, &floor.1))?;
        let tools = if !raise { before } else {
            // everything between a floor just below the face and one above it
            let near = left(self, &rods, &root.0, "down to the root")?;
            let near = self.front(near, up(&frame, look[0]), d, |m| mine(m, &root.1))?;
            left(self, &near, &before, "up to the top")?
        };
        if tools.is_empty() { return Err(beside().into()); }
        self.did = Did { frame: Some(frame), shapes, ..Did::default() };
        self.blend(s, tools, if raise { &Blend::Join } else { &Blend::Cut })
    }

    /// All bodies moved by a little. Their faces belong to this step then, each called after the one it was. Gives also the
    /// marks of these faces, each with the step and the copy it comes from.
    fn sunk(&mut self, s: &Step, by: Vec3) -> Do<(Vec<Made>, Vec<(u32, (u32, u32))>)> {
        let t = Transform::translation(by);
        let (mut out, mut from) = (vec![], vec![]);
        for i in 0..self.bodies.len() {
            let of = Made { body: self.bodies[i].body.clone(), key: self.bodies[i].key };
            let map: Vec<(u32, u32)> = features(&of.body).into_iter().map(|f| {
                let (step, copy) = self.eng.name(f);
                // the same number whatever else the part has
                let n = crate::mark(&[&Face { step, side: app_doc::Side::Piece(0), copy, comp: 0, near: [0.0; 3] }]).max(1);
                (f, self.eng.own(s.id, n))
            }).collect();
            for (a, b) in &map { if let Some(k) = self.knows.get(a).cloned() { self.know(*b, Knows::Copy { of: k, back: t.inverse() }); } from.push((*b, self.eng.name(*a))); }
            out.push(self.moved(&of, &t, &map)?);
        }
        Ok((out, from))
    }

    /// Of several pieces those that nothing else stands before.
    fn front(&self, all: Vec<Made>, o: Vec3, d: Vec3, mine: impl Fn(&Made) -> KResult<bool>) -> Do<Vec<Made>> {
        let mut own = vec![];
        for m in all { if mine(&m)? { own.push(m); } }
        if own.len() < 2 { return Ok(own); }
        let shown = own.par_iter().map(|m| { let q = Self::bounds(&m.body)?; let s = self.eng.shape(&m.body, m.key, fine_for(q.size().norm()))?; Ok((s.mesh.clone(), (q.min - o).norm() + q.size().norm() + 1.0)) }).collect::<Do<Vec<_>>>()?;
        let far = shown.iter().map(|s| s.1).fold(0.0, f64::max);
        let sight = Sight { all: shown.iter().map(|s| s.0.clone()).collect() };
        let keep: Vec<bool> = shown.iter().enumerate().map(|(i, (m, _))| {
            // as the eye sees them: large triangles that face it count most
            let mut t: Vec<(f64, Vec3)> = m.tri.iter().map(|t| { let [a, b, c] = t.map(|k| m.at(k)); ((b - a).cross(c - a).dot(d).abs(), (a + b + c) / 3.0) }).collect();
            t.sort_by(|a, b| b.0.total_cmp(&a.0));
            let (mut yes, mut sum) = (0.0, 0.0);
            for (w, p) in t.into_iter().take(40) { sum += w; if sight.along(p - d * far, d).first().is_some_and(|h| h.body == i) { yes += w; } }
            yes > 0.5 * sum
        }).collect();
        Ok(own.into_iter().zip(keep).filter(|k| k.1).map(|k| k.0).collect())
    }

    #[allow(clippy::too_many_arguments)]
    fn trails(&mut self, s: &Step, frame: &Frame, lines: &[(u32, Piece)], onto: &[Face], sight: &Sight, sign: f64, far: f64) -> Do<()> {
        let f = self.eng.own(s.id, 0);
        let d = frame.z() * sign;
        let base = frame.with_origin(frame.origin() - d * BEFORE);
        let boxes = self.bodies.iter().map(|b| Self::bounds(&b.body)).collect::<Do<Vec<_>>>()?;
        let wanted = |b: usize, i: usize| onto.is_empty() || onto.iter().any(|q| same(q, &self.bodies[b].faces[i]));
        // the face of the part that a piece of a cut is on
        let called = |l: &Lie| { let f = l.from.first().copied().unwrap_or(0); let (step, copy) = self.eng.name(f); Face { step, copy, comp: 0, side: self.knows.get(&f).map_or(app_doc::Side::Piece(0), |k| k.side(l)), near: [0.0; 3] } };
        let found = lines.par_iter().map(|(n, p)| -> Do<Vec<Trail>> {
            // where the wall only touches the part on one side, it meets it on the other
            for left in [true, false] {
                let q = thin(p, left);
                let wall = self.one(q.mix(Mix::new("wall").frame(&base).vec(d).num(far).int(f)).done(), f, |cx| Occt.extrude(cx, &q.profile(base), d * far))?;
                let near = Self::bounds(&wall.body)?.inflate(1e-6);
                let mut row: Vec<Vec<Vec3>> = vec![];
                for (b, _) in boxes.iter().enumerate().filter(|b| b.1.intersects(&near)) {
                    let key = Mix::new("on a wall").key(wall.key).key(self.bodies[b].key).int(f).done();
                    for m in self.op(key, f, |cx| Occt.boolean(cx, BoolOp::Intersection, &[&wall.body], &[&self.bodies[b].body]))? {
                        let l = lies(&m.body)?;
                        let on = |q: Vec3| { let q = frame.to_local(q); p.distance(Point2::new(q.x, q.y)) < 1e-3 };
                        let wall: Vec<bool> = l.iter().map(|l| !l.rim.is_empty() && l.rim.iter().all(|q| on(*q))).collect();
                        // a face of the part may have no border but the curve itself, so the mark counts first
                        let ours: Vec<bool> = wall.iter().zip(l).map(|(w, l)| *w && l.from.first() == Some(&f)).collect();
                        let wall = if ours.contains(&true) { ours } else { wall };
                        for (i, g) in m.body.edges()?.iter().enumerate() {
                            let [x, y] = g.faces;
                            if wall[x] == wall[y] { continue; }
                            let other = &l[if wall[x] { y } else { x }];
                            if other.from.first() == Some(&f) || !onto.is_empty() && !onto.iter().any(|q| same(q, &called(other))) { continue; }
                            let pts = trace(&m.body, i);
                            let place = |q: &Vec3| { let q = frame.to_local(*q); Point2::new(q.x, q.y) };
                            // what stands upright leaves no line
                            if pts.iter().all(|q| place(q).dist(place(&pts[0])) < 1e-6) { continue; }
                            row.extend(self.seen(pts, &base, d, sight, &wanted));
                        }
                    }
                }
                if !row.is_empty() { return Ok(joined(row).into_iter().map(|r| (*n, r)).collect()); }
            }
            Ok(vec![])
        }).collect::<Do<Vec<_>>>()?;
        let miss = found.iter().filter(|l| l.is_empty()).count();
        if miss == found.len() { return no(say!("Its lines do not meet the part anywhere")); }
        if miss > 0 { self.remark(Fault::new(say!("One line lies beside the part|{miss} lines lie beside the part"))); }
        let l: Vec<Trail> = found.into_iter().flatten().collect();
        self.did = Did { frame: Some(*frame), ..Did::default() };
        self.trails.insert(s.id, Arc::new(l));
        Ok(())
    }

    /// The parts of a curve that nothing stands before.
    fn seen(&self, pts: Vec<Vec3>, base: &Frame, d: Vec3, sight: &Sight, wanted: &dyn Fn(usize, usize) -> bool) -> Vec<Vec<Vec3>> {
        let n = pts.len() - 1;
        let at = |u: f64| { let i = (u.floor() as usize).min(n - 1); pts[i] + (pts[i + 1] - pts[i]) * (u - i as f64) };
        let free = |u: f64| {
            let m = at(u);
            let high = (m - base.origin()).dot(d);
            let l: Vec<Hit> = sight.along(m - d * high, d).into_iter().filter(|h| wanted(h.body, h.face)).collect();
            // the nearest one is the face it lies on: it has to be the first
            (0..l.len()).min_by(|a, b| (l[*a].t - high).abs().total_cmp(&(l[*b].t - high).abs())).is_none_or(|i| i == 0)
        };
        // a straight line has only its ends, and something may stand before the middle of it
        let k = (48 / n).max(1);
        let look: Vec<(f64, bool)> = (0..n * k).map(|i| (i as f64 + 0.5) / k as f64).map(|u| (u, free(u))).collect();
        let mut marks: Vec<f64> = vec![0.0];
        for w in look.windows(2).filter(|w| w[0].1 != w[1].1) {
            let (mut a, mut b) = (w[0].0, w[1].0);
            for _ in 0..40 { let m = (a + b) / 2.0; if free(m) == w[0].1 { a = m } else { b = m } }
            marks.push((a + b) / 2.0);
        }
        marks.push(n as f64);
        let mut out = vec![];
        let mut on = look[0].1;
        for w in marks.windows(2) {
            if on && w[1] - w[0] > 1e-6 { out.push(std::iter::once(at(w[0])).chain((0..=n).filter(|i| *i as f64 > w[0] + 1e-9 && (*i as f64) < w[1] - 1e-9).map(|i| pts[i])).chain([at(w[1])]).collect()); }
            on = !on;
        }
        out
    }
}

fn same(a: &Face, b: &Face) -> bool { a.step == b.step && a.copy == b.copy && a.side.alike(b.side) }

/// A line for the eye through exact places: with places between them, so that it does not sink into a round face. Corners stay.
pub fn smooth(p: &[Vec3]) -> Vec<Vec3> {
    const MORE: usize = 6;
    let n = p.len();
    if n < 3 { return p.to_vec(); }
    let round = p[0].dist(p[n - 1]) < 1e-5;
    let next = |i: usize| if i + 1 < n { Some(p[i + 1]) } else if round { Some(p[1]) } else { None };
    let last = |i: usize| if i > 0 { Some(p[i - 1]) } else if round { Some(p[n - 2]) } else { None };
    // the way it goes at a place, from the circle or bow through it and its two neighbours; none at an end or a corner
    let way = |i: usize| {
        let (a, b) = (p[i] - last(i)?, next(i)? - p[i]);
        let (h, k) = (a.norm(), b.norm());
        (h > 1e-9 && k > 1e-9 && a.dot(b) > 0.8 * h * k).then(|| (a * (k / h) + b * (h / k)) * (1.0 / (h + k)))
    };
    let mut out = vec![p[0]];
    for i in 0..n - 1 {
        let (w, h) = (p[i + 1] - p[i], p[i + 1].dist(p[i]));
        if h > 1e-9 {
            let d = w * (1.0 / h);
            let (u, v) = match (way(i), way(i + 1)) { (Some(u), Some(v)) => (u, v), (Some(u), None) => (u, d * 2.0 - u), (None, Some(v)) => (d * 2.0 - v, v), _ => (d, d) };
            out.extend((1..MORE).map(|k| k as f64 / MORE as f64).map(|t| p[i] + w * (t * t * (3.0 - 2.0 * t)) + u * (h * t * (1.0 - t) * (1.0 - t)) - v * (h * t * t * (1.0 - t))));
        }
        out.push(p[i + 1]);
    }
    out
}

/// Curves that go on into each other become one.
fn joined(mut l: Vec<Vec<Vec3>>) -> Vec<Vec<Vec3>> {
    let mut out: Vec<Vec<Vec3>> = vec![];
    while let Some(mut r) = l.pop() {
        while let Some((i, back, turn)) = l.iter().enumerate().find_map(|(i, q)| {
            let (a, b, x, y) = (r[0], r[r.len() - 1], q[0], q[q.len() - 1]);
            let near = |p: Vec3, q: Vec3| p.dist(q) < 1e-5;
            if near(b, x) { Some((i, true, false)) } else if near(b, y) { Some((i, true, true)) } else if near(a, y) { Some((i, false, false)) } else if near(a, x) { Some((i, false, true)) } else { None }
        }) {
            let mut q = l.swap_remove(i);
            if turn { q.reverse(); }
            let (mut a, b) = if back { (r, q) } else { (q, r) };
            a.extend(b.into_iter().skip(1));
            r = a;
        }
        out.push(r);
    }
    out
}

//! Furniture and boxes: the boards are laid out in `app_wood`, and made solid here.
use super::{Fault, Made, Mend, Run, at, number};
use crate::fault::{Do, no};
use crate::metal::{Bit, area, points, within};
use crate::shape::Shape;
use crate::store::Mix;
use app_doc::Step;
use app_doc::names::Body as Name;
use app_doc::steps::{Num, On};
use app_doc::wood::{Banding, Bind, Bond, Cabinet, Chest, Doors, Floor, Joinery, Lid, Rear};
use app_sketch::{Piece, Point2};
use app_wood::{Board, How, Meet, Op, Plan, Stuff, Tool};
use ecad_say::{Said, say, word};
use kern_math::{Frame, Transform, Vec3};
use kern_occt::show::{Sits, lies};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, Ctx, KResult, KernelError};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::sync::Arc;

/// From here on the numbers of what is cut into a board, one for each board.
const CUT: u32 = 1 << 20;

fn way(b: &Bind) -> app_wood::Bind { match b { Bind::Dowel => app_wood::Bind::Dowel, Bind::Screw => app_wood::Bind::Screw, Bind::Finger => app_wood::Bind::Finger, Bind::Groove => app_wood::Bind::Groove, Bind::Dovetail => app_wood::Bind::Dovetail, Bind::Glue => app_wood::Bind::Glue } }

/// A board that was moved, turned or mirrored.
pub(crate) fn moved(b: &Board, t: &Transform) -> Option<Board> {
    let k = t.scale();
    let (x, y, z) = (t.direction(b.frame.x()), t.direction(b.frame.y()), t.direction(b.frame.z()));
    let o = t.point(b.frame.origin());
    // a mirror turns it over, so its other side counts as the upper one
    let over = x.cross(y).dot(z) < 0.0;
    let (o, z) = if over { (o + z * (b.t * k), -z) } else { (o, z) };
    let marks = b.marks.iter().map(|(p, w)| (Vec3::new(p.x, p.y, if over { b.t - p.z } else { p.z }) * k, *w)).collect();
    Some(Board { frame: Frame::new(o, z, x)?, l: b.l * k, w: b.w * k, t: b.t * k, marks, ..b.clone() })
}

fn rect(l: f64, w: f64) -> Shape {
    let c = [(0.0, 0.0), (l, 0.0), (l, w), (0.0, w)].map(|p| Point2::new(p.0, p.1));
    Shape { outer: (0..4).map(|i| (number(i) + 1, Piece::Line { a: c[i], b: c[(i + 1) % 4] })).collect(), holes: vec![] }
}
fn solid(cx: &Ctx, t: &Tool) -> KResult<Vec<Body>> {
    Ok(match t {
        Tool::Prism { frame, at, h } => {
            let n = at.len();
            let q = Shape { outer: (0..n).map(|i| (number(i) + 1, Piece::Line { a: at[i], b: at[(i + 1) % n] })).collect(), holes: vec![] };
            vec![Occt.extrude(cx, &q.profile(*frame), frame.z() * *h)?]
        }
        Tool::Drill { at, dir, d, deep, sink, .. } => {
            let bad = || KernelError::failed(word!("a hole has no direction"));
            // it begins a little before the face
            let f = Frame::from_z(*at - *dir, *dir).ok_or_else(bad)?;
            let mut l = vec![Occt.cylinder(cx, &f, d / 2.0, deep + 1.0 + if sink.is_some() { 1.0 } else { 0.0 })?];
            if let Some(s) = sink { l.push(Occt.cone(cx, &f, s / 2.0 + 1.0, d / 2.0, s / 2.0 + 1.0 - d / 2.0)?); }
            l
        }
    })
}
fn mix(m: Mix, o: &Op) -> Mix {
    let m = m.int(u32::from(o.add));
    match &o.tool {
        Tool::Prism { frame, at, h } => m.frame(frame).nums(at.iter().flat_map(|p| [p.x, p.y])).num(*h),
        Tool::Drill { at, dir, d, deep, sink, .. } => m.vec(*at).vec(*dir).num(*d).num(*deep).num(sink.unwrap_or(0.0)),
    }
}

impl Run<'_> {
    fn bond(&self, b: &Bond) -> Do<How> {
        let some = |n: &Option<Num>| n.as_ref().map_or(Ok(0.0), |n| self.num(n));
        let q = How { bind: way(&b.how), play: self.num(&b.play)?, mill: self.num(&b.mill)?, d: some(&b.d)?, long: some(&b.long)?, end: some(&b.end)?, step: some(&b.step)?, wide: some(&b.wide)?, deep: some(&b.deep)?, stop: self.num(&b.stop)? };
        if [q.play, q.mill, q.d, q.long, q.end, q.step, q.wide, q.deep, q.stop].iter().any(|v| *v < 0.0) { return no(say!("A number of the joint is less than nothing")); }
        if q.play > 2.0 { return no(say!("With so much play nothing holds. Usual are 0.1 to 0.3 mm")); }
        Ok(q)
    }
    fn many(&self, s: u32, k: &'static str, n: &Num, least: u32, most: u32) -> Do<usize> {
        let v = self.num(n)?.round();
        if v < f64::from(least) { return Err(Fault::new(say!("This has to be {least} or more")).fix(say!("Use {least}"), Mend::Set(at(s, k), f64::from(least))).into()); }
        if v > f64::from(most) { return Err(Fault::new(say!("{most} is the most here")).fix(say!("Use {most}"), Mend::Set(at(s, k), f64::from(most))).into()); }
        Ok(v as usize)
    }
    /// Where a piece of furniture stands: its left end, its front and its floor.
    fn footing(&self, on: &On, x: &Num, y: &Num) -> Do<Frame> { let f = self.frame(on)?; let (x, y) = (self.num(x)?, self.num(y)?); Ok(f.with_origin(f.to_world(Vec3::new(x, y, 0.0)))) }

    pub(super) fn cabinet(&mut self, s: &Step, c: &Cabinet) -> Do<()> {
        let w = self.size(s.id, "w", &c.w, 800.0)?;
        let doors = match c.doors { Doors::None => app_wood::Doors::None, Doors::One => app_wood::Doors::One, Doors::Two => app_wood::Doors::Two, Doors::Auto => if w > 600.0 { app_wood::Doors::Two } else { app_wood::Doors::One } };
        let ask = app_wood::Ask {
            w, d: self.size(s.id, "l", &c.l, 400.0)?, h: self.size(s.id, "h", &c.h, 900.0)?, t: self.size(s.id, "t", &c.t, 18.0)?, thin: self.size(s.id, "thin", &c.thin, 8.0)?, side: self.size(s.id, "side", &c.side, 12.0)?,
            how: self.bond(&c.bond)?, rear: match c.rear { Rear::None => app_wood::Rear::None, Rear::Groove => app_wood::Rear::Groove, Rear::On => app_wood::Rear::On },
            plinth: self.num(&c.base)?.max(0.0), cols: self.many(s.id, "cols", &c.cols, 1, 12)?, shelves: self.many(s.id, "shelves", &c.shelves, 0, 40)?, loose: !c.fixed, rows: c.rows, doors,
            drawers: self.many(s.id, "drawers", &c.drawers, 0, 12)?, front: self.size(s.id, "front", &c.front, 160.0)?, handle: self.num(&c.grip)?.max(0.0), band: self.num(&c.band)?.max(0.0), stiff: app_doc::materials::material(&c.stuff).stiffness,
        };
        let plan = app_wood::cabinet(&ask).map_err(Fault::new)?;
        let f = self.footing(&c.on, &c.x, &c.y)?;
        self.furniture(s, &f, plan)
    }
    pub(super) fn chest(&mut self, s: &Step, c: &Chest) -> Do<()> {
        let ask = app_wood::Chest {
            w: self.size(s.id, "w", &c.w, 300.0)?, d: self.size(s.id, "l", &c.l, 200.0)?, h: self.size(s.id, "h", &c.h, 120.0)?, inside: c.inside, t: self.size(s.id, "t", &c.t, 6.0)?, thin: self.size(s.id, "thin", &c.thin, 6.0)?, how: self.bond(&c.bond)?,
            floor: match c.floor { Floor::None => app_wood::Floor::None, Floor::Same => app_wood::Floor::Same, Floor::Groove => app_wood::Floor::Groove }, lid: match c.lid { Lid::None => app_wood::Lid::None, Lid::Shut => app_wood::Lid::Shut, Lid::Loose => app_wood::Lid::Loose },
            cells: [self.many(s.id, "nx", &c.nx, 1, 40)?, self.many(s.id, "ny", &c.ny, 1, 40)?],
        };
        let plan = app_wood::chest(&ask).map_err(Fault::new)?;
        let f = self.footing(&c.on, &c.x, &c.y)?;
        self.furniture(s, &f, plan)
    }

    /// Makes a plan solid. It is laid out in the corner of the world and brought to its place.
    fn furniture(&mut self, s: &Step, f: &Frame, mut plan: Plan) -> Do<()> {
        let put = |q: &Frame| Frame::new(f.to_world(q.origin()), f.dir_to_world(q.z()), f.dir_to_world(q.x())).unwrap_or(*q);
        for b in &mut plan.boards { b.frame = put(&b.frame); }
        for o in &mut plan.ops { match &mut o.tool { Tool::Prism { frame, .. } => *frame = put(frame), Tool::Drill { at, dir, .. } => { *at = f.to_world(*at); *dir = f.dir_to_world(*dir); } } }
        for n in &plan.notes { self.remark(Fault::new(n.clone())); }
        let mut base = vec![];
        for (i, b) in plan.boards.iter().enumerate() { base.push(self.bar(s, number(i), b.frame, &rect(b.l, b.w), 0.0, b.t)?); }
        let made = self.cut_boards(s, &base.iter().enumerate().map(|(i, m)| (number(i), m)).collect::<Vec<_>>(), &plan.ops)?;
        for o in &plan.ops { plan.boards[o.board].mark(o); }
        for (i, (m, mut b)) in made.into_iter().zip(plan.boards).enumerate() {
            b.of = (s.id, number(i));
            let q = self.solid(Name { step: s.id, piece: number(i) }, m)?;
            self.boards.insert(q.id, Arc::new(b));
            self.bodies.push(q);
        }
        self.fits.insert(s.id, ((s.id, 0), plan.fits));
        Ok(())
    }

    /// What is added to each of these boards, and then what is taken away.
    fn cut_boards(&mut self, s: &Step, all: &[(u32, &Made)], ops: &[Op]) -> Do<Vec<Made>> {
        let out = all.par_iter().enumerate().map(|(i, (n, was))| {
            let mine: Vec<&Op> = ops.iter().filter(|o| o.board == i).collect();
            if mine.is_empty() { return Ok(((*was).clone(), None)); }
            let f = self.eng.own(s.id, CUT + n);
            let key = mine.iter().fold(Mix::new("joinery").key(was.key).int(f), |m, o| mix(m, o)).done();
            let m = self.one(key, f, |cx| {
                let tools = |add: bool| -> KResult<Vec<Body>> { Ok(mine.iter().filter(|o| o.add == add).map(|o| solid(cx, &o.tool)).collect::<KResult<Vec<_>>>()?.concat()) };
                let (adds, cuts) = (tools(true)?, tools(false)?);
                let whole = |mut l: Vec<Body>| -> KResult<Body> { if l.len() == 1 { Ok(l.remove(0)) } else { Err(KernelError::failed(if l.is_empty() { word!("nothing is left of a board") } else { word!("a board falls apart into pieces") })) } };
                let b = if adds.is_empty() { was.body.clone() } else { let t: Vec<&Body> = adds.iter().collect(); whole(Occt.boolean(cx, BoolOp::Union, &[&was.body], &t)?)? };
                if cuts.is_empty() { return Ok(b); }
                whole(Occt.boolean(cx, BoolOp::Difference, &[&b], &cuts.iter().collect::<Vec<_>>())?)
            })?;
            Ok((m, Some(f)))
        }).collect::<Do<Vec<_>>>()?;
        for (m, f) in &out { if let Some(f) = f { self.know_pieces(*f, std::slice::from_ref(m))?; } }
        Ok(out.into_iter().map(|o| o.0).collect())
    }

    /// A body seen as a board: what is known of it, or else what its shape says.
    fn as_board(&self, i: usize) -> Do<Board> {
        let s = &self.bodies[i];
        if let Some(b) = self.boards.get(&s.id) { return Ok((**b).clone()); }
        let id = s.id;
        let name = self.part.bodies.get(&s.id).map(|l| l.name.clone()).filter(|n| !n.is_empty()).map(Said::name).unwrap_or_else(|| say!("Board {}", i + 1));
        board_of(&s.body, name).map(|b| Board { of: (id.step, id.piece), ..b }).ok_or_else(|| Fault::new(say!("One of these is not a flat board of even thickness")).at(s.body.bounds().map_or(Vec3::ZERO, |b| (b.min + b.max) * 0.5)).into())
    }

    pub(super) fn joinery(&mut self, s: &Step, q: &Joinery) -> Do<()> {
        if q.bodies.len() < 2 { return no(say!("Pick two or more boards that touch each other")); }
        let which = self.named(&q.bodies)?;
        let how = self.bond(&q.bond)?;
        let boards = which.iter().map(|i| self.as_board(*i)).collect::<Do<Vec<_>>>()?;
        let bodies: Vec<&Body> = which.iter().map(|i| &self.bodies[*i].body).collect();
        let mut all = vec![];
        for a in 0..which.len() { for b in 0..which.len() { if a != b { all.extend(touching(&boards, &bodies, a, b)?); } } }
        // two that stand in each other don't meet anywhere
        for a in 0..which.len() { for b in a + 1..which.len() {
            if all.iter().any(|m| (m.a, m.b) == (a, b) || (m.a, m.b) == (b, a)) { continue; }
            if deep_in(&boards[a], &boards[b]) { self.remark(Fault::new(say!("{} and {} stand in each other. Make one of them shorter, so that it ends at the other", boards[a].name, boards[b].name)).at((boards[a].middle() + boards[b].middle()) * 0.5)); }
        } }
        if all.is_empty() { return no(say!("None of these boards ends at the face of another one. Move them until they touch")); }
        let odd = |m: &Meet| q.odd.iter().find(|o| (o.a, o.b) == (q.bodies[m.a], q.bodies[m.b])).map_or(how.bind, |o| way(&o.how));
        let mut plan = Plan::default();
        for m in &all {
            let p = app_wood::join(m, &How { bind: odd(m), ..how }, &app_wood::Other::of(m, &all), &plan.ops);
            plan.ops.extend(p.ops);
            for f in p.fits { match plan.fits.iter_mut().find(|g| g.name == f.name) { Some(g) => g.n += f.n, None => plan.fits.push(f) } }
            for n in p.notes { if !plan.notes.contains(&n) { self.remark(Fault::new(n.clone()).at(m.p(m.len / 2.0, m.ta / 2.0, 0.0))); plan.notes.push(n); } }
        }
        let was: Vec<Made> = which.iter().map(|i| Made { body: self.bodies[*i].body.clone(), key: self.bodies[*i].key }).collect();
        let made = self.cut_boards(s, &was.iter().enumerate().map(|(i, m)| (number(i), m)).collect::<Vec<_>>(), &plan.ops)?;
        self.did.meets = all.iter().map(|m| (q.bodies[m.a], q.bodies[m.b], m.p(m.len / 2.0, m.ta / 2.0, 0.0), odd(m))).collect();
        for (k, (i, mut b)) in which.iter().zip(boards).enumerate() { for o in plan.ops.iter().filter(|o| o.board == k) { b.mark(o); } self.boards.insert(self.bodies[*i].id, Arc::new(b)); }
        self.fits.insert(s.id, ((q.bodies[0].step, q.bodies[0].piece), plan.fits));
        self.settle(s.id, which.into_iter().zip(made.into_iter().map(|m| vec![m])).collect(), vec![])
    }

    pub(super) fn banding(&mut self, s: &Step, q: &Banding) -> Do<()> {
        if q.faces.is_empty() { return no(say!("Click the edges of boards that get a band")); }
        let t = self.size(s.id, "t", &q.t, 1.0)?;
        let mut lost = vec![];
        for (n, f) in q.faces.iter().enumerate() {
            let Ok((b, i)) = self.face(f) else { lost.push(n); continue };
            let mut board = self.as_board(b)?;
            let Sits::Plane { n: out, .. } = lies(&self.bodies[b].body)?[i].sits else { return no(say!("A band goes onto a straight edge")) };
            let Some(e) = board.edge(out) else { return no(say!("This is no edge. Click the narrow side of a board")) };
            if t > board.l.min(board.w) / 4.0 { return Err(Fault::new(say!("The band is too thick for this board")).fix(say!("Use 1 mm"), Mend::Set(at(s.id, "t"), 1.0)).into()); }
            board.band[e] = t;
            self.boards.insert(self.bodies[b].id, Arc::new(board));
        }
        if lost.len() == q.faces.len() { return Err(Fault::new(say!("The edges it was on are gone")).fix(say!("Delete this step"), Mend::Delete(s.id)).into()); }
        if !lost.is_empty() { self.remark(Fault::new(if lost.len() == 1 { say!("One of its edges is gone") } else { say!("{} of its edges are gone", lost.len()) }).fix(if lost.len() == 1 { say!("Forget it") } else { say!("Forget them") }, Mend::Drop(s.id, lost))); }
        Ok(())
    }
}

/// Whether two blocks share room.
fn deep_in(a: &Board, b: &Board) -> bool {
    let axes = [a.frame.x(), a.frame.y(), a.frame.z(), b.frame.x(), b.frame.y(), b.frame.z()];
    axes.iter().all(|d| { let ((a0, a1), (b0, b1)) = (a.span(*d), b.span(*d)); a1.min(b1) - a0.max(b0) > 0.1 })
}

/// A flat body as a board: its grain goes along its longest straight side.
pub(crate) fn board_of(b: &Body, name: Said) -> Option<Board> {
    if b.sheet { return None; }
    let (all, info) = (lies(b).ok()?, b.faces().ok()?);
    // the way in which its largest faces look
    let mut ways: Vec<(Vec3, f64)> = vec![];
    for (l, f) in all.iter().zip(info) { if let Sits::Plane { n, .. } = l.sits { match ways.iter_mut().find(|w| w.0.cross(n).norm() < 1e-7) { Some(w) => w.1 += f.area, None => ways.push((n, f.area)) } } }
    let (n, _) = ways.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let levels = all.iter().filter_map(|l| if let Sits::Plane { o, n: m } = l.sits && m.cross(n).norm() < 1e-7 { Some((o.dot(n), m.dot(n) > 0.0)) } else { None }).collect::<Vec<_>>();
    let lo = levels.iter().filter(|l| !l.1).map(|l| l.0).fold(f64::INFINITY, f64::min);
    let hi = levels.iter().filter(|l| l.1).map(|l| l.0).fold(f64::NEG_INFINITY, f64::max);
    let t = hi - lo;
    if !(t > 0.1 && t < 200.0) { return None; }
    let ring = crate::metal::border(b, &crate::place::flat(n * hi, n))?;
    let f = crate::place::flat(n * hi, n);
    let rim: Vec<Point2> = ring.iter().flat_map(|r| points(r, 0.01)).collect();
    let long = ring.iter().flatten().filter_map(|b| if let Bit::One(Piece::Line { a, b }) = b { Some(*b - *a) } else { None }).fold(Point2::new(1e-6, 0.0), |a, b| if b.norm() > a.norm() + 1e-6 { b } else { a });
    let x = f.dir_to_world(Vec3::new(long.x, long.y, 0.0)).normalized()?;
    let ends = |d: Vec3| rim.iter().map(|p| f.to_world(Vec3::new(p.x, p.y, 0.0)).dot(d)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, v| (a.0.min(v), a.1.max(v)));
    let g = Frame::new(Vec3::ZERO, n, x)?;
    let (mut g, mut a, mut c) = (g, ends(g.x()), ends(g.y()));
    if c.1 - c.0 > a.1 - a.0 + 1e-6 { g = Frame::new(Vec3::ZERO, n, g.y())?; (a, c) = (ends(g.x()), ends(g.y())); }
    if t > 0.9 * (c.1 - c.0) { return None; }
    Some(Board { short: name.clone(), name, stuff: Stuff::Sheet, frame: g.with_origin(g.x() * a.0 + g.y() * c.0 + n * lo), l: a.1 - a.0, w: c.1 - c.0, t, band: [0.0; 4], of: (0, 0), marks: vec![] })
}

/// Where the edges of one body stand on the flat faces of another.
fn touching(boards: &[Board], bodies: &[&Body], a: usize, b: usize) -> Do<Vec<Meet>> {
    let (p, q) = (&boards[a], &boards[b]);
    let mut out = vec![];
    // the faces of b as outlines, looked at once for each side
    let mut seen: BTreeMap<bool, (Frame, Vec<Vec<Point2>>)> = BTreeMap::new();
    for (l, rim) in lies(bodies[a])?.iter().zip(crate::metal::rims(bodies[a])) {
        let Sits::Plane { o, n } = l.sits else { continue };
        let up = -n.dot(q.frame.z());
        if n.dot(p.frame.z()).abs() > 1e-7 || up.abs() < 1.0 - 1e-9 { continue; }
        // the side of b that looks at it
        let z = q.frame.origin().dot(q.frame.z()) + if up > 0.0 { q.t } else { 0.0 };
        if (o.dot(q.frame.z()) - z).abs() > app_wood::TOUCH { continue; }
        let (f, rings) = seen.entry(up > 0.0).or_insert_with(|| { let m = -n; let f = crate::place::flat(m * (q.frame.z() * z).dot(m), m); let r = crate::metal::border(bodies[b], &f).unwrap_or_default(); (f, r.iter().map(|r| points(r, 0.01)).collect()) });
        let (w, u) = (p.frame.z(), n.cross(p.frame.z()));
        let ends = |d: Vec3| rim.iter().map(|p| p.dot(d)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, v| (a.0.min(v), a.1.max(v)));
        let (us, ws) = (ends(u), ends(w));
        if ws.1 - ws.0 < p.t - 1e-4 || us.1 - us.0 < 1.0 { continue; }
        let on = o.dot(n);
        let inside = |s: f64, t: f64| { let p = f.to_local(u * s + w * (ws.0 + t) + n * on); let p = Point2::new(p.x, p.y); rings.iter().filter(|r| area(r).abs() > 1e-6 && within(r, p)).count() % 2 == 1 };
        let near = 0.05_f64.min(p.t / 10.0);
        let full = |s: f64| inside(s, near) && inside(s, p.t / 2.0) && inside(s, p.t - near);
        // where it begins and ends to stand on it, looked for every 2 mm and then exactly
        let n_ = (((us.1 - us.0) / 2.0).ceil() as usize).clamp(8, 4000);
        let e = 1e-3;
        let place = |i: usize| us.0 + e + (us.1 - us.0 - 2.0 * e) * i as f64 / n_ as f64;
        let edge = |mut lo: f64, mut hi: f64| { let first = full(lo); for _ in 0..40 { let m = 0.5 * (lo + hi); if full(m) == first { lo = m } else { hi = m } } 0.5 * (lo + hi) };
        let mut from = None;
        for i in 0..=n_ {
            let s = place(i);
            match (from, full(s)) { (None, true) => from = Some(if i == 0 { us.0 } else { edge(place(i - 1), s) }), _ => {} }
            let end = match (from, full(s)) { (Some(_), false) => Some(edge(place(i - 1), s)), (Some(_), true) if i == n_ => Some(us.1), _ => None };
            if let (Some(s0), Some(s1)) = (from, end) {
                from = None;
                if s1 - s0 < 5.0 { continue; }
                let mid = 0.5 * (s0 + s1);
                out.push(Meet { a, b, o: u * s0 + w * ws.0 + n * on, u, w, n, len: s1 - s0, ta: p.t, tb: q.t, flush: [!inside(mid, -near), !inside(mid, p.t + near)], open: [!inside(s0 - 0.05, p.t / 2.0), !inside(s1 + 0.05, p.t / 2.0)] });
            }
        }
    }
    Ok(out)
}

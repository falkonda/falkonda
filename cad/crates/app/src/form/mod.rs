//! Shaping a soft form like clay. A mode of its own: the bar holds other tools, and Escape never throws anything away.
//!
//! The cage of flat faces lives in its step of the document. What is on the stage is the soft surface it stands for, with the edges of the
//! cage running on it. While the hand moves, only the corners follow that have to; the exact solid is made when the form is left.
use ecad_say::{say, word};
pub mod hand;
pub mod tools;
pub mod view;

use crate::app::App;
use crate::kit::act;
use crate::table;
use crate::work::{Sel, Work, coat};
use app_doc::steps::{Blend, Caged, Clay, Does, On, Step};
use app_stage::mesh::corner;
use app_stage::{Cam, EdgeLine, Item, Mesh};
use app_ui::geom::Pt;
use kern_form::cage::{Edge, Trouble, edge};
use kern_form::view::{Shown, View, fineness};
use kern_form::Cage;
use kern_math::{Frame, Transform, Vec3};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// A piece of the cage, by its number or its two points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum What { Face(u32), Edge(Edge), Point(u32) }

/// How the form shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Show { #[default] Soft, /** With the cage around it. */ Both, /** The flat faces alone. */ Cage }

/// What stands at the beginning, or is put beside what is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start { Box, Ball, Tube, Ring, Flat, Sketch(u32) }
/// A start whose sizes can still be changed, because nothing was done to it yet.
#[derive(Clone, Debug)]
pub struct Begin { pub what: Start, pub size: [f64; 3], pub n: [usize; 3], /** Where it goes. */ pub at: Vec3, /** On a face: a fifth of it goes in, as something round would only touch it. */ pub stand: bool, /** What was there before it. */ pub rest: Option<Arc<Cage>> }

/// The tool used last, whose number can still be changed. It is done again from what was there before.
#[derive(Clone, Debug)]
pub struct Last { pub id: &'static str, pub v: f64, pub was: Arc<Cage>, pub on: Vec<What> }

/// What was worked out about the form next to the window.
#[derive(Clone, Copy, Debug)]
pub struct About { /** The smallest radius outward and inward. */ pub tight: [f64; 2], /** The largest jump of the curvature, in 1/mm. */ pub bend: f64, /** Where it runs through itself. */ pub cross: Option<Vec3> }

/// The surface as it stands on the stage.
struct Seen {
    view: Option<View>, shown: Shown,
    /// For each corner of the mesh the one of the surface, and the face it belongs to.
    of: Vec<(u32, u32)>, tri: Vec<[u32; 3]>,
    /// The edges of the cage in the order of the mesh, with the corners along each and the faces beside it.
    edges: Vec<(Edge, Vec<u32>, [u32; 2])>,
    /// A corner of the surface for each point of the cage.
    spots: Vec<u32>,
    /// The flat faces: their corners are the points of the cage.
    flat: bool,
}

pub struct Session {
    pub step: u32,
    /// The step as it was read. Another one in the document means that something else has changed it.
    of: Arc<Step>,
    pub frame: Frame,
    pub cage: Cage,
    seen: Seen,
    /// Why there is no soft surface for this cage.
    pub wrong: Option<Trouble>,
    pub sel: Vec<What>, pub hot: Option<What>,
    pub hand: hand::Hand,
    /// The handle the pointer is over.
    pub grip: Option<hand::Grip>,
    pub mouse: Option<Pt>,
    pub show: Show,
    /// The handles stand along what is picked and not along the plane.
    pub along: bool,
    /// So far around what is picked everything follows, in mm.
    pub reach: f64,
    pub begin: Option<Begin>,
    pub last: Option<Last>,
    pub about: Option<About>, asked: u64,
    /// Counts every change of the cage.
    pub rev: u64,
    /// The cage that the hand moves, as it was taken.
    base: Option<Cage>,
    /// The surface was only taken along while points moved: how finely it is cut is looked at again when that is over. And the
    /// mesh on the stage is one that nothing can be picked on.
    coarse: bool, bare: bool,
    made: bool, floor: usize, undone: usize, told: bool,
    back: Cam, planes: Vec<On>,
}

/// The soft surface, or the flat faces where there is none or they were asked for.
fn seen_of(c: &Cage, flat: bool) -> (Seen, Option<Trouble>) {
    let mut wrong = None;
    if !flat {
        match c.net().map(|n| (View::new(&n, &c.points, fineness(c.faces.len())), n)) {
            Ok((Ok(v), n)) => {
                let shown = v.show(&c.points);
                let (mut of, mut tri, mut id) = (vec![], Vec::with_capacity(v.tris.len()), HashMap::new());
                for (t, f) in v.tris.iter().zip(&v.faces) { tri.push(t.map(|k| *id.entry((*f, k)).or_insert_with(|| { of.push((k, *f)); of.len() as u32 - 1 }))); }
                let mut spots = vec![0; c.points.len()];
                let edges = v.lines.iter().enumerate().map(|(i, (e, run))| {
                    if let (Some(a), Some(b)) = (run.first(), run.last()) { (spots[e.0 as usize], spots[e.1 as usize]) = (*a, *b); }
                    let b = n.beside[i];
                    (edge(e.0, e.1), run.clone(), [b[0], if b[1] == u32::MAX { b[0] } else { b[1] }])
                }).collect();
                return (Seen { view: Some(v), shown, of, tri, edges, spots, flat: false }, None);
            }
            Ok((Err(s), _)) => wrong = Some(c.stuck(&s)),
            Err(t) => wrong = Some(t),
        }
    }
    let (mut of, mut tri, mut beside) = (vec![], vec![], HashMap::<Edge, Vec<u32>>::new());
    for (f, p) in c.faces.iter().enumerate() {
        let o = of.len() as u32;
        of.extend(p.iter().map(|q| (*q, f as u32)));
        tri.extend((1..p.len() as u32 - 1).map(|i| [o, o + i, o + i + 1]));
        for i in 0..p.len() { beside.entry(edge(p[i], p[(i + 1) % p.len()])).or_default().push(f as u32); }
    }
    let mut edges: Vec<_> = beside.into_iter().map(|(e, f)| (e, vec![e.0, e.1], [f[0], *f.last().unwrap_or(&f[0])])).collect();
    edges.sort_unstable();
    (Seen { view: None, shown: Shown { at: c.points.clone(), normal: vec![] }, of, tri, edges, spots: (0..c.points.len() as u32).collect(), flat: true }, wrong)
}

impl Session {
    pub fn is(&self, w: &What) -> bool { self.sel.contains(w) }
    pub fn faces(&self) -> Vec<usize> { self.sel.iter().filter_map(|w| if let What::Face(f) = w { Some(*f as usize) } else { None }).collect() }
    pub fn edges(&self) -> Vec<Edge> { self.sel.iter().filter_map(|w| if let What::Edge(e) = w { Some(*e) } else { None }).collect() }
    pub fn dots(&self) -> Vec<u32> { self.sel.iter().filter_map(|w| if let What::Point(p) = w { Some(*p) } else { None }).collect() }
    fn there(&self, w: &What) -> bool { match w { What::Face(f) => (*f as usize) < self.cage.faces.len(), What::Point(p) => (*p as usize) < self.cage.points.len(), What::Edge(e) => self.seen.edges.iter().any(|x| x.0 == *e) } }
    /// Every point of the cage that belongs to these things.
    pub fn points_of(&self, l: &[What]) -> Vec<u32> {
        let mut s = BTreeSet::new();
        for w in l { match w { What::Face(f) => s.extend(self.cage.faces.get(*f as usize).into_iter().flatten()), What::Edge(e) => { s.insert(e.0); s.insert(e.1); } What::Point(p) => { s.insert(*p); } } }
        s.into_iter().collect()
    }
    pub fn points(&self) -> Vec<u32> { self.points_of(&self.sel) }
    /// Where a point of the cage has its place on what is seen.
    pub fn spot(&self, p: u32) -> Vec3 { self.seen.spots.get(p as usize).and_then(|i| self.seen.shown.at.get(*i as usize)).map_or(Vec3::ZERO, |p| *p) }
    /// The corners of the surface that stand for what is picked: the handles stand in their middle.
    fn corners(&self, l: &[What]) -> Vec<u32> {
        let mut s = BTreeSet::new();
        let faces: BTreeSet<u32> = l.iter().filter_map(|w| if let What::Face(f) = w { Some(*f) } else { None }).collect();
        if !faces.is_empty() { s.extend(self.seen.of.iter().filter(|c| faces.contains(&c.1)).map(|c| c.0)); }
        for w in l { match w { What::Edge(e) => if let Some(x) = self.seen.edges.iter().find(|x| x.0 == *e) { s.extend(&x.1); }, What::Point(p) => { s.extend(self.seen.spots.get(*p as usize)); } What::Face(_) => {} } }
        s.into_iter().collect()
    }
    /// The middle of some corners, for these places of the points.
    fn mid_of(&self, corners: &[u32], points: &[Vec3]) -> Vec3 {
        corners.iter().fold(Vec3::ZERO, |s, i| s + self.seen.view.as_ref().map_or_else(|| points[*i as usize], |v| v.spot(points, *i))) / corners.len().max(1) as f64
    }
    pub fn middle(&self) -> Option<Vec3> { let c = self.corners(&self.sel); (!c.is_empty()).then(|| self.mid_of(&c, &self.cage.points)) }
    /// How large what is picked is on what is seen.
    pub fn size(&self) -> Vec3 { let b = kern_math::Aabb3::from_points(self.corners(&self.sel).iter().map(|i| self.seen.shown.at[*i as usize])); if b.is_empty() { Vec3::ZERO } else { b.size() } }
    pub fn whole(&self) -> Vec3 { let b = kern_math::Aabb3::from_points(self.seen.shown.at.iter().copied()); if b.is_empty() { Vec3::ZERO } else { b.size() } }
    /// Which way what is picked looks, on average.
    pub fn look(&self) -> Option<Vec3> {
        let mut n = self.faces().iter().filter(|f| **f < self.cage.faces.len()).fold(Vec3::ZERO, |s, f| s + self.cage.look(*f));
        if n.norm() < 1e-12 { for c in self.corners(&self.sel) { if let Some(m) = self.seen.shown.normal.get(c as usize) { n += *m; } } }
        n.normalized()
    }
    /// The three ways of the handles.
    pub fn axes(&self) -> [Vec3; 3] {
        if self.along && let Some(z) = self.look() {
            // along the longest edge of what is picked, so that a long face is stretched the long way
            let p = &self.cage.points;
            let long = self.faces().iter().flat_map(|f| { let c = &self.cage.faces[*f]; (0..c.len()).map(move |i| (c[i], c[(i + 1) % c.len()])) }).chain(self.edges()).map(|e| p[e.1 as usize] - p[e.0 as usize]).max_by(|a, b| a.norm2().total_cmp(&(b.norm2() - 1e-9)));
            if let Some(f) = long.and_then(|x| Frame::new(Vec3::ZERO, z, x)).or_else(|| Frame::from_z(Vec3::ZERO, z)) { return [f.x(), f.y(), f.z()]; }
        }
        [Vec3::X, Vec3::Y, Vec3::Z]
    }
    pub fn closed(&self) -> bool { self.seen.edges.iter().all(|e| e.2[0] != e.2[1]) }
    /// The edges of the open border.
    pub fn rim(&self, e: &Edge) -> bool { self.seen.edges.iter().any(|x| x.0 == *e && x.2[0] == x.2[1]) }
    pub fn edge_list(&self) -> impl Iterator<Item = (&Edge, impl Iterator<Item = Vec3> + '_, [u32; 2])> { self.seen.edges.iter().map(|e| (&e.0, e.1.iter().map(|i| self.seen.shown.at[*i as usize]), e.2)) }

    /// The mesh for the stage. `whole` is one that can be pointed at.
    fn mesh(&self, whole: bool) -> Mesh {
        let s = &self.seen;
        let v = if s.flat { s.of.iter().map(|(p, f)| corner(s.shown.at[*p as usize], self.cage.look(*f as usize).normalized().unwrap_or(Vec3::Z), *f)).collect() } else { s.of.iter().map(|(k, f)| corner(s.shown.at[*k as usize], s.shown.normal[*k as usize], *f)).collect() };
        let lines = s.edges.iter().map(|(_, run, faces)| EdgeLine { pts: run.iter().map(|i| s.shown.at[*i as usize]).collect(), sharp: true, faces: *faces }).collect();
        if whole { Mesh::new(v, s.tri.clone(), self.cage.faces.len(), lines) } else { Mesh::bare(v, s.tri.clone(), self.cage.faces.len(), lines) }
    }
    /// The faces or the edges are others now, or how it shows.
    fn learn(&mut self) {
        let (seen, wrong) = seen_of(&self.cage, self.show == Show::Cage);
        (self.seen, self.wrong) = (seen, wrong);
        self.rev += 1;
        self.coarse = false;
        self.about = None;
        let mut sel = std::mem::take(&mut self.sel);
        sel.retain(|w| self.there(w));
        self.sel = sel;
        if self.hot.is_some_and(|h| !self.there(&h)) { self.hot = None; }
    }
    /// Only points have moved.
    fn follow(&mut self, now: Cage) {
        let moved: Vec<u32> = (0..now.points.len()).filter(|i| now.points[*i] != self.cage.points[*i]).map(|i| i as u32).collect();
        self.cage = now;
        self.rev += 1;
        self.coarse = true;
        if let Some(v) = &self.seen.view { v.follow(&self.cage.points, &moved, &mut self.seen.shown); } else { self.seen.shown.at.clone_from(&self.cage.points); }
    }
}

impl Work {
    /// Something is drawn or shaped in a mode of its own, and the part waits behind it.
    pub fn drawing(&self) -> bool { self.sketch.is_some() || self.form.is_some() }
    /// Where the form lies among the things of the stage.
    pub fn clay_at(&self) -> Option<usize> { let id = self.clay.as_ref()?.mesh.id; self.scene.items.iter().position(|i| i.mesh.id == id) }
    /// Puts the form on the stage as it is now.
    pub fn put_clay(&mut self, t: crate::theme::T, whole: bool) {
        let Some(s) = &self.form else { return };
        let at = self.clay_at();
        let mesh = Arc::new(s.mesh(whole));
        let mut i = match at { Some(k) => { let mut i = self.scene.items[k].clone(); i.set_mesh(mesh); i } None => Item::new(mesh) };
        i.place = Transform::from_frame(&s.frame);
        i.surface = coat(&self.part, crate::form::body_of(s.step));
        (i.cap, i.edge_alpha) = (false, 0.8);
        self.clay = Some(i.clone());
        if let Some(s) = &mut self.form { s.bare = !whole; }
        match at { Some(k) => self.scene.items[k] = i, None => self.scene.items.push(i) }
        self.paint_clay(t, true);
        self.moved = true;
    }
    /// Colours what is picked and pointed at.
    pub fn paint_clay(&mut self, t: crate::theme::T, at_once: bool) {
        let (Some(k), Some(s)) = (self.clay_at(), &self.form) else { return };
        let ink = |c: app_ui::geom::Color, a: f32| [c.0[0], c.0[1], c.0[2], a];
        let (mut faces, mut edges) = (vec![], vec![]);
        for (i, a) in [(true, 0.45), (false, 0.22)] { for w in if i { &s.sel[..] } else { s.hot.as_slice() } { if let What::Face(f) = w { faces.push((*f as usize, ink(t.blue, a))); } } }
        let want: BTreeSet<&What> = s.sel.iter().collect();
        for (n, e) in s.seen.edges.iter().enumerate() {
            let me = What::Edge(e.0);
            let sharp = s.cage.sharp.get(&e.0).copied().unwrap_or(0.0);
            if want.contains(&me) { edges.push((n, ink(t.blue, 1.0))); } else if s.hot == Some(me) { edges.push((n, ink(t.blue, 0.75))); }
            else if e.2.iter().any(|f| want.contains(&What::Face(*f))) { edges.push((n, ink(t.blue, 0.8))); }
            else if sharp > 0.0 { edges.push((n, ink(t.teal, 0.45 + 0.5 * sharp as f32))); } else if e.2[0] == e.2[1] { edges.push((n, ink(t.orange, 0.8))); }
        }
        // what is picked goes over what is only pointed at
        faces.reverse();
        let i = &mut self.scene.items[k];
        i.faces.set(faces, at_once);
        i.edges.set(edges, at_once);
        self.moved = true;
    }
}
/// The body that a form becomes.
pub fn body_of(step: u32) -> app_doc::names::Body { app_doc::names::Body { step, piece: 0 } }

/// How large a start is when it appears.
fn usual(what: Start) -> ([f64; 3], [usize; 3]) {
    match what { Start::Box => ([60.0, 40.0, 30.0], [3, 2, 2]), Start::Ball => ([50.0, 50.0, 50.0], [2, 2, 2]), Start::Tube => ([30.0, 80.0, 0.0], [8, 4, 0]), Start::Ring => ([60.0, 18.0, 0.0], [8, 4, 0]), Start::Flat => ([80.0, 60.0, 0.0], [4, 3, 0]), Start::Sketch(_) => ([20.0, 0.0, 0.0], [12, 0, 0]) }
}
impl Begin {
    pub fn new(what: Start, at: Vec3, rest: Option<Arc<Cage>>) -> Self { let (size, n) = usual(what); Self { what, size, n, at, stand: false, rest } }
    /// The cage it stands for, with what was there before.
    fn cage(&self, w: &Work, frame: &Frame) -> Result<Cage, Trouble> {
        let ([a, b, c], [n, m, k]) = (self.size, self.n);
        let mut q = match self.what {
            Start::Box => Cage::block(Vec3::new(a, b, c), [n, m, k])?,
            Start::Ball => { let mut q = Cage::ball(a, n)?; if a != b || a != c { q.fit(Vec3::new(a, b, c))?; } q }
            Start::Tube => Cage::tube(a, b, n.next_multiple_of(4), m)?,
            Start::Ring => Cage::ring(a, b, n, m)?,
            Start::Flat => Cage::sheet(a, b, [n, m])?,
            Start::Sketch(id) => {
                let run = w.outline_of(id, n).ok_or_else(|| Trouble { why: word!("This sketch has no closed shape").into(), hint: word!("Draw one first").into() })?;
                let up = w.flat_of(id).map_or(Vec3::Z, |f| f.z());
                Cage::outline(&run.into_iter().map(|p| frame.to_local(p)).collect::<Vec<_>>(), (a.abs() > 1e-6).then(|| frame.dir_to_local(up) * a))?
            }
        };
        if !matches!(self.what, Start::Sketch(_)) { let up = if self.stand { let b = q.reach()?; -b.min.z - 0.2 * (b.max.z - b.min.z) } else { 0.0 }; for p in &mut q.points { *p += self.at + Vec3::Z * up; } }
        Ok(match &self.rest { Some(r) => { let mut r = (**r).clone(); r.mirror = None; r.add(&q); r } None => q })
    }
}
impl Work {
    /// About so many points around the largest closed shape of a sketch, in the part.
    fn outline_of(&self, id: u32, n: usize) -> Option<Vec<Vec3>> {
        let f = self.built.as_ref()?.flats.get(&id)?;
        let r = f.plan.regions.list.iter().max_by(|a, b| a.area.total_cmp(&b.area))?;
        let ring = crate::sketch::view::ring(&r.outline);
        let n = n.clamp(4, 200);
        let long = |i: usize| ring[i].dist(ring[(i + 1) % ring.len()]);
        let all: f64 = (0..ring.len()).map(long).sum();
        let (mut out, mut gone, mut i) = (vec![], 0.0, 0);
        for k in 0..n {
            let at = all * k as f64 / n as f64;
            while i + 1 < ring.len() && gone + long(i) < at { gone += long(i); i += 1; }
            let t = ((at - gone) / long(i).max(1e-12)).clamp(0.0, 1.0);
            let p = ring[i] + (ring[(i + 1) % ring.len()] - ring[i]) * t;
            out.push(f.frame.to_world(Vec3::new(p.x, p.y, 0.0)));
        }
        Some(out)
    }
}

impl App {
    pub fn shaping(&self) -> Option<&Session> { self.work()?.form.as_ref() }
    pub fn shaping_mut(&mut self) -> Option<&mut Session> { self.work_mut()?.form.as_mut() }
    /// Leaves a drawing or a form that is open, and keeps it.
    pub fn leave_open(&mut self) { if self.session().is_some() { self.leave_sketch(true); } if self.shaping().is_some() { self.leave_form(); } }

    // ---- in and out ----
    /// A new form on a plane or a face, begun with a box.
    pub fn new_form(&mut self, on: On, at: Vec3) {
        let solid = self.work().is_some_and(|w| !w.shown.is_empty());
        let face = matches!(on, On::Face(_));
        let mut b = Begin::new(Start::Box, at, None);
        // on a face it stands on it, in the open its middle is where it was asked for
        b.stand = face;
        let Some(w) = self.work() else { return };
        let Some(f) = w.frame(&on) else { return };
        let Ok(c) = b.cage(w, &f) else { return };
        let does = Does::Clay(Clay { on, cage: Caged(Arc::new(c)), result: if solid && face { Blend::Join } else { Blend::New } });
        if let Ok(id) = self.edit(|p| Ok(p.add(does))) { self.enter_form(id, true); if let Some(s) = self.shaping_mut() { s.begin = Some(b); } }
    }
    pub fn open_form(&mut self, id: u32) { self.enter_form(id, false); }
    fn enter_form(&mut self, id: u32, made: bool) {
        self.leave_open();
        if self.work().is_some_and(|w| w.holds()) { self.leave_tool(true); }
        let (now, ms, t) = (self.clock, self.flight(), self.t);
        let Some(w) = self.work_mut() else { return };
        let Some(of) = w.part.step(id).cloned() else { return };
        let Does::Clay(q) = &of.does else { return };
        let (cage, frame) = ((*q.cage.0).clone(), w.frame(&q.on).unwrap_or(Frame::WORLD));
        w.sel.clear();
        (w.hot, w.hot_plane, w.hot_step) = (None, None, None);
        let (seen, wrong) = seen_of(&cage, false);
        w.form = Some(Session {
            step: id, of, frame, cage, seen, wrong, sel: vec![], hot: None, hand: Default::default(), grip: None, mouse: None, show: Show::Soft, along: false, reach: 0.0, begin: None, last: None, about: None, asked: 0, rev: 1, base: None, coarse: false, bare: false,
            made, floor: w.past.depth(), undone: 0, told: false, back: w.flight_end(), planes: std::mem::take(&mut w.planes),
        });
        w.hand = 0;
        w.dress(t);
        w.put_clay(t, true);
        w.paint(t, true);
        let c = w.flight_end();
        let to = w.best(c.yaw, c.pitch, c.fov);
        w.fly(to, now, ms);
        w.own_view = false;
        (self.menu, self.ring, self.live, self.typing) = (None, None, None, None);
        self.right = true;
        self.sized();
        self.ask(false);
        self.dirty = true;
    }
    /// Back to the part. The soft surface stands in for the solid until that is made.
    pub fn leave_form(&mut self) {
        if self.shaping().is_none() { return; }
        self.form_put_down();
        (self.live, self.typing) = (None, None);
        let (now, ms, t) = (self.clock, self.flight(), self.t);
        let Some(w) = self.work_mut() else { return };
        let Some(s) = w.form.take() else { return };
        let gone = w.part.step(s.step).is_none();
        if w.part.steps.len() != 1 || gone { w.planes = s.planes; }
        if gone { w.clay = None; } else if let Some(i) = &mut w.clay { (i.ghost, i.edge_alpha, i.show_edges) = (true, 0.0, false); }
        w.changed();
        w.dress(t);
        w.sel.clear();
        w.moved = true;
        if s.made { let c = w.flight_end(); let to = w.best(c.yaw, c.pitch, c.fov); w.fly(to, now, ms); } else { w.fly(s.back, now, ms); }
        w.own_view = true;
        self.sized();
        self.ask(false);
        if !gone { self.pick(Sel::Step(s.step), false); }
        self.dirty = true;
    }

    // ---- the document ----
    /// Each time before a picture is made: the document may have changed, by undo or from elsewhere.
    pub fn form_ready(&mut self) {
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        let Some(s) = &mut w.form else { return };
        let Some(of) = w.part.step(s.step) else { self.leave_form(); return };
        if !Arc::ptr_eq(of, &s.of) && !s.holding() {
            s.of = of.clone();
            let Does::Clay(q) = &s.of.does else { return };
            if *q.cage.0 != s.cage {
                s.cage = (*q.cage.0).clone();
                (s.begin, s.last) = (None, None);
                s.learn();
                w.put_clay(t, true);
            }
        }
        // a number was slid or typed, and that is over
        let late = self.shaping().is_some_and(|s| (s.bare || s.coarse) && !s.holding());
        if late && self.live.is_none() {
            let typing = self.typing.is_some();
            if let Some(w) = self.work_mut() {
                if let Some(s) = w.form.as_mut().filter(|s| s.coarse && !typing) { s.learn(); }
                if !typing || w.form.as_ref().is_some_and(|s| s.bare) { w.put_clay(t, true); }
            }
        }
        self.form_look_over();
    }
    /// How round it is and whether it runs through itself, told a moment later.
    fn form_look_over(&mut self) {
        let Some(w) = self.work_mut() else { return };
        let id = w.id;
        let Some(s) = &mut w.form else { return };
        if s.about.is_some() || s.asked == s.rev || s.holding() || s.wrong.is_some() || s.cage.faces.is_empty() { return; }
        s.asked = s.rev;
        let (rev, cage) = (s.rev, s.cage.clone());
        self.worker.quiet(move || {
            let a = cage.net().ok().and_then(|n| {
                let skin = kern_form::skin::skin(&n, &cage.points, 0.01).ok()?;
                let v = View::new(&n, &cage.points, fineness(cage.faces.len())).ok()?;
                Some(About { tight: skin.tightest(&cage.points), bend: skin.meet(&cage.points).bend, cross: v.crossing(&v.show(&cage.points)).map(|x| x.2) })
            });
            move |a2: &mut App| if let Some(s) = a2.works.iter_mut().find(|w| w.id == id).and_then(|w| w.form.as_mut()) && s.rev == rev { s.about = a; a2.dirty = true; }
        });
    }
    /// The form becomes this. While a number is still slid, `done` is false and all of it stays one step back.
    pub fn form_commit(&mut self, c: Cage, done: bool) {
        let t = self.t;
        let Some(s) = self.shaping_mut() else { return };
        let id = s.step;
        let same = s.cage.faces == c.faces && s.cage.sharp == c.sharp && s.seen.view.is_some();
        if done { s.undone = 0; }
        let new = Arc::new(c.clone());
        let r = self.change(!done, move |p| { let Some(Does::Clay(q)) = p.step_mut(id).map(|q| &mut q.does) else { return Err(say!("This form is not there any more")) }; q.cage = Caged(new); Ok(()) });
        if done { self.settle(); }
        if let Err(e) = r { self.tell(&e, None); return; }
        let Some(w) = self.work_mut() else { return };
        let of = w.part.step(id).cloned();
        let Some(s) = &mut w.form else { return };
        if let Some(of) = of { s.of = of; }
        // where points have only moved the corners go along; how finely the surface is cut is looked at again at the end
        if same && !done { s.follow(c); } else { s.cage = c; s.learn(); }
        w.put_clay(t, done);
        self.dirty = true;
    }
    /// Another choice of the step that is not its shape.
    pub fn form_result(&mut self, b: Blend) {
        let Some(id) = self.shaping().map(|s| s.step) else { return };
        self.edit(|p| { if let Some(Does::Clay(q)) = p.step_mut(id).map(|q| &mut q.does) { q.result = b; } Ok(()) }).ok();
    }
    pub fn form_show(&mut self, how: Show) {
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        let Some(s) = &mut w.form else { return };
        s.show = how;
        s.learn();
        w.put_clay(t, true);
        self.dirty = true;
    }

    // ---- undo: step by step inside the form, never past the point where it was opened ----
    pub fn form_can_undo(&self) -> bool { self.work().is_some_and(|w| w.form.as_ref().is_some_and(|s| w.past.depth() > s.floor)) }
    pub fn form_can_redo(&self) -> bool { self.work().is_some_and(|w| w.past.can_redo() && w.form.as_ref().is_some_and(|s| s.undone > 0)) }
    pub fn form_undo(&mut self, back: bool) {
        self.typing = None;
        self.dirty = true;
        if self.shaping().is_some_and(Session::holding) { self.form_stop(); return; }
        if !(if back { self.form_can_undo() } else { self.form_can_redo() }) { self.tell(if back { say!("This is how it was when you opened the form") } else { say!("Nothing to do again") }, None); return; }
        if self.say.as_ref().is_some_and(|q| q.act.is_some()) { self.say = None; }
        self.go_back(back);
        if let Some(s) = self.shaping_mut() { s.undone = if back { s.undone + 1 } else { s.undone.saturating_sub(1) }; (s.last, s.begin) = (None, None); }
        self.form_ready();
    }
    /// Lets go of one thing after another, but never of the form itself.
    pub fn form_escape(&mut self) {
        self.dirty = true;
        let Some(s) = self.shaping_mut() else { return };
        if s.holding() { self.form_stop(); return; }
        // a new form that nothing was done to goes away again, like any other tool
        if s.made && s.sel.is_empty() && s.begin.as_ref().is_some_and(|b| b.rest.is_none()) { self.form_drop(); return; }
        if s.begin.take().is_some() || s.last.take().is_some() { return; }
        if !s.sel.is_empty() { self.form_pick(None, false); return; }
        let Some(s) = self.shaping_mut() else { return };
        if !s.told { s.told = true; self.tell_until(say!("You are still shaping the form. Enter finishes it."), (say!("Done"), act(|a| a.leave_form())), |a| a.shaping().is_none()); }
    }

    /// Out of a form that was only begun: its step goes, and with it everything that was done since.
    fn form_drop(&mut self) {
        let Some(floor) = self.shaping().map(|s| s.floor) else { return };
        self.leave_form();
        while self.work().is_some_and(|w| w.past.depth() >= floor && w.past.can_undo()) { let was = self.work().map(|w| w.past.depth()); self.undo(); if self.work().map(|w| w.past.depth()) == was { break; } }
    }

    // ---- keys ----
    pub fn form_key(&mut self, k: &str) -> bool {
        if self.shaping().is_none() { return false; }
        if self.shaping().is_some_and(Session::holding) { if k == "Enter" { return true; } return false; }
        if k.chars().count() == 1 && k.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-')) { return self.form_type(k); }
        match k {
            "Enter" => { let open = self.shaping_mut().is_some_and(|s| s.begin.take().is_some()); self.dirty = true; if !open { self.leave_form(); } }
            "Backspace" => self.form_do("delete"),
            "Home" => self.see_all(),
            "N" | "F6" => self.form_look_at(),
            "A" => self.form_pick_all(),
            "G" => self.form_pick_more(),
            _ => { if let Some(q) = tools::FORM.iter().find(|q| !q.key.is_empty() && q.key == k) { self.form_do(q.id); return true; } if table::TOOLS.iter().any(|q| q.key == k) { self.tell(say!("This belongs to the part. Enter finishes the form."), Some((say!("Done"), act(|a| a.leave_form())))); return true; } return false; }
        }
        true
    }
    /// Straight at what is picked, or the whole form in view.
    pub fn form_look_at(&mut self) {
        let Some(d) = self.shaping().and_then(|s| Some(s.frame.dir_to_world(s.look().filter(|_| !s.sel.is_empty())?))) else { self.see_all(); return };
        self.look_along(d);
    }
}

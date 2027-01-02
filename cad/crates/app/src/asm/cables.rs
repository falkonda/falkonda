//! Cables, hoses and pipes in the window: two clicks put one in, points on it are pulled, and it is laid beside the window as soon as anything
//! changed. How it runs is worked out in `app-cable`, what somebody asked for is kept in `app_doc::cables`.
use ecad_say::{Said, say};
use super::joining::{What, found, places};
use super::{Asm, Form, On};
use crate::app::{App, Grab};
use crate::set::Turn;
use crate::work::Work;
use app_cable::plan::{OTHER, Run, Solid, Wrong, across, mesh, plan};
use app_cable::travel::groups;
use app_cable::tube;
use app_doc::app_joint::{CompId, Kind};
use app_doc::assembly::{Grip, Of};
use app_doc::cables::{Wire, Cable, Sort, Stop, looks};
use app_doc::steps::Pick;
use app_stage::{Item, Surface};
use app_ui::geom::Pt;
use kern_math::{Transform, Vec3};
use kern_occt::show::Sits;
use kern_script::kernel::EdgeKind;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The place of a stop that was put anywhere on a face, and not at one of its own places.
pub const FREE: u32 = 99;
/// Faces up to this size are plugs and the like: a cable begins in their middle, in mm.
const PLUG: f64 = 32.0;
/// So near the pointer has to come to a point, in pixels.
const NEAR: f32 = 11.0;

/// One that is being put in.
#[derive(Clone, Debug)]
pub struct Making { pub sort: Sort, /** Somebody chose this kind. */ pub own: bool, pub first: Option<Stop>, pub hot: Option<Stop> }
/// What of a cable can be taken by hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Handle { Stop(u32), /** Between this point and the next one: pulled, it becomes a point of its own. */ Between(usize) }
/// A point that is in the hand.
#[derive(Clone, Copy, Debug)]
pub struct Hand { pub cable: u32, what: Handle, /** Where it was taken, seen from the ground. */ at: Vec3, pub moved: bool }

struct Drawn { cable: u32, items: Range<usize>, /** The components as they stood when its shape was made. */ at: Vec<Transform>, /** Its line there. */ line: Vec<Vec3> }

#[derive(Default)]
pub struct Cabling {
    pub runs: BTreeMap<u32, Arc<Run>>,
    /// The components in their order when those were laid: a run knows them by their number there.
    of: Vec<CompId>,
    pub making: Option<Making>, pub hand: Option<Hand>, pub hot: Option<Handle>,
    /// The point of the picked cable whose numbers show.
    pub point: Option<u32>,
    /// Cables with a point whose face is not there any more.
    pub lost: BTreeSet<u32>,
    pub looms: super::looms::Found,
    /// A cable laid flat covers the stage.
    pub page: Option<super::flat::Page>,
    pub(super) kept: super::solid::Kept, pub(super) links: super::beads::Links,
    drawn: Vec<Drawn>,
    want: bool, busy: bool, stop: Arc<AtomicBool>, turn: u64,
}
impl Cabling {
    pub fn waits(&self) -> bool { self.want || self.busy }
    /// The middle line of a cable as it shows now.
    pub fn line(&self, cable: u32) -> Option<&[Vec3]> { self.drawn.iter().find(|d| d.cable == cable).map(|d| &d.line[..]) }
    /// Every cable that shows, with its place among the things on the stage.
    pub fn shown(&self) -> impl Iterator<Item = (u32, Range<usize>)> { self.drawn.iter().map(|d| (d.cable, d.items.clone())) }
    pub fn of_item(&self, item: usize) -> Option<u32> { self.drawn.iter().find(|d| d.items.contains(&item)).map(|d| d.cable) }
}

pub fn icon(s: &Sort) -> &'static str { match s { Sort::Cable => "cable", Sort::Bundle => "bundle", Sort::Hose => "hose", Sort::Pipe => "pipe" } }

/// What is wrong with a cable, in one sentence.
pub fn say(a: &Asm, id: u32, w: &Wrong) -> Said {
    let Some(run) = a.cables.runs.get(&id) else { return Said::default() };
    let what = |tag: usize| if tag >= OTHER { a.doc.cables.get(&((tag - OTHER) as u32)).map_or(say!("another cable"), |c| Said::name(c.name.clone())) } else { a.pieces.get(tag).map_or(say!("a part"), |p| { let own = a.name(p.comp); if p.form.len() > 1 && !p.is().name.is_empty() && p.only.is_none() { say!("{} of {own}", p.is().name) } else { own } }) };
    run.say(w, &what)
}

/// `#rrggbb`, or what is usual.
pub fn color(c: &Cable) -> [u8; 3] {
    let own = c.color.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()).map(|v| [(v >> 16) as u8, (v >> 8) as u8, v as u8]);
    own.unwrap_or(match c.sort { Sort::Cable => [52, 54, 60], Sort::Bundle => [140, 142, 148], Sort::Hose => [96, 150, 196], Sort::Pipe => [196, 128, 92] })
}
/// Wires of a loom turn loosely about each other: once in so many times its thickness.
pub(super) const LAY: f64 = 24.0;
/// Where each wire of a bundle lies across it, and its radius.
pub(super) fn lay_of(c: &Cable, run: &Run) -> Option<Vec<(f64, f64, f64)>> {
    if c.sort != Sort::Bundle || c.wires.is_empty() { return None; }
    let half: Vec<f64> = c.wires.iter().map(|w| w.across() / 2.0).collect();
    let (at, all) = tube::packed(&half);
    let k = run.d / 2.0 / all.max(1e-6);
    Some(at.iter().zip(half).map(|(p, h)| (p.0 * k, p.1 * k, h * k)).collect())
}
/// The shapes that show a cable along its line.
pub fn shapes(c: &Cable, run: &Run, line: &[Vec3], stand: &[Transform]) -> Vec<(tube::Shape, Surface, String)> {
    let light = |c: [u8; 3]| c.map(|v| f32::from(v) / 255.0);
    let plain = |c| Surface { color: light(c), metal: 0.0, rough: 0.5 };
    let r = run.d / 2.0;
    let l = tube::thin(line, 0.004 * run.d);
    match c.sort {
        Sort::Bundle if !c.wires.is_empty() => {
            let at = lay_of(c, run).unwrap_or_default();
            run.strands(&tube::thin(line, 0.001 * run.d), stand, &at.iter().map(|q| (q.0, q.1)).collect::<Vec<_>>(), LAY * run.d).into_iter().zip(&c.wires).zip(at).map(|((s, w), q)| (tube::tube(&s, q.2, 0.0, 8), plain(looks(&w.color)), w.name.clone())).collect()
        }
        Sort::Cable | Sort::Bundle => vec![(tube::tube(&l, r, 0.0, 16), plain(color(c)), String::new())],
        Sort::Hose => vec![(tube::tube(&l, r, (r - c.wall).max(0.1 * r), 20), Surface { rough: 0.35, ..plain(color(c)) }, String::new())],
        Sort::Pipe => {
            let metal = Surface { color: light(color(c)), metal: 0.6, rough: 0.35 };
            let mut out = vec![(tube::tube(line, r, (r - c.wall).max(0.1 * r), 24), metal, String::new())];
            // an elbow is a fitting of its own, thicker than the pipe that sits in it
            if c.elbows && let Some(b) = run.bends() {
                for (i, _) in b.bends.iter().enumerate() { if let Some(l) = bow(line, &b, i, 0.6 * run.d) { out.push((tube::tube(&l, 1.16 * r, 0.9 * r, 24), metal, format!("Elbow {}", i + 1))); } }
            }
            out
        }
    }
}
/// The piece of the line of a pipe that is its bend `i`, and a bit more on both sides.
fn bow(line: &[Vec3], b: &app_cable::pipe::Bends, i: usize, more: f64) -> Option<Vec<Vec3>> {
    let (mut from, r) = (0.0, b.bends.get(i)?);
    for q in &b.bends[..i] { from += q.straight + q.from.dist(q.to).max(0.0) * arc_over_chord(q.angle); }
    from += r.straight;
    let to = from + r.from.dist(r.to) * arc_over_chord(r.angle);
    Some(part(line, from - more, to + more))
}
fn arc_over_chord(deg: f64) -> f64 { let h = deg.to_radians() / 2.0; if h < 1e-6 { 1.0 } else { h / h.sin() } }
/// A line from one length to another.
pub fn part(line: &[Vec3], from: f64, to: f64) -> Vec<Vec3> {
    let (mut out, mut gone) = (vec![], 0.0);
    for w in line.windows(2) {
        let l = w[0].dist(w[1]);
        if l < 1e-12 { continue; }
        let (a, b) = ((from - gone) / l, (to - gone) / l);
        if b >= 0.0 && a <= 1.0 { if out.is_empty() { out.push(w[0].lerp(w[1], a.max(0.0))); } out.push(w[0].lerp(w[1], b.min(1.0))); }
        gone += l;
    }
    out
}

impl Asm {
    pub fn cable(&self) -> Option<u32> { if let [On::Cable(c)] = self.sel[..] { Some(c) } else { None } }
    /// Where a point of a cable is now.
    pub fn stop_at(&self, s: &Stop) -> Vec3 { self.doc.mech.world(CompId::new(s.on)).transform().point(s.p()) }
    /// The name of what a point sits on.
    pub fn stop_name(&self, s: &Stop) -> Said { let own = self.name(CompId::new(s.on)); if s.name.is_empty() || s.name == own { own } else { say!("{} on {own}", s.name) } }
    /// Every component where it shows now, also while it glides.
    fn groups(&self, clock: f64) -> Vec<Transform> {
        match &self.glide {
            None => groups(&self.doc.mech),
            Some(g) => self.doc.mech.components().iter().map(|c| { let to = self.doc.mech.world(c.id); g.from.get(&c.id).map_or(to, |f| super::between(*f, to, super::smooth((clock - g.since) / super::GLIDE))).transform() }).collect(),
        }
    }
    /// Puts the points of all cables back on the faces they were taken from.
    pub(super) fn regrip_cables(&mut self) {
        self.cables.lost.clear();
        super::looms::regrip(self);
        let mut to: Vec<(u32, u32, Vec3, Option<Vec3>)> = vec![];
        for (k, c) in &self.doc.cables {
            for s in &c.stops {
                if s.grip.on.is_none() || s.tie.is_some() { continue; }
                let Some(p) = self.pieces.iter().find(|p| p.comp.number() == s.on) else { continue };
                match found(&p.form, &s.grip) {
                    Some((b, w)) if s.grip.spot == FREE => if let What::Face(f) = w && let Some(Sits::Plane { o, n }) = p.form[b].shown.seen.faces.get(f).map(|f| f.sits) { let (o, n) = (p.local.point(o), p.local.direction(n)); to.push((*k, s.id, s.p() + n * (s.high - (s.p() - o).dot(n)), Some(n))); },
                    Some((b, w)) => match places(&p.form[b], w).into_iter().find(|q| q.n == s.grip.spot) { Some(q) => to.push((*k, s.id, p.local.point(q.at) + p.local.direction(q.z) * s.high, Some(p.local.direction(q.z)))), None => { self.cables.lost.insert(*k); } },
                    None => { self.cables.lost.insert(*k); }
                }
            }
        }
        for (k, id, at, z) in to {
            if let Some(s) = self.doc.cables.get_mut(&k).and_then(|c| c.stop_mut(id)) && (s.p().dist(at) > 1e-6 || z.is_some_and(|z| s.w().is_some_and(|w| w.dist(z) > 1e-6))) {
                s.at = [at.x, at.y, at.z];
                if let Some(z) = z { let z = [z.x, z.y, z.z]; if s.way.is_some() { s.way = Some(z); } if s.up.is_some() { s.up = Some(z); } }
            }
        }
    }
}

impl Form { fn plate(&self) -> bool { self.material == app_doc::circuit::PLATE } }

impl Work {
    /// The shapes of all cables, after everything else on the stage.
    pub fn put_cables(&mut self) {
        let Some(a) = &mut self.asm else { return };
        a.cables.drawn.clear();
        a.fit_runs();
        if a.apart > 0.0 || a.explode || a.howto.is_some() { return; }
        let at = a.groups(self.clock);
        let held = a.cables.hand.is_some_and(|h| h.moved);
        let mut drawn = vec![];
        for (k, c) in &a.doc.cables {
            let Some(run) = a.cables.runs.get(k).filter(|_| !c.hide) else { continue };
            let line = run.line(&at);
            let from = self.scene.items.len();
            for (s, surface, _) in shapes(c, run, &line, &at) { self.scene.items.push(Item { surface, show_edges: false, ghost: held, ..Item::new(Arc::new(mesh(&s))) }); }
            drawn.push(Drawn { cable: *k, items: from..self.scene.items.len(), at: at.clone(), line });
        }
        a.cables.drawn = drawn;
        self.moved = true;
    }
    /// They follow what they are fastened to.
    pub fn cables_along(&mut self) {
        let Some(a) = &mut self.asm else { return };
        a.fit_runs();
        if a.cables.runs.is_empty() && !a.cables.drawn.is_empty() { self.show_cut(); return; }
        let away = a.apart > 0.0 || a.explode || a.howto.is_some();
        let some = a.doc.cables.iter().any(|(k, c)| !c.hide && a.cables.runs.contains_key(k));
        if some && away != a.cables.drawn.is_empty() { self.show_cut(); return; }
        if a.cables.drawn.is_empty() { return; }
        let at = a.groups(self.clock);
        let far = |x: &[Transform], y: &[Transform]| x.len() != y.len() || x.iter().zip(y).any(|(p, q)| [Vec3::ZERO, Vec3::X * 100.0, Vec3::Y * 100.0].iter().any(|v| p.point(*v).dist(q.point(*v)) > 1e-4));
        let todo: Vec<usize> = (0..a.cables.drawn.len()).filter(|i| far(&a.cables.drawn[*i].at, &at)).collect();
        if todo.is_empty() { return; }
        // each on its own, side by side: with many of them it would be too slow for the hand
        let (doc, runs, drawn) = (&a.doc, &a.cables.runs, &a.cables.drawn);
        let make = |i: usize| { let k = drawn[i].cable; let (c, run) = (doc.cables.get(&k)?, runs.get(&k)?); let line = run.line(&at); let m: Vec<_> = shapes(c, run, &line, &at).iter().map(|s| Arc::new(mesh(&s.0))).collect(); Some((i, line, m)) };
        let many = std::thread::available_parallelism().map_or(2, |n| n.get()).min(todo.len());
        let new: Vec<_> = if many < 2 { todo.iter().filter_map(|i| make(*i)).collect() } else { std::thread::scope(|s| { let l: Vec<_> = todo.chunks(todo.len().div_ceil(many)).map(|c| s.spawn(|| c.iter().filter_map(|i| make(*i)).collect::<Vec<_>>())).collect(); l.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect() }) };
        for (i, line, m) in new {
            let d = &mut a.cables.drawn[i];
            (d.line, d.at) = (line, at.clone());
            for (q, m) in self.scene.items[d.items.clone()].iter_mut().zip(m) { let (f, e) = (q.faces.clone(), q.edges.clone()); q.mesh = m; (q.faces, q.edges) = (f, e); }
        }
        self.moved = true;
    }
    /// The cable under a place of the window, if nothing stands before it.
    pub fn cable_under(&self, p: Pt) -> Option<u32> { let (x, y) = self.local(p); self.asm.as_ref()?.cables.of_item(self.scene.face(&self.eye(), x, y)?.item) }
    pub fn paint_cables(&mut self, t: crate::theme::T, at_once: bool) {
        let Some(a) = &self.asm else { return };
        for d in &a.cables.drawn {
            let is = |s: &On| *s == On::Cable(d.cable);
            let bad = a.cables.runs.get(&d.cable).is_some_and(|r| r.wrong.iter().any(Wrong::bad));
            let c = if a.sel.iter().any(is) { Some((t.blue, 0.42)) } else if a.hot.iter().any(is) { Some((t.blue, 0.24)) } else if bad { Some((t.orange, 0.5)) } else { None };
            for q in &mut self.scene.items[d.items.clone()] { let f = q.mesh.faces; q.faces.set((0..f).filter_map(|i| c.map(|(c, k)| (i, [c.0[0], c.0[1], c.0[2], k]))), at_once); }
        }
    }

    /// The place under the pointer where a cable could begin or end. `just` takes the very spot instead of a middle.
    fn end_under(&self, p: Pt, just: bool) -> Option<Stop> {
        let a = self.asm.as_ref()?;
        let ((x, y), eye) = (self.local(p), self.eye());
        // the edge of a hole or of a nozzle
        let round = self.scene.edge(&eye, x, y, 7.0, false).filter(|e| a.pieces.get(e.item).is_some_and(|q| q.is().shown.solid.body.edges().ok().and_then(|l| l.get(e.edge).map(|e| matches!(e.kind, EdgeKind::Circle { .. }))).unwrap_or(false)));
        let hit = self.scene.face(&eye, x, y);
        let (piece, what) = match (round, &hit) { (Some(e), _) => (e.item, What::Edge(e.edge)), (None, Some(f)) => (f.item, What::Face(f.face as usize)), _ => return None };
        let q = a.pieces.get(piece)?;
        let form = q.is();
        let near = hit.as_ref().map(|h| q.local.then(&a.doc.mech.world(q.comp).transform()).inverse().point(h.p));
        let list = places(form, what);
        let sits = if let What::Face(i) = what { form.shown.seen.faces.get(i).map(|f| f.sits) } else { None };
        let mut own = matches!(a.doc.of(q.comp), Of::Part(_));
        let (at, z, spot) = match sits {
            // a plug says itself where its cable goes in
            _ if let Some((at, out)) = form.mouth && !just => { own = false; (at, out, super::looms::PLUG) }
            Some(Sits::Plane { n, .. }) => {
                let What::Face(i) = what else { return None };
                let b = kern_math::Aabb3::from_points(form.shown.seen.mesh.triangles_of(i as u32).flatten());
                if !just && (b.size().norm() < PLUG || !form.plate() && matches!(a.doc.of(q.comp), Of::Part(_)) && form.material == app_doc::circuit::PARTS) { (list.first()?.at, n, 0) } else { (near?, n, FREE) }
            }
            // out of the end of a pipe or a bolt that is nearer
            Some(Sits::Cylinder { .. } | Sits::Cone { .. }) => { let near = near?; let l = list.iter().skip(1).min_by(|a, b| a.at.dist(near).total_cmp(&b.at.dist(near)))?; (l.at, l.z, l.n) }
            _ => { let l = list.first()?; (l.at, l.z, l.n) }
        };
        let held = list.first().and_then(|l| a.held(piece, what, l)).map(|h| h.grip).filter(|_| own).unwrap_or_default();
        let (at, z) = (q.local.point(at), q.local.direction(z));
        let name = if form.name.is_empty() || form.plate() || !(q.form.len() > 1) { a.name(q.comp).english().into() } else { form.name.clone().into() };
        Some(Stop { id: 0, on: q.comp.number(), at: [at.x, at.y, at.z], way: Some([z.x, z.y, z.z]), up: None, grip: Grip { spot, ..held }, high: 0.0, name, tie: None })
    }
    /// The place on something under the pointer where a cable of this thickness could lie.
    fn clip_under(&self, p: Pt, d: f64) -> Option<Stop> {
        let a = self.asm.as_ref()?;
        let (x, y) = self.local(p);
        let hit = self.scene.face(&self.eye(), x, y)?;
        let q = a.pieces.get(hit.item)?;
        let form = q.is();
        let to = q.local.then(&a.doc.mech.world(q.comp).transform());
        let ray = self.eye().ray(x, y);
        // out of the surface there: from the triangle that was hit
        let near = to.inverse();
        let n = form.shown.seen.mesh.ray(app_stage::Ray { o: near.point(ray.o), d: near.direction(ray.d) }, None)?.normal;
        let n = q.local.direction(n);
        let high = d / 2.0 + 0.1;
        let at = a.doc.mech.world(q.comp).transform().inverse().point(hit.p) + n * high;
        let own = matches!(a.doc.of(q.comp), Of::Part(_));
        let on = form.shown.solid.faces.get(hit.face as usize).map(|f| Pick::Face(*f)).filter(|_| own);
        Some(Stop { id: 0, on: q.comp.number(), at: [at.x, at.y, at.z], way: None, up: Some([n.x, n.y, n.z]), grip: Grip { body: own.then_some(form.shown.solid.id), on, spot: FREE, inner: vec![] }, high, name: String::new(), tie: None })
    }
    /// What of the picked cable is under the pointer.
    fn handle_under(&self, p: Pt) -> Option<(Handle, Vec3)> {
        let a = self.asm.as_ref()?;
        let c = a.doc.cables.get(&a.cable()?)?;
        let mut best: Option<(f32, Handle, Vec3)> = None;
        let mut look = |h: Handle, at: Vec3, near: f32| { let d = (self.seen_at(at) - p).len(); if d < near && best.is_none_or(|b| d < b.0) { best = Some((d, h, at)); } };
        for s in &c.stops { look(Handle::Stop(s.id), a.stop_at(s), NEAR); }
        if best.is_none() { for (i, at) in self.middles() { let mut look = |h: Handle, at: Vec3, near: f32| { let d = (self.seen_at(at) - p).len(); if d < near && best.is_none_or(|b| d < b.0) { best = Some((d, h, at)); } }; look(Handle::Between(i), at, NEAR); } }
        best.map(|b| (b.1, b.2))
    }
    /// The middle of each piece of the picked cable, where a new point can be pulled out.
    pub fn middles(&self) -> Vec<(usize, Vec3)> {
        let Some(a) = &self.asm else { return vec![] };
        let Some(k) = a.cable() else { return vec![] };
        let (Some(c), Some(l)) = (a.doc.cables.get(&k), a.cables.line(k)) else { return vec![] };
        // where along the line its points are
        let at: Vec<usize> = c.stops.iter().map(|s| { let p = a.stop_at(s); (0..l.len()).min_by(|x, y| l[*x].dist(p).total_cmp(&l[*y].dist(p))).unwrap_or(0) }).collect();
        at.windows(2).enumerate().filter(|(_, w)| w[1] > w[0] + 1).map(|(i, w)| { let q = &l[w[0]..=w[1]]; let half = app_cable::chain::length(q) / 2.0; (i, part(q, 0.0, half).last().copied().unwrap_or(q[0])) }).collect()
    }
}

/// Pairs of components that may overlap: they do not stop a joint that has no limits.
pub fn meant(doc: &app_doc::Assembly) -> BTreeSet<(CompId, CompId)> { doc.mech.joints().iter().filter(|j| matches!(j.kind, Kind::Screw { .. })).map(|j| (j.a.on, j.b.on)).chain(doc.meant.iter().map(|(a, b)| (CompId::new(*a), CompId::new(*b)))).collect() }

impl Asm {
    /// The bodies a cable has to keep clear of. What is hidden is still there.
    pub fn solids(&self) -> Vec<Solid> { self.pieces.iter().enumerate().filter(|(_, p)| !p.is().hide).map(|(tag, p)| Solid { comp: p.comp, at: p.local, skin: p.is().skin.clone(), sheet: p.is().shown.solid.body.sheet, tag }).collect() }
    /// Lays all cables here and now, for whoever can wait.
    pub fn lay_all(&mut self) { if let Some(r) = plan(&self.doc.mech, &self.doc.without().cables, &self.solids(), &meant(&self.doc), &self.cables.runs, &AtomicBool::new(false)) { (self.cables.runs, self.cables.of) = (r, order(&self.doc)); } }
    /// A component was taken out or came back among the others: the runs would follow a wrong one, or none. They are laid again.
    fn fit_runs(&mut self) { if !order(&self.doc).starts_with(&self.cables.of) { self.cables.runs.clear(); self.cables.of.clear(); self.cables.want = !self.doc.cables.is_empty(); } }
}
fn order(doc: &app_doc::Assembly) -> Vec<CompId> { doc.mech.components().iter().map(|c| c.id).collect() }

impl App {
    /// Something changed that a cable may feel.
    pub fn cables_soon(&mut self) { if let Some(a) = self.asm_mut() { a.fit_runs(); a.cables.want = !a.doc.cables.is_empty(); if a.doc.cables.is_empty() { a.cables.runs.clear(); } } }
    pub fn cables_tick(&mut self) {
        self.looms_tick();
        let ready = self.shapes_ready();
        let Some(w) = self.work_mut() else { return };
        let work = w.id;
        let Some(a) = &mut w.asm else { return };
        if !a.cables.want || !ready { return; }
        if a.cables.busy { a.cables.stop.store(true, Ordering::Relaxed); return; }
        (a.cables.want, a.cables.busy) = (false, true);
        a.cables.stop = Arc::default();
        a.cables.turn += 1;
        let (turn, stop) = (a.cables.turn, a.cables.stop.clone());
        // a run knows its components by their place among all, so those that are left out stay in the list
        let (mech, cables, solids, ok, before) = (a.doc.mech.clone(), a.doc.without().cables.clone(), a.solids(), meant(&a.doc), a.cables.runs.clone());
        let of = order(&a.doc);
        self.worker.later(move |_| { let r = plan(&mech, &cables, &solids, &ok, &before, &stop); move |a: &mut App| a.cables_laid(work, turn, of, r) });
    }
    fn cables_laid(&mut self, work: u32, turn: u64, of: Vec<CompId>, r: Option<BTreeMap<u32, Arc<Run>>>) {
        let t = self.t;
        let Some(w) = self.works.iter_mut().find(|w| w.id == work) else { return };
        let Some(a) = &mut w.asm else { return };
        if a.cables.turn != turn { return; }
        a.cables.busy = false;
        let Some(r) = r else { a.cables.want = true; return };
        (a.cables.runs, a.cables.of) = (r, of);
        w.show_cut();
        w.paint_asm(t, true);
        self.dirty = true;
    }
    pub fn cables_wait(&self) -> bool { self.asm().is_some_and(|a| a.cables.waits()) }

    // ---- making one ----
    pub fn cable_start(&mut self, sort: Sort) {
        self.close_howto();
        self.close_trial();
        self.asm_halt();
        self.close_stack();
        let t = self.t;
        let Some(a) = self.asm() else { return };
        if a.pieces.is_empty() { self.tell(say!("A cable begins at a part. Insert one first."), None); return; }
        self.close_fasten();
        self.close_norms();
        self.note_used("cable");
        if let Some(w) = self.work_mut() {
            if let Some(a) = &mut w.asm { (a.sel, a.hot, a.list, a.joining, a.want, a.swap) = (vec![], None, false, None, None, None); (a.apart, a.apart_to, a.explode) = (0.0, 0.0, false); a.cables.making = Some(Making { own: sort != Sort::Cable, sort, first: None, hot: None }); }
            w.stand();
            w.show_cut();
            w.paint_asm(t, false);
        }
        self.right = true;
        self.sized();
        self.dirty = true;
    }
    /// Another kind, while it is being put in.
    pub fn cable_sort(&mut self, sort: Sort) { if let Some(m) = self.asm_mut().and_then(|a| a.cables.making.as_mut()) { (m.sort, m.own) = (sort, true); self.dirty = true; } }
    pub fn cable_making(&self) -> bool { self.asm().is_some_and(|a| a.cables.making.is_some()) }
    pub fn cable_hover(&mut self, p: Pt, just: bool) -> bool {
        let t = self.t;
        let Some(w) = self.work_mut() else { return false };
        let making = w.asm.as_ref().is_some_and(|a| a.cables.making.is_some());
        if making {
            let hot = w.end_under(p, just);
            if let Some(m) = w.asm.as_mut().and_then(|a| a.cables.making.as_mut()) { m.hot = hot; }
            self.dirty = true;
            return true;
        }
        let h = w.handle_under(p).map(|h| h.0);
        let over = if h.is_some() { None } else { w.cable_under(p) };
        let Some(a) = &mut w.asm else { return false };
        let new = a.cables.hot != h;
        a.cables.hot = h;
        if h.is_some() || over.is_some() {
            let hot = over.map(On::Cable);
            if a.hot != hot { a.hot = hot; w.paint_asm(t, false); }
            self.dirty = true;
            return true;
        }
        if new { self.dirty = true; }
        false
    }
    pub fn cable_click(&mut self, p: Pt, just: bool) -> bool {
        if !self.cable_making() {
            if let Some((Handle::Stop(id), _)) = self.work().and_then(|w| w.handle_under(p)) { if let Some(a) = self.asm_mut() { a.cables.point = Some(id); } self.dirty = true; return true; }
            let Some(k) = self.work().and_then(|w| w.cable_under(p)) else { return false };
            self.asm_pick(Some(On::Cable(k)), false);
            return true;
        }
        self.cable_hover(p, just);
        let Some(m) = self.asm().and_then(|a| a.cables.making.clone()) else { return true };
        let Some(h) = m.hot else { return true };
        match m.first {
            None => { if let Some(m) = self.asm_mut().and_then(|a| a.cables.making.as_mut()) { if !m.own && h.grip.spot == super::looms::PLUG { m.sort = Sort::Bundle; } m.first = Some(h); } }
            Some(f) if f.on == h.on && f.p().dist(h.p()) < 0.5 => self.tell(say!("It begins there already. Click where it ends."), None),
            Some(f) => self.cable_between(m.sort, f, h),
        }
        self.dirty = true;
        true
    }
    /// Between two plugs it has the wires that the boards ask for.
    fn cable_between(&mut self, sort: Sort, a: Stop, b: Stop) {
        let boards = self.boards_in();
        let file = |s: &Stop| boards.iter().find(|q| q.0.number() == s.on && s.grip.spot == super::looms::PLUG).map(|q| (q.1.clone(), s.name.clone()));
        let (p, q) = (file(&a), file(&b));
        if !sort.wired() || p.is_none() && q.is_none() { return self.cable_make(sort, a, b, vec![]); }
        let id = self.here;
        self.worker.later(move |_| {
            let pins = |f: &Option<(std::path::PathBuf, String)>| f.as_ref().map_or_else(Vec::new, |(f, plug)| app_board::harness::pins(f, plug));
            let wires = wired(&a.name, &pins(&p), &b.name, &pins(&q));
            move |x: &mut App| if x.here == id && x.cable_making() { x.cable_make(sort, a, b, wires); }
        });
    }
    pub fn cable_make(&mut self, sort: Sort, a: Stop, b: Stop, wires: Vec<Wire>) {
        let last = self.last.cable.clone();
        let made = self.asm_edit(|d| {
            // what branches off is no thicker than what it comes from
            let main = [&a, &b].into_iter().filter_map(|s| d.cables.get(&s.tie?.0)).map(app_cable::plan::across).reduce(f64::min).filter(|m| *m < app_doc::cables::USUAL);
            let c = Cable { name: d.free_cable(sort.name()), stops: vec![Stop { id: 1, ..a }, Stop { id: 2, ..b }], d: last.iter().find(|l| l.0 == sort).map(|l| l.1).filter(|_| wires.is_empty()).or(main.filter(|_| wires.is_empty())).or(if sort.wired() { None } else { Some(6.0) }), wires, sort, ..Cable::default() };
            Ok(d.lay(c))
        });
        if let Some(a) = self.asm_mut() { a.cables.making = None; }
        if let Some(k) = made { self.asm_pick(Some(On::Cable(k)), false); }
        self.right = true;
        self.sized();
    }
    /// The next one of this kind is as thick as somebody wanted this one.
    pub fn cable_thick(&mut self, k: u32) { let Some((sort, Some(d))) = self.asm().and_then(|a| a.doc.cables.get(&k)).map(|c| (c.sort.clone(), c.d)) else { return }; self.last.cable.retain(|l| l.0 != sort); self.last.cable.push((sort, d)); }
    /// Makes something else of it. A name that only said what it was goes along.
    pub fn cable_becomes(&mut self, k: u32, s: Sort) {
        self.asm_edit(|d| {
            let c = d.cables.get(&k).ok_or(say!("This cable is not there any more"))?;
            let plain = c.name.strip_prefix(c.sort.name()).is_some_and(|r| r.is_empty() || r.trim().parse::<u32>().is_ok());
            let name = if plain && c.sort != s { d.free_cable(s.name()) } else { c.name.clone() };
            let c = d.cables.get_mut(&k).ok_or(say!("This cable is not there any more"))?;
            if c.d.is_none() && !s.wired() { c.d = Some(6.0); }
            (c.sort, c.name) = (s, name);
            Ok(())
        });
    }
    pub fn cable_edit(&mut self, k: u32, f: impl FnOnce(&mut Cable)) { self.asm_edit(|d| { f(d.cables.get_mut(&k).ok_or(say!("This cable is not there any more"))?); Ok(()) }); }

    // ---- pulling it ----
    pub fn cable_take(&mut self, p: Pt) -> bool {
        let Some(w) = self.work() else { return false };
        let Some(a) = &w.asm else { return false };
        if a.cables.making.is_some() || a.apart > 0.0 || a.play.is_some() || a.runs() { return false; }
        let Some(k) = a.cable() else { return false };
        // a point, the middle of a piece, or the cable itself anywhere
        let own = || { let (x, y) = w.local(p); let hit = w.scene.face(&w.eye(), x, y)?; if a.cables.of_item(hit.item)? != k { return None; } Some((Handle::Between(self.span_at(k, hit.p)?), hit.p)) };
        let Some((what, at)) = w.handle_under(p).or_else(own) else { return false };
        // where another one branches off is moved at that one
        if let Handle::Stop(id) = what && a.doc.cables.get(&k).and_then(|c| c.stop(id)).is_some_and(|s| s.tie.is_some()) { return false; }
        if let Some(a) = self.asm_mut() { a.glide = None; a.cables.hand = Some(Hand { cable: k, what, at, moved: false }); if let Handle::Stop(id) = what { a.cables.point = Some(id); } }
        self.grab = Some(Grab { turn: Turn::Orbit, pivot: Vec3::ZERO, moved: false, tool: true });
        self.still = true;
        true
    }
    /// Between which two points of a cable a place on it is.
    fn span_at(&self, k: u32, p: Vec3) -> Option<usize> {
        let a = self.asm()?;
        let (c, l) = (a.doc.cables.get(&k)?, a.cables.line(k)?);
        let near = |p: Vec3| (0..l.len()).min_by(|x, y| l[*x].dist(p).total_cmp(&l[*y].dist(p))).unwrap_or(0);
        let i = near(p);
        let at: Vec<usize> = c.stops.iter().map(|s| near(a.stop_at(s))).collect();
        Some(at.windows(2).position(|w| i >= w[0] && i <= w[1]).unwrap_or(0))
    }
    pub fn cable_holds(&self) -> bool { self.asm().is_some_and(|a| a.cables.hand.is_some()) }
    pub fn cable_pull(&mut self, p: Pt, free: bool) {
        let Some(mut h) = self.asm().and_then(|a| a.cables.hand) else { return };
        let Some(w) = self.work_mut() else { return };
        // while it is in the hand the pointer goes through the cables to what they could lie on
        if !h.moved { h.moved = true; if let Some(a) = &mut w.asm { a.cables.hand = Some(h); } w.show_cut(); }
        let Some(a) = &w.asm else { return };
        let Some(c) = a.doc.cables.get(&h.cable) else { return };
        let is_end = matches!(h.what, Handle::Stop(id) if c.is_end(id));
        let d = across(c);
        let new = if is_end { w.end_under(p, free) } else if free { None } else { w.clip_under(p, d) };
        let new = match new {
            Some(s) => s,
            None if is_end => return,
            None => {
                // nothing there: it hangs in the air, at the depth where it was taken
                let (x, y) = w.local(p);
                let eye = w.eye();
                let (ray, mid) = (eye.ray(x, y), eye.ray(f64::from(w.room.w) / 2.0, f64::from(w.room.h) / 2.0).d);
                let down = ray.d.dot(mid);
                if down.abs() < 1e-6 { return; }
                let at = ray.o + ray.d * ((h.at - ray.o).dot(mid) / down);
                let on = match h.what { Handle::Stop(id) => c.stop(id), Handle::Between(i) => c.stops.get(i) }.map_or(0, |s| s.on);
                let q = a.doc.mech.world(CompId::new(on)).transform().inverse().point(at);
                Stop { on, at: [q.x, q.y, q.z], ..Stop::default() }
            }
        };
        let what = h.what;
        let id = self.asm_change(|d| {
            let c = d.cables.get_mut(&h.cable).ok_or(say!("This cable is not there any more"))?;
            let id = match what {
                Handle::Stop(id) => { if let Some(s) = c.stop_mut(id) { let old = s.clone(); *s = Stop { id, name: if is_end { new.name.clone() } else { old.name }, ..new }; } id }
                Handle::Between(i) => { let id = c.free_id(); let i = (i + 1).min(c.stops.len() - 1); c.stops.insert(i, Stop { id, ..new }); id }
            };
            Ok(id)
        });
        if let Ok(id) = id { h.what = Handle::Stop(id); if let Some(a) = self.asm_mut() { a.cables.hand = Some(h); a.cables.point = Some(id); } }
        self.dirty = true;
    }
    pub fn cable_let_go(&mut self, stop: bool) {
        let Some(h) = self.asm_mut().and_then(|a| a.cables.hand.take()) else { return };
        if stop { self.asm_back(); } else if h.moved { self.settle(); }
        if h.moved { let t = self.t; if let Some(w) = self.work_mut() { w.show_cut(); w.paint_asm(t, true); } }
        self.dirty = true;
    }
    pub fn cable_drop_point(&mut self, k: u32, id: u32) {
        let Some(c) = self.asm().and_then(|a| a.doc.cables.get(&k)) else { return };
        if c.is_end(id) { return; }
        self.cable_edit(k, |c| c.stops.retain(|s| s.id != id));
        if let Some(a) = self.asm_mut() { a.cables.point = None; }
    }
    /// Deletes the picked cable, or first the point of it that is picked.
    pub fn cable_delete(&mut self) -> bool {
        let Some(k) = self.asm().and_then(Asm::cable) else { return false };
        let Some(c) = self.asm().and_then(|a| a.doc.cables.get(&k)) else { return false };
        if let Some(id) = self.asm().and_then(|a| a.cables.point) && !c.is_end(id) && c.stop(id).is_some() { self.cable_drop_point(k, id); return true; }
        let n = c.name.clone();
        self.asm_edit(|d| { d.cables.remove(&k); Ok(()) });
        self.tell_done(&say!("Deleted: {n}"));
        true
    }
    /// Takes the joints to where something is wrong, and looks at it.
    pub fn cable_show(&mut self, k: u32, i: usize) {
        let Some(run) = self.asm().and_then(|a| a.cables.runs.get(&k)).cloned() else { return };
        let Some(w) = run.wrong.get(i) else { return };
        let to = run.travel.values(w.spot);
        self.asm_glide(|d| { let mut m = app_cable::travel::home(&d.mech); for (v, t) in &to { m.go(*v, *t).map_err(|e| e.why)?; } d.mech = m; Ok(()) });
        let (now, ms) = (self.clock, self.flight());
        if let (Some(p), Some(q)) = (w.at, self.work_mut()) { let mut cam = q.scene.cam; cam.t = p; cam.h = cam.h.min(run.d * 14.0 + 30.0); q.fly(cam, now, ms); q.own_view = false; }
        self.asm_pick(Some(On::Cable(k)), false);
    }
}

impl App {
    /// From the search, also where no assembly is open.
    pub fn cable_find(&mut self, sort: Sort) { if self.asm().is_some() { self.cable_start(sort); } else { self.tell(say!("Cables and pipes run between the parts of an assembly"), Some((say!("New assembly"), crate::kit::act(|a| a.new_assembly(None))))); } }
}

/// One wire for each pin that is used, to the pin with the same net on the other side. Where the boards have no net in common the pins go one to one.
fn wired(a: &str, p: &[(String, String)], b: &str, q: &[(String, String)]) -> Vec<Wire> {
    let (from, to, turned) = if p.is_empty() { (q, p, true) } else { (p, q, false) };
    let same = from.iter().any(|f| !f.1.is_empty() && to.iter().any(|t| t.1 == f.1));
    let (mut free, mut out): (Vec<bool>, Vec<Wire>) = (vec![true; to.len()], vec![]);
    for (i, (pin, net)) in from.iter().enumerate() {
        let j = if same { to.iter().zip(&free).position(|(t, f)| *f && !net.is_empty() && t.1 == *net) } else { (i < to.len()).then_some(i) };
        // a pin that goes nowhere on both sides needs no wire
        let far = j.map(|j| to[j].1.as_str()).unwrap_or("");
        if net.is_empty() && far.is_empty() || j.is_none() && !to.is_empty() { continue; }
        if let Some(j) = j { free[j] = false; }
        let name = if net.is_empty() { far } else { net };
        let up = name.to_ascii_uppercase();
        let color = if up.contains("GND") || up == "VSS" { "BK" } else if (up.starts_with('+') || up.starts_with("VCC") || up.starts_with("VDD") || up.starts_with("VBAT") || up.starts_with("VBUS") || up.starts_with("VIN")) && !out.iter().any(|w| w.color == "RD") { "RD" } else { "" };
        let color = if color.is_empty() { let mut seen = out.clone(); seen.extend(["BK", "RD"].map(|c| Wire { color: c.into(), ..Wire::default() })); app_doc::cables::next_color(&seen) } else { color };
        let (one, two) = (format!("{} pin {pin}", if turned { b } else { a }), j.map_or(String::new(), |j| format!("{b} pin {}", to[j].0)));
        let (one, two) = if turned { (two, one) } else { (one, two) };
        out.push(Wire { name: name.to_string(), color: color.into(), from: one, to: two, ..Wire::default() });
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    fn pins(l: &[(&str, &str)]) -> Vec<(String, String)> { l.iter().map(|p| (p.0.into(), p.1.into())).collect() }
    #[test]
    fn wires_go_to_the_same_net() {
        let a = pins(&[("1", "GND"), ("2", "+5V"), ("3", "LED"), ("4", "")]);
        let say = |l: Vec<Wire>| l.iter().map(|w| format!("{} {} {}>{}", w.name, w.color, w.from, w.to)).collect::<Vec<_>>();
        // another order on the other board
        assert_eq!(say(wired("J1", &a, "J2", &pins(&[("1", "LED"), ("2", "GND"), ("3", "+5V")]))), ["GND BK J1 pin 1>J2 pin 2", "+5V RD J1 pin 2>J2 pin 3", "LED YE J1 pin 3>J2 pin 1"]);
        // nothing in common: one to one
        assert_eq!(say(wired("J1", &a, "J2", &pins(&[("1", "0V"), ("2", "5V"), ("3", "D"), ("4", "")]))).len(), 3);
        // only one of them is a plug of a board
        assert_eq!(say(wired("Motor", &[], "J2", &a)), ["GND BK >J2 pin 1", "+5V RD >J2 pin 2", "LED YE >J2 pin 3"]);
        assert!(wired("a", &[], "b", &[]).is_empty());
    }
}

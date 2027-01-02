//! A part that is open: its document, what the kernel made of it, how it stands on the stage, and what is picked.
use ecad_say::{Said, say};
use crate::theme::T;
use crate::sketch::Session;
use crate::cutting::{Cutting, Sliced};
use crate::tools::Tool;
use crate::variants::Table;
use crate::worker::{Reply, Shown};
use app_doc::names::{Body as Name, Edge, Face};
use app_doc::steps::{Does, On, Pick, Region};
use app_doc::pic::{Coat, Skin, Tint, Wear};
use app_doc::tables::material;
use app_doc::{Body, History, Part, Values};
use app_engine::{Built, Fix, Glimpse};
use app_stage::{Cam, Item, Look, Mesh, Paint, Scene, Surface};
use app_ui::geom::{Color, Pt, Rect, pt};
use kern_math::{Aabb3, Frame, Point3, Transform, Vec3};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// Something picked.
#[derive(Clone, Debug)]
pub enum Sel {
    Face(Face), Edge(Edge), Step(u32), Body(Name), Plane(On),
    /// A closed shape of a sketch, and a line of one.
    Shape(u32, Region), Line(u32, u32),
    /// A point, for a tool that goes by one.
    Spot(app_doc::steps::Spot3),
}
#[derive(Clone, Debug)]
pub struct Picked { pub what: Sel, /** Where it was clicked, for things to stand beside it. */ pub at: Option<Vec3> }

/// What undo goes back to. What was picked comes along but does not count as a change.
#[derive(Clone)]
pub struct Snap { pub part: Part, pub sel: Vec<Picked>, /** The assembly, where it is one. */ pub asm: Option<Arc<app_doc::Assembly>> }
impl PartialEq for Snap { fn eq(&self, o: &Self) -> bool { self.part == o.part && self.asm == o.asm } }

/// What the pointer is over.
#[derive(Clone, Debug)]
pub struct Under { pub what: Sel, pub at: Vec3, pub body: usize, pub face: Option<usize>, pub edge: Option<usize> }

/// What was looked at next to the window: whether the skin is closed, and where the material is thinnest.
#[derive(Clone, Debug, Default)]
pub struct Checks { pub closed: Option<bool>, pub thin: Option<(f64, Face, Vec3)> }

pub struct Flight { from: Cam, to: Cam, since: f64, ms: f64 }
impl Flight { pub fn end(&self) -> Cam { self.to } /** Everything has been moved: it goes on in the same way there. */ /** Shows `k` times as much. */ pub fn wider(&mut self, k: f64) { self.from.h *= k; self.to.h *= k; } pub fn shift(&mut self, by: Vec3) { (self.from.t, self.to.t) = (self.from.t + by, self.to.t + by); } }

/// Where all of a file will be, and its bodies so far with their places.
pub struct Early { pub reach: Aabb3, pub items: Vec<(Name, Arc<Mesh>, Transform)> }

pub struct Work {
    pub id: u32,
    /// Of an assembly only the name is used.
    pub part: Part,
    /// An assembly instead of a part, see `asm`.
    pub asm: Option<Box<crate::asm::Asm>>,
    /// The time as the window last told it.
    pub clock: f64,
    /// The assembly around it, while the part is worked on in its place there.
    pub within: Option<Box<crate::within::Within>>,
    /** Made for an assembly by itself, like a screw: it shows in no list and goes when nothing uses it. */ pub spare: bool,
    pub vals: Values,
    pub past: History<Snap>,
    /// Of an assembly: other parts that got a step together with one of its own, by how deep that one is, with how deep theirs is. They go back and forward as one.
    pub links: BTreeMap<usize, Vec<(u32, usize)>>, /** The same for a step that is still to come. */ pub with: Vec<(u32, usize)>, /** The same for the step that is open now: they go along when it ends. */ pub ties: Vec<(u32, usize)>,
    /// Counts the changes of the document, and which of them was ordered and built last.
    pub no: u64, pub asked: u64, pub have: u64,
    /// What is shown came from a quick build, or the last build was ordered as one.
    pub quick: bool, pub asked_quick: bool,
    pub built: Option<Arc<Built>>,
    pub shown: Vec<Shown>,
    /// The bodies of an assembly while it is asked what it stands: what each of `shown` is. See `bench`.
    pub bench: Vec<crate::stood::Stood>, pub benched: bool, /** Bodies on the stage that are out of the way for a while, so that one behind them can be seen. */ pub aside: Vec<usize>,
    /// What is there of a large file that is still being read. It is only looked at.
    pub early: Option<Early>,
    /// The bodies without the step in hand, to pick from.
    pub before: Vec<Shown>,
    /// The step in hand, which is built even when there is no time for others. 0 for none.
    pub hand: u32,
    /// When the document was changed last, and how long the last complete build took.
    pub touched: f64, pub took: f64,
    /// What would help the steps that do not work, tried out for this state of the document.
    pub mends: BTreeMap<u32, Vec<Fix>>, pub mends_of: u64,
    /// Nothing solid came out: what stands there is the last shape that did.
    pub pale: bool,
    /// One half steps back so that one sees what is made inside.
    pub opened: bool,
    /// What is picked shows only by its edges, so that one sees its colour.
    pub bare: bool,
    pub dull: Option<String>,
    pub sel: Vec<Picked>,
    /// Colours that a page lays under everything else: what, how much on the face and on its edges.
    pub marks: Vec<(Sel, Color, f32, f32)>, /** Lines of what is on the stage that are seams: body, line, colour. */ pub seams: Vec<(usize, usize, Color)>, /** The one under the pointer. */ pub hot_line: Option<(usize, usize)>,
    pub hot: Option<Under>,
    pub hot_step: Option<u32>,
    /// A plane of the list the pointer is over.
    pub hot_plane: Option<On>,
    pub tool: Option<Tool>,
    pub cut: Cutting,
    /// What the cut shows, while it is open.
    pub sliced: Option<Sliced>,
    /// The table of variants, and the other sizes beside this one.
    pub table: Table,
    /// Lines of threads that are only drawn. On the stage they come right after the bodies and the other sizes.
    pub coils: Vec<crate::coils::Coil>,
    pub sketch: Option<Session>,
    /// A form that is being shaped, and how it stands on the stage. That stays for a moment after it was left, until the solid is made.
    pub form: Option<crate::form::Session>, pub clay: Option<Item>,
    pub scene: Scene,
    /// The picture has to be made again.
    pub moved: bool,
    pub flight: Option<Flight>,
    /// The view is still the one the app chose, so it may follow the part.
    pub own_view: bool,
    /// What was found from the list at the left, and the way back.
    pub sight: crate::sight::Sight,
    pub room: Rect,
    /// Planes that show, and the centre of mass.
    pub planes: Vec<On>, pub heart: bool, /** Its moments of inertia. */ pub turning: crate::inertia::Turning, /** All boards as they are made, worked out once for every state. */ pub sawn: crate::wood::Sawn, /** What the bar of tools goes by. */ pub has: crate::table::Has,

    pub checks: Option<Checks>,
    /// Held while the bodies are weighed beside the window. That stops when it is gone.
    pub weighing: Option<Arc<()>>,
    /// Circuit boards in their cases, and the part of one that is pointed at in a list.
    /** What is drawn for boards that are parts: the body it is for, and which things on the stage. */ pub drawn: Vec<(usize, std::ops::Range<usize>)>,
    pub boards: Vec<crate::cases::Stand>, pub point: Option<u32>,
    /// A sheet that is shown flat in place of everything else.
    pub laid: Option<Laid>,
    /// The plate of a printer stands there instead of the part.
    pub bed: Option<Bed>,
    /// The lid of a case is lifted, and how far it is on its way.
    pub open: bool, pub lift: f32,
    /// The part as a script, and what was typed below it.
    pub code: crate::script::Code,
    /// How the part came to be, while that is shown.
    pub film: Option<crate::play::Film>,
    /// Base pictures that are read already.
    pub prints: crate::base::Prints,
    /// The runs of edges of a round that changes its size.
    pub known: crate::rounds::Known,
}

/// Room at the right that the view cube and its buttons take.
pub const TOOLS: Pt = pt(116.0, 272.0);

/// The thing on the stage that shows a sheet flat, and the room it takes.
#[derive(Clone, Copy, Debug)]
pub struct Laid { pub item: usize, pub reach: Aabb3, /** The upper and the lower tool of a press. */ pub tools: Option<[usize; 2]> }

/// Everything of the stage that was put aside while the part stands on the plate of a printer, see `print`.
pub struct Bed { pub items: Vec<Item>, cut: Option<app_stage::Cut>, mode: app_stage::Mode, floor: bool, edges: bool, cam: Cam, own_view: bool, /** What the view shows. */ pub reach: Aabb3, /** How much room it leaves at the right, in pixels, and all around, 1 = none. */ pub free: f64, /** And below. */ pub low: f64, pub pad: f64, /** What is written on the plate. */ pub words: Vec<[f32; 7]> }

/// What a material shows on the stage. The usual ones are tuned for it by hand.
pub fn surface(m: &str) -> Surface {
    let m = material(m);
    match m.look {
        Wear::Coat(Coat { skin: Skin::Blasted, .. }) => Surface { color: [0.80, 0.815, 0.838], metal: 0.58, rough: 0.40 },
        Wear::Coat(Coat { skin: Skin::Steel, .. }) => Surface { color: [0.66, 0.68, 0.71], metal: 0.72, rough: 0.34 },
        Wear::Coat(Coat { skin: Skin::Printed, tint: Tint::White }) => Surface { color: [0.93, 0.93, 0.92], metal: 0.0, rough: 0.62 },
        Wear::Coat(Coat { skin: Skin::Matte, tint: Tint::Grey }) => Surface { color: [0.30, 0.31, 0.335], metal: 0.0, rough: 0.78 },
        _ if m.id == "fr4" => Surface { color: [0.10, 0.34, 0.23], metal: 0.0, rough: 0.55 },
        w => crate::wear::on_stage(w, Surface { color: [0.0; 3], metal: 0.0, rough: 0.5 }),
    }
}
/// What a body shows: what was chosen for it, or else the look of its material.
pub fn shows(p: &Part, b: Name) -> Wear { p.look(b).wear().unwrap_or_else(|| material(p.material_of(b)).look) }
/// How a body looks: like its material, or as was chosen for it.
pub fn coat(p: &Part, b: Name) -> Surface { let s = surface(p.material_of(b)); p.look(b).wear().map_or(s, |w| crate::wear::on_stage(w, s)) }
/// The same on a thing of the stage, with the faces that look different.
pub fn put_on(i: &mut Item, p: &Part, s: &app_engine::Solid) {
    i.surface = coat(p, s.id);
    i.skins = crate::wear::skins(&crate::wear::faces_of(p, s), surface(p.material_of(s.id)));
}
fn glimpsed(p: &Part, n: Name, m: &Arc<Mesh>, at: Transform) -> Item { Item { place: at, surface: coat(p, n), visible: !p.look(n).hide, ghost: true, ..Item::new(m.clone()) } }
/// The little disc that stands for a body.
/// The pieces of a mould are told apart by their colours, on the stage and in the list.
pub fn dot_of(w: &Work, b: Name) -> Color { match w.mould_color(b) { Some(c) if w.part.look(b).wear().is_none() => Color([c[0], c[1], c[2], 1.0]), _ => swatch_of(&w.part, b) } }
pub fn swatch_of(p: &Part, b: Name) -> Color { p.look(b).wear().map_or_else(|| swatch(p.material_of(b)), crate::wear::dot) }
/// The little disc that stands for a material.
pub fn swatch(m: &str) -> Color { let c = surface(m).color; Color([c[0] * 0.92, c[1] * 0.92, c[2] * 0.92, 1.0]) }

pub fn vec(p: [f64; 3]) -> Vec3 { Vec3::new(p[0], p[1], p[2]) }

impl Work {
    /// Something solid is there, not only surfaces: what a printer or a milling machine can make.
    pub fn massive(&self) -> bool { self.shown.iter().any(|s| !s.solid.body.sheet) }
    pub fn new(id: u32, part: Part) -> Self {
        let empty = part.steps.is_empty();
        let mut scene = Scene::default();
        scene.cam = Cam { yaw: -62f64.to_radians(), pitch: if empty { 28f64 } else { 38.0 }.to_radians(), ..Cam::default() };
        Self {
            id, asm: None, opened: false, within: None, clock: 0.0, spare: false, vals: part.values(), part, past: History::default(), links: BTreeMap::new(), with: vec![], ties: vec![], no: 1, asked: 0, have: 0, quick: false, asked_quick: false, built: None, shown: vec![], early: None, before: vec![], hand: 0, touched: 0.0, took: 0.0, mends: BTreeMap::new(), mends_of: 0, pale: false, bare: false, dull: None,
            sel: vec![], marks: vec![], seams: vec![], hot_line: None, hot: None, hot_step: None, hot_plane: None, tool: None, form: None, clay: None, sawn: Default::default(), known: Default::default(), turning: Default::default(), film: None, prints: vec![], drawn: vec![], boards: vec![], point: None, laid: None, bed: None, bench: vec![], benched: false, aside: vec![], open: false, lift: 0.0, code: Default::default(), cut: Cutting::default(), sliced: None, table: Table::default(), coils: vec![], sketch: None, scene, moved: true, flight: None, own_view: true, sight: Default::default(), room: Rect::default(), planes: if empty { vec![On::Top, On::Front, On::Right] } else { vec![] }, heart: false, has: Default::default(), checks: None, weighing: None,
        }
    }

    /// The step that has just ended is now the newest: what was to come after it is gone, and what was changed in other parts along with it goes by it.
    pub fn tie(&mut self) { let d = self.past.depth(); self.links.retain(|k, _| *k < d); if !self.ties.is_empty() { self.links.insert(d, std::mem::take(&mut self.ties)); } }
    pub fn mark(&self) -> Snap { Snap { part: self.part.clone(), sel: self.sel.clone(), asm: self.asm.as_ref().map(|a| Arc::new(a.doc.clone())) } }
    /// Call after every change of the document.
    pub fn changed(&mut self) { self.no += 1; self.vals = self.part.values(); self.rows_changed(); self.moved = true; }

    // ---- what the kernel made ----

    pub fn bounds(&self) -> Aabb3 { if let Some(a) = &self.asm { return if a.apart > 0.0 { self.scene.bounds() } else if a.howto.is_some() { a.bounds(None).union(self.scene.bounds()) } else { a.bounds(None) }; } self.shown.iter().filter(|s| !self.part.look(s.solid.id).hide).fold(Aabb3::EMPTY, |b, s| b.union(s.seen.mesh.bounds)) }
    /// What a view shows when it shows everything.
    pub fn whole(&self) -> Aabb3 {
        if let Some(b) = &self.bed { return b.reach; }
        if let Some(l) = &self.laid { return l.reach; }
        let mut b = self.bounds();
        if let Some(q) = &self.built { for f in q.flats.values() { for l in f.plan.lines.iter() { for p in l.1.trace(0.0, 1.0) { b = b.include(f.frame.to_world(Vec3::new(p.x, p.y, 0.0))); } } } }
        for p in self.image_corners() { b = b.include(p); }
        if let Some(q) = &self.built { for (id, l) in &q.trails { if self.part.step(*id).is_some_and(|s| crate::bars::is_net(&s.does)) { for p in l.iter().flat_map(|l| &l.1) { b = b.include(*p); } } } }
        if let Some(c) = &self.clay { b = b.union(c.bounds()); }
        // what stands around it belongs into the view, but a screw in a large machine does not vanish in it
        let near = self.near_bounds();
        if b.is_empty() { b = near; } else if !near.is_empty() {
            let (c, r) = (b.center(), b.size().norm() * 2.0);
            let far = Aabb3 { min: c - Vec3::new(r, r, r), max: c + Vec3::new(r, r, r) };
            let cut = |f: fn(f64, f64) -> f64, a: Vec3, b: Vec3| Vec3::new(f(a.x, b.x), f(a.y, b.y), f(a.z, b.z));
            let seen = Aabb3 { min: cut(f64::max, near.min, far.min), max: cut(f64::min, near.max, far.max) };
            if seen.min.x <= seen.max.x && seen.min.y <= seen.max.y && seen.min.z <= seen.max.z { b = b.union(seen); }
        }
        if let Some(e) = &self.early { b = b.union(e.reach); }
        if b.is_empty() { Aabb3 { min: Vec3::new(-70.0, -70.0, -30.0), max: Vec3::new(70.0, 70.0, 40.0) } } else { b }
    }

    /// The same with the other sizes beside it, and with the plane that is being placed, which may lie far from all else.
    pub fn in_view(&self) -> Aabb3 {
        if let Some(b) = &self.bed { return b.reach; }
        let mut b = self.boxes_beside().fold(self.whole(), |b, s| b.union(s.1));
        if !b.is_empty() { b.max.z += self.lid_room(); b = b.union(self.open_reach()); }
        let Some(id) = self.tool.as_ref().and_then(|t| t.step) else { return b };
        if let Some(p) = self.built.as_ref().and_then(|q| q.dots.get(&id)) { return b.include(*p); }
        if !matches!(self.part.step(id).map(|s| &s.does), Some(Does::Plane(_))) { return b; }
        let on = On::Plane(id);
        let Some(f) = self.frame(&on) else { return b };
        let (h, c) = (self.plane_half(), self.plane_middle(&on, &f));
        [(-h, -h), (h, -h), (h, h), (-h, h)].iter().fold(b, |b, q| b.include(f.to_world(Vec3::new(c.x + q.0, c.y + q.1, 0.0))))
    }

    /// Takes a finished build. `false` if the document has gone on since.
    pub fn take(&mut self, r: Reply, t: T) -> bool {
        let looked = self.early.take().is_some();
        self.have = r.no;
        self.quick = r.quick && r.built.steps.iter().any(|s| s.is == app_engine::Is::Skipped);
        let fresh = r.no == self.no;
        self.film_off(t);
        if fresh { r.built.refresh(&mut self.part); }
        let was = self.shown.len();
        let begun = self.built.as_ref().is_some_and(|b| !b.steps.is_empty());
        self.pale = r.shown.is_empty() && r.built.failed() > 0 && was > 0;
        self.dull = r.dull;
        let first = self.built.is_none();
        self.built = Some(r.built);
        if !self.pale { self.shown = r.shown; }
        self.before = r.before;
        // the planes help to begin. The first step takes their place, tools that need one show them, and they come back when nothing is left.
        let has = self.built.as_ref().is_some_and(|b| !b.steps.is_empty());
        if self.form.is_none() && !self.quick { self.clay = None; }
        if !begun && has { self.planes.clear(); }
        if begun && !has { self.planes = vec![On::Top, On::Front, On::Right]; }
        self.dress(t);
        // what was picked is found again by its name, wherever it is now
        if !self.quick {
            let mut sel = std::mem::take(&mut self.sel);
            sel.retain_mut(|p| match &mut p.what { Sel::Face(f) if f.is_beside() => self.beside_name(f.step).is_some(), Sel::Edge(e) if e.is_beside() => self.beside_name(e.a.step).is_some(), Sel::Face(f) => self.find_face(f).map(|(b, i)| *f = self.shown[b].solid.faces[i]).is_some(), Sel::Edge(e) => self.find_edge(e).and_then(|(b, i)| self.edge_name(b, i)).map(|n| *e = n).is_some(), Sel::Step(id) | Sel::Shape(id, _) | Sel::Line(id, _) => self.part.step(*id).is_some(), Sel::Body(b) => self.shown.iter().any(|s| s.solid.id == *b), Sel::Plane(_) => true, Sel::Spot(_) => false });
            self.sel = sel;
        }
        self.hot = None;
        self.paint(t, true);
        if self.own_view && self.room.w > 0.0 {
            // the room was only about right while the file was read: the view goes over without a jump
            if looked { let c = self.scene.cam; self.fly(self.best(c.yaw, c.pitch, c.fov), self.clock, 300.0); } else { self.fit(first || was == 0); }
        }
        fresh
    }

    /// Shows what is ready of a large file while the rest is being read. The view shows all the room that it will take from the start.
    pub fn glimpse(&mut self, all: Vec<Glimpse>, t: T) {
        if !self.shown.is_empty() || self.asm.is_some() || self.film.is_some() || self.bed.is_some() { return; }
        for g in all {
            match g {
                Glimpse::All(reach) => { self.early = Some(Early { reach, items: vec![] }); if self.own_view && self.room.w > 0.0 { self.fit(true); } }
                Glimpse::Body(seen, places) => {
                    let Some(e) = &mut self.early else { continue };
                    let from = e.items.len();
                    e.items.extend(places.into_iter().map(|(n, at)| (n, seen.mesh.clone(), at)));
                    let new: Vec<Item> = e.items[from..].iter().map(|(n, m, at)| glimpsed(&self.part, *n, m, *at)).collect();
                    self.scene.items.extend(new);
                }
            }
        }
        self.scene.look = if t.dark { Look::DARK } else { Look::LIGHT };
        self.moved = true;
    }

    /// The bodies on the stage, with their materials. Colours laid over them stay where the shape is the same.
    pub fn dress(&mut self, t: T) {
        if self.mounts().is_some() { self.dress_asm(t); return; }
        if self.film.is_some() || self.bed.is_some() { return; }
        self.near_ink(t.ink2.0);
        self.laid = None;
        self.near_gone();
        let mut old = std::mem::take(&mut self.scene.items);
        for s in &self.shown {
            let i = old.iter().position(|i| i.mesh.id == s.seen.mesh.id);
            let mut i = i.map_or_else(|| Item::new(s.seen.mesh.clone()), |i| old.swap_remove(i));
            (i.place, i.veil, i.cap) = (kern_math::Transform::IDENTITY, false, !s.solid.body.sheet);
            if let (Some(a), Some(p)) = (&self.asm, self.bench.get(self.scene.items.len()).and_then(|b| self.asm.as_ref()?.pieces.get(b.piece))) {
                i.surface = a.worn(p).0.map_or(p.is().surface, |w| crate::wear::on_stage(w, p.is().surface));
                i.skins.clone_from(&p.is().skins);
                crate::wear::see_through(&mut i, a.seen_as(p), self.cut.open);
            } else {
                put_on(&mut i, &self.part, &s.solid);
                if let Some(c) = self.mould_color(s.solid.id) && self.part.look(s.solid.id).wear().is_none() { i.surface = Surface { color: c, metal: 0.0, rough: 0.55 }; }
                crate::wear::see_through(&mut i, shows(&self.part, s.solid.id), self.cut.open);
            }
            i.visible = !self.part.look(s.solid.id).hide && !self.aside.contains(&self.scene.items.len());
            (i.alpha, i.alpha_goal, i.ghost) = if self.pale { (0.26, 0.26, true) } else { (1.0, 1.0, false) };
            if self.pale { (i.surface, i.skins) = (Surface { color: [0.62, 0.65, 0.70], metal: 0.0, rough: 0.9 }, None); }
            // behind a drawing the finished part steps back
            i.edge_alpha = if self.sketch.is_some() { 0.55 } else { 1.0 };
            // a form that is shaped comes first, for the eye and for the pointer
            i.faint = self.form.is_some();
            self.scene.items.push(i);
        }
        self.scene.look = if t.dark { Look::DARK } else { Look::LIGHT };
        self.moved = true;
        self.put_beside();
        self.put_boards();
        self.wind();
        if self.cut.open { self.show_cut(); }
        // at the end, where nothing counts on them
        if let Some(c) = &self.clay { let k = old.iter().position(|i| i.mesh.id == c.mesh.id); self.scene.items.push(k.map_or_else(|| c.clone(), |k| Item { ghost: c.ghost, show_edges: c.show_edges, edge_alpha: c.edge_alpha, ..old.swap_remove(k) })); }
        if let Some(e) = &self.early { let new: Vec<Item> = e.items.iter().map(|(n, m, at)| glimpsed(&self.part, *n, m, *at)).collect(); self.scene.items.extend(new); }
        self.put_near();
    }

    /// The stage is emptied for the plate of a printer.
    pub fn lay_bed(&mut self) {
        if self.bed.is_some() { return; }
        let s = &mut self.scene;
        self.bed = Some(Bed { items: std::mem::take(&mut s.items), cut: s.cut.take(), mode: s.mode, floor: s.floor, edges: s.edges, cam: self.flight.take().map_or(s.cam, |f| f.to), own_view: self.own_view, reach: Aabb3::EMPTY, free: 0.0, low: 0.0, pad: 1.0, words: vec![] });
        (s.mode, s.floor, s.edges) = (app_stage::Mode::Normal, true, true);
        self.moved = true;
    }
    /// The part comes back as it stood.
    pub fn clear_bed(&mut self, t: T) {
        let Some(b) = self.bed.take() else { return };
        let s = &mut self.scene;
        (s.items, s.cut, s.mode, s.floor, s.edges, s.cam) = (b.items, b.cut, b.mode, b.floor, b.edges, b.cam);
        (self.flight, self.own_view, self.moved) = (None, b.own_view, true);
        self.dress(t);
        self.paint(t, true);
    }

    // ---- finding ----

    pub fn nearest(&self, near: [f64; 3], it: impl Iterator<Item = ((usize, usize), Vec3)>) -> Option<(usize, usize)> { it.min_by(|a, b| a.1.dist(vec(near)).total_cmp(&b.1.dist(vec(near)))).map(|a| a.0) }
    pub fn find_face(&self, f: &Face) -> Option<(usize, usize)> { self.nearest(f.near, self.shown.iter().enumerate().flat_map(|(b, s)| s.solid.faces.iter().enumerate().filter(|(_, g)| *g == f).map(move |(i, g)| ((b, i), vec(g.near))))) }
    pub fn find_edge(&self, e: &Edge) -> Option<(usize, usize)> {
        self.nearest(e.near, self.shown.iter().enumerate().flat_map(|(b, s)| {
            let names = &s.solid.faces;
            s.solid.body.edges().unwrap_or_default().iter().enumerate().filter(move |(_, q)| { let (Some(a), Some(b)) = (names.get(q.faces[0]), names.get(q.faces[1])) else { return false }; (*a == e.a && *b == e.b) || (*a == e.b && *b == e.a) }).map(move |(i, q)| ((b, i), q.mid))
        }))
    }
    pub fn edge_name(&self, body: usize, edge: usize) -> Option<Edge> { match app_engine::pick_edge(&self.shown.get(body)?.solid, edge) { Some(Pick::Edge(e)) => Some(e), _ => None } }
    /// All edges that run on from this one without a corner.
    pub fn chain(&self, body: usize, edge: usize) -> Vec<usize> { let Some(c) = self.shown.get(body).map(|s| &s.chains) else { return vec![] }; let Some(k) = c.get(edge) else { return vec![] }; c.iter().enumerate().filter(|(_, x)| *x == k).map(|x| x.0).collect() }

    pub fn same(&self, a: &Sel, b: &Sel) -> bool {
        match (a, b) {
            (Sel::Face(a), Sel::Face(b)) => a == b && vec(a.near).dist(vec(b.near)) < 1e-3,
            (Sel::Edge(a), Sel::Edge(b)) => a == b || match (self.find_edge(a), self.find_edge(b)) { (Some(x), Some(y)) => x.0 == y.0 && self.shown[x.0].chains[x.1] == self.shown[y.0].chains[y.1], _ => false },
            (Sel::Step(a), Sel::Step(b)) => a == b, (Sel::Body(a), Sel::Body(b)) => a == b, (Sel::Plane(a), Sel::Plane(b)) => a == b, (Sel::Shape(a, r), Sel::Shape(b, s)) => a == b && r.lines == s.lines, (Sel::Line(a, i), Sel::Line(b, j)) => a == b && i == j, (Sel::Spot(a), Sel::Spot(b)) => a == b,
            _ => false,
        }
    }

    /// Picks something, or adds it to what is picked, or lets go of it.
    pub fn pick(&mut self, p: Option<Picked>, add: bool) {
        match p {
            None => if !add { self.sel.clear(); },
            Some(p) if add && !matches!(p.what, Sel::Plane(_)) => {
                let i = self.sel.iter().position(|q| self.same(&q.what, &p.what));
                if let Some(i) = i { self.sel.remove(i); } else { self.sel.retain(|q| !matches!(q.what, Sel::Step(_) | Sel::Plane(_))); self.sel.push(p); }
            }
            Some(p) => self.sel = vec![p],
        }
    }
    pub fn one(&self) -> Option<&Picked> { if let [p] = &self.sel[..] { Some(p) } else { None } }
    pub fn step_picked(&self) -> Option<u32> { if let Some(Picked { what: Sel::Step(id), .. }) = self.one() { Some(*id) } else { None } }

    /// The step a face or an edge belongs to. An edge belongs to the later of its two faces.
    pub fn made_by(&self, s: &Sel) -> Option<u32> {
        match s {
            Sel::Face(f) => Some(f.step), Sel::Step(id) => Some(*id), Sel::Body(b) => Some(b.step),
            Sel::Edge(e) => [e.a.step, e.b.step].into_iter().max_by_key(|s| self.part.index(*s)),
            Sel::Plane(On::Plane(id)) | Sel::Shape(id, _) | Sel::Line(id, _) => Some(*id), Sel::Plane(_) | Sel::Spot(_) => None,
        }.filter(|id| self.part.step(*id).is_some())
    }

    // ---- the pointer ----

    pub fn eye(&self) -> app_stage::Eye { self.scene.eye(self.room.w as f64, self.room.h as f64) }
    pub fn local(&self, p: Pt) -> (f64, f64) { ((p.x - self.room.x) as f64, (p.y - self.room.y) as f64) }
    pub fn under(&self, p: Pt, edges: bool, smooth: bool) -> Option<Under> {
        if self.pale || self.film.is_some() || self.mounts().is_some() || self.bed.is_some() { return None; }
        let ((x, y), eye) = (self.local(p), self.eye());
        if edges && let Some(e) = self.scene.edge(&eye, x, y, 7.0, smooth) && let Some(n) = self.edge_name(e.item, e.edge) { return Some(Under { what: Sel::Edge(n), at: e.p, body: e.item, face: None, edge: Some(e.edge) }); }
        let f = self.scene.face(&eye, x, y)?;
        let name = *self.shown.get(f.item)?.solid.faces.get(f.face as usize)?;
        Some(Under { what: Sel::Face(name), at: f.p, body: f.item, face: Some(f.face as usize), edge: None })
    }
    /// The line under the pointer, smooth ones too, also those that are no edge of the body.
    pub fn under_line(&self, p: Pt) -> Option<(usize, usize, Vec3)> {
        if self.pale || self.film.is_some() || self.asm.is_some() || self.bed.is_some() { return None; }
        let ((x, y), eye) = (self.local(p), self.eye());
        self.scene.edge(&eye, x, y, 7.0, true).filter(|e| e.item < self.shown.len()).map(|e| (e.item, e.edge, e.p))
    }
    /// Where a place shows in the window.
    /// Where a point stands on the screen. What else is on the stage only decides how deep the picture reaches, so nobody asks for it here:
    /// this is called for thousands of points of one picture.
    pub fn seen_at(&self, p: Vec3) -> Pt { let (x, y, _) = self.scene.cam.eye(self.room.w as f64, self.room.h as f64, kern_math::Aabb3::from_points([])).project(p); pt(self.room.x + x as f32, self.room.y + y as f32) }

    // ---- the view ----

    pub fn fly(&mut self, to: Cam, now: f64, ms: f64) { if ms <= 0.0 { self.scene.cam = to; self.flight = None; } else { self.flight = Some(Flight { from: self.scene.cam, to, since: now, ms }); } self.moved = true; }
    /// Where the view will be when it has arrived.
    pub fn flight_end(&self) -> Cam { self.flight.as_ref().map_or(self.scene.cam, |f| f.to) }
    /// The camera from which everything is seen beside the view tools.
    pub fn best(&self, yaw: f64, pitch: f64, fov: f64) -> Cam {
        let (b, w, h) = (self.in_view(), self.room.w as f64, self.room.h as f64);
        // whoever lost the ground under their feet gets it back with every view that is chosen
        let from = Cam { yaw, pitch, fov, roll: 0.0, ..self.scene.cam };
        if let Some(q) = &self.bed { return from.fit(b, w, h, [0.0, 0.0, q.free, q.low], q.pad); }
        // the bar with the steps stands on the stage
        let low = if self.asm.as_ref().is_some_and(|a| a.howto.is_some()) { 64.0 } else { 0.0 };
        let mut free = 0.0;
        let mut cam = from.fit(b, w, h, [0.0, 0.0, 0.0, low], 1.28);
        // nothing of the part may lie behind the cube and its buttons
        for _ in 0..4 {
            let eye = cam.eye(w, h, b);
            let past = |p: Vec3| { let (x, y, _) = eye.project(p); if y < TOOLS.y as f64 { x - (w - TOOLS.x as f64) } else { 0.0 } };
            // (a whole machine has millions of these points)
            let mut over = if self.laid.is_some() { 0.0 } else { self.shown.par_iter().map(|s| s.seen.mesh.edges.iter().flat_map(|e| &e.pts).fold(0.0, |m: f64, p| m.max(past(*p)))).reduce(|| 0.0, f64::max) };
            if self.asm.is_some() || self.laid.is_some() {
                for i in self.scene.items.iter().filter(|i| i.visible && !i.ghost) {
                    // what lies wholly beside them with its box does so with every point
                    let (mut right, mut up) = (f64::NEG_INFINITY, f64::INFINITY);
                    for p in app_stage::corners(i.bounds()) { let (x, y, _) = eye.project(p); (right, up) = (right.max(x), up.min(y)); }
                    if up >= TOOLS.y as f64 || right - (w - TOOLS.x as f64) <= over { continue; }
                    for e in &i.mesh.edges { for p in &e.pts { over = over.max(past(i.place.point(*p))); } }
                }
            }
            let mut look = |p: Vec3| over = over.max(past(p));
            for (_, b) in self.boxes_beside() { for i in 0..8 { let f = |k: usize, a: f64, b: f64| if i >> k & 1 == 0 { a } else { b }; look(Vec3::new(f(0, b.min.x, b.max.x), f(1, b.min.y, b.max.y), f(2, b.min.z, b.max.z))); } }
            if over <= 0.0 { break; }
            free += over + 3.0;
            cam = from.fit(b, w, h, [0.0, 0.0, free, low], 1.28);
        }
        cam
    }
    pub fn fit(&mut self, at_once: bool) {
        let c = self.flight.as_ref().map_or(self.scene.cam, |f| f.to);
        let to = self.best(c.yaw, c.pitch, c.fov);
        if at_once { self.scene.cam = to; self.flight = None; } else if (to.h - c.h).abs() > c.h * 1e-3 || to.t.dist(c.t) > c.h * 1e-3 { self.scene.cam = to; }
        self.own_view = true;
        self.moved = true;
    }
    /// Lets the view and the colours go on. True while something still moves.
    pub fn step(&mut self, now: f64, ms: f64) -> bool {
        self.clock = now;
        let mut busy = self.scene.step(ms as f32) | self.film_step(ms) | self.lift_step(ms);
        if let Some(f) = &self.flight {
            let t = ((now - f.since) / f.ms).clamp(0.0, 1.0);
            self.scene.cam = f.from.toward(&f.to, t);
            if t >= 1.0 { self.scene.cam = f.to; self.flight = None; }
            busy = true;
        }
        if busy { self.moved = true; }
        busy
    }

    // ---- colours: blue is this one, orange goes away, red does not work ----

    pub fn paint(&mut self, t: T, at_once: bool) {
        if self.mounts().is_some() { self.paint_asm(t, at_once); return; }
        if self.film.is_some() || self.bed.is_some() { return; }
        let n = self.shown.len().min(self.scene.items.len());
        let mut faces: Vec<Vec<[f32; 4]>> = self.shown.iter().map(|s| vec![[0.0; 4]; s.seen.mesh.faces]).collect();
        let mut edges: Vec<Vec<[f32; 4]>> = self.shown.iter().enumerate().map(|(i, s)| vec![[0.0; 4]; s.seen.mesh.edges.len().max(self.scene.items.get(i).map_or(0, |i| i.mesh.edges.len()))]).collect();
        let put = |v: &mut [f32; 4], c: Color, a: f32| if v[3] < a { *v = [c.0[0], c.0[1], c.0[2], a]; };
        let mut lay = |w: &Work, s: &Sel, c: Color, a: f32, b: f32| match s {
            Sel::Face(f) => if let Some((k, i)) = w.find_face(f) {
                put(&mut faces[k][i], c, a);
                // the edges it got from its own step; those that others cut into it belong to them
                let own = |q: &u32| w.shown[k].solid.faces.get(*q as usize).is_some_and(|g| w.bare || g.step == f.step);
                for (j, e) in w.shown[k].seen.mesh.edges.iter().enumerate() { if e.sharp && e.faces.contains(&(i as u32)) && e.faces.iter().all(own) { put(&mut edges[k][j], c, b); } }
            },
            Sel::Edge(e) => if let Some((k, i)) = w.find_edge(e) { for j in w.chain(k, i) { put(&mut edges[k][j], c, 1.0f32.min(b * 1.34)); } },
            Sel::Body(n) => if let Some(k) = w.shown.iter().position(|s| s.solid.id == *n) { faces[k].iter_mut().for_each(|v| put(v, c, a)); edges[k].iter_mut().for_each(|v| put(v, c, b)); },
            Sel::Step(id) => {
                // a sketch shows by what was made of it
                let kids: HashSet<u32> = if matches!(w.part.step(*id).map(|s| &s.does), Some(Does::Sketch(_))) { w.part.users(*id).into_iter().collect() } else { HashSet::new() };
                for (k, s) in w.shown.iter().enumerate() {
                    let of: Vec<f32> = s.solid.faces.iter().map(|f| if f.step == *id { 1.0 } else if kids.contains(&f.step) { 0.5 } else { 0.0 }).collect();
                    for (i, k2) in of.iter().enumerate() { if *k2 > 0.0 { put(&mut faces[k][i], c, a * k2); } }
                    for (j, e) in s.seen.mesh.edges.iter().enumerate() { let k2 = e.faces.iter().map(|f| of.get(*f as usize).copied().unwrap_or(0.0)).fold(0.0, f32::max); if e.sharp && k2 > 0.0 { put(&mut edges[k][j], c, b * k2); } }
                }
            }
            Sel::Plane(_) | Sel::Shape(..) | Sel::Line(..) | Sel::Spot(_) => {}
        };
        for (s, c, a, b) in &self.marks { lay(self, s, *c, *a, *b); }
        // what the case has for the part that is pointed at
        if let Some(no) = self.point { for f in self.shown.iter().flat_map(|s| s.solid.faces.iter()) { if f.copy >= 64 && f.copy / 64 == no && self.case_of(f.step).is_some() { lay(self, &Sel::Face(*f), t.blue, 0.55, 1.0); } } }
        for p in &self.sel { lay(self, &p.what, t.blue, if self.bare { 0.0 } else { 0.42 }, 1.0); }
        if let Some(id) = self.hot_step { lay(self, &Sel::Step(id), t.blue, 0.30, 0.7); }
        let dot = self.tool.as_ref().and_then(|x| x.dot(t)).unwrap_or(t.blue);
        if let Some(h) = &self.hot { lay(self, &h.what, dot, 0.22, 0.75); }
        if let Some(tool) = &self.tool { for (s, c, a, b) in tool.paint(self, t) { lay(self, &s, c, a, b); } }
        for (b, e, c) in &self.seams { if let Some(v) = edges.get_mut(*b).and_then(|l| l.get_mut(*e)) { *v = [c.0[0], c.0[1], c.0[2], 1.0]; } }
        if let Some((b, e)) = self.hot_line && let Some(v) = edges.get_mut(b).and_then(|l| l.get_mut(e)) { *v = [t.blue.0[0], t.blue.0[1], t.blue.0[2], 1.0]; }
        let set = |p: &mut Paint, v: Vec<[f32; 4]>| p.set(v.into_iter().enumerate().filter(|c| c.1[3] > 0.0), at_once);
        for (i, (f, e)) in faces.into_iter().zip(edges).enumerate().take(n) { set(&mut self.scene.items[i].faces, f); set(&mut self.scene.items[i].edges, e); }
        // projected lines that are picked, pointed at or in hand
        let hand = self.tool.as_ref().and_then(|x| x.step);
        let hot = |id: u32| hand == Some(id) || self.hot_step == Some(id) || self.sel.iter().map(|p| &p.what).chain(self.hot.iter().map(|h| &h.what)).any(|s| matches!(s, Sel::Step(k) if *k == id));
        let ink: Vec<Option<[f32; 4]>> = self.coils.iter().map(|c| c.trail().filter(|id| hot(*id)).map(|_| [t.blue.0[0], t.blue.0[1], t.blue.0[2], 1.0])).collect();
        let from = self.shown.len() + self.table.items.len();
        for (i, c) in self.scene.items.iter_mut().skip(from).zip(ink) { i.ink = c; }
        if self.within.is_some() {
            let mut all = self.marks.clone();
            all.extend(self.sel.iter().map(|p| (p.what.clone(), t.blue, 0.42, 1.0)));
            all.extend(self.hot.iter().map(|h| (h.what.clone(), dot, 0.22, 0.75)));
            if let Some(tool) = &self.tool { all.extend(tool.paint(self, t)); }
            self.paint_near(&all, at_once);
        }
        self.paint_circuits();
        self.sight_paint(at_once);
        self.open_up(at_once);
        self.moved = true;
    }

    // ---- places ----

    /// The flat place something is drawn on, as it is now.
    pub fn frame(&self, on: &On) -> Option<Frame> {
        match on {
            On::Top => Some(Frame::WORLD),
            On::Front => Frame::new(Point3::ZERO, -Vec3::Y, Vec3::X), On::Right => Frame::new(Point3::ZERO, Vec3::X, Vec3::Y),
            On::Plane(id) => self.built.as_ref()?.planes.get(id).copied(),
            On::Face(f) if f.is_beside() => self.frame_beside(f),
            On::Face(f) => { let (b, i) = self.find_face(f)?; let s = &self.shown[b].seen.faces[i]; if let kern_occt::show::Sits::Plane { o, n } = s.sits { Some(app_engine::flat(o, n)) } else { None } }
        }
    }
    pub fn bodies(&self) -> Vec<Name> { self.shown.iter().map(|s| s.solid.id).collect() }
    pub fn body_name(&self, b: Body) -> Said {
        let l = self.part.look(b);
        if !l.name.is_empty() { return Said::from(l.name); }
        if let Some(m) = self.mould_of(b.step) { return m.name(b.piece); }
        if self.case_of(b.step).is_some() { return match b.piece { 0 => say!("Case"), 1 => say!("Lid"), n => self.fit_of(b.step).and_then(|(_, f)| Some(self.case_of(b.step)?.board.thing(f.pins.get(n as usize - 2)?.no)?.id.clone())).map_or(say!("Button"), |id| say!("Button {id}")) }; }
        if let Some(c) = self.part.circuit(b) { return c.name(b.piece); }
        if let Some(n) = self.part.norm_name(b).or_else(|| self.bar_name(b)).or_else(|| self.board_name(b)) { return n; }
        // a body that a step has used up keeps the name it had right before that
        let mut all = self.bodies();
        if !all.contains(&b) && let Some(d) = self.built.as_ref().and_then(|x| x.steps.iter().rev().find(|d| d.bodies.iter().any(|s| s.id == b))) { all = d.bodies.iter().map(|s| s.id).collect(); }
        if all.first() == Some(&b) { return say!("Body 1"); }
        let n = self.part.step(b.step).map_or(say!("Body"), |s| Said::from(s.name.clone()));
        if all.iter().filter(|k| k.step == b.step).count() > 1 { n.then(Said::name((b.piece + 1).to_string()), " ") } else { n }
    }
    /// Volume in mm³, mass in grams and centre of mass of everything that shows.
    pub fn mass(&self) -> Option<(f64, f64, Vec3)> { if let Some(a) = &self.asm { return Some(a.mass(None)).filter(|m| m.1 > 0.0); } mass_of(&self.part, &self.shown) }
}
/// Whether the bodies can be weighed while somebody waits. Free-form faces of a file take seconds each.
pub fn light(l: &[Shown]) -> bool {
    let mut faces = 0;
    for s in l.iter().filter(|s| !s.solid.body.is_weighed()) {
        if s.seen.faces.iter().any(|f| matches!(f.sits, kern_occt::show::Sits::Other)) { return false; }
        faces += s.seen.faces.len();
    }
    faces < 1500
}
/// Volume in mm³, mass in grams and centre of mass of the bodies of a part. What has no material yet weighs nothing, see `open_of`, and
/// where nothing has one the middle counts as if all were made of the same.
pub fn mass_of(part: &Part, shown: &[Shown]) -> Option<(f64, f64, Vec3)> {
    let (mut v, mut g, mut c, mut q) = (0.0, 0.0, Vec3::ZERO, Vec3::ZERO);
    for s in shown { let m = s.solid.body.mass().ok()?; let w = material(part.material_of(s.solid.id)).grams(m.volume); v += m.volume; g += w; c += m.center * w; q += m.center * m.volume; }
    (v > 0.0).then(|| (v, g, if g > 0.0 { c / g } else { q / v }))
}
/// How many of the bodies nobody has chosen a material for. A surface weighs nothing anyway.
pub fn open_of(part: &Part, shown: &[Shown]) -> usize { shown.iter().filter(|s| !s.solid.body.sheet && !material(part.material_of(s.solid.id)).known()).count() }


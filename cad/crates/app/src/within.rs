//! Work on one part while the parts beside it in an assembly stand around it. Their edges and faces can be taken into its sketches, and
//! the part follows when they change. What is taken is written down by `app_doc::Beside`, what the kernel makes of it is `run/beside.rs`.
use ecad_say::{Said, say, word};
use crate::app::App;
use crate::asm::{Form, Which};
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::work::{Sel, Under, Work};
use app_doc::app_joint::{CompId, Place};
use app_doc::assembly::Of;
use app_doc::names::{Edge, Face};
use app_doc::steps::{Does, On, Pick};
use app_doc::{Beside, Part};
use app_stage::{Cam, Item, Paint};
use app_ui::el::{Cursor, Put, Side, To, icon, row};
use app_ui::geom::Pt;
use kern_math::{Frame, Transform, Vec3};
use kern_occt::show::Sits;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// How the parts beside it show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show { #[default] Through, Solid, Hidden }
impl Show { fn name(self) -> &'static str { match self { Self::Through => word!("See-through"), Self::Solid => word!("Solid"), Self::Hidden => word!("Hidden") } } }

/// A part beside the open one.
#[derive(Clone)]
pub struct Near {
    /// Its step in the open part, which is there as soon as something is taken from it.
    pub id: u32, pub q: Beside, pub name: String,
    /// Where it shows, as seen from the open part. One that something was taken from stays where it was then.
    pub at: Transform,
    /// It stands somewhere else in the assembly now, or is there in another variant.
    pub now: Option<(Place, Option<usize>)>,
    pub form: Arc<Vec<Form>>,
    /// Why nothing can be taken from it.
    pub no: Option<Said>,
}
/// The assembly around the open part.
pub struct Within {
    pub asm: u32, pub comp: CompId, pub show: Show, pub near: Vec<Near>,
    /// What stands on the stage: which of them, and which body of it. They follow each other there from `from` on, while they are there.
    items: Vec<(usize, usize)>, from: Option<usize>,
    /// Of which state of the project this is.
    stamp: u64,
    /// They step aside, because the open page is about the part alone.
    aside: bool,
    /// The colour of the lines on them where they are see-through.
    ink: Option<[f32; 4]>,
}

fn far(p: Vec3) -> [f64; 3] { [p.x, p.y, p.z] }
/// The same flat place as another part sees it that stands there.
fn seen_from(f: &Frame, at: &Transform) -> Option<Frame> { let i = at.inverse(); Frame::new(i.point(f.origin()), i.direction(f.z()), i.direction(f.x())) }

impl Near {
    pub fn face(&self, f: &Face) -> Face { f.beside(self.id, far(self.at.point(crate::work::vec(f.near)))) }
    pub fn edge(&self, e: &Edge) -> Edge { Edge::new(self.face(&e.a), self.face(&e.b), far(self.at.point(crate::work::vec(e.near)))) }
    pub fn point(&self, p: [f64; 3]) -> [f64; 3] { far(self.at.point(crate::work::vec(p))) }
    /// A flat place of the open part as this one sees it.
    pub fn sees(&self, f: &Frame) -> Option<Frame> { seen_from(f, &self.at) }
    fn bodies(&self) -> impl Iterator<Item = (usize, &Form)> { self.form.iter().enumerate().filter(|(_, f)| !f.hide && self.q.only.is_none_or(|o| o == f.shown.solid.id)) }
}

impl Work {
    /// The part of this step stands somewhere else in the assembly now.
    pub fn moved_beside(&self, step: u32) -> bool { self.near_of(step).is_some_and(|n| n.now.is_some()) }
    pub fn near_of(&self, step: u32) -> Option<&Near> { self.within.as_ref()?.near.iter().find(|n| n.id == step) }
    /// Whose face or edge this is, if it belongs to a part beside this one.
    pub fn beside_name(&self, step: u32) -> Option<String> { if step < app_doc::beside::FROM { return None; } self.part.step(step).map(|s| s.name.clone()).or_else(|| self.near_of(step).map(|n| n.name.clone())) }
    /// The things of the stage that are parts beside this one: which it is there, and which part and body.
    pub fn near_items(&self) -> impl Iterator<Item = (usize, &Near, &Form)> { self.within.iter().filter_map(|w| Some((w, w.from?))).flat_map(|(w, from)| w.items.iter().enumerate().filter_map(move |(i, (n, b))| { let n = w.near.get(*n)?; Some((from + i, n, n.form.get(*b)?)) })) }
    /// A face of a part beside this one: the thing on the stage, and its number there.
    pub fn find_near(&self, f: &Face) -> Option<(usize, &Near, &Form, usize)> {
        self.near_items().filter(|q| q.1.id == f.step).flat_map(|(i, n, b)| b.shown.solid.faces.iter().enumerate().filter(move |(_, g)| n.face(g) == *f).map(move |(k, g)| (i, n, b, k, n.at.point(crate::work::vec(g.near)))))
            .min_by(|a, b| a.4.dist(crate::work::vec(f.near)).total_cmp(&b.4.dist(crate::work::vec(f.near)))).map(|q| (q.0, q.1, q.2, q.3))
    }
    /// The flat place a face of a part beside this one is.
    pub fn frame_beside(&self, f: &Face) -> Option<Frame> {
        if let Some(n) = self.near_of(f.step) {
            let hit = n.bodies().flat_map(|(_, b)| b.shown.solid.faces.iter().enumerate().filter(|(_, g)| n.face(g) == *f).map(move |(k, g)| (b, k, n.at.point(crate::work::vec(g.near)).dist(crate::work::vec(f.near))))).min_by(|a, b| a.2.total_cmp(&b.2));
            if let Some((b, k, _)) = hit { return if let Sits::Plane { o, n: z } = b.shown.seen.faces.get(k)?.sits { Some(app_engine::flat(n.at.point(o), n.at.direction(z))) } else { None }; }
        }
        self.built.as_ref()?.frame_beside(f)
    }
    /// The part beside this one that is under the pointer: a face of it, or an edge.
    pub fn under_near(&self, p: Pt, edges: bool) -> Option<Under> {
        let w = self.within.as_ref()?;
        let from = w.from?;
        if self.pale || self.film.is_some() || self.bed.is_some() || self.laid.is_some() { return None; }
        let ((x, y), eye) = (self.local(p), self.eye());
        let own = |n: usize| (from..from + w.items.len()).contains(&n);
        let of = |i: usize| -> Option<(&Near, &Form)> { let (n, b) = w.items.get(i - from)?; let n = w.near.get(*n)?; Some((n, n.form.get(*b)?)) };
        if edges && let Some(e) = self.scene.edge_among(&eye, x, y, 7.0, false, own) && let Some((n, b)) = of(e.item) && let Some(Pick::Edge(q)) = app_engine::pick_edge(&b.shown.solid, e.edge) { return Some(Under { what: Sel::Edge(n.edge(&q)), at: e.p, body: e.item, face: None, edge: Some(e.edge) }); }
        let f = self.scene.touch_among(&eye, x, y, own).filter(|f| f.face != app_stage::mesh::CAP)?;
        let (n, b) = of(f.item)?;
        Some(Under { what: Sel::Face(n.face(b.shown.solid.faces.get(f.face as usize)?)), at: f.p, body: f.item, face: Some(f.face as usize), edge: None })
    }
    /// What is under the pointer, of this part or of one beside it. Through parts that are see-through one reaches one's own.
    pub fn under_any(&self, p: Pt, edges: bool, smooth: bool) -> Option<Under> {
        let (own, near) = (self.under(p, edges, smooth), self.under_near(p, false));
        match (own, near) {
            (Some(a), Some(b)) => { let eye = self.eye().at; Some(if self.within.as_ref().is_some_and(|w| w.show == Show::Solid) && b.at.dist(eye) < a.at.dist(eye) - 1e-3 { b } else { a }) }
            (a, b) => a.or(b),
        }
    }
    /// Why nothing can be taken from the part this belongs to.
    pub fn refused(&self, s: &Sel) -> Option<Said> { let step = match s { Sel::Face(f) if f.is_beside() => f.step, Sel::Edge(e) if e.is_beside() => e.a.step, _ => return None }; self.near_of(step)?.no.clone() }

    /// Puts the parts beside this one on the stage, behind everything else that counts there.
    pub fn put_near(&mut self) {
        let Some(w) = &mut self.within else { return };
        if w.from.is_some() { return; }
        w.items = if w.show == Show::Hidden || w.aside || self.pale { vec![] } else { w.near.iter().enumerate().flat_map(|(i, n)| n.bodies().map(move |(b, _)| (i, b))).collect() };
        w.from = Some(self.scene.items.len());
        let solid = w.show == Show::Solid;
        for (n, b) in &w.items {
            let (n, f) = (&w.near[*n], &w.near[*n].form[*b]);
            let mut i = Item::new(f.shown.seen.mesh.clone());
            (i.place, i.surface, i.ghost, i.cap) = (n.at, f.surface, true, !f.shown.solid.body.sheet);
            i.skins.clone_from(&f.skins);
            if !solid { (i.alpha, i.alpha_goal, i.edge_alpha, i.shadow, i.cap, i.ink) = (0.22, 0.22, 0.8, false, false, w.ink); } else { i.edge_alpha = 0.7; }
            self.scene.items.push(i);
        }
    }
    /// The colour of their lines. Dark ones would not be seen on a dark ground.
    pub fn near_ink(&mut self, ink: [f32; 4]) { if let Some(w) = &mut self.within { w.ink = Some([ink[0], ink[1], ink[2], 1.0]); } }
    /// They are not on the stage any more, because everything there was taken away.
    pub fn near_gone(&mut self) { if let Some(w) = &mut self.within { w.from = None; w.items.clear(); } }
    /// The colours on them: what is picked, pointed at, or used by the open tool.
    pub fn paint_near(&mut self, all: &[(Sel, app_ui::geom::Color, f32, f32)], at_once: bool) {
        let Some((from, n)) = self.within.as_ref().and_then(|w| Some((w.from?, w.items.len()))) else { return };
        let mut on: BTreeMap<usize, (HashMap<usize, [f32; 4]>, HashMap<usize, [f32; 4]>)> = BTreeMap::new();
        let ink = |c: &app_ui::geom::Color, a: f32| [c.0[0], c.0[1], c.0[2], a];
        for (s, c, a, b) in all {
            match s {
                Sel::Face(f) if f.is_beside() => if let Some((i, _, _, k)) = self.find_near(f) { on.entry(i).or_default().0.insert(k, ink(c, (a * 1.5).min(0.8))); },
                Sel::Edge(e) if e.is_beside() => for (i, n, b2) in self.near_items().filter(|q| q.1.id == e.a.step) {
                    let names = &b2.shown.solid.faces;
                    let hit = b2.shown.solid.body.edges().unwrap_or_default().iter().enumerate().filter(|(_, q)| { let (Some(x), Some(y)) = (names.get(q.faces[0]), names.get(q.faces[1])) else { return false }; n.edge(&Edge::new(*x, *y, far(q.mid))) == *e }).map(|(k, q)| (k, n.at.point(q.mid).dist(crate::work::vec(e.near)))).min_by(|a, b| a.1.total_cmp(&b.1));
                    if let Some((k, _)) = hit { on.entry(i).or_default().1.insert(k, ink(c, 1.0f32.min(b * 1.34))); }
                },
                _ => {}
            }
        }
        for i in from..from + n {
            let Some(q) = self.scene.items.get_mut(i) else { return };
            let (f, e) = on.remove(&i).unwrap_or_default();
            let set = |p: &mut Paint, v: HashMap<usize, [f32; 4]>| { let mut v: Vec<_> = v.into_iter().collect(); v.sort_by_key(|q| q.0); p.set(v, at_once); };
            set(&mut q.faces, f);
            set(&mut q.edges, e);
        }
    }
    /// The parts beside it, for a view that shows everything.
    pub fn near_bounds(&self) -> kern_math::Aabb3 { self.near_items().fold(kern_math::Aabb3::EMPTY, |b, (i, ..)| self.scene.items.get(i).map_or(b, |i| b.union(i.bounds()))) }
}

/// The faces of the part of this step that something stands on.
fn faces_on(p: &Part, step: u32) -> Vec<Face> {
    let mut l = vec![];
    for s in &p.steps { if let Some(On::Face(f)) = stands_on(&s.does) && f.step == step && !l.iter().any(|g: &Face| g == f && g.near == f.near) { l.push(*f); } }
    l
}
fn stands_on(d: &Does) -> Option<&On> {
    use app_doc::steps::*;
    use app_doc::metal::Plate;
    match d {
        Does::Sketch(Sketch { on, .. }) | Does::Simple(Simple { on, .. }) | Does::Solid(Solid { on, .. }) | Does::Curve(Curve { on, .. }) | Does::Plate(Plate { on, .. }) | Does::Image(Image { on, .. }) => Some(on),
        Does::Plane(Plane { from, .. }) => Some(from), Does::Mirror(Mirror { about, .. }) => Some(about), _ => None,
    }
}
fn stands_on_mut(d: &mut Does) -> Option<&mut On> {
    use app_doc::steps::*;
    use app_doc::metal::Plate;
    match d {
        Does::Sketch(Sketch { on, .. }) | Does::Simple(Simple { on, .. }) | Does::Solid(Solid { on, .. }) | Does::Curve(Curve { on, .. }) | Does::Plate(Plate { on, .. }) | Does::Image(Image { on, .. }) => Some(on),
        Does::Plane(Plane { from, .. }) => Some(from), Does::Mirror(Mirror { about, .. }) => Some(about), _ => None,
    }
}
/// Steps that make this flat place out of the three planes, each on the one before.
fn planes_for(f: &Frame) -> Vec<app_doc::steps::Plane> {
    use app_doc::steps::{Axis, Plane};
    let (n, d) = (f.z(), f.origin().dot(f.z()));
    let base = Plane { d: 0.0.into(), ..Plane::default() };
    for (on, z) in [(On::Top, Vec3::Z), (On::Front, -Vec3::Y), (On::Right, Vec3::X)] { if n.dist(z) < 1e-9 { return vec![Plane { from: on, d: d.into(), ..base }]; } }
    let (tilt, turn) = (n.z.clamp(-1.0, 1.0).acos().to_degrees(), if n.x.hypot(n.y) < 1e-9 { 0.0 } else { n.y.atan2(n.x).to_degrees() });
    let mut l = vec![Plane { about: Axis::Y, angle: tilt.into(), ..base.clone() }];
    if turn != 0.0 { l.push(Plane { about: Axis::Z, angle: turn.into(), ..base.clone() }); }
    if d.abs() > 1e-12 { l.push(Plane { d: d.into(), ..base }); }
    l
}
/// Lets go of everything that is taken from the part of this step. The names of steps that cannot do without it come back.
fn free_of(p: &mut Part, step: u32, flats: &[(Face, Frame)]) -> Vec<String> {
    use app_doc::app_sketch::EntityId;
    let gone = BTreeSet::from([step]);
    for s in &mut p.steps {
        let Does::Sketch(k) = &s.does else { continue };
        if k.ties.iter().all(|t| t.1.without(&gone)) { continue; }
        let Does::Sketch(k) = &mut Arc::make_mut(s).does else { continue };
        let (stay, go): (Vec<_>, Vec<_>) = std::mem::take(&mut k.ties).into_iter().partition(|t| t.1.without(&gone));
        let of = |k: &app_doc::steps::Sketch, id: u32| -> Vec<_> { k.draw.0.entity(EntityId::new(id)).map_or_else(Vec::new, |e| e.points().collect()) };
        let held: Vec<_> = stay.iter().flat_map(|t| of(k, t.0)).collect();
        let free: Vec<_> = go.iter().flat_map(|t| of(k, t.0)).filter(|q| !held.contains(q)).collect();
        k.ties = stay;
        for q in free { k.draw.0.set_fixed(q, false); }
    }
    for f in faces_on(p, step) {
        let Some((_, at)) = flats.iter().find(|q| q.0 == f && q.0.near == f.near) else { continue };
        let Some(first) = p.steps.iter().position(|s| matches!(stands_on(&s.does), Some(On::Face(g)) if *g == f && g.near == f.near)) else { continue };
        let mut at_step = first;
        let mut from = None;
        for mut q in planes_for(at) {
            if let Some(id) = from { q.from = On::Plane(id); }
            let now = p.now;
            p.now = at_step;
            from = Some(p.add(Does::Plane(q)));
            p.now = now + 1;
            at_step += 1;
        }
        let Some(id) = from else { continue };
        for s in &mut p.steps { if matches!(stands_on(&s.does), Some(On::Face(g)) if *g == f && g.near == f.near) && let Some(on) = stands_on_mut(&mut Arc::make_mut(s).does) { *on = On::Plane(id); } }
    }
    let left = p.steps.iter().filter(|s| s.uses().contains(&step)).map(|s| s.name.clone()).collect();
    p.tidy_besides(&[]);
    left
}

/// The camera that sees the same from a part that stands there.
fn cam_from(c: &Cam, at: &Place) -> Cam {
    let i = at.inverse();
    let ((sy, cy), (sp, cp)) = (c.yaw.sin_cos(), c.pitch.sin_cos());
    let z = i.dir(Vec3::new(cp * cy, cp * sy, sp));
    // from straight above only the side that is up on the screen says how it is turned
    let yaw = if z.x.hypot(z.y) > 1e-6 { z.y.atan2(z.x) } else { let x = i.dir(Vec3::new(-sy, cy, 0.0)); (-x.x).atan2(x.y) };
    Cam { yaw, pitch: z.z.clamp(-1.0, 1.0).asin(), t: i.point(c.t), ..*c }
}

impl App {
    /// A part as others see it: without what a tool that is still open does.
    fn part_of(&self, id: u32) -> Option<&Part> { let w = self.works.iter().find(|w| w.id == id && w.asm.is_none())?; Some(if w.holds() { w.past.before().map_or(&w.part, |s| &s.part) } else { &w.part }) }
    /// Tells apart in which state everything is that a part takes from. 0 if there is nothing.
    fn stamp_of(&self, id: u32) -> u64 {
        let Some(w) = self.works.iter().find(|w| w.id == id) else { return 0 };
        let mut left: Vec<u32> = w.part.besides().map(|q| q.1.of).collect();
        if left.is_empty() { return 0; }
        let (mut seen, mut h) = (BTreeSet::from([id]), std::hash::DefaultHasher::new());
        while let Some(n) = left.pop() {
            if !seen.insert(n) { continue; }
            let q = self.works.iter().find(|w| w.id == n && w.asm.is_none());
            (n, q.map(|q| (q.no, q.holds()))).hash(&mut h);
            left.extend(self.part_of(n).into_iter().flat_map(Part::besides).map(|q| q.1.of));
        }
        h.finish().max(1)
    }
    /// Gives every part the parts it takes something from as they are now. True if the open part has to be built again.
    pub fn relink(&mut self) -> bool {
        let news: Vec<(u32, u64)> = self.works.iter().filter(|w| w.asm.is_none()).map(|w| (w.id, w.part.others.stamp, self.stamp_of(w.id))).filter(|q| q.1 != q.2).map(|q| (q.0, q.2)).collect();
        let mut own = false;
        for (id, stamp) in news {
            let mut all = { let get = |n: u32| if n == id { self.works.iter().find(|w| w.id == n).map(|w| &w.part) } else { self.part_of(n) }; app_doc::beside::others(&get, id) };
            all.stamp = stamp;
            let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { continue };
            // the step is called what the part is called
            let names: Vec<(u32, String)> = w.part.besides().filter_map(|(s, q)| Some((s, all.parts.get(&q.of)?.name.clone()))).filter(|(s, n)| w.part.step(*s).is_some_and(|s| s.name != *n)).collect();
            for (s, n) in names { if let Some(s) = w.part.step_mut(s) { s.name = n; } }
            w.part.others = all;
            w.rows_forget();
            w.no += 1;
            w.moved = true;
            own |= self.here == Some(id);
        }
        own
    }

    // ---- beginning and ending ----
    /// Opens the part of a component where it stands: its neighbours stay around it.
    pub fn edit_in_place(&mut self, c: CompId) {
        let Some(asm) = self.here else { return };
        let Some(a) = self.asm() else { return };
        let Of::Part(id) = a.doc.of(c).clone() else { self.open_comp(c); return };
        if !self.works.iter().any(|w| w.id == id) { self.tell(say!("Its part is not in this project any more"), None); return; }
        // a mirrored one is changed where the part itself stands
        let c = if a.doc.comp(c).flip {
            let same = |k: &CompId| { let q = a.doc.comp(*k); !q.flip && !a.doc.hidden(*k) && q.of == Of::Part(id) };
            let Some(k) = a.doc.mech.components().iter().map(|k| k.id).find(same) else { self.open_comp(c); self.tell(say!("In the assembly it stands in the mirror, so it opens alone"), None); return };
            k
        } else { c };
        let at = a.doc.mech.world(c);
        let cam = self.work().map(Work::flight_end);
        self.asm_halt();
        let from = cam.map(|c| cam_from(&c, &at));
        self.go_within(id, asm, c, from);
    }
    fn go_within(&mut self, id: u32, asm: u32, comp: CompId, cam: Option<Cam>) {
        self.go(Some(id));
        let t = self.t;
        let Some(w) = self.work_mut().filter(|w| w.id == id) else { return };
        let show = w.within.as_ref().map(|w| w.show).unwrap_or_default();
        w.near_leave();
        w.within = Some(Box::new(Within { asm, comp, show, near: vec![], items: vec![], from: None, stamp: 0, aside: false, ink: None }));
        if let Some(c) = cam { (w.scene.cam, w.flight, w.own_view) = (c, None, false); }
        w.dress(t);
        self.within_tick();
        if let Some(w) = self.work_mut() { w.paint(t, true); }
        self.dirty = true;
    }
    /// The same for a part that is open already, in the first assembly it stands in, or the one something was taken in.
    pub fn show_near(&mut self) {
        let Some(id) = self.here else { return };
        let took = self.work().and_then(|w| w.part.besides().next().map(|q| (q.1.asm, q.1.own)));
        let Some((asm, comp)) = self.stands_in(id, took) else { self.tell(say!("This part stands in no assembly yet. Beside other parts it can take lines from them."), Some((say!("New assembly"), act(move |a| a.new_assembly(Some(id)))))); return };
        self.go_within(id, asm, comp, None);
    }
    /// An assembly a part stands in, and as which component there.
    pub fn stands_in(&self, id: u32, first: Option<(u32, u32)>) -> Option<(u32, CompId)> {
        let all = || self.works.iter().filter_map(|w| Some((w.id, w.asm.as_ref()?))).flat_map(|(n, a)| a.doc.mech.components().iter().filter(move |c| *a.doc.of(c.id) == Of::Part(id) && !a.doc.comp(c.id).flip).map(move |c| (n, c.id)));
        all().find(|q| first == Some((q.0, q.1.number()))).or_else(|| all().next())
    }
    /// Whether anything stands beside it there.
    pub fn has_near(&self, id: u32, asm: u32) -> bool { self.works.iter().find(|w| w.id == asm).and_then(|w| w.asm.as_ref()).is_some_and(|a| a.doc.comps.values().filter(|c| c.of != Of::Group).count() > 1 && id != asm) }
    /// The part stays open, alone.
    pub fn leave_near(&mut self) {
        let t = self.t;
        if let Some(w) = self.work_mut() { w.near_leave(); w.dress(t); w.paint(t, true); }
        self.dirty = true;
    }
    /// Back to where one came from, with the part still picked.
    pub fn back_to_assembly(&mut self) {
        if self.session().is_some() { self.leave_sketch(true); }
        let Some((asm, comp)) = self.work().and_then(|w| w.within.as_ref()).map(|w| (w.asm, w.comp)) else { return };
        if !self.works.iter().any(|w| w.id == asm) { self.leave_near(); return; }
        self.go(Some(asm));
        self.asm_pick(Some(crate::asm::On::Comp(comp)), false);
    }
    pub fn show_near_as(&mut self, s: Show) {
        let t = self.t;
        if let Some(w) = self.work_mut() { if let Some(q) = &mut w.within { q.show = s; } w.dress(t); w.paint(t, true); }
        self.dirty = true;
    }

    // ---- keeping it up to date ----
    /// Which parts have to be built, so that they can stand beside the open one.
    pub fn near_needs(&self) -> Vec<Which> {
        let Some(w) = self.work() else { return vec![] };
        let Some(q) = &w.within else { return vec![] };
        let Some(a) = self.works.iter().find(|w| w.id == q.asm).and_then(|w| w.asm.as_ref()) else { return vec![] };
        // another copy of the open part waits until the hand rests
        self.all_in(&a.doc, 0).into_iter().filter(|p| p.0 != q.comp && !a.doc.hidden(p.0) && !(p.2.0 == w.id && w.holds())).map(|p| p.2).chain(w.part.besides().map(|q| (q.1.of, q.1.row, false))).collect()
    }
    /// Lets the neighbours follow what became of them.
    pub fn within_tick(&mut self) {
        let Some(w) = self.work() else { return };
        let Some(q) = &w.within else { return };
        // colours of a result are read off the part alone
        let aside = self.test().is_some() || self.mills().is_some() || self.makes().is_some();
        if q.aside != aside {
            let t = self.t;
            if let Some(w) = self.work_mut() { if let Some(q) = &mut w.within { q.aside = aside; } w.dress(t); w.paint(t, true); }
            self.dirty = true;
            return self.within_tick();
        }
        let stamp = { let mut h = std::hash::DefaultHasher::new(); for w in &self.works { (w.id, w.no, w.holds()).hash(&mut h); } self.shapes.turn.hash(&mut h); h.finish().max(1) };
        if q.stamp == stamp { return; }
        let near = self.neighbours(w, q.asm, q.comp);
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        let Some(near) = near else {
            w.near_leave();
            w.dress(t);
            w.paint(t, true);
            self.tell(say!("It does not stand in that assembly any more"), None);
            return;
        };
        let Some(q) = &mut w.within else { return };
        q.stamp = stamp;
        let same = q.near.len() == near.len() && q.near.iter().zip(&near).all(|(a, b)| a.id == b.id && a.at == b.at && a.now == b.now && a.no == b.no && a.name == b.name && Arc::ptr_eq(&a.form, &b.form));
        q.near = near;
        if !same { w.dress(t); w.paint(t, true); self.dirty = true; }
    }
    /// All parts that stand around a component, as it sees them. `None` if it is not there any more.
    fn neighbours(&self, w: &Work, asm: u32, comp: CompId) -> Option<Vec<Near>> {
        let a = self.works.iter().find(|w| w.id == asm)?.asm.as_ref()?;
        if *a.doc.of(comp) != Of::Part(w.id) || a.doc.comp(comp).flip || a.doc.mech.component(comp).is_none() { return None; }
        let back = a.doc.mech.world(comp).inverse();
        let get = |n: u32| self.part_of(n);
        let mut count: HashMap<(CompId, u32, Option<app_doc::Body>), u32> = HashMap::new();
        let mut out = vec![];
        for (c, local, which, only, looks) in self.all_in(&a.doc, 0) {
            if c == comp { continue; }
            let nth = { let n = count.entry((c, which.0, only)).or_default(); *n += 1; *n - 1 };
            if a.doc.hidden(c) || looks.iter().any(|l| l.1.hide) { continue; }
            let Some(part) = get(which.0) else { continue };
            let Some(now) = Place::from_transform(&local).map(|l| l.then(&a.doc.mech.world(c)).then(&back)) else { continue };
            let mut q = Beside { of: which.0, row: which.1, only, asm, own: comp.number(), comp: c.number(), nth, ..Default::default() };
            q.set_at(&now);
            let one = |b: &Beside| (b.of, b.only, b.asm, b.own, b.comp, b.nth) == (q.of, q.only, q.asm, q.own, q.comp, q.nth);
            // what something was taken from stays where it was then, or the lines would not lie on it
            let had = w.part.besides().find(|b| one(b.1)).map(|(id, b)| (id, b.clone()));
            let moved = had.as_ref().is_some_and(|(_, b)| !b.stands(&now) || b.row != q.row);
            // one in the mirror has no faces that could be told apart by name from those of the part itself
            let turned = which.2 && had.is_none();
            let (id, q) = had.unwrap_or_else(|| (q.number(), q));
            let own = &w.part.name;
            let no = if q.of == w.id { Some(say!("This is {own} too, only another one of it. A part cannot follow itself.")) }
                else if turned { Some(say!("This is {other} in the mirror. Take its lines from one that is not mirrored.", other = part.name)) }
                else if app_doc::beside::rests_on(&get, q.of, w.id) { Some(say!("{other} already takes lines from {own}, so {own} cannot take any from {other}: each would wait for the other.", other = part.name)) } else { None };
            let Some(form) = self.shapes.done.get(&(q.of, q.row, turned)).map(|s| s.forms.clone()) else { continue };
            out.push(Near { id, at: q.transform(), now: moved.then_some((now, which.1)), name: part.name.clone(), q, form, no });
        }
        Some(out)
    }
    /// What the open part could take from, for the steps that say so.
    pub fn could_take(&self) -> Vec<(Beside, String)> { self.work().and_then(|w| w.within.as_ref()).map_or(vec![], |w| w.near.iter().filter(|n| n.no.is_none()).map(|n| (n.q.clone(), n.name.clone())).collect()) }
    /// What was taken from other parts moves to where those stand now. `None`: from all of them.
    pub fn restand(&mut self, of: Option<u32>) {
        let l: Vec<_> = self.work().and_then(|w| w.within.as_ref()).map_or(vec![], |w| w.near.iter().filter(|n| of.is_none_or(|o| o == n.id)).filter_map(|n| Some((n.id, n.now?))).collect());
        if l.is_empty() { return; }
        self.alter(|p| for (id, (at, r)) in l { if let Some(Does::Beside(q)) = p.step_mut(id).map(|s| &mut s.does) { q.set_at(&at); q.row = r; } });
        self.tell_done(say!("The part follows to where they stand now"));
    }
    /// Nothing follows the part of this step any more. Lines stay where they are, and what was drawn on its faces gets planes there.
    pub fn free_from(&mut self, step: u32) {
        let Some(w) = self.work() else { return };
        let flats = self.flats_of(w, step);
        let r = self.edit(|p| { let left = free_of(p, step, &flats); if left.is_empty() { Ok(()) } else { Err(say!("{} still needs a face of it. Give it a length or another place first.", Said::names(&left, ", "))) } });
        match r { Ok(()) => self.tell_done(say!("The lines stay where they are, and follow no more")), Err(e) => self.tell(&e, None) }
    }
    /// The flat places that steps of a part stand on, where those are faces of the part of this step.
    fn flats_of(&self, w: &Work, step: u32) -> Vec<(Face, Frame)> {
        let form = w.part.beside(step).and_then(|q| Some((q.transform(), self.shapes.done.get(&(q.of, q.row, false))?.forms.clone())));
        faces_on(&w.part, step).into_iter().filter_map(|f| Some((f, w.frame_beside(&f).or_else(|| {
            let (at, form) = form.as_ref()?;
            let near = |g: &Face| g.beside(step, far(at.point(crate::work::vec(g.near))));
            let (b, k, _) = form.iter().flat_map(|b| b.shown.solid.faces.iter().enumerate().filter(|(_, g)| near(g) == f).map(move |(k, g)| (b, k, at.point(crate::work::vec(g.near)).dist(crate::work::vec(f.near))))).min_by(|a, b| a.2.total_cmp(&b.2))?;
            if let Sits::Plane { o, n } = b.shown.seen.faces.get(k)?.sits { Some(app_engine::flat(at.point(o), at.direction(n))) } else { None }
        })?))).collect()
    }
    /// Before a part leaves the project: those that take from it keep what they have.
    pub fn free_takers(&mut self, id: u32) {
        let all: Vec<(u32, u32, Vec<(Face, Frame)>)> = self.works.iter().flat_map(|w| w.part.besides().filter(|q| q.1.of == id).map(|q| (w.id, q.0, self.flats_of(w, q.0))).collect::<Vec<_>>()).collect();
        for (w, step, flats) in all { if let Some(w) = self.works.iter_mut().find(|q| q.id == w) { free_of(&mut w.part, step, &flats); w.changed(); } }
    }
    /// Opens the part that something was taken from, in the same place.
    pub fn go_beside(&mut self, step: u32) {
        let Some(q) = self.work().and_then(|w| w.part.beside(step).cloned().or_else(|| w.near_of(step).map(|n| n.q.clone()))) else { return };
        if !self.works.iter().any(|w| w.id == q.of) { self.tell(say!("That part is not in this project any more"), None); return; }
        if self.session().is_some() { self.leave_sketch(true); }
        match self.stands_in(q.of, Some((q.asm, q.comp))) { Some((asm, comp)) => self.go_within(q.of, asm, comp, None), None => self.go(Some(q.of)) }
    }
    /// Which parts take something from this one.
    pub fn takers(&self, id: u32) -> Vec<String> { self.works.iter().filter(|w| w.part.besides().any(|q| q.1.of == id)).map(|w| w.part.name.clone()).collect() }
}
impl Work {
    fn near_leave(&mut self) {
        self.sel.retain(|p| !matches!(&p.what, Sel::Face(f) if f.is_beside()) && !matches!(&p.what, Sel::Edge(e) if e.is_beside()));
        self.hot = None;
        self.within = None;
    }
}

/// Above the stage: what is being worked on, and the way back.
pub fn banner(v: &mut V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let w = a.work()?;
    let q = w.within.as_ref()?;
    if a.page().is_some() || a.paper().is_some() || a.test().is_some() || a.laid().is_some() || a.prints().is_some() || a.mills().is_some() || a.makes().is_some() || w.film.is_some() { return None; }
    // in a narrow window only what one needs, and beside the cube
    let (room, tight) = (a.stage().w, a.stage().w < 760.0);
    let name = a.works.iter().find(|w| w.id == q.asm).map_or(String::new(), |w| w.part.name.clone());
    let show = q.show;
    let list = move |a: &mut App| { let l = [Show::Through, Show::Solid, Show::Hidden].into_iter().map(|s| entry(None, s.name(), act(move |a| a.show_near_as(s))).on(s == show)).collect(); a.open_menu(To::Key(app_ui::el::key("near-show")), Side::Below, l); };
    let mut e = row().h(40.0).pads(0.0, 5.0, 0.0, 13.0).gap(10.0).round(R3).floats(t).solid()
        .kid(icon("inplace", 20.0).ink(t.blue)).maybe((room >= 560.0).then(|| line(say!("{} in {name}", w.part.name), mid(), t.ink).max_w((room - 480.0).max(90.0))))
        .kid(row().id("near-show").h(28.0).pad(8.0, 0.0).gap(4.0).round(R2).cursor(Cursor::Hand).hover(t.hover).click(act(list)).kid(line(if room >= 480.0 { say!("Others: {}", Said::known(show.name()).inside()) } else { Said::known(show.name()) }, body(), t.ink2)).kid(icon("down", 15.0).ink(t.ink3)).tip(say!("The other parts"), "", say!("See-through, solid or hidden")));
    let moved: Vec<&str> = q.near.iter().filter(|n| n.now.is_some()).map(|n| n.name.as_str()).collect();
    if !moved.is_empty() { e = e.kid(btn(t, Some("warn"), say!("Follow"), Look::Plain, act(|a| a.restand(None))).tip(say!("They stand elsewhere now"), "", say!("{} moved in the assembly since something was taken from there. Here it shows where it was. Follow takes the new place.", Said::names(&moved, ", ")))); }
    e = e.kid(btn(t, None, &if tight { say!("Back") } else { say!("Back to {name}") }, Look::Main, act(|a| a.back_to_assembly())).id("near-back").max_w(260.0).tip(say!("Back to {name}"), "", say!("The part stays picked there")));
    Some(row().abs(Some(if tight { 12.0 } else { 0.0 }), Some(12.0), Some(0.0), None).justify(if tight { Put::Start } else { Put::Center }).through().kid(e))
}

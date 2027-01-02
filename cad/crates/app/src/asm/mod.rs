//! An assembly that is open. It shares its tab, view, undo and saving with a part (see `Work`), but on its stage stand the bodies of other
//! parts, each where the joints hold it. The parts are built beside, once for all places where they are used.
pub mod duty;
pub mod machines;
pub mod machines_view;
pub mod act;
pub mod apart;
pub mod bodies;
pub mod cables;
pub mod cabling;
pub mod check;
pub mod fasten;
pub mod film;
pub mod gearing;
pub mod flat;
pub mod fitting;
pub mod howto;
pub mod howto_out;
pub mod howto_parts;
pub mod howto_view;
pub mod insert;
pub mod joining;
pub mod left;
pub mod linking;
pub mod list;
pub mod looms;
mod beads;
pub mod many;
pub mod mirror;
pub mod nums;
pub mod right;
pub mod running;
pub mod setups;
pub mod solid;
pub mod stack;
pub mod stack_out;
pub mod stack_tol;
pub mod stack_view;
pub mod stage;
pub mod swap;

use ecad_say::{Said, say};
use crate::theme::T;
use crate::work::{Work, surface};
use crate::worker::Shown;
use app_doc::app_joint::{CompId, JointId, LinkId, Place, Tree};
use app_doc::assembly::{Assembly};
use app_doc::tables::material;
use app_doc::{Part, Wear};
use app_stage::touch::{Skin, Under};
use app_stage::{Item, Look, Skins, Surface};
use kern_math::{Aabb3, Transform, Vec3};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

/// What of an assembly can be picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum On { Comp(CompId), Joint(JointId), Link(LinkId), /** A row, a circle or a mirror. */ Many(u32), Cable(u32) }

/// One body of a part, ready to stand anywhere.
pub struct Form { pub shown: Shown, pub skin: Skin, /** Of its material. */ pub surface: Surface, /** Its appearance in its part, and those of its faces. */ pub wear: Option<Wear>, pub faces: Arc<Vec<(u32, Wear)>>, pub skins: Option<Arc<Skins>>, pub name: Said, pub material: String, pub volume: f64, pub grams: f64, pub middle: Vec3, pub hide: bool, /** Of a plug on a circuit board: where a cable goes in, and which way out of it. */ pub mouth: Option<(Vec3, Vec3)>, /** Threads that are only drawn. */ pub threads: Vec<app_engine::thread::Winding>, /** What is known of it as a bent sheet. */ pub metal: Option<app_engine::metal::Metal> }
impl Form { /** Nobody has said what it is made of, so it has no weight. */ pub fn open(&self) -> bool { !self.shown.solid.body.sheet && !material(&self.material).known() } }
/// What a part came to, and of which state of it.
#[derive(Clone)]
pub struct Shape { pub no: u64, pub forms: Arc<Vec<Form>>, pub bad: bool, /** Of a mirrored part that is its own mirror image: how the part itself has to be turned, all of it or a single body. */ pub turned: Arc<Vec<(Option<app_doc::Body>, Transform)>> }
impl Shape { pub fn turn(&self, only: Option<app_doc::Body>) -> Option<Transform> { self.turned.iter().find(|t| t.0 == only).map(|t| t.1) } }
/// A part in one of its sizes, and whether it is the other hand of it.
pub type Which = (u32, Option<usize>, bool);

/// One body on the stage of an assembly.
#[derive(Clone)]
pub struct Piece { pub comp: CompId, /** Where it is in its component. */ pub local: Transform, pub which: Which, /** Only this body of the part stands there. */ pub only: Option<app_doc::Body>, /** What the assemblies inside say about how it looks, the innermost first. */ pub looks: Vec<app_doc::assembly::Comp>, /** Their numbers. */ pub path: Vec<u32>, pub body: usize, pub form: Arc<Vec<Form>> }
impl Piece { pub fn is(&self) -> &Form { &self.form[self.body] } }

/// Components on their way from where they were to where a new joint wants them.
pub struct Glide { pub from: HashMap<CompId, Place>, pub since: f64 }

pub struct Asm {
    pub doc: Assembly,
    pub pieces: Vec<Piece>,
    pub sel: Vec<On>, pub hot: Option<On>,
    /// Groups whose content is folded away in the list.
    pub folded: BTreeSet<u32>,
    /// The joint that is being made.
    pub joining: Option<joining::Joining>,
    /// What the next click is for, when copies are made.
    pub want: Option<many::Want>,
    /// The place under the pointer that a pattern could go by.
    pub line: Option<joining::Held>,
    /// Patterns whose copies show in the list.
    pub open_many: BTreeSet<u32>,
    /// Another part goes in place of this one.
    pub swap: Option<swap::Swapping>,
    /// A component in the hand.
    pub pull: Option<act::Pull>,
    pub glide: Option<Glide>,
    /// How far everything is pulled apart, from 0 to 1, and whether the slider for it shows.
    pub apart: f64, pub explode: bool, /** Where that is going by itself. */ pub apart_to: f64,
    /// Which way each piece goes when it is pulled apart.
    pub ways: Vec<Vec3>,
    pub check: check::Checking,
    pub cables: cables::Cabling,
    pub fast: fasten::Fast,
    /// Shafts, bearings, bolted joints and springs that are looked after.
    pub mach: machines::Machines,
    /// Parts that run into each other do not go on.
    pub stop: bool,
    /// The parts list covers the stage.
    pub list: bool,
    pub play: Option<act::Playing>,
    /// Parts that are not there any more, or that come to nothing solid.
    pub missing: usize,
    /// Which state of its parts the joints were put to last.
    pub seen: HashMap<Which, u64>,
    /// Joints whose face is not there any more.
    pub lost: BTreeSet<u32>,
    /// A part has changed, so what its motion links were read off has to be looked at again.
    pub recount: bool,
    /// Components that were just put in and wait for their shape, to stand beside the others.
    pub fresh: Vec<CompId>,
    /// The page on which it runs together with its circuit board.
    pub run: Option<running::Running>,
    /// The page that shows how it goes together, step by step.
    pub howto: Option<howto::Page>,
    /// The page on which gaps are watched: whether it fits when every part is a bit off.
    pub stack: Option<stack::Page>,
    /// The body that is picked on the page for pictures.
    pub shot: Option<usize>,
    /// Another number whenever its pieces were dressed anew, which every change of the document brings about.
    dressed: u64,
    kept: Mutex<Kept>,
}
/// What was worked out for the whole of an assembly, and for which state of it: the panels ask for it in every frame.
#[derive(Default)]
struct Kept { of: (u64, u64, usize), tree: Option<Arc<Tree>>, sums: HashMap<Option<CompId>, Sums>, unheld: Option<Arc<Vec<CompId>>> }
#[derive(Clone, Copy, Default)]
struct Sums { mass: Option<(f64, f64, Vec3)>, open: Option<usize>, bounds: Option<Aabb3> }

impl Asm {
    pub fn new(doc: Assembly) -> Self { Self { doc, pieces: vec![], sel: vec![], hot: None, folded: BTreeSet::new(), joining: None, want: None, line: None, open_many: BTreeSet::new(), swap: None, pull: None, glide: None, apart: 0.0, explode: false, apart_to: 0.0, ways: vec![], check: Default::default(), cables: Default::default(), fast: Default::default(), mach: Default::default(), stop: false, list: false, play: None, missing: 0, seen: HashMap::new(), lost: BTreeSet::new(), recount: false, fresh: vec![], run: None, howto: None, stack: None, shot: None, dressed: 0, kept: Mutex::default() } }
    /// The same out of a file. In a long list the groups are folded, so that it begins with an overview.
    pub fn opened(doc: Assembly) -> Self {
        let many = doc.mech.components().len() > 20;
        let tree = if many { doc.mech.tree() } else { Tree::default() };
        let folded = doc.mech.components().iter().filter(|c| tree.held(Some(c.id)).len() > 3).map(|c| c.id.number()).collect();
        Self { folded, ..Self::new(doc) }
    }
    /// How a body looks as it stands here, and whether that is its own: of a material that somebody chose, or an appearance.
    pub fn worn(&self, p: &Piece) -> (Option<Wear>, bool) {
        let c = self.doc.comp(p.comp);
        let (b, w, own) = (p.is().shown.solid.id, self.inner(p), self.own(p));
        let to = c.on(b, w, own);
        (to, own || c.wear().is_some() || c.bodies.contains_key(&b))
    }
    /// The same, with the look of its material where nobody has said anything.
    pub fn seen_as(&self, p: &Piece) -> Wear { self.worn(p).0.unwrap_or_else(|| material(&p.is().material).look) }
    fn inner(&self, p: &Piece) -> Option<Wear> { let f = p.is(); p.looks.iter().fold(f.wear, |w, c| c.on(f.shown.solid.id, w, w.is_some() || crate::picture::chosen(&f.material))) }
    /// Whether it has something of its own before the component says anything.
    pub fn own(&self, p: &Piece) -> bool { self.inner(p).is_some() || crate::picture::chosen(&p.is().material) }
    pub fn comp(&self) -> Option<CompId> { if let [On::Comp(c)] = self.sel[..] { Some(c) } else { None } }
    pub fn comps(&self) -> Vec<CompId> { self.sel.iter().filter_map(|s| if let On::Comp(c) = s { Some(*c) } else { None }).collect() }
    pub fn joint(&self) -> Option<JointId> { if let [On::Joint(j)] = self.sel[..] { Some(j) } else { None } }
    pub fn name(&self, c: CompId) -> Said { self.doc.mech.component(c).map_or_else(|| say!("The ground"), |c| given(&c.name, [say!("Group")])) }
    pub fn joint_name(&self, j: JointId) -> Said { self.doc.mech.joint(j).map_or_else(Said::default, |j| if j.name.is_empty() { kind_name(&j.kind) } else { given(&j.name, KINDS.iter().map(kind_name)) }) }
    /// What moves as one piece with this component: its outermost holder that is firm, or itself.
    pub fn unit(&self, c: CompId) -> CompId { let m = &self.doc.mech; let (mut out, mut at) = (c, m.component(c).and_then(|q| q.holder)); while let Some(q) = at.and_then(|h| m.component(h)) { if !q.flexible { out = q.id; } at = q.holder; } out }
    /// The outermost component that holds this one.
    pub fn top(&self, c: CompId) -> CompId { let mut c = c; while let Some(h) = self.doc.mech.component(c).and_then(|c| c.holder) { c = h; } c }
    /// What was kept for how it stands now.
    fn kept_now<R>(&self, f: impl FnOnce(&mut Kept) -> R) -> R {
        let mut k = self.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // what a file says of the weight can be switched off without anything else changing
        let hefts = self.doc.robot.limbs.values().filter(|l| l.heft.is_some()).count();
        let mut of = (self.doc.mech.rev(), self.dressed, self.pieces.len() + (hefts << 32));
        // a hand that pulls and a movement change only where things are: what they weigh waits for the end of it
        if (self.pull.is_some() || self.play.is_some()) && (k.of.1, k.of.2) == (of.1, of.2) { of = k.of; }
        if k.of != of { *k = Kept { of, ..Kept::default() }; }
        f(&mut k)
    }
    fn sum<R: Copy>(&self, of: Option<CompId>, at: fn(&mut Sums) -> &mut Option<R>, f: impl FnOnce() -> R) -> R {
        if let Some(r) = self.kept_now(|k| k.sums.get_mut(&of).and_then(|s| *at(s))) { return r; }
        let r = f();
        self.kept_now(|k| *at(k.sums.entry(of).or_default()) = Some(r));
        r
    }
    /// Who holds what.
    pub fn tree(&self) -> Arc<Tree> { self.kept_now(|k| k.tree.get_or_insert_with(|| Arc::new(self.doc.mech.tree())).clone()) }
    /// The pieces of a component and of everything it holds.
    fn pieces_of(&self, of: Option<CompId>) -> impl Iterator<Item = &Piece> { let all = of.map(|o| self.doc.mech.all_in([o])); self.pieces.iter().filter(move |p| all.as_ref().is_none_or(|a| a.contains(&p.comp))) }
    /// Volume in mm³, mass in grams, and the centre of mass, of everything or of one component with what it holds.
    pub fn mass(&self, of: Option<CompId>) -> (f64, f64, Vec3) { self.sum(of, |s| &mut s.mass, || self.weigh(of)) }
    fn weigh(&self, of: Option<CompId>) -> (f64, f64, Vec3) {
        let (mut v, mut g, mut c) = (0.0, 0.0, Vec3::ZERO);
        for p in self.pieces_of(of) {
            let f = p.is();
            v += f.volume;
            if self.doc.robot.heft(p.comp.number()).is_some() { continue; }
            g += f.grams;
            c += p.local.then(&self.doc.mech.world(p.comp).transform()).point(f.middle) * f.grams;
        }
        // a robot out of a file weighs what the file says
        for (i, h) in self.doc.robot.limbs.iter().filter_map(|l| Some((CompId::new(*l.0), l.1.heft.as_ref()?))).filter(|l| of.is_none_or(|o| self.doc.mech.is_in(l.0, o))) {
            g += h.grams;
            c += self.doc.mech.world(i).transform().point(Vec3::new(h.middle[0], h.middle[1], h.middle[2])) * h.grams;
        }
        (v, g, if g > 0.0 { c / g } else { Vec3::ZERO })
    }
    /// How many bodies of it nobody has chosen a material for.
    pub fn open(&self, of: Option<CompId>) -> usize { self.sum(of, |s| &mut s.open, || self.pieces_of(of).filter(|p| p.is().open() && self.doc.robot.heft(p.comp.number()).is_none()).count()) }
    /// As it is saved: without a movement that only shows something.
    pub fn kept(&self) -> Assembly { let mut d = self.doc.clone(); if let Some(p) = &self.play { d.mech = p.before().clone(); } if let Some(m) = self.before_run() { d.mech = m.clone(); } d }
    /// The box around a component as it stands, or around all of them.
    pub fn bounds(&self, of: Option<CompId>) -> Aabb3 {
        self.sum(of, |s| &mut s.bounds, || self.pieces_of(of).filter(|p| !p.is().hide && !self.doc.hidden(p.comp)).fold(Aabb3::EMPTY, |b, p| b.union(boxed(p.is().shown.seen.mesh.bounds, &p.local.then(&self.doc.mech.world(p.comp).transform())))))
    }
}
fn boxed(b: Aabb3, t: &Transform) -> Aabb3 { if b.is_empty() { b } else { Aabb3::from_points(app_stage::corners(b).map(|p| t.point(p))) } }

const KINDS: [app_doc::app_joint::Kind; 8] = { use app_doc::app_joint::Kind::*; [Rigid, Turning, Sliding, Cylinder, Flat, Ball, Screw { pitch: 1.0 }, Slot] };
/// A name out of the file. What the program gives by itself, such as "Revolute 2", is one of these words and maybe a number, so it can be said
/// in the language of the window. All others are somebody's own.
fn given(name: &str, words: impl IntoIterator<Item = Said>) -> Said {
    let base = app_doc::assembly::plain_name(name);
    match words.into_iter().chain(app_doc::sets::words()).find(|w| *w == *base) { None => Said::name(name.to_string()), Some(w) if base == name => w, Some(w) => say!("{w} {}", &name[base.len() + 1..]) }
}
pub fn pose_name(name: &str) -> Said { given(name, [say!("Start"), say!("Pose")]) }
pub fn kind_name(k: &app_doc::app_joint::Kind) -> Said { use app_doc::app_joint::Kind::*; match k { Rigid => say!("Rigid"), Turning => say!("Revolute"), Sliding => say!("Slider"), Cylinder => say!("Cylindrical"), Flat => say!("Planar"), Ball => say!("Ball"), Screw { .. } => say!("Screw"), Slot => say!("Pin slot") } }

/// The true surfaces of a body, for the check whether things run into each other.
pub fn skin(s: &Shown) -> Skin {
    use kern_occt::show::Sits;
    let under = s.seen.faces.iter().map(|f| (match f.sits {
        Sits::Plane { .. } => Under::Flat,
        Sits::Cylinder { o, axis, r } => Under::Cylinder { o, axis, r },
        Sits::Cone { tip, axis, half } => Under::Cone { tip, axis, half },
        Sits::Sphere { o, r } => Under::Ball { o, r },
        Sits::Torus { o, axis, major, minor } => Under::Ring { o, axis, major, minor },
        Sits::Other => Under::Free,
    }, f.hollow)).collect();
    let b = s.seen.mesh.bounds.size();
    Skin { mesh: s.seen.mesh.clone(), under: Arc::new(under), chord: app_engine::fine_for(b.x.max(b.y).max(b.z).max(1.0)).chord }
}
pub fn forms(part: &Part, built: &app_engine::Built, shown: Vec<Shown>) -> Vec<Form> {
    let threads = crate::coils::threads_of(part, built);
    shown.into_iter().map(|s| {
        let (id, m) = (s.solid.id, s.solid.body.mass().ok());
        let (l, kind) = (part.look(id), part.material_of(id));
        let volume = m.as_ref().map_or(0.0, |m| m.volume);
        let faces = crate::wear::faces_of(part, &s.solid);
        let under = surface(kind);
        Form { metal: built.metals.get(&id).cloned(), skin: skin(&s), surface: under, wear: l.wear(), skins: crate::wear::skins(&faces, under), faces: Arc::new(faces), name: if l.name.is_empty() { part.circuit(id).map(|c| c.name(id.piece)).or_else(|| part.norm_name(id)).unwrap_or_default() } else { Said::name(l.name.clone()) }, material: kind.to_string(), volume, grams: material(kind).grams(volume), middle: m.map_or(Vec3::ZERO, |m| m.center), hide: l.hide, mouth: part.circuit(id).and_then(|c| mouth(c, id.piece)), threads: threads.iter().filter(|t| t.body == id).copied().collect(), shown: s }
    }).collect()
}

impl Work {
    /// Everything on the stage again, with colours and places.
    pub fn dress_asm(&mut self, t: T) {
        if self.bed.is_some() { return; }
        if self.benched { self.dress(t); return; }
        let Some(a) = &mut self.asm else { return };
        a.dressed += 1;
        let a = &*a;
        // those of the same shape are handed out again in the order in which they stood
        let mut old: HashMap<u64, std::collections::VecDeque<Item>> = HashMap::new();
        for i in std::mem::take(&mut self.scene.items) { old.entry(i.mesh.id).or_default().push_back(i); }
        for p in &a.pieces {
            let f = p.is();
            let mut i = old.get_mut(&f.shown.seen.mesh.id).and_then(std::collections::VecDeque::pop_front).unwrap_or_else(|| Item::new(f.shown.seen.mesh.clone()));
            let worn = a.worn(p).0;
            i.surface = worn.map_or(f.surface, |w| crate::wear::on_stage(w, f.surface));
            i.skins.clone_from(&f.skins);
            crate::wear::see_through(&mut i, a.seen_as(p), self.cut.open);
            i.visible = !f.hide && !a.doc.hidden(p.comp);
            (i.alpha, i.alpha_goal, i.ghost, i.edge_alpha, i.cap) = (1.0, 1.0, false, 1.0, !f.shown.solid.body.sheet);
            self.scene.items.push(i);
        }
        self.scene.look = if t.dark { Look::DARK } else { Look::LIGHT };
        self.put_boards();
        self.stand();
    }
    /// Puts every piece where its component is now.
    pub fn stand(&mut self) {
        if self.bed.is_some() { return; }
        let Some(a) = self.asm.as_ref().filter(|_| !self.benched) else { return };
        let mut at: HashMap<CompId, Transform> = HashMap::new();
        for (i, p) in a.pieces.iter().enumerate() {
            let w = *at.entry(p.comp).or_insert_with(|| match a.glide.as_ref().and_then(|g| g.from.get(&p.comp).map(|f| (g.since, *f))) {
                Some((since, from)) => between(from, a.doc.mech.world(p.comp), smooth((self.clock - since) / GLIDE)).transform(),
                None => a.doc.mech.world(p.comp).transform(),
            });
            let mut w = p.local.then(&w);
            if a.apart > 0.0 && let Some(v) = a.ways.get(i) { w = w.then(&Transform::translation(*v * a.apart)); }
            let step = a.howto.as_ref().and_then(|h| h.stands(i));
            if let Some((_, by)) = step { w = w.then(&Transform::translation(by)); }
            if let Some(q) = self.scene.items.get_mut(i) { q.place = w; if let Some((is, _)) = step { q.visible = is; } }
        }
        // a cut stays where it is while the parts go through it
        if self.cut.open { self.show_cut(); } else { self.boards_along(); self.cables_along(); }
        self.moved = true;
    }
    /// Blue is what is picked, teal what goes along with a joint, orange what runs into something.
    pub fn paint_asm(&mut self, t: T, at_once: bool) {
        if self.bed.is_some() { return; }
        if self.benched { self.paint(t, at_once); return; }
        let Some(a) = &self.asm else { return };
        let mech = &a.doc.mech;
        let goes: BTreeSet<CompId> = a.sel.iter().chain(&a.hot).filter_map(|s| if let On::Joint(j) = s { mech.joint(*j) } else { None }).flat_map(|j| a.behind(j.b.on)).chain(a.sel.iter().chain(&a.hot).filter_map(|s| if let On::Link(l) = s { a.linked(*l) } else { None }).flat_map(|l| [l.0, l.1])).collect();
        let set = mech.all_in(a.sel.iter().chain(&a.hot).filter_map(|s| if let On::Many(m) = s { Some(a.all_of(*m)) } else { None }).flatten());
        let bad = if a.apart > 0.0 || a.explode || a.howto.is_some() || a.stack.is_some() { BTreeSet::new() } else { a.orange() };
        let ends = a.stack.is_some().then(|| self.stack_colours(t));
        let all = |l: &[On]| mech.all_in(l.iter().filter_map(|s| if let On::Comp(c) = s { Some(*c) } else { None }));
        let (picked, hot) = (all(&a.sel), all(a.hot.as_slice()));
        for (i, p) in a.pieces.iter().enumerate() {
            let c = if bad.contains(&i) && !self.is_found(p.comp) { Some((t.orange, 0.5)) } else if a.mach.weak.contains(&p.comp) && (a.mach.page.is_some() || !picked.contains(&p.comp)) { Some((t.red, 0.45)) } else if picked.contains(&p.comp) { Some((t.blue, 0.42)) } else if hot.contains(&p.comp) { Some((t.blue, 0.2)) } else if set.contains(&p.comp) { Some((t.blue, 0.24)) } else if goes.contains(&p.comp) { Some((t.teal, 0.38)) } else { None };
            let Some(q) = self.scene.items.get_mut(i) else { continue };
            let step = a.howto.as_ref().and_then(|h| h.colour(i, t.dark));
            // most have no colour and had none
            if c.is_none() && step.is_none() && q.faces.is_plain() && q.edges.is_plain() { continue; }
            let (f, e) = (q.mesh.faces, q.mesh.edges.len());
            let c4 = |a: f32| if let Some((s, k)) = step { (a <= 0.0).then_some([s[0], s[1], s[2], k]) } else { c.map(|(c, k)| [c.0[0], c.0[1], c.0[2], if a > 0.0 { a } else { k }]) };
            let plain = self.bare && picked.contains(&p.comp);
            if let Some(l) = &ends { q.faces.set((0..f).filter_map(|k| l.get(&(i, k as usize)).map(|(c, a)| (k, [c.0[0], c.0[1], c.0[2], *a]))), at_once); q.edges.set(std::iter::empty(), at_once); continue; }
            q.faces.set((0..if plain { 0 } else { f }).filter_map(|i| c4(0.0).map(|c| (i, c))), at_once);
            q.edges.set((0..e).filter_map(|i| c4(0.8).map(|c| (i, c))), at_once);
        }
        self.paint_circuits();
        self.paint_cables(t, at_once);
        self.sight_paint(at_once);
        self.moved = true;
    }
    /// The component under a place of the window.
    pub fn comp_under(&self, p: app_ui::geom::Pt) -> Option<(CompId, Vec3, usize)> {
        let a = self.mounts()?;
        let (x, y) = self.local(p);
        let f = self.scene.face(&self.eye(), x, y)?;
        Some((a.pieces.get(f.item)?.comp, f.p, f.item))
    }
}
/// So long a component takes to its new place, in ms.
pub const GLIDE: f64 = 320.0;
fn smooth(t: f64) -> f64 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// A place on the way from one to another.
pub fn between(a: Place, b: Place, t: f64) -> Place {
    let near: f64 = a.turn.iter().zip(&b.turn).map(|(x, y)| x * y).sum();
    let s = if near < 0.0 { -1.0 } else { 1.0 };
    let q: [f64; 4] = std::array::from_fn(|i| a.turn[i] * (1.0 - t) + b.turn[i] * s * t);
    let l = q.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
    Place { turn: q.map(|v| v / l), at: a.at.lerp(b.at, t) }
}


impl Asm {
    /// What moves with a component when the joints before it move: itself and everything that hangs on it, away from the ground.
    pub fn behind(&self, c: CompId) -> BTreeSet<CompId> {
        let m = &self.doc.mech;
        // how far each one is from the ground, over the joints
        let mut far: HashMap<CompId, u32> = m.components().iter().filter(|c| c.ground).map(|c| (c.id, 0)).collect();
        if far.is_empty() && let Some(f) = m.components().first() { far.insert(f.id, 0); }
        let mut edge: Vec<CompId> = far.keys().copied().collect();
        let mut d = 0;
        let mut beside: HashMap<CompId, Vec<CompId>> = HashMap::new();
        for j in m.joints().iter().filter(|j| j.on) { for (a, b) in [(j.a.on, j.b.on), (j.b.on, j.a.on)] { beside.entry(a).or_default().push(b); } }
        let by = |c: &CompId| beside.get(c).map_or(&[][..], |l| l);
        while !edge.is_empty() {
            d += 1;
            let mut next = vec![];
            for a in &edge { for b in by(a) { if !far.contains_key(b) { far.insert(*b, d); next.push(*b); } } }
            edge = next;
        }
        let mut out = BTreeSet::from([c]);
        let mut open = vec![c];
        while let Some(c) = open.pop() {
            let me = far.get(&c).copied().unwrap_or(u32::MAX);
            for b in by(&c) { if far.get(b).copied().unwrap_or(u32::MAX) > me && out.insert(*b) { open.push(*b); } }
        }
        m.all_in(out).into_iter().collect()
    }
}
/// Where a cable goes into a part of a board, if that is a plug that says it.
fn mouth(c: &app_doc::circuit::Circuit, piece: u32) -> Option<(Vec3, Vec3)> {
    use app_doc::case::Look;
    let (b, q) = (&c.board, *c.blocks().get(piece.checked_sub(1)? as usize)?);
    let m = b.things[q.thing].mouth.as_ref()?;
    let (w, d) = (b.w / 2.0 + m.over, b.d / 2.0 + m.over);
    let (at, out) = match m.look { Look::Up => (Vec3::new(m.at, m.up, m.over), Vec3::Z), Look::Front => (Vec3::new(m.at, -d, m.up), -Vec3::Y), Look::Back => (Vec3::new(m.at, d, m.up), Vec3::Y), Look::Left => (Vec3::new(-w, m.at, m.up), -Vec3::X), Look::Right => (Vec3::new(w, m.at, m.up), Vec3::X) };
    // it is that of the other side of the board
    (0..3).all(|i| { let v = [at.x, at.y, at.z][i]; v > q.lo[i] - 1.5 && v < q.hi[i] + 1.5 }).then_some((at, out))
}

//! Builds a part: every step on the kernel, in order. What is still right is kept, what does not work says why and
//! what would help, and the other steps go on without it.
pub mod fault;
mod knows;
pub mod letters;
mod place;
mod run;
pub mod script;
pub mod shape;
pub mod sheet;
pub mod shown;
pub mod store;
pub mod thread;
pub mod ties;
pub mod words;

pub use fault::{Fault, Fix, Mend};
pub use knows::{Lines, mark};
pub use place::flat;
pub use run::Found;
pub use run::project::{Trail, smooth};
pub use shown::{Fine, Seen, fine_for};
pub use store::Key;

use app_doc::names::{Body as Name, Face, Pos};
use app_doc::steps::{Blend, Pick, RefMut};
use app_doc::{Part, Values};
use app_sketch::{ConId, EntityId, Piece, Point2, Regions, Sketch};
use kern_math::{Frame, Vec3};
use kern_occt::Body;
use kern_script::kernel::{Cancel, KernelError, Path};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex};
use store::{Mix, Store};

/// A body of a part.
#[derive(Clone)]
pub struct Solid {
    pub id: Name,
    pub body: Body,
    /// The same for the same shape made in the same way.
    pub key: Key,
    /// Names, in the order of the faces of the body.
    pub faces: Arc<Vec<Face>>,
}

/// A sketch in its place.
pub struct Flat { pub frame: Frame, pub plan: Arc<Plan> }

/// A sketch with all its sums worked out.
pub struct Plan {
    pub sketch: Sketch,
    pub regions: Regions,
    /// What is drawn, without helper lines.
    pub lines: Lines,
    /// Helper lines and the two axes as well.
    pub every: Vec<(u32, Piece)>,
}

impl Plan {
    pub fn of(sketch: Sketch) -> Self {
        let regions = sketch.regions();
        let every: Vec<(u32, Piece)> = sketch.entities().iter().filter_map(|e| Some((e.id.number(), sketch.piece(e.id)?))).chain([(EntityId::X.number(), Piece::Line { a: Point2::ZERO, b: Point2::new(1.0, 0.0) }), (EntityId::Y.number(), Piece::Line { a: Point2::ZERO, b: Point2::new(0.0, 1.0) })]).collect();
        let lines = Arc::new(sketch.entities().iter().filter(|e| !e.help).filter_map(|e| Some((e.id.number(), sketch.piece(e.id)?))).collect());
        Self { sketch, regions, lines, every }
    }
}

/// A shape that a step added or took away.
#[derive(Clone)]
pub struct Tool { pub body: Body, pub key: Key, pub how: Blend }

#[derive(Clone, Debug, PartialEq)]
pub enum Is {
    Fine,
    /// Switched off by hand.
    Off,
    /// Comes after the point the part is built to.
    Later,
    /// Needs a step that is not there.
    Waits(u32),
    Fails(Fault),
    /// Left out for speed.
    Skipped,
}

pub struct Done {
    pub id: u32,
    pub is: Is,
    pub ms: f64,
    /// It works, but something about it should be known.
    pub remarks: Vec<Fault>,
    /// All bodies as they are after it.
    pub bodies: Vec<Solid>,
    pub found: Vec<Found>,
    pub did: Did,
}

/// What a step came to: where it lies, how far it goes, what it works on. Bodies, edges and faces are those from before it.
#[derive(Clone, Debug, Default)]
pub struct Did {
    /// The flat place it starts from.
    pub frame: Option<Frame>,
    pub shapes: Vec<shape::Shape>,
    /// From where to where along the normal of that place.
    pub span: Option<(f64, f64)>,
    /// A point on each line it goes by, and its direction.
    pub axes: Vec<(Vec3, Vec3)>,
    pub way: Option<Path>,
    /// The edges or the faces it works on.
    pub on: Vec<(Name, Vec<usize>)>,
    /// The faces that the first of two sizes is measured on.
    pub sides: Vec<(Name, Vec<usize>)>,
    /// Every time it joined, cut or overlapped: how, and with which bodies.
    pub met: Vec<(Blend, Vec<Name>)>,
    /// Where threads run, in the order of `on`.
    pub threads: Vec<thread::Winding>,
    /// The marks of copies, each with the mark of what was copied.
    pub copies: Vec<(u32, u32)>,
    /// The letters on a round face. Those on a flat one are only `shapes`.
    pub letters: Vec<Stood>,
}

/// A letter on a round face: its shapes are drawn flat in `frame`, and it fills the space `under` them.
#[derive(Clone, Debug, PartialEq)]
pub struct Stood { pub no: u32, pub frame: Frame, pub shapes: Vec<shape::Shape>, pub under: sheet::Under }

pub struct Built {
    /// One for every step of the part.
    pub steps: Vec<Done>,
    pub bodies: Vec<Solid>,
    pub flats: BTreeMap<u32, Arc<Flat>>,
    pub planes: BTreeMap<u32, Frame>,
    /// Lines of drawings that were projected onto the part.
    pub trails: BTreeMap<u32, Arc<Vec<Trail>>>,
    pub tools: BTreeMap<u32, Vec<Tool>>,
    pub values: Values,
    pub ms: f64,
}
impl Built {
    pub fn step(&self, id: u32) -> Option<&Done> { self.steps.iter().find(|s| s.id == id) }
    pub fn failed(&self) -> usize { self.steps.iter().filter(|s| matches!(s.is, Is::Fails(_) | Is::Waits(_))).count() }
    pub fn body(&self, id: Name) -> Option<&Solid> { self.bodies.iter().find(|b| b.id == id) }

    /// Writes back into the part where everything was found and how its sketches came out, so that the next build
    /// starts from there. Nothing of it changes what the part is.
    pub fn refresh(&self, part: &mut Part) {
        for d in &self.steps {
            let far = |a: Pos, b: Pos| (0..3).any(|i| (a[i] - b[i]).abs() > 1e-3);
            let face = |f: &Face| d.found.iter().find_map(|q| match q { Found::Face(a, b) if a == f && !far(a.near, f.near) => Some(*b), _ => None }).filter(|b| b != f || far(b.near, f.near));
            let edge = |e: &app_doc::Edge| d.found.iter().find_map(|q| match q { Found::Edge(a, b) if a == e => Some(*b), _ => None }).filter(|b| b != e);
            let plan = self.flats.get(&d.id).map(|f| &f.plan.sketch);
            let Some(s) = part.step(d.id) else { continue };
            let news = s.refs().iter().any(|r| match r { app_doc::steps::Ref::Face(f) => face(f).is_some(), app_doc::steps::Ref::Edge(e) => edge(e).is_some(), _ => false }) || plan.is_some_and(|p| s.sketch().is_some_and(|q| q != p));
            if !news { continue; }
            let Some(s) = part.step_mut(d.id) else { continue };
            for r in s.refs_mut() { match r { RefMut::Face(f) => if let Some(n) = face(f) { *f = n; }, RefMut::Edge(e) => if let Some(n) = edge(e) { *e = n; }, _ => {} } }
            if let (Some(p), Some(q)) = (plan, s.sketch_mut()) { *q = p.clone(); }
        }
    }
}

/// How to build.
#[derive(Clone, Default)]
pub struct Order {
    /// Only this many steps. None means as many as the part says.
    pub upto: Option<usize>,
    /// Without rounds and chamfers that would have to be made anew, while a number is being dragged.
    pub quick: bool,
    /// The step in hand, which is always made. 0 for none.
    pub hand: u32,
    pub cancel: Cancel,
    /// The step in work, for showing how far it is.
    pub at: Arc<AtomicU32>,
}

/// Numbers for the kernel to mark faces with. They stay the same as long as the program runs, because bodies made
/// earlier carry them.
#[derive(Default)]
struct Tags { by: HashMap<(u32, u32, u32), u32>, names: Vec<(u32, u32)> }

#[derive(Default)]
pub struct Engine {
    pub store: Store,
    tags: Mutex<Tags>,
    plans: Mutex<HashMap<Key, Result<Arc<Plan>, Fault>>>,
}

impl Engine {
    /// `None` when it was stopped by `how.cancel`.
    pub fn build(&self, part: &Part, how: &Order) -> Option<Built> { run::Run::new(self, part, how).all() }

    pub fn seen(&self, s: &Solid, fine: Fine) -> Result<Arc<Seen>, KernelError> { self.shape(&s.body, s.key, fine) }
    pub fn shape(&self, b: &Body, key: Key, fine: Fine) -> Result<Arc<Seen>, KernelError> { self.store.seen(Mix::new("seen").key(key).nums([fine.chord, fine.turn]).done(), || Seen::new(b, fine).map(Arc::new)) }

    /// Whether a change makes a step work without breaking another.
    pub fn helps(&self, part: &Part, step: u32, fix: &Fix, how: &Order) -> bool {
        let mut p = part.clone();
        if fix.apply(&mut p).is_err() { return false; }
        let Some(was) = self.build(part, how) else { return false };
        self.build(&p, how).is_some_and(|b| b.failed() < was.failed() && b.step(step).is_none_or(|d| matches!(d.is, Is::Fine)))
    }

    fn tag(&self, key: (u32, u32, u32), name: impl FnOnce(&Tags) -> (u32, u32)) -> u32 {
        let Ok(mut t) = self.tags.lock() else { return 0 };
        if let Some(n) = t.by.get(&key) { return *n; }
        let name = name(&t);
        t.names.push(name);
        let n = t.names.len() as u32;
        t.by.insert(key, n);
        n
    }
    fn own(&self, step: u32, copy: u32) -> u32 { self.tag((0, step, copy), |_| (step, copy)) }
    /// For something that was moved by a step but is still called after the one that made it.
    fn moved(&self, by: u32, was: u32) -> u32 { self.tag((1, by, was), |t| t.names.get(was as usize - 1).copied().unwrap_or((0, 0))) }
    fn name(&self, tag: u32) -> (u32, u32) { self.tags.lock().ok().and_then(|t| t.names.get((tag as usize).checked_sub(1)?).copied()).unwrap_or((0, 0)) }

    /// A sketch with its sums worked out and solved again where one changed.
    fn plan(&self, s: &Sketch, v: &Values) -> Result<Arc<Plan>, Fault> {
        let mut change: Vec<(ConId, f64)> = vec![];
        for c in s.constraints() { if let Some(t) = &c.text { let x = v.of(t).map_err(|e| Fault::new(format!("A size of its sketch does not work: {e}")))?; if (x - c.value).abs() > 1e-9 { change.push((c.id, x)); } } }
        let key = change.iter().fold(Mix::new("plan").text(&s.to_text()), |m, c| m.int(c.0.number()).num(c.1)).done();
        if let Some(p) = self.plans.lock().ok().and_then(|p| p.get(&key).cloned()) { return p; }
        let work = || {
            let mut sketch = s.clone();
            if !change.is_empty() { sketch.set_all(&change).map_err(|e| Fault::new(e.why))?; }
            Ok(Arc::new(Plan::of(sketch)))
        };
        let p = work();
        if let Ok(mut all) = self.plans.lock() { if all.len() > 4000 { all.clear(); } all.insert(key, p.clone()); }
        p
    }
}

/// What a click on a body stands for.
pub fn pick_face(s: &Solid, face: usize) -> Option<Pick> { s.faces.get(face).map(|f| Pick::Face(*f)) }
pub fn pick_edge(s: &Solid, edge: usize) -> Option<Pick> {
    let e = s.body.edges().ok()?.get(edge)?;
    Some(Pick::Edge(app_doc::Edge::new(*s.faces.get(e.faces[0])?, *s.faces.get(e.faces[1])?, place::pos(e.mid))))
}

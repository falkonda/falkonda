//! Builds a part: every step on the kernel, in order. What is still right is kept, what does not work says why and
//! what would help, and the other steps go on without it.
pub mod bars;
pub mod boards;
pub mod cuts;
pub mod cutout;
pub mod family;
pub mod fault;
mod knows;
pub mod lettering;
pub mod letters;
pub mod points;
pub mod repeat;
pub mod metal;
pub mod press;
mod place;
mod run;
pub use run::flex::Curled;
pub mod script;
pub mod shape;
pub mod sheet;
pub mod shown;
pub mod skin;
pub mod store;
pub mod thread;
pub mod ties;
pub mod twin;
pub mod words;
mod vary;

pub use run::plastic::{Good, Say, Worked};
pub use fault::{Fault, Fix, Mend};
pub use knows::{Lines, mark};
pub use place::flat;
pub use run::Found;
pub use run::mould::Molded;
pub use run::project::{Trail, smooth};
pub use run::bridge::ends;
pub use run::curve::length;
pub use shown::{Fine, Seen, fine_for, fine_for_all, rough, simpler};
use ecad_say::{Said, say};
use shown::MANY;
pub use store::Key;

use app_doc::names::{Body as Name, Face, Pos};
use app_doc::steps::{Blend, Pick, RefMut};
use app_doc::{Part, Values};
use app_sketch::{ConId, EntityId, Piece, Point2, Regions, Sketch};
use kern_math::{Frame, Vec3};
use kern_occt::Body;
use kern_script::kernel::{Cancel, KernelError, Path};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU32, AtomicU64};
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
    /// With the copies of its patterns as lines like all others.
    pub sketch: Sketch,
    /// The same without them, as it was drawn.
    pub drawn: Sketch,
    pub repeats: Vec<repeat::Copies>,
    pub regions: Regions,
    /// What is drawn, without helper lines.
    pub lines: Lines,
    /// Helper lines and the two axes as well.
    pub every: Vec<(u32, Piece)>,
    /// Its texts, and the letters of each.
    pub texts: Vec<(lettering::Want, Vec<letters::Letter>)>,
}

impl Plan {
    pub fn of(sketch: Sketch) -> Self { Self::with(sketch.clone(), sketch, vec![], vec![]) }
    /// With the texts that stand on it, and its patterns.
    pub fn written(sketch: Sketch, texts: impl IntoIterator<Item = lettering::Want>, repeats: Vec<repeat::Copies>) -> Result<Self, Said> {
        let texts = texts.into_iter().map(|w| lettering::set(&sketch, &w).map(|l| (w, l))).collect::<Result<_, _>>()?;
        let full = if repeats.is_empty() { sketch.clone() } else { repeat::full(&sketch, &repeats).map_err(|e| say!("A pattern does not work: {e}"))? };
        Ok(Self::with(full, sketch, texts, repeats))
    }
    fn with(sketch: Sketch, drawn: Sketch, texts: Vec<(lettering::Want, Vec<letters::Letter>)>, repeats: Vec<repeat::Copies>) -> Self {
        let ink: Vec<(u32, Piece)> = texts.iter().flat_map(|t| &t.1).flat_map(|l| &l.shapes).flat_map(shape::Shape::all).cloned().collect();
        let mut regions = lettering::regions(&sketch, texts.iter().map(|t| (t.0.of.id, &t.1[..])));
        let sets = repeat::sets(&regions, &repeats);
        regions.sets.extend(sets);
        let every: Vec<(u32, Piece)> = sketch.entities().iter().filter_map(|e| Some((e.id.number(), sketch.piece(e.id)?))).chain([(EntityId::X.number(), Piece::Line { a: Point2::ZERO, b: Point2::new(1.0, 0.0) }), (EntityId::Y.number(), Piece::Line { a: Point2::ZERO, b: Point2::new(0.0, 1.0) })]).collect();
        let lines = Arc::new(sketch.entities().iter().filter(|e| !e.help).filter_map(|e| Some((e.id.number(), sketch.piece(e.id)?))).chain(ink).collect());
        Self { sketch, drawn, repeats, regions, lines, every, texts }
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
    /// Where bodies grew or shrank from.
    pub middle: Option<Vec3>,
    pub way: Option<Path>,
    /// Where the edge of a board stands on the face of another, and what holds them.
    pub meets: Vec<(Name, Name, Vec3, app_wood::Bind)>,
    /// Where a bridge begins and ends, and which way the curves there would go on.
    pub ends: Vec<(Vec3, Vec3)>,
    /// The curves to choose from where two things meet, as they are seen.
    pub choice: Arc<Vec<Vec<Vec3>>>,
    /// The edges or the faces it works on.
    pub on: Vec<(Name, Vec<usize>)>,
    /// How a patch goes over beside each run of edges.
    pub joins: Vec<(Name, Vec<usize>, app_doc::steps::Joint)>,
    /// The lines it runs through that are no edges, in their order.
    pub leads: Vec<Path>,
    /// The lines of both families of a net in the order in which they stand, by their place in the lists of the step.
    pub order: [Vec<usize>; 2],
    /// The faces that the first of two sizes is measured on.
    pub sides: Vec<(Name, Vec<usize>)>,
    /// With an angle: how far each edge was cut back on its other side.
    pub backs: Vec<f64>,
    /// What lies before the surface that split it; the names are those from after it.
    pub before: Vec<Name>,
    /// Every time it joined, cut or overlapped: how, and with which bodies.
    pub met: Vec<(Blend, Vec<Name>)>,
    /// What a pattern repeats and its copies, by their place in both directions: where the middle of each is, and whether it is there.
    pub places: Vec<((u32, u32), Vec3, bool)>,
    /// The middles of holes, as they lie in the drawing.
    pub spots: Vec<Point2>,
    /// How far apart the copies of a ring are, in degrees.
    pub gap: f64,
    /// How wide the bore of a hole begins, how wide it ends, and how far down that is.
    pub drill: Option<(f64, f64, f64)>,
    /// Where threads run, in the order of `on`.
    pub threads: Vec<thread::Winding>,
    /// The marks of copies, each with the mark of what was copied.
    pub copies: Vec<(u32, u32)>,
    /// The letters on a round face. Those on a flat one are only `shapes`.
    pub letters: Vec<Stood>,
    /// What sheets were cut and grown by, in this order, each with its body.
    pub prisms: Vec<(Name, run::metal::Prism)>,
    /// What the sizes of plastic shapes came to, and what there is to say about them.
    pub worked: Option<Arc<run::plastic::Worked>>,
    /// Where the bars of a frame meet.
    pub corners: Vec<bars::Corner>,
    /// The cage of a soft form, in the space of the part.
    pub forms: Option<Arc<kern_form::Cage>>,
    /// How bodies were bent, twisted, tapered or stretched.
    pub curled: Option<Arc<run::flex::Curled>>,
}

/// A letter on a round face: its shapes are drawn flat in `frame`, and it fills the space `under` them.
#[derive(Clone, Debug, PartialEq)]
pub struct Stood { pub no: u32, pub frame: Frame, pub shapes: Vec<shape::Shape>, pub under: sheet::Under }

pub struct Built {
    /// One for every step of the part.
    pub steps: Vec<Done>,
    pub bodies: Vec<Solid>,
    /// The parts beside it that it takes from, by their steps, where they stand as seen from this one.
    pub near: run::beside::Near,
    pub flats: BTreeMap<u32, Arc<Flat>>,
    pub planes: BTreeMap<u32, Frame>,
    /// A point on every axis that has a step, and its direction.
    pub axles: BTreeMap<u32, (Vec3, Vec3)>,
    pub dots: BTreeMap<u32, Vec3>,
    /// Lines of drawings that were projected onto the part.
    pub trails: BTreeMap<u32, Arc<Vec<Trail>>>,
    pub tools: BTreeMap<u32, Vec<Tool>>,
    /// The bodies that are bent from sheet, and what holds for them.
    pub metals: BTreeMap<Name, metal::Metal>,
    /// What is known of each mould, by its step.
    pub moulds: BTreeMap<u32, Arc<Molded>>,
    /// The bodies that are bars of a frame, and the plates that belong to them.
    pub bars: BTreeMap<Name, Arc<bars::Bar>>,
    pub plates: BTreeMap<Name, run::frame::Plate>,
    /// The bodies that are boards of wood, and for each step what is bought to hold them together, with the board it goes by: a copy of that needs them again.
    pub boards: BTreeMap<Name, Arc<app_wood::Board>>,
    pub fits: BTreeMap<u32, ((u32, u32), Vec<app_wood::Fit>)>,
    pub values: Values,
    pub ms: f64,
}
impl Built {
    pub fn step(&self, id: u32) -> Option<&Done> { self.steps.iter().find(|s| s.id == id) }
    /// Steps that do not work, and those that wait for them. What was left out together with a step that is switched off does not count.
    pub fn failed(&self) -> usize { self.steps.iter().filter(|s| matches!(s.is, Is::Fails(_) | Is::Waits(_)) && self.left_out(s.id).is_none()).count() }
    pub fn body(&self, id: Name) -> Option<&Solid> { self.bodies.iter().find(|b| b.id == id) }
    /// The flat place that a face of a part beside this one is.
    pub fn frame_beside(&self, f: &Face) -> Option<kern_math::Frame> {
        let of = self.near.get(&f.step)?;
        let (b, i) = run::Run::face_in(of, f)?;
        match kern_occt::show::lies(&of[b].body).ok()?.get(i)?.sits { kern_occt::show::Sits::Plane { o, n } => Some(flat(o, n)), _ => None }
    }

    /// Writes back into the part where everything was found and how its sketches came out, so that the next build
    /// starts from there. Nothing of it changes what the part is.
    pub fn refresh(&self, part: &mut Part) {
        for d in &self.steps {
            let far = |a: Pos, b: Pos| (0..3).any(|i| (a[i] - b[i]).abs() > 1e-3);
            let face = |f: &Face| d.found.iter().find_map(|q| match q { Found::Face(a, b) if a == f && !far(a.near, f.near) => Some(*b), _ => None }).filter(|b| b != f || far(b.near, f.near));
            let edge = |e: &app_doc::Edge| d.found.iter().find_map(|q| match q { Found::Edge(a, b) if a == e => Some(*b), _ => None }).filter(|b| b != e);
            let plan = self.flats.get(&d.id).map(|f| &f.plan.drawn);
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
    /// What fails says so at once, without looking for a size that would have worked.
    pub brief: bool,
    /// The step in work, for showing how far it is.
    pub at: Arc<AtomicU32>,
    /// How much of a long step is done, and of how much: see [`Order::told`].
    pub far: Arc<AtomicU64>,
    /// Is shown what is ready of a large file while the rest of it is still being read, from any thread.
    pub eyes: Option<Arc<dyn Fn(Glimpse) + Send + Sync>>,
}

/// Something of a large file that is still being read.
pub enum Glimpse {
    /// Comes first: about where all of it will be.
    All(kern_math::Aabb3),
    /// A body as fine as it will be in the end, and everywhere it stands.
    Body(Arc<Seen>, Vec<(Name, kern_math::Transform)>),
}
impl Order {
    pub fn tell(&self, done: usize, of: usize) { self.far.store((done as u64) << 32 | of as u64 & 0xffff_ffff, std::sync::atomic::Ordering::Relaxed); }
    /// Reads back what [`Order::tell`] wrote. Nothing when there is nothing to tell.
    pub fn told(far: &AtomicU64) -> Option<(u32, u32)> { let n = far.load(std::sync::atomic::Ordering::Relaxed); (n as u32 > 0).then_some(((n >> 32) as u32, n as u32)) }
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
    /// The keys of large texts, so that a file of 200 MB is not gone through again for every change.
    texts: Mutex<Vec<(std::sync::Weak<String>, Key)>>,
    /// How finely large things were shown, the last one at the end.
    fines: Mutex<Vec<Fine>>,
    besides: Mutex<run::beside::Known>,
}

impl Engine {
    /// `None` when it was stopped by `how.cancel`.
    pub fn build(&self, part: &Part, how: &Order) -> Option<Built> { run::Run::new(self, part, how).all() }

    pub(crate) fn text(&self, t: &Arc<String>) -> Key {
        type Known = Vec<(std::sync::Weak<String>, Key)>;
        let known = |l: &Known| l.iter().find(|e| e.0.as_ptr() == Arc::as_ptr(t)).map(|e| e.1);
        if let Some(k) = self.texts.lock().ok().and_then(|mut l| { l.retain(|e| e.0.strong_count() > 0); known(&l) }) { return k; }
        // Nobody waits for this meanwhile: a core that waits cannot help with it, and all of them could end up waiting.
        // (a large file in stretches, on all cores)
        let parts: Vec<Key> = { use rayon::prelude::*; t.as_bytes().par_chunks(4 << 20).map(|c| Mix::new("stretch").bytes(c).done()).collect() };
        let k = parts.into_iter().fold(Mix::new("text").int(t.len() as u64), Mix::key).done();
        if let Ok(mut l) = self.texts.lock() && known(&l).is_none() { l.push((Arc::downgrade(t), k)); }
        k
    }

    /// How many faces each solid of a STEP file has, by its place in the file, if the file was read already.
    pub fn faces_in(&self, step: u32, data: &Arc<String>) -> Option<Vec<usize>> {
        let got = self.store.kept(run::file_key(self, step, data))?.unwrap_or_else(|_| store::Got { bodies: vec![], remarks: vec![], nos: None, off: None });
        let mut out = vec![];
        for (b, n) in got.bodies.iter().zip(got.nos.unwrap_or_default()) { let n = n as usize; if out.len() <= n { out.resize(n + 1, 0); } out[n] = b.parts.faces.len(); }
        Some(out)
    }

    /// Many bodies at once, on all cores and equal ones only once. `heard` is told how many are done; `false` stops it, and then
    /// there is nothing.
    pub fn seen_all(&self, l: &[Solid], fine: Fine, heard: &(dyn Fn(usize) -> bool + Sync)) -> Option<Vec<Result<Arc<Seen>, KernelError>>> {
        use rayon::prelude::*;
        let done = std::sync::atomic::AtomicUsize::new(0);
        let step = || heard(done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1);
        let mut first: HashMap<u64, &Body> = HashMap::new();
        for s in l { let b = s.body.kin().map_or(&s.body, |k| k.0); first.entry(b.id()).or_insert(b); }
        // the largest first, so that no core is left alone with it at the end
        let mut first: Vec<&Body> = first.into_values().collect();
        first.sort_by_key(|b| (std::cmp::Reverse(b.parts.faces.len()), b.id()));
        let first: HashMap<u64, Result<Arc<Seen>, KernelError>> = first.into_par_iter().with_max_len(1).map(|b| step().then(|| (b.id(), self.seen_of(b, fine)))).collect::<Option<_>>()?;
        l.par_iter().map(|s| {
            let Some((k, t)) = s.body.kin() else { return Some(first[&s.body.id()].clone()) };
            step().then(|| first[&k.id()].clone().and_then(|f| self.store.seen(Mix::new("seen").key(s.key).nums([fine.chord, fine.turn, fine.small]).done(), || Ok(Arc::new(f.moved(&s.body, t))))))
        }).collect()
    }

    /// How finely to show something of this size with so many faces. As before if that was about right too: one more hole in a whole
    /// machine, or a size that was only guessed before it was read, is no reason to divide all of its faces again.
    pub fn fine(&self, size: f64, faces: usize) -> Fine {
        let want = fine_for_all(size, faces);
        if faces <= MANY { return want; }
        let Ok(mut l) = self.fines.lock() else { return want };
        let near = |a: f64, b: f64| (0.6..=1.15).contains(&(a / b));
        if let Some(f) = l.iter().rev().find(|f| near(f.chord, want.chord) && near(f.turn, want.turn)) { return *f; }
        if l.len() > 7 { l.remove(0); }
        l.push(want);
        want
    }
    /// A body that belongs to something larger, as [`Engine::seen_all`] shows it.
    pub(crate) fn seen_of(&self, b: &Body, fine: Fine) -> Result<Arc<Seen>, KernelError> { self.store.seen(Self::seen_key(b, fine), || Seen::new(b, fine).map(Arc::new)) }

    fn seen_key(b: &Body, fine: Fine) -> Key { Mix::new("seen of").int(b.id()).nums([fine.chord, fine.turn, fine.small]).done() }
    /// How many faces [`Engine::seen_all`] would have to work out anew.
    pub fn unseen(&self, l: &[Solid], fine: Fine) -> usize {
        let mut had = std::collections::HashSet::new();
        l.iter().map(|s| s.body.kin().map_or(&s.body, |k| k.0)).filter(|b| had.insert(b.id()) && !self.store.has(Self::seen_key(b, fine))).map(|b| b.parts.faces.len()).sum()
    }

    pub fn seen(&self, s: &Solid, fine: Fine) -> Result<Arc<Seen>, KernelError> { self.shape(&s.body, s.key, fine) }
    pub fn shape(&self, b: &Body, key: Key, fine: Fine) -> Result<Arc<Seen>, KernelError> { self.store.seen(Mix::new("seen").key(key).nums([fine.chord, fine.turn, fine.small]).done(), || Seen::new(b, fine).map(Arc::new)) }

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
    fn plan(&self, s: &Sketch, v: &Values, texts: Vec<lettering::Want>, repeats: Vec<repeat::Copies>) -> Result<Arc<Plan>, Fault> {
        let mut change: Vec<(ConId, f64)> = vec![];
        for c in s.constraints() { if let Some(t) = &c.text { let x = v.of(t).map_err(|e| Fault::new(say!("A size of its sketch does not work: {}", e.english())))?; if (x - c.value).abs() > 1e-9 { change.push((c.id, x)); } } }
        let key = change.iter().fold(Mix::new("plan").text(&s.to_text()), |m, c| m.int(c.0.number()).num(c.1));
        let key = texts.iter().fold(key, |m, t| m.text(&t.key()));
        let key = repeats.iter().fold(key, |m, r| m.text(&r.key())).done();
        if let Some(p) = self.plans.lock().ok().and_then(|p| p.get(&key).cloned()) { return p; }
        let work = || {
            let mut sketch = s.clone();
            if !change.is_empty() { sketch.set_all(&change).map_err(|e| Fault::new(e.why))?; }
            Plan::written(sketch, texts, repeats).map(Arc::new).map_err(Fault::new)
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

#[cfg(test)]
mod tests {
    use super::*;
    /// The key of a large file is worked out on all cores. Other cores that ask for one meanwhile must not hold it up.
    #[test]
    fn many_ask_for_the_key_of_a_large_file() {
        use rayon::prelude::*;
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for round in 0..4 {
                let (e, t) = (Engine::default(), Arc::new(round.to_string().repeat(20 << 20)));
                let ask = || (0..64).into_par_iter().with_max_len(1).map(|_| e.text(&t)).collect::<Vec<Key>>();
                // from the pool and from beside it, as the window does
                let l = std::thread::scope(|s| { let v: Vec<_> = (0..8).map(|i| { let (e, t, ask) = (&e, &t, &ask); s.spawn(move || if i % 2 == 0 { vec![e.text(t)] } else { ask() }) }).collect(); v.into_iter().flat_map(|h| h.join().unwrap()).collect::<Vec<_>>() });
                assert!(l.iter().all(|k| *k == l[0]));
                assert_eq!(e.texts.lock().unwrap().len(), 1);
            }
            done.send(()).unwrap();
        });
        wait.recv_timeout(std::time::Duration::from_secs(60)).expect("the cores wait for each other");
    }
}

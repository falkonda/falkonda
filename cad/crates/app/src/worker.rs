//! Builds parts on a thread of its own, so that the window never waits. Only the newest order counts: one that
//! still waits is replaced, and a complete build that is already going on is stopped. A quick one is always
//! finished, or a moving hand would never see anything.
use ecad_say::say;
use crate::app::App;
use crate::fault::guard;
use app_doc::Part;
use app_engine::{Built, Engine, Fine, Glimpse, Key, Order, Seen, Solid, rough};
use kern_math::Aabb3;
use kern_script::kernel::Cancel;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// A body as the stage and the pointer need it.
#[derive(Clone)]
pub struct Shown { pub solid: Solid, pub seen: Arc<Seen>, /** Edges without a corner between them have the same number. */ pub chains: Arc<Vec<u32>> }

pub struct Job { pub no: u64, pub work: u32, pub part: Part, pub quick: bool, /** The step in hand, 0 for none. */ pub hand: u32, /** Only this many steps, while one of them is changed. */ pub upto: Option<usize> }
pub struct Reply {
    pub no: u64, pub work: u32, pub quick: bool, pub built: Arc<Built>, pub shown: Vec<Shown>,
    /// The bodies as they were before the step in hand.
    pub before: Vec<Shown>,
    /// Why a body cannot be shown.
    pub dull: Option<String>,
    /// How long all of it took.
    pub ms: f64,
    /// A first look at something large. The same comes again soon, finer.
    pub more: bool,
}
/// Every step is built, now the bodies are made ready for the stage.
pub const SHOWING: u32 = u32::MAX;
/// Something worked out elsewhere, brought back to the window's thread.
pub type Later = Box<dyn FnOnce(&mut App) + Send>;
/// Parts of a large file that is still being read, for the build that was ordered as `no`.
pub struct Early { pub no: u64, pub work: u32, pub all: Vec<Glimpse> }
pub enum Out { Built(Reply), Early(Early), Later(Later), /** Something looked at by the way: the view stays as it is unless it says so itself. */ Quiet(Later) }

#[derive(Default)]
struct Slot { job: Option<Job>, running: Option<(Cancel, bool)>, quit: bool }
#[derive(Default)]
struct Shared { slot: Mutex<Slot>, bell: Condvar, wake: Mutex<Option<Box<dyn Fn() + Send>>>, at: Arc<AtomicU32>, far: Arc<AtomicU64>, busy: AtomicUsize, saves: AtomicUsize }
/// Counts what is being written, also where the writing goes wrong.
struct Saves(Arc<Shared>);
impl Drop for Saves { fn drop(&mut self) { self.0.saves.fetch_sub(1, Ordering::SeqCst); } }
impl Shared { fn ring(&self) { if let Ok(w) = self.wake.lock() && let Some(w) = &*w { w(); } } }

pub struct Worker { pub engine: Arc<Engine>, shared: Arc<Shared>, out: Receiver<Out>, send: Sender<Out> }

impl Worker {
    pub fn new() -> Self {
        let (send, out) = channel();
        let (engine, shared) = (Arc::new(Engine::default()), Arc::new(Shared::default()));
        let w = Self { engine: engine.clone(), shared: shared.clone(), out, send: send.clone() };
        let run = move || {
            let mut chains: HashMap<Key, Arc<Vec<u32>>> = HashMap::new();
            loop {
                let (job, cancel) = {
                    let Ok(mut s) = shared.slot.lock() else { return };
                    loop {
                        if s.quit { return; }
                        if let Some(j) = s.job.take() { let c = Cancel::default(); s.running = Some((c.clone(), j.quick)); break (j, c); }
                        let Ok(n) = shared.bell.wait(s) else { return };
                        s = n;
                    }
                };
                let done = guard(say!("while a part was built"), || build(&engine, job, cancel, shared.at.clone(), shared.far.clone(), &mut chains, &(Arc::new({ let (send, shared) = (send.clone(), shared.clone()); move |o| { let _ = send.send(o); shared.ring(); } }) as Tell)));
                if let Ok(mut s) = shared.slot.lock() { s.running = None; }
                match done { Ok(Some(r)) => { let _ = send.send(Out::Built(r)); } Ok(None) => {} Err(p) => { let _ = send.send(Out::Later(Box::new(move |a| a.stumbled(p)))); } }
                shared.ring();
            }
        };
        let _ = std::thread::Builder::new().name("build".into()).stack_size(64 << 20).spawn(run);
        w
    }

    /// Called from the other threads when something is ready.
    pub fn on_ready(&self, f: impl Fn() + Send + 'static) { if let Ok(mut w) = self.shared.wake.lock() { *w = Some(Box::new(f)); } }

    /// Tells the window from any thread that there is something to look at.
    pub fn ringer(&self) -> impl Fn() + Send + Sync + Clone + 'static { let s = self.shared.clone(); move || s.ring() }

    pub fn build(&self, job: Job) {
        let Ok(mut s) = self.shared.slot.lock() else { return };
        if let Some((c, false)) = &s.running { c.cancel(); }
        s.job = Some(job);
        self.shared.bell.notify_one();
    }

    /// Work that takes time, on a thread of its own. What it gives back is run by the window.
    pub fn later<R: FnOnce(&mut App) + Send + 'static>(&self, f: impl FnOnce(&Engine) -> R + Send + 'static) { self.beside(f, Out::Later); }
    /// The same for what happens again and again without anybody asking for it.
    pub fn quiet<R: FnOnce(&mut App) + Send + 'static>(&self, f: impl FnOnce() -> R + Send + 'static) { self.beside(move |_| f(), Out::Quiet); }
    /// The same for what goes to the disk, which can be a slow one. Nothing of it may be cut off when the window closes, see [`Worker::saving`].
    pub fn save<R: FnOnce(&mut App) + Send + 'static>(&self, f: impl FnOnce() -> R + Send + 'static) {
        self.shared.saves.fetch_add(1, Ordering::SeqCst);
        let on = Saves(self.shared.clone());
        self.beside(move |_| { let r = f(); drop(on); r }, Out::Later);
    }
    pub fn saving(&self) -> bool { self.shared.saves.load(Ordering::SeqCst) > 0 }
    /// Whether there is work besides writing.
    pub fn works(&self) -> bool { self.shared.busy.load(Ordering::SeqCst) > self.shared.saves.load(Ordering::SeqCst) || self.building() }
    fn beside<R: FnOnce(&mut App) + Send + 'static>(&self, f: impl FnOnce(&Engine) -> R + Send + 'static, as_out: fn(Later) -> Out) {
        let (engine, send, shared) = (self.engine.clone(), self.send.clone(), self.shared.clone());
        shared.busy.fetch_add(1, Ordering::SeqCst);
        let run = move || {
            let _ = send.send(match guard(say!("beside the window"), || f(&engine)) { Ok(r) => as_out(Box::new(r)), Err(p) => Out::Later(Box::new(move |a| a.stumbled(p))) });
            shared.busy.fetch_sub(1, Ordering::SeqCst);
            shared.ring();
        };
        if std::thread::Builder::new().name("later".into()).stack_size(64 << 20).spawn(run).is_err() { self.shared.busy.fetch_sub(1, Ordering::SeqCst); }
    }

    pub fn take(&self) -> Option<Out> { self.out.try_recv().ok() }
    /// For pictures without a window: waits until something is ready.
    pub fn wait(&self, ms: u64) -> Option<Out> { self.out.recv_timeout(Duration::from_millis(ms)).ok() }
    pub fn building(&self) -> bool { self.shared.slot.lock().is_ok_and(|s| s.job.is_some() || s.running.is_some()) }
    pub fn busy(&self) -> bool { self.shared.busy.load(Ordering::SeqCst) > 0 || self.building() }
    /// The step in work, 0 before the first one, or [`SHOWING`].
    pub fn at(&self) -> u32 { self.shared.at.load(Ordering::Relaxed) }
    /// How many of its parts a long step has done, and of how many.
    pub fn far(&self) -> Option<(u32, u32)> { Order::told(&self.shared.far) }
}
impl Drop for Worker { fn drop(&mut self) { if let Ok(mut s) = self.shared.slot.lock() { s.quit = true; if let Some((c, _)) = &s.running { c.cancel(); } } self.shared.bell.notify_all(); } }

type Tell = Arc<dyn Fn(Out) + Send + Sync>;

/// Gathers what comes in quick succession, so that the window draws once for all of it.
fn gather(no: u64, work: u32, tell: Tell) -> impl Fn(Glimpse) + Send + Sync {
    let kept: Mutex<(Vec<Glimpse>, Option<Instant>)> = Mutex::default();
    move |g| {
        let Ok(mut k) = kept.lock() else { return };
        k.0.push(g);
        if k.1.is_some_and(|t| t.elapsed() < Duration::from_millis(90)) { return; }
        k.1 = Some(Instant::now());
        tell(Out::Early(Early { no, work, all: std::mem::take(&mut k.0) }));
    }
}

fn build(engine: &Engine, job: Job, cancel: Cancel, at: Arc<AtomicU32>, far: Arc<AtomicU64>, chains: &mut HashMap<Key, Arc<Vec<u32>>>, tell: &Tell) -> Option<Reply> {
    let start = Instant::now();
    at.store(0, Ordering::Relaxed);
    let built = engine.build(&job.part, &Order { upto: job.upto, quick: job.quick, brief: false, hand: job.hand, cancel: cancel.clone(), at: at.clone(), far: far.clone(), eyes: (!job.quick).then(|| Arc::new(gather(job.no, job.work, tell.clone())) as _) })?;
    at.store(SHOWING, Ordering::Relaxed);
    let how = Order { cancel, far, ..Order::default() };
    let (mut dull, built) = (None, Arc::new(built));
    // Of something large a rough picture comes first: it is there in a third of the time.
    let fine = fine_of(engine, &built.bodies);
    if !job.quick && job.hand == 0 && engine.unseen(&built.bodies, fine) > 6000 {
        let shown = shown_as(engine, &built.bodies, rough(fine), &how, chains, &mut None)?;
        tell(Out::Built(Reply { no: job.no, work: job.work, quick: false, built: built.clone(), shown, before: vec![], dull: None, ms: start.elapsed().as_secs_f64() * 1e3, more: true }));
    }
    let all = shown(engine, &built.bodies, job.quick, &how, chains, &mut dull)?;
    let i = built.steps.iter().position(|s| s.id == job.hand).unwrap_or(0);
    let before = if i > 0 { shown(engine, &built.steps[i - 1].bodies, false, &how, chains, &mut None)? } else { vec![] };
    Some(Reply { no: job.no, work: job.work, quick: job.quick, built, shown: all, before, dull, ms: start.elapsed().as_secs_f64() * 1e3, more: false })
}

/// A whole part beside the one that shows, such as another size of it. `None` when it was stopped.
pub fn whole(engine: &Engine, part: &Part, stop: &Cancel) -> Option<(Built, Vec<Shown>)> {
    let how = Order { cancel: stop.clone(), ..Order::default() };
    let built = engine.build(part, &how)?;
    let all = looks(engine, &built, stop)?;
    Some((built, all))
}
/// What was built, ready to be looked at and measured.
pub fn looks(engine: &Engine, built: &Built, stop: &Cancel) -> Option<Vec<Shown>> { shown(engine, &built.bodies, false, &Order { cancel: stop.clone(), ..Order::default() }, &mut HashMap::new(), &mut None) }

/// Bodies that were made beside a part, ready to stand anywhere.
pub fn ready(engine: &Engine, bodies: &[Solid], stop: &Cancel) -> Option<Vec<Shown>> { shown(engine, bodies, false, &Order { cancel: stop.clone(), ..Order::default() }, &mut HashMap::new(), &mut None) }

/// Bodies made ready for the stage. `None` when it was stopped.
fn shown(engine: &Engine, bodies: &[Solid], quick: bool, how: &Order, chains: &mut HashMap<Key, Arc<Vec<u32>>>, dull: &mut Option<String>) -> Option<Vec<Shown>> {
    let mut fine = fine_of(engine, bodies);
    // a moving hand wants speed; the fine ones follow as soon as it rests
    if quick { fine = Fine { chord: fine.chord * 3.0, turn: fine.turn.max(0.25), small: fine.small * 3.0 }; }
    shown_as(engine, bodies, fine, how, chains, dull)
}
fn fine_of(engine: &Engine, bodies: &[Solid]) -> Fine {
    let size = bodies.par_iter().map(|b| b.body.reach()).reduce(|| Aabb3::EMPTY, |a, b| a.union(b)).size();
    engine.fine(size.x.max(size.y).max(size.z).max(1.0), bodies.iter().map(|b| b.faces.len()).sum())
}
fn shown_as(engine: &Engine, bodies: &[Solid], fine: Fine, how: &Order, chains: &mut HashMap<Key, Arc<Vec<u32>>>, dull: &mut Option<String>) -> Option<Vec<Shown>> {
    if chains.len() > 400.max(2 * bodies.len()) { chains.clear(); }
    let seen = engine.seen_all(bodies, fine, &|done| { how.tell(done, bodies.len()); !how.cancel.is_cancelled() })?;
    how.tell(0, 0);
    // equal bodies have equal chains
    let root = |b: &Solid| b.body.kin().map_or(b.body.id(), |k| k.0.id());
    let mut new: HashMap<u64, &Solid> = HashMap::new();
    for b in bodies { if !chains.contains_key(&b.key) { new.entry(root(b)).or_insert(b); } }
    let new: HashMap<u64, Arc<Vec<u32>>> = new.into_par_iter().map(|(k, b)| (k, Arc::new(kern_occt::show::chains(&b.body)))).collect();
    for b in bodies { if let Some(c) = new.get(&root(b)) { chains.entry(b.key).or_insert_with(|| c.clone()); } }
    if how.cancel.is_cancelled() { return None; }
    let mut out = vec![];
    for (b, s) in bodies.iter().zip(seen) {
        match s { Ok(seen) => out.push(Shown { chains: chains.get(&b.key).cloned().unwrap_or_default(), solid: b.clone(), seen }), Err(e) => *dull = Some(e.message) }
    }
    Some(out)
}

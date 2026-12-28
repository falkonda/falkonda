//! Builds parts on a thread of its own, so that the window never waits. Only the newest order counts: one that
//! still waits is replaced, and a complete build that is already going on is stopped. A quick one is always
//! finished, or a moving hand would never see anything.
use crate::app::App;
use crate::fault::guard;
use app_doc::Part;
use app_engine::{Built, Engine, Fine, Key, Order, Seen, Solid, fine_for};
use kern_math::Aabb3;
use kern_script::kernel::Cancel;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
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
}
/// Every step is built, now the bodies are made ready for the stage.
pub const SHOWING: u32 = u32::MAX;
/// Something worked out elsewhere, brought back to the window's thread.
pub type Later = Box<dyn FnOnce(&mut App) + Send>;
pub enum Out { Built(Reply), Later(Later), /** Something looked at by the way: the view stays as it is unless it says so itself. */ Quiet(Later) }

#[derive(Default)]
struct Slot { job: Option<Job>, running: Option<(Cancel, bool)>, quit: bool }
#[derive(Default)]
struct Shared { slot: Mutex<Slot>, bell: Condvar, wake: Mutex<Option<Box<dyn Fn() + Send>>>, at: Arc<AtomicU32>, busy: AtomicUsize }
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
                let done = guard("while a part was built", || build(&engine, job, cancel, shared.at.clone(), &mut chains));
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
    fn beside<R: FnOnce(&mut App) + Send + 'static>(&self, f: impl FnOnce(&Engine) -> R + Send + 'static, as_out: fn(Later) -> Out) {
        let (engine, send, shared) = (self.engine.clone(), self.send.clone(), self.shared.clone());
        shared.busy.fetch_add(1, Ordering::SeqCst);
        let run = move || {
            let _ = send.send(match guard("beside the window", || f(&engine)) { Ok(r) => as_out(Box::new(r)), Err(p) => Out::Later(Box::new(move |a| a.stumbled(p))) });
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
}
impl Drop for Worker { fn drop(&mut self) { if let Ok(mut s) = self.shared.slot.lock() { s.quit = true; if let Some((c, _)) = &s.running { c.cancel(); } } self.shared.bell.notify_all(); } }

fn build(engine: &Engine, job: Job, cancel: Cancel, at: Arc<AtomicU32>, chains: &mut HashMap<Key, Arc<Vec<u32>>>) -> Option<Reply> {
    let start = Instant::now();
    at.store(0, Ordering::Relaxed);
    let built = engine.build(&job.part, &Order { upto: job.upto, quick: job.quick, hand: job.hand, cancel: cancel.clone(), at: at.clone() })?;
    at.store(SHOWING, Ordering::Relaxed);
    let mut dull = None;
    let all = shown(engine, &built.bodies, job.quick, &cancel, chains, &mut dull)?;
    let i = built.steps.iter().position(|s| s.id == job.hand).unwrap_or(0);
    let before = if i > 0 { shown(engine, &built.steps[i - 1].bodies, false, &cancel, chains, &mut None)? } else { vec![] };
    Some(Reply { no: job.no, work: job.work, quick: job.quick, built: Arc::new(built), shown: all, before, dull, ms: start.elapsed().as_secs_f64() * 1e3 })
}

/// A whole part beside the one that shows, such as another size of it. `None` when it was stopped.
pub fn whole(engine: &Engine, part: &Part, stop: &Cancel) -> Option<(Built, Vec<Shown>)> {
    let built = engine.build(part, &Order { upto: None, quick: false, hand: 0, cancel: stop.clone(), at: Arc::default() })?;
    let all = shown(engine, &built.bodies, false, stop, &mut HashMap::new(), &mut None)?;
    Some((built, all))
}

/// Bodies made ready for the stage. `None` when it was stopped.
fn shown(engine: &Engine, bodies: &[Solid], quick: bool, cancel: &Cancel, chains: &mut HashMap<Key, Arc<Vec<u32>>>, dull: &mut Option<String>) -> Option<Vec<Shown>> {
    let size = bodies.iter().filter_map(|b| b.body.bounds().ok()).fold(Aabb3::EMPTY, |a, b| a.union(b)).size();
    let mut fine = fine_for(size.x.max(size.y).max(size.z).max(1.0));
    // a moving hand wants speed; the fine ones follow as soon as it rests
    if quick { fine = Fine { chord: fine.chord * 3.0, turn: 0.25 }; }
    if chains.len() > 400 { chains.clear(); }
    let mut out = vec![];
    for b in bodies {
        if cancel.is_cancelled() { return None; }
        match engine.seen(b, fine) {
            Ok(seen) => out.push(Shown { chains: chains.entry(b.key).or_insert_with(|| Arc::new(kern_occt::show::chains(&b.body))).clone(), solid: b.clone(), seen }),
            Err(e) => *dull = Some(e.message),
        }
    }
    Some(out)
}

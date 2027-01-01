//! A product that runs on a thread of its own, so that a window only looks at it. It goes no faster than the clock on the wall, and
//! slower where the board is much work: how fast it really goes is told.

use crate::live::Kit;
use crate::product::{Making, Product, Shot};
use ecad_say::{Said, say};
use app_doc::app_joint::{Assembly, CompId, Vec3};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// So much of the time of the product goes by before orders are looked at again, in seconds, and so often it is shown.
const SLICE: f64 = 2e-3;
const SHOWS: Duration = Duration::from_millis(16);
/// So long a click holds a button, in seconds.
const TAP: f64 = 0.15;

pub enum Order {
    /// Presses, switches or turns something of the board, from 0 to 1, or lets a sensor feel something.
    Press(String, f64),
    /// Presses a button and lets it go again.
    Tap(String),
    /// Holds a component at a point of it, and pulls that to a point of the world.
    Grab(Option<(CompId, Vec3, Vec3)>),
    /// Types something to the processors.
    Say(String),
    Pause(bool),
    /// Goes on by so many seconds of the product, whatever the clock on the wall says, and then stands still. For scripts: the same
    /// orders give the same every time, on a busy computer too.
    Step(f64),
}
/// One look at it.
pub struct Frame { pub shot: Shot, /** The joints where they stand now. */ pub mech: Assembly, pub kit: Kit, /** Seconds of the product in a second of the wall. */ pub pace: f64 }
#[derive(Default)]
struct Out { frame: Option<Frame>, over: Option<Said> }

pub struct Runner { send: Sender<Order>, out: Arc<Mutex<Out>> }
impl Runner {
    /// `ring` is called whenever there is something new to look at.
    pub fn start(making: Making, ring: impl Fn() + Send + 'static) -> Result<Self, Said> {
        let (send, orders) = channel();
        let out = Arc::new(Mutex::new(Out::default()));
        let to = out.clone();
        std::thread::Builder::new().name("product".into()).stack_size(64 << 20).spawn(move || {
            // a mistake in here ends the product, not the window
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| go(&making, &orders, &to, &ring)));
            let why = match r { Ok(Ok(())) => return, Ok(Err(e)) => e, Err(_) => say!("The simulation stumbled over something it does not know. Please report it with this project") };
            if let Ok(mut o) = to.lock() { o.over = Some(why); }
            ring();
        }).map_err(|e| e.to_string())?;
        Ok(Self { send, out })
    }
    pub fn tell(&self, o: Order) { self.send.send(o).ok(); }
    /// The newest look, if there is one that nobody has taken.
    pub fn take(&self) -> Option<Frame> { self.out.lock().ok()?.frame.take() }
    /// Why it does not go on, once it does not.
    pub fn over(&self) -> Option<Said> { self.out.lock().ok()?.over.clone() }
}

fn go(making: &Making, orders: &Receiver<Order>, to: &Mutex<Out>, ring: &impl Fn()) -> Result<(), Said> {
    let mut p = making.start()?;
    let (mut taps, mut still, mut last): (Vec<(String, f64)>, bool, f64) = (vec![], false, 0.0);
    // when it began to be watched, and what time it was in the product then
    let (mut since, mut then, mut shown) = (Instant::now(), 0.0, None::<Instant>);
    let mut marks: std::collections::VecDeque<(Instant, f64)> = [(since, 0.0)].into();
    loop {
        loop {
            let o = if still { match orders.recv_timeout(Duration::from_millis(100)) { Ok(o) => o, Err(RecvTimeoutError::Timeout) => break, Err(RecvTimeoutError::Disconnected) => return Ok(()) } }
                else { match orders.try_recv() { Ok(o) => o, Err(TryRecvError::Empty) => break, Err(TryRecvError::Disconnected) => return Ok(()) } };
            match o {
                Order::Press(id, v) => { taps.retain(|t| t.0 != id); p.press(&id, v)?; }
                Order::Tap(id) => { p.press(&id, 1.0)?; taps.retain(|t| t.0 != id); taps.push((id, p.run.time() + TAP)); }
                Order::Grab(g) => p.run.grab(g),
                Order::Say(t) => p.run.power.say(&t),
                Order::Step(s) => {
                    let (from, till) = (Instant::now(), p.run.time() + s.max(0.0));
                    while till - p.run.time() > 1e-9 { let left = till - p.run.time(); slice(&mut p, &mut taps, left.min(SLICE))?; }
                    (still, last) = (true, s / from.elapsed().as_secs_f64().max(1e-6));
                    show(&mut p, last, to);
                    ring();
                }
                Order::Pause(on) => { still = on; (since, then) = (Instant::now(), p.run.time()); marks = [(since, then)].into(); }
            }
        }
        if !still {
            let ahead = p.run.time() - then - since.elapsed().as_secs_f64();
            if ahead > 0.0 { std::thread::sleep(Duration::from_secs_f64(ahead.min(0.02))); }
            // what it is behind it does not run after
            if ahead < -0.1 { (since, then) = (Instant::now(), p.run.time()); }
            slice(&mut p, &mut taps, SLICE)?;
        }
        if shown.is_none_or(|s| s.elapsed() >= SHOWS) {
            let first = shown.is_none();
            shown = Some(Instant::now());
            if still && !first { show(&mut p, last, to); ring(); continue; }
            marks.push_back((Instant::now(), p.run.time()));
            while marks.len() > 2 && marks[0].0.elapsed().as_secs_f64() > 1.0 { marks.pop_front(); }
            let pace = (p.run.time() - marks[0].1) / marks[0].0.elapsed().as_secs_f64().max(1e-3);
            show(&mut p, pace, to);
            ring();
        }
    }
}
/// A little further, and buttons that were held long enough come up again.
fn slice(p: &mut Product, taps: &mut Vec<(String, f64)>, seconds: f64) -> Result<(), Said> {
    p.run(seconds)?;
    let now = p.run.time();
    for t in taps.extract_if(.., |t| t.1 <= now).collect::<Vec<_>>() { p.press(&t.0, 0.0)?; }
    Ok(())
}
fn show(p: &mut Product, pace: f64, to: &Mutex<Out>) {
    let shot = p.shot();
    if let Ok(mut o) = to.lock() { o.frame = Some(Frame { shot, mech: p.mech.clone(), kit: p.kit.clone(), pace }); }
}

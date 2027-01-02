//! "Make it lighter" on the page for strength: what is wanted, the search beside the window, and the answers one can click through.
//! Each answer is the part itself with two or four more steps, so it is undone, changed and saved like everything else.
use crate::app::App;
use crate::kit::{fmt, grams};
use crate::num::Info;
use crate::trial::{Hand, mm};
use app_doc::steps::Kind;
use app_doc::trial::Asks;
use app_doc::{Face, Part};
use app_lighter::{Found, Made, No, Told, Wish, lighter};
use ecad_say::{Said, say};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

struct Run { stop: Arc<AtomicBool>, share: Arc<AtomicU32>, say: Arc<Mutex<Said>> }
/// One line of the list: the part as it was, or a lighter one.
pub struct Choice { pub part: Part, pub grams: f64, pub holds: f64, pub moves: f64 }
#[derive(Default)]
pub struct Light {
    pub wish: Wish,
    run: Option<Run>,
    /// As it was, then the lightest and those that are stiffer.
    pub list: Vec<Choice>,
    pub why: Option<No>,
    /// The bar and the round that were used, and whether only thinner bars could save more.
    pub used: (f64, f64), pub least: bool,
}
impl Light {
    /// How far it is and what it does now.
    pub fn going(&self) -> Option<(f32, Said)> { let r = self.run.as_ref()?; Some((f32::from_bits(r.share.load(Ordering::Relaxed)), r.say.lock().map(|s| s.clone()).unwrap_or_default())) }
    /// Which of the list the part is now. None: something else was changed since.
    pub fn at(&self, p: &Part) -> Option<usize> { self.list.iter().position(|c| same(&c.part, p)) }
}
impl Drop for Light { fn drop(&mut self) { if let Some(r) = &self.run { r.stop.store(true, Ordering::Relaxed); } } }
/// The same shape: what it is asked and how it looks do not count.
fn same(a: &Part, b: &Part) -> bool { a.steps == b.steps && a.now == b.now && a.params == b.params && a.material == b.material && a.variant == b.variant }

/// Why there is no lighter one, and what to do about it.
pub fn why(n: &No, q: Option<&crate::trial::Question>) -> (Said, Said) {
    match n {
        No::Lacks(l) => match q { Some(q) => { let (a, b, _) = crate::trial::missing(q, l); (a, b) } None => (say!("No answer"), Said::default()) },
        No::Nothing => (say!("There is nothing solid yet"), say!("Build a part first, then come back.")),
        No::Many => (say!("It has several bodies"), say!("This works on one body at a time. Join them, or hide the others.")),
        No::Flat => (say!("No flat wall to cut into"), say!("It cuts openings and pockets into flat walls that stand straight to the axes, and this part has none.")),
        No::Weak(v) => (say!("It is not strong enough as it is"), say!("It holds {} times over now. Ask for less, or make it stronger first.", fmt(*v, 2))),
        No::Thin(v) => (say!("It is too thin already"), say!("Something in it buckles at {} times this load. Real walls are never quite straight, so it needs 3 at least. Make it thicker first.", fmt(*v, 1))),
        No::Needed => (say!("Nothing can go"), say!("All of it carries something or has to stay. Ask for less, allow thinner bars, or keep fewer faces.")),
        No::Broken(e) => (say!("The part has a step that fails"), e.clone()),
        No::Stopped => (say!("It was stopped"), Said::default()),
    }
}
/// "Holds 2.1 ×, moves 0.23 mm"
pub fn stands(c: &Choice) -> Said { say!("Holds {} ×, moves {}", fmt(c.holds, if c.holds < 10.0 { 1 } else { 0 }), mm(c.moves)) }
/// "45 g, 70 % less"
pub fn weighs(l: &Light, i: usize) -> Said { let (c, w) = (&l.list[i], &l.list[0]); if i == 0 { say!("{}, as it was", grams(c.grams)) } else { say!("{}, {} % less", grams(c.grams), fmt((1.0 - c.grams / w.grams) * 100.0, 0)) } }

impl App {
    pub fn light(&self) -> Option<&Light> { self.test()?.light.as_ref() }
    pub fn light_mut(&mut self) -> Option<&mut Light> { self.dirty = true; self.test.as_mut()?.light.as_mut() }
    pub fn open_lighter(&mut self) {
        if self.work().is_some_and(|w| w.asm.is_some()) { self.tell(say!("Open one of its parts first: this works on one part at a time"), None); return; }
        self.open_trial(Some(Asks::Strength));
        let Some(p) = &mut self.test else { return };
        (p.pick, p.hand) = (None, None);
        if p.light.is_none() { p.light = Some(Light::default()); }
        let t = self.t;
        if let Some(w) = self.work_mut() { w.sel.clear(); w.paint(t, true); }
        self.right = true;
        self.sized();
        self.dirty = true;
    }
    pub fn close_lighter(&mut self) { if let Some(p) = &mut self.test { p.light = None; if p.hand == Some(Hand::Keep) { p.hand = None; } } self.light_paint(); }
    fn light_paint(&mut self) { let t = self.t; if let Some(w) = self.work_mut() { w.paint(t, true); } self.dirty = true; }
    /// A click on a face while faces that stay are picked.
    pub fn light_keep(&mut self, f: Face) { if let Some(l) = self.light_mut() { match l.wish.keep.iter().position(|g| *g == f) { Some(i) => { l.wish.keep.remove(i); } None => l.wish.keep.push(f) } } self.light_paint(); }

    pub fn light_begin(&mut self) {
        let Some(w) = self.work() else { return };
        let (work, mut part) = (w.id, w.part.clone());
        // looks again at the part as it was, not at one that was made lighter already
        if let Some(l) = self.light() && l.at(&part).is_some_and(|i| i > 0) { let trial = part.trial.clone(); part = l.list[0].part.clone(); part.trial = trial; }
        let want = part.trial.want;
        let Some(l) = self.light_mut() else { return };
        l.wish.want = want;
        (l.why, l.list) = (None, vec![]);
        let run = Run { stop: Default::default(), share: Default::default(), say: Default::default() };
        let (stop, share, say, wish) = (run.stop.clone(), run.share.clone(), run.say.clone(), l.wish.clone());
        l.run = Some(run);
        let mine = stop.clone();
        self.worker.later(move |engine| {
            let r = lighter(engine, &part, &wish, &mut |t: Told| { share.store((t.share as f32).to_bits(), Ordering::Relaxed); if let Ok(mut s) = say.lock() && *s != *t.say { *s = t.say.clone(); } !stop.load(Ordering::Relaxed) });
            move |a: &mut App| a.light_got(work, &mine, r)
        });
    }
    pub fn light_stop(&mut self) { if let Some(l) = self.light_mut() && let Some(r) = l.run.take() { r.stop.store(true, Ordering::Relaxed); } }
    fn light_got(&mut self, work: u32, run: &Arc<AtomicBool>, r: Result<Found, No>) {
        self.dirty = true;
        let Some(p) = self.test.as_mut().filter(|p| p.work == work) else { return };
        let Some(l) = p.light.as_mut().filter(|l| l.run.as_ref().is_some_and(|q| Arc::ptr_eq(&q.stop, run))) else { return };
        l.run = None;
        match r {
            Err(No::Stopped) => {}
            Err(n) => l.why = Some(n),
            Ok(f) => {
                (l.used, l.least) = ((f.wall, f.corner), f.least);
                let all = std::iter::once(f.was).chain(f.offers);
                let mut kept = vec![];
                l.list = all.map(|o| { kept.extend(o.answers); Choice { part: o.part, grams: o.grams, holds: o.holds, moves: o.moves } }).collect();
                p.know(kept);
                // the lightest one shows at once, if nothing was changed meanwhile
                if self.work().is_some_and(|w| self.light().is_some_and(|l| same(&l.list[0].part, &w.part))) { self.light_take(1); }
            }
        }
    }
    /// Puts one of the list in the place of the part. What it is asked stays as it is now.
    pub fn light_take(&mut self, i: usize) {
        let Some(part) = self.light().and_then(|l| l.list.get(i)).map(|c| c.part.clone()) else { return };
        self.alter(|p| { (p.steps, p.now, p.last) = (part.steps, part.now, p.last.max(part.last)); });
    }
    /// The bar goes on while it is looked for.
    pub fn light_wake(&self) -> Option<f64> { self.light()?.run.as_ref().map(|_| self.clock + 100.0) }

    // ---- numbers ----
    pub fn light_info(&self, k: &str) -> Option<Info> {
        let l = self.light()?;
        let i = |value: f64, min, max, name: Said| Some(Info { value, sign: "", kind: Kind::Length, min, max, sum: None, drives: None, name });
        match k {
            "lighter most" => i(l.wish.most?, 0.001, 1000.0, say!("May move at most")),
            "lighter wall" => i(l.wish.wall?, 0.3, 500.0, say!("Thinnest bar")),
            "lighter corner" => i(l.wish.corner?, 0.1, 100.0, say!("Inside corners")),
            _ => None,
        }
    }
    pub fn light_number(&mut self, k: &str, v: f64) { if let Some(l) = self.light_mut() { match k { "lighter most" => l.wish.most = Some(v), "lighter wall" => l.wish.wall = Some(v), "lighter corner" => l.wish.corner = Some(v), _ => {} } } }
}

/// The same without the page: looks for lighter ones, puts the lightest in the place of the part, and tells about all of them.
pub fn report(p: &crate::trial::Page, now: Option<usize>) -> String {
    let Some(l) = &p.light else { return String::new() };
    if let Some(n) = &l.why { let (a, b) = why(n, p.question()); return format!("{}. {}", a.english(), b.english()); }
    let mut out: Vec<String> = (0..l.list.len()).map(|i| format!("{} {}: {}", if now == Some(i) { "*" } else { " " }, weighs(l, i).english(), stands(&l.list[i]).english())).collect();
    out.push(ecad_say::plain!("  Bars of {} mm and more, inside corners of {} mm and more.", fmt(l.used.0, 2), fmt(l.used.1, 2)));
    out.join("\n")
}
pub fn made_name(m: Made) -> (Said, Said) {
    match m {
        Made::Cut => (say!("Cut through"), say!("Openings straight through each wall: laser, water jet, a mill from one side, or a print.")),
        Made::Sides => (say!("From all sides"), say!("Cuts from every side that has a flat wall, also through each other. A mill has to turn the part.")),
    }
}

//! The program: what is open, what is going on, and everything that a click or a key does.
//! It knows no window. Whoever shows it gives it clicks, keys and the time, and draws what `view` returns.
use ecad_say::{Said, say};
use std::sync::Arc;
use crate::kit::*;
use crate::num::{Live, N, Typing, place};
use crate::set::{Homes, Settings, Shade, Turn};
use crate::theme::*;
use crate::work::{Picked, Sel, Work};
use crate::worker::{Job, Out, Worker};
use app_doc::steps::{Does, Kind, On};
use app_doc::{At, Part, names};
use app_stage::cam::{DEEP, FLAT};
use app_ui::el::{Mods, Phase, Raw, Side, Tip, To};
use app_ui::geom::{Pt, Rect, pt, rect};
use kern_math::Vec3;
use std::path::PathBuf;
use std::rc::Rc;

pub struct Menu { pub to: To, pub side: Side, pub list: Vec<Entry>, /** What it was opened from is shown pressed. */ pub of: u64 }
pub struct Say { pub text: Said, pub act: Option<(Said, Act)>, pub until: f64, /** What it offers has no sense any more. */ pub over: Option<Rc<dyn Fn(&App) -> bool>> }
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Named { Part, /** Of an assembly, by number. */ Comp(u32), Joint(u32), Link(u32), /** A pattern of components. */ Many(u32), Pose(usize), /** A variant of an assembly. */ Setup(u32), Cable(u32), /** Of a cable: its place among them. */ Wire(u32, usize), /** A load case. */ Case(u32), Step(u32), Body(names::Body), Param(String), Variant(usize), /** A project on the shelf; none for a new one that waits for its name. */ Project(Option<PathBuf>) }
/// A name that is being typed where it stands.
pub struct Naming { pub what: Named, pub first: String, pub now: String, /** A new number, whose value is asked for next. */ pub fresh: bool }
pub enum Sheet { Settings(&'static str), /** What a person tells us about the program. */ Tells, /** The guides, step by step. */ Guide, Keys, Tools, Export, /** How far a file of another program is. */ Coming, /** What became of its steps. */ Came, /** A new version of the program is ready. It hangs from the sign in the bar. */ Ready, /** A question that has to be answered. */ Ask(Ask) }
/// What the page with the keys shows: the keys of the part or of a sketch, those with Shift, the key that was pressed, and the one under the pointer.
#[derive(Clone, Debug, Default)]
pub struct KeyPage {
    pub sketch: bool, pub shift: bool, pub cur: Option<String>, pub over: Option<String>,
    /// The tool that looks for another key, and the key it is on. And what was changed last.
    pub moving: Option<(String, String)>, pub news: Option<Said>,
}
pub struct Ask { pub title: Said, pub text: Said, /** The last one is the usual answer. */ pub ways: Vec<(Said, Look, Act)> }

/// What the window has to do for the program.
#[derive(Clone, Debug, PartialEq)]
pub enum Want { Close, /** All of the window as a picture in this file. */ Snap(PathBuf), Small, Large, /** Moves the window with the pointer. */ Carry, /** What the desktop offers for the window, at the pointer. */ Offer, /** Shade, size or card changed. */ Again, /** The part as it stands, as a picture file. */ Picture(PathBuf) }

/// A button held down on the stage.
#[derive(Clone, Copy, Debug)]
pub struct Grab { pub turn: Turn, pub pivot: Vec3, pub moved: bool, pub tool: bool }

pub struct App {
    pub t: T, pub set: Settings, pub homes: Homes,
    /// Of the window, in units of 1/96 inch times the size the screen asks for.
    pub size: Pt,
    /// Milliseconds since the start.
    pub clock: f64,
    pub works: Vec<Work>, pub tabs: Vec<u32>, pub here: Option<u32>,
    pub file: crate::files::Kept,
    /// Tabs that another program draws.
    pub guests: crate::guest::Guests, /** The 3D mouse. */ pub puck: crate::fly::Puck, pub renews: crate::renew::Renews, pub tells: crate::tells::Tells, pub counts: crate::counts::Page,
    pub live: Option<Live>, pub typing: Option<Typing>, pub naming: Option<Naming>,
    pub menu: Option<Menu>, pub sheet: Option<Sheet>, pub say: Option<Say>, pub find: Option<crate::find::Find>, pub tip: Option<(Tip, u64)>,
    pub ring: Option<Pt>,
    /** Nothing is written, neither the project nor that it was opened. */ pub only_looks: bool, pub left: bool, pub right: bool,
    pub grab: Option<Grab>, pub at: Option<Pt>,
    pub worker: Worker,
    /// Colours of faces that wait until their file is read.
    pub hues: Vec<crate::files::Hues>,
    /// Materials that files of an old project have, and that it does not use.
    pub unused: Vec<crate::files::Unused>,
    /// How often the settings were written.
    pub kept: Arc<std::sync::atomic::AtomicU64>,
    /// The view has to be made again. An act that changes nothing visible sets `still`.
    pub dirty: bool, pub still: bool,
    /// Takes the keys after the next view.
    pub focus: Option<u64>,
    /// Words that go into a field, where its caret is or was.
    pub insert: Option<(u64, String)>,
    pub wants: Vec<Want>,
    /// For the settings and the title bar.
    pub card: String, /** A faster card was left asleep when the program began. */ pub card_sleeps: bool, /** The fast card was chosen, but only a restart brings it. */ pub card_waits: bool, /** Only a real window has one. */ pub pace: Option<crate::pace::Pace>, pub full: bool, pub active: bool, /** What the desktop asks of every program. */ pub desk: crate::desktop::Asks, /** How large everything can be before it no longer fits the window. */ pub room: f64, pub framed: bool, /** The buttons of a Mac's window lie over the left end of the bar. */ pub lights: bool,
    /// What the tools were set to the last time, and the arrow in the hand.
    pub last: crate::tools::Last, pub held: Option<crate::tools::Held>,
    /// The same for the drawing tools.
    pub habits: crate::sketch::draw::Habits,
    /// The keys that are held down while something is clicked.
    pub mods: Mods,
    pub step_drag: Option<crate::view::left::StepDrag>,
    /// A component that is dragged in the list of an assembly, and the shapes that assemblies are made of.
    pub comp_drag: Option<crate::asm::left::CompDrag>, pub shapes: crate::asm::act::Shapes, pub list: crate::asm::left::Sight,
    /// Where the pointer is, wherever that is.
    pub pointer: Pt,
    /// The keyboard steers the pointer on the stage.
    pub hands: bool,
    /// A screen reader wants to know what the window shows.
    pub listens: bool,
    /// What is typed above the list of all tools.
    pub filter: String,
    pub keys: KeyPage,
    /// Where the keys are now: on a part, and in a sketch.
    pub moved: [crate::keys::Moved; 3],
    /// The tools used last, the newest first.
    pub used: Vec<&'static str>,
    /// Set by an example in the search that only writes itself into the field.
    pub refill: bool,
    /// The numbers of the view as it is now: the key of each one and what it stands for, in the order of the view.
    pub nums: std::cell::RefCell<Vec<(u64, N)>>,
    /// The very first start, where a few things are chosen.
    pub first: bool,
    /// There it is asked first which half of the program should show: what is chosen so far.
    pub asks: Option<Option<crate::set::Uses>>,
    /// Something to be scrolled into view, and words for the clipboard.
    pub reveal: Option<u64>, pub clip: Option<String>, /** What is in the clipboard is a table of sizes. */ pub paste: bool,
    /// When the last film was stopped by hand, and whether one runs as soon as the part is built.
    pub film_end: Option<f64>, pub debut: bool,
    /// What stands on the shelf of the home page, and what is chosen for an export.
    pub shelf: crate::view::home::Shelf, pub export: Option<crate::export::Export>,
    /// The program that reads files of other programs, one of them on its way, and what became of the last one.
    pub helper: Option<PathBuf>, pub coming: Option<crate::foreign::Coming>, pub came: Option<crate::foreign::Came>, pub going: crate::going::Going, pub manual: crate::manual::Manual,
    /// The circuit boards that stand in cases.
    pub boards: crate::cases::Boards,
    /// Nobody sees a window, as in a script and in the tests: nothing may wait for an answer from the desktop.
    pub unseen: bool,
    /// The file dialog of the desktop is open.
    pub asking: bool,
    /// A drawing from a file that waits for the sketch it goes into, and whether all of it should come into view.
    pub sheet_in: Option<crate::sketch::bring::Sheet>, pub fit_soon: bool, /** What came as triangles. */ pub meshes: crate::mesh::Held, /** What is known of the meshes that show. */ pub nets: crate::nets::Nets,
    /// The steps show as a script, and what is typed below it.
    pub script: bool, pub typed: crate::script::Typed,
    /// The page for pictures, and a picture on its way into a file.
    /** The page that shows a sheet flat. */ pub flat: Option<crate::metal::Page>, /** Curvature or joins, while they are looked at. */ pub check: Option<crate::joins::Check>, /** The page that asks what a part stands. */ pub test: Option<crate::trial::Page>, /** The page that asks whether a part can be made. */ pub make: Option<crate::make::Page>, /** The page that lays curved faces flat for fabric and leather, and its last result for each work. */ pub cloth: Option<crate::cloth::Page>, pub clothed: std::collections::HashMap<u32, Arc<crate::cloth::Done>>, /** The page that gets a part ready for the printer, and what it has worked out so far. */ pub print: Option<crate::print::Page>, pub sliced: crate::print::Kept, /** The page that mills it, and what that has worked out. */ pub mill: Option<crate::mill::Page>, pub milled: crate::mill::Kept, /** The page that lays flat parts onto sheets, and what was chosen there for each work. */ pub nest: Option<crate::nest::Page>, /** The page that shows two versions against each other. */ pub differ: Option<crate::differ::page::Page>, pub nest_kept: std::collections::HashMap<u32, crate::nest::Chosen>, pub page: Option<crate::picture::Page>, pub saving: Option<crate::picture::Saving>, /** The window is recorded. */ pub rec: Option<crate::rec::Rec>,
    /// The page for workshop drawings.
    pub paper: Option<crate::paper::Page>,
    /// Pixels of the screen for one unit of the window, and how fine a picture gets by itself.
    pub dots: f32, /** The sheet of appearances is open, for this tab. */ pub wearing: Option<u32>, /** The sheet of materials, while it is open. */ pub stock: Option<crate::stock::Stock>, /** The sheet of standard parts, while it is open. */ pub norms: Option<crate::norms::Norms>, /** The sheet of gears, while it is open. */ pub gears: Option<crate::asm::gearing::Gears>, /** The sheet that screws an assembly together, while it is open. */ pub remarks: Option<crate::remark::Remarks>, pub fasten: Option<crate::fasten::Fasten>, /** The cut list, while it is open. */ pub cuts: Option<crate::bars::Cuts>, /** The balls on it are with the graphics card. */ pub balls: bool, pub pic_most: u32, /** For tests: a picture with few points, and no small ones. */ pub pic_rough: bool,
}

/// The parts of the window that never move.
pub const BAR: f32 = 44.0;
pub const STRIP: f32 = 58.0;
pub const FOOT: f32 = 30.0;
pub const LEFT: f32 = 272.0;
pub const RIGHT: f32 = 288.0;

impl App {
    pub fn new(set: Settings, homes: Homes) -> Self {
        let t = if set.shade == Shade::Dark { &DARK } else { &LIGHT };
        kern_occt::set_threads(set.threads());
        let moved = [crate::keys::Moved::of(&set.keys, false), crate::keys::Moved::of(&set.keys, true), crate::keys::Moved::default()];
        Self {
            tells: Default::default(), counts: Default::default(),
            wearing: None, nets: Default::default(), stock: None, norms: None, gears: None, fasten: None, remarks: None, cuts: None, balls: false, t, set, homes, size: pt(1600.0, 940.0), clock: 0.0, works: vec![], tabs: vec![], here: None, file: Default::default(), guests: Default::default(), puck: Default::default(), renews: Default::default(), live: None, typing: None, naming: None, menu: None, sheet: None, say: None, find: None, tip: None, ring: None,
            list: Default::default(),
            hands: false, listens: false, paste: false,
            nums: Default::default(), only_looks: false, left: true, right: true, film_end: None, debut: false, grab: None, at: None, worker: Worker::new(), hues: vec![], unused: vec![], kept: Default::default(), boards: Default::default(), going: Default::default(), manual: Default::default(), dirty: true, still: false, focus: None, insert: None, wants: vec![], card: String::new(), card_sleeps: false, card_waits: false, pace: None, full: false, active: true, desk: Default::default(), room: 1.0, framed: false, lights: false, last: Default::default(), held: None, habits: Default::default(), mods: Mods::default(), paper: None, page: None, flat: None, check: None, test: None, make: None, cloth: None, clothed: Default::default(), print: None, mill: None, milled: Default::default(), sliced: Default::default(), nest: None, differ: None, nest_kept: Default::default(), saving: None, rec: None, dots: 1.0, pic_most: 1024, pic_rough: false, step_drag: None, comp_drag: None, shapes: Default::default(), pointer: pt(-1.0, -1.0), filter: String::new(), keys: KeyPage::default(), moved, used: vec!["hole", "round", "measure"], refill: false, reveal: None, clip: None, shelf: Default::default(), export: None, unseen: false, asking: false, sheet_in: None, fit_soon: false, meshes: Default::default(), script: false, typed: Default::default(), helper: crate::foreign::program(), coming: None, came: None, first: false, asks: None,
        }
    }

    // ---- running ----
    pub fn run(&mut self, a: &Act) {
        self.still = false;
        (a.0)(self);
        if !self.still { self.dirty = true; }
    }

    pub fn work(&self) -> Option<&Work> { let id = self.here?; self.works.iter().find(|w| w.id == id) }
    pub fn work_mut(&mut self) -> Option<&mut Work> { let id = self.here?; self.works.iter_mut().find(|w| w.id == id) }

    /// The box the part is shown in.
    pub fn stage(&self) -> Rect {
        if self.first { return rect(8.0, 8.0, (self.size.x - 8.0 - crate::view::first::WIDE).max(80.0), (self.size.y - 8.0 - FOOT).max(80.0)); }
        let (l, r) = (if self.left { self.left_wide() } else { 8.0 }, if self.right { RIGHT } else { 8.0 });
        rect(l, BAR + STRIP, (self.size.x - l - r).max(80.0), (self.size.y - BAR - STRIP - FOOT - crate::view::variants::high(self) - crate::view::reel::high(self)).max(80.0))
    }
    /// Where the table of variants lies: under the stage, in a narrow window under the panels as well.
    pub fn table_room(&self) -> Option<Rect> {
        let (h, r) = (crate::view::variants::high(self), self.stage());
        (h > 0.0).then(|| if r.w < 640.0 { rect(8.0, r.bottom(), self.size.x - 16.0, h) } else { rect(r.x, r.bottom(), r.w, h) })
    }
    /// After the window or the panels changed their size.
    pub fn sized(&mut self) {
        let r = self.stage();
        // the picture of a page is framed there
        let page = self.page.is_some();
        if let Some(w) = self.work_mut() && w.room != r {
            let (first, was) = (w.room.w == 0.0, w.room);
            w.room = r;
            if w.own_view { w.fit(first); }
            // a view that somebody chose still shows as much: in a narrower window the sides would be gone
            else if !first && !page {
                let least = |r: Rect| f64::from((r.w / r.h).min(1.3));
                let k = least(was) / least(r);
                w.scene.cam.h *= k;
                if let Some(f) = &mut w.flight { f.wider(k); }
            }
            w.moved = true;
            self.sketch_sized();
        }
        self.dirty = true;
    }
    pub fn shade(&mut self) {
        let dark = match self.set.shade { Shade::Auto => self.desk.dark, Shade::Dark => true, Shade::Light => false };
        self.t = crate::theme::of(dark, self.clear());
        let t = self.t;
        for w in &mut self.works { w.dress(t); w.paint(t, true); }
        self.print_shade();
        self.mill_shade();
        self.differ_shade();
        self.dress_guests();
        self.dirty = true;
    }

    /// Lets time go on. True while something still moves.
    pub fn tick(&mut self, now: f64) -> bool {
        let ms = (now - self.clock).clamp(0.0, 60.0);
        self.clock = now;
        self.drain();
        let mut busy = false;
        if self.live.is_some() && self.glide() { self.dirty = true; busy = true; }
        self.typed_tick();
        let filmed = |a: &Self| a.work().and_then(|w| w.film.as_ref()).and_then(|f| f.step());
        let was = filmed(self);
        if let Some(w) = self.work_mut() && w.step(now, ms) { busy = true; self.dirty = true; }
        // the list follows the film
        if let Some(id) = filmed(self).filter(|id| was != Some(*id)) { self.reveal = Some(app_ui::el::key(("step", id))); }
        if self.relink() { self.ask(false); }
        self.within_tick();
        if self.sketch_tick() | self.pace_tick(ms) | self.asm_tick(ms) { busy = true; }
        if self.pic_tick() { busy = true; }
        self.wear_tick();
        self.stock_tick();
        self.norms_tick();
        self.gears_tick();
        self.cuts_tick();
        self.fasten_tick();
        self.remarks_tick();
        self.paper_tick();
        self.inertia_tick();
        if self.trial_tick() | self.make_tick() | self.cloth_tick() | self.flat_tick() | self.print_tick(ms) | self.mill_tick(ms) | self.nest_tick(ms) | self.differ_tick() { busy = true; self.dirty = true; }
        self.joins_tick();
        self.table_tick();
        self.boards_tick();
        if self.puck_tick(ms) { busy = true; }
        if self.guests_tick(now) { busy = true; }
        self.renews_tick();
        self.script_tick();
        self.film_tick();
        self.going_tick();
        // the stage gives room to the table and takes it back
        if self.work().is_some_and(|w| w.room != self.stage()) { self.sized(); self.dirty = true; }
        if self.say.as_ref().is_some_and(|s| s.until <= now || s.over.as_ref().is_some_and(|f| f(self))) { self.say = None; self.dirty = true; }
        // the hand rests: now the complete shape
        if self.work().is_some_and(|w| w.asked_quick && w.have == w.no && now - w.touched > 150.0) { self.ask(false); }
        if self.file.due(now) && !self.save_waits() { self.save_soon(); }
        busy
    }
    /// The next time something has to happen by itself.
    pub fn wake(&self) -> Option<f64> {
        let rest = self.work().filter(|w| w.asked_quick).map(|w| (w.touched + 151.0).max(self.clock + 10.0));
        [self.say.as_ref().map(|s| s.until), rest, self.file.at.filter(|_| !self.save_waits()), self.live.as_ref().and_then(|l| l.until), self.typed_wake(), self.sketch_wake(), self.table_wake(), self.boards_wake(), self.guests_wake(), self.going_wake(), self.trial_wake(), self.make_wake(), self.cloth_wake(), self.flat_wake(), self.print_wake(), self.mill_wake(), self.nest_wake(), self.rec_wake()].into_iter().flatten().reduce(f64::min)
    }
    pub fn drain(&mut self) {
        while let Some(o) = self.worker.take() { self.got(o); }
    }
    pub fn got(&mut self, o: Out) {
        if !matches!(o, Out::Quiet(_)) { self.dirty = true; }
        match o {
            Out::Later(f) | Out::Quiet(f) => f(self),
            Out::Early(e) => { let t = self.t; if let Some(w) = self.works.iter_mut().find(|w| w.id == e.work && w.no == e.no) { w.glimpse(e.all, t); } }
            Out::Built(r) => {
                let (t, calm) = (self.t, self.calm());
                let id = r.work;
                let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return };
                if !r.quick { w.took = r.ms; }
                let more = r.more;
                let looked = w.early.is_some();
                let fresh = w.take(r, t);
                if looked && calm && let Some(f) = w.flight.take() { w.scene.cam = f.end(); }
                let (dull, whole) = (w.dull.take(), !w.quick && !more);
                if let Some(e) = dull { self.tell(&say!("A body cannot be shown: {e}"), None); }
                if fresh && whole { self.look_over(id); self.weigh(id); }
                if fresh && self.here == Some(id) { self.after_build(); }
            }
        }
        if !self.hues.is_empty() { self.hue(); }
    }

    /// Weighs the bodies beside the window where that takes long. The panel tells it when it is known.
    fn weigh(&mut self, id: u32) {
        use rayon::prelude::*;
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return };
        w.weighing = None;
        if crate::work::light(&w.shown) { return; }
        let (mut had, held) = (std::collections::HashSet::new(), Arc::new(()));
        let mut all: Vec<kern_occt::Body> = w.shown.iter().map(|s| s.solid.body.kin().map_or(&s.solid.body, |k| k.0)).filter(|b| !b.is_weighed() && had.insert(b.id())).cloned().collect();
        all.sort_by_key(|b| std::cmp::Reverse(b.parts.faces.len()));
        let still = Arc::downgrade(&held);
        w.weighing = Some(held);
        self.worker.quiet(move || {
            all.par_iter().with_max_len(1).for_each(|b| if still.strong_count() > 0 { let _ = b.mass(); });
            move |a: &mut App| if still.strong_count() > 0 && let Some(w) = a.works.iter_mut().find(|w| w.id == id) { w.weighing = None; a.dirty = true; }
        });
    }

    // ---- changing the document ----
    /// Forgets all shapes and builds the part from its first step on.
    pub fn build_anew(&mut self) { self.worker.engine.store.clear(); if let Some(w) = self.work_mut() { w.rows_forget(); w.changed(); } self.ask(false); self.dirty = true; }
    /// Orders a build of what is on the screen.
    pub fn ask(&mut self, quick: bool) {
        self.relink();
        let Some(w) = self.work_mut() else { return };
        if w.asm.is_some() { (w.asked, w.have, w.asked_quick) = (w.no, w.no, false); return; }
        (w.asked, w.asked_quick) = (w.no, quick);
        let job = Job { no: w.no, work: w.id, part: w.part.clone(), quick, hand: w.hand, upto: w.upto() };
        self.worker.build(job);
    }
    /// A change that belongs to the gesture that goes on. It is undone as one with the others until `settle`.
    pub fn change<R>(&mut self, live: bool, f: impl FnOnce(&mut Part) -> Result<R, Said>) -> Result<R, Said> {
        let clock = self.clock;
        let near = self.could_take();
        let Some(w) = self.work_mut() else { return Err(say!("Nothing is open")) };
        let had = w.past.is_open();
        w.past.begin(&w.mark());
        let named = w.part.row_names();
        match f(&mut w.part) {
            Ok(r) => {
                w.part.tidy_besides(&near);
                // the row in use goes along with whatever happens to the part
                w.part.keep_named(&named);
                w.changed();
                w.touched = clock;
                // short builds are always complete ones
                let quick = live && w.took > 70.0;
                self.ask(quick);
                Ok(r)
            }
            Err(e) => { if !had { w.past.cancel(); } Err(e) }
        }
    }
    /// The gesture is over: one step for undo. A tool that is open holds its own.
    pub fn settle(&mut self) {
        let clock = self.clock;
        let Some(w) = self.work_mut() else { return };
        // behind an open sketch the first step that is made of it is the one to look at
        w.hand = w.tool.as_ref().and_then(|t| t.step).or_else(|| w.sketch.as_ref().and_then(|s| w.part.users(s.step).first().copied())).unwrap_or(0);
        if !w.holds() && !w.asm.as_ref().is_some_and(|a| a.mach.many) { let now = w.mark(); if w.past.end(&now) { w.tie(); self.file.touch(clock); } }
        if self.work().is_some_and(|w| w.asked != w.no || w.asked_quick) { self.ask(false); }
        self.dirty = true;
    }
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Part) -> Result<R, Said>) -> Result<R, Said> { let r = self.change(false, f); if r.is_ok() { self.settle(); } r }
    /// The same for changes that cannot fail.
    pub fn alter(&mut self, f: impl FnOnce(&mut Part)) { self.edit(|p| { f(p); Ok(()) }).ok(); }

    pub fn undo(&mut self) {
        if self.differs().is_some() { self.differ_undo(); return; }
        if self.asm_halt() { return; }
        // what is only typed so far goes first
        if self.typing.as_ref().is_some_and(|t| t.was.is_some()) { self.stop_typing(); return; }
        if self.session().is_some() { self.sketch_undo(true); return; }
        if self.shaping().is_some() { self.form_undo(true); return; }
        if self.work().is_some_and(|w| w.holds()) { self.leave_tool(false); return; }
        self.go_back(true);
    }
    pub fn redo(&mut self) { if self.differs().is_some() { } else if self.session().is_some() { self.sketch_undo(false); } else if self.shaping().is_some() { self.form_undo(false); } else if !self.work().is_some_and(|w| w.holds()) { self.go_back(false); } }
    pub fn go_back(&mut self, back: bool) {
        let clock = self.clock;
        self.live = None;
        let Some(w) = self.work_mut() else { return };
        let (now, was) = (w.mark(), w.past.depth());
        let Some(s) = (if back { w.past.undo(&now) } else { w.past.redo(&now) }) else { return };
        w.back_to(s);
        let with = w.links.get(&if back { was } else { was + 1 }).cloned();
        if w.asm.is_some() { if let Some(l) = with { self.links_back(&l, back); } self.file.touch(clock); self.asm_again(true); return; }
        w.changed();
        self.file.touch(clock);
        self.ask(false);
    }

    // ---- words at the foot of the stage ----
    pub fn tell(&mut self, s: impl Into<Said>, act: Option<(Said, Act)>) { self.say = Some(Say { text: s.into(), until: self.clock + if act.is_some() { 7000.0 } else { 3600.0 }, act, over: None }); self.dirty = true; }
    /// Offers something only until it has no sense any more.
    pub fn tell_until(&mut self, s: impl Into<Said>, act: (Said, Act), over: impl Fn(&App) -> bool + 'static) { self.tell(s, Some(act)); if let Some(s) = &mut self.say { s.over = Some(Rc::new(over)); } }
    /// Tells what was just done to the open part. Its "Undo" goes with the next change, or it would take that one back instead.
    pub fn tell_done(&mut self, s: impl Into<Said>) {
        let is = |a: &App| a.work().map(|w| (w.id, w.no));
        let was = is(self);
        self.tell_until(s, (say!("Undo"), act(|a| a.undo())), move |a| is(a) != was);
    }
    pub fn open_menu(&mut self, to: To, side: Side, list: Vec<Entry>) { let of = if let To::Key(k) = to { k } else { 0 }; self.menu = Some(Menu { to, side, list, of }); }
    pub fn menu_at(&mut self, p: Pt, list: Vec<Entry>) { self.open_menu(To::Box(rect(p.x, p.y, 0.0, 0.0)), Side::Below, list); }

    // ---- picking ----
    pub fn pick(&mut self, what: Sel, add: bool) { self.pick_at(Some(Picked { what, at: None }), add); }
    pub fn pick_at(&mut self, p: Option<Picked>, add: bool) {
        if self.first { return; }
        let t = self.t;
        self.stop_typing();
        let Some(w) = self.work_mut() else { return };
        w.pick(p, add);
        w.paint(t, false);
    }
    pub fn hover_step(&mut self, id: Option<u32>) {
        let t = self.t;
        if let Some(w) = self.work_mut() && w.hot_step != id { w.hot_step = id; w.paint(t, false); }
    }

    // ---- the stage ----
    pub fn on_stage(&mut self, r: Raw) {
        if self.pic_on_stage(&r) || self.paper_on_stage(&r) || self.trial_on_stage(&r) || self.make_on_stage(&r) || self.cloth_on_stage(&r) || self.flat_on_stage(&r) || self.print_on_stage(&r) || self.mill_on_stage(&r) || self.nest_on_stage(&r) || self.differ_on_stage(&r) { return; }
        if self.asm_on_stage(&r) { return; }
        match r {
            Raw::Move(p, m) => self.hover(p, m),
            Raw::Leave => { self.at = None; if self.session().is_some() { self.sketch_leave_stage(); } else if self.shaping().is_some() { self.form_leave_stage(); } else { self.cool(); } }
            Raw::Wheel(p, by, m) => {
                let k = (by.clamp(-160.0, 160.0) as f64 * if m.ctrl { 0.006 } else { 0.0016 }).exp();
                let k = if self.set.steer.flips() && !m.ctrl { 1.0 / k } else { k };
                let Some(w) = self.work_mut() else { return };
                let ((x, y), eye) = (w.local(p), w.eye());
                w.scene.cam.zoom(k, x, y, &eye);
                (w.flight, w.own_view, w.moved) = (None, false, true);
                self.sketch_view_moved();
            }
            Raw::Down(d) => {
                self.menu = None;
                self.live = None;
                let steer = self.set.steer;
                if d.button == 0 && self.tool_down(&d) { self.grab = Some(Grab { turn: Turn::Orbit, pivot: Vec3::ZERO, moved: false, tool: true }); return; }
                let Some(w) = self.work_mut() else { return };
                let ((x, y), eye) = (w.local(d.at), w.eye());
                let mut turn = steer.does(d.button, d.mods.shift, d.mods.ctrl);
                if w.locked() && turn == Turn::Orbit { turn = Turn::Pan; }
                let pivot = w.scene.touch(&eye, x, y).map_or(w.scene.cam.t, |f| f.p);
                self.grab = Some(Grab { turn, pivot, moved: false, tool: false });
                self.still = true;
            }
            Raw::Drag(d) => {
                let Some(mut g) = self.grab else { return };
                if !d.moved { return; }
                if !g.moved { g.moved = true; self.grab = Some(g); if g.turn == Turn::Ring && !g.tool { self.ring = Some(d.from); } }
                if g.tool { self.tool_drag(&d); return; }
                self.at = Some(d.at);
                let Some(w) = self.work_mut() else { return };
                let (x, y) = (d.by.x as f64, d.by.y as f64);
                if x == 0.0 && y == 0.0 { self.still = true; return; }
                w.flight = None;
                match g.turn {
                    Turn::Orbit => { w.scene.cam.orbit(x, y, g.pivot); w.own_view = false; }
                    Turn::Pan => { let e = w.eye(); w.scene.cam.pan(x, y, &e); w.own_view = false; }
                    Turn::Zoom => { let e = w.eye(); w.scene.cam.zoom((y * 0.008).exp(), w.room.w as f64 / 2.0, w.room.h as f64 / 2.0, &e); w.own_view = false; }
                    Turn::Ring => return,
                }
                w.moved = true;
                self.sketch_view_moved();
            }
            Raw::Up(d) => {
                let Some(g) = self.grab.take() else { return };
                // the press was taken away: nothing of it counts
                if d.phase == Phase::Stop {
                    if self.session().is_some() { self.sketch_stop(); } else if self.shaping().is_some() { self.form_stop(); } else if g.tool { self.tool_stop_draw(); }
                    self.dirty = true;
                    return;
                }
                if g.tool { self.tool_up(&d); return; }
                if g.turn == Turn::Ring && g.moved { self.ring_let(d.at); return; }
                if g.moved { self.hover(d.at, d.mods); self.dirty = true; return; }
                match d.button { 0 if d.double => self.double_on_stage(d.at, d.mods), 0 => self.click_on_stage(d.at, d.mods), 2 => if !self.sketch_right(d.at) { self.ring = Some(d.at); if self.shaping().is_some() { self.form_ring(d.at); } else if self.session().is_none() { self.right_pick(d.at); } }, _ => self.still = true }
            }
        }
    }
    fn cool(&mut self) {
        let t = self.t;
        self.still = true;
        let Some(w) = self.work_mut() else { return };
        // what hung at the pointer goes with it
        let hung = w.tool.as_mut().is_some_and(|t| t.let_go());
        let hot = w.hot.is_some() || w.hot_plane.is_some() || w.table.hot.is_some();
        if hot { (w.hot, w.hot_plane, w.table.hot) = (None, None, None); w.paint(t, false); }
        if hung { w.moved = true; }
        if hot || hung { self.still = false; }
    }
    /// The pointer goes over the stage without a button.
    pub fn hover(&mut self, p: Pt, m: Mods) {
        self.at = Some(p);
        self.still = true;
        if self.tool_hover(p, m) { self.still = false; return; }
        self.remark_hover(p);
        let (t, joins) = (self.t, self.shows_joins());
        let Some(w) = self.work_mut() else { return };
        if w.flight.is_some() { return; }
        let (edges, smooth) = w.tool.as_ref().map_or((true, joins), |x| x.takes_edges());
        let part = w.tool.is_some().then(|| w.under_any(p, edges, smooth)).flatten();
        let now = if w.tool.is_some() { part } else { w.helper_under(p, true).or_else(|| w.under_any(p, edges, smooth)).or_else(|| w.helper_under(p, false)) };
        let plane = if now.is_none() { w.plane_under(p) } else { None };
        let size = if now.is_none() { w.size_under(p) } else { None };
        let other = size != w.table.hot;
        w.table.hot = size;
        let same = match (&w.hot, &now) { (None, None) => true, (Some(a), Some(b)) => a.body == b.body && a.face == b.face && a.edge == b.edge && (a.face.is_some() || a.edge.is_some() || w.same(&a.what, &b.what)), _ => false } && plane == w.hot_plane;
        w.hot = now;
        w.hot_plane = plane;
        if !same { w.paint(t, false); }
        if !same || other { self.still = false; }
    }
    fn click_on_stage(&mut self, p: Pt, m: Mods) {
        if self.shaping().is_some() { self.form_click(p, m); return; }
        if self.tool_click(p, m) || self.remark_click(p) { return; }
        let Some(w) = self.work() else { return };
        // another size that stands beside the part
        if let Some(i) = w.size_under(p).filter(|_| w.under(p, true, self.shows_joins()).is_none()) { self.use_variant(i); return; }
        let what = w.helper_under(p, true).or_else(|| w.under_any(p, true, self.shows_joins())).map(|u| Picked { what: u.what, at: Some(u.at) }).or_else(|| w.helper_under(p, false).map(|u| Picked { what: u.what, at: Some(u.at) })).or_else(|| w.plane_under(p).map(|o| Picked { what: Sel::Plane(o), at: None })).or_else(|| w.image_under(p).map(|id| Picked { what: Sel::Step(id), at: None }));
        self.pick_on_stage(what, m.shift || m.ctrl);
    }
    /// Picks what was clicked on the part, and brings its body into view in the list, which can be longer than the window.
    /// Only from here: a list that moved under a click on one of its rows would let a double click hit another one.
    fn pick_on_stage(&mut self, p: Option<Picked>, add: bool) {
        self.pick_at(p, add);
        let body = self.work().filter(|w| w.shown.len() > 1).and_then(|w| w.body_of(&w.sel.last()?.what));
        if let Some(b) = body { self.reveal = Some(app_ui::el::key(("body", b))); }
    }
    /// A double click picks the step that made the face, or opens the sketch.
    fn double_on_stage(&mut self, p: Pt, m: Mods) {
        if self.shaping().is_some() { self.form_double(p, m); return; }
        if self.work().is_some_and(|w| w.tool.is_some()) { self.tool_click(p, m); return; }
        if self.remarks_on() { return; }
        let Some(w) = self.work() else { return };
        // two clicks on a part beside this one go over to it
        if let Some(Sel::Face(f)) = w.under_any(p, true, false).map(|u| u.what) && f.is_beside() { self.go_beside(f.step); return; }
        if let Some(id) = w.helper_under(p, true).or_else(|| w.under(p, true, false)).or_else(|| w.helper_under(p, false)).and_then(|u| w.made_by(&u.what)).or_else(|| w.image_under(p)) { self.left = true; self.sized(); self.edit_step(id); }
    }
    /// The right button picks what it points at, unless that is picked already.
    fn right_pick(&mut self, p: Pt) {
        let Some(w) = self.work() else { return };
        if w.tool.is_some() { return; }
        if let Some(u) = w.helper_under(p, true).or_else(|| w.under_any(p, true, false)).or_else(|| w.helper_under(p, false)) && !w.sel.iter().any(|s| w.same(&s.what, &u.what)) { self.pick_on_stage(Some(Picked { what: u.what, at: Some(u.at) }), false); }
    }

    // ---- looking ----
    pub fn flight(&self) -> f64 { if self.calm() { 0.0 } else { 420.0 } }
    /// Things jump instead of gliding: it was chosen here, or the desktop asks for it.
    pub fn calm(&self) -> bool { self.set.calm || self.desk.calm }
    /// Darker words and lines that stand out, chosen here or by the desktop.
    pub fn clear(&self) -> bool { self.set.clear || self.desk.clear }
    /// The desktop has said what it asks of every program.
    pub fn desktop_asks(&mut self, d: crate::desktop::Asks) {
        let was = std::mem::replace(&mut self.desk, d);
        if was == d { return; }
        // letters are large on this desktop: the very first start begins with everything as large, and a click still changes it
        if self.first && d.text != was.text && (self.set.scale - 1.0).abs() < 1e-9 && d.text > 1.05 { self.sized_by([1.15, 1.3, 1.5].into_iter().min_by(|a, b| (a - d.text).abs().total_cmp(&(b - d.text).abs())).unwrap_or(1.0)); }
        self.shade();
    }
    pub fn see_all(&mut self) {
        if self.paper().is_some() { self.paper_fit(); return; }
        if self.nests().is_some() { self.nest_fit(); return; }
        if self.page().is_some() { let Some(c) = self.work().map(|w| w.flight_end()) else { return }; self.pic_look(c.yaw, c.pitch, false); return; }
        if self.session().is_some() { self.sketch_fit(320.0); return; }
        let (now, ms) = (self.clock, self.flight());
        let Some(w) = self.work_mut() else { return };
        let c = w.scene.cam;
        let to = w.best(c.yaw, c.pitch, c.fov);
        w.fly(to, now, ms);
        w.sight_over();
        w.own_view = true;
    }
    /// Looks along a direction: straight for one axis, a little opened for all others.
    pub fn look_along(&mut self, d: Vec3) {
        if self.paper().is_some() || self.nests().is_some() { return; }
        if self.page().is_some() { let Some((yaw, pitch)) = self.work().map(|w| w.scene.cam.facing(d)) else { return }; self.pic_look(yaw, pitch, false); return; }
        let (now, ms) = (self.clock, self.flight());
        let Some(w) = self.work_mut() else { return };
        let one = [d.x, d.y, d.z].into_iter().filter(|v| v.abs() > 1e-6).count() == 1;
        let (yaw, pitch) = w.scene.cam.facing(d);
        let to = w.best(yaw, pitch, if one { FLAT } else { DEEP });
        w.fly(to, now, ms);
        w.sight_over();
        w.own_view = w.sketch.is_none();
        self.sketch_view_moved();
    }
    /// Straight at what is picked, or from above.
    pub fn look_at_it(&mut self) {
        if self.session().is_some() { self.sketch_fit(320.0); return; }
        if self.shaping().is_some() { self.form_look_at(); return; }
        let Some(w) = self.work() else { return };
        let n = match w.one().map(|p| &p.what) {
            Some(Sel::Plane(o)) => w.frame(o).map(|f| f.z()),
            Some(Sel::Face(f)) => w.frame(&On::Face(*f)).map(|f| f.z()).or_else(|| w.find_face(f).map(|(b, i)| w.shown[b].seen.faces[i].out)),
            Some(Sel::Step(id)) => w.built.as_ref().and_then(|b| b.flats.get(id)).map(|f| f.frame.z()),
            _ => None,
        };
        self.look_along(n.unwrap_or(Vec3::Z));
    }

    // ---- keys ----
    /// A key that no field wanted, written like in the menus: "Ctrl Z", "Shift S", "E", "Esc".
    pub fn key(&mut self, k: &str) -> bool {
        self.dirty = true;
        if self.first { match k { "Enter" if self.asks.is_some() => self.uses_said(), "Enter" => self.begun(), "Ctrl Q" => self.close(), _ => return false } return true; }
        if self.nudge(k) { return true; }
        if self.find.is_some() { return self.find_key(k); }
        if k == "Esc" { return self.escape(); }
        if k == "F1" { if matches!(self.sheet, Some(Sheet::Guide)) { self.sheet = None; } else { self.open_manual(); } return true; }
        if let Some(d) = k.strip_prefix("Ctrl ") {
            match d {
                "Z" => self.undo(), "Y" | "Shift Z" => self.redo(), "K" | "F" => self.open_find(), "S" => self.save_now(), "Shift S" => self.save_as(), "O" => self.open_dialog(), "N" => self.new_here(),
                "W" => match self.guests.here { Some(g) => self.close_guest(g), None => self.close_tab(self.here) }, "E" => self.open_export(), "Tab" => self.next_of_all(true), "Shift Tab" => self.next_of_all(false), "," => self.sheet = Some(Sheet::Settings("look")), "Q" => self.close(), "D" => self.copy_step(), "H" => self.show_versions(),
                "A" if self.shaping().is_some() => self.form_pick_all(),
                _ => return false,
            }
            return true;
        }
        if matches!(self.sheet, Some(Sheet::Keys)) { return self.key_seen(k); }
        if matches!(self.sheet, Some(Sheet::Export)) && k == "Enter" { self.ask_export(); return true; }
        if matches!(self.sheet, Some(Sheet::Ready)) && k == "Enter" { self.restart(false); return true; }
        if self.sheet.is_some() { return false; }
        if self.here.is_none() { return self.home_key(k); }
        // from here on a key is called as it came, wherever it is now
        if let Some(done) = self.pic_key(k).or_else(|| self.paper_key(k)) { return done; }
        if let Some(done) = self.trial_key(k).or_else(|| self.make_key(k)).or_else(|| self.cloth_key(k)).or_else(|| self.flat_key(k)).or_else(|| self.print_key(k)).or_else(|| self.mill_key(k)).or_else(|| self.nest_key_down(k)).or_else(|| self.differ_key(k)) { return done; }
        let came = self.moved().came(k).to_string();
        if self.given_key(&came) { return true; }
        let k = &came[..];
        if self.tool_key(k) { return true; }
        if let Some(done) = self.asm_key(k) { return done; }
        match k {
            "Enter" => if let Some(id) = self.work().and_then(|w| w.step_picked()) { self.edit_step(id); return true; },
            "Del" | "Backspace" => { self.delete_picked(); return true; }
            "F2" => { self.rename_picked(); return true; }
            "N" => { self.look_at_it(); return true; }
            "S" => { self.open_quick(); return true; }
            "L" | "C" | "R" => { self.draw_with(match k { "L" => "line", "C" => "circle", _ => "rect" }); return true; }
            "A" => { let b = match self.work().and_then(|w| w.one()).map(|p| p.what.clone()) { Some(Sel::Body(b)) => vec![b], _ => self.work().map_or(vec![], |w| w.sel.iter().filter_map(|p| if let Sel::Body(b) = p.what { Some(b) } else { None }).collect()) }; if b.is_empty() { self.pick_at(None, false); } self.open_stock(b); return true; }
            "F6" => { self.see_all(); return true; }
            "Home" | "0" if k == "Home" || !self.has_big() => { self.see_all(); return true; }
            "V" => { self.flip_seen(); return true; }
            "Shift A" => { self.open_tools(); return true; }
            "?" => { self.open_keys(); return true; }
            "Tab" => { let both = self.left || self.right; (self.left, self.right) = (!both, !both); self.sized(); return true; }
            "Space" => { self.ring = self.at.or(Some(self.stage().mid())); return true; }
            _ => {}
        }
        // a digit goes straight into the number that says most about what is picked
        let digit = k.len() == 1 && k.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-');
        // not into one that something else covers: among the materials it is looked for, such as 304
        if digit && self.stock_digit(k) { return true; }
        if digit && (self.wearing.is_some() || self.gears.is_some() || self.norms.is_some() || self.fasten.is_some()) && self.tool().is_none() { return true; }
        if digit && let Some(n) = self.big() { if !self.right { self.right = true; self.sized(); } self.type_into(n.0, n.1, Some(k.into())); return true; }
        if let Some(t) = crate::table::TOOLS.iter().find(|t| t.key == k) { self.start(t.id); return true; }
        false
    }
    /// The list of all tools, ready for a word.
    /// What a tool waits for before it can do anything here.
    pub fn lacks(&self, id: &str) -> Option<Said> {
        let w = self.work()?;
        if w.asm.is_some() { return (!matches!(id, "section" | "norm" | "gear" | "case" | "measure" | "nest" | "shaft" | "bearing" | "boltjoint" | "spring" | "remark" | "differ")).then_some(say!("Works in a part. Pick one and click Edit in place")); }
        crate::table::lacks(id, &w.has)
    }
    pub fn open_tools(&mut self) { self.filter.clear(); (self.menu, self.ring, self.sheet) = (None, None, Some(Sheet::Tools)); self.focus = Some(app_ui::el::key("filter")); self.dirty = true; }

    /// Lets go of one thing after another.
    pub fn escape(&mut self) -> bool {
        self.dirty = true;
        if self.ring.take().is_some() || self.menu.take().is_some() || self.find.take().is_some() { return true; }
        if matches!(self.sheet, Some(Sheet::Keys)) && self.keys.moving.take().is_some() { return true; }
        if self.sheet.is_some() { self.sheet = None; return true; }
        if self.naming.take().is_some() { return true; }
        if self.typing.is_some() { self.stop_typing(); return true; }
        if self.session().is_some_and(|s| s.naming.is_some()) { self.size_named(false); return true; }
        if self.session().is_some() { self.sketch_escape(); return true; }
        if self.shaping().is_some() { self.form_escape(); return true; }
        if self.cuts.is_some() { return self.close_cuts(); }
        if self.net_lift() { return true; }
        if self.norms_escape() || self.close_gears() || self.close_fasten() || self.remarks_escape() { return true; }
        if self.work().is_some_and(|w| w.tool.is_some()) { self.image_done(false); return true; }
        if self.stock_escape() || self.pic_escape() || self.paper_escape() || self.trial_escape() || self.make_escape() || self.cloth_escape() || self.flat_escape() || self.print_escape() || self.mill_escape() || self.nest_escape() || self.differ_escape() || self.close_wear() || self.work().is_some_and(|w| w.tool.is_none() && w.sel.is_empty() && w.sketch.is_none()) && self.check_escape() { return true; }
        if self.sight_escape() || self.asm_escape() { return true; }
        if self.work().is_some_and(|w| !w.sel.is_empty()) { self.pick_at(None, false); return true; }
        if self.work().is_some_and(|w| w.table.open) { self.show_table(false); return true; }
        false
    }

    // ---- the number that says most about what is picked ----
    pub fn big(&self) -> Option<(N, u64)> { let n = crate::view::right::driving(self)?; let k = place(if self.work()?.tool.is_some() { "tool" } else { "big" }, &n); Some((n, k)) }
    fn has_big(&self) -> bool { self.big().is_some() }
    /// Name, sign and kind of a size in a sketch.
    pub fn size_about(&self, step: u32, con: u32) -> Option<(Said, &'static str, Kind)> {
        use app_doc::app_sketch::{ConId, ConKind};
        let c = self.work()?.part.step(step)?.sketch()?.constraint(ConId::new(con))?;
        let (n, sign, kind) = match c.kind { ConKind::Dia(..) => (say!("Diameter"), "⌀", Kind::Length), ConKind::Rad(..) => (say!("Radius"), "R", Kind::Length), ConKind::Angle(..) => (say!("Angle"), "", Kind::Angle), ConKind::Dist { .. } | ConKind::Gap(..) | ConKind::Apart(..) => (say!("Distance"), "", Kind::Length), _ => (say!("Length"), "", Kind::Length) };
        let own = c.name.clone().filter(|n| !n.is_empty()).map(|n| { let mut c = n.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) });
        Some((own.map_or(n, Said::name), sign, kind))
    }

    // ---- steps ----
    pub fn delete_picked(&mut self) {
        let Some(w) = self.work() else { return };
        let mut ids: Vec<u32> = vec![];
        for p in &w.sel {
            match &p.what {
                Sel::Step(id) => ids.push(*id),
                Sel::Plane(On::Plane(id)) => ids.push(*id),
                Sel::Plane(_) => { self.tell(&say!("These planes always stay. {} hides them.", crate::keys::shown("V")), None); return; }
                Sel::Body(b) => { if w.part.steps.first().is_some_and(|s| s.id == b.step) && w.shown.len() > 1 { self.tell(say!("The part begins with this body. Pick a step to delete it."), None); return; } ids.push(b.step); }
                Sel::Shape(id, _) | Sel::Line(id, _) => ids.push(*id),
                s => {
                    let Some(id) = w.made_by(s) else { continue };
                    let Some(q) = w.part.step(id) else { continue };
                    if matches!(q.does, Does::Hole(_) | Does::Round(_) | Does::Chamfer(_) | Does::Pattern(_) | Does::Simple(_) | Does::Letters(_)) { ids.push(id); } else if matches!(q.does, Does::File(_)) && matches!(s, Sel::Face(_)) { self.start("erase"); return; } else { let n = q.name.clone(); self.tell(&say!("This belongs to {n}. Pick that step to delete it."), Some((say!("Pick it"), act(move |a| a.pick(Sel::Step(id), false))))); return; }
                }
            }
        }
        ids.sort();
        ids.dedup();
        self.delete_steps(&ids);
    }
    pub fn delete_steps(&mut self, ids: &[u32]) {
        if ids.is_empty() { return; }
        let Some(w) = self.work() else { return };
        // a part beside this one is let go of, and what was drawn from it stays
        if let [id] = ids && w.part.beside(*id).is_some() { return self.free_from(*id); }
        let ids: Vec<u32> = ids.iter().copied().filter(|i| w.part.beside(*i).is_none()).collect();
        let name = ids.first().and_then(|i| w.part.step(*i)).map_or(String::new(), |s| s.name.clone());
        let Ok(gone) = self.edit(|p| Ok(p.remove(&ids))) else { return };
        if let Some(w) = self.work_mut() { w.sel.clear(); w.hot_step = None; }
        let n = gone.more;
        let what = match (gone.asked, n) { (1, 0) => say!("Deleted: {name}"), (1, _) => say!("Deleted: {name}, and {n} step that needed it|Deleted: {name}, and {n} steps that needed it", n = n), (k, 0) => say!("Deleted: {k} steps"), (k, _) => say!("Deleted: {k} steps, and {n} step that needed them|Deleted: {k} steps, and {n} steps that needed them", n = n) };
        self.tell_done(what);
    }
    pub fn copy_step(&mut self) {
        let Some(id) = self.work().and_then(|w| w.step_picked()) else { return };
        let r = self.edit(|p| { let s = p.step(id).ok_or(say!("This step is not there any more"))?; let (does, name) = (s.does.clone(), s.name.clone()); let at = p.index(id).unwrap_or(0) + 1; let n = p.add(does); if let Some(q) = p.step_mut(n) { q.name.clone_from(&name); } let free = p.free_name(&name); if let Some(q) = p.step_mut(n) { q.name = free; } p.move_step(n, at); Ok(n) });
        if let Ok(n) = r { self.pick(Sel::Step(n), false); }
    }
    pub fn switch_step(&mut self, id: u32) {
        if self.work().is_some_and(|w| w.part.beside(id).is_some()) { self.tell(say!("This is a part beside this one. Lines were taken from it, so it cannot be switched off."), Some((say!("Follow it no more"), act(move |a| a.free_from(id))))); return; }
        self.alter(|p| if let Some(s) = p.step_mut(id) { s.off = !s.off; });
    }
    pub fn go_to_step(&mut self, n: usize, done: bool) {
        let r = self.change(!done, |p| { p.now = n.min(p.steps.len()); Ok(()) });
        if r.is_ok() && done { self.settle(); }
    }
    /// V: hides and shows what is picked, or the planes when nothing is.
    pub fn flip_seen(&mut self) {
        let Some(w) = self.work_mut() else { return };
        match w.one().map(|p| p.what.clone()) {
            Some(Sel::Body(b)) => self.show_body(b),
            Some(Sel::Step(id)) => self.switch_step(id),
            Some(Sel::Plane(o)) => { w.planes.retain(|p| *p != o); w.sel.clear(); }
            Some(Sel::Face(_) | Sel::Edge(_)) if w.shown.len() > 1 => { if let Some(b) = w.sel.first().and_then(|p| match &p.what { Sel::Face(f) => w.find_face(f), Sel::Edge(e) => w.find_edge(e), _ => None }).map(|x| w.shown[x.0].solid.id) { self.show_body(b); } }
            _ => if w.planes.is_empty() { w.planes = vec![On::Top, On::Front, On::Right]; } else { w.planes.clear(); },
        }
    }
    pub fn show_body(&mut self, b: names::Body) {
        self.sight_off();
        self.alter(|p| { let mut l = p.look(b); l.hide = !l.hide; p.set_look(b, l); });
        let t = self.t;
        if let Some(w) = self.work_mut() { w.dress(t); w.paint(t, true); }
    }
    /// Of these bodies, or of the part, where a body has none of its own.
    pub fn set_material(&mut self, of: &[names::Body], m: &'static str) {
        self.alter(|p| { if of.is_empty() { p.material = m.into(); } for b in of { let mut l = p.look(*b); l.material = if p.material == m { String::new() } else { m.into() }; p.set_look(*b, l); } });
        let t = self.t;
        if let Some(w) = self.work_mut() { w.dress(t); w.paint(t, true); }
    }

    pub fn new_param(&mut self, of: Option<(At, f64)>) {
        let r = self.edit(|p| { let n = p.add_param(); if let Some((at, v)) = &of { p.set_text(&At::Param(n.clone()), &app_doc::sums::number(*v))?; p.set_text(at, &n)?; } Ok(n) });
        match r { Ok(n) => { self.left = true; self.rename(Named::Param(n)); if let Some(q) = &mut self.naming { q.fresh = of.is_none(); } } Err(e) => self.tell(&e, None) }
    }

    // ---- names ----
    pub fn name_of(&self, n: &Named) -> Said {
        let Some(w) = self.work() else { return Said::default() };
        if let Some(a) = &w.asm { let m = &a.doc.mech; match n { Named::Comp(c) => return a.name(app_doc::app_joint::CompId::new(*c)), Named::Joint(j) => return a.joint_name(app_doc::app_joint::JointId::new(*j)), Named::Link(l) => return a.link_name(app_doc::app_joint::LinkId::new(*l)), Named::Many(id) => return a.doc.many(*id).map_or(Said::default(), |m| Said::name(m.name.clone())), Named::Pose(i) => return a.doc.poses.get(*i).map_or(Said::default(), |p| Said::from(p.name.clone())), Named::Setup(k) => return a.doc.setups.iter().find(|s| s.id == *k).map_or(Said::default(), |s| Said::from(s.name.clone())), Named::Cable(k) => return a.doc.cables.get(k).map_or(Said::default(), |c| Said::name(c.name.clone())), Named::Wire(k, i) => return a.doc.cables.get(k).and_then(|c| c.wires.get(*i)).map_or(Said::default(), |w| Said::name(w.name.clone())), _ => { let _ = m; } } }
        match n { Named::Part => Said::from(w.part.name.clone()), Named::Case(id) => w.part.trial.cases.iter().find(|c| c.id == *id).map_or(Said::default(), |c| Said::from(c.name.clone())), Named::Step(id) => w.part.step(*id).map_or(Said::default(), |s| Said::from(s.name.clone())), Named::Body(b) => w.body_name(*b), Named::Param(p) => Said::from(p.clone()), Named::Variant(i) => w.part.variants.get(*i).map_or(Said::default(), |v| Said::from(v.name.clone())), Named::Project(_) | Named::Comp(_) | Named::Joint(_) | Named::Link(_) | Named::Many(_) | Named::Pose(_) | Named::Setup(_) | Named::Cable(_) | Named::Wire(..) => Said::default() }
    }
    pub fn rename(&mut self, n: Named) { let first = if let Named::Project(Some(p)) = &n { p.file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned()) } else { app_ui::tongue::shown(&self.name_of(&n)) }; self.focus = Some(app_ui::el::key("naming")); self.naming = Some(Naming { what: n, now: first.clone(), first, fresh: false }); }
    pub fn rename_picked(&mut self) {
        let n = match self.work().and_then(|w| w.one()).map(|p| p.what.clone()) { Some(Sel::Step(id)) => Named::Step(id), Some(Sel::Body(b)) => Named::Body(b), None => Named::Part, _ => return };
        self.left = true;
        self.rename(n);
    }
    /// Enter in the field of a name. A number that was just made is asked for its value then.
    pub fn named_by_enter(&mut self, text: String) {
        let fresh = matches!(&self.naming, Some(Naming { what: Named::Param(_), fresh: true, .. }));
        let n = self.work().map_or(0, |w| w.part.params.len());
        self.named(true, Some(text));
        if let Some(p) = self.work().and_then(|w| w.part.params.last()).filter(|_| fresh && n > 0) { let n = crate::num::param(&p.id); let at = crate::num::place("param", &n); self.type_into(n, at, None); }
    }
    pub fn named(&mut self, keep: bool, text: Option<String>) {
        let Some(n) = self.naming.take() else { return };
        let v = text.unwrap_or(n.now).trim().to_string();
        if let Named::Project(None) = n.what { if keep { self.new_project(if v.is_empty() { &n.first } else { &v }); } return; }
        if !keep || v.is_empty() || v == n.first { return; }
        let r = match n.what {
            Named::Project(p) => { if let Some(p) = p { self.rename_project(&p, &v); } return; }
            Named::Part => self.edit(|p| { p.name.clone_from(&v); Ok(()) }),
            Named::Case(id) => { self.trial_set(|t| if let Some(c) = t.cases.iter_mut().find(|c| c.id == id) { c.name.clone_from(&v); }); Ok(()) }
            Named::Comp(c) => { self.asm_edit(|d| d.mech.rename(app_doc::app_joint::CompId::new(c), v.clone()).map_err(|e| e.why)); return; }
            Named::Joint(j) => { self.asm_edit(|d| d.mech.edit(app_doc::app_joint::JointId::new(j), |j| j.name.clone_from(&v)).map_err(|e| e.why)); return; }
            Named::Cable(k) => { self.cable_edit(k, |c| c.name.clone_from(&v)); return; }
            Named::Wire(k, i) => { self.cable_edit(k, |c| if let Some(w) = c.wires.get_mut(i) { w.name.clone_from(&v); }); return; }
            Named::Link(l) => { self.asm_edit(|d| d.mech.edit_link(app_doc::app_joint::LinkId::new(l), |l| l.name.clone_from(&v)).map_err(|e| e.why.into())); return; }
            Named::Setup(k) => { self.asm_edit(|d| { if let Some(s) = d.setups.iter_mut().find(|s| s.id == k) { s.name.clone_from(&v); } Ok(()) }); return; }
            Named::Many(id) => { self.asm_edit(|d| { if let Some(m) = d.many_mut(id) { m.name.clone_from(&v); } Ok(()) }); return; }
            Named::Pose(i) => { self.asm_edit(|d| { if let Some(p) = d.poses.get_mut(i) { p.name.clone_from(&v); } Ok(()) }); return; }
            Named::Step(id) => self.edit(|p| { if let Some(s) = p.step_mut(id) { s.name.clone_from(&v); } Ok(()) }),
            Named::Body(b) => self.edit(|p| { let mut l = p.look(b); l.name.clone_from(&v); p.set_look(b, l); Ok(()) }),
            Named::Param(old) => { let v: String = v.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect(); self.edit(|p| p.rename_param(&old, &v).map_err(Said::from)) }
            Named::Variant(i) => self.edit(|p| { if let Some(q) = p.variants.get_mut(i) { q.name.clone_from(&v); } Ok(()) }),
        };
        if let Err(e) = r { self.tell(&e, None); }
    }

    // ---- tabs ----
    pub fn go(&mut self, id: Option<u32>) {
        if self.here == id && self.guests.here.is_none() { return; }
        self.leave_here();
        (self.here, self.guests.here) = (id, None);
        // what was just made belongs on the shelf, so it is written first
        if id.is_none() { if self.file.at.is_some() && !self.works.is_empty() { self.save_soon(); } self.look_at_shelf(); }
        if let Some(w) = self.works.iter_mut().find(|w| Some(w.id) == id) { w.spare = false; }
        if let Some(id) = id && !self.tabs.contains(&id) { self.tabs.push(id); }
        self.sized();
        if self.work().is_some_and(|w| w.asked != w.no) { self.ask(false); }
        // a part it shows may have changed meanwhile
        if self.asm().is_some() { self.asm_again(true); }
    }
    /// Before something else comes in front.
    pub fn leave_here(&mut self) {
        if self.work().is_some_and(|w| w.holds()) { self.leave_tool(true); }
        self.close_picture();
        self.close_paper();
        self.close_trial();
        self.close_make();
        self.close_flat();
        self.close_print();
        self.close_mill();
        self.close_nest();
        self.close_differ();
        self.asm_halt();
        if let Some(a) = self.asm_mut() { (a.joining, a.pull, a.want, a.swap) = (None, None, None, None); }
        (self.live, self.typing, self.menu, self.ring, self.naming) = (None, None, None, None, None);
    }
    pub fn close_tab(&mut self, id: Option<u32>) {
        let Some(id) = id else { return };
        let Some(i) = self.tabs.iter().position(|t| *t == id) else { return };
        if self.here == Some(id) { let next = self.tabs.get(i + 1).or(if i > 0 { self.tabs.get(i - 1) } else { None }).copied(); self.go(next); }
        self.tabs.retain(|t| *t != id);
    }
    pub fn add_work(&mut self, part: Part) -> u32 {
        self.file.last += 1;
        let id = self.file.last;
        let mut w = Work::new(id, part);
        w.room = Rect::default();
        self.works.push(w);
        id
    }
    /// The usual new thing: a part, or a circuit board where there are only those.
    pub fn new_here(&mut self) { if self.has_parts() { self.new_part(); } else { self.open_guest(None, true); } }
    pub fn new_part(&mut self) {
        let mut i = self.works.len() + 1;
        while self.works.iter().any(|w| w.part.name == say!("Part {i}")) { i += 1; }
        let id = self.add_work(Part::new(&ecad_say::plain!("Part {i}")));
        self.go(Some(id));
        self.file.touch(self.clock);
    }
}

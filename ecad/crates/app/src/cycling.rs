//! "Power cycling": the board is switched on slowly, plugged in live, loses its supply for a moment, is unplugged and plugged in
//! again at once. What goes wrong comes first, with its curve and what helps; below it each supply can be looked at in
//! each way. The engine is [`ecad_bench::Cycles`], as for `ecad cycle`.

use crate::app::{App, Command, Request};
use crate::broken::names;
use crate::document::Target;
use crate::plot::{self, Plot, seconds, volts};
use crate::power::{head, row};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, text};
use crate::unread::unwritten;
use ecad_bench::{About, Cycles, Find, Played, Programs, Scene, Settings, Supplied, Weight, amps};
use ecad_board::{Board, NetId};
use ecad_say::{Said, Say, say};
use ecad_scene::{Ink, Surface};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
/// Supplies that are listed before one asks for all.
const FEW: usize = 8;
/// A curve is there once it stays within so much of where it ends.
const SETTLED: f64 = 0.03;
/// No plot is shorter, in seconds.
const SHORT: f64 = 20e-6;

/// What is shown only when one asks for it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum List {
    Supplies,
    Fine,
    Unknown,
    Assumed,
}

/// A find, as it is known again once it is worked out anew.
type Which = (About, Option<u32>, Option<NetId>);

fn which(f: &Find) -> Which {
    (f.about, f.part, f.net)
}

/// What came out, with the names of all parts of the board that it was worked out for.
struct Told {
    cycles: Cycles,
    parts: Vec<String>,
}

/// What is known of the board beside it, and the programs of its processors that were chosen by hand.
type Given = (Settings, Vec<(Option<String>, PathBuf)>);

/// Work in the background. Ends when it is let go.
struct Running {
    answer: Receiver<Result<Told, String>>,
    /// How many steps are done, and of how many.
    done: Arc<[AtomicUsize; 2]>,
    stop: Arc<AtomicBool>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct Page {
    pub open: bool,
    told: Option<Told>,
    trouble: Option<Said>,
    /// What this was worked out for.
    board: Weak<Board>,
    given: Option<Given>,
    running: Option<Running>,
    /// Something has changed, and other work has to end first.
    is_waiting: bool,
    picked: Option<Which>,
    scene: Option<Scene>,
    net: Option<NetId>,
    whole: Vec<List>,
}

enum Pressed {
    Close,
    Save,
    Program,
    /// By its name, as the list can be older than the board.
    Part(String),
}

impl Page {
    pub fn cycles(&self) -> Option<&Cycles> {
        self.told.as_ref().map(|t| &t.cycles)
    }

    pub fn trouble(&self) -> Option<&str> {
        self.trouble.as_ref().map(Said::english)
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some() || self.is_waiting
    }

    /// The find that is shown whole.
    pub fn picked(&self) -> Option<&Find> {
        self.cycles()?.finds.iter().find(|f| Some(which(f)) == self.picked)
    }

    /// The way and the supply whose curves are shown.
    pub fn shown(&self) -> Option<(Scene, NetId)> {
        self.shown_in(self.cycles()?)
    }

    fn take(&mut self, answer: Result<Told, Said>) {
        (self.told, self.trouble) = match answer {
            Ok(told) => (Some(told), None),
            Err(trouble) => (None, Some(trouble)),
        };
        if self.picked().is_none() {
            // The worst is open from the start.
            self.picked = self.cycles().and_then(|c| c.finds.first()).map(which);
        }
    }
}

impl App {
    pub(crate) fn cycling_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.cycling.open = !self.cycling.open;
        if self.cycling.open {
            self.close_beside(Command::Cycle);
        } else if self.cycling.running.take().is_some() | std::mem::take(&mut self.cycling.is_waiting) {
            // Whoever opens it again wants to have it.
            self.cycling.given = None;
        }
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_cycling(&self) -> bool {
        self.cycling.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    /// Lets go of another board.
    pub(crate) fn forget_cycling(&mut self) {
        self.cycling = Page { open: self.cycling.open, ..Page::default() };
    }

    /// Switches the board on and off in the background, again after each change.
    pub(crate) fn look_at_cycling(&mut self) {
        if !self.shows_cycling() {
            return;
        }
        let Some(doc) = &self.doc else { return };
        let given = (self.power.settings(doc), self.live.programs().to_vec());
        let of = &mut self.cycling;
        if std::ptr::eq(of.board.as_ptr(), Arc::as_ptr(&doc.board)) && of.given.as_ref() == Some(&given) {
            match of.running.as_ref().map(|r| r.answer.try_recv()) {
                None | Some(Err(TryRecvError::Empty)) => {}
                Some(answer) => {
                    of.running = None;
                    let fault = |_| Err(say!("the simulation stopped because of a fault in this program"));
                    of.take(answer.map_or_else(fault, |a| a.map_err(Said::from)));
                }
            }
            return;
        }
        self.cycling.is_waiting = self.moving.is_some() || self.copper_is_coming() || self.auto.is_busy() || self.case_is_coming();
        if self.cycling.is_waiting {
            return;
        }
        let folder = doc.path.parent().map(ToOwned::to_owned);
        let board = doc.board.clone();
        let design = self.drawing();
        let (send, answer) = channel();
        let wake = self.wake.clone();
        let (done, stop): (Arc<[AtomicUsize; 2]>, Arc<AtomicBool>) = Default::default();
        let of = &mut self.cycling;
        of.running = Some(Running { answer, done: done.clone(), stop: stop.clone() });
        (of.board, of.given) = (Arc::downgrade(&board), Some(given.clone()));
        self.compute.pool.spawn(move || {
            let own = Board::clone(&board);
            // Whoever changes the board next need not copy it.
            drop(board);
            let (settings, chosen) = given;
            let parts = own.footprints.iter().map(|f| f.reference().to_owned()).collect();
            let goes_on = |now: usize, all: usize| {
                done[1].store(all, Ordering::Relaxed);
                done[0].fetch_max(now, Ordering::Relaxed);
                wake();
                !stop.load(Ordering::Relaxed)
            };
            let cycles = Cycles::of(own, design.as_ref(), &settings, &Programs { chosen, folder }, &goes_on);
            if send.send(cycles.map(|cycles| Told { cycles, parts })).is_ok() {
                wake();
            }
        });
    }

    pub(crate) fn show_cycling(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_cycling() {
            return;
        }
        self.dock(area);
        let mut own = std::mem::take(&mut self.cycling);
        let pressed = own.show(&mut self.ui, area);
        self.cycling = own;
        match pressed {
            None => {}
            Some(Pressed::Close) => self.cycling_or_not(),
            Some(Pressed::Program) => {
                let folder = self.doc.as_ref().and_then(|d| d.path.parent()).map(ToOwned::to_owned);
                self.requests.push(Request::ChooseProgram(folder));
            }
            Some(Pressed::Part(name)) => {
                let part = self.doc.as_ref().and_then(|d| d.board.footprints.iter().position(|f| f.reference() == name));
                if let Some(part) = part {
                    self.go_to_warm(Target::Part(part as u32));
                }
            }
            Some(Pressed::Save) => {
                let name = self.doc.as_ref().and_then(|d| d.path.file_stem()).unwrap_or_default();
                let name = name.to_string_lossy().into_owned();
                self.requests.push(Request::NameCycles(name));
            }
        }
    }

    /// Writes all curves for a spreadsheet into the file that was chosen.
    pub(crate) fn save_cycles(&mut self, mut file: PathBuf) {
        let Some(cycles) = self.cycling.cycles().filter(|_| !self.cycling.is_busy()) else {
            return self.tell(say!("The curves are being worked out. Save them in a moment"), true);
        };
        if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) {
            file.as_mut_os_string().push(".csv");
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match ecad_save::write(&file, cycles.csv()) {
            Ok(()) => self.tell(say!("{name} is written"), false),
            Err(e) => self.tell(say!("{name} could not be written: {}", unwritten(&e)), true),
        }
    }
}

fn scene(scene: Scene) -> Said {
    match scene {
        Scene::Slow => say!("Switched on slowly"),
        Scene::Quick => say!("Plugged in live"),
        Scene::Cable => say!("With a long cable"),
        Scene::Dip => say!("Gone for 10 ms"),
        Scene::Off => say!("Unplugged"),
        Scene::Back => say!("Plugged in again"),
    }
}

/// What one sees in a scene, in a sentence.
fn means(scene: Scene, gap: f64) -> Said {
    match scene {
        Scene::Slow => say!("The supply comes up within 100 ms, as that of a large power pack, or as the sun rises on a solar cell."),
        Scene::Quick => say!("A live plug, a cable of 1 m, and empty capacitors on the board."),
        Scene::Cable => say!("The same with a cable of 3 m. Its coil lets the voltage swing higher."),
        Scene::Dip => say!("The contact is lost for a moment, as when somebody moves the plug."),
        Scene::Off => say!("How long the supplies take to get empty."),
        Scene::Back => say!("After {}, when most chips have too little to work and too much to start anew.", seconds(gap)),
    }
}

fn says(ui: &mut Ui, at: Area, y: &mut f32, words: impl Say, color: Color) {
    *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), words, STEP, text(theme::BODY, color)) + GAP;
}

/// The colour of a second curve, that of what carries current.
fn green() -> Color {
    theme::surface(Surface::Ink(Ink::Wire, None)).on_panel()
}

/// The piece of a scene in which something happens to these curves.
fn piece(played: &Played, curves: &[&Vec<f64>]) -> [f64; 2] {
    let times = &played.times;
    let last = times.last().copied().unwrap_or(1.0);
    let start = played.moves.get(1).copied().unwrap_or(0.0);
    let first = times.partition_point(|t| *t < start);
    let settled = |v: &&Vec<f64>| {
        let own = &v[first.min(v.len())..];
        let (least, most) = own.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        let end = own.last().copied().unwrap_or(0.0);
        let moving = own.iter().rposition(|v| (v - end).abs() > SETTLED * (most - least).max(1e-3));
        moving.map_or(start, |i| times[first + i])
    };
    let end = curves.iter().map(settled).fold(start, f64::max);
    let wide = (1.2 * (end - start)).max(SHORT);
    [(start - 0.08 * wide).max(times.first().copied().unwrap_or(0.0)), (start + wide).min(last)]
}

#[allow(clippy::too_many_arguments)]
fn drawn(ui: &mut Ui, at: Area, y: &mut f32, played: &Played, words: Said, own: &Vec<f64>, beside: Option<&Vec<f64>>, unit: fn(f64) -> String) {
    let along = piece(played, &[Some(own), beside].into_iter().flatten().collect::<Vec<_>>());
    if along[1] <= along[0] {
        return;
    }
    let trace = |v: &Vec<f64>| -> Vec<[f64; 2]> {
        // One point on each side more, so that the line goes through the edge.
        let from = played.times.partition_point(|t| *t < along[0]).saturating_sub(1);
        let to = (played.times.partition_point(|t| *t <= along[1]) + 1).min(played.times.len());
        played.times[from..to].iter().zip(&v[from..to]).map(|(t, v)| [*t, *v]).collect()
    };
    let (trace, more) = (trace(own), beside.map(|v| (trace(v), green())));
    let all = || trace.iter().chain(more.iter().flat_map(|m| m.0.iter()));
    let top = trace.iter().copied().max_by(|a, b| a[1].total_cmp(&b[1])).unwrap_or_default();
    let (least, most) = all().fold((0.0f64, 1e-3f64), |(a, b), p| (a.min(p[1]), b.max(p[1])));
    let span = most - least;
    let plot = Plot {
        words,
        along,
        up: [least - 0.06 * span, most + 0.12 * span],
        // From the moment at which the plug moves.
        ticks: plot::times(along, played.moves.get(1).copied().unwrap_or(0.0)),
        levels: vec![(top[1], unit(top[1]), Color::CLEAR), (0.0, "0".to_owned(), theme::PANEL_EDGE)],
        more: more.iter().cloned().collect(),
        trace: trace.clone(),
        band: None,
        limit: None,
        dot: None,
    };
    let zero = played.moves.get(1).copied().unwrap_or(0.0);
    plot.show(ui, at, y, |t, v| say!("{} at {}", unit(v), seconds(t - zero)));
}

impl Page {
    fn show(&mut self, ui: &mut Ui, area: Area) -> Option<Pressed> {
        let mut pressed = None;
        let mut rest = area;
        let done = self.running.as_ref().map(|r| [0, 1].map(|i| r.done[i].load(Ordering::Relaxed)));
        let note = match (&self.told, done) {
            (_, Some(_)) => say!("Working…"),
            (Some(told), None) => match [Weight::Bad, Weight::Look].map(|w| told.cycles.count(w)) {
                [0, 0] => say!("Nothing found"),
                [0, n] => say!("{n} to look at"),
                [n, _] => say!("{n} to repair"),
            },
            (None, None) => Said::default(),
        };
        if ui.closable(rest.cut_top(theme::HEAD_ROW), ecad_say::Word(Command::Cycle.name()), &note, "close power cycling") {
            pressed = Some(Pressed::Close);
        }
        if let Some([now, all]) = done {
            ui.done_line(rest.cut_top(3.0), now as f32 / all.max(1) as f32);
        }
        let told = self.told.take();
        if told.is_some() && !self.is_busy() {
            let foot = rest.cut_bottom(theme::BUTTON + 2.0 * GAP).inset(14.0, GAP);
            if ui.side_button("save power cycling", foot, say!("Save all curves as a table")) {
                pressed = Some(Pressed::Save);
            }
        }
        ui.scrolled("power cycling", rest, |ui, at| {
            let inner = at.inset(14.0, 0.0);
            let mut y = at.y + GAP;
            match &told {
                Some(told) => self.page(ui, at, &mut y, told, &mut pressed),
                None => {
                    let words = match &self.trouble {
                        Some(trouble) => trouble.clone().sentence(),
                        None => say!("The board is switched on slowly and quickly, with a long cable, loses its supply for 10 ms, is unplugged, and plugged in again at the worst moment."),
                    };
                    says(ui, inner, &mut y, words, theme::QUIET);
                }
            }
            y - at.y
        });
        self.told = told;
        pressed
    }

    fn page(&mut self, ui: &mut Ui, at: Area, y: &mut f32, told: &Told, pressed: &mut Option<Pressed>) {
        let (inner, cycles) = (at.inset(14.0, 0.0), &told.cycles);
        if cycles.finds.is_empty() {
            says(ui, inner, y, say!("Nothing to repair was found, in none of the six ways to switch it on and off."), theme::TEXT);
        }
        for (own, why) in &cycles.failed {
            says(ui, inner, y, say!("“{}” could not be worked out: {why}.", scene(*own)), theme::WARNING);
        }
        for (weight, title) in [(Weight::Bad, say!("To repair")), (Weight::Look, say!("To look at"))] {
            if cycles.count(weight) == 0 {
                continue;
            }
            head(ui, at, y, title, Some(cycles.count(weight)));
            for f in cycles.finds.iter().filter(|f| f.weight == weight) {
                self.find(ui, at, y, told, f, pressed);
            }
        }
        if !cycles.without.is_empty() {
            *y += GAP;
            let who = cycles.without.join(", ");
            says(ui, inner, y, say!("{who} has no program here. With it, one sees whether the program goes on after a break."), theme::QUIET);
            if ui.side_button("cycling program", Area::new(inner.x, *y, 150.0, theme::BUTTON), say!("Choose its program…")) {
                *pressed = Some(Pressed::Program);
            }
            *y += theme::BUTTON + GAP;
        }
        self.curves(ui, at, y, cycles);
        let name = |p: &u32| told.parts.get(*p as usize).cloned().unwrap_or_default();
        self.folded(ui, at, y, (List::Fine, say!("Looked at, and fine")), &cycles.fine);
        let unknown: Vec<String> = cycles.unknown.iter().map(name).collect();
        if !unknown.is_empty() {
            head(ui, at, y, say!("Chips that are not known"), Some(unknown.len()));
            if self.opens(ui, at, y, List::Unknown) {
                let words = say!("Nobody here knows what these ask of their supply, and whether they start anew after a short break. Look into their data sheets.");
                says(ui, inner, y, words, theme::QUIET);
                let all: Vec<(&str, usize)> = unknown.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
                if let Some(i) = names(ui, inner, y, "not known", &all, None) {
                    *pressed = Some(Pressed::Part(unknown[i].clone()));
                }
            }
        }
        self.folded(ui, at, y, (List::Assumed, say!("Taken for granted")), &cycles.assumes);
        *y += GAP;
        let words = say!("A jump at a plug that somebody measured was almost 40 V, and 29 V here. Only a measurement on the board is sure.");
        says(ui, inner, y, words, theme::QUIET);
    }

    /// Whether a list is shown whole. Else a row that opens it.
    fn opens(&mut self, ui: &mut Ui, at: Area, y: &mut f32, list: List) -> bool {
        if self.whole.contains(&list) {
            return true;
        }
        let (inner, clicked) = row(ui, at, y, theme::ROW, ("more power cycling", list));
        ui.text(inner, Side::Left, say!("Show them"), text(theme::SMALL, theme::QUIET));
        if clicked {
            self.whole.push(list);
        }
        false
    }

    fn folded(&mut self, ui: &mut Ui, at: Area, y: &mut f32, (list, title): (List, Said), all: &[String]) {
        if all.is_empty() {
            return;
        }
        head(ui, at, y, title, Some(all.len()));
        if self.opens(ui, at, y, list) {
            all.iter().for_each(|words| says(ui, at.inset(14.0, 0.0), y, words, theme::TEXT));
        }
    }

    fn find(&mut self, ui: &mut Ui, at: Area, y: &mut f32, told: &Told, f: &Find, pressed: &mut Option<Pressed>) {
        let is_open = self.picked == Some(which(f));
        let (mut line, clicked) = row(ui, at, y, theme::ROW, ("power cycling", f.about, f.part, f.net));
        let color = if f.weight == Weight::Bad { theme::ERROR } else { theme::WARNING };
        ui.text(line.cut_left(18.0), Side::Left, "!", text(theme::BODY, color).medium());
        let part = f.part.and_then(|p| told.parts.get(p as usize));
        let who = part.cloned().or_else(|| f.net.map(|n| told.cycles.name(n).to_owned())).unwrap_or_default();
        let used = ui.text(line, Side::Right, Said::name(who), text(theme::SMALL, theme::QUIET));
        line.cut_right(used + GAP);
        let style = text(theme::BODY, theme::TEXT);
        ui.text(line, Side::Left, f.about.says(), if is_open { style.medium() } else { style });
        if clicked {
            self.picked = (!is_open).then(|| which(f));
            if let (false, Some(part)) = (is_open, part) {
                *pressed = Some(Pressed::Part(part.clone()));
            }
        }
        if !is_open {
            return;
        }
        let inner = at.inset(14.0, 0.0);
        *y += 4.0;
        says(ui, inner, y, &f.text, theme::TEXT);
        let cycles = &told.cycles;
        // The worst of its scenes: a long cable jumps higher than a short one.
        let own = f.scenes.iter().find(|s| **s == Scene::Cable).or(f.scenes.first());
        if let Some(played) = own.and_then(|s| cycles.played.iter().find(|p| p.scene == *s)) {
            let what = scene(played.scene);
            if f.about == About::Current {
                current(ui, inner, y, played);
            } else if let Some((net, v)) = f.net.and_then(|n| Some((n, played.volts.get(&n)?))) {
                let beside = f.beside.and_then(|n| Some((n, played.volts.get(&n)?)));
                let name = cycles.name(net);
                let words = match beside {
                    Some((n, _)) => say!("{name}, green {}. {what}", cycles.name(n)),
                    None => say!("{name}. {what}"),
                };
                drawn(ui, inner, y, played, words, v, beside.map(|b| b.1), volts);
            }
        }
        if !f.cure.is_empty() {
            ui.text(Area::new(inner.x, *y, inner.w, STEP), Side::Left, say!("What helps"), text(theme::BODY, theme::TEXT).medium());
            *y += STEP;
            says(ui, inner, y, &f.cure, theme::TEXT);
        }
        if !f.source.is_empty() {
            let words = say!("Written in: {}", f.source);
            *y += ui.paragraph(Area::new(inner.x, *y, inner.w, 1e4), words, STEP, text(theme::SMALL, theme::QUIET)) + GAP;
        }
    }

    /// Any supply in any way, and the current at the plug.
    fn curves(&mut self, ui: &mut Ui, at: Area, y: &mut f32, cycles: &Cycles) {
        let inner = at.inset(14.0, 0.0);
        let Some((now, _)) = self.shown_in(cycles) else { return };
        head(ui, at, y, say!("See for yourself"), None);
        let all: Vec<(Said, Scene)> = cycles.played.iter().map(|p| (scene(p.scene), p.scene)).collect();
        let place = all.iter().position(|a| a.1 == now);
        if let Some(s) = names(ui, inner, y, "scene", &all, place) {
            self.scene = Some(s);
        }
        let Some((now, net)) = self.shown_in(cycles) else { return };
        let Some(played) = cycles.played.iter().find(|p| p.scene == now) else { return };
        *y += ui.paragraph(Area::new(inner.x, *y, inner.w, 1e4), means(now, cycles.gap), STEP, text(theme::SMALL, theme::QUIET)) + GAP;
        if let Some(v) = played.volts.get(&net) {
            drawn(ui, inner, y, played, Said::name(cycles.name(net).to_owned()), v, None, volts);
        }
        if now != Scene::Off {
            current(ui, inner, y, played);
        }
        let is_long = cycles.supplies.len() > FEW + 1 && !self.whole.contains(&List::Supplies);
        let shown = if is_long { FEW } else { cycles.supplies.len() };
        head(ui, at, y, say!("Supplies, in the order in which they come"), Some(cycles.supplies.len()));
        for s in &cycles.supplies[..shown] {
            self.supply(ui, at, y, cycles, s, s.net == net);
        }
        if is_long {
            self.opens(ui, at, y, List::Supplies);
        }
    }

    fn shown_in(&self, cycles: &Cycles) -> Option<(Scene, NetId)> {
        let scene = self.scene.filter(|s| cycles.played.iter().any(|p| p.scene == *s));
        let scene = scene.or_else(|| cycles.played.get(1).or(cycles.played.first()).map(|p| p.scene))?;
        let net = self.net.filter(|n| cycles.supplies.iter().any(|s| s.net == *n)).or(cycles.supplies.first().map(|s| s.net))?;
        Some((scene, net))
    }

    fn supply(&mut self, ui: &mut Ui, at: Area, y: &mut f32, cycles: &Cycles, s: &Supplied, is_shown: bool) {
        let (mut line, clicked) = row(ui, at, y, theme::ROW, ("supply that comes", s.net.0));
        if clicked {
            self.net = Some(s.net);
        }
        let words = match s.up {
            Some(t) => say!("up after {}", seconds(t.max(0.0))),
            None => say!("never up"),
        };
        let used = ui.text(line, Side::Right, words, text(theme::SMALL, theme::QUIET));
        line.cut_right(used + GAP);
        let style = text(theme::BODY, theme::TEXT);
        ui.text(line, Side::Left, Said::name(cycles.name(s.net).to_owned()), if is_shown { style.medium() } else { style });
        if !is_shown {
            return;
        }
        let empty = s.empty.map_or_else(|| say!("It keeps more than half a volt for 20 s."), |t| say!("It falls below half a volt {} after it is unplugged.", seconds(t)));
        let words = say!("{} at rest, at most {} with a long cable, at least {} while the supply is gone for 10 ms.", volts(s.rest), volts(s.peak), volts(s.dip));
        *y += ui.paragraph(Area::new(at.x + 14.0, *y, at.w - 28.0, 1e4), words.then(empty, " "), STEP, text(theme::SMALL, theme::QUIET)) + GAP;
    }
}

/// The current at the plug where it is the highest.
fn current(ui: &mut Ui, at: Area, y: &mut f32, played: &Played) {
    let highest = |v: &Vec<f64>| v.iter().copied().fold(0.0, f64::max);
    let Some(own) = played.amps.values().max_by(|a, b| highest(a).total_cmp(&highest(b))) else { return };
    drawn(ui, at, y, played, say!("Current at the plug"), own, None, amps);
}

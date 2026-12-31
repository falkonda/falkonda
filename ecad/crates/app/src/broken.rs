//! "Break each part once": what dies when a part opens, is shorted or sits the wrong way round, how hot it gets,
//! and whether the test of the board finds it. Where the test measures can be ticked, and the list follows at once.

use ecad_say::{Said, Say, say};
use crate::app::{App, Command, Request};
use crate::document::{Document, Target};
use crate::icons::Icon;
use crate::power::row;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, text};
use crate::unread::unwritten;
use ecad_bench::{Ask, Level, Row, Settings, Tested, Trial, Trials, degrees, watts};
use ecad_board::{Board, NetId};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Weak};

/// Between lines, and around what belongs together.
const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
/// Rows of a list, as long as nobody asks for more.
const FEW: usize = 8;
/// Names that stand beside each other, as long as they are not all asked for.
const NAMES: usize = 12;
/// So hot that nothing lasts, in °C.
const HOT: f64 = 150.0;

/// A fault, as it is found again in a new list: the name of the part and what is done to it.
type Which = (String, String);

/// What can be shown whole.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum List {
    Level(Level),
    Test,
    Skipped,
    Assumed,
}

/// What a list was worked out for, beside the board.
#[derive(Clone, PartialEq, Debug)]
struct Given {
    volts: Vec<(NetId, f64)>,
    around: f64,
    wind: f64,
    gives: Option<f64>,
    is_in_case: bool,
}

impl Given {
    fn of(settings: &Settings, gives: Option<f64>) -> Given {
        Given { volts: settings.volts.clone(), around: settings.around, wind: settings.wind, gives, is_in_case: settings.case.is_some() }
    }
}

/// Ends when it is let go.
struct Running {
    answer: Receiver<Result<Trials, String>>,
    /// How many faults are done, and of how many.
    done: Arc<[AtomicUsize; 2]>,
    stop: Arc<AtomicBool>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct Broken {
    pub open: bool,
    trials: Option<Trials>,
    trouble: Option<Said>,
    /// The board that this is about.
    board: Weak<Board>,
    given: Option<Given>,
    is_old: bool,
    running: Option<Running>,
    picked: Option<Which>,
    whole: Vec<List>,
    /// Where the test measures, by the names of the nets, if the person said so.
    test: Option<Vec<String>>,
    /// Nets that were ticked once. They stay in the list, so that one gets back what one took out.
    ticked: Vec<String>,
    /// The most that the supply gives, in amperes, if the person said so.
    gives: Option<f64>,
}

enum Pressed {
    Close,
    Again,
    Save,
    /// By its name, as the list can be older than the board.
    Part(String),
}

impl Broken {
    pub fn trials(&self) -> Option<&Trials> {
        self.trials.as_ref()
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    /// The fault that is shown whole.
    pub fn picked(&self) -> Option<&Trial> {
        let trials = self.trials.as_ref()?;
        trials.all.iter().find(|t| self.is_picked(trials, t))
    }

    fn is_picked(&self, trials: &Trials, t: &Trial) -> bool {
        self.picked.as_ref().is_some_and(|(part, what)| trials.parts[t.part as usize] == *part && t.what == *what)
    }

    fn take(&mut self, answer: Result<Trials, String>) {
        match answer {
            Ok(trials) => {
                (self.trials, self.trouble) = (Some(trials), None);
                if self.test.is_some() {
                    self.judge();
                }
            }
            Err(trouble) => (self.trials, self.trouble) = (None, Some(trouble.into())),
        }
    }

    /// Finds out anew what the test finds.
    fn judge(&mut self) {
        let Some(trials) = &mut self.trials else { return };
        let nets = self.test.as_ref().map(|all| all.iter().filter_map(|n| named(trials, n)).collect::<Vec<_>>());
        trials.measure_at(nets.as_deref());
    }

    /// Puts a net into the test, or takes it out.
    fn tick(&mut self, net: NetId) {
        let Some(trials) = &self.trials else { return };
        let name = trials.nets[net.0 as usize].clone();
        let now = || trials.test.iter().map(|n| trials.nets[n.0 as usize].clone()).collect();
        let test = self.test.get_or_insert_with(now);
        match test.iter().position(|n| *n == name) {
            Some(i) => drop(test.remove(i)),
            None => test.push(name.clone()),
        }
        if !self.ticked.contains(&name) {
            self.ticked.push(name);
        }
        self.judge();
    }
}

/// A net of the board that was tried.
fn named(trials: &Trials, name: &str) -> Option<NetId> {
    trials.nets.iter().position(|n| n == name).map(|i| NetId(i as u32))
}

impl App {
    pub(crate) fn broken_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.broken.open = !self.broken.open;
        if self.broken.open {
            self.close_beside(Command::Broken);
        } else if self.broken.running.take().is_some() {
            // What is only half done is begun anew.
            self.broken.board = Weak::new();
        }
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_broken(&self) -> bool {
        self.broken.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    /// Lets go of another board.
    pub(crate) fn forget_broken(&mut self) {
        self.broken = Broken { open: self.broken.open, ..Broken::default() };
    }

    /// Breaks the parts in the background, when the page opens and when one asks for it again.
    pub(crate) fn look_at_broken(&mut self) {
        if !self.shows_broken() {
            return;
        }
        let Some(doc) = &self.doc else { return };
        let of = &mut self.broken;
        match of.running.as_ref().map(|r| r.answer.try_recv()) {
            Some(Err(TryRecvError::Empty)) | None => {}
            Some(answer) => {
                of.running = None;
                let fault = |_| Err(String::from(say!("the simulation stopped because of a fault in this program")));
                of.take(answer.unwrap_or_else(fault));
            }
        }
        let settings = self.power.settings(doc);
        let given = Given::of(&settings, of.gives);
        let is_new = of.board.ptr_eq(&Weak::new());
        // It takes a while, so a changed board is only worked out when one asks for it.
        of.is_old = !is_new && (!std::ptr::eq(of.board.as_ptr(), Arc::as_ptr(&doc.board)) || of.given.as_ref() != Some(&given));
        if !is_new || of.running.is_some() || self.moving.is_some() || self.copper_is_coming() || self.auto.is_busy() || self.case_is_coming() {
            return;
        }
        let design = self.drawing();
        let board = self.doc.as_ref().map(|d| d.board.clone());
        let Some(board) = board else { return };
        let (send, answer) = channel();
        let wake = self.wake.clone();
        let (done, stop): (Arc<[AtomicUsize; 2]>, Arc<AtomicBool>) = Default::default();
        let running = Running { answer, done: done.clone(), stop: stop.clone() };
        let ask = Ask { gives: given.gives, ..Ask::default() };
        let of = &mut self.broken;
        (of.board, of.given, of.running, of.is_old) = (Arc::downgrade(&board), Some(given), Some(running), false);
        self.compute.pool.spawn(move || {
            let own = Board::clone(&board);
            // Whoever changes the board next need not copy it.
            drop(board);
            let goes_on = |now: usize, all: usize| {
                done[1].store(all, Ordering::Relaxed);
                // The window need not be drawn for each fault.
                if done[0].fetch_max(now, Ordering::Relaxed) * 50 / all.max(1) < now * 50 / all.max(1) {
                    wake();
                }
                !stop.load(Ordering::Relaxed)
            };
            if send.send(Trials::of(own, design.as_ref(), &settings, &ask, &goes_on)).is_ok() {
                wake();
            }
        });
    }

    pub(crate) fn show_broken(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_broken() {
            return;
        }
        self.dock(area);
        let mut own = std::mem::take(&mut self.broken);
        let selected = match self.doc.as_ref().map_or(&[][..], |d| &d.selection) {
            [Target::Net(net)] => Some(*net),
            _ => None,
        };
        let pressed = self.doc.as_ref().and_then(|doc| own.show(&mut self.ui, area, doc, selected));
        self.broken = own;
        match pressed {
            None => {}
            Some(Pressed::Close) => self.broken_or_not(),
            Some(Pressed::Again) => (self.broken.board, self.broken.running) = (Weak::new(), None),
            Some(Pressed::Part(name)) => {
                let part = self.doc.as_ref().and_then(|d| d.board.footprints.iter().position(|f| f.reference() == name));
                if let Some(part) = part {
                    self.go_to_warm(Target::Part(part as u32));
                }
            }
            Some(Pressed::Save) => {
                let name = self.doc.as_ref().and_then(|d| d.path.file_stem()).unwrap_or_default();
                let name = name.to_string_lossy().into_owned();
                self.requests.push(Request::NameFaults(name));
            }
        }
    }

    /// Writes the list for a spreadsheet into the file that was chosen.
    pub(crate) fn save_faults(&mut self, mut file: PathBuf) {
        let (Some(trials), Some(board)) = (&self.broken.trials, self.broken.board.upgrade()) else {
            return self.tell(say!("The board has changed. Try all parts again first"), true);
        };
        if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) {
            file.as_mut_os_string().push(".csv");
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match ecad_save::write(&file, trials.csv(&board)) {
            Ok(()) => self.tell(say!("{name} is written, with an empty column for who has checked each line"), false),
            Err(e) => self.tell(say!("{name} could not be written: {}", unwritten(&e)), true),
        }
    }
}

fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect()
}

fn says(ui: &mut Ui, at: Area, y: &mut f32, words: impl Say, color: Color) {
    *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), words, STEP, text(theme::BODY, color)) + GAP;
}

fn head(ui: &mut Ui, at: Area, y: &mut f32, words: impl Say, count: &str) {
    *y += GAP;
    let row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
    *y += theme::ROW;
    ui.text(row, Side::Left, words, text(theme::SMALL, theme::QUIET).medium());
    ui.text(row, Side::Right, count, text(theme::SMALL, theme::QUIET));
}

/// Names beside each other, in as many lines as it takes. Gives the one that was clicked.
pub(crate) fn names<T: Copy>(ui: &mut Ui, at: Area, y: &mut f32, name: impl Say, all: &[(impl Say, T)], now: Option<usize>) -> Option<T> {
    const HIGH: f32 = 24.0;
    let mut chosen = None;
    let mut x = at.x;
    for (i, (label, value)) in all.iter().enumerate() {
        let w = (ui.width(label, text(theme::BODY, theme::TEXT).medium()) + 14.0).min(at.w);
        if x > at.x && x + w > at.right() {
            (x, *y) = (at.x, *y + HIGH + 2.0);
        }
        let place = Area::new(x, *y, w, HIGH);
        ui.frame(place, theme::SMALL_RADIUS, Color::CLEAR, theme::PANEL_EDGE);
        if ui.button(&format!("{} {i}", name.english()), place, label, now == Some(i)) {
            chosen = Some(*value);
        }
        x += w + 4.0;
    }
    *y += HIGH + GAP;
    chosen
}

impl Broken {
    /// How many of a list are shown.
    fn shown(&self, list: List, all: usize) -> usize {
        match self.whole.contains(&list) {
            true => all,
            false if list == List::Level(Level::Hidden) || matches!(list, List::Skipped | List::Assumed) => 0,
            false if all <= FEW + 1 => all,
            false => FEW,
        }
    }

    /// The row for what isn't shown of a list.
    fn rest(&mut self, ui: &mut Ui, at: Area, y: &mut f32, list: List, all: usize) {
        let left = all - self.shown(list, all);
        if left == 0 {
            return;
        }
        // A line stands for several faults, so their number would look wrong beside that of the faults.
        let words = match list {
            _ if left == all => if all == 1 { say!("Show it") } else { say!("Show them") },
            List::Level(_) => say!("{left} more {}", if left == 1 { "line" } else { "lines" }),
            _ => say!("{left} more"),
        };
        let (inner, clicked) = row(ui, at, y, theme::ROW, ("more broken", list));
        ui.text(inner, Side::Left, &words, text(theme::SMALL, theme::QUIET));
        if clicked {
            self.whole.push(list);
        }
    }

    fn show(&mut self, ui: &mut Ui, area: Area, doc: &Document, selected: Option<NetId>) -> Option<Pressed> {
        let mut pressed = None;
        let mut rest = area;
        let done = self.running.as_ref().map(|r| [0, 1].map(|i| r.done[i].load(Ordering::Relaxed)));
        let note = match done {
            Some([_, 0]) => say!("Working…"),
            Some([now, all]) => say!("{now} of {all}"),
            None => Said::default(),
        };
        if ui.closable(rest.cut_top(theme::HEAD_ROW), ecad_say::Word(crate::app::Command::Broken.name()), &note, "close break each part") {
            pressed = Some(Pressed::Close);
        }
        if let Some([now, all]) = done {
            ui.done_line(rest.cut_top(3.0), now as f32 / all.max(1) as f32);
        }
        if self.is_old && !self.is_busy() {
            let mut again = rest.cut_top(theme::BUTTON + 10.0).inset(14.0, 5.0);
            if ui.side_button("break again", again.cut_right(100.0), say!("Try again")) {
                pressed = Some(Pressed::Again);
            }
            let is_other = self.board.upgrade().is_some_and(|b| Arc::ptr_eq(&b, &doc.board));
            let words = if is_other { say!("Something else is given") } else { say!("The board has changed") };
            ui.text(again, Side::Left, words, text(theme::SMALL, theme::WARNING));
        }
        let trials = self.trials.take();
        if trials.is_some() {
            let foot = rest.cut_bottom(theme::BUTTON + 2.0 * GAP).inset(14.0, GAP);
            // What is saved is about this board, and not about one from before.
            if !self.is_old && !self.is_busy() && ui.side_button("save broken parts", foot, say!("Save as a table")) {
                pressed = Some(Pressed::Save);
            }
        }
        let mut to_judge = None;
        ui.scrolled("broken parts", rest, |ui, at| {
            let inner = at.inset(14.0, 0.0);
            let mut y = at.y + GAP;
            let Some(trials) = &trials else {
                let words = match &self.trouble {
                    Some(trouble) => trouble.clone().sentence(),
                    None => say!("Each part is opened, shorted and turned round once, and the whole board is worked out again each time. Large boards take some minutes."),
                };
                says(ui, inner, &mut y, &words, theme::QUIET);
                return y - at.y;
            };
            for caution in &trials.cautions {
                ui.text(Area::new(inner.x, y, 14.0, STEP), Side::Left, "!", text(theme::BODY, theme::WARNING).medium());
                says(ui, Area { x: inner.x + 14.0, w: inner.w - 14.0, ..inner }, &mut y, caution, theme::TEXT);
            }
            let ((bad, bads), (found, all)) = (trials.found(true), trials.found(false));
            let count = trials.all.len();
            let first = say!("{count} faults were tried, one at a time. {all} of them change something.");
            says(ui, inner, &mut y, &first, theme::TEXT);
            let mut words = say!("A test that measures at the places below finds {found} of the {all}");
            if bads > 0 {
                words += say!(", and {bad} of the {bads} that can burn, burst or kill other parts");
            }
            says(ui, inner, &mut y, &say!("{words}."), theme::TEXT);
            to_judge = self.places(ui, at, &mut y, doc, trials, selected);
            for level in Level::ALL {
                self.level(ui, at, &mut y, trials, level, &mut pressed);
            }
            self.skipped(ui, at, &mut y, trials, &mut pressed);
            self.assumed(ui, at, &mut y, trials, &mut pressed);
            y + GAP - at.y
        });
        self.trials = trials;
        match to_judge {
            Some(Some(net)) => self.tick(net),
            Some(None) => {
                (self.test, self.ticked) = (None, Vec::new());
                self.judge();
            }
            None => {}
        }
        pressed
    }

    /// Where the test measures, and where it should too. Gives a net that was ticked, or `None` in it for the
    /// usual test.
    fn places(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, trials: &Trials, selected: Option<NetId>) -> Option<Option<NetId>> {
        let mut pressed = None;
        let inner = at.inset(14.0, 0.0);
        head(ui, at, y, say!("Where your test measures"), &trials.test.len().to_string());
        let words = match trials.tested {
            Tested::Told => say!("The places that you ticked, and the current of the supply."),
            Tested::Points => say!("The test points of this board, and the current of its supply."),
            Tested::SwitchOn => say!("This board has no test points. So its supplies count, and the current that it takes."),
        };
        says(ui, inner, y, words, theme::QUIET);
        let mut nets: Vec<NetId> = trials.usual().to_vec();
        for net in self.ticked.iter().filter_map(|n| named(trials, n)) {
            if !nets.contains(&net) {
                nets.push(net);
            }
        }
        let shown = self.shown(List::Test, nets.len());
        for net in &nets[..shown] {
            let is_in = trials.test.contains(net);
            let place = Area::new(inner.x, *y, inner.w, theme::ROW);
            *y += theme::ROW;
            if ui.check(&format!("test {}", net.0), place, trials.name(*net), is_in) {
                pressed = Some(Some(*net));
            }
        }
        self.rest(ui, at, y, List::Test, nets.len());
        let selected = selected.and_then(|n| named(trials, doc.board.nets.get(n.0 as usize)?));
        if let Some(net) = selected.filter(|n| !nets.contains(n) && trials.places.contains(n)) {
            let place = Area::new(inner.x, *y, inner.w, theme::ROW);
            *y += theme::ROW;
            if ui.check("test selected", place, &say!("{}, which is selected", trials.name(net)), false) {
                pressed = Some(Some(net));
            }
        }
        if trials.tested == Tested::Told {
            *y += 4.0;
            if ui.side_button("usual test", Area::new(inner.x, *y, 130.0, theme::BUTTON), say!("The usual places")) {
                pressed = Some(None);
            }
            *y += theme::BUTTON + GAP;
        }
        if !trials.more.is_empty() {
            *y += GAP;
            says(ui, inner, y, say!("It would find more with these too, one after the other:"), theme::QUIET);
            for (net, count) in &trials.more {
                let mut place = Area::new(inner.x, *y, inner.w, theme::ROW);
                *y += theme::ROW;
                ui.text(place.cut_right(70.0), Side::Right, &say!("{count} more"), text(theme::SMALL, theme::QUIET));
                if ui.check(&format!("test {}", net.0), place, trials.name(*net), false) {
                    pressed = Some(Some(*net));
                }
            }
        }
        pressed
    }

    fn level(&mut self, ui: &mut Ui, at: Area, y: &mut f32, trials: &Trials, level: Level, pressed: &mut Option<Pressed>) {
        let rows: Vec<&Row> = trials.rows.iter().filter(|r| trials.all[r.trials[0]].level == level).collect();
        if rows.is_empty() {
            return;
        }
        head(ui, at, y, &capital(level.says()), &trials.count(level).to_string());
        if level == Level::Hidden && self.shown(List::Level(level), rows.len()) == 0 {
            says(ui, at.inset(14.0, 0.0), y, say!("A fault that nobody sees waits for a second one."), theme::QUIET);
        }
        for r in &rows[..self.shown(List::Level(level), rows.len())] {
            self.fault(ui, at, y, trials, r, pressed);
        }
        self.rest(ui, at, y, List::Level(level), rows.len());
    }

    /// One row: the parts, what is done to them, how hot it gets and whether the test finds it.
    fn fault(&mut self, ui: &mut Ui, at: Area, y: &mut f32, trials: &Trials, own: &Row, pressed: &mut Option<Pressed>) {
        const HIGH: f32 = 42.0;
        let name = |p: u32| trials.parts.get(p as usize).map_or("", String::as_str);
        let first = &trials.all[own.trials[0]];
        let picked = own.trials.iter().position(|i| self.is_picked(trials, &trials.all[*i]));
        let (inner, clicked) = row(ui, at, y, HIGH, ("broken", first.part, first.what.as_str()));
        if clicked {
            self.picked = if picked.is_some() { None } else { Some((name(first.part).to_owned(), first.what.clone())) };
            if picked.is_none() {
                *pressed = Some(Pressed::Part(name(first.part).to_owned()));
            }
        }
        let mut lines = inner.inset(0.0, 3.0);
        let mut top = lines.cut_top(STEP);
        let icon = if picked.is_some() { Icon::Below } else { Icon::After };
        ui.icon(top.cut_left(16.0), icon, 14.0, theme::QUIET);
        lines.cut_left(16.0);
        let hottest = own.trials.iter().filter_map(|i| trials.all[*i].hottest).map(|h| h.1).max_by(f64::total_cmp);
        if let Some(celsius) = hottest {
            let color = if celsius >= HOT { theme::ERROR } else { theme::TEXT };
            let used = ui.text(top, Side::Right, &degrees(celsius), text(theme::BODY, color));
            top.cut_right(used + GAP);
        }
        let mut parts: Vec<&str> = own.trials.iter().map(|i| name(trials.all[*i].part)).collect();
        // A chip has several faults of the same kind.
        parts.dedup();
        let words = match parts.len() {
            0..=3 => Said::from(parts.join(", ")),
            n => say!("{}, {} and {} more", parts[0], parts[1], n - 2),
        };
        ui.text(top, Side::Left, &words, text(theme::BODY, theme::TEXT).medium());
        if first.level < Level::Hidden {
            let (words, color) = if first.found.is_by_test() { (say!("Test finds it"), theme::QUIET) } else { (say!("Test misses it"), theme::WARNING) };
            let used = ui.text(lines, Side::Right, words, text(theme::SMALL, color));
            lines.cut_right(used + GAP);
        }
        ui.text(lines, Side::Left, &capital(&first.what), text(theme::SMALL, theme::QUIET));
        if let Some(i) = picked {
            self.details(ui, at.inset(14.0, 0.0), y, trials, own, i, pressed);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn details(&mut self, ui: &mut Ui, at: Area, y: &mut f32, trials: &Trials, own: &Row, i: usize, pressed: &mut Option<Pressed>) {
        let name = |p: u32| trials.parts.get(p as usize).map_or("", String::as_str);
        let at = Area { x: at.x + 16.0, w: at.w - 16.0, ..at };
        let trial = &trials.all[own.trials[i]];
        *y += 4.0;
        if own.trials.len() > 1 {
            let is_whole = self.whole.contains(&List::Level(trial.level)) || own.trials.len() <= NAMES + 1;
            let shown = if is_whole { own.trials.len() } else { NAMES.max(i + 1) };
            let all: Vec<(&str, usize)> = own.trials[..shown].iter().map(|t| (name(trials.all[*t].part), *t)).collect();
            if let Some(t) = names(ui, at, y, say!("broken one"), &all, Some(i)) {
                let part = name(trials.all[t].part).to_owned();
                self.picked = Some((part.clone(), trials.all[t].what.clone()));
                *pressed = Some(Pressed::Part(part));
            }
            if shown < own.trials.len() {
                says(ui, at, y, &say!("And {} more, which are all in the table.", own.trials.len() - shown), theme::QUIET);
            }
        }
        if i > 0 {
            says(ui, at, y, &format!("{}.", capital(&trial.what)), theme::QUIET);
        }
        says(ui, at, y, &trial.happens, theme::TEXT);
        if let Some((part, celsius, heat)) = trial.hottest {
            let from = if heat > 0.0 { say!(", from {}", watts(heat)) } else { Said::default() };
            says(ui, at, y, &say!("Warmest: {} at {}{from}.", name(part), degrees(celsius)), theme::TEXT);
        }
        if trial.level < Level::Unknown {
            let color = if trial.level == Level::Hidden || trial.found.is_by_test() { theme::TEXT } else { theme::WARNING };
            says(ui, at, y, &say!("Does the test find it? {}.", trials.finds(trial)), color);
        }
        if let Some((part, pin)) = trial.noticed.as_ref().filter(|_| !trial.found.is_by_test()) {
            says(ui, at, y, &say!("{} could notice it at pin {pin}, if its program looks.", name(*part)), theme::TEXT);
        }
        if !trial.harmed.is_empty() {
            says(ui, at, y, say!("Takes harm too:"), theme::QUIET);
            *y -= 4.0;
            let all: Vec<(&str, u32)> = trial.harmed.iter().take(NAMES).map(|p| (name(*p), *p)).collect();
            if let Some(part) = names(ui, at, y, "harmed", &all, None) {
                *pressed = Some(Pressed::Part(name(part).to_owned()));
            }
        }
    }

    fn skipped(&mut self, ui: &mut Ui, at: Area, y: &mut f32, trials: &Trials, pressed: &mut Option<Pressed>) {
        if trials.skipped.is_empty() {
            return;
        }
        head(ui, at, y, say!("Not tried"), &trials.skipped.len().to_string());
        self.rest(ui, at, y, List::Skipped, trials.skipped.len());
        if !self.whole.contains(&List::Skipped) {
            return;
        }
        let name = |p: u32| trials.parts.get(p as usize).map_or("", String::as_str);
        let mut whys: Vec<&str> = trials.skipped.iter().map(|s| s.1).collect();
        whys.sort_unstable();
        whys.dedup();
        for why in whys {
            says(ui, at.inset(14.0, 0.0), y, &format!("{}:", capital(why)), theme::QUIET);
            *y -= 4.0;
            let all: Vec<(&str, u32)> = trials.skipped.iter().filter(|s| s.1 == why).map(|s| (name(s.0), s.0)).collect();
            if let Some(part) = names(ui, at.inset(14.0, 0.0), y, why, &all, None) {
                *pressed = Some(Pressed::Part(name(part).to_owned()));
            }
        }
    }

    fn assumed(&mut self, ui: &mut Ui, at: Area, y: &mut f32, trials: &Trials, pressed: &mut Option<Pressed>) {
        let inner = at.inset(14.0, 0.0);
        head(ui, at, y, say!("The supply gives at most"), "");
        let all = [(say!("As usual"), None), (say!("0.5 A"), Some(0.5)), (say!("2 A"), Some(2.0)), (say!("10 A"), Some(10.0))];
        let all = all.map(|(words, amps)| (words.to_owned(), amps));
        let place = Area::new(inner.x, *y, inner.w, theme::BUTTON + 4.0);
        if let Some(gives) = ui.one_of("supply gives", place, &all, self.gives).filter(|g| *g != self.gives) {
            self.gives = gives;
            *pressed = Some(Pressed::Again);
        }
        *y += theme::BUTTON + 4.0 + GAP;
        says(ui, inner, y, say!("What it gives into a short decides what gets hot."), theme::QUIET);
        head(ui, at, y, say!("Taken for granted"), &trials.assumes.len().to_string());
        self.rest(ui, at, y, List::Assumed, trials.assumes.len());
        if self.whole.contains(&List::Assumed) {
            for words in &trials.assumes {
                says(ui, inner, y, words, theme::TEXT);
            }
            says(ui, inner, y, say!("Other voltages, and where the board is used, can be said under “Power and heat”."), theme::QUIET);
        }
    }
}
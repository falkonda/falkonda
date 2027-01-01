//! "Battery life": how long a battery lasts while the board runs its real program, what empties it, and what would
//! help most. The engine is [`ecad_bench::Drain`], as for `ecad battery`. Which battery it is and what a chip takes is
//! typed right here and goes into the fields of the parts, so that it stays with the design.

use crate::app::{App, Command, Request};
use crate::document::{Document, Target};
use crate::icons::Icon;
use crate::input::Key;
use crate::line::Line;
use crate::power::{head, row};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use crate::unread::unwritten;
use ecad_bench::trust::Kind;
use ecad_bench::{BATTERY, Battery, Drain, Drained, Drains, Settings, Taker, amps, three};
use ecad_board::Board;
use ecad_say::say;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};
use std::time::SystemTime;

const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
/// Rows of a list, as long as nobody asks for more.
const FEW: usize = 8;
/// Of the names in front of the fields.
const LABEL: f32 = 72.0;
/// The field of a part that tells what it takes.
const LOAD: &str = "Load";

#[derive(Clone, PartialEq, Debug)]
enum Spot {
    Battery,
    /// What a part takes, by its name.
    Load(String),
}

/// Work in the background.
struct Work {
    answer: Receiver<Result<Drained, String>>,
    is_unwanted: Arc<AtomicBool>,
    /// So many seconds of the board have passed.
    seconds: Arc<AtomicU32>,
}

impl Drop for Work {
    fn drop(&mut self) {
        self.is_unwanted.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct Page {
    pub open: bool,
    told: Option<Drained>,
    trouble: Option<String>,
    /// What this was worked out for.
    board: Weak<Board>,
    given: Option<(Settings, Drains)>,
    /// The programs that ran, and when they were written.
    ran: Vec<(PathBuf, Option<SystemTime>)>,
    work: Option<Work>,
    /// Something has changed, and other work has to end first.
    is_waiting: bool,
    /// Which battery feeds it, and what it is if it is no part of the board.
    from: Option<String>,
    said: Option<String>,
    picked: Option<String>,
    is_whole: bool,
    typing: Option<(Spot, Line)>,
    /// What was typed last and can't be read.
    wrong: Option<(Spot, String)>,
    project: PathBuf,
}

enum Pressed {
    Close,
    Save,
    Program,
    From(String),
    Part(String),
    Battery(String),
    Load(String, String),
}

impl Page {
    pub fn drain(&self) -> Option<&Drain> {
        self.told.as_ref().map(|t| &t.drain)
    }

    pub fn trouble(&self) -> Option<&str> {
        self.trouble.as_deref()
    }

    pub fn is_busy(&self) -> bool {
        self.work.is_some() || self.is_waiting
    }

    pub(crate) fn is_typing(&self) -> bool {
        self.open && self.typing.is_some()
    }

    /// Takes what was typed. `stays` if one may go on typing where it can't be read.
    fn settle(&mut self, stays: bool) -> Option<Pressed> {
        let (spot, line) = self.typing.take()?;
        let said = line.text().trim().to_owned();
        self.wrong = None;
        let is_read = said.is_empty() || match &spot {
            Spot::Battery => self.drain().is_some_and(|d| d.battery.clone().told(&said).is_ok()),
            Spot::Load(_) => ecad_bench::reads_load(&said),
        };
        if is_read {
            return Some(match spot {
                Spot::Battery => Pressed::Battery(said),
                Spot::Load(part) => Pressed::Load(part, said),
            });
        }
        self.wrong = Some((spot.clone(), said));
        self.typing = stays.then_some((spot, line));
        None
    }

    fn keys(&mut self, ui: &mut Ui) -> Option<Pressed> {
        self.typing.as_ref()?;
        let typed = std::mem::take(&mut ui.input.text);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
        }
        let mut pressed = None;
        for key in std::mem::take(&mut ui.input.keys) {
            match (key, &mut self.typing) {
                (Key::Escape, _) => (self.typing, self.wrong) = (None, None),
                (Key::Enter | Key::Tab, Some(_)) => pressed = self.settle(true).or(pressed),
                (key, Some((_, line))) => {
                    line.key(key, ui.input.mods);
                }
                _ => {}
            }
        }
        pressed
    }
}

impl App {
    pub(crate) fn battery_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.battery.open = !self.battery.open;
        if self.battery.open {
            self.close_beside(Command::Battery);
        } else if self.battery.work.take().is_some() | std::mem::take(&mut self.battery.is_waiting) {
            // Whoever opens it again wants to have it.
            self.battery.given = None;
        }
        (self.battery.typing, self.battery.wrong) = (None, None);
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_battery(&self) -> bool {
        self.battery.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    /// Lets go of another board.
    pub(crate) fn forget_battery(&mut self) {
        let project = self.doc.as_ref().map(|d| d.path.with_extension("")).unwrap_or_default();
        let old = std::mem::take(&mut self.battery);
        let new = Page { open: old.open, project, ..Page::default() };
        self.battery = match old.project == new.project {
            true => Page { from: old.from, said: old.said, ..new },
            false => new,
        };
    }

    /// Lets the board run in the background, again after each change.
    pub(crate) fn look_at_battery(&mut self) {
        if !self.shows_battery() {
            return;
        }
        let Some(doc) = &self.doc else { return };
        let of = &mut self.battery;
        let asks = Drains {
            from: of.from.clone(),
            battery: of.said.clone(),
            programs: self.live.programs().to_vec(),
            folder: doc.path.parent().map(ToOwned::to_owned),
            wifi: self.live.router().clone(),
            ..Drains::default()
        };
        let given = (self.power.settings(doc), asks);
        let is_same = std::ptr::eq(of.board.as_ptr(), Arc::as_ptr(&doc.board)) && of.given.as_ref() == Some(&given)
            && of.ran.iter().all(|(path, then)| written(path) == *then);
        if is_same {
            match of.work.as_ref().map(|w| w.answer.try_recv()) {
                None | Some(Err(TryRecvError::Empty)) => {}
                Some(answer) => {
                    of.work = None;
                    let fault = |_| Err("the simulation stopped because of a fault in this program".to_owned());
                    of.ran.clear();
                    (of.told, of.trouble) = match answer.unwrap_or_else(fault) {
                        Ok(told) => {
                            of.ran = told.ran.iter().map(|(_, path)| (path.clone(), written(path))).collect();
                            (Some(told), None)
                        }
                        Err(trouble) => (None, Some(trouble)),
                    };
                }
            }
            return;
        }
        self.battery.is_waiting = self.moving.is_some() || self.copper_is_coming() || self.auto.is_busy();
        if self.battery.is_waiting {
            return;
        }
        let design = self.drawing();
        let Some(board) = self.doc.as_ref().map(|d| d.board.clone()) else { return };
        let (send, answer) = channel();
        let (is_unwanted, seconds) = <(Arc<AtomicBool>, Arc<AtomicU32>)>::default();
        let wake = self.wake.clone();
        let of = &mut self.battery;
        of.ran.clear();
        (of.board, of.given) = (Arc::downgrade(&board), Some(given.clone()));
        of.work = Some(Work { answer, is_unwanted: is_unwanted.clone(), seconds: seconds.clone() });
        self.compute.pool.spawn(move || {
            let own = Board::clone(&board);
            // Whoever changes the board next need not copy it.
            drop(board);
            let mut tell = |passed: f64| {
                if seconds.swap(passed as u32, Ordering::Relaxed) != passed as u32 {
                    wake();
                }
                !is_unwanted.load(Ordering::Relaxed)
            };
            if send.send(Drain::of(own, design.as_ref(), &given.0, &given.1, &mut tell)).is_ok() {
                wake();
            }
        });
    }

    pub(crate) fn show_battery(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_battery() {
            return;
        }
        self.dock(area);
        let mut own = std::mem::take(&mut self.battery);
        let pressed = self.doc.as_ref().and_then(|doc| own.show(&mut self.ui, area, doc));
        self.battery = own;
        match pressed {
            None => {}
            Some(Pressed::Close) => self.battery_or_not(),
            Some(Pressed::Program) => {
                let folder = self.doc.as_ref().and_then(|d| d.path.parent()).map(ToOwned::to_owned);
                self.requests.push(Request::ChooseProgram(folder));
            }
            // What was typed was said about the other one.
            Some(Pressed::From(name)) => (self.battery.from, self.battery.said) = (Some(name), None),
            Some(Pressed::Part(name)) => {
                let part = self.doc.as_ref().and_then(|d| d.board.footprints.iter().position(|f| f.reference() == name));
                if let Some(part) = part {
                    self.go_to_warm(Target::Part(part as u32));
                }
            }
            Some(Pressed::Battery(said)) => {
                let own = self.battery.drain().filter(|d| d.battery.part.is_some() && !d.battery.is_instead);
                match own.map(|d| d.called(d.battery.part.as_slice())) {
                    Some(name) => self.write_battery("Say which battery it is", &name, BATTERY, said),
                    _ => self.battery.said = Some(said).filter(|s| !s.is_empty()),
                }
            }
            Some(Pressed::Load(name, said)) => self.write_battery("Say what a part takes", &name, LOAD, said),
            Some(Pressed::Save) => {
                let name = self.doc.as_ref().and_then(|d| d.path.file_stem()).unwrap_or_default();
                let name = name.to_string_lossy().into_owned();
                self.requests.push(Request::NameBattery(name));
            }
        }
    }

    fn write_battery(&mut self, label: &str, part: &str, field: &'static str, said: String) {
        let Some(doc) = &self.doc else { return };
        let all = doc.board.footprints.iter().filter(|f| f.reference() == part).map(|f| (f.node, said.clone())).collect();
        self.write_fields(label, field, all, false);
    }

    /// Writes the list for a spreadsheet into the file that was chosen.
    pub(crate) fn save_battery(&mut self, mut file: PathBuf) {
        let Some(drain) = self.battery.drain().filter(|_| !self.battery.is_busy()) else {
            return self.tell("The list is being worked out. Save it in a moment".to_owned(), true);
        };
        if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) {
            file.as_mut_os_string().push(".csv");
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match ecad_save::write(&file, drain.csv()) {
            Ok(()) => self.tell(say!("{name} is written"), false),
            Err(e) => self.tell(say!("{name} could not be written: {}", unwritten(&e)), true),
        }
    }
}

fn written(file: &Path) -> Option<SystemTime> {
    std::fs::metadata(file).ok()?.modified().ok()
}

fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect()
}

fn says(ui: &mut Ui, at: Area, y: &mut f32, words: &str, color: Color) {
    *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), words, STEP, text(theme::BODY, color)) + GAP;
}

/// Something on the left and its number on the right. The left one goes on where there is room.
fn pair(ui: &mut Ui, mut at: Area, left: &str, right: &str) {
    let used = ui.text(at, Side::Right, right, text(theme::BODY, theme::TEXT));
    at.cut_right(used + GAP);
    ui.text(at, Side::Left, left, text(theme::BODY, theme::TEXT));
}

fn percent(part: f64) -> String {
    if part < 0.01 { "< 1 %".to_owned() } else { format!("{:.0} %", 100.0 * part) }
}

impl Page {
    fn show(&mut self, ui: &mut Ui, area: Area, doc: &Document) -> Option<Pressed> {
        let mut pressed = self.keys(ui);
        let mut rest = area;
        let note = self.work.as_ref().map_or(String::new(), |w| match w.seconds.load(Ordering::Relaxed) {
            0 => "Working…".to_owned(),
            seconds => format!("Runs, {seconds} s"),
        });
        if ui.closable(rest.cut_top(theme::HEAD_ROW), Command::Battery.name(), &note, "close battery life") {
            pressed = Some(Pressed::Close);
        }
        let told = self.told.take();
        if told.is_some() {
            let foot = rest.cut_bottom(theme::BUTTON + 2.0 * GAP).inset(14.0, GAP);
            if ui.side_button("save battery", foot, "Save as a table") {
                pressed = Some(Pressed::Save);
            }
        }
        ui.scrolled("battery life", rest, |ui, at| {
            let inner = at.inset(14.0, 0.0);
            let mut y = at.y + GAP;
            let Some(told) = &told else {
                match &self.trouble {
                    Some(trouble) => says(ui, inner, &mut y, &format!("{}.", capital(trouble.trim_end_matches('.'))), theme::TEXT),
                    None => says(ui, inner, &mut y, "The board runs from its battery with its real program, until it has slept and woken a few times. All that takes a current is counted.", theme::QUIET),
                }
                self.program(ui, inner, &mut y, None, &mut pressed);
                return y - at.y;
            };
            let d = &told.drain;
            if let Some(seconds) = d.lasts() {
                ui.text(Area::new(inner.x, y, inner.w, 32.0), Side::Left, &capital(&format!("about {}", Drain::time(seconds)).replace("about 10 years or more", "10 years or more")), text(theme::LARGE, theme::TEXT).medium());
                y += 32.0 + GAP;
            }
            says(ui, inner, &mut y, &d.sums_up(), theme::TEXT);
            self.battery(ui, inner, &mut y, doc, d, &mut pressed);
            self.program(ui, inner, &mut y, told.ran.first().map(|r| r.1.clone()), &mut pressed);
            if told.ran.is_empty() && d.eaters.iter().any(|e| e.sort == Taker::Processor) {
                says(ui, inner, &mut y, "Without its program the processor counts as if it always worked. With it the battery may last many times as long.", theme::WARNING);
            }
            for (name, what) in &told.others {
                let (inside, clicked) = row(ui, at, &mut y, theme::ROW, ("battery from", name.as_str()));
                ui.text(inside, Side::Left, &format!("Run it from {name} instead, {what}"), text(theme::SMALL, theme::QUIET));
                if clicked {
                    pressed = Some(Pressed::From(name.clone()));
                }
            }
            if !d.helps.is_empty() {
                head(ui, at, &mut y, "What would help most, each for itself", None);
                for help in &d.helps {
                    let to = d.with(help).map_or_else(|| amps(help.amps), Drain::time);
                    let top = y;
                    says(ui, Area { w: inner.w - 90.0, ..inner }, &mut y, &format!("{}.", help.says), theme::TEXT);
                    ui.text(Area::new(inner.x, top, inner.w, STEP), Side::Right, &to, text(theme::BODY, theme::TEXT).medium());
                }
            }
            self.eaters(ui, at, &mut y, d, &mut pressed);
            head(ui, at, &mut y, "The whole board, by what its processor is at", None);
            for s in &d.stages {
                let line = Area::new(inner.x, y, inner.w, theme::ROW);
                pair(ui, line, &format!("{}, {} of the time", capital(s.says()), percent(s.share)), &amps(s.amps));
                y += theme::ROW;
            }
            if d.stages.is_empty() {
                says(ui, inner, &mut y, "No processor runs a program from it.", theme::QUIET);
            }
            self.unknown(ui, at, &mut y, doc, d, &mut pressed);
            y += GAP;
            if let Some((left, volts)) = d.left.filter(|l| l.0 > 0.005) {
                says(ui, inner, &mut y, &format!("Below {} V the first supply gets too low, with about {} still in the battery. That part isn’t counted.", three(volts), percent(left)), theme::QUIET);
            }
            for (part, source) in &d.open {
                says(ui, inner, &mut y, &format!("The figure of {} was written down from memory ({source}). Look into its data sheet.", d.called(&[*part])), theme::QUIET);
            }
            crate::sure::show_named(ui, inner, &mut y, Kind::Asleep);
            crate::sure::show_named(ui, inner, &mut y, Kind::Awake);
            says(ui, inner, &mut y, "With its real program a board came within a quarter of what was measured. A real battery also loses with age and in the cold.", theme::QUIET);
            y - at.y
        });
        self.told = self.told.take().or(told);
        pressed
    }

    fn battery(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, d: &Drain, pressed: &mut Option<Pressed>) {
        let name = d.called(d.battery.part.as_slice());
        let part = doc.board.footprints.iter().find(|f| !d.battery.is_instead && !name.is_empty() && f.reference() == name);
        let written = part.and_then(|f| f.field(BATTERY)).map(ToOwned::to_owned).or_else(|| self.said.clone()).unwrap_or_default();
        self.field(ui, at, y, ("Battery", "LiPo 1200 mAh"), Spot::Battery, &written, pressed);
        let place = if name.is_empty() { String::new() } else { format!(" at {name}") };
        let missing = if d.battery.is_instead && self.said.is_none() {
            ". Nothing on the board looks like a battery. Type which one shall take its place, such as LiPo 1200 mAh, CR2032 or 3xAA"
        } else if d.battery.ah.is_none() { ". Type what is printed on it, such as LiPo 1200 mAh, CR2032 or 3xAA" } else { "" };
        says(ui, at, y, &format!("Taken as {}{place}{missing}.", Battery::says(&d.battery)), theme::QUIET);
    }

    fn program(&mut self, ui: &mut Ui, at: Area, y: &mut f32, runs: Option<PathBuf>, pressed: &mut Option<Pressed>) {
        let mut line = Area::new(at.x, *y, at.w, theme::BUTTON);
        *y += theme::BUTTON + GAP;
        ui.text(line.cut_left(LABEL), Side::Left, "Program", text(theme::BODY, theme::TEXT));
        if ui.side_button("battery program", line.cut_right(84.0), "Choose…") {
            *pressed = Some(Pressed::Program);
        }
        line.cut_right(GAP);
        let name = runs.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        let (words, color) = name.map_or_else(|| ("none yet".to_owned(), theme::QUIET), |n| (n, theme::TEXT));
        ui.text(line, Side::Left, &words, text(theme::BODY, color));
    }

    fn eaters(&mut self, ui: &mut Ui, at: Area, y: &mut f32, d: &Drain, pressed: &mut Option<Pressed>) {
        const HIGH: f32 = 44.0;
        head(ui, at, y, "What empties the battery", Some(d.eaters.len()));
        let shown = if self.is_whole || d.eaters.len() <= FEW + 1 { d.eaters.len() } else { FEW };
        for (i, e) in d.eaters[..shown].iter().enumerate() {
            let name = if e.parts.is_empty() { "Something else".to_owned() } else { d.called(&e.parts) };
            // A chip can be there twice, once for itself and once for what its pins lead away.
            let key = format!("{name} {:?}", e.sort);
            let (inner, clicked) = row(ui, at, y, HIGH, ("eater", key.as_str()));
            let is_open = (self.picked.as_ref() == Some(&key)) != clicked;
            if clicked {
                self.picked = is_open.then(|| key.clone());
                if is_open && let Some(part) = e.parts.first() {
                    *pressed = Some(Pressed::Part(d.called(&[*part])));
                }
            }
            let mut lines = inner.inset(0.0, 3.0);
            let mut top = lines.cut_top(STEP);
            ui.icon(top.cut_left(16.0), if is_open { Icon::Below } else { Icon::After }, 14.0, theme::QUIET);
            lines.cut_left(16.0);
            let share = e.mean / d.mean.max(1e-15);
            let used = ui.text(top, Side::Right, &percent(share), text(theme::BODY, theme::TEXT));
            top.cut_right(used + GAP);
            let used = ui.text(top, Side::Left, &name, text(theme::BODY, theme::TEXT).medium());
            top.cut_left(used + GAP);
            if let [one] = e.parts[..] {
                let whole = d.named(&[one]);
                let value = whole.split_once(" (").map_or("", |v| v.1.trim_end_matches(')'));
                ui.text(top, Side::Left, value, text(theme::SMALL, theme::QUIET));
            }
            let mut words = lines.cut_top(STEP);
            let used = ui.text(words, Side::Right, &amps(e.mean), text(theme::SMALL, theme::QUIET));
            words.cut_right(used + GAP);
            ui.text(words, Side::Left, &capital(&e.says), text(theme::SMALL, theme::QUIET));
            // So one sees at a glance what is far ahead of the others.
            let full = Area::new(at.x + 30.0, *y - 3.0, at.w - 44.0, 2.0);
            ui.fill(full, 1.0, theme::PRESSED);
            ui.fill(Area { w: full.w * share.clamp(0.0, 1.0) as f32, ..full }, 1.0, if i == 0 { theme::WARNING } else { theme::QUIET });
            if is_open {
                let inner = Area { x: at.x + 30.0, w: at.w - 44.0, ..at };
                *y += 4.0;
                says(ui, inner, y, &format!("{}.", capital(&e.says)), theme::TEXT);
                for (words, own, seconds) in [("While the board is awake", e.amps[0], d.seconds[0]), ("While it sleeps", e.amps[1], d.seconds[1])] {
                    if seconds > 0.0 {
                        pair(ui, Area::new(inner.x, *y, inner.w, theme::ROW), words, &amps(own));
                        *y += theme::ROW;
                    }
                }
                *y += GAP;
            }
        }
        if shown < d.eaters.len() {
            let (inner, clicked) = row(ui, at, y, theme::ROW, "more eaters");
            ui.text(inner, Side::Left, &format!("{} more", d.eaters.len() - shown), text(theme::SMALL, theme::QUIET));
            self.is_whole |= clicked;
        }
    }

    /// The parts whose current nobody knows, and where one types it.
    fn unknown(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, d: &Drain, pressed: &mut Option<Pressed>) {
        if d.unknown.is_empty() {
            return;
        }
        head(ui, at, y, "Not known", Some(d.unknown.len()));
        let inner = at.inset(14.0, 0.0);
        for (part, why) in &d.unknown {
            let name = d.called(&[*part]);
            // Where to write it is right below.
            let (why, is_load) = why.split_once(". Its field Load").map_or((why.as_str(), false), |w| (w.0, true));
            says(ui, inner, y, &format!("{}: {why}.", d.named(&[*part])), theme::TEXT);
            if is_load {
                let written = doc.board.footprints.iter().find(|f| f.reference() == name).and_then(|f| f.field(LOAD)).unwrap_or_default();
                self.field(ui, inner, y, ("It takes", "5 uA"), Spot::Load(name), &written.to_owned(), pressed);
                *y += 4.0;
            }
        }
    }

    /// A line with a name and something that can be typed over. An example stands in it while it is empty.
    #[allow(clippy::too_many_arguments)]
    fn field(&mut self, ui: &mut Ui, at: Area, y: &mut f32, (label, example): (&str, &str), spot: Spot, value: &str, pressed: &mut Option<Pressed>) {
        let mut line = Area::new(at.x, *y, at.w, theme::BUTTON);
        *y += theme::BUTTON + 4.0;
        ui.text(line.cut_left(LABEL), Side::Left, label, text(theme::BODY, theme::TEXT));
        let name = match &spot {
            Spot::Battery => "battery",
            Spot::Load(part) => part.as_str(),
        }
        .to_owned();
        let r = ui.sense(id(("battery field", name.as_str())), line);
        let is_now = self.typing.as_ref().is_some_and(|t| t.0 == spot);
        let wrong = self.wrong.as_ref().filter(|w| w.0 == spot).map(|w| w.1.clone());
        let edge = match (is_now, &wrong) {
            (_, Some(_)) => theme::WARNING,
            (true, _) => ui.light,
            _ => theme::CONTROL,
        };
        ui.frame(line, theme::SMALL_RADIUS, theme::FIELD, edge);
        let inner = line.inset(8.0, 0.0);
        let faint = text(theme::BODY, theme::FAINT);
        let example_words = format!("such as {example}");
        let shown = wrong.as_deref().unwrap_or(value).to_owned();
        if let Some((_, line)) = self.typing.as_mut().filter(|_| is_now) {
            if line.text().is_empty() {
                ui.text(inner, Side::Left, &example_words, faint);
            }
            ui.typed(id(("battery typed", name.as_str())), inner, line, 20.0, text(theme::BODY, theme::TEXT));
            // A click elsewhere is an answer, too.
            if ui.input.pressed.is_some() && !r.hovered {
                *pressed = self.settle(false).or(pressed.take());
            }
        } else {
            match shown.is_empty() {
                true => ui.text(inner, Side::Left, &example_words, faint),
                false => ui.text(inner, Side::Left, &shown, text(theme::BODY, theme::TEXT)),
            };
            if r.clicked {
                *pressed = self.settle(false).or(pressed.take());
                self.typing = Some((spot, Line::new(shown)));
            }
        }
        if wrong.is_some() {
            says(ui, Area { x: line.x, w: line.w, ..at }, y, &format!("This can’t be read. Write it like {example}."), theme::WARNING);
        }
    }
}

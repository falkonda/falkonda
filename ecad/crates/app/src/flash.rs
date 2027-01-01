//! "Flash firmware": the program that runs on the simulated board goes onto the real one. Nothing is written without a
//! click on a button that names the file and the chip, and what was on the chip is kept before. Beside it the serial
//! port, the pins and the variables of the chip while it runs. The engine is `ecad-flash`, as for `ecad flash`.

use crate::app::{App, Command, Request};
use crate::document::Target;
use crate::icons::Icon;
use crate::input::Key;
use crate::line::Line;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_bench::{Lack, Mounted, Program, Python, all_pins, mounted, programs_near};
use ecad_board::Board;
use ecad_debug::{Variable, variables};
use ecad_fab::Stamp;
use ecad_flash::stand::{self, Shared};
use ecad_flash::{How, Load, Monitor, Scan, State, Step, Talk, Trouble, Use, Watch, Way, job, kept, talks};
use ecad_intent::Intent;
use ecad_mcu::Chip;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_say::{Said, Say, say};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, SystemTime};

const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
/// Of the names in front of the fields.
const LABEL: f32 = 72.0;
/// Lines of the serial port that are seen, and rows of each list as long as nobody asks for more.
const LINES: usize = 10;
const FEW: usize = 10;
const SPEEDS: [(&str, u32); 4] = [("9600", 9600), ("57600", 57_600), ("115200", 115_200), ("921600", 921_600)];
/// Between two looks into the chip.
const EACH: Duration = Duration::from_millis(150);

/// What came of something that was done with the chip.
struct Ended {
    says: Said,
    is_good: bool,
    /// It opens if everything on it is erased.
    is_locked: bool,
    python: Option<&'static Python>,
    /// The file with what was on it.
    kept: Option<PathBuf>,
    /// A program begins on it now.
    runs: bool,
    /// Where its program can be heard.
    talk: Option<Talk>,
}

impl Ended {
    fn good(says: Said) -> Ended {
        Ended { says, is_good: true, is_locked: false, python: None, kept: None, runs: false, talk: None }
    }

    fn bad(says: impl Into<Said>) -> Ended {
        Ended { is_good: false, ..Ended::good(says.into()) }
    }

    fn from(trouble: &Trouble) -> Ended {
        Ended { is_locked: matches!(trouble, Trouble::Locked { opens: true, .. }), ..Ended::bad(trouble.to_string()) }
    }
}

/// Something that is done with the chip. It goes on to its end also when nobody looks any more: half a program helps nobody.
struct Work {
    answer: Receiver<Ended>,
    at: Arc<Mutex<(Option<Step>, f32)>>,
    is_unwanted: Arc<AtomicBool>,
}

/// A file, and when it was written last.
type Written = (PathBuf, Option<SystemTime>);

/// What is on the board, worked out in the background.
type Chips = (Vec<Mounted>, Vec<PathBuf>);

#[derive(Default)]
pub struct Page {
    pub open: bool,
    board: Weak<Board>,
    looks: Option<Receiver<Chips>>,
    all: Vec<Mounted>,
    near: Vec<PathBuf>,
    /// The name of the processor, and the program that was chosen for it by hand.
    picked: Option<String>,
    chosen: Vec<(String, PathBuf)>,
    /// What is plugged in, looked for this chip.
    scan: Option<(String, bool, Scan)>,
    way: Option<String>,
    /// The board that isn't there, and the chip it is for.
    practice: Option<(String, Shared)>,
    keeps_nothing: bool,
    work: Option<Work>,
    ended: Option<Ended>,
    monitor: Option<Monitor>,
    baud: Option<u32>,
    talk: Option<Talk>,
    watch: Option<Watch>,
    /// The variables of this file, as it was written then.
    named: Option<(Written, Vec<Variable>)>,
    reads: Option<(Written, Receiver<Vec<Variable>>)>,
    is_whole: [bool; 2],
    typing: Option<Line>,
    project: PathBuf,
}

enum Pressed {
    Close,
    Chip(String),
    Program,
    Practice(bool),
    Write,
    Back(PathBuf),
    Unlock,
    Python(&'static Python),
    Listen(bool),
    Baud(u32),
    Talk(Talk),
    Look(bool),
    Part(u32),
}

impl Page {
    fn chip(&self) -> Option<&Mounted> {
        let by_name = |n: &String| self.all.iter().find(|m| m.name == *n);
        self.picked.as_ref().and_then(by_name).or(self.all.first())
    }

    /// The file that the button names: the one chosen by hand, or else the newest near the board.
    fn program(&self) -> Option<PathBuf> {
        let name = &self.chip()?.name;
        let own = self.chosen.iter().find(|c| c.0 == *name).map(|c| c.1.clone());
        own.or_else(|| self.near.first().filter(|_| self.all.len() == 1).cloned())
    }

    fn ways(&self) -> Option<Vec<Way>> {
        self.scan.as_ref()?.2.found()
    }

    fn way(&self) -> Option<Way> {
        let all = self.ways()?;
        let own = all.iter().find(|w| Some(&w.key) == self.way.as_ref());
        own.or(all.first()).cloned()
    }

    fn folder(&self) -> PathBuf {
        self.project.parent().unwrap_or(Path::new("")).to_owned()
    }

    fn is_practice(&self) -> bool {
        self.practice.is_some()
    }

    pub fn is_busy(&self) -> bool {
        self.work.is_some() || self.looks.is_some() || self.open && self.scan.as_ref().is_some_and(|s| s.2.found().is_none())
    }

    pub fn is_typing(&self) -> bool {
        self.open && self.typing.is_some()
    }

    /// What was told last, for tests.
    pub fn says(&self) -> Option<&str> {
        self.ended.as_ref().map(|e| e.says.english())
    }

    /// What the program said at its serial port so far.
    pub fn heard(&self) -> String {
        self.monitor.as_ref().map(|m| m.heard().text.clone()).unwrap_or_default()
    }

    /// The pins that are seen in the chip.
    pub fn pins(&self) -> Vec<State> {
        self.watch.as_ref().map(|w| w.seen().pins.clone()).unwrap_or_default()
    }

    /// The variables of the program and what is in them now.
    pub fn values(&self) -> Vec<(String, String)> {
        let (Some(watch), Some((_, all))) = (&self.watch, &self.named) else { return Vec::new() };
        let seen = watch.seen();
        let value = |(k, v): (usize, &Variable)| Some((v.name.clone(), v.kind.show(seen.bytes.get(k)?.as_ref()?)));
        all.iter().enumerate().filter_map(value).collect()
    }

    /// The same text field as in the running board.
    fn keys(&mut self, ui: &mut Ui) {
        if ui.blocked {
            return;
        }
        let Some(line) = &mut self.typing else { return };
        let typed = std::mem::take(&mut ui.input.text);
        if !typed.is_empty() {
            line.insert(&typed);
        }
        for key in std::mem::take(&mut ui.input.keys) {
            match key {
                Key::Escape => return self.typing = None,
                Key::Letter(k @ ('c' | 'd')) if ui.input.mods.command => {
                    if let Some(m) = &self.monitor {
                        m.say(vec![if k == 'c' { 3 } else { 4 }]);
                    }
                }
                Key::Enter => {
                    if let Some(m) = &self.monitor {
                        m.say(format!("{}\r\n", line.text()).into_bytes());
                    }
                    *line = Line::new(String::new());
                }
                key => drop(line.key(key, ui.input.mods)),
            }
        }
    }
}

impl App {
    pub(crate) fn flash_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.flash.open = !self.flash.open;
        if self.flash.open {
            self.close_beside(Command::Flash);
        } else {
            // The ports are free for others.
            let old = (self.flash.monitor.take(), self.flash.watch.take(), self.flash.scan.take());
            std::thread::spawn(move || drop(old));
        }
        self.flash.typing = None;
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_flash(&self) -> bool {
        self.flash.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    /// Lets go of another board. What is being written goes on.
    fn forget_flash(&mut self) {
        let project = self.doc.as_ref().map(|d| d.path.with_extension("")).unwrap_or_default();
        if self.flash.project == project {
            return;
        }
        let old = std::mem::take(&mut self.flash);
        self.flash = Page { open: old.open, project, ..Page::default() };
        std::thread::spawn(move || drop(old));
    }

    /// Takes a program that was chosen for the processor that is shown.
    pub(crate) fn take_flash(&mut self, path: PathBuf) {
        let Some(name) = self.flash.chip().map(|m| m.name.clone()) else { return };
        self.flash.chosen.retain(|c| c.0 != name);
        self.flash.chosen.push((name, path));
        self.flash.ended = None;
    }

    /// Opens the page for a processor of the running board, with the program that it runs there.
    pub(crate) fn flash_from_live(&mut self, part: String, path: Option<PathBuf>) {
        self.flash.picked = Some(part.clone());
        if let Some(path) = path {
            self.flash.chosen.retain(|c| c.0 != part);
            self.flash.chosen.push((part, path));
        }
        if !self.flash.open {
            self.run(Command::Flash);
        }
    }

    pub(crate) fn look_at_flash(&mut self) {
        self.forget_flash();
        // What was begun ends, whether somebody looks or not.
        if let Some(work) = &self.flash.work {
            match work.answer.try_recv() {
                Err(TryRecvError::Empty) => {}
                answer => {
                    self.flash.work = None;
                    let ended = answer.unwrap_or_else(|_| Ended::bad(say!("It stopped because of a fault in this program. Write once more.")));
                    self.after_flash(ended);
                }
            }
        }
        if !self.shows_flash() {
            return;
        }
        let Some(board) = self.doc.as_ref().map(|d| d.board.clone()) else { return };
        if !std::ptr::eq(self.flash.board.as_ptr(), Arc::as_ptr(&board)) {
            self.flash.board = Arc::downgrade(&board);
            let (design, folder, wake) = (self.drawing(), self.flash.folder(), self.wake.clone());
            let (send, answer) = channel();
            self.flash.looks = Some(answer);
            self.compute.pool.spawn(move || {
                let own = Board::clone(&board);
                drop(board);
                let pins = all_pins(&own, design.as_ref());
                let roles = Roles::with_pins(&own, &Drawn::default(), &pins);
                let intent = Intent::of(&own, &roles, &Rules::load(&own, &NoShapes));
                let all = mounted(&own, &roles, &intent);
                // Only those that run on it.
                let fits = |p: &PathBuf| match &all[..] {
                    [one] => match Program::open(p, one.chip.name()) {
                        Ok(program) => Load::new(&program.firmware, p, &one.chip).is_ok(),
                        Err(lack) => matches!(lack, Lack::Python(_)),
                    },
                    _ => false,
                };
                let near = programs_near(&folder).into_iter().find(fits).into_iter().collect();
                if send.send((all, near)).is_ok() {
                    wake();
                }
            });
        }
        if let Some(Ok((all, near))) = self.flash.looks.as_ref().map(Receiver::try_recv) {
            (self.flash.looks, self.flash.all, self.flash.near) = (None, all, near);
            // What was chosen for the running board counts here, too.
            for (part, path) in self.live.programs() {
                let name = part.clone().or_else(|| self.flash.all.first().map(|m| m.name.clone()));
                if let Some(name) = name.filter(|n| !self.flash.chosen.iter().any(|c| c.0 == *n)) {
                    self.flash.chosen.push((name, path.clone()));
                }
            }
        }
        let wake = self.wake.clone();
        let of = &mut self.flash;
        let Some(own) = of.chip().cloned() else { return };
        if of.practice.as_ref().is_some_and(|p| p.0 != own.name) {
            (of.practice, of.monitor, of.watch) = (None, None, None);
        }
        let key = (own.name.clone(), of.is_practice());
        if of.scan.as_ref().is_none_or(|s| (&s.0, s.1) != (&key.0, key.1)) {
            let scan = Scan::open(&own.chip, of.practice.as_ref().map(|p| p.1.clone()), wake.clone());
            of.scan = Some((key.0, key.1, scan));
        }
        // The names of its variables, and where they are read.
        let when = |p: PathBuf| (p.clone(), std::fs::metadata(&p).and_then(|m| m.modified()).ok());
        let program = of.program().map(when);
        if let Some(Ok(all)) = of.reads.as_ref().map(|r| r.1.try_recv()) {
            of.named = of.reads.take().map(|r| (r.0, all));
        }
        if of.named.as_ref().map(|n| &n.0) != program.as_ref() && of.reads.as_ref().map(|r| &r.0) != program.as_ref() {
            of.named = None;
            of.reads = program.map(|p| {
                let (send, answer) = channel();
                let (path, wake) = (p.0.clone(), wake.clone());
                self.compute.pool.spawn(move || {
                    let fits = |v: &Variable| v.is_own && v.kind.size() <= 256;
                    if send.send(variables(&path).into_iter().filter(fits).take(200).collect()).is_ok() {
                        wake();
                    }
                });
                (p, answer)
            });
        }
        if let (Some(watch), Some((_, all))) = (&of.watch, &of.named) {
            watch.ask(all.iter().map(|v| (v.at, v.kind.size())).collect());
        }
    }

    fn after_flash(&mut self, ended: Ended) {
        let wake = self.wake.clone();
        let of = &mut self.flash;
        if ended.runs && of.open {
            if let Some(talk) = ended.talk.clone().or_else(|| of.talk.clone()) {
                of.monitor = Some(Monitor::open(talk, of.baud.unwrap_or(115_200), wake.clone()));
            }
            if let (Some(way), Some(own)) = (of.way(), of.chip().cloned())
                && way.can_look(&own.chip)
            {
                of.watch = Some(Watch::open(&way, &own.chip, EACH, wake));
            }
        }
        of.ended = Some(ended);
    }

    /// Does something with the chip in the background. Whoever listens there gets out of the way first.
    fn do_flash(&mut self, job: impl FnOnce(&mut dyn FnMut(Step, f32) -> bool) -> Ended + Send + 'static) {
        let others = (self.flash.monitor.take(), self.flash.watch.take());
        let (send, answer) = channel();
        let (at, is_unwanted) = <(Arc<Mutex<(Option<Step>, f32)>>, Arc<AtomicBool>)>::default();
        let (shared, over, wake) = (at.clone(), is_unwanted.clone(), self.wake.clone());
        (self.flash.ended, self.flash.typing) = (None, None);
        self.flash.work = Some(Work { answer, at, is_unwanted });
        std::thread::spawn(move || {
            drop(others);
            let mut tell = |step: Step, part: f32| {
                let mut now = shared.lock().unwrap_or_else(PoisonError::into_inner);
                let is_new = now.0 != Some(step) || (part - now.1).abs() > 0.01;
                *now = (Some(step), part);
                drop(now);
                if is_new {
                    wake();
                }
                !over.load(Ordering::Relaxed)
            };
            let ended = job(&mut tell);
            let _ = send.send(ended);
            wake();
        });
    }

    fn write_flash(&mut self) {
        let of = &self.flash;
        let (Some(own), Some(path), Some(way)) = (of.chip().cloned(), of.program(), of.way()) else { return };
        let is_kept = !of.keeps_nothing && way.can_read();
        let keep = is_kept.then(|| job::place(&of.folder(), &own.name, &own.chip, &Stamp::now().time));
        let chosen = of.talk.clone();
        self.do_flash(move |tell| {
            let program = match Program::open(&path, own.chip.name()) {
                Ok(program) => program,
                Err(Lack::Python(python)) => {
                    let says = say!("This program is written in Python, and that needs MicroPython. Load it, then write again.");
                    return Ended { python: Some(python), ..Ended::bad(says) };
                }
                Err(Lack::Other(why)) => return Ended::bad(why),
            };
            let load = match Load::new(&program.firmware, &path, &own.chip) {
                Ok(load) => load,
                Err(e) => return Ended::from(&e),
            };
            let told = match job::write(&way, &load, keep.as_deref(), tell) {
                Ok(told) => told,
                Err(e) => return Ended::from(&e),
            };
            let file = Said::name(load.name());
            let name = Said::name(own.name.clone());
            let bytes = told.bytes;
            let was_empty = is_kept && told.kept.is_none();
            let good = Ended {
                kept: told.kept,
                runs: true,
                ..Ended::good(match was_empty {
                    true => say!("{file} is on {name}, {bytes} bytes. It was read back and compared, and it runs. The chip was empty before."),
                    false => say!("{file} is on {name}, {bytes} bytes. It was read back and compared, and it runs."),
                })
            };
            if program.scripts.is_empty() {
                // Only a port that is the way itself, or that somebody chose, is surely that of this board.
                let talk = if chosen.is_some() || way.port().is_some() || way.is_stand_in() { job::talk_after(&way, chosen.as_ref()) } else { None };
                return Ended { talk, ..good };
            }
            let Some(talk) = job::talk_after(&way, chosen.as_ref()) else {
                let says = say!("MicroPython is on {name}. For your files choose its serial port below, then write again.");
                return Ended { is_good: false, says, ..good };
            };
            match job::teach(&talk, &program.scripts, tell) {
                Ok(()) => Ended { talk: Some(talk), ..good },
                Err(e) => Ended { talk: Some(talk), is_good: false, says: e.to_string().into(), ..good },
            }
        });
    }

    fn back_to_old(&mut self, path: PathBuf) {
        let of = &self.flash;
        let (Some(own), Some(way)) = (of.chip().cloned(), of.way()) else { return };
        let talk = of.talk.clone().or_else(|| way.port());
        self.do_flash(move |tell| {
            let done = kept(&path, &own.chip).and_then(|load| job::write(&way, &load, None, tell));
            match done {
                Ok(_) => {
                    let name = Said::name(own.name.clone());
                    Ended { runs: true, talk, ..Ended::good(say!("What was on {name} before is on it again, and it runs.")) }
                }
                Err(e) => Ended::from(&e),
            }
        });
    }

    pub(crate) fn show_flash(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_flash() {
            return;
        }
        self.dock(area);
        let mut own = std::mem::take(&mut self.flash);
        let board = self.doc.as_ref().map(|d| d.board.clone());
        let pressed = board.and_then(|b| own.show(&mut self.ui, area, &b, self.now));
        self.flash = own;
        let wake = self.wake.clone();
        let of = &mut self.flash;
        match pressed {
            None => {}
            Some(Pressed::Close) => self.flash_or_not(),
            Some(Pressed::Program) => {
                let folder = of.program().and_then(|p| p.parent().map(ToOwned::to_owned)).unwrap_or_else(|| of.folder());
                self.requests.push(Request::ChooseProgram(Some(folder)));
            }
            Some(Pressed::Chip(name)) => {
                (of.picked, of.ended, of.way) = (Some(name), None, None);
                (of.monitor, of.watch) = (None, None);
            }
            Some(Pressed::Practice(is_on)) => {
                (of.monitor, of.watch, of.ended, of.way, of.talk) = (None, None, None, None, None);
                of.practice = None;
                if let Some(own) = of.chip().filter(|_| is_on) {
                    match stand::Board::new(own.chip, None, own.quartz) {
                        Ok(board) => of.practice = Some((own.name.clone(), Arc::new(Mutex::new(board)))),
                        Err(why) => of.ended = Some(Ended::bad(why)),
                    }
                }
            }
            Some(Pressed::Write) => self.write_flash(),
            Some(Pressed::Back(path)) => self.back_to_old(path),
            Some(Pressed::Unlock) => {
                let (Some(own), Some(way)) = (of.chip().cloned(), of.way()) else { return };
                self.do_flash(move |tell| match job::unlock(&way, &own.chip, tell) {
                    Ok(_) => Ended::good(say!("It is open and empty now. Write your program.")),
                    Err(e) => Ended::from(&e),
                });
            }
            Some(Pressed::Python(python)) => self.do_flash(move |_| match python.fetch() {
                Ok(_) => Ended::good(say!("MicroPython is loaded. Now write your program.")),
                Err(e) => Ended::bad(e.to_string()),
            }),
            Some(Pressed::Baud(baud)) => {
                of.baud = Some(baud);
                if let Some(old) = of.monitor.take() {
                    let talk = old.talk.clone();
                    drop(old);
                    of.monitor = Some(Monitor::open(talk, baud, wake));
                }
            }
            Some(Pressed::Talk(talk)) => {
                of.monitor = None;
                of.monitor = Some(Monitor::open(talk.clone(), of.baud.unwrap_or(115_200), wake));
                of.talk = Some(talk);
            }
            Some(Pressed::Listen(is_on)) => {
                (of.monitor, of.typing) = (None, None);
                let talk = of.talk.clone().or_else(|| of.way()?.port());
                if let Some(talk) = talk.filter(|_| is_on) {
                    of.monitor = Some(Monitor::open(talk, of.baud.unwrap_or(115_200), wake));
                }
            }
            Some(Pressed::Look(is_on)) => {
                of.watch = None;
                if let (true, Some(way), Some(own)) = (is_on, of.way(), of.chip()) {
                    of.watch = Some(Watch::open(&way, &own.chip, EACH, wake));
                }
            }
            Some(Pressed::Part(part)) => self.go_to_warm(Target::Part(part)),
        }
    }
}

fn says(ui: &mut Ui, at: Area, y: &mut f32, words: impl Say, color: Color) {
    *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), words, STEP, text(theme::BODY, color)) + GAP;
}

fn head(ui: &mut Ui, at: Area, y: &mut f32, words: impl Say) {
    *y += GAP;
    let row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
    *y += theme::ROW;
    ui.text(row, Side::Left, words, text(theme::SMALL, theme::QUIET).medium());
}

/// A row that can be chosen, with its state at the right.
fn choice(ui: &mut Ui, at: Area, y: &mut f32, name: &str, left: impl Say, right: impl Say, is_on: bool) -> bool {
    let row = Area::new(at.x, *y, at.w, theme::ROW);
    *y += theme::ROW;
    let r = ui.sense(id(("flash choice", name)), row);
    if is_on || r.hovered {
        ui.fill(row, 0.0, if is_on { theme::PRESSED } else { theme::HOVER });
    }
    let mut inner = row.inset(14.0, 0.0);
    let used = ui.text(inner, Side::Right, right, text(theme::SMALL, theme::QUIET));
    inner.cut_right(used + GAP);
    ui.text(inner, Side::Left, left, text(theme::BODY, if is_on { theme::TEXT } else { theme::QUIET }));
    r.clicked
}

/// What one does before something can be plugged in.
fn needs_first(chip: &Chip) -> Said {
    match chip {
        Chip::Avr(_) => say!("Plug in the board by USB, or an adapter from USB to serial, or an Arduino as programmer."),
        Chip::Stm32(c) if c.is_big() => say!("Plug in a probe such as an ST-Link, J-Link or CMSIS-DAP, or the USB plug of the board while BOOT0 is high."),
        Chip::Stm32(_) => say!("Plug in a probe such as an ST-Link, J-Link or CMSIS-DAP, or an adapter from USB to serial."),
        Chip::Nrf(_) => say!("Plug in a probe such as a J-Link or CMSIS-DAP."),
        Chip::Esp(_) => say!("Plug in the board by USB, or an adapter from USB to serial."),
        Chip::Pico => say!("Plug in the board by USB. If nothing shows, hold BOOTSEL while you do so. A probe works, too."),
    }
}

impl Page {
    fn show(&mut self, ui: &mut Ui, area: Area, board: &Board, now: f64) -> Option<Pressed> {
        self.keys(ui);
        let mut pressed = None;
        let mut rest = area;
        let note = if self.is_practice() { say!("Practice, no real board") } else { Said::default() };
        if ui.closable(rest.cut_top(theme::HEAD_ROW), Command::Flash.name(), &note, "close flash") {
            pressed = Some(Pressed::Close);
        }
        ui.scrolled("flash", rest, |ui, at| {
            let inner = at.inset(14.0, 0.0);
            let mut y = at.y + GAP;
            let Some(own) = self.chip().cloned() else {
                let words = match self.looks {
                    Some(_) => say!("Looking for the processor…"),
                    None => say!("There is no processor on this board that the app can write a program to. It knows ATmega328P, STM32F1 and F4, nRF52, RP2040 and ESP32."),
                };
                says(ui, inner, &mut y, &words, theme::QUIET);
                return y - at.y;
            };
            if self.all.len() > 1 {
                for m in &self.all {
                    if choice(ui, at, &mut y, &m.name, Said::name(m.name.clone()), m.chip.name(), m.name == own.name) {
                        pressed = Some(Pressed::Chip(m.name.clone()));
                    }
                }
                y += GAP;
            }
            self.to_write(ui, at, &mut y, board, &own, now, &mut pressed);
            self.talks(ui, at, &mut y, &mut pressed);
            self.inside(ui, at, &mut y, board, &own, &mut pressed);
            y += GAP;
            let words = say!("So far this was only tried with simulated chips, never on a real board. Tell us how it went.");
            says(ui, inner, &mut y, &words, theme::QUIET);
            y - at.y
        });
        pressed
    }

    #[allow(clippy::too_many_arguments)]
    fn to_write(&mut self, ui: &mut Ui, at: Area, y: &mut f32, board: &Board, own: &Mounted, now: f64, pressed: &mut Option<Pressed>) {
        let inner = at.inset(14.0, 0.0);
        let program = self.program();
        let mut line = Area::new(inner.x, *y, inner.w, theme::BUTTON);
        *y += theme::BUTTON + GAP;
        ui.text(line.cut_left(LABEL), Side::Left, say!("Program"), text(theme::BODY, theme::TEXT));
        if ui.side_button("flash program", line.cut_right(84.0), say!("Choose…")) {
            *pressed = Some(Pressed::Program);
        }
        line.cut_right(GAP);
        let file = program.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        match &file {
            Some(name) => ui.text(line, Side::Left, &Said::name(name.clone()), text(theme::BODY, theme::TEXT)),
            None => ui.text(line, Side::Left, say!("none yet"), text(theme::BODY, theme::QUIET)),
        };

        head(ui, at, y, say!("The way to the chip"));
        let all = self.ways();
        let now_way = self.way();
        for w in all.iter().flatten() {
            let is_on = now_way.as_ref().is_some_and(|n| n.key == w.key);
            let name = if w.is_stand_in() { say!("Simulated chip") } else { Said::name(w.name.clone()) };
            if choice(ui, at, y, &w.key, &name, Said::from(w.says()), is_on) && self.work.is_none() {
                self.way = Some(w.key.clone());
                (self.monitor, self.watch, self.ended) = (None, None, None);
            }
        }
        *y += 4.0;
        match &now_way {
            None if all.is_none() => says(ui, inner, y, say!("Looking what is plugged in…"), theme::QUIET),
            None => {
                says(ui, inner, y, say!("Nothing is plugged in yet that leads to this chip."), theme::TEXT);
                says(ui, inner, y, &needs_first(&own.chip), theme::QUIET);
            }
            Some(way) => says(ui, inner, y, Said::from(way.needs(&own.chip)), theme::QUIET),
        }
        self.leads(ui, at, y, board, own, now_way.as_ref(), pressed);
        if self.is_practice() {
            says(ui, inner, y, say!("The simulated chip stands alone, without the parts around it."), theme::QUIET);
        }
        if self.work.is_none() && (self.is_practice() || now_way.is_none()) {
            let row = Area::new(inner.x, *y, inner.w, theme::BUTTON);
            *y += theme::BUTTON + GAP;
            let words = if self.is_practice() { say!("End the practice") } else { say!("Practise with a simulated chip") };
            if ui.side_button("flash practice", row, &words) {
                *pressed = Some(Pressed::Practice(!self.is_practice()));
            }
        }

        if let Some(work) = &self.work {
            let (step, part) = *work.at.lock().unwrap_or_else(PoisonError::into_inner);
            *y += GAP;
            let words = step.map_or(say!("Getting ready"), |s| Said::from(s.says()));
            ui.text(Area::new(inner.x, *y, inner.w, STEP), Side::Left, &words, text(theme::BODY, theme::TEXT));
            *y += STEP + 4.0;
            let line = Area::new(inner.x, *y, inner.w, 2.0);
            // Where it isn't known how long it takes, the line only moves.
            match step {
                Some(Step::Read | Step::Erase | Step::Write | Step::Check | Step::Files) if part > 0.0 => ui.done_line(line, part),
                _ => {
                    ui.moving_line(line, now);
                    ui.moving = true;
                }
            }
            *y += 2.0 + GAP;
            let row = Area::new(inner.x, *y, inner.w, theme::BUTTON);
            *y += theme::BUTTON + GAP;
            let is_late = matches!(step, Some(Step::Erase | Step::Write | Step::Check | Step::Start));
            let is_stopping = work.is_unwanted.load(Ordering::Relaxed);
            let words = match (is_stopping, is_late) {
                (true, _) => say!("Stopping…"),
                (_, true) => say!("Stop, with half a program on it"),
                _ => say!("Stop"),
            };
            if ui.side_button("flash stop", row, &words) {
                work.is_unwanted.store(true, Ordering::Relaxed);
            }
            return;
        }
        let Some(way) = now_way else { return };
        let keep = Area::new(inner.x, *y, inner.w, theme::BUTTON);
        *y += theme::BUTTON + 4.0;
        if way.can_read() {
            if ui.check("flash keep", keep, say!("Keep what is on the chip in a file first"), !self.keeps_nothing) {
                self.keeps_nothing = !self.keeps_nothing;
            }
        } else {
            ui.text(keep, Side::Left, say!("What is on the chip can't be read this way"), text(theme::BODY, theme::QUIET));
        }
        let row = Area::new(inner.x, *y, inner.w, theme::BUTTON + 4.0);
        *y += theme::BUTTON + 4.0 + GAP;
        match &file {
            Some(file) => {
                let (file, name, chip) = (Said::name(file.clone()), Said::name(own.name.clone()), Said::name(own.chip.name()));
                if ui.main_button(&say!("Write {file} to {name} ({chip})"), row) {
                    *pressed = Some(Pressed::Write);
                }
            }
            None => {
                if ui.side_button("flash choose", row, say!("Choose a program first")) {
                    *pressed = Some(Pressed::Program);
                }
            }
        }
        let Some(ended) = &self.ended else {
            return self.old_ones(ui, inner, y, own, None, pressed);
        };
        says(ui, inner, y, &ended.says, if ended.is_good { theme::TEXT } else { theme::WARNING });
        if ended.is_locked {
            let row = Area::new(inner.x, *y, inner.w, theme::BUTTON);
            *y += theme::BUTTON + GAP;
            let name = Said::name(own.name.clone());
            if ui.side_button("flash unlock", row, &say!("Erase everything on {name} and open it")) {
                *pressed = Some(Pressed::Unlock);
            }
        }
        if let Some(python) = ended.python {
            let row = Area::new(inner.x, *y, inner.w, theme::BUTTON);
            *y += theme::BUTTON + GAP;
            let megabytes = python.size as f64 / 1e6;
            if ui.side_button("flash python", row, &say!("Load MicroPython {}, {megabytes:.0} MB", python.version)) {
                *pressed = Some(Pressed::Python(python));
            }
        }
        let kept = ended.kept.clone();
        self.old_ones(ui, inner, y, own, kept, pressed);
    }

    /// What was on the chip before, and the way back.
    fn old_ones(&self, ui: &mut Ui, inner: Area, y: &mut f32, own: &Mounted, kept: Option<PathBuf>, pressed: &mut Option<Pressed>) {
        let was_it = kept.is_some();
        let Some(path) = kept.or_else(|| job::kept_for(&self.folder(), &own.name).into_iter().next()) else { return };
        let name = Said::name(path.file_name().unwrap_or_default().to_string_lossy().into_owned());
        let folder = Said::name(job::FOLDER);
        let words = match was_it {
            true => say!("What was on it before is kept as {name} in the folder {folder} beside the board."),
            false => say!("An earlier program is kept as {name} in the folder {folder} beside the board."),
        };
        says(ui, inner, y, &words, theme::QUIET);
        let row = Area::new(inner.x, *y, inner.w, theme::BUTTON);
        *y += theme::BUTTON + GAP;
        if ui.side_button("flash back", row, say!("Put the old program back")) {
            *pressed = Some(Pressed::Back(path));
        }
    }

    /// Where each wire goes on this board.
    #[allow(clippy::too_many_arguments)]
    fn leads(&self, ui: &mut Ui, at: Area, y: &mut f32, board: &Board, own: &Mounted, way: Option<&Way>, pressed: &mut Option<Pressed>) {
        use ecad_bench::Cable;
        let of = match way.map(|w| w.how) {
            Some(How::Swd) => Cable::Swd,
            Some(How::Jtag) => Cable::Jtag,
            Some(How::Programmer) => Cable::Programmer,
            Some(How::Serial) => Cable::Serial,
            // The way that most take.
            None if matches!(own.chip, Chip::Stm32(_) | Chip::Nrf(_)) => Cable::Swd,
            None if matches!(own.chip, Chip::Avr(_) | Chip::Esp(_)) => Cable::Serial,
            _ => return,
        };
        let name = |r: &ecad_roles::PadRef| {
            let f = &board.footprints[r.part as usize];
            (Said::name(f.reference().to_owned()), Said::name(f.pads[r.pad as usize].number.to_string()))
        };
        for lead in own.leads.iter().filter(|l| l.of == of || l.of == Cable::All) {
            let first = lead.at.first();
            let (part, pin) = name(first.unwrap_or(&lead.pad));
            let right = match first {
                Some(_) => say!("{part}, pin {pin}"),
                // No connector: one has to solder a wire to it.
                None => say!("only at {part}, pin {pin}"),
            };
            if choice(ui, at, y, lead.says, Said::from(lead.says), &right, false) {
                *pressed = Some(Pressed::Part(first.unwrap_or(&lead.pad).part));
            }
        }
        *y += GAP;
    }

    fn talks(&mut self, ui: &mut Ui, at: Area, y: &mut f32, pressed: &mut Option<Pressed>) {
        let inner = at.inset(14.0, 0.0);
        let body = text(theme::SMALL, theme::TEXT);
        if self.work.is_some() {
            return;
        }
        head(ui, at, y, say!("Serial port"));
        let practice = self.practice.as_ref().map(|p| &p.1);
        // Looking them up takes a moment, so only while none is open.
        let own = self.talk.clone().or_else(|| self.way()?.port());
        if self.monitor.is_none() {
            let others: Vec<Talk> = if own.is_some() { Vec::new() } else { self.found_talks(practice) };
            if own.is_none() && others.is_empty() {
                return says(ui, inner, y, say!("No serial port is plugged in. An adapter from USB to serial shows here what the program writes."), theme::QUIET);
            }
            for t in &others {
                if choice(ui, at, y, t.key(), Said::name(t.name.clone()), say!("Listen"), false) {
                    *pressed = Some(Pressed::Talk(t.clone()));
                }
            }
            if let Some(own) = &own {
                let row = Area::new(inner.x, *y, inner.w, theme::BUTTON);
                *y += theme::BUTTON + GAP;
                let name = if practice.is_some() { say!("the simulated chip") } else { Said::name(own.name.clone()) };
                if ui.side_button("flash listen", row, &say!("Listen to {name}")) {
                    *pressed = Some(Pressed::Listen(true));
                }
            }
            return;
        }
        let Some(monitor) = &self.monitor else { return };
        let row = Area::new(inner.x, *y, inner.w, theme::BUTTON + 4.0);
        *y += theme::BUTTON + 4.0 + GAP;
        let speeds = SPEEDS.map(|(name, baud)| (Said::same(name), baud));
        if let Some(baud) = ui.one_of("flash speed", row, &speeds, monitor.baud) {
            *pressed = Some(Pressed::Baud(baud));
        }
        let (words, trouble) = {
            let heard = monitor.heard();
            let all: Vec<String> = heard.text.trim_end_matches('\n').rsplit('\n').take(LINES).map(str::to_owned).collect();
            (all, heard.trouble.clone())
        };
        let h = words.len().max(3) as f32 * STEP + 2.0 * GAP;
        let frame = Area { y: *y, h, ..inner };
        ui.frame(frame, theme::SMALL_RADIUS, theme::FIELD, theme::CONTROL);
        let is_silent = words.iter().all(|w| w.trim().is_empty());
        for (i, line) in words.iter().rev().enumerate() {
            let row = Area { y: *y + GAP + i as f32 * STEP, h: STEP, ..frame.inset(8.0, 0.0) };
            ui.text(row, Side::Left, &Said::name(line.clone()), body);
        }
        if is_silent {
            let words = say!("Nothing yet. If letters look wrong later, choose the speed that the program uses.");
            ui.paragraph(frame.inset(8.0, GAP), words, STEP, text(theme::SMALL, theme::QUIET));
        }
        *y += h + GAP;
        if let Some(why) = trouble {
            says(ui, inner, y, Said::from(why.to_string()), theme::WARNING);
        }
        let field = Area { y: *y, h: theme::BUTTON, ..inner };
        *y += theme::BUTTON + GAP;
        let r = ui.sense(id("flash say"), field);
        ui.frame(field, theme::SMALL_RADIUS, theme::FIELD, if self.typing.is_some() { ui.light } else { theme::CONTROL });
        let place = field.inset(8.0, 0.0);
        if let Some(line) = &mut self.typing {
            ui.typed(id("flash typed"), place, line, 20.0, body);
            if ui.input.pressed.is_some() && !r.hovered {
                self.typing = None;
            }
        } else {
            ui.text(place, Side::Left, say!("Type to the program. Enter sends it"), text(theme::SMALL, theme::QUIET));
            if r.clicked {
                self.typing = Some(Line::new(String::new()));
            }
        }
        let row = Area::new(inner.x, *y, inner.w, theme::BUTTON);
        *y += theme::BUTTON + GAP;
        if ui.side_button("flash silent", row, say!("Stop listening")) {
            *pressed = Some(Pressed::Listen(false));
        }
    }

    /// The ports among what was found last, without asking the computer for each picture.
    fn found_talks(&self, practice: Option<&Shared>) -> Vec<Talk> {
        match practice {
            Some(_) => talks(practice),
            None => self.scan.as_ref().map(|s| s.2.talks()).unwrap_or_default(),
        }
    }

    /// The pins and the variables, as they are in the chip now.
    fn inside(&mut self, ui: &mut Ui, at: Area, y: &mut f32, board: &Board, own: &Mounted, pressed: &mut Option<Pressed>) {
        let inner = at.inset(14.0, 0.0);
        let Some(way) = self.way().filter(|_| self.work.is_none()) else { return };
        head(ui, at, y, say!("Inside the chip"));
        if !way.can_look(&own.chip) {
            let words = match &own.chip {
                Chip::Avr(_) => say!("An ATmega shows nothing of itself while its program runs. Let the program write to its serial port what you want to know."),
                Chip::Esp(_) => say!("This chip shows nothing of itself this way. Let the program write to its serial port what you want to know."),
                _ => say!("With a probe at SWDIO and SWCLK you see its pins and variables here while it runs."),
            };
            return says(ui, inner, y, &words, theme::QUIET);
        }
        let row = Area::new(inner.x, *y, inner.w, theme::BUTTON);
        *y += theme::BUTTON + GAP;
        let words = if self.watch.is_some() { say!("Stop looking") } else { say!("Look at its pins and variables") };
        if ui.side_button("flash look", row, &words) {
            *pressed = Some(Pressed::Look(self.watch.is_none()));
        }
        let Some(watch) = &self.watch else { return };
        let seen = watch.seen().clone();
        if let Some(why) = &seen.trouble {
            says(ui, inner, y, Said::from(why.to_string()), theme::WARNING);
        }
        if seen.count == 0 {
            return;
        }
        let pins: Vec<&State> = seen.pins.iter().filter(|p| own.nets.contains_key(&p.pin) || p.used == Use::Output).collect();
        let net = |p: &State| own.nets.get(&p.pin).and_then(|n| board.nets.get(n.0 as usize)).cloned().unwrap_or_default();
        let count = if self.is_whole[0] || pins.len() <= FEW + 1 { pins.len() } else { FEW };
        for p in &pins[..count] {
            let used = match p.used {
                Use::Input => say!("input"),
                Use::Output => say!("output"),
                Use::Part => say!("used by a part of the chip"),
                Use::Analog => say!("analog"),
            };
            let level = match (p.used, p.is_high) {
                (Use::Analog, _) => Said::default(),
                (_, true) => say!("high"),
                (_, false) => say!("low"),
            };
            line(ui, inner, y, &p.name, &net(p), &used, &level, p.is_high && p.used != Use::Analog);
        }
        if count < pins.len() && more(ui, at, y, "more pins", pins.len() - count) {
            self.is_whole[0] = true;
        }
        let Some((_, all)) = &self.named else { return };
        *y += GAP;
        if all.is_empty() {
            return says(ui, inner, y, say!("This file brings no names of variables. The .elf of the same program does, if it was built with debug information."), theme::QUIET);
        }
        let count = if self.is_whole[1] || all.len() <= FEW + 1 { all.len() } else { FEW };
        for (k, v) in all[..count].iter().enumerate() {
            let value = seen.bytes.get(k).cloned().flatten().map_or_else(|| "?".to_owned(), |b| v.kind.show(&b));
            line(ui, inner, y, &v.name, "", &Said::name(v.kind.name()), &Said::name(value), true);
        }
        if count < all.len() && more(ui, at, y, "more variables", all.len() - count) {
            self.is_whole[1] = true;
        }
    }
}

/// A name, what belongs to it, and its value at the right.
#[allow(clippy::too_many_arguments)]
fn line(ui: &mut Ui, at: Area, y: &mut f32, name: &str, more: &str, what: &Said, value: &Said, is_lit: bool) {
    let mut row = Area::new(at.x, *y, at.w, STEP + 4.0);
    *y += STEP + 4.0;
    let used = ui.text(row, Side::Right, value, text(theme::BODY, if is_lit { theme::TEXT } else { theme::QUIET }));
    row.cut_right(used + GAP);
    let used = ui.text(row, Side::Left, &Said::name(name.to_owned()), text(theme::BODY, theme::TEXT));
    row.cut_left(used + GAP);
    let small = text(theme::SMALL, theme::QUIET);
    if !more.is_empty() {
        let used = ui.text(row, Side::Left, &Said::name(more.to_owned()), small);
        row.cut_left(used + GAP);
    }
    ui.text(row, Side::Left, what, small);
}

fn more(ui: &mut Ui, at: Area, y: &mut f32, name: &str, count: usize) -> bool {
    let row = Area::new(at.x, *y, at.w, theme::ROW);
    *y += theme::ROW;
    let r = ui.sense(id(name), row);
    if r.hovered {
        ui.fill(row, 0.0, theme::HOVER);
    }
    let mut inner = row.inset(14.0, 0.0);
    ui.icon(inner.cut_left(16.0), Icon::After, 14.0, theme::QUIET);
    ui.text(inner, Side::Left, &say!("{count} more"), text(theme::SMALL, theme::QUIET));
    r.clicked
}

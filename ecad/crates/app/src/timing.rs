//! The time that each line of a memory has to spare, the worst first, and a button that gives it to those that lack it.

use ecad_say::{Said, say};
use crate::app::{App, Command, Request};
use crate::document::Target;
use crate::icons::Icon;
use crate::noise::{better, head, says, short};
use crate::power::row;
use crate::theme;
use crate::ui::{Area, Side, Ui, text};
use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_intent::{Duty, MemoryKind};
use ecad_memory::{Because, Bus, Line, Options, Repaired, Share, check, give, repair};
use ecad_rules::Rules;
use ecad_shape::Places;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

/// Rows of the list, as long as nobody asks for more.
const FEW: usize = 12;
/// Why a line stays red, for so many of them.
const REASONS: usize = 4;

/// The names of what is on a board, as its numbers change with it.
struct Found {
    buses: Vec<Bus>,
    nets: HashMap<NetId, String>,
    parts: HashMap<u32, (String, String)>,
}

/// A repair that takes a while.
struct Work {
    board: Weak<Board>,
    round: Arc<AtomicUsize>,
    /// The board, if it is another one now.
    result: Receiver<Result<(Option<Board>, Said, Found), String>>,
}

#[derive(Default)]
pub(crate) struct Timing {
    pub open: bool,
    board: Weak<Board>,
    /// By the reference of each memory, if somebody said it, in millions of bits per second.
    speed: Option<f64>,
    found: Option<Found>,
    /// Which memory, by its place.
    memory: usize,
    net: Option<String>,
    running: Option<Receiver<Found>>,
    work: Option<Work>,
    said: Option<Said>,
    is_whole: bool,
    /// When the list of the ways inside of the processor was asked for. What is pasted right after that is the list.
    asked: Option<Instant>,
}

enum Pressed {
    Close,
    Memory(usize),
    Net(String),
    Speed(Option<f64>),
    Repair,
    Case,
}

fn look(board: &Board, older: Option<Arc<Advisor>>, path: Option<&std::path::Path>, options: &Options) -> Found {
    let rules = Rules::load(board, &Places::new(board));
    let advisor = match older {
        Some(a) => a.again(board, &rules),
        None => Advisor::new(board, &rules),
    };
    let models = path.map(|p| crate::chip_models::models(&advisor, board, p));
    Found::of(board, check(&advisor, board, options, models.as_ref()))
}

/// What takes the time of a line, in words for a row.
fn taken(share: Share) -> Said {
    match share {
        Share::Half => say!("Half a bit"),
        Share::Moved => say!("Read later, for the whole byte"),
        Share::Reader => say!("The chip that reads"),
        Share::Sender => say!("The chip that sends"),
        Share::Length => say!("Length against its strobe"),
        Share::Echoes => say!("Echoes"),
        Share::Neighbours => say!("Lines beside it"),
        Share::Reference => say!("Reference voltage"),
        Share::Supply => say!("Supply that gives way"),
    }
}

/// A time with its sign.
fn time(ps: f64) -> Said {
    let sign = if ps.round() < 0.0 { "−" } else { "+" };
    Said::name(format!("{sign}{:.0} ps", ps.abs()))
}

fn speeds(kind: MemoryKind) -> [f64; 4] {
    match kind {
        MemoryKind::Ddr3 => [800.0, 1066.0, 1333.0, 1600.0],
        MemoryKind::Ddr4 => [1600.0, 2133.0, 2400.0, 3200.0],
        _ => [1600.0, 2133.0, 3200.0, 4266.0],
    }
}

impl Found {
    fn of(board: &Board, buses: Vec<Bus>) -> Found {
        let lines = || buses.iter().flat_map(|b| &b.lines);
        let loudest = lines().filter_map(|l| l.loudest).map(|l| l.0);
        let nets = lines().flat_map(|l| l.nets.iter().copied()).chain(loudest).chain(buses.iter().flat_map(|b| b.open.iter().copied().chain(b.blind.iter().map(|b| b.0))));
        let nets = nets.map(|n| (n, board.nets[n.0 as usize].to_string())).collect();
        let parts = buses.iter().flat_map(|b| [Some(b.memory), b.controller]).flatten();
        let name = |p: u32| {
            let f = &board.footprints[p as usize];
            (f.reference().to_owned(), f.value().to_owned())
        };
        let parts = parts.map(|p| (p, name(p))).collect();
        Found { buses, nets, parts }
    }

    fn net(&self, l: &Line) -> &str {
        l.nets.first().and_then(|n| self.nets.get(n)).map_or("", String::as_str)
    }

    fn part(&self, p: u32) -> &str {
        self.parts.get(&p).map_or("", |p| p.0.as_str())
    }
}

/// What a repair did, as a whole.
fn repaired_says(done: &Repaired, found: &Found, board: &Board) -> Said {
    let name = |n: NetId| short(&board.nets[n.0 as usize]).to_owned();
    let bad = |all: &[Bus]| all.iter().flat_map(Bus::bad).map(|l| l.nets[0]).collect::<std::collections::BTreeSet<_>>().len();
    let (before, after) = (bad(&done.before), bad(&done.after));
    let mut words = match (&done.changed[..], before) {
        (_, 0) => say!("All lines had time enough already"),
        ([], _) => say!("Another length would help none of them, so the board is as it was"),
        ([(net, by)], _) if *by < 0.0 => say!("{} is {:.1} mm shorter now", name(*net), by.abs()),
        ([(net, by)], _) => say!("{} is {:.1} mm longer now", name(*net), by),
        (all, _) => say!("{} lines have another length now", all.len()),
    };
    if after == 0 && before > 0 {
        let least = found.buses.iter().flat_map(|b| &b.lines).filter(|l| !l.is_extra).map(Line::spare).fold(f64::INFINITY, f64::min);
        words += say!(". Every line has at least {least:.0} ps to spare");
    }
    for (net, why) in done.left.iter().take(REASONS) {
        words += say!(". {} stays red: {why}", name(*net));
    }
    if done.left.len() > REASONS {
        words += say!(". And {} more", done.left.len() - REASONS);
    }
    words
}

impl App {
    pub(crate) fn timing_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.timing.open = !self.timing.open;
        if self.timing.open {
            self.close_beside(Command::MemoryTiming);
        } else {
            (self.timing.running, self.timing.board) = (None, Weak::new());
        }
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_timing(&self) -> bool {
        self.timing.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    /// Lets go of another board.
    pub(crate) fn forget_timing(&mut self) {
        self.timing = Timing { open: self.timing.open, ..Timing::default() };
    }

    pub(crate) fn look_at_timing(&mut self) {
        self.hear_repaired();
        if !self.shows_timing() || self.moving.is_some() {
            return;
        }
        match self.timing.running.as_ref().map(Receiver::try_recv) {
            Some(Ok(found)) => {
                self.timing.take(found);
                self.timing.running = None;
            }
            Some(Err(TryRecvError::Disconnected)) => self.timing.running = None,
            _ => {}
        }
        let picked = self.picked_signal();
        let Some(doc) = &self.doc else { return };
        if doc.filling.is_busy() || self.auto.is_busy() || self.timing.work.is_some() {
            return;
        }
        if let Some(net) = picked {
            self.timing.choose(&net);
        }
        if std::ptr::eq(self.timing.board.as_ptr(), Arc::as_ptr(&doc.board)) {
            return;
        }
        let board = doc.board.clone();
        self.timing.board = Arc::downgrade(&board);
        self.work_out_timing(board);
    }

    fn work_out_timing(&mut self, board: Arc<Board>) {
        let (send, news) = channel();
        let (older, wake, options) = (self.guide.advisor(), self.wake.clone(), self.timing.options());
        let path = self.doc.as_ref().map(|d| d.path.clone());
        self.compute.pool.spawn(move || {
            let own = Board::clone(&board);
            // Whoever changes the board next need not copy it.
            drop(board);
            if send.send(look(&own, older, path.as_deref(), &options)).is_ok() {
                wake();
            }
        });
        self.timing.running = Some(news);
    }

    fn repair_timing(&mut self) {
        if self.refuses() || self.timing.work.is_some() {
            return;
        }
        let Some(doc) = &self.doc else { return };
        let (board, wake, options, path) = (doc.board.clone(), self.wake.clone(), self.timing.options(), doc.path.clone());
        let (send, result) = channel();
        let round = Arc::new(AtomicUsize::new(0));
        self.timing.work = Some(Work { board: Arc::downgrade(&board), round: round.clone(), result });
        self.timing.said = None;
        self.compute.pool.spawn(move || {
            let mut own = Board::clone(&board);
            drop(board);
            let models = {
                let advisor = Advisor::new(&own, &Rules::load(&own, &Places::new(&own)));
                crate::chip_models::models(&advisor, &own, &path)
            };
            let told = |n: usize| {
                round.store(n + 1, Relaxed);
                wake();
            };
            let outcome = repair(&mut own, &options, &[], Some(&models), false, told).map_err(|e| e.to_string()).map(|done| {
                let found = Found::of(&own, done.after.clone());
                let words = repaired_says(&done, &found, &own);
                (done.has_changed().then_some(own), words, found)
            });
            if send.send(outcome).is_ok() {
                wake();
            }
        });
    }

    /// Takes a board with repaired lines, unless it was changed by hand meanwhile.
    fn hear_repaired(&mut self) {
        let Some(work) = &self.timing.work else { return };
        let is_same = self.doc.as_ref().is_some_and(|d| std::ptr::eq(work.board.as_ptr(), Arc::as_ptr(&d.board)));
        let outcome = match work.result.try_recv() {
            _ if !is_same => Err(say!("The board was changed meanwhile, so its lines were left as they are")),
            Err(TryRecvError::Empty) => return,
            Ok(_) if self.has_hands_full() => Err(say!("You were moving something, so the lines were left as they are")),
            Err(TryRecvError::Disconnected) => Err(say!("This program has a fault there, so nothing was changed")),
            Ok(done) => done.map_err(|e| say!("That did not work: {e}")),
        };
        self.timing.work = None;
        let words = match outcome {
            Err(words) => words,
            Ok((board, words, found)) => {
                if let (Some(board), Some(doc)) = (board, &mut self.doc) {
                    // Nobody waits for the copper to be filled to see them.
                    self.timing.take(found);
                    doc.take_board(board);
                    self.after_change();
                    self.copper_is_due();
                }
                words
            }
        };
        self.timing.said = Some(words);
    }

    pub(crate) fn show_timing(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_timing() {
            return;
        }
        self.dock(area);
        let mut of = std::mem::take(&mut self.timing);
        let pressed = of.show(&mut self.ui, area);
        self.ui.moving |= of.work.is_some();
        self.timing = of;
        match pressed {
            None => {}
            Some(Pressed::Close) => self.timing_or_not(),
            Some(Pressed::Memory(i)) => (self.timing.memory, self.timing.net, self.timing.is_whole) = (i, None, false),
            Some(Pressed::Net(name)) => {
                // A second click closes it again.
                if self.timing.net.as_ref() == Some(&name) {
                    self.timing.net = None;
                    self.select(Vec::new());
                    return;
                }
                self.timing.net = Some(name.clone());
                let net = self.doc.as_ref().and_then(|d| d.net_named(&name));
                self.select(net.map(Target::Net).into_iter().collect());
                self.zoom_to_selection();
            }
            Some(Pressed::Speed(speed)) => {
                self.timing.speed = speed;
                if let Some(board) = self.timing.board.upgrade() {
                    self.work_out_timing(board);
                }
            }
            Some(Pressed::Repair) => self.repair_timing(),
            Some(Pressed::Case) => {
                self.timing.asked = Some(Instant::now());
                self.requests.push(Request::Paste);
            }
        }
    }

    /// Takes the list of the ways inside of the processor's case, if that is what was asked for.
    pub(crate) fn take_case_list(&mut self, table: &str) -> bool {
        let is_asked = self.timing.asked.take().is_some_and(|t| t.elapsed() < Duration::from_secs(5));
        if !is_asked || !self.shows_timing() || self.timing.work.is_some() || self.refuses() {
            return false;
        }
        let Some(doc) = &mut self.doc else { return false };
        let mut board = Board::clone(&doc.board);
        let advisor = Advisor::new(&board, &Rules::load(&board, &Places::new(&board)));
        self.timing.said = Some(match give(&mut board, &advisor, table) {
            Ok(given) => {
                let name = board.footprints[given.part as usize].reference().to_owned();
                doc.take_board(board);
                self.after_change();
                say!("{} pads of {name} tell their way to the chip now", given.pads)
            }
            Err(e) => say!("{e}"),
        });
        true
    }

    /// Of the shown memory: how many of its lines have too little time, how many there are, and the worst one with its
    /// time to spare in picoseconds. Nothing while that is worked out.
    pub fn timing_shown(&self) -> Option<(usize, usize, &str, f64)> {
        let of = &self.timing;
        let is_now = self.doc.as_ref().is_some_and(|d| std::ptr::eq(of.board.as_ptr(), Arc::as_ptr(&d.board)));
        let found = of.found.as_ref().filter(|_| is_now && of.work.is_none() && of.running.is_none())?;
        let bus = found.buses.get(of.memory)?;
        let all = worst_ways(bus);
        let worst = all.iter().find(|l| !l.is_extra)?;
        Some((all.iter().filter(|l| !l.is_good() && !l.is_extra).count(), all.len(), found.net(worst), worst.spare()))
    }

    /// What was said about the last repair.
    pub fn timing_said(&self) -> Option<&str> {
        self.timing.said.as_ref().map(Said::english)
    }
}

/// Of each line only the way with the least time, the worst line first.
fn worst_ways(bus: &Bus) -> Vec<&Line> {
    let mut out: Vec<&Line> = Vec::new();
    for l in &bus.lines {
        if !out.iter().any(|k| k.nets == l.nets) {
            out.push(l);
        }
    }
    out
}

impl Timing {
    fn options(&self) -> Options {
        Options { speed: self.speed, ..Options::default() }
    }

    fn take(&mut self, found: Found) {
        // The one with the worst line comes first if nobody has chosen yet.
        if self.found.is_none() {
            let least = |b: &Bus| b.lines.iter().find(|l| !l.is_extra).map_or(f64::INFINITY, Line::spare);
            let worst = (0..found.buses.len()).min_by(|&a, &b| least(&found.buses[a]).total_cmp(&least(&found.buses[b])));
            self.memory = worst.unwrap_or(0);
        }
        self.memory = self.memory.min(found.buses.len().saturating_sub(1));
        self.found = Some(found);
    }

    /// Goes to the memory of a line that was clicked on the board.
    fn choose(&mut self, net: &str) {
        let Some(found) = &self.found else { return };
        if self.net.as_deref() == Some(net) {
            return;
        }
        let has = |b: &Bus| b.lines.iter().any(|l| l.nets.iter().any(|n| found.nets.get(n).is_some_and(|n| n == net)));
        let of_this = found.buses.get(self.memory).is_some_and(has);
        if let Some(i) = if of_this { Some(self.memory) } else { found.buses.iter().position(has) } {
            (self.memory, self.net, self.said) = (i, Some(net.to_owned()), None);
        }
    }

    fn show(&mut self, ui: &mut Ui, area: Area) -> Option<Pressed> {
        let mut pressed = None;
        let mut rest = area;
        let is_busy = self.running.is_some() || self.work.is_some();
        if ui.closable(rest.cut_top(theme::HEAD_ROW), Command::MemoryTiming.name(), if is_busy { say!("Working…") } else { Said::default() }, "close timing") {
            pressed = Some(Pressed::Close);
        }
        rest.cut_top(8.0);
        ui.scrolled("timing", rest, |ui, at| {
            let mut y = at.y;
            let Some(found) = &self.found else {
                says(ui, at, &mut y, say!("Sending bits over each line of the memory…"), theme::QUIET);
                return y - at.y;
            };
            let Some(bus) = found.buses.get(self.memory) else {
                let words = say!("No memory with strobes is on this board. DDR3, DDR4 and LPDDR4 are found by the names of their pins, such as DQ0, DQS and CK.");
                says(ui, at, &mut y, words, theme::QUIET);
                return y - at.y;
            };
            pressed = self.show_memory(ui, at, &mut y, found, bus).or(pressed.take());
            if bus.numbers.is_some() {
                let is_whole = &mut false;
                pressed = self.show_list(ui, at, &mut y, (found, bus), is_whole).or(pressed.take());
                self.is_whole |= *is_whole;
            }
            pressed = self.show_basis(ui, at, &mut y, bus).or(pressed.take());
            y + 10.0 - at.y
        });
        pressed
    }

    fn show_memory(&self, ui: &mut Ui, at: Area, y: &mut f32, found: &Found, bus: &Bus) -> Option<Pressed> {
        let mut pressed = None;
        let place = |y: &mut f32, h: f32, more: f32| {
            let place = Area::new(at.x, *y, at.w, h).inset(14.0, 0.0);
            *y += h + more;
            place
        };
        if found.buses.len() > 1 {
            let all: Vec<(Said, usize)> = found.buses.iter().enumerate().map(|(i, b)| (Said::name(found.part(b.memory).to_owned()), i)).collect();
            if let Some(i) = ui.one_of("memory", place(y, 28.0, 8.0), &all, self.memory) {
                pressed = Some(Pressed::Memory(i));
            }
        }
        let mut name = place(y, theme::ROW, 2.0);
        let low = if bus.kind == MemoryKind::Ddr3 && bus.volts < 1.45 { "L" } else { "" };
        let kind = Said::name(format!("{}{low}-{:.0}", bus.kind.name(), bus.speed.rate));
        let used = ui.text(name, Side::Right, &kind, text(theme::BODY, theme::QUIET));
        name.cut_right(used + 8.0);
        let with = bus.controller.map_or(say!("{}, no processor found", found.part(bus.memory)), |c| say!("{} with {}", found.part(bus.memory), found.part(c)));
        ui.text(name, Side::Left, with, text(theme::TITLE, theme::TEXT).semibold());
        let all = worst_ways(bus);
        let bad = all.iter().filter(|l| !l.is_good() && !l.is_extra).count();
        let (words, color) = match (bus.numbers.is_some(), all.iter().find(|l| !l.is_extra)) {
            (false, _) => (say!("Nobody has published what such a memory asks for, so there is no verdict"), theme::WARNING),
            (_, None) => (say!("None of its lines goes all the way to the processor yet"), theme::WARNING),
            (_, Some(l)) if bad == 0 => (say!("All {} lines are in time, with {:.0} ps to spare or more", all.len(), l.spare()), better()),
            _ if bad == 1 => (say!("1 of {} lines is not in time", all.len()), theme::ERROR),
            _ => (say!("{bad} of {} lines are not in time", all.len()), theme::ERROR),
        };
        let wide = Area::new(at.x + 14.0, *y, at.w - 28.0, 1e4);
        *y += ui.paragraph(wide, words, 20.0, text(theme::BODY, color).semibold()) + 6.0;
        for (n, count) in &bus.blind {
            let line = found.nets.get(n).map_or("", |n| short(n));
            says(ui, at, y, say!("{line} is not connected all the way yet, so nothing can be told of the {count} lines read with it."), theme::WARNING);
        }
        if !bus.open.is_empty() {
            let first = bus.open.first().and_then(|n| found.nets.get(n)).map_or("", |n| short(n));
            says(ui, at, y, say!("{} lines are not connected all the way yet, such as {first}.", bus.open.len()), theme::WARNING);
        }
        if let Some(work) = &self.work {
            let words = match work.round.load(Relaxed) {
                0 | 1 => say!("Giving the red lines another length…"),
                n => say!("Giving the red lines another length, round {n}…"),
            };
            says(ui, at, y, words, theme::TEXT);
        } else {
            let in_all = found.buses.iter().flat_map(Bus::bad).map(|l| l.nets[0]).collect::<std::collections::BTreeSet<_>>().len();
            if in_all > 0 && ui.main_button(say!("Repair the red lines"), place(y, 26.0, 8.0)) {
                pressed = Some(Pressed::Repair);
            }
            if let Some(words) = &self.said {
                says(ui, at, y, &say!("{words}."), theme::TEXT);
            }
        }
        pressed
    }

    fn show_list(&self, ui: &mut Ui, at: Area, y: &mut f32, (found, bus): (&Found, &Bus), is_whole: &mut bool) -> Option<Pressed> {
        let mut pressed = None;
        let all = worst_ways(bus);
        head(ui, at, y, say!("Time to spare, the worst first"), &say!("{} lines", all.len()));
        let bad = all.iter().filter(|l| !l.is_good()).count();
        let few = bad.max(FEW);
        let shown = if self.is_whole || all.len() <= few + 1 { all.len() } else { few };
        // The one that was clicked on the board is there, too.
        let is_chosen = |l: &Line| self.net.as_ref().is_some_and(|net| l.nets.iter().any(|n| found.nets.get(n) == Some(net)));
        let rows = all.iter().enumerate().filter(|(i, l)| *i < shown || is_chosen(l)).map(|l| *l.1);
        for l in rows {
            let is_open = is_chosen(l);
            let net = found.net(l);
            let (mut inner, clicked) = row(ui, at, y, theme::ROW, ("timing", net));
            ui.icon(inner.cut_left(16.0), if is_open { Icon::Below } else { Icon::After }, 14.0, theme::QUIET);
            let (value, color) = match (l.is_good(), l.is_extra) {
                (true, _) => (time(l.spare()), better()),
                (false, true) => (say!("{} if used", time(l.spare())), theme::QUIET),
                (false, false) if l.is_late() => (say!("{} too late", time(l.spare())), theme::ERROR),
                _ => (say!("{} too early", time(l.spare())), theme::ERROR),
            };
            let used = ui.text(inner, Side::Right, &value, text(theme::BODY, color).medium());
            inner.cut_right(used + 8.0);
            let style = text(theme::BODY, theme::TEXT);
            ui.text(inner, Side::Left, short(net), if is_open { style.semibold() } else { style });
            if clicked {
                pressed = Some(Pressed::Net(net.to_owned()));
            }
            if is_open {
                show_sum(ui, at, y, found, l);
            }
        }
        if shown < all.len() {
            let (inner, clicked) = row(ui, at, y, theme::ROW, "more timing");
            ui.text(inner, Side::Left, &say!("{} more with more time", all.len() - shown), text(theme::SMALL, theme::QUIET));
            *is_whole |= clicked;
        }
        pressed
    }

    /// How fast it is, and where all that is known from.
    fn show_basis(&self, ui: &mut Ui, at: Area, y: &mut f32, bus: &Bus) -> Option<Pressed> {
        let mut pressed = None;
        head(ui, at, y, say!("How fast it is, in Mbit/s"), "");
        let place = Area::new(at.x, *y, at.w, 28.0).inset(14.0, 0.0);
        *y += 36.0;
        let usual = [(say!("Found"), None)].into_iter();
        let choices: Vec<_> = usual.chain(speeds(bus.kind).map(|s| (Said::name(format!("{s:.0}")), Some(s)))).collect();
        if self.work.is_none() && let Some(speed) = ui.one_of("timing speed", place, &choices, self.speed) {
            pressed = Some(Pressed::Speed(speed));
        }
        let own = bus.speed.memory;
        let words = match &bus.speed.because {
            Because::Memory(name) => say!("The part number {name} tells it."),
            Because::Controller(name) => match own.filter(|own| *own > bus.speed.rate) {
                Some(own) => say!("The {name} can do no more. The memory could do {own:.0}."),
                None => say!("The {name} can do no more."),
            },
            Because::Told => say!("You said so."),
            Because::Usual => say!("Neither part number tells it, so this is what is usual. Say it if you know better."),
        };
        says(ui, at, y, words, theme::QUIET);
        if let Some(n) = &bus.numbers {
            says(ui, at, y, say!("What the memory asks for: {}.", n.from), theme::QUIET);
            if bus.known.is_none_or(|k| k.own.is_none()) {
                says(ui, at, y, say!("The maker of the processor tells no numbers that are known here, so it is taken to be as exact as the memory."), theme::QUIET);
            }
        }
        if bus.controller.is_some() {
            *y += 6.0;
            head(ui, at, y, say!("Ways inside the processor’s case"), "");
            match bus.has_case {
                true => says(ui, at, y, say!("Its pads tell how long they are, so they are in the sum."), theme::QUIET),
                false => {
                    let words = say!("The board does not tell them, so they are not in the sum. Some makers list them. Copy that table, with a row for each ball and ps, mm or mil in its head.");
                    says(ui, at, y, words, theme::QUIET);
                    let place = Area::new(at.x, *y, at.w, 28.0).inset(14.0, 0.0);
                    *y += 36.0;
                    if self.work.is_none() && ui.side_button("paste case", place, say!("Paste the maker’s list")) {
                        pressed = Some(Pressed::Case);
                    }
                }
            }
        }
        if let Some((lane, late)) = bus.to_level() {
            let words = match late > 0.0 {
                true => say!("The strobe of {lane} comes {late:.0} ps after the clock. Switch on write levelling in the processor."),
                false => say!("The strobe of {lane} comes {:.0} ps before the clock. Switch on write levelling in the processor.", -late),
            };
            says(ui, at, y, words, theme::WARNING);
        }
        pressed
    }
}

/// What the time of a line goes to.
fn show_sum(ui: &mut Ui, at: Area, y: &mut f32, found: &Found, l: &Line) {
    let way = match (l.is_read, l.duty == Duty::Command) {
        (_, true) => say!("Command to {}", found.part(l.to)),
        (true, _) => say!("Read from {}", found.part(l.from)),
        (false, _) => say!("Written to {}", found.part(l.to)),
    };
    let side = match (l.is_late(), l.duty == Duty::Command) {
        (true, true) => say!("before its clock"),
        (false, true) => say!("after its clock"),
        (true, false) => say!("before its strobe"),
        (false, false) => say!("after its strobe"),
    };
    let inside = Area { x: at.x + 16.0, w: at.w - 16.0, ..at };
    says(ui, inside, y, say!("{way}, {side}:"), theme::QUIET);
    let whole = l.share(Share::Half).max(1.0);
    for &(share, ps) in &l.shares {
        let place = Area::new(inside.x, *y, inside.w, 19.0).inset(14.0, 0.0);
        *y += 19.0;
        let mut words = place;
        let value = ui.text(place, Side::Right, time(ps), text(theme::SMALL, theme::TEXT));
        words.cut_right(value.max(46.0) + 8.0);
        // As long as its part of the half bit.
        let bar = words.cut_right(56.0);
        let long = (ps.abs() / whole).min(1.0) as f32 * bar.w;
        ui.fill(Area::new(bar.x + bar.w - long, bar.y + 7.0, long, 5.0), 0.0, if ps < 0.0 { theme::CONTROL } else { theme::QUIET });
        words.cut_right(8.0);
        ui.text(words, Side::Left, taken(share), text(theme::SMALL, theme::QUIET));
    }
    *y += 4.0;
    if let Some((net, volts)) = l.loudest.filter(|l| l.1 > 0.02) {
        let name = found.nets.get(&net).map_or("", |n| short(n));
        says(ui, inside, y, say!("The loudest line beside it is {name}, with {:.0} mV.", 1e3 * volts), theme::QUIET);
    }
    if l.is_extra {
        says(ui, inside, y, say!("The memory looks at the parity only if the program switches that on, which few do."), theme::QUIET);
    }
    if l.is_shut {
        says(ui, inside, y, say!("It never gets to the voltage that the chip wants to see."), theme::ERROR);
    }
    *y += 4.0;
}

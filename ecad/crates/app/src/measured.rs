//! What an oscilloscope or a logic analyser really measured, over the curves of the simulation: below the running
//! board, or below the pages of a circuit. A dropped file is enough. Which channel was where, and when, is found by
//! itself, and can be said.

use ecad_say::{Said, Say, say};
use crate::app::{App, Command, Request};
use crate::chart::{self, Along, Trace};
use crate::document::Document;
use crate::facts::connected;
use crate::live::{Start, beside};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_board::{Board, NetId};
use ecad_measured::beside::{Compared, Row};
use ecad_simulate::cause::{Cause, explained, of_record, switched_on};
use ecad_measured::line_up::{Simulated, drawn_as, moves};
use ecad_measured::why::{Around, three, with_unit};
use ecad_measured::{Measured, Settings, is_one, open};
use ecad_schematic::{Design, Nets};
use ecad_simulate::{Also, Ask, Found, Unit, View, node_name};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
/// What is told beside the curves.
const TOLD: f32 = 370.0;
/// Of the room below the bars, and the least that the panel and the design have each.
const SHARE: f32 = 0.5;
const LEAST: f32 = 150.0;
/// The least height of a plot, and that of the words of a bus.
const LOW: f32 = 110.0;
const LANE: f32 = 20.0;
/// So many changes of a signal are seen at first.
const EDGES: usize = 40;
/// The simulation goes on for so much longer than was measured.
const SPARE: f64 = 1.15;
/// Nets to choose from, and messages of a bus in the list.
const NETS: usize = 12;
const FEW: usize = 30;

/// The answer.
pub struct Answer {
    pub signals: Vec<Simulated>,
    pub compared: Compared,
    pub causes: Vec<Cause>,
    /// The simulation is shorter than what was measured, in seconds.
    pub short: Option<f64>,
    /// Nothing changes in the circuit, so this is how it is switched on.
    pub is_on: bool,
}

struct Running {
    stop: Arc<AtomicBool>,
    /// Of a thousand.
    done: Arc<AtomicU32>,
    result: Receiver<Result<Answer, String>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// What the answer is for.
#[derive(Default)]
struct For {
    board: Weak<Board>,
    nets: Weak<Nets>,
    told: Vec<(String, String)>,
}

/// Points of a picture: measured, simulated.
type Drawn = (Vec<[f64; 2]>, Vec<[f64; 2]>);

#[derive(Default)]
pub struct Beside {
    pub open: bool,
    height: Option<f32>,
    file: PathBuf,
    measured: Option<Arc<Measured>>,
    /// Channels with their nets, as somebody said it.
    pub told: Vec<(String, String)>,
    answer: Option<Answer>,
    trouble: Option<String>,
    asked: Option<For>,
    running: Option<Running>,
    /// The nets by what SPICE calls them.
    names: HashMap<String, String>,
    /// The channel for which a net is being chosen.
    chooses: Option<String>,
    along: Option<Along>,
    here: Option<f64>,
    /// The pictures for what is seen now, so many points wide.
    drawn: Option<([f64; 2], usize, Vec<Drawn>)>,
    /// All that was said on buses is shown.
    is_all: bool,
}

/// What a click asks for that is not about the panel alone.
enum Goal {
    Choose,
    Close,
}

/// Whether a file was written by an instrument, from its name and its beginning.
pub(crate) fn is_measured(path: &Path) -> bool {
    let mut head = vec![0; 1 << 16];
    let read = std::fs::File::open(path).and_then(|mut f| f.read(&mut head));
    read.is_ok_and(|n| is_one(path, &head[..n]))
}

fn small(color: Color) -> crate::ui::TextStyle {
    text(theme::SMALL, color)
}

/// The second case of the same thing has the green of wires.
fn green() -> Color {
    theme::surface(ecad_scene::Surface::Ink(ecad_scene::Ink::Wire, None)).on(theme::GROUND)
}

fn says(ui: &mut Ui, at: Area, y: &mut f32, words: impl Say, color: Color) {
    let place = Area::new(at.x + 14.0, *y, at.w - 28.0, 1e4);
    *y += ui.paragraph(place, words, STEP, small(color)) + GAP;
}

fn head(ui: &mut Ui, at: Area, y: &mut f32, words: impl Say) {
    let row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
    *y += theme::ROW;
    ui.text(row, Side::Left, words, small(theme::QUIET).medium());
}

impl App {
    pub(crate) fn shows_measured(&self) -> bool {
        self.measured.open && !self.is_at_start() && self.doc.is_some()
    }

    /// Opens or closes the panel. Without a file it asks for one.
    pub(crate) fn measured_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.measured.open = !self.measured.open;
        if self.measured.open {
            self.scripts.hide();
            if self.measured.measured.is_none() {
                self.choose_measured();
            }
        } else {
            (self.measured.running, self.measured.asked, self.measured.chooses) = (None, None, None);
        }
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    fn choose_measured(&mut self) {
        let own = self.measured.file.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_owned);
        let folder = own.or_else(|| self.doc.as_ref().and_then(|d| d.path.parent()).map(Path::to_owned));
        self.requests.push(Request::ChooseCurves(folder));
    }

    /// Takes a file of an instrument.
    pub(crate) fn take_measured(&mut self, path: PathBuf) {
        if self.doc.is_none() {
            return self.tell(say!("Open the board or the schematic first that this was measured on."), true);
        }
        match open(&path, &Settings::default()) {
            Err(why) => self.tell(why, true),
            Ok(measured) => {
                let own = &mut self.measured;
                // The same channels are often at the same places the next time.
                own.told.retain(|t| measured.channel(&t.0).is_some());
                *own = Beside { open: own.open, height: own.height, told: std::mem::take(&mut own.told), ..Beside::default() };
                (own.file, own.measured) = (path, Some(Arc::new(measured)));
                if !self.measured.open {
                    self.measured_or_not();
                }
            }
        }
    }

    pub(crate) fn forget_measured(&mut self) {
        let old = std::mem::take(&mut self.measured);
        let is_open = old.open && old.measured.is_none();
        self.measured = Beside { open: is_open, height: old.height, ..Beside::default() };
    }

    pub(crate) fn height_of_measured(&self, room: f32) -> f32 {
        let own = self.measured.height.unwrap_or(room * SHARE);
        own.clamp(LEAST.min(room), (room - LEAST).max(LEAST).min(room)).round()
    }

    pub(crate) fn time_to_measure(&self) -> Option<f64> {
        (self.shows_measured() && self.measured.running.is_some()).then_some(0.15)
    }

    /// Follows the design and what is said about the channels, and simulates in the background.
    pub(crate) fn look_at_measured(&mut self) {
        if !self.shows_measured() {
            return;
        }
        let own = &mut self.measured;
        match own.running.as_ref().map(|r| r.result.try_recv()) {
            Some(Err(TryRecvError::Disconnected)) => {
                own.running = None;
                own.take(Err(say!("The simulation stopped because of a fault in this program.").into()));
            }
            Some(Ok(answer)) => {
                own.running = None;
                own.take(answer);
            }
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        let (Some(doc), Some(measured)) = (&self.doc, self.measured.measured.clone()) else { return };
        let pages = doc.pages.as_ref();
        let is_same = self.measured.asked.as_ref().is_some_and(|a| {
            a.told == self.measured.told
                && match pages {
                    Some(p) => std::ptr::eq(a.nets.as_ptr(), Arc::as_ptr(&p.nets)),
                    None => std::ptr::eq(a.board.as_ptr(), Arc::as_ptr(&doc.board)),
                }
        });
        if is_same || self.moving.is_some() || self.drawing.is_some() || self.copper_is_coming() || self.auto.is_busy() {
            return;
        }
        let told = self.measured.told.clone();
        let (send, result) = channel();
        let (stop, done) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(0)));
        let running = Running { stop: stop.clone(), done: done.clone(), result };
        let wake = self.wake.clone();
        let progress = move |part: f64| {
            done.store((1000.0 * part) as u32, Ordering::Relaxed);
            !stop.load(Ordering::Relaxed)
        };
        let mut asked = For { told: told.clone(), ..For::default() };
        if let Some(pages) = pages {
            asked.nets = Arc::downgrade(&pages.nets);
            self.measured.names = pages.nets.all.iter().map(|n| (node_name(&n.name), n.name.clone())).collect();
            let (design, nets) = (pages.design.clone(), pages.nets.clone());
            let ask = Ask { view: Some(View::Time), also: Also::Nothing, signals: None, ..self.plots.ask.clone() };
            self.compute.pool.spawn(move || {
                if send.send(on_circuit(&design, &nets, ask, &measured, &told, &progress)).is_ok() {
                    wake();
                }
            });
        } else {
            asked.board = Arc::downgrade(&doc.board);
            self.measured.names.clear();
            let start = self.live.start(doc, self.drawing(), self.power.settings(doc));
            self.compute.pool.spawn(move || {
                if send.send(on_board(start, &measured, &told, &progress)).is_ok() {
                    wake();
                }
            });
        }
        // The one before stops as it is let go.
        self.measured.running = Some(running);
        self.measured.asked = Some(asked);
    }

    pub(crate) fn show_measured(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_measured() {
            return;
        }
        self.dock(area);
        // Its upper edge makes it higher or lower.
        let r = self.ui.feel(id("measured edge"), Area::new(area.x, area.y - 3.0, area.w, 7.0));
        if let Some([_, y]) = self.ui.input.pointer.filter(|_| r.held) {
            self.measured.height = Some((area.bottom() - y).max(1.0));
        }
        if r.held || r.hovered {
            self.ui.fill(Area::new(area.x, area.y - 1.0, area.w, 2.0), 0.0, theme::QUIET);
        }
        self.ui.covered |= r.held;
        let picked = self.doc.as_ref().and_then(picked_net);
        let mut own = std::mem::take(&mut self.measured);
        let goal = own.show(&mut self.ui, area, picked.as_deref());
        self.measured = own;
        match goal {
            Some(Goal::Choose) => self.choose_measured(),
            Some(Goal::Close) => self.measured_or_not(),
            None => {}
        }
    }
}

/// The name of the net that is selected.
fn picked_net(doc: &Document) -> Option<String> {
    let nets = doc.selection.iter().map(|t| doc.net_of(*t));
    nets.into_iter().find(|n| *n != NetId::NONE).map(|n| doc.net_name(n).to_owned())
}

fn on_board(start: Start, measured: &Measured, told: &[(String, String)], progress: &(dyn Fn(f64) -> bool + Sync)) -> Result<Answer, String> {
    let laid = beside(start, measured, told, progress)?;
    Ok(Answer { signals: laid.signals, compared: laid.compared, causes: Vec::new(), short: laid.short, is_on: false })
}

fn on_circuit(design: &Design, nets: &Nets, mut ask: Ask, measured: &Measured, told: &[(String, String)], progress: &(dyn Fn(f64) -> bool + Sync)) -> Result<Answer, String> {
    let (from, to) = measured.span();
    let find = |ask: &Ask| Found::of(design, nets, ask, &[], ecad_intent::volts, &|part| progress(0.3 * part));
    let mut found = find(&ask)?;
    if found.long < SPARE * (to - from) {
        ask.long = Some(SPARE * (to - from));
        found = find(&ask)?;
    }
    if let Some(why) = found.trouble {
        return Err(why);
    }
    let record = &found.runs.base;
    let volts = record.curves.iter().filter(|c| c.name.starts_with("V("));
    let mut signals: Vec<Simulated> = volts.filter_map(|c| Some(Simulated { name: c.name.clone(), curve: of_record(&record.axis, &c.samples)? })).collect();
    let (circuit, sources) = &*found.circuit;
    let mut command = found.command.clone();
    let on = switched_on(circuit, sources, &command, &signals);
    let is_on = on.is_some();
    if let Some(on) = on {
        (command, signals) = on;
    }
    let place = |net: &str| {
        let own = format!("V({})", node_name(net));
        signals.iter().position(|s| s.name.eq_ignore_ascii_case(&own)).ok_or_else(|| say!("Nothing is known about {net} in the simulation."))
    };
    let told = told.iter().filter_map(|(c, net)| Some((measured.channel(c)?, net))).map(|(c, net)| Ok((c, place(net)?))).collect::<Result<Vec<_>, String>>()?;
    let on = |part: f64| progress(0.3 + 0.7 * part);
    let (compared, causes) = explained(circuit, sources, &command, measured, &signals, &told, &|_| Around::default(), &on)?;
    Ok(Answer { signals, compared, causes, short: None, is_on })
}

impl Beside {
    pub fn answer(&self) -> Option<&Answer> {
        self.answer.as_ref()
    }

    pub fn trouble(&self) -> Option<&str> {
        self.trouble.as_deref()
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    /// The part of time that is seen.
    pub fn seen(&self) -> Option<[f64; 2]> {
        self.along.map(|a| a.seen)
    }

    fn take(&mut self, answer: Result<Answer, String>) {
        self.drawn = None;
        let answer = match answer {
            Ok(answer) => answer,
            Err(why) => {
                (self.answer, self.trouble) = (None, Some(why));
                return;
            }
        };
        let (from, to) = answer.compared.along;
        let mut along = Along::of(&[from, to], Unit::SECOND, false);
        if let Some(old) = self.along.filter(|a| a.whole == along.whole) {
            along.seen = old.seen;
        } else if let Some(near) = self.first_view(&answer) {
            along.seen = near;
        }
        (self.answer, self.trouble, self.along) = (Some(answer), None, Some(along));
    }

    /// A few turns of what changes often, as all of it would only be a bar.
    fn first_view(&self, answer: &Answer) -> Option<[f64; 2]> {
        let measured = self.measured.as_ref()?;
        let fit = &answer.compared.fit;
        let (from, to) = answer.compared.along;
        let edges = |row: &Row| {
            let c = &measured.channels[row.channel];
            let all: Vec<f64> = ecad_measured::bus::Logic::of(&c.name, &c.curve).edges().iter().map(|e| fit.shift + fit.pace * e.0).filter(|t| (from..to).contains(t)).collect();
            all
        };
        let all = answer.compared.rows.iter().map(edges).max_by_key(Vec::len)?;
        let (first, last) = (*all.first()?, *all.get(EDGES)?);
        let spare = 0.05 * (last - first);
        ((last - first) < 0.5 * (to - from)).then_some([(first - spare).max(from), (last + spare).min(to)])
    }

    /// A net as people read it.
    fn plainly(&self, signal: &str) -> String {
        let bare = signal.strip_prefix("V(").and_then(|s| s.strip_suffix(')')).unwrap_or(signal);
        connected(self.names.get(bare).map_or(bare, |n| n)).into_owned()
    }

    /// The name by which a net is told.
    fn net(&self, signal: &str) -> String {
        let bare = signal.strip_prefix("V(").and_then(|s| s.strip_suffix(')')).unwrap_or(signal);
        self.names.get(bare).cloned().unwrap_or_else(|| bare.to_owned())
    }

    fn show(&mut self, ui: &mut Ui, area: Area, picked: Option<&str>) -> Option<Goal> {
        let mut rest = area;
        let note = match (&self.running, &self.measured) {
            (Some(r), _) => match r.done.load(Ordering::Relaxed) / 10 {
                0 => say!("Working…"),
                n => Said::from(format!("{n} %")),
            },
            (None, Some(m)) if self.answer.is_some() => say!("{} long", with_unit(m.span().1 - m.span().0, "s")),
            _ => Said::default(),
        };
        if ui.closable(rest.cut_top(theme::HEAD_ROW), Command::Measured.name(), &note, "close measured") {
            return Some(Goal::Close);
        }
        if let Some(r) = &self.running {
            ui.done_line(Area::new(area.x, rest.y, area.w, 2.0), r.done.load(Ordering::Relaxed) as f32 / 1000.0);
        }
        rest.cut_top(1.0);
        let left = rest.cut_left(TOLD.min(rest.w * 0.45));
        ui.fill(rest.cut_left(1.0), 0.0, theme::PANEL_EDGE);
        let answer = self.answer.take();
        let mut goal = None;
        ui.scrolled("measured told", left, |ui, at| {
            let mut y = at.y + GAP;
            self.told_of(ui, at, &mut y, answer.as_ref(), picked, &mut goal);
            y - at.y
        });
        let right = rest.inset(12.0, 8.0);
        if let (Some(answer), true) = (&answer, right.w > 80.0 && right.h > 40.0) {
            ui.clipped(rest, |ui| self.charts(ui, right, answer));
        }
        self.answer = answer;
        goal
    }

    fn told_of(&mut self, ui: &mut Ui, at: Area, y: &mut f32, answer: Option<&Answer>, picked: Option<&str>, goal: &mut Option<Goal>) {
        let Some(measured) = self.measured.clone() else {
            says(ui, at, y, say!("Save what your oscilloscope or logic analyser shows as a CSV file, and drop it here. It is laid over the simulation by itself."), theme::QUIET);
            let button = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
            *y += theme::BUTTON + GAP;
            if ui.main_button(say!("Open a measurement"), button) {
                *goal = Some(Goal::Choose);
            }
            says(ui, at, y, say!("Files of Rigol, Siglent, Tektronix, Keysight, Rohde & Schwarz, LeCroy, PicoScope, Digilent, Saleae, Hantek, GW Instek and sigrok, other tables with times, VCD and WAV."), theme::FAINT);
            return;
        };
        let name = self.file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        *y += theme::BUTTON + 2.0;
        if ui.side_button("other measurement", row.cut_right(96.0), say!("Open another")) {
            *goal = Some(Goal::Choose);
        }
        ui.text(row, Side::Left, &name, text(theme::BODY, theme::TEXT).medium());
        let whom = if measured.from == "a table" { say!("A table.") } else { say!("From {}.", measured.from) };
        let place = answer.map(|a| a.compared.place()).unwrap_or_default();
        says(ui, at, y, whom.then(Said::from(place), " "), theme::QUIET);
        measured.remarks.iter().for_each(|r| says(ui, at, y, r, theme::WARNING));
        if let Some(why) = self.trouble.as_deref().filter(|_| self.running.is_none()) {
            says(ui, at, y, &format!("{}.", why.trim_end_matches('.')), theme::WARNING);
        }
        if answer.is_some_and(|a| a.is_on) {
            says(ui, at, y, say!("Nothing changes in the circuit, so this is how it is switched on."), theme::QUIET);
        }
        if let Some(short) = answer.and_then(|a| a.short) {
            says(ui, at, y, say!("Only {} were simulated, as more would take too long. The rest is not compared.", with_unit(short, "s")), theme::WARNING);
        }
        if let Some(a) = answer.filter(|a| !a.causes.is_empty()) {
            head(ui, at, y, say!("What would explain it best"));
            for c in &a.causes {
                says(ui, at, y, say!("{}. Then {} % of the difference is left.", c.text.replace(" at /", " at "), three(100.0 * c.leaves)), theme::TEXT);
                *y -= GAP - 2.0;
            }
            *y += GAP;
        }
        for (i, c) in measured.channels.iter().enumerate() {
            let row = answer.and_then(|a| a.compared.rows.iter().find(|r| r.channel == i));
            let signal = row.and_then(|r| Some(answer?.signals[r.signal].name.clone()));
            let mut line = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
            *y += theme::BUTTON + 2.0;
            let button = line.cut_right((0.6 * line.w).min(170.0));
            ui.text(line, Side::Left, &c.name, text(theme::BODY, theme::TEXT).semibold());
            let words = match &signal {
                Some(s) => say!("At {}", self.plainly(s)),
                None if answer.is_none() && self.running.is_some() => say!("Is looked for…"),
                None => say!("Say where it was"),
            };
            let is_open = self.chooses.as_ref() == Some(&c.name);
            if ui.side_button(&format!("place of {}", c.name), button, &words) {
                self.chooses = (!is_open).then(|| c.name.clone());
            }
            if self.chooses.as_ref() == Some(&c.name) {
                self.places(ui, at, y, &c.name, answer, picked);
            }
            let (Some(row), Some(answer)) = (row, answer) else {
                if answer.is_some() {
                    match moves(&c.curve) {
                        true => says(ui, at, y, say!("It fits no signal of the simulation."), theme::WARNING),
                        false => says(ui, at, y, say!("A steady voltage could be at many places, so say where it was."), theme::QUIET),
                    }
                }
                continue;
            };
            let numbers = answer.compared.numbers(row, c.unit);
            if !numbers.is_empty() {
                let mut line = Area::new(at.x, *y, at.w, STEP).inset(14.0, 0.0);
                *y += STEP;
                line.cut_left(line.w * 0.34);
                ui.text(line.cut_left(line.w / 2.0), Side::Left, say!("Measured"), small(theme::QUIET));
                ui.text(line, Side::Left, say!("Simulated"), small(theme::QUIET));
            }
            for (what, a, b, is_same) in numbers {
                let mut line = Area::new(at.x, *y, at.w, STEP).inset(14.0, 0.0);
                *y += STEP;
                ui.text(line.cut_left(line.w * 0.34), Side::Left, what, small(theme::QUIET));
                let own = if is_same { small(theme::TEXT) } else { small(theme::WARNING).semibold() };
                ui.text(line.cut_left(line.w / 2.0), Side::Left, &a, own);
                ui.text(line, Side::Left, &b, small(theme::TEXT));
            }
            *y += 4.0;
            if let Some((mean, most, t)) = row.apart {
                let mut line = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
                *y += theme::BUTTON + 4.0;
                let to = line.cut_right(74.0);
                if ui.side_button(&format!("worst of {}", c.name), to, say!("Show it")) {
                    self.go_to(t, answer, row);
                }
                ui.text(line, Side::Left, &say!("{} apart, {} at most", with_unit(mean, "V"), with_unit(most.abs(), "V")), small(theme::QUIET));
            }
            for (i, r) in row.reasons.iter().enumerate() {
                // A command says nothing to who is in the window.
                let text = r.text.replace("`ecad first`", "“Board bring-up”");
                let words = if i == 0 { say!("Likely: {}", text) } else { Said::from(text) };
                says(ui, at, y, words, theme::TEXT);
            }
            *y += GAP;
        }
        for (i, s) in answer.iter().flat_map(|a| a.compared.buses.iter().enumerate()) {
            let lines: Vec<&str> = s.bus.lines.iter().map(|l| measured.channels[*l].name.as_str()).collect();
            head(ui, at, y, say!("{} at {}, {}", s.bus.name(), lines.join(", "), s.bus.says));
            says(ui, at, y, &s.beside, if s.is_same { theme::QUIET } else { theme::WARNING });
            let told = s.bus.told();
            let few = if self.is_all { told.len() } else { FEW };
            let Some(fit) = answer.map(|a| &a.compared.fit) else { continue };
            for (k, (t, words)) in told.iter().take(few).enumerate() {
                let line = Area::new(at.x, *y, at.w, STEP + 2.0);
                *y += STEP + 2.0;
                if !ui.is_in_view(line) {
                    continue;
                }
                let r = ui.sense(id(("said", i, k)), line);
                if r.hovered {
                    ui.fill(line, 0.0, theme::HOVER);
                }
                let mut inner = line.inset(14.0, 0.0);
                let t = fit.shift + fit.pace * t;
                ui.text(inner.cut_left(74.0), Side::Left, &with_unit(t, "s"), small(theme::QUIET));
                ui.text(inner, Side::Left, words, small(theme::TEXT));
                if r.clicked {
                    let end = s.bus.words.iter().map(|w| fit.shift + fit.pace * w.to).find(|e| *e > t).unwrap_or(t);
                    self.see(t, (end - t).max(1e-9) * 4.0);
                }
            }
            if told.len() > few {
                let button = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
                *y += theme::BUTTON;
                if ui.side_button("all said", button, &say!("Show all {}", told.len())) {
                    self.is_all = true;
                }
            }
            *y += GAP;
        }
    }

    /// Nets for a channel: the one that is selected, and some that do something.
    fn places(&mut self, ui: &mut Ui, at: Area, y: &mut f32, channel: &str, answer: Option<&Answer>, picked: Option<&str>) {
        let mut all: Vec<(Said, Option<String>)> = Vec::new();
        match picked {
            Some(net) => all.push((say!("{}, which is selected", connected(net)), Some(net.to_owned()))),
            None => says(ui, at, y, say!("Click the track, the pad or the wire that the tip was on. Or choose one of these:"), theme::QUIET),
        }
        if self.told.iter().any(|t| t.0 == channel) {
            all.push((say!("Find it by itself"), None));
        }
        let signals = answer.iter().flat_map(|a| &a.signals).filter(|s| moves(&s.curve) && !s.name.contains("Net-"));
        all.extend(signals.take(NETS).map(|s| (self.plainly(&s.name).into(), Some(self.net(&s.name)))));
        for (i, (words, net)) in all.into_iter().enumerate() {
            let line = Area::new(at.x, *y, at.w, theme::ROW);
            *y += theme::ROW;
            let r = ui.sense(id(("net for", channel, i)), line);
            if r.hovered {
                ui.fill(line, 0.0, theme::HOVER);
            }
            ui.text(line.inset(26.0, 0.0), Side::Left, &words, small(theme::TEXT));
            if r.clicked {
                self.told.retain(|t| t.0 != channel);
                self.told.extend(net.map(|n| (channel.to_owned(), n)));
                self.chooses = None;
            }
        }
        *y += GAP;
    }

    fn see(&mut self, middle: f64, wide: f64) {
        let Some(along) = &mut self.along else { return };
        let [a, b] = along.whole;
        let wide = wide.min(b - a);
        let from = (middle - wide / 2.0).clamp(a, b - wide);
        along.seen = [from, from + wide];
    }

    /// Goes to a place, as close as its signal is quick.
    fn go_to(&mut self, t: f64, answer: &Answer, row: &Row) {
        let whole = answer.compared.along.1 - answer.compared.along.0;
        let edge = row.real.rise.or(row.real.fall).map(|e| 30.0 * e);
        let beat = row.real.beat.map(|b| 4.0 / b.0);
        self.see(t, edge.into_iter().chain(beat).fold(whole / 10.0, f64::min).max(whole * 1e-5));
    }

    fn charts(&mut self, ui: &mut Ui, area: Area, answer: &Answer) {
        let (Some(measured), Some(mut along)) = (self.measured.clone(), self.along) else { return };
        let rows = &answer.compared.rows;
        let fit = &answer.compared.fit;
        let mut area = area;
        let mut top = area.cut_top(STEP + 2.0);
        if along.seen != along.whole && ui.button("measured whole", top.cut_right(74.0), say!("Show all"), false) {
            along.seen = along.whole;
        }
        let axis = self.here.map(|t| with_unit(t, "s"));
        if let Some(axis) = &axis {
            let used = ui.text(top, Side::Right, axis, small(theme::TEXT));
            top.cut_right(used + GAP);
        }
        for (words, color) in [(say!("Measured"), theme::TEXT), (say!("Simulated"), green())] {
            let line = top.cut_left(22.0);
            ui.fill(Area::new(line.x, line.y + line.h / 2.0 - 1.0, 16.0, 2.0), 0.0, color);
            let used = ui.text(top, Side::Left, words, small(theme::TEXT));
            top.cut_left(used + 16.0);
        }
        area.cut_top(4.0);
        // What was said lies above the curves, where they are.
        for s in &answer.compared.buses {
            let mut lane = area.cut_top(LANE);
            area.cut_top(4.0);
            ui.text(lane.cut_left(52.0), Side::Right, s.bus.name().split(' ').next().unwrap_or_default(), small(theme::QUIET));
            lane.cut_left(6.0);
            let at = |t: f64| lane.x + lane.w * ((fit.shift + fit.pace * t - along.seen[0]) / (along.seen[1] - along.seen[0])) as f32;
            ui.clipped(lane, |ui| {
                let first = s.bus.words.partition_point(|w| at(w.to) < lane.x);
                let mut last = f32::NEG_INFINITY;
                for w in s.bus.words[first..].iter().take_while(|w| at(w.from) < lane.right()) {
                    let (a, b) = (at(w.from).max(lane.x), at(w.to).min(lane.right()));
                    // Many in one point are one.
                    if b - last < 1.5 {
                        continue;
                    }
                    last = b;
                    let place = Area::new(a, lane.y + 1.0, (b - a).max(1.5), lane.h - 2.0);
                    ui.fill(place, theme::SMALL_RADIUS.min(place.w / 2.0), theme::PRESSED);
                    if place.w > 28.0 {
                        ui.text(place.inset(3.0, 0.0), Side::Center, &w.text, small(theme::TEXT));
                    }
                }
            });
        }
        if rows.is_empty() {
            return;
        }
        let wide = area.w.max(100.0) as usize;
        let [from, to] = along.seen;
        if self.drawn.as_ref().is_none_or(|d| (d.0, d.1) != (along.seen, wide)) {
            let all = rows.iter().zip(&fit.pairs).map(|(r, pair)| {
                let channel = &measured.channels[r.channel];
                let (gain, add) = drawn_as(pair, channel.unit);
                let back = |t: f64| (t - fit.shift) / fit.pace;
                let own = channel.curve.drawn(back(from), back(to), wide).into_iter().map(|[t, v]| [fit.shift + fit.pace * t, gain * v + add]);
                (own.collect(), answer.signals[r.signal].curve.drawn(from, to, wide))
            });
            self.drawn = Some((along.seen, wide, all.collect()));
        }
        let Some((_, _, drawn)) = &self.drawn else { return };
        let fits = ((area.h + GAP) / (LOW + GAP)).floor().max(1.0) as usize;
        let h = ((area.h + GAP) / rows.len().min(fits) as f32 - GAP).max(60.0);
        let before = self.here;
        let mut here = None;
        ui.scrolled("measured plots", Area { h: area.h + 4.0, ..area }, |ui, at| {
            for (i, (row, (real, ideal))) in rows.iter().zip(drawn).enumerate() {
                let place = Area::new(at.x, at.y + i as f32 * (h + GAP), at.w - if rows.len() > fits { 12.0 } else { 0.0 }, h);
                let channel = &measured.channels[row.channel];
                let split = |all: &[[f64; 2]]| (all.iter().map(|p| p[0]).collect::<Vec<_>>(), all.iter().map(|p| p[1]).collect::<Vec<_>>());
                let ((rx, ry), (sx, sy)) = (split(real), split(ideal));
                let trace = |color, width, x, y| Trace { color, width, x, y, band: &[], end: None };
                let traces = [trace(green(), 1.5, &sx, sy), trace(theme::TEXT, 1.5, &rx, ry)];
                let unit = if channel.unit == ecad_measured::Unit::Amperes { Unit::AMPERE } else { Unit::VOLT };
                let mut words = say!("{} at {}", channel.name, self.plainly(&answer.signals[row.signal].name));
                if let Some(t) = before.filter(|_| i < fits || rows.len() <= fits) {
                    let read = |t: &Trace, p| chart::at(t.x, &t.y, p, false).map_or(String::new(), |v| unit.write(v));
                    words = say!("{words}, measured {}, simulated {}", read(&traces[1], t), read(&traces[0], t));
                }
                let up = chart::heights(unit, &along, &traces, chart::Scale::default());
                here = here.or(chart::chart(ui, place, words.english(), unit, &mut along, &traces, before, up));
            }
            rows.len() as f32 * (h + GAP) - GAP
        });
        if here != before {
            // The numbers above are drawn again.
            ui.moving = true;
        }
        self.here = here;
        self.along = Some(along);
    }
}

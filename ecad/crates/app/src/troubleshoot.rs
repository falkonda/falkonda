//! "Troubleshoot": a real board doesn't work, and somebody has a multimeter. The panel asks for one measurement at a time,
//! always the one that tells the most, marks both tips on the board, and names the likeliest faults.

use ecad_say::{Said, say};
use crate::app::{App, Command};
use crate::document::{Document, Target};
use crate::input::Key;
use crate::line::Line;
use crate::switch_on::{GAP, STEP, capital, tips_in_words};
use crate::theme;
use crate::ui::{Area, Side, Ui, id, text};
use ecad_bench::{Hidden, Hunt, Outcome, Seen, Take, Tips, ohms, reading, three};
use ecad_board::Board;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

/// The field for what the meter shows.
const FIELD: f32 = 110.0;
/// Suspects that are shown.
const FEW: usize = 5;
/// Less than this isn't worth naming.
const FAINT: f64 = 0.01;

/// What doesn't work. By name, as a change of the board may number its parts anew.
#[derive(Clone, PartialEq, Debug)]
enum Told {
    Nothing,
    Fails(String),
    /// Nobody knows.
    Little,
}

/// How far the simulation is: faults done, and all.
type Done = Arc<[AtomicUsize; 2]>;

#[derive(Default)]
pub struct Troubleshoot {
    pub open: bool,
    hunt: Option<Arc<Hunt>>,
    trouble: Option<Said>,
    seen: Weak<Board>,
    running: Option<(Receiver<Result<Hunt, String>>, Done)>,
    told: Option<Told>,
    /// What the meter showed, and what was left out, by the titles of the places.
    read: Vec<(String, f64)>,
    skips: Vec<String>,
    /// A place that is measured once more.
    again: Option<usize>,
    now: Option<Outcome>,
    typing: Option<Line>,
    /// What was typed made no sense.
    is_odd: bool,
    /// The place that the view was moved to.
    shown: Option<usize>,
    hiding: Option<Receiver<Result<Hidden, String>>>,
    /// To practise: the fault that is hidden in the board.
    hidden: Option<Hidden>,
    is_shown: bool,
}

enum Pressed {
    Close,
    Part(u32),
    Practise,
}

impl Troubleshoot {
    pub fn hunt(&self) -> Option<&Hunt> {
        self.hunt.as_deref()
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some() || self.hiding.is_some()
    }

    pub(crate) fn is_typing(&self) -> bool {
        self.open && self.typing.is_some()
    }

    pub fn readings_count(&self) -> usize {
        self.read.len()
    }

    pub fn outcome(&self) -> Option<&Outcome> {
        self.now.as_ref()
    }

    pub fn hidden(&self) -> Option<&Hidden> {
        self.hidden.as_ref()
    }

    /// The place that is asked for, by its place in [`Hunt::places`].
    pub fn asks(&self) -> Option<usize> {
        self.told.as_ref()?;
        self.again.or(self.now.as_ref()?.next)
    }

    /// Where the tips of the meter go now.
    pub fn tips(&self) -> Option<Tips> {
        Some(self.hunt.as_ref()?.places.get(self.asks()?)?.tips)
    }

    fn seen(&self, board: &Board) -> Vec<Seen> {
        match &self.told {
            Some(Told::Nothing) => vec![Seen::Nothing],
            Some(Told::Fails(name)) => {
                let part = board.footprints.iter().position(|f| f.reference() == name);
                part.map(|p| Seen::Fails(p as u32)).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    /// What was read, by the places of the hunt.
    fn readings(&self, hunt: &Hunt) -> Vec<(usize, f64)> {
        let place = |title: &str| hunt.places.iter().position(|p| p.title == title);
        self.read.iter().filter_map(|r| Some((place(&r.0)?, r.1))).collect()
    }

    /// Thinks again after something new is known.
    fn think(&mut self, board: &Board) {
        self.typing = None;
        self.is_odd = false;
        self.now = None;
        let (Some(hunt), Some(_)) = (self.hunt.clone(), &self.told) else { return };
        let skips: Vec<usize> = self.skips.iter().filter_map(|t| hunt.places.iter().position(|p| p.title == *t)).collect();
        self.now = Some(hunt.judge(&self.seen(board), &self.readings(&hunt), &skips));
        self.ready();
    }

    /// Lays the field open for the next reading.
    fn ready(&mut self) {
        self.is_odd = false;
        self.typing = self.asks().map(|place| Line::new(self.practised(place).unwrap_or_default()));
    }

    /// What the meter would show, if one only practises.
    fn practised(&self, place: usize) -> Option<String> {
        let hunt = self.hunt.as_ref()?;
        let value = self.hidden.as_ref()?.read(hunt, place, self.read.len(), None);
        Some(match hunt.places[place].take {
            Take::Volts(_) => three(value),
            Take::Diode(_) | Take::Clamp(_) if value > 2.9 => "OL".to_owned(),
            Take::Diode(_) | Take::Clamp(_) => three(value.max(0.0)),
            _ => ohms(value).replace([' ', 'Ω'], ""),
        })
    }

    fn start_over(&mut self) {
        *self = Troubleshoot { open: self.open, hunt: self.hunt.take(), seen: std::mem::take(&mut self.seen), ..Troubleshoot::default() };
    }

    /// Takes what was typed as what the meter shows.
    fn settle(&mut self, board: &Board) {
        let (Some(line), Some(hunt), Some(place)) = (&self.typing, &self.hunt, self.asks()) else { return };
        let at = &hunt.places[place];
        let Some(value) = reading(line.text(), at.take) else {
            self.is_odd = !line.text().trim().is_empty();
            return;
        };
        let title = at.title.clone();
        // Who measures again by themselves knows that the first was wrong. Else both count.
        if self.again.is_some() {
            self.read.retain(|r| r.0 != title);
        }
        self.read.push((title, value));
        self.again = None;
        self.think(board);
    }

    fn skip(&mut self, board: &Board) {
        let (Some(hunt), Some(place)) = (&self.hunt, self.asks()) else { return };
        self.skips.push(hunt.places[place].title.clone());
        self.again = None;
        self.think(board);
    }

    fn hear(&mut self, ui: &mut Ui, board: &Board) {
        if self.typing.is_none() || ui.blocked {
            return;
        }
        let typed = std::mem::take(&mut ui.input.text);
        if let Some(line) = self.typing.as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
            self.is_odd = false;
        }
        for key in std::mem::take(&mut ui.input.keys) {
            match (key, &mut self.typing) {
                (Key::Escape, _) => self.typing = None,
                (Key::Enter | Key::Tab, _) => self.settle(board),
                (key, Some(line)) => {
                    line.key(key, ui.input.mods);
                }
                _ => {}
            }
        }
    }
}

impl App {
    pub(crate) fn troubleshoot_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.troubleshoot.open = !self.troubleshoot.open;
        self.troubleshoot.typing = None;
        self.troubleshoot.shown = None;
        if self.troubleshoot.open {
            self.close_beside(Command::Troubleshoot);
            self.troubleshoot.ready();
        }
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_troubleshoot(&self) -> bool {
        self.troubleshoot.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    pub(crate) fn forget_troubleshoot(&mut self) {
        self.troubleshoot = Troubleshoot { open: self.troubleshoot.open, ..Troubleshoot::default() };
    }

    /// Breaks the board in the background, if it has changed.
    pub(crate) fn look_at_troubleshoot(&mut self) {
        if !self.shows_troubleshoot() {
            return;
        }
        let Some(doc) = &self.doc else { return };
        let stopped = || say!("the simulation stopped because of a fault in this program");
        match self.troubleshoot.running.as_ref().map(|r| r.0.try_recv()) {
            Some(Err(TryRecvError::Empty)) => return,
            Some(Err(TryRecvError::Disconnected)) => {
                self.troubleshoot.running = None;
                (self.troubleshoot.hunt, self.troubleshoot.trouble) = (None, Some(stopped()));
            }
            Some(Ok(answer)) => {
                self.troubleshoot.running = None;
                (self.troubleshoot.hunt, self.troubleshoot.trouble) = match answer {
                    Ok(hunt) => (Some(Arc::new(hunt)), None),
                    Err(trouble) => (None, Some(Said::from(trouble))),
                };
                self.troubleshoot.again = None;
                self.troubleshoot.think(&doc.board);
            }
            None => {}
        }
        match self.troubleshoot.hiding.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) => return,
            Some(Err(TryRecvError::Disconnected)) => {
                self.troubleshoot.hiding = None;
                self.troubleshoot.trouble = Some(stopped());
            }
            Some(Ok(Err(trouble))) => {
                self.troubleshoot.hiding = None;
                self.troubleshoot.trouble = Some(Said::from(trouble));
            }
            Some(Ok(Ok(hidden))) => {
                self.troubleshoot.start_over();
                self.troubleshoot.told = Some(match hidden.seen {
                    Some(Seen::Nothing) => Told::Nothing,
                    Some(Seen::Fails(p)) => Told::Fails(doc.board.footprints[p as usize].reference().to_owned()),
                    _ => Told::Little,
                });
                self.troubleshoot.hidden = Some(hidden);
                self.troubleshoot.think(&doc.board);
            }
            None => {}
        }
        let is_same = std::ptr::eq(self.troubleshoot.seen.as_ptr(), Arc::as_ptr(&doc.board));
        if is_same || self.moving.is_some() || self.copper_is_coming() || self.auto.is_busy() {
            return;
        }
        // One measures on the board while it lies on the table.
        let settings = ecad_bench::Settings { case: None, ..self.power.settings(doc) };
        let design = self.drawing();
        let board = doc.board.clone();
        let (send, running) = channel();
        let wake = self.wake.clone();
        let done: Done = Arc::default();
        let watched = Arc::downgrade(&done);
        // What was hidden belongs to the board as it was.
        if self.troubleshoot.hidden.is_some() {
            self.troubleshoot.start_over();
        }
        self.troubleshoot.seen = Arc::downgrade(&board);
        self.troubleshoot.running = Some((running, done));
        self.compute.pool.spawn(move || {
            let own = Board::clone(&board);
            drop(board);
            // Once nobody waits for it, it ends.
            let goes_on = |now: usize, all: usize| {
                let Some(done) = watched.upgrade() else { return false };
                done[0].store(now, Ordering::Relaxed);
                done[1].store(all, Ordering::Relaxed);
                true
            };
            if send.send(Hunt::of(own, design.as_ref(), &settings, &goes_on)).is_ok() {
                wake();
            }
        });
    }

    /// Hides a fault in the board, to practise.
    fn hide_fault(&mut self) {
        let (Some(doc), Some(hunt)) = (&self.doc, self.troubleshoot.hunt.clone()) else { return };
        let settings = ecad_bench::Settings { case: None, ..self.power.settings(doc) };
        let design = self.drawing();
        let board = doc.board.clone();
        let (send, hiding) = channel();
        let wake = self.wake.clone();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_millis() as u64);
        self.troubleshoot.hiding = Some(hiding);
        self.compute.pool.spawn(move || {
            let own = Board::clone(&board);
            drop(board);
            let hidden = hunt.hide(&own, design.as_ref(), &settings, 1, seed);
            let hidden = hidden.and_then(|mut all| all.pop().ok_or_else(|| "no fault could be hidden in this board".to_owned()));
            if send.send(hidden).is_ok() {
                wake();
            }
        });
    }

    pub(crate) fn show_troubleshoot(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_troubleshoot() {
            return;
        }
        self.dock(area);
        let mut own = std::mem::take(&mut self.troubleshoot);
        let pressed = self.doc.as_ref().and_then(|doc| own.show(&mut self.ui, area, doc));
        self.troubleshoot = own;
        match pressed {
            Some(Pressed::Close) => self.troubleshoot_or_not(),
            Some(Pressed::Part(part)) => self.go_to_warm(Target::Part(part)),
            Some(Pressed::Practise) => self.hide_fault(),
            None => {}
        }
        if self.troubleshoot.shown != self.troubleshoot.asks() && !self.in_space() {
            self.troubleshoot.shown = self.troubleshoot.asks();
            if let Some(tips) = self.troubleshoot.tips() {
                self.fly_to_tips(tips);
            }
        }
    }
}

/// A reading with its unit, as a meter shows it.
fn shown(take: Take, value: f64) -> String {
    match take {
        Take::Volts(_) => format!("{} V", three(value)),
        Take::Diode(_) | Take::Clamp(_) if value > 2.9 => "OL".to_owned(),
        Take::Diode(_) | Take::Clamp(_) => format!("{} V", three(value.max(0.0))),
        _ => ohms(value),
    }
}

fn paragraph(ui: &mut Ui, at: Area, y: &mut f32, words: impl ecad_say::Say, style: crate::ui::TextStyle) {
    *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), words, STEP, style);
}

/// A head inside the panel, with a line above it.
fn part_head(ui: &mut Ui, at: Area, y: &mut f32, words: Said) {
    *y += GAP;
    ui.fill(Area::new(at.x - 14.0, *y, at.w + 28.0, 1.0), 0.0, theme::PANEL_EDGE);
    *y += GAP;
    ui.text(Area::new(at.x, *y, at.w, STEP), Side::Left, words, text(theme::BODY, theme::TEXT).medium());
    *y += STEP + 4.0;
}

fn wide(ui: &mut Ui, words: &Said) -> f32 {
    ui.width(words, text(theme::BODY, theme::TEXT).medium()) + 28.0
}

impl Troubleshoot {
    fn show(&mut self, ui: &mut Ui, area: Area, doc: &Document) -> Option<Pressed> {
        let mut pressed = None;
        let mut rest = area;
        let note = if self.now.is_some() { say!("{} measured", self.read.len()) } else { Said::default() };
        if ui.closable(rest.cut_top(theme::HEAD_ROW), Command::Troubleshoot.name(), &note, "close troubleshoot") {
            pressed = Some(Pressed::Close);
        }
        self.hear(ui, &doc.board);
        let hunt = self.hunt.clone();
        ui.scrolled("troubleshoot", rest, |ui, at| {
            let inner = at.inset(14.0, 0.0);
            let mut y = at.y + GAP;
            let small = text(theme::SMALL, theme::QUIET);
            if let Some(trouble) = &self.trouble {
                paragraph(ui, inner, &mut y, trouble.clone().sentence(), small);
                y += GAP;
            }
            let Some(hunt) = hunt.as_deref() else {
                if let Some((_, done)) = &self.running {
                    paragraph(ui, inner, &mut y, say!("Breaking every part and every joint once in the simulation, to know what your meter would show. Large boards take up to two minutes."), small);
                    let [now, all] = [0, 1].map(|i| done[i].load(Ordering::Relaxed));
                    if all > 0 {
                        y += GAP;
                        ui.done_line(Area::new(inner.x, y, inner.w, 2.0), now as f32 / all as f32);
                        y += GAP;
                        paragraph(ui, inner, &mut y, say!("{now} of {all} faults"), small);
                    }
                }
                return y - at.y;
            };
            if self.told.is_none() {
                self.begin(ui, inner, &mut y, doc, hunt, &mut pressed);
                return y - at.y;
            }
            self.about(ui, inner, &mut y, doc);
            let Some(now) = self.now.clone() else { return y - at.y };
            if now.is_found && self.again.is_none() {
                self.found(ui, inner, &mut y, hunt, &now, &mut pressed);
            }
            self.question(ui, inner, &mut y, doc, hunt, &now);
            self.suspects(ui, inner, &mut y, doc, hunt, &now, &mut pressed);
            self.measured(ui, at, &mut y, doc, hunt, &now);
            if let Some(hidden) = self.hidden.as_ref().filter(|_| !self.is_shown).map(|h| h.entry) {
                let words = say!("Show the hidden fault");
                let w = wide(ui, &words).min(inner.w);
                if ui.side_button("show the hidden fault", Area::new(inner.x, y, w, theme::BUTTON), &words) {
                    self.is_shown = true;
                    pressed = hunt.entries[hidden].parts.first().map(|p| Pressed::Part(*p));
                }
                y += theme::BUTTON + GAP;
            }
            y - at.y
        });
        pressed
    }

    /// What to know before, and the first question: what doesn't work?
    fn begin(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, hunt: &Hunt, pressed: &mut Option<Pressed>) {
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), say!("What doesn't work?"), 21.0, text(theme::TITLE, theme::TEXT).medium()) + 4.0;
        let picked = doc.selection.iter().find_map(|t| match t {
            Target::Part(p) if hunt.can_fail.contains(p) => Some(*p),
            _ => None,
        });
        let name = |p: u32| doc.board.footprints[p as usize].reference().to_owned();
        let mut told = None;
        if let Some(p) = picked {
            let words = say!("{} doesn't work", name(p));
            let w = wide(ui, &words).min(at.w);
            if ui.main_button(words, Area::new(at.x, *y, w, theme::BUTTON)) {
                told = Some(Told::Fails(name(p)));
            }
            *y += theme::BUTTON + GAP;
        } else {
            paragraph(ui, at, y, say!("Click a part on the board that doesn't do its job: a chip, a light, a plug or a switch."), body);
            *y += GAP;
        }
        for (words, choice) in [(say!("Nothing works at all"), Told::Nothing), (say!("I don't know"), Told::Little)] {
            let w = wide(ui, &words).min(at.w);
            if ui.side_button(words.english(), Area::new(at.x, *y, w, theme::BUTTON), &words) {
                told = Some(choice);
            }
            *y += theme::BUTTON + 6.0;
        }
        *y += GAP;
        paragraph(ui, at, y, say!("All you need is a multimeter. You are asked for one measurement at a time, always the one that tells the most."), small);
        part_head(ui, at, y, say!("Before you begin"));
        for caution in &hunt.cautions {
            ui.text(Area::new(at.x, *y, 14.0, STEP), Side::Left, "!", text(theme::BODY, theme::WARNING).medium());
            *y += ui.paragraph(Area::new(at.x + 14.0, *y, at.w - 14.0, 1e4), caution, STEP, body) + GAP;
        }
        if hunt.is_cold {
            paragraph(ui, at, y, say!("This board is made for the mains. You only measure while it is unplugged."), body);
            *y += GAP;
        }
        part_head(ui, at, y, say!("No broken board at hand?"));
        paragraph(ui, at, y, say!("Falkonda hides a fault in this board by chance and plays your meter. You find it."), small);
        *y += GAP;
        if self.hiding.is_some() {
            paragraph(ui, at, y, say!("Hiding a fault…"), body);
            *y += GAP;
        } else {
            let words = say!("Practise");
            let w = wide(ui, &words);
            if ui.side_button("practise", Area::new(at.x, *y, w, theme::BUTTON), &words) {
                *pressed = Some(Pressed::Practise);
            }
            *y += theme::BUTTON + GAP;
        }
        if told.is_some() {
            self.told = told;
            self.think(&doc.board);
        }
    }

    /// What is being looked for, and the way back.
    fn about(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document) {
        let mut row = Area::new(at.x, *y, at.w, theme::BUTTON);
        *y += theme::BUTTON + GAP;
        let words = say!("Start over");
        let w = wide(ui, &words);
        let is_over = ui.side_button("troubleshoot anew", row.cut_right(w), &words);
        let told = match &self.told {
            Some(Told::Nothing) => say!("Nothing works"),
            Some(Told::Fails(name)) => say!("{name} doesn't work"),
            _ => say!("Something doesn't work"),
        };
        let told = if self.hidden.is_some() { say!("Practice: {told}") } else { told };
        ui.text(row, Side::Left, told, text(theme::BODY, theme::QUIET));
        if is_over {
            self.start_over();
            self.think(&doc.board);
        }
    }

    fn found(&self, ui: &mut Ui, at: Area, y: &mut f32, hunt: &Hunt, now: &Outcome, pressed: &mut Option<Pressed>) {
        let Some(line) = now.lines.first() else { return };
        let Some(&first) = line.entries.first() else { return };
        let (body, entry) = (text(theme::BODY, theme::TEXT), &hunt.entries[first]);
        *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), say!("Found it"), 21.0, text(theme::TITLE, theme::TEXT).medium()) + 4.0;
        paragraph(ui, at, y, &format!("{}.", capital(&entry.says)), body.medium());
        *y += 4.0;
        for other in line.entries[1..].iter().take(2) {
            paragraph(ui, at, y, &format!("Or {}.", hunt.entries[*other].says), body);
            *y += 4.0;
        }
        paragraph(ui, at, y, &entry.cure, body);
        *y += GAP;
        if let Some(&part) = entry.parts.first() {
            let words = say!("Show it");
            let w = wide(ui, &words);
            if ui.main_button(words, Area::new(at.x, *y, w, theme::BUTTON)) {
                *pressed = Some(Pressed::Part(part));
            }
            *y += theme::BUTTON + GAP;
        }
        if now.next.is_some() {
            *y += GAP;
            paragraph(ui, at, y, say!("Want to be sure before you take it off? One more measurement:"), text(theme::SMALL, theme::QUIET));
            *y += GAP;
        }
    }

    /// Where to measure next, and the field for it.
    fn question(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, hunt: &Hunt, now: &Outcome) {
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        let Some(asked) = self.asks() else {
            if !now.is_found {
                paragraph(ui, at, y, say!("No other measurement would tell much more. Look at these parts, the first one first."), body);
                *y += GAP;
            }
            return;
        };
        let place = &hunt.places[asked];
        let take = place.take;
        *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), &place.title, 21.0, text(theme::TITLE, theme::TEXT).medium()) + 4.0;
        if self.again.is_none() && self.read.iter().any(|r| r.0 == place.title) {
            paragraph(ui, at, y, say!("Once more, to be sure that the first reading was no slip."), small);
            *y += 4.0;
        }
        // Whether it has power decides what the meter may be set to, so it stands first and is never missed.
        if take.has_power() {
            paragraph(ui, at, y, say!("Power on, meter on direct volts."), body.medium());
            // How to give it power is said once, when it comes on.
            let was_on = self.readings(hunt).last().is_some_and(|r| hunt.places[r.0].take.has_power());
            for feed in hunt.feeds.iter().filter(|_| !was_on) {
                *y += 4.0;
                paragraph(ui, at, y, feed, body);
            }
        } else {
            paragraph(ui, at, y, say!("Power off, and the plug pulled."), body.medium());
            let words = match take {
                Take::Joint(_) => say!("Meter on ohms (Ω). Press the tips on the legs themselves, not on the solder."),
                Take::Diode(_) | Take::Clamp(_) => say!("Meter on the range for diodes. OL means that nothing conducts."),
                _ => say!("Meter on ohms (Ω). Wait until the value stands still."),
            };
            paragraph(ui, at, y, words, body);
        }
        *y += GAP;
        tips_in_words(ui, at, y, doc, &place.tips);
        if let Some((low, high)) = hunt.range(asked) {
            let mut row = Area::new(at.x, *y, at.w, STEP);
            *y += STEP + GAP;
            let (low, high) = (shown(take, low), shown(take, high));
            let words = if low == high { Said::from(low) } else { say!("{low} to {high}") };
            let w = ui.width(&words, body.medium()) + 4.0;
            ui.text(row.cut_right(w), Side::Right, &words, body.medium());
            ui.text(row, Side::Left, say!("On a good board"), body);
        }
        let mut row = Area::new(at.x, *y, at.w, theme::BUTTON);
        *y += theme::BUTTON + GAP;
        let field = row.cut_right(FIELD);
        ui.text(row, Side::Left, say!("Your meter shows"), body);
        let r = ui.sense(id("meter reads"), field);
        ui.frame(field, theme::SMALL_RADIUS, theme::FIELD, if self.typing.is_some() { ui.light } else { theme::CONTROL });
        let mut inside = field.inset(8.0, 0.0);
        let unit = if matches!(take, Take::Ohms(..) | Take::Joint(_)) { "Ω" } else { "V" };
        ui.text(inside.cut_right(14.0), Side::Right, unit, text(theme::BODY, theme::QUIET));
        match &mut self.typing {
            Some(line) => ui.typed(id("meter reads typed"), inside, line, 20.0, body),
            None if r.clicked => self.ready(),
            None => {}
        }
        let words = match (self.is_odd, unit) {
            (true, _) => Some((say!("Write only what the meter shows, such as 3.3, 120m, 4.7k or OL."), text(theme::SMALL, theme::WARNING))),
            (false, "Ω") if self.hidden.is_none() => Some((say!("With its letter: 4.7k or 1.2M. OL if it shows no value."), small)),
            _ => None,
        };
        if let Some((words, style)) = words {
            paragraph(ui, at, y, words, style);
            *y += GAP;
        }
        let mut row = Area::new(at.x, *y, at.w, theme::BUTTON);
        *y += theme::BUTTON + GAP;
        let is_typed = self.typing.as_ref().is_some_and(|l| !l.text().trim().is_empty());
        // Once it is found, looking there is the main thing.
        let next = say!("Next");
        let w = wide(ui, &next);
        let button = row.cut_left(w);
        let is_main = is_typed && !(now.is_found && self.again.is_none());
        if if is_main { ui.main_button(next, button) } else { ui.side_button("next measurement", button, &next) } {
            self.settle(&doc.board);
            return;
        }
        row.cut_left(8.0);
        if unit == "Ω" || matches!(take, Take::Diode(_) | Take::Clamp(_)) {
            if ui.side_button("it shows OL", row.cut_left(44.0), "OL") {
                self.typing = Some(Line::new("OL".to_owned()));
                self.settle(&doc.board);
                return;
            }
            row.cut_left(8.0);
        }
        let skip = say!("Can't get at it");
        let w = wide(ui, &skip).min(row.w);
        if ui.side_button("can't get at it", row.cut_left(w), &skip) {
            self.skip(&doc.board);
        }
    }

    /// What is likeliest so far. A click shows where it is.
    #[allow(clippy::too_many_arguments)]
    fn suspects(&self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, hunt: &Hunt, now: &Outcome, pressed: &mut Option<Pressed>) {
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        if let Some(hidden) = self.hidden.as_ref().filter(|_| self.is_shown) {
            part_head(ui, at, y, say!("The hidden fault"));
            let more = if hidden.more.is_empty() { String::new() } else { format!(" {}.", capital(&hidden.more)) };
            paragraph(ui, at, y, &format!("{}.{more}", capital(&hunt.entries[hidden.entry].says)), body);
            *y += GAP;
        }
        if self.read.is_empty() && self.told == Some(Told::Little) {
            return;
        }
        part_head(ui, at, y, say!("Likeliest so far"));
        if let Some((part, share)) = hunt.around(now).filter(|_| !self.read.is_empty()) {
            let name = doc.board.footprints[part as usize].reference().to_owned();
            let words = say!("{:.0} % of all that fits is at {name}. Look at each of its joints with a magnifier, and go over them with fresh solder.", 100.0 * share);
            paragraph(ui, at, y, words, body);
            *y += 4.0;
            let words = say!("Show {name}", name = doc.board.footprints[part as usize].reference());
            let w = wide(ui, &words).min(at.w);
            if ui.side_button("show where most is", Area::new(at.x, *y, w, theme::BUTTON), &words) {
                *pressed = Some(Pressed::Part(part));
            }
            *y += theme::BUTTON + GAP;
        }
        let skip = usize::from(now.is_found && self.again.is_none());
        let lines: Vec<_> = now.lines.iter().skip(skip).filter(|l| l.share >= FAINT).take(FEW).collect();
        if lines.is_empty() {
            let words = if skip > 0 { say!("Nothing else fits.") } else { say!("Still too many would fit. Go on measuring.") };
            paragraph(ui, at, y, words, small);
            *y += GAP;
        }
        for (n, line) in lines.into_iter().enumerate() {
            let Some(entry) = line.entries.first().map(|e| &hunt.entries[*e]) else { continue };
            let words = format!("{}.", capital(&entry.says));
            let share = format!("{:.0} %", 100.0 * line.share);
            let w = at.w - 44.0;
            let h = ui.wrapped(&words, w, 8, body).len() as f32 * STEP + 6.0;
            let area = Area::new(at.x, *y, at.w, h);
            let r = ui.sense(id(("troubleshoot suspect", n)), area);
            if r.hovered {
                ui.fill(Area { x: at.x - 14.0, w: at.w + 28.0, ..area }, 0.0, theme::HOVER);
            }
            ui.paragraph(Area { w, ..area.inset(0.0, 3.0) }, &words, STEP, body);
            ui.text(Area::new(at.x + w, *y + 3.0, 44.0, STEP), Side::Right, &share, small);
            if let Some(part) = entry.parts.first().filter(|_| r.clicked) {
                *pressed = Some(Pressed::Part(*part));
            }
            *y += h;
        }
    }

    /// What was measured. A click measures it again.
    fn measured(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, hunt: &Hunt, now: &Outcome) {
        if self.read.is_empty() && self.skips.is_empty() {
            return;
        }
        let inner = at.inset(14.0, 0.0);
        part_head(ui, inner, y, say!("Measured"));
        let read = self.readings(hunt);
        let mut again = None;
        for (i, &(place, value)) in read.iter().enumerate() {
            let p = &hunt.places[place];
            let (mut row, clicked) = crate::power::row(ui, at, y, theme::ROW, ("troubleshoot measured", i));
            let is_doubted = now.doubted.contains(&i);
            let value = shown(p.take, value);
            let style = text(theme::BODY, theme::TEXT).medium();
            let w = ui.width(&value, style) + 8.0;
            ui.text(row.cut_right(w), Side::Right, &value, style);
            if is_doubted {
                ui.text(row.cut_left(12.0), Side::Left, "!", text(theme::BODY, theme::WARNING).medium());
            }
            ui.text(row, Side::Left, &p.title, text(theme::BODY, if self.again == Some(place) { theme::TEXT } else { theme::QUIET }));
            if is_doubted {
                paragraph(ui, inner, y, say!("This doesn't fit the rest. Click it and measure again."), text(theme::SMALL, theme::WARNING));
            }
            if clicked {
                again = Some(place);
            }
        }
        *y += GAP;
        if let Some(place) = again {
            self.again = Some(place);
            self.ready();
        }
        if !self.skips.is_empty() {
            let words = say!("Ask again for what you left out");
            let w = wide(ui, &words).min(inner.w);
            if ui.side_button("ask for what was left out", Area::new(inner.x, *y, w, theme::BUTTON), &words) {
                self.skips.clear();
                self.think(&doc.board);
            }
            *y += theme::BUTTON + GAP;
        }
    }
}

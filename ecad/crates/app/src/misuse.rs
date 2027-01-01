//! "Used the wrong way": what happens at each plug when a battery is turned round, a supply has too many volts or an output
//! lies on ground, and the circuit of a few cents that saves the board. A click draws it into the schematic.

use crate::app::{App, Command};
use crate::around::Outcome;
use crate::broken::names;
use crate::document::{Document, Target};
use crate::icons::Icon;
use crate::power::row;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, text};
use ecad_bench::{Ending, Mishap, Misuses, Offer, Plug, Settings, Tries, three};
use ecad_board::{Board, NetId};
use ecad_geom::Rect;
use ecad_say::{Said, say};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

/// Between lines, and around what belongs together.
const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
/// What is shown around what is picked, in nanometres.
const NEAR: i32 = 8_000_000;
/// Parts that take harm and are named, as long as there are not more.
const NAMES: usize = 12;

/// What a list was worked out for, beside the board.
#[derive(Clone, PartialEq, Debug)]
struct Given {
    volts: Vec<(NetId, f64)>,
    around: f64,
    gives: Option<f64>,
}

/// Ends when it is let go.
struct Running {
    answer: Receiver<Result<Misuses, Said>>,
    /// How many tries are done, and of how many.
    done: Arc<[AtomicUsize; 2]>,
    stop: Arc<AtomicBool>,
    /// The board that it is about, and the names of its parts.
    board: Weak<Board>,
    parts: Vec<String>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct Misuse {
    pub open: bool,
    found: Option<Misuses>,
    trouble: Option<Said>,
    /// The board that the list is about, and the names of its parts, as the list can be older than the board on the screen.
    about: Weak<Board>,
    parts: Vec<String>,
    /// The board that was worked out last, or is.
    board: Weak<Board>,
    given: Option<Given>,
    is_old: bool,
    running: Option<Running>,
    /// The plug that is open, and its mistake.
    picked: Option<usize>,
    line: Option<usize>,
    /// What the view was moved to.
    shown: Option<(usize, Option<usize>)>,
    /// Whether all is shown that was taken for granted.
    is_whole: bool,
    /// The most that a supply outside gives, in amperes, if the person said so.
    gives: Option<f64>,
}

enum Pressed {
    Close,
    Again,
    /// By their places among the offers.
    Draw(Vec<usize>),
    Part(String),
}

impl Misuse {
    pub fn found(&self) -> Option<&Misuses> {
        self.found.as_ref()
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    fn take(&mut self, answer: Result<Misuses, Said>, mut from: Running) {
        let was = self.picked.and_then(|i| Some(self.found.as_ref()?.plugs.get(i)?.part));
        (self.about, self.parts) = (from.board.clone(), std::mem::take(&mut from.parts));
        (self.found, self.trouble) = match answer {
            Ok(found) => (Some(found), None),
            Err(trouble) => (None, Some(trouble)),
        };
        // The same plug stays open. Else the worst one opens, so that one sees at once what a click gives.
        let plugs = self.found.as_ref().map_or(&[][..], |f| &f.plugs);
        let worst = || (0..plugs.len()).filter(|i| self.found.as_ref().and_then(|f| f.worst(*i)).is_some_and(|w| !w.is_well()));
        self.picked = was.and_then(|w| plugs.iter().position(|p| p.part == w)).or_else(|| worst().min_by_key(|i| self.found.as_ref().and_then(|f| f.worst(*i))));
        self.line = self.picked.zip(self.found.as_ref()).and_then(|(p, f)| first_bad(f, p));
        self.shown = self.picked.map(|p| (p, self.line));
    }

    fn name(&self, part: u32) -> &str {
        self.parts.get(part as usize).map_or("", String::as_str)
    }
}

/// The worst mistake at a plug: it opens with the plug, so that one reads at once what dies.
fn first_bad(found: &Misuses, plug: usize) -> Option<usize> {
    found.at(plug).find(|(_, m)| !m.fate.is_well()).map(|(k, _)| k)
}

impl App {
    pub(crate) fn misuse_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.misuse.open = !self.misuse.open;
        if self.misuse.open {
            self.close_beside(Command::Misuse);
        } else if self.misuse.running.take().is_some() {
            // What is only half done is begun anew.
            self.misuse.board = Weak::new();
        }
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_misuse(&self) -> bool {
        self.misuse.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    /// Lets go of another board.
    pub(crate) fn forget_misuse(&mut self) {
        self.misuse = Misuse { open: self.misuse.open, gives: self.misuse.gives, ..Misuse::default() };
    }

    /// Tries all in the background, when the page opens and when one asks for it again.
    pub(crate) fn look_at_misuse(&mut self) {
        if !self.shows_misuse() {
            return;
        }
        let Some(doc) = &self.doc else { return };
        let of = &mut self.misuse;
        match of.running.as_ref().map(|r| r.answer.try_recv()) {
            Some(Err(TryRecvError::Empty)) | None => {}
            Some(answer) => {
                let answer = answer.unwrap_or_else(|_| Err(say!("the simulation stopped because of a fault in this program")));
                if let Some(from) = of.running.take() {
                    of.take(answer, from);
                }
            }
        }
        let settings: Settings = self.power.settings(doc);
        let given = Given { volts: settings.volts.clone(), around: settings.around, gives: of.gives };
        let is_new = of.board.ptr_eq(&Weak::new());
        // It takes a while, so a changed board is only worked out when one asks for it.
        of.is_old = !is_new && (!std::ptr::eq(of.board.as_ptr(), Arc::as_ptr(&doc.board)) || of.given.as_ref() != Some(&given));
        if !is_new || of.running.is_some() || self.moving.is_some() || self.copper_is_coming() || self.auto.is_busy() || self.case_is_coming() {
            return;
        }
        let design = self.drawing();
        let Some(board) = self.doc.as_ref().map(|d| d.board.clone()) else { return };
        let (send, answer) = channel();
        let wake = self.wake.clone();
        let (done, stop): (Arc<[AtomicUsize; 2]>, Arc<AtomicBool>) = Default::default();
        let parts = board.footprints.iter().map(|f| f.reference().to_owned()).collect();
        let running = Running { answer, done: done.clone(), stop: stop.clone(), board: Arc::downgrade(&board), parts };
        let ask = Tries { gives: given.gives, ..Tries::default() };
        let of = &mut self.misuse;
        (of.board, of.given, of.running, of.is_old) = (Arc::downgrade(&board), Some(given), Some(running), false);
        self.compute.pool.spawn(move || {
            let own = Board::clone(&board);
            // Whoever changes the board next need not copy it.
            drop(board);
            let goes_on = |now: usize, all: usize| {
                done[1].store(all, Ordering::Relaxed);
                // The window need not be drawn for each try.
                if done[0].fetch_max(now, Ordering::Relaxed) * 50 / all.max(1) < now * 50 / all.max(1) {
                    wake();
                }
                !stop.load(Ordering::Relaxed)
            };
            if send.send(Misuses::of(own, design.as_ref(), &settings, &ask, &goes_on).map_err(Said::from)).is_ok() {
                wake();
            }
        });
    }

    pub(crate) fn show_misuse(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_misuse() {
            return;
        }
        self.dock(area);
        let has_schematic = self.other.as_ref().is_some_and(|o| o.doc.is_schematic());
        let mut own = std::mem::take(&mut self.misuse);
        let pressed = self.doc.as_ref().and_then(|doc| own.show(&mut self.ui, area, doc, has_schematic));
        self.misuse = own;
        match pressed {
            None => {}
            Some(Pressed::Close) => self.misuse_or_not(),
            Some(Pressed::Again) => (self.misuse.board, self.misuse.running) = (Weak::new(), None),
            Some(Pressed::Part(name)) => {
                let part = self.doc.as_ref().and_then(|d| d.board.footprints.iter().position(|f| f.reference() == name));
                if let Some(part) = part {
                    self.go_to_warm(Target::Part(part as u32));
                }
            }
            Some(Pressed::Draw(offers)) => self.draw_protection(&offers),
        }
        self.go_to_misuse();
    }

    /// Selects the plug that is open, and the parts that take harm from the mistake that is open.
    fn go_to_misuse(&mut self) {
        let of = &self.misuse;
        let now = of.picked.map(|p| (p, of.line));
        // While a changed board is worked out again, the list is still that of the old one, with parts that may be gone.
        let is_other = !self.doc.as_ref().is_some_and(|d| std::ptr::eq(of.about.as_ptr(), Arc::as_ptr(&d.board)));
        if of.shown == now || is_other || self.in_space() {
            return;
        }
        let Some(found) = &of.found else { return };
        let plug = of.picked.and_then(|i| found.plugs.get(i)).map(|p| p.part);
        let harmed = of.line.and_then(|i| found.all.get(i)).map_or(&[][..], |m| &m.harmed);
        let all: Vec<Target> = plug.into_iter().chain(harmed.iter().copied()).map(Target::Part).collect();
        self.misuse.shown = now;
        if all.is_empty() {
            return;
        }
        self.select(all.clone());
        let Some(doc) = &self.doc else { return };
        let place: Rect = doc.bounds_of(&all);
        self.camera.fly(place.grown(NEAR), self.insets(), f64::MAX);
    }

    /// Goes to the schematic, and draws circuits at their plugs in one step.
    fn draw_protection(&mut self, offers: &[usize]) {
        let Some(found) = &self.misuse.found else { return };
        let of = |i: &usize| {
            let offer = found.offers.get(*i)?;
            let plug = found.plugs.get(offer.plug)?.clone();
            Some((self.misuse.name(plug.part).to_owned(), plug, offer.fix.clone()))
        };
        let jobs: Vec<_> = offers.iter().filter_map(of).collect();
        self.switch();
        if jobs.is_empty() || !self.doc.as_ref().is_some_and(Document::is_schematic) {
            return;
        }
        self.draw_with(move |design| {
            let (mut pages, mut parts, mut plugs, mut left) = (Vec::new(), Vec::new(), Vec::new(), None);
            for (name, plug, fix) in &jobs {
                let page = design.parts.iter().find(|p| p.reference == *name).map(|p| design.sheets[p.sheet].page);
                let put = ecad_finish::add_protection(design, plug, name, fix)?;
                match (put.left, page) {
                    (None, Some(page)) => {
                        parts.extend(put.parts);
                        if !pages.contains(&page) {
                            pages.push(page);
                        }
                        if !plugs.contains(name) {
                            plugs.push(name.clone());
                        }
                    }
                    (why, _) => left = left.or(Some(why.map(Said::from).unwrap_or_else(|| say!("{name} isn't in the schematic")))),
                }
            }
            let words = match &left {
                _ if parts.is_empty() => say!("Nothing was drawn: {}", left.unwrap_or_default()),
                None => say!("Drew {} at {}. \"Update the board\" brings them there: place them right at the plug. Ctrl Z takes it back", parts.join(", "), plugs.join(", ")),
                Some(why) => say!("Drew {} at {}. Something else was not drawn: {why}", parts.join(", "), plugs.join(", ")),
            };
            Ok(Outcome { pages, words, parts })
        });
    }
}

fn says(ui: &mut Ui, at: Area, y: &mut f32, words: impl Into<Said>, color: Color) {
    *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), &words.into(), STEP, text(theme::BODY, color)) + GAP;
}

/// The sign in front of a line: how it ends.
fn sign(ui: &mut Ui, at: Area, fate: Option<Ending>) {
    match fate {
        Some(Ending::Burns | Ending::Dies) => _ = ui.text(at, Side::Left, "!", text(theme::BODY, theme::ERROR).medium()),
        Some(Ending::Unsure | Ending::Fuse) => _ = ui.text(at, Side::Left, "!", text(theme::BODY, theme::WARNING).medium()),
        Some(Ending::Unknown) => _ = ui.text(at, Side::Left, "?", text(theme::BODY, theme::QUIET).medium()),
        _ => ui.icon(Area { w: 14.0, ..at }, Icon::Check, 13.0, theme::QUIET),
    }
}

fn ending(fate: Ending) -> Said {
    match fate {
        Ending::Burns => say!("can burn"),
        Ending::Dies => say!("kills parts"),
        Ending::Unsure => say!("may kill parts"),
        Ending::Fuse => say!("needs a new fuse"),
        Ending::Lives => say!("survives"),
        Ending::Unknown => say!("not worked out"),
    }
}

/// What it costs, in cents. Nothing is free.
fn cents(offer: &Offer) -> Said {
    say!("about {} ct", three(offer.fix.cents().round().max(1.0)))
}

impl Misuse {
    fn show(&mut self, ui: &mut Ui, area: Area, doc: &Document, has_schematic: bool) -> Option<Pressed> {
        let mut pressed = None;
        let mut rest = area;
        let done = self.running.as_ref().map(|r| [0, 1].map(|i| r.done[i].load(Ordering::Relaxed)));
        let bad = self.found.as_ref().map(|f| f.all.iter().filter(|m| !m.fate.is_well() && m.fate != Ending::Unknown).count());
        let note = match (done, bad) {
            (Some([_, 0]), _) => say!("Working…"),
            (Some([now, all]), _) => say!("{now} of {all}"),
            (None, Some(0)) => say!("Nothing breaks"),
            (None, Some(n)) => say!("{n} do harm"),
            (None, None) => Said::default(),
        };
        if ui.closable(rest.cut_top(theme::HEAD_ROW), Command::Misuse.name(), &note, "close used the wrong way") {
            pressed = Some(Pressed::Close);
        }
        if let Some([now, all]) = done {
            ui.done_line(rest.cut_top(3.0), now as f32 / all.max(1) as f32);
        }
        if self.is_old && !self.is_busy() {
            let mut again = rest.cut_top(theme::BUTTON + 10.0).inset(14.0, 5.0);
            if ui.side_button("misuse again", again.cut_right(100.0), say!("Try again")) {
                pressed = Some(Pressed::Again);
            }
            let is_other = self.board.upgrade().is_some_and(|b| Arc::ptr_eq(&b, &doc.board));
            let words = if is_other { say!("Something else is given") } else { say!("The board has changed") };
            ui.text(again, Side::Left, words, text(theme::SMALL, theme::WARNING));
        }
        let found = self.found.take();
        let can_draw = has_schematic && !self.is_old && !self.is_busy();
        let best: Vec<usize> = found.iter().flat_map(|f| (0..f.offers.len()).filter(|i| f.offers[*i].is_best)).collect();
        // With one circuit alone its own button says the same.
        if best.len() > 1 && can_draw {
            let foot = rest.cut_bottom(theme::BUTTON + 2.0 * GAP).inset(14.0, GAP);
            if ui.side_button("draw all protection", foot, say!("Draw the best circuits at all plugs")) {
                pressed = Some(Pressed::Draw(best));
            }
        }
        ui.scrolled("used the wrong way", rest, |ui, at| {
            let inner = at.inset(14.0, 0.0);
            let mut y = at.y + GAP;
            let Some(found) = &found else {
                let words = match &self.trouble {
                    Some(trouble) => trouble.clone().sentence(),
                    None => say!("At each plug, a battery is turned round, the wrong supply is plugged in and an output is put on ground. Then circuits that could help are tried in the same way. Large boards take a minute."),
                };
                says(ui, inner, &mut y, words, theme::QUIET);
                return y - at.y;
            };
            for caution in &found.cautions {
                ui.text(Area::new(inner.x, y, 14.0, STEP), Side::Left, "!", text(theme::BODY, theme::WARNING).medium());
                says(ui, Area { x: inner.x + 14.0, w: inner.w - 14.0, ..inner }, &mut y, caution.clone(), theme::TEXT);
            }
            if found.plugs.is_empty() {
                says(ui, inner, &mut y, say!("There is no plug on this board where somebody could do something wrong."), theme::TEXT);
            }
            for (i, plug) in found.plugs.iter().enumerate() {
                self.plug(ui, at, &mut y, found, (i, plug), (has_schematic, can_draw), &mut pressed);
            }
            self.skipped(ui, at, &mut y, found, &mut pressed);
            self.granted(ui, at, &mut y, found, &mut pressed);
            y + GAP - at.y
        });
        self.found = found;
        pressed
    }

    /// One plug: what it is, how bad it gets, and if it is open all about it.
    #[allow(clippy::too_many_arguments)]
    fn plug(&mut self, ui: &mut Ui, at: Area, y: &mut f32, found: &Misuses, (i, plug): (usize, &Plug), (has_schematic, can_draw): (bool, bool), pressed: &mut Option<Pressed>) {
        const HIGH: f32 = 42.0;
        let all: Vec<(usize, &Mishap)> = found.at(i).collect();
        if all.is_empty() {
            return;
        }
        let is_open = self.picked == Some(i);
        let worst = found.worst(i);
        let (inner, clicked) = row(ui, at, y, HIGH, ("misused plug", i));
        if clicked {
            (self.picked, self.line) = if is_open { (None, None) } else { (Some(i), first_bad(found, i)) };
        }
        let mut lines = inner.inset(0.0, 3.0);
        let mut top = lines.cut_top(STEP);
        sign(ui, top.cut_left(18.0), worst);
        lines.cut_left(18.0);
        if let Some(fate) = worst {
            let color = if matches!(fate, Ending::Burns | Ending::Dies) { theme::ERROR } else { theme::QUIET };
            let used = ui.text(top, Side::Right, ending(fate), text(theme::SMALL, color));
            top.cut_right(used + GAP);
        }
        let used = ui.text(top, Side::Left, self.name(plug.part), text(theme::BODY, theme::TEXT).medium());
        top.cut_left(used + GAP);
        ui.text(top, Side::Left, plug.sort.says(), text(theme::BODY, theme::TEXT));
        let (well, bad): (Vec<_>, Vec<_>) = all.iter().partition(|m| m.1.fate.is_well());
        let count = match bad.len() {
            0 if all.len() == 1 => say!("Survives the one mistake that was tried"),
            0 => say!("Survives all {} mistakes", all.len()),
            1 if all.len() == 1 => say!("One mistake was tried, and does harm"),
            1 => say!("1 of {} mistakes does harm", all.len()),
            n => say!("{n} of {} mistakes do harm", all.len()),
        };
        let words = match found.bears[i] {
            Some(volts) => say!("{count}. Bears up to {} V", three(volts)),
            None => count,
        };
        ui.text(lines, Side::Left, words, text(theme::SMALL, theme::QUIET));
        if !is_open {
            return;
        }
        let inner = at.inset(14.0, 0.0);
        *y += 4.0;
        for (k, m) in bad {
            self.mistake(ui, at, y, (k, m), pressed);
        }
        if !well.is_empty() {
            let names: Vec<&str> = well.iter().map(|m| m.1.what.as_str()).collect();
            *y += 4.0;
            says(ui, inner, y, say!("Survives: {}.", names.join("; ")), theme::QUIET);
        }
        let own = |is_best: bool| found.offers.iter().enumerate().filter(move |(_, o)| o.plug == i && o.is_best == is_best);
        for (is_best, title) in [(true, say!("What saves it")), (false, say!("Or one of these"))] {
            if own(is_best).next().is_none() {
                continue;
            }
            ui.head(Area::new(at.x, *y, at.w, theme::HEAD_ROW), title, "");
            *y += theme::HEAD_ROW;
            for (k, offer) in own(is_best) {
                if offer_shown(ui, inner, y, found, (k, offer), (has_schematic, can_draw)) {
                    *pressed = Some(Pressed::Draw(vec![k]));
                }
            }
        }
        if !all.iter().all(|m| m.1.fate.is_well() || m.1.fate == Ending::Unknown || !m.1.saves.is_empty()) {
            says(ui, inner, y, say!("For the rest no small circuit was found that helps. A plug that fits only one way, or print beside it, keeps people from it."), theme::QUIET);
        }
        *y += GAP;
    }

    /// One mistake, and what happens then if it is open.
    fn mistake(&mut self, ui: &mut Ui, at: Area, y: &mut f32, (k, m): (usize, &Mishap), pressed: &mut Option<Pressed>) {
        let is_open = self.line == Some(k);
        let style = text(theme::BODY, theme::TEXT);
        let style = if is_open { style.medium() } else { style };
        let what = Said::from(m.what.clone());
        let lines = ui.wrapped(&what, at.w - 28.0 - 18.0, 3, style);
        let (mut line, clicked) = row(ui, at, y, lines.len() as f32 * STEP + 8.0, ("mistake", k));
        line.cut_top(4.0);
        sign(ui, Area { h: STEP, ..line.cut_left(18.0) }, Some(m.fate));
        for words in &lines {
            ui.text(line.cut_top(STEP), Side::Left, words, style);
        }
        if clicked {
            self.line = if is_open { None } else { Some(k) };
        }
        if !is_open {
            return;
        }
        let at = at.inset(14.0, 0.0);
        let at = Area { x: at.x + 18.0, w: at.w - 18.0, ..at };
        *y += 2.0;
        says(ui, at, y, m.happens.clone(), theme::TEXT);
        if !m.harmed.is_empty() {
            let all: Vec<(&str, u32)> = m.harmed.iter().take(NAMES).map(|p| (self.name(*p), *p)).collect();
            if let Some(part) = names(ui, at, y, "misuse harmed", &all, None) {
                *pressed = Some(Pressed::Part(self.name(part).to_owned()));
            }
        }
    }

    fn skipped(&mut self, ui: &mut Ui, at: Area, y: &mut f32, found: &Misuses, pressed: &mut Option<Pressed>) {
        if found.skipped.is_empty() {
            return;
        }
        ui.head(Area::new(at.x, *y, at.w, theme::HEAD_ROW), say!("Not tried"), &found.skipped.len().to_string());
        *y += theme::HEAD_ROW + 4.0;
        let whys: BTreeSet<&str> = found.skipped.iter().map(|s| s.1).collect();
        for why in whys {
            says(ui, at.inset(14.0, 0.0), y, Said::from(why.to_owned()).sentence(), theme::QUIET);
            let all: Vec<(&str, u32)> = found.skipped.iter().filter(|s| s.1 == why).map(|s| (self.name(s.0), s.0)).collect();
            if let Some(part) = names(ui, at.inset(14.0, 0.0), y, why, &all, None) {
                *pressed = Some(Pressed::Part(self.name(part).to_owned()));
            }
        }
    }

    fn granted(&mut self, ui: &mut Ui, at: Area, y: &mut f32, found: &Misuses, pressed: &mut Option<Pressed>) {
        let inner = at.inset(14.0, 0.0);
        ui.head(Area::new(at.x, *y, at.w, theme::HEAD_ROW), say!("A supply outside gives at most"), "");
        *y += theme::HEAD_ROW + 4.0;
        let all = [(say!("As usual").to_owned(), None), (say!("0.5 A").to_owned(), Some(0.5)), (say!("2 A").to_owned(), Some(2.0)), (say!("10 A").to_owned(), Some(10.0))];
        let place = Area::new(inner.x, *y, inner.w, theme::BUTTON + 4.0);
        if let Some(gives) = ui.one_of("misuse gives", place, &all, self.gives).filter(|g| *g != self.gives) {
            self.gives = gives;
            *pressed = Some(Pressed::Again);
        }
        *y += theme::BUTTON + 4.0 + GAP;
        ui.head(Area::new(at.x, *y, at.w, theme::HEAD_ROW), say!("Taken for granted"), &found.assumes.len().to_string());
        *y += theme::HEAD_ROW + 4.0;
        if !self.is_whole {
            let (line, clicked) = row(ui, at, y, theme::ROW, "misuse granted");
            ui.text(line, Side::Left, say!("Show it"), text(theme::SMALL, theme::QUIET));
            self.is_whole = clicked;
            return;
        }
        for words in &found.assumes {
            says(ui, inner, y, words.clone(), theme::TEXT);
        }
    }
}

/// A circuit: what it is, what it costs, what it saves and what to buy. Gives whether it is to be drawn.
fn offer_shown(ui: &mut Ui, at: Area, y: &mut f32, found: &Misuses, (k, offer): (usize, &Offer), (has_schematic, can_draw): (bool, bool)) -> bool {
    let small = text(theme::SMALL, theme::QUIET);
    *y += 4.0;
    let head = say!("{}, {}", Said::from(offer.fix.says()), cents(offer)).sentence();
    *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), &head, STEP, text(theme::BODY, theme::TEXT).medium()) + 2.0;
    let what: Vec<&str> = offer.saves.iter().map(|m| found.all[*m].what.as_str()).collect();
    *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), &say!("Saves it from: {}.", what.join("; ")), STEP, text(theme::BODY, theme::TEXT)) + 4.0;
    let lines = offer.fix.nets.len();
    for b in &offer.fix.bought {
        let line = Area::new(at.x, *y, at.w, STEP);
        // What it is comes first, as a beginner doesn't know an AO3401A.
        let kind = match b.symbol {
            "Device:R" => say!("Resistor"),
            "Device:Polyfuse" => say!("Fuse (PTC)"),
            s if s.starts_with("Transistor") => say!("Transistor"),
            _ => say!("Diode"),
        };
        let value = if lines > 1 { say!("{kind} {}, {lines} times", Said::name(b.value.clone())) } else { say!("{kind} {}", Said::name(b.value.clone())) };
        let used = ui.text(line, Side::Left, &value, small);
        let mut rest = line;
        rest.cut_left(used + 10.0);
        ui.text(rest, Side::Right, Said::name(b.footprint.rsplit(':').next().unwrap_or_default().to_owned()), small);
        *y += STEP;
    }
    *y += 6.0;
    let mut is_drawn = false;
    if can_draw {
        is_drawn = ui.side_button(&format!("draw protection {k}"), Area::new(at.x, *y, at.w, theme::BUTTON), say!("Draw it into the schematic"));
        *y += theme::BUTTON + GAP;
    } else if !has_schematic {
        *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), say!("There is no schematic beside this board that it could be drawn into."), STEP, small) + GAP;
    }
    is_drawn
}

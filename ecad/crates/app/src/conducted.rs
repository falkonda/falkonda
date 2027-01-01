//! "Conducted emissions": what switching converters send back into the supply cable, against the limits, and filters
//! that bring it below. A click draws one into the schematic.

use ecad_say::{Said, say};
use crate::app::{App, Command};
use crate::around::Outcome;
use crate::document::{Document, Target};
use crate::icons::Icon;
use crate::plot::Plot;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, text};
use ecad_bench::trust::Kind;
use ecad_bench::conducted::{Bought, Entry, Filter, Line, NO_LAB, Rule, hertz};
use ecad_bench::{Bench, Says, Settings, Work, three};
use ecad_board::Board;
use ecad_geom::Rect;
use ecad_intent::Intent;
use ecad_roles::Roles;
use ecad_rules::{NoShapes, Rules};
use ecad_scene::{Ink, Surface};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
/// So far below the limit a filter brings it, in decibels.
const ROOM: f64 = 6.0;
/// What is shown around a plug, in nanometres.
const NEAR: i32 = 12_000_000;
/// What is measured, in hertz.
const ALONG: [f64; 2] = [150e3, 30e6];

/// A filter that is offered.
#[derive(Clone, Debug)]
pub struct Offer {
    pub filter: Filter,
    pub says: Says,
    pub bought: Vec<Bought>,
    lines: Vec<Line>,
}

/// A place where power comes in.
#[derive(Clone, Debug)]
pub struct Item {
    pub entry: Entry,
    /// How far the loudest tone is over the limit, if anything can be compared.
    pub over: Option<f64>,
    pub says: Says,
    /// That the supply isn't still even without a filter.
    pub restless: Option<Says>,
    pub offers: Vec<Offer>,
    /// Why there is none though it is needed.
    pub none: Option<String>,
    lines: Vec<Line>,
}

/// All that was found.
#[derive(Clone, Debug)]
pub struct Found {
    pub rule: Rule,
    pub items: Vec<Item>,
    pub left_out: Vec<String>,
}

impl Found {
    /// Works all of it out.
    pub fn of(board: &Board, settings: &Settings, rule: Rule) -> Result<Found, String> {
        let roles = Roles::of(board);
        let intent = Intent::of(board, &roles, &Rules::load(board, &NoShapes));
        let bench = Bench::new(board, &roles, &intent, settings);
        let all = bench.conducted(&bench.run(Work::Most)?);
        let left_out = bench.conducted_left_out(&all);
        let setup = rule.bench();
        let items = all.entries.into_iter().map(|entry| {
            let over = entry.loudest(rule, &Filter::default()).map(|l| l.1);
            let is_needed = over.is_some_and(|o| o > -ROOM);
            let tried = if is_needed { entry.filters(rule, ROOM) } else { Vec::new() };
            let offers = tried.iter().map(|t| Offer {
                filter: t.filter,
                says: bench.filter_says(&entry, t),
                bought: t.filter.bought(entry.volts),
                lines: entry.heard(&setup, &t.filter),
            });
            Item {
                over,
                says: bench.entry_says(&entry, rule),
                restless: bench.restless_says(&entry),
                offers: offers.collect(),
                none: (is_needed && tried.is_empty()).then(|| bench.none_says(&entry, rule, ROOM)),
                lines: entry.heard(&setup, &Filter::default()),
                entry,
            }
        });
        let mut items: Vec<Item> = items.collect();
        items.sort_by(|a, b| b.over.unwrap_or(f64::MIN).total_cmp(&a.over.unwrap_or(f64::MIN)));
        Ok(Found { rule, items, left_out })
    }
}

pub struct Conducted {
    pub open: bool,
    pub rule: Rule,
    found: Option<Found>,
    trouble: Option<Said>,
    seen: Weak<Board>,
    running: Option<Receiver<Result<Found, String>>>,
    /// The plug that is open, by its place in the list.
    pub picked: Option<usize>,
    /// The one that the view was moved to.
    shown: Option<usize>,
    /// The filter that is looked at.
    pub filter: usize,
}

impl Default for Conducted {
    fn default() -> Conducted {
        Conducted {
            open: false, rule: Rule::Home, found: None, trouble: None, seen: Weak::new(), running: None, picked: None, shown: None, filter: 0,
        }
    }
}

impl Conducted {
    pub fn found(&self) -> Option<&Found> {
        self.found.as_ref()
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    fn take(&mut self, answer: Result<Found, Said>) {
        let was = self.picked.and_then(|i| self.found.as_ref()?.items.get(i)).map(|i| (i.entry.part, i.entry.net));
        (self.found, self.trouble) = match answer {
            Ok(found) => (Some(found), None),
            Err(trouble) => (None, Some(trouble)),
        };
        let items = self.found.as_ref().map_or(&[][..], |f| &f.items);
        let same = was.and_then(|w| items.iter().position(|i| (i.entry.part, i.entry.net) == w));
        // The worst one is open from the start, without the view going there.
        self.picked = same.or((!items.is_empty()).then_some(0));
        self.shown = self.picked;
        self.filter = 0;
    }
}

impl App {
    pub(crate) fn conducted_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.conducted.open = !self.conducted.open;
        self.conducted.shown = self.conducted.picked;
        if self.conducted.open {
            self.close_beside(Command::Conducted);
        }
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_conducted(&self) -> bool {
        self.conducted.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    pub(crate) fn forget_conducted(&mut self) {
        self.conducted = Conducted { open: self.conducted.open, rule: self.conducted.rule, ..Conducted::default() };
    }

    /// Works it out in the background if the board or the limit has changed.
    pub(crate) fn look_at_conducted(&mut self) {
        if !self.shows_conducted() {
            return;
        }
        match self.conducted.running.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) => return,
            Some(Err(TryRecvError::Disconnected)) => {
                self.conducted.running = None;
                self.conducted.take(Err(say!("the calculation stopped because of a fault in this program")));
            }
            Some(Ok(answer)) => {
                self.conducted.running = None;
                self.conducted.take(answer.map_err(Said::from));
            }
            None => {}
        }
        let Some(doc) = &self.doc else { return };
        let is_same = std::ptr::eq(self.conducted.seen.as_ptr(), Arc::as_ptr(&doc.board));
        if is_same || self.moving.is_some() || self.copper_is_coming() || self.auto.is_busy() {
            return;
        }
        let (settings, rule) = (self.power.settings(doc), self.conducted.rule);
        let board = doc.board.clone();
        let (send, running) = channel();
        let wake = self.wake.clone();
        self.conducted.seen = Arc::downgrade(&board);
        self.conducted.running = Some(running);
        self.compute.pool.spawn(move || {
            if send.send(Found::of(&board, &settings, rule)).is_ok() {
                wake();
            }
        });
    }

    pub(crate) fn show_conducted(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_conducted() {
            return;
        }
        self.dock(area);
        let has_schematic = self.other.as_ref().is_some_and(|o| o.doc.is_schematic());
        let mut own = std::mem::take(&mut self.conducted);
        let asked = own.show(&mut self.ui, area, has_schematic);
        self.conducted = own;
        match asked {
            Some(Asked::Close) => self.conducted_or_not(),
            Some(Asked::Draw(own)) => self.draw_emi_filter(own.0, own.1),
            None => {}
        }
        if self.conducted.shown == self.conducted.picked || self.in_space() {
            return;
        }
        self.conducted.shown = self.conducted.picked;
        let Some(part) = self.conducted.picked.and_then(|i| Some(self.conducted.found.as_ref()?.items.get(i)?.entry.part)) else { return };
        self.select(vec![Target::Part(part)]);
        let Some(doc) = &self.doc else { return };
        let place: Rect = doc.bounds_of(&[Target::Part(part)]);
        self.camera.fly(place.grown(NEAR), self.insets(), f64::MAX);
    }

    /// Goes to the schematic, and draws a filter between a plug and what it feeds.
    fn draw_emi_filter(&mut self, entry: Entry, filter: Filter) {
        let Some(board) = self.doc.as_ref().filter(|d| !d.is_schematic()).map(|d| d.board.clone()) else { return };
        self.switch();
        if !self.doc.as_ref().is_some_and(Document::is_schematic) {
            return;
        }
        let away = entry.away(self.conducted.rule, ROOM);
        self.draw_with(move |design| {
            let roles = Roles::of(&board);
            let own = entry.senders.first().map(|s| roles.parts[s.part as usize].reference.as_str()).filter(|_| away >= 5.0);
            let far = own.map_or(Said::default(), |own| say!(", {away:.0} mm or more from {own}"));
            let plug = roles.parts[entry.part as usize].reference.clone();
            let page = design.parts.iter().find(|p| p.reference == plug).map(|p| design.sheets[p.sheet].page);
            let put = ecad_finish::add_emi_filter(design, &board, &roles, &entry, &filter)?;
            Ok(match (put.left, page) {
                (None, Some(page)) => Outcome {
                    pages: vec![page],
                    words: say!(
                        "Drew {} behind {plug}. \"Update the board\" brings them there: place them at {plug}{far}. Ctrl Z takes it back",
                        put.parts.join(", ")
                    ),
                    parts: put.parts,
                },
                (why, _) => {
                    let why = why.map(Said::from).unwrap_or_else(|| say!("{plug} isn't in the schematic"));
                    Outcome { pages: Vec::new(), words: say!("The filter wasn't drawn: {why}"), parts: Vec::new() }
                }
            })
        });
    }
}

enum Asked {
    Close,
    Draw(Box<(Entry, Filter)>),
}

impl Conducted {
    fn show(&mut self, ui: &mut Ui, area: Area, has_schematic: bool) -> Option<Asked> {
        let mut rest = area;
        let worst = self.found.as_ref().and_then(|f| f.items.first()?.over);
        let note = match worst {
            _ if self.is_busy() => Said::default(),
            Some(over) if over >= 0.5 => say!("{over:.0} dB over"),
            Some(over) => say!("{:.0} dB under", -over),
            None => Said::default(),
        };
        let mut asked = None;
        if ui.closable(rest.cut_top(theme::HEAD_ROW), ecad_say::Word(Command::Conducted.name()), &note, "close conducted emissions") {
            asked = Some(Asked::Close);
        }
        let found = self.found.take();
        ui.scrolled("conducted emissions", rest, |ui, at| {
            let inner = at.inset(14.0, 0.0);
            let mut y = at.y + GAP;
            let small = text(theme::SMALL, theme::QUIET);
            let words = say!("Noise that switching converters send back into the supply cable.");
            y += ui.paragraph(Area::new(inner.x, y, inner.w, 1e4), words, STEP, small) + GAP;
            self.rules(ui, inner, &mut y);
            match &found {
                Some(found) if !self.is_busy() => {
                    let own = self.list(ui, at, &mut y, found, has_schematic);
                    asked = own.or(asked.take());
                }
                _ => {
                    let words = match &self.trouble {
                        Some(trouble) if !self.is_busy() => trouble.clone().sentence(),
                        _ => say!("Listening on the cable, and trying filters…"),
                    };
                    y += ui.paragraph(Area::new(inner.x, y, inner.w, 1e4), &words, STEP, small) + GAP;
                }
            }
            y += ui.paragraph(Area::new(inner.x, y, inner.w, 1e4), NO_LAB, STEP, small) + GAP;
            crate::sure::show(ui, inner, &mut y, Kind::Conducted);
            y - at.y
        });
        self.found = found;
        asked
    }

    /// Whose limits count.
    fn rules(&mut self, ui: &mut Ui, at: Area, y: &mut f32) {
        let mut wanted = None;
        let kind = |rule: Rule| match rule {
            Rule::Home => 0,
            Rule::Office => 1,
            Rule::Car(_) => 2,
        };
        let choices = [(say!("Homes"), 0), (say!("Offices"), 1), (say!("Cars"), 2)].map(|(n, k)| (n.to_owned(), k));
        let row = Area::new(at.x, *y, at.w, theme::BUTTON + 6.0);
        *y += row.h + 4.0;
        if let Some(own) = ui.one_of("limits for", row, &choices, kind(self.rule)) {
            wanted = Some([Rule::Home, Rule::Office, Rule::Car(5)][own]);
        }
        if let Rule::Car(class) = self.rule {
            let choices = [1u8, 2, 3, 4, 5].map(|c| (c.to_string(), c));
            let row = Area::new(at.x, *y, at.w, theme::BUTTON + 6.0);
            *y += row.h + 4.0;
            wanted = ui.one_of("class", row, &choices, class).map(Rule::Car).or(wanted);
        }
        let words = format!("{}, {}.", self.rule.name(), self.rule.used());
        *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), &words, STEP, text(theme::SMALL, theme::QUIET)) + GAP;
        if let Some(rule) = wanted.filter(|r| *r != self.rule) {
            self.rule = rule;
            self.seen = Weak::new();
        }
    }

    fn list(&mut self, ui: &mut Ui, at: Area, y: &mut f32, found: &Found, has_schematic: bool) -> Option<Asked> {
        let inner = at.inset(14.0, 0.0);
        let (small, body) = (text(theme::SMALL, theme::QUIET), text(theme::BODY, theme::TEXT));
        if found.items.is_empty() {
            let words = say!("No switching converter that hangs on a cable was found on this board, so nothing goes back into one.");
            *y += ui.paragraph(Area::new(inner.x, *y, inner.w, 1e4), words, STEP, body) + GAP;
        }
        let mut asked = None;
        for (i, item) in found.items.iter().enumerate() {
            asked = self.line(ui, at, y, (i, item, found.rule), has_schematic).or(asked);
        }
        if !found.left_out.is_empty() {
            ui.head(Area::new(at.x, *y, at.w, theme::HEAD_ROW), say!("Not in it"), "");
            *y += theme::HEAD_ROW + 4.0;
            for words in &found.left_out {
                *y += ui.paragraph(Area::new(inner.x, *y, inner.w, 1e4), &format!("{words}."), STEP, small) + 4.0;
            }
            *y += GAP;
        }
        asked
    }

    fn line(&mut self, ui: &mut Ui, at: Area, y: &mut f32, (i, item, rule): (usize, &Item, Rule), has_schematic: bool) -> Option<Asked> {
        let is_open = self.picked == Some(i);
        let (small, body) = (text(theme::SMALL, theme::QUIET), text(theme::BODY, theme::TEXT));
        let (mut row, clicked) = crate::power::row(ui, at, y, theme::ROW, item.says.head.as_str());
        let sign = row.cut_left(18.0);
        match item.over {
            Some(over) if over > 0.0 => _ = ui.text(sign, Side::Left, "!", text(theme::BODY, theme::ERROR).medium()),
            Some(over) if over > -ROOM => _ = ui.text(sign, Side::Left, "!", text(theme::BODY, theme::WARNING).medium()),
            _ => ui.icon(Area { w: 14.0, ..sign }, Icon::Check, 13.0, theme::QUIET),
        }
        ui.text(row, Side::Left, &item.says.head, if is_open { body.medium() } else { body });
        if clicked {
            self.picked = if is_open { None } else { Some(i) };
            self.filter = 0;
        }
        if !is_open {
            return None;
        }
        let inner = at.inset(14.0, 0.0);
        let says = |ui: &mut Ui, y: &mut f32, words: &Said, style| {
            *y += ui.paragraph(Area::new(inner.x, *y, inner.w, 1e4), words, STEP, style) + GAP;
        };
        *y += 4.0;
        let chosen = item.offers.get(self.filter).or(item.offers.first());
        spectrum(ui, inner, y, item, chosen, rule);
        says(ui, y, &Said::from(item.says.what.to_owned()), body);
        if let Some(restless) = &item.restless {
            says(ui, y, &say!("{}.", restless.head), body.medium());
            says(ui, y, &say!("{} What helps: {}.", restless.what, restless.cure), body);
        }
        if let Some(why) = &item.none {
            says(ui, y, &Said::from(why.to_owned()), body);
        }
        if item.offers.is_empty() {
            return None;
        }
        ui.head(Area::new(at.x, *y, at.w, theme::HEAD_ROW), say!("EMI filters, the smallest first"), "");
        *y += theme::HEAD_ROW;
        let mut asked = None;
        for (n, offer) in item.offers.iter().enumerate() {
            let is_chosen = chosen.is_some_and(|c| std::ptr::eq(c, offer));
            let style = if is_chosen { body.medium() } else { body };
            let lines = ui.wrapped(&offer.says.head, inner.w, 3, style);
            let (mut row, clicked) = crate::power::row(ui, at, y, lines.len() as f32 * STEP + 6.0, ("emi filter", i, n));
            row.cut_top(3.0);
            for line in &lines {
                ui.text(row.cut_top(STEP), Side::Left, line, style);
            }
            if clicked {
                self.filter = n;
            }
            if !is_chosen {
                continue;
            }
            *y += 2.0;
            for b in &offer.bought {
                let row = Area::new(inner.x, *y, inner.w, STEP);
                let used = ui.text(row, Side::Left, &b.value, small);
                let name = b.footprint.rsplit(':').next().filter(|n| !n.is_empty()).map_or(say!("footprint by its data sheet"), |n| Said::name(n.to_owned()));
                let mut rest = row;
                rest.cut_left(used + 10.0);
                ui.text(rest, Side::Right, name, small);
                *y += STEP;
            }
            *y += 4.0;
            if has_schematic {
                let place = Area::new(inner.x, *y, inner.w, theme::BUTTON);
                *y += theme::BUTTON + GAP;
                if ui.side_button("draw emi filter", place, say!("Draw it into the schematic")) {
                    asked = Some(Asked::Draw(Box::new((item.entry.clone(), offer.filter))));
                }
            } else {
                says(ui, y, &say!("There is no schematic beside this board that it could be drawn into."), small);
            }
            says(ui, y, &Said::from(offer.says.what.to_owned()), small);
            if !offer.says.cure.is_empty() {
                says(ui, y, &Said::from(offer.says.cure.to_owned()), small);
            }
        }
        *y += GAP;
        asked
    }
}

/// With a filter, in the green of wires.
fn filtered() -> Color {
    theme::surface(Surface::Ink(Ink::Wire, None)).on_panel()
}

/// All tones on the cable, before and behind a filter, and the limit.
fn spectrum(ui: &mut Ui, at: Area, y: &mut f32, item: &Item, offer: Option<&Offer>, rule: Rule) {
    let trace = |lines: &[Line]| -> Vec<[f64; 2]> {
        let own = lines.iter().filter(|l| (ALONG[0]..=ALONG[1]).contains(&l.hertz));
        own.map(|l| [l.hertz.log10(), l.level]).collect()
    };
    let own = trace(&item.lines);
    if own.len() < 2 {
        return;
    }
    // The limit has steps, and holes where nothing is asked for.
    let along = ALONG.map(f64::log10);
    let mut limits: Vec<Vec<[f64; 2]>> = vec![Vec::new()];
    for i in 0..=800 {
        let x = along[0] + (along[1] - along[0]) * f64::from(i) / 800.0;
        match rule.at(10f64.powf(x)) {
            Some(limit) => limits.last_mut().into_iter().for_each(|l| l.push([x, limit.mean])),
            None if limits.last().is_some_and(|l| !l.is_empty()) => limits.push(Vec::new()),
            None => {}
        }
    }
    let is_over = item.over.is_some_and(|o| o > 0.0);
    let line = if is_over { theme::ERROR } else { theme::CONTROL };
    let highest = own.iter().chain(limits.iter().flatten()).map(|p| p[1]).fold(f64::MIN, f64::max);
    let lowest = limits.iter().flatten().map(|p| p[1]).fold(f64::MAX, f64::min) - 30.0;
    let mut more: Vec<(Vec<[f64; 2]>, Color)> = limits.into_iter().filter(|l| l.len() > 1).map(|l| (l, line)).collect();
    more.extend(offer.map(|o| (trace(&o.lines), filtered())));
    let up = [(lowest / 20.0).floor() * 20.0, ((highest + 4.0) / 20.0).ceil() * 20.0];
    let levels = (0..).map(|i| up[1] - 20.0 * f64::from(i)).skip(1).take_while(|v| *v > up[0] + 1.0);
    let levels: Vec<(f64, String, Color)> = levels.map(|v| (v, format!("{v:.0}"), theme::PANEL_EDGE)).collect();
    let words = if offer.is_some() { say!("dBµV on the cable, green: with the filter") } else { say!("dBµV on the cable") };
    let ticks = [(150e3, "150 k"), (1e6, "1 M"), (5e6, "5 M"), (30e6, "30 MHz")];
    Plot {
        words,
        trace: own,
        more,
        band: None,
        along,
        up,
        ticks: ticks.into_iter().map(|(h, w)| (f64::log10(h), w.to_owned())).collect(),
        levels,
        limit: None,
        dot: None,
    }
    .show(ui, at, y, |h, v| say!("{} dBµV at {}", three(v.round()), hertz(10f64.powf(h))));
    let words = if is_over { say!("Red: the limit for the mean.") } else { say!("Grey: the limit for the mean.") };
    *y += ui.paragraph(Area::new(at.x, *y - 4.0, at.w, 1e4), words, STEP, text(theme::SMALL, theme::QUIET)) + 4.0;
}

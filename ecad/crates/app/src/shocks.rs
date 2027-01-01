//! "Sparks and kicks": what a spark from a hand does at each plug and button, and the coils that are switched
//! off. The worst comes first, with what helps, and a click shows it on the board and over time.

use ecad_say::{Said, say};
use crate::app::{App, Command};
use crate::document::Target;
use crate::icons::Icon;
use crate::plot::{self, Plot, seconds, volts};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, text};
use ecad_bench::trust::Kind;
use ecad_bench::{Bench, Fails, Flash, Jump, NO_LAB, Reach, Says, Settings, USUAL, Work, amps, three};
use ecad_board::{Board, Layer};
use ecad_geom::{Pt, Rect};
use ecad_intent::Intent;
use ecad_roles::{PadRef, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_scene::{Ink, Surface};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
/// The strengths of the test at metal, in kilovolts.
const LEVELS: [f64; 4] = [2.0, 4.0, 6.0, 8.0];
/// What is shown around what is marked, in nanometres.
const NEAR: i32 = 8_000_000;
/// So much of a spark is shown, in seconds.
const SHOWN: f64 = 100e-9;
/// Rows of what isn't urgent that are shown before one asks for all.
const FEW: usize = 6;

/// How much it matters.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Weight {
    /// Something breaks.
    Bad,
    /// Something breaks if a hand gets there.
    Maybe,
    Fine,
}

/// One line of the list.
#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub weight: Weight,
    pub is_coil: bool,
    pub part: u32,
    pub says: Says,
    /// Pads that are marked on the board, with a few words.
    pub marks: Vec<(PadRef, Said)>,
    pub flash: Option<Flash>,
    pub jump: Option<Jump>,
    /// What the switch of a coil is made for, in volts.
    rated: f64,
    /// Whether what breaks is broken by its voltage.
    limit_volts: Option<f64>,
}

/// All that was found.
#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    pub kilovolts: f64,
    pub items: Vec<Item>,
    /// What wasn't looked at.
    pub left_out: Vec<String>,
}

impl Found {
    /// Works all of it out.
    pub fn of(board: &Board, settings: &Settings, kilovolts: f64) -> Result<Found, String> {
        let roles = Roles::of(board);
        let intent = Intent::of(board, &roles, &Rules::load(board, &NoShapes));
        let bench = Bench::new(board, &roles, &intent, settings);
        let rest = bench.run(Work::Normal)?;
        let (sparks, kicks) = (bench.sparks(&rest, kilovolts), bench.kicks(&rest));
        let name = |part: u32| roles.parts[part as usize].reference.clone();
        let pins = sparks.pins();
        let shown: Vec<_> = pins.iter().map(|p| &sparks.all[p.sparks[0]]).collect();
        let flashes = bench.flashes(&rest, &shown, kilovolts);
        let mut items = Vec::new();
        for ((p, s), flash) in pins.iter().zip(shown).zip(flashes) {
            let weight = match (p.fails, p.reach) {
                (None, _) => Weight::Fine,
                (Some(_), Reach::Outside) => Weight::Bad,
                _ => Weight::Maybe,
            };
            let mut marks = vec![(s.pad, say!("{} kV", three(kilovolts)))];
            if let Some(hit) = s.hits.first() {
                let words = if hit.limit_volts.is_some() { volts(hit.volts.abs()) } else { amps(hit.amps.abs()) };
                marks.push((hit.pad, words.into()));
            }
            if let Some(near) = s.guards.first()
                && let Some(pad) = (0..roles.parts[near.part as usize].pads.len() as u32).map(|pad| PadRef { part: near.part, pad }).find(|r| roles.pad(*r).net == s.net)
            {
                marks.push((pad, if s.fails == Some(Fails::TooFar) { say!("{}, too far", name(near.part)) } else { Said::name(name(near.part)) }));
            }
            items.push(Item {
                weight, is_coil: false, part: p.part, says: bench.spark_says(&rest, &sparks, p), marks, flash, jump: None, rated: 0.0,
                limit_volts: s.hits.first().and_then(|h| h.limit_volts),
            });
        }
        let jumps = bench.jumps(&rest, &kicks);
        for (k, jump) in kicks.all.iter().zip(jumps) {
            let weight = if k.fault.is_some() { Weight::Bad } else { Weight::Fine };
            let mut marks = vec![(k.pad, Said::name(name(k.part)))];
            let own = (0..roles.parts[k.switch as usize].pads.len() as u32).map(|pad| PadRef { part: k.switch, pad });
            let net = roles.pad(k.pad).net;
            marks.extend(own.into_iter().find(|r| roles.pad(*r).net == net).map(|r| (r, Said::name(name(k.switch)))));
            items.push(Item { weight, is_coil: true, part: k.part, says: bench.kick_says(k), marks, flash: None, jump, rated: k.rated, limit_volts: None });
        }
        for b in &kicks.bare {
            let marks = vec![(b.pad, Said::name(name(b.pad.part)))];
            items.push(Item { weight: Weight::Maybe, is_coil: true, part: b.pad.part, says: bench.bare_says(b), marks, flash: None, jump: None, rated: 0.0, limit_volts: None });
        }
        items.sort_by_key(|i| i.weight);
        let mut left_out: Vec<String> = kicks.left_out.iter().map(|(part, why)| format!("{}: {why}", name(*part))).collect();
        left_out.extend(sparks.left_out.iter().map(|(pad, why)| format!("{}: {why}", name(pad.part))));
        left_out.dedup();
        Ok(Found { kilovolts, items, left_out })
    }

    pub fn count(&self, weight: Weight) -> usize {
        self.items.iter().filter(|i| i.weight == weight).count()
    }
}

pub struct Shocks {
    pub open: bool,
    pub kilovolts: f64,
    found: Option<Found>,
    trouble: Option<Said>,
    seen: Weak<Board>,
    /// With the strength that it is worked out for.
    running: Option<Receiver<Result<Found, Said>>>,
    /// The line that is open.
    pub picked: Option<usize>,
    /// The line that the view was moved to.
    shown: Option<usize>,
    /// Lists that are shown in full.
    whole: Vec<Weight>,
}

impl Default for Shocks {
    fn default() -> Shocks {
        Shocks {
            open: false, kilovolts: USUAL, found: None, trouble: None, seen: Weak::new(), running: None, picked: None,
            shown: None, whole: Vec::new(),
        }
    }
}

impl Shocks {
    pub fn found(&self) -> Option<&Found> {
        self.found.as_ref()
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    fn take(&mut self, answer: Result<Found, Said>) {
        let was = self.picked.and_then(|i| self.found.as_ref()?.items.get(i)).map(|i| (i.part, i.is_coil));
        (self.found, self.trouble) = match answer {
            Ok(found) => (Some(found), None),
            Err(trouble) => (None, Some(trouble)),
        };
        // The same line stays open, as it may only have got better.
        let items = self.found.as_ref().map_or(&[][..], |f| &f.items);
        self.picked = was.and_then(|w| items.iter().position(|i| (i.part, i.is_coil) == w));
        self.shown = self.picked;
    }
}

impl App {
    pub(crate) fn shocks_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.shocks.open = !self.shocks.open;
        self.shocks.shown = self.shocks.picked;
        if self.shocks.open {
            self.close_beside(Command::Shocks);
        }
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_shocks(&self) -> bool {
        self.shocks.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    pub(crate) fn forget_shocks(&mut self) {
        self.shocks = Shocks { open: self.shocks.open, kilovolts: self.shocks.kilovolts, ..Shocks::default() };
    }

    /// Works it out in the background if the board or the strength has changed.
    pub(crate) fn look_at_shocks(&mut self) {
        if !self.shows_shocks() {
            return;
        }
        match self.shocks.running.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) => return,
            Some(Err(TryRecvError::Disconnected)) => {
                self.shocks.running = None;
                self.shocks.take(Err(say!("the simulation stopped because of a fault in this program")));
            }
            Some(Ok(answer)) => {
                self.shocks.running = None;
                self.shocks.take(answer);
            }
            None => {}
        }
        let Some(doc) = &self.doc else { return };
        let is_same = std::ptr::eq(self.shocks.seen.as_ptr(), Arc::as_ptr(&doc.board));
        if is_same || self.moving.is_some() || self.copper_is_coming() || self.auto.is_busy() {
            return;
        }
        let (settings, kilovolts) = (self.power.settings(doc), self.shocks.kilovolts);
        let board = doc.board.clone();
        let (send, running) = channel();
        let wake = self.wake.clone();
        self.shocks.seen = Arc::downgrade(&board);
        self.shocks.running = Some(running);
        self.compute.pool.spawn(move || {
            if send.send(Found::of(&board, &settings, kilovolts).map_err(Said::from)).is_ok() {
                wake();
            }
        });
    }

    fn pad_at(&self, r: PadRef) -> Option<(Pt, bool)> {
        let part = self.doc.as_ref()?.board.footprints.get(r.part as usize)?;
        let pad = part.pads.get(r.pad as usize)?;
        let is_back = if pad.drill.is_some() { self.camera.flipped() } else { part.side == Layer::B_CU };
        Some((pad.position, is_back))
    }

    /// Brings what is open into view.
    fn go_to_shock(&mut self) {
        if self.shocks.shown == self.shocks.picked || self.in_space() {
            return;
        }
        self.shocks.shown = self.shocks.picked;
        let Some(item) = self.shocks.picked.and_then(|i| self.shocks.found.as_ref()?.items.get(i)) else { return };
        let (part, pads) = (item.part, item.marks.iter().map(|m| m.0).collect::<Vec<_>>());
        self.select(vec![Target::Part(part)]);
        let places: Vec<(Pt, bool)> = pads.iter().filter_map(|r| self.pad_at(*r)).collect();
        let Some(&(_, is_back)) = places.first() else { return };
        if is_back != self.camera.flipped() {
            self.camera.flip();
        }
        let place = Rect::of(places.iter().map(|p| p.0)).grown(NEAR);
        self.camera.fly(place, self.insets(), f64::MAX);
    }

    /// Marks where a spark goes in, and who gets it.
    pub(crate) fn mark_shock(&mut self) {
        if !self.shows_shocks() || self.in_space() {
            return;
        }
        let Some(item) = self.shocks.picked.and_then(|i| self.shocks.found.as_ref()?.items.get(i)) else { return };
        let (marks, weight) = (item.marks.clone(), item.weight);
        let k = self.ui.scale;
        let color = if weight == Weight::Fine { theme::TEXT } else { theme::ERROR };
        let mut taken: Vec<Area> = Vec::new();
        for (i, (r, words)) in marks.iter().enumerate() {
            let Some((at, is_back)) = self.pad_at(*r) else { continue };
            let [x, y] = self.camera.to_screen([f64::from(at.x), f64::from(at.y)]).map(|v| v as f32 / k);
            // What breaks is full, the rest are rings.
            for (r, color) in [(8.0, theme::PANEL), (6.5, color), (if i == 1 { 0.0 } else { 4.0 }, theme::PANEL)] {
                self.ui.fill(Area::new(x - r, y - r, 2.0 * r, 2.0 * r), r, color);
            }
            let words = if is_back == self.camera.flipped() { Said::from(words.clone()) } else { say!("{words}, other side") };
            let style = text(theme::SMALL, theme::TEXT).medium();
            let w = self.ui.width(&words, style) + 12.0;
            // Beside it where there is room, else below.
            let places = [(x + 12.0, y - 10.0), (x - 12.0 - w, y - 10.0), (x - w / 2.0, y + 11.0), (x - w / 2.0, y - 31.0)];
            let is_free = |a: &Area| taken.iter().all(|t| a.x >= t.right() || t.x >= a.right() || a.y >= t.bottom() || t.y >= a.bottom());
            let places = places.map(|(x, y)| Area::new(x, y, w, 20.0));
            let label = places.into_iter().find(is_free).unwrap_or(places[0]);
            self.ui.fill(label, theme::SMALL_RADIUS, theme::PANEL);
            self.ui.text(label, Side::Center, &words, style);
            taken.push(label);
        }
    }

    pub(crate) fn show_shocks(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_shocks() {
            return;
        }
        self.dock(area);
        let mut own = std::mem::take(&mut self.shocks);
        let is_closed = own.show(&mut self.ui, area);
        self.shocks = own;
        if is_closed {
            self.shocks_or_not();
        }
        self.go_to_shock();
    }
}

impl Shocks {
    /// Gives whether it is to be closed.
    fn show(&mut self, ui: &mut Ui, area: Area) -> bool {
        let mut rest = area;
        let note = match &self.found {
            Some(f) if !self.is_busy() => match f.count(Weight::Bad) {
                0 => match f.count(Weight::Maybe) {
                    0 => say!("Nothing breaks"),
                    n => say!("{n} to look at"),
                },
                n => say!("{n} to cure"),
            },
            _ => Said::default(),
        };
        let is_closed = ui.closable(rest.cut_top(theme::HEAD_ROW), ecad_say::Word(crate::app::Command::Shocks.name()), &note, "close sparks and kicks");
        let found = self.found.take();
        ui.scrolled("sparks and kicks", rest, |ui, at| {
            let inner = at.inset(14.0, 0.0);
            let mut y = at.y + GAP;
            self.levels(ui, inner, &mut y);
            let small = text(theme::SMALL, theme::QUIET);
            match &found {
                Some(found) if !self.is_busy() => self.list(ui, at, &mut y, found),
                _ => {
                    let words = match &self.trouble {
                        Some(trouble) if !self.is_busy() => trouble.clone().sentence(),
                        _ => say!("Sending a spark into every pin that a hand or a cable reaches, and switching every coil off."),
                    };
                    y += ui.paragraph(Area::new(inner.x, y, inner.w, 1e4), &words, STEP, small) + GAP;
                }
            }
            y += ui.paragraph(Area::new(inner.x, y, inner.w, 1e4), NO_LAB, STEP, small) + GAP;
            crate::sure::show(ui, inner, &mut y, Kind::Spark);
            y - at.y
        });
        self.found = found;
        is_closed
    }

    /// How strong the sparks are.
    fn levels(&mut self, ui: &mut Ui, at: Area, y: &mut f32) {
        let mut row = Area::new(at.x, *y, at.w, theme::BUTTON);
        *y += theme::BUTTON + 4.0;
        let w = (row.w - 60.0) / LEVELS.len() as f32;
        ui.text(row.cut_left(60.0), Side::Left, say!("Strength"), text(theme::BODY, theme::TEXT));
        for kv in LEVELS {
            let is_on = self.kilovolts == kv;
            if ui.button(&format!("spark of {kv} kV"), row.cut_left(w), &format!("{kv} kV"), is_on) && !is_on {
                self.kilovolts = kv;
                self.seen = Weak::new();
            }
        }
        let words = match self.kilovolts {
            kv if kv < USUAL => say!("Less than devices have to bear."),
            kv if kv == USUAL => say!("What devices for homes and offices have to bear at metal."),
            _ => say!("For machines, cars and dry rooms."),
        };
        *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), words, STEP, text(theme::SMALL, theme::QUIET)) + GAP;
    }

    fn list(&mut self, ui: &mut Ui, at: Area, y: &mut f32, found: &Found) {
        let inner = at.inset(14.0, 0.0);
        let small = text(theme::SMALL, theme::QUIET);
        if found.items.is_empty() {
            let words = say!("There is no plug, no button and no coil on this board that a spark or a kick could come from.");
            *y += ui.paragraph(Area::new(inner.x, *y, inner.w, 1e4), words, STEP, text(theme::BODY, theme::TEXT)) + GAP;
        }
        for (weight, title) in [(Weight::Bad, say!("Breaks")), (Weight::Maybe, say!("Breaks if a hand or a coil gets there")), (Weight::Fine, say!("Bears it"))] {
            let own: Vec<usize> = (0..found.items.len()).filter(|i| found.items[*i].weight == weight).collect();
            if own.is_empty() {
                continue;
            }
            ui.head(Area::new(at.x, *y, at.w, theme::HEAD_ROW), title, &own.len().to_string());
            *y += theme::HEAD_ROW;
            let is_long = weight != Weight::Bad && !self.whole.contains(&weight) && own.len() > FEW + 1;
            let shown = if is_long { FEW } else { own.len() };
            for (n, &i) in own.iter().enumerate() {
                if n >= shown && self.picked != Some(i) {
                    continue;
                }
                self.line(ui, at, y, i, &found.items[i]);
            }
            if is_long {
                let (row, clicked) = crate::power::row(ui, at, y, theme::ROW, ("more sparks", weight as u8));
                ui.text(row, Side::Left, &say!("{} more", own.len() - shown), small);
                if clicked {
                    self.whole.push(weight);
                }
            }
            *y += GAP;
        }
        if !found.left_out.is_empty() {
            ui.head(Area::new(at.x, *y, at.w, theme::HEAD_ROW), say!("Not looked at"), "");
            *y += theme::HEAD_ROW + 4.0;
            for words in &found.left_out {
                *y += ui.paragraph(Area::new(inner.x, *y, inner.w, 1e4), words, STEP, small) + 4.0;
            }
            *y += GAP;
        }
    }

    fn line(&mut self, ui: &mut Ui, at: Area, y: &mut f32, i: usize, item: &Item) {
        let is_open = self.picked == Some(i);
        let (mut row, clicked) = crate::power::row(ui, at, y, theme::ROW, item.says.head.as_str());
        let sign = row.cut_left(18.0);
        match item.weight {
            Weight::Bad => _ = ui.text(sign, Side::Left, "!", text(theme::BODY, theme::ERROR).medium()),
            Weight::Maybe => _ = ui.text(sign, Side::Left, "!", text(theme::BODY, theme::WARNING).medium()),
            Weight::Fine => _ = ui.icon(Area { w: 14.0, ..sign }, Icon::Check, 13.0, theme::QUIET),
        }
        let style = text(theme::BODY, theme::TEXT);
        ui.text(row, Side::Left, &item.says.head, if is_open { style.medium() } else { style });
        if clicked {
            self.picked = if is_open { None } else { Some(i) };
        }
        if !is_open {
            return;
        }
        let inner = at.inset(14.0, 0.0);
        *y += 4.0;
        *y += ui.paragraph(Area::new(inner.x, *y, inner.w, 1e4), &item.says.what, STEP, text(theme::BODY, theme::TEXT)) + GAP;
        if !item.says.cure.is_empty() {
            ui.text(Area::new(inner.x, *y, inner.w, STEP), Side::Left, say!("What helps"), text(theme::BODY, theme::TEXT).medium());
            *y += STEP;
            *y += ui.paragraph(Area::new(inner.x, *y, inner.w, 1e4), &item.says.cure, STEP, text(theme::BODY, theme::TEXT)) + GAP;
        }
        if let Some(flash) = &item.flash {
            show_flash(ui, inner, y, flash, item.limit_volts);
        }
        if let Some(jump) = &item.jump {
            show_jump(ui, inner, y, jump, item.rated);
        }
    }
}

/// The part of a trace between two times, turned up if it goes down.
fn trace(times: &[f64], values: &[f64], sign: f64, [from, to]: [f64; 2]) -> Vec<[f64; 2]> {
    let own = times.iter().zip(values).filter(|(t, _)| (from..=to).contains(*t));
    own.map(|(t, v)| [*t, sign * v]).collect()
}

/// A round scale from a bit below zero to a bit above the highest value.
fn up(traces: &[&[[f64; 2]]], more: f64) -> [f64; 2] {
    let all = traces.iter().flat_map(|t| t.iter()).map(|p| p[1]);
    let top = all.fold(more, f64::max).max(1e-3);
    [-0.06 * top, 1.12 * top]
}

fn highest(trace: &[[f64; 2]]) -> [f64; 2] {
    trace.iter().copied().max_by(|a, b| a[1].total_cmp(&b[1])).unwrap_or_default()
}

/// The standard beside what the simulation does, in the green of what carries current.
fn bent() -> Color {
    theme::surface(Surface::Ink(Ink::Wire, None)).on_panel()
}

fn show_flash(ui: &mut Ui, at: Area, y: &mut f32, flash: &Flash, limit_volts: Option<f64>) {
    let along = [0.0, SHOWN];
    // A spark from below zero is drawn the same way up.
    let sign = if flash.gun.iter().sum::<f64>() < 0.0 { -1.0 } else { 1.0 };
    let gun = trace(&flash.times, &flash.gun, sign, along);
    let standard = trace(&flash.times, &flash.standard, sign, along);
    let ticks = || plot::times(along, 0.0);
    let levels = |top: f64, words: fn(f64) -> String| vec![(top, words(top), Color::CLEAR), (0.0, "0".to_owned(), theme::PANEL_EDGE)];
    let top = highest(&gun);
    Plot {
        words: if sign < 0.0 { say!("The spark, below zero") } else { say!("The spark") },
        up: up(&[&gun, &standard], 0.0),
        more: vec![(standard, bent())],
        trace: gun, band: None, along, ticks: ticks(), levels: levels(top[1], amps), limit: None, dot: None,
    }
    .show(ui, at, y, |t, a| say!("{} at {}", amps(a), seconds(t)));
    let small = text(theme::SMALL, theme::QUIET);
    *y += ui.paragraph(Area::new(at.x, *y - 4.0, at.w, 1e4), say!("Green: as the standard draws it."), STEP, small);
    if flash.chip.is_empty() {
        return;
    }
    if limit_volts.is_none() {
        let chip = trace(&flash.times, &flash.amps, sign, along);
        let top = highest(&chip);
        Plot {
            words: say!("Into the chip"), up: up(&[&chip], 0.0), more: Vec::new(), trace: chip, band: None, along, ticks: ticks(),
            levels: levels(top[1], amps), limit: None, dot: None,
        }
        .show(ui, at, y, |t, a| say!("{} at {}", amps(a), seconds(t)));
    }
    let chip = trace(&flash.times, &flash.chip, sign, along);
    let top = highest(&chip);
    let is_over = |limit: f64| top[1] > limit;
    Plot {
        words: say!("Voltage at the chip"), up: up(&[&chip], limit_volts.unwrap_or(0.0)), more: Vec::new(), trace: chip, band: None, along,
        ticks: ticks(), levels: levels(top[1], volts),
        limit: limit_volts.map(|v| (say!("bears"), v, if is_over(v) { theme::ERROR } else { theme::CONTROL })),
        dot: None,
    }
    .show(ui, at, y, |t, v| say!("{} at {}", volts(v), seconds(t)));
}

fn show_jump(ui: &mut Ui, at: Area, y: &mut f32, jump: &Jump, rated: f64) {
    // Until nearly nothing is left of the current.
    let most = jump.amps.iter().copied().fold(0.0, f64::max);
    let end = jump.times.iter().zip(&jump.amps).rev().find(|(_, a)| **a > 0.05 * most).map_or(1e-3, |(t, _)| *t);
    let along = [-0.06 * end.max(1e-6), 1.05 * end.max(1e-6)];
    let ticks = || plot::times(along, 0.0);
    let own = trace(&jump.times, &jump.volts, 1.0, along);
    let top = highest(&own);
    let color = if top[1] > rated { theme::ERROR } else { theme::CONTROL };
    let near = if top[1] > 0.3 * rated { rated } else { 0.0 };
    Plot {
        words: say!("Across the switch"), up: up(&[&own], near), more: Vec::new(), trace: own, band: None, along, ticks: ticks(),
        levels: vec![(top[1], volts(top[1]), Color::CLEAR), (0.0, "0".to_owned(), theme::PANEL_EDGE)],
        limit: (near > 0.0).then(|| (say!("made for {}", volts(rated)), rated, color)), dot: None,
    }
    .show(ui, at, y, |t, v| say!("{} at {}", volts(v), seconds(t)));
    let own = trace(&jump.times, &jump.amps, 1.0, along);
    let top = highest(&own);
    Plot {
        words: say!("Through the coil"), up: up(&[&own], 0.0), more: Vec::new(), trace: own, band: None, along, ticks: ticks(),
        levels: vec![(top[1], amps(top[1]), Color::CLEAR), (0.0, "0".to_owned(), theme::PANEL_EDGE)], limit: None, dot: None,
    }
    .show(ui, at, y, |t, a| say!("{} at {}", amps(a), seconds(t)));
}


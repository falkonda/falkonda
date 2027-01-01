//! "Loop stability": whether the switched supplies of a schematic stay calm when their load jumps, with the gain and phase of their
//! control loops, and one click that changes the parts of one that could swing.

use crate::app::{App, Command};
use crate::around::Outcome;
use crate::document::{Goal, Target};
use crate::icons::Icon;
use crate::input::Key;
use crate::line::Line;
use crate::plot::{self, Plot};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_bench::three;
use ecad_say::{word, Word, say, Said, code};
use ecad_blocks::ready::{CALM, Curves, Looked, Own, SWINGS, Steady, Told, look, make_calm};
use ecad_schematic::Nets;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
const FIELD: f32 = 96.0;
/// From where on a loop is looked at, in hertz.
const FROM: f64 = 1e3;
/// Where the figures are from, in a line.
const HOW: &str = word!(
    "Worked out from the data sheet of the chip and the parts on the page, also cold, hot and old. Against seven loops that others \
                   measured this was off by 15 % in frequency and 6° on average. Only a measurement on the board is sure."
);

/// What can be typed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Spot {
    Input,
    Load,
    Siemens,
    Gain,
    Stops,
    Hertz,
    Reference,
}

/// What a data sheet calls it, and how it is written.
const SHEET: [(Spot, &str, &str); 5] = [
    (Spot::Siemens, word!("Amplifier gm"), "A/V"),
    (Spot::Gain, word!("COMP to current gm"), "A/V"),
    (Spot::Stops, word!("Peak current limit"), "A"),
    (Spot::Hertz, word!("Frequency"), "Hz"),
    (Spot::Reference, word!("Feedback voltage"), "V"),
];

/// What was typed for one chip.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Typed {
    input: Option<(f64, f64)>,
    amps: Option<f64>,
    sheet: [Option<f64>; 5],
}

impl Typed {
    fn told(&self) -> Told {
        let own = match self.sheet {
            [Some(siemens), Some(gain), Some(stops), Some(hertz), Some(reference)] => Some(Own { siemens, gain, stops, hertz, reference }),
            _ => None,
        };
        Told { input: self.input, amps: self.amps, own }
    }
}

#[derive(Default)]
pub struct Loops {
    pub open: bool,
    found: Option<Vec<Looked>>,
    typed: HashMap<String, Typed>,
    typing: Option<(Spot, Line)>,
    seen: Weak<Nets>,
    running: Option<Receiver<Vec<Looked>>>,
    /// The chip that is open.
    pub picked: Option<String>,
}

enum Asked {
    Close,
    Show(String),
    Calm(Box<Looked>),
}

impl Loops {
    pub fn found(&self) -> &[Looked] {
        self.found.as_deref().unwrap_or_default()
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    pub(crate) fn is_typing(&self) -> bool {
        self.open && self.typing.is_some()
    }

    fn take(&mut self, all: Vec<Looked>) {
        let is_there = |r: &String| all.iter().any(|l| l.reference == *r);
        if !self.picked.as_ref().is_some_and(is_there) {
            // The first that isn't calm, else the first.
            let worst = all.iter().find(|l| l.steady.is_calm() == Some(false)).or(all.first());
            self.picked = worst.map(|l| l.reference.clone());
        }
        self.found = Some(all);
    }

    fn written(&self, l: &Looked, spot: Spot) -> String {
        let typed = self.typed.get(&l.reference).copied().unwrap_or_default();
        let [low, high] = [l.circuit.input.0, l.circuit.input.1].map(three);
        match spot {
            Spot::Input if low == high => format!("{low} V"),
            Spot::Input => format!("{low}-{high} V"),
            Spot::Load => format!("{} A", three(l.circuit.amps)),
            _ => {
                let i = SHEET.iter().position(|s| s.0 == spot).unwrap_or(0);
                typed.sheet[i].map_or(String::new(), |v| short(v, SHEET[i].2))
            }
        }
    }

    /// Takes what was typed. An empty field goes back to what is known by itself.
    fn settle(&mut self) {
        let (Some((spot, line)), Some(picked)) = (self.typing.take(), self.picked.clone()) else { return };
        let words = line.text().trim().to_owned();
        let own = self.typed.entry(picked).or_default();
        let before = *own;
        let number = |w: &str| ecad_roles::value::number(w).filter(|v| *v > 0.0);
        match spot {
            Spot::Input => {
                let (low, high) = words.split_once('-').unwrap_or((&words, &words));
                own.input = number(low).zip(number(high)).map(|(a, b)| (a.min(b), a.max(b)));
            }
            Spot::Load => own.amps = number(&words),
            _ => own.sheet[SHEET.iter().position(|s| s.0 == spot).unwrap_or(0)] = number(&words),
        }
        if *own != before {
            self.seen = Weak::new();
        }
    }
}

/// `1.45 mA/V`, `500 kHz`.
fn short(value: f64, unit: &str) -> String {
    let (size, letter) = match value {
        v if v >= 0.9995e6 => (1e6, "M"),
        v if v >= 0.9995e3 => (1e3, "k"),
        v if v >= 0.9995 => (1.0, ""),
        v if v >= 0.9995e-3 => (1e-3, "m"),
        _ => (1e-6, "µ"),
    };
    format!("{} {letter}{unit}", three(value / size))
}

impl App {
    pub(crate) fn loops_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.loops.open = !self.loops.open;
        self.loops.typing = None;
        if self.loops.open {
            self.close_beside(Command::Loops);
        }
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_loops(&self) -> bool {
        self.loops.open && !self.is_at_start() && self.on_schematic()
    }

    pub(crate) fn forget_loops(&mut self) {
        self.loops = Loops { open: self.loops.open, ..Loops::default() };
    }

    /// Works it out in the background if the schematic or what was typed has changed.
    pub(crate) fn look_at_loops(&mut self) {
        if !self.shows_loops() {
            return;
        }
        match self.loops.running.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) => return,
            Some(Err(TryRecvError::Disconnected)) => {
                self.loops.running = None;
                self.loops.take(Vec::new());
            }
            Some(Ok(answer)) => {
                self.loops.running = None;
                self.loops.take(answer);
            }
            None => {}
        }
        let Some(pages) = self.doc.as_ref().and_then(|d| d.pages.as_ref()) else { return };
        let is_same = std::ptr::eq(self.loops.seen.as_ptr(), Arc::as_ptr(&pages.nets));
        if is_same || self.moving.is_some() {
            return;
        }
        let (design, nets, typed) = (pages.design.clone(), pages.nets.clone(), self.loops.typed.clone());
        let (send, running) = channel();
        let wake = self.wake.clone();
        self.loops.seen = Arc::downgrade(&nets);
        self.loops.running = Some(running);
        self.compute.pool.spawn(move || {
            let told = |reference: &str| typed.get(reference).map(Typed::told).unwrap_or_default();
            if send.send(look(&design, &nets, &told)).is_ok() {
                wake();
            }
        });
    }

    pub(crate) fn show_loops(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_loops() {
            return;
        }
        self.dock(area);
        let mut own = std::mem::take(&mut self.loops);
        let asked = own.show(&mut self.ui, area);
        self.loops = own;
        match asked {
            Some(Asked::Close) => self.loops_or_not(),
            Some(Asked::Show(reference)) => self.show_part(&reference),
            Some(Asked::Calm(l)) => self.calm_supply(*l),
            None => {}
        }
    }

    fn show_part(&mut self, reference: &str) {
        let part = self.doc.as_ref().and_then(|d| d.pages.as_ref()).and_then(|p| p.design.parts.iter().position(|p| p.reference == reference));
        self.go_to_all(part.map(|p| Goal::Here(Target::Part(p as u32))).into_iter().collect());
    }

    fn calm_supply(&mut self, l: Looked) {
        self.draw_with(move |design| {
            make_calm(design, &l)?;
            let is_one = |r: &String| l.changes.iter().any(|c| c.reference == *r);
            let mut pages: Vec<usize> = design.parts.iter().filter(|p| is_one(&p.reference)).map(|p| design.sheets[p.sheet].page).collect();
            pages.sort_unstable();
            pages.dedup();
            let parts: Vec<String> = l.changes.iter().map(|c| c.reference.clone()).collect();
            let words = Said::join(l.changes.iter().map(|c| say!("{} is {} now", c.reference, c.to)), ", ");
            Ok(Outcome { pages, words: say!("{words}. \"Update the board\" brings it there. Ctrl Z takes it back"), parts })
        });
    }
}

impl Loops {
    fn show(&mut self, ui: &mut Ui, area: Area) -> Option<Asked> {
        self.hear(ui);
        let mut rest = area;
        let bad = self.found().iter().filter(|l| l.steady.is_calm() == Some(false)).count();
        let note: Said = match (self.found().len(), bad) {
            _ if self.is_busy() && self.found.is_none() => Said::default(),
            (0, _) => Said::default(),
            (_, 0) => Said::default(),
            (_, n) => say!("{n} not calm"),
        };
        let mut asked = None;
        if ui.closable(rest.cut_top(theme::HEAD_ROW), Word(Command::Loops.name()), &note, "close loop stability") {
            asked = Some(Asked::Close);
        }
        let found = self.found.take();
        ui.scrolled("loop stability", rest, |ui, at| {
            let inner = at.inset(14.0, 0.0);
            let mut y = at.y + GAP;
            let small = text(theme::SMALL, theme::QUIET);
            let words = say!("A switched supply corrects its output all the time. If the correction comes too late, the output swings.");
            y += ui.paragraph(Area::new(inner.x, y, inner.w, 1e4), words, STEP, small) + GAP;
            match &found {
                Some(all) if all.is_empty() => {
                    let words = say!("No switched supply was found: a chip with a coil at its pin SW, and pins VIN, GND and FB. \"Power supply designer\" draws one.");
                    y += ui.paragraph(Area::new(inner.x, y, inner.w, 1e4), words, STEP, text(theme::BODY, theme::TEXT)) + GAP;
                }
                Some(all) => {
                    for l in all {
                        asked = self.supply(ui, at, &mut y, l).or(asked.take());
                    }
                    y += GAP;
                    y += ui.paragraph(Area::new(inner.x, y, inner.w, 1e4), Word(HOW), STEP, small) + GAP;
                }
                None => y += ui.paragraph(Area::new(inner.x, y, inner.w, 1e4), say!("Looking for supplies…"), STEP, small) + GAP,
            }
            y - at.y
        });
        self.found = found;
        asked
    }

    fn hear(&mut self, ui: &mut Ui) {
        if self.typing.is_none() || ui.blocked {
            return;
        }
        let typed = std::mem::take(&mut ui.input.text);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
        }
        for key in std::mem::take(&mut ui.input.keys) {
            match (key, &mut self.typing) {
                (Key::Escape, _) => self.typing = None,
                (Key::Enter | Key::Tab, _) => self.settle(),
                (key, Some((_, line))) => _ = line.key(key, ui.input.mods),
                _ => {}
            }
        }
    }

    fn field(&mut self, ui: &mut Ui, at: Area, y: &mut f32, l: &Looked, (spot, words): (Spot, &'static str)) {
        let mut row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        *y += theme::BUTTON + 4.0;
        let field = row.cut_right(FIELD);
        let body = text(theme::BODY, theme::TEXT);
        ui.text(row, Side::Left, Word(words), body);
        let r = ui.sense(id(format!("loop field {words}")), field);
        let is_now = self.typing.as_ref().is_some_and(|t| t.0 == spot);
        ui.frame(field, theme::SMALL_RADIUS, theme::FIELD, if is_now { ui.light } else { theme::CONTROL });
        let inner = field.inset(8.0, 0.0);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| is_now) {
            ui.typed(id(("loop typed", spot)), inner, line, 20.0, body);
            // A click elsewhere is an answer, too.
            if ui.input.pressed.is_some() && !r.hovered {
                self.settle();
            }
            return;
        }
        let now = self.written(l, spot);
        ui.text(inner, Side::Right, &now, body);
        if r.clicked {
            self.settle();
            self.typing = Some((spot, Line::new(now)));
        }
    }

    fn supply(&mut self, ui: &mut Ui, at: Area, y: &mut f32, l: &Looked) -> Option<Asked> {
        let is_open = self.picked.as_ref() == Some(&l.reference);
        let (small, body) = (text(theme::SMALL, theme::QUIET), text(theme::BODY, theme::TEXT));
        let (mut row, clicked) = crate::power::row(ui, at, y, theme::ROW, ("loop", l.reference.as_str()));
        let sign = row.cut_left(18.0);
        let least = if let Steady::Known { least, .. } = l.steady { Some(least) } else { None };
        match least {
            Some(d) if d < SWINGS => _ = ui.text(sign, Side::Left, "!", text(theme::BODY, theme::ERROR).medium()),
            Some(d) if d < CALM => _ = ui.text(sign, Side::Left, "!", text(theme::BODY, theme::WARNING).medium()),
            Some(_) => ui.icon(Area { w: 14.0, ..sign }, Icon::Check, 13.0, theme::QUIET),
            None => _ = ui.text(sign, Side::Left, "?", text(theme::BODY, theme::WARNING).medium()),
        }
        let words = say!("{} makes {} V, {}", l.reference, three(l.circuit.output), l.chip);
        ui.text(row, Side::Left, &words, if is_open { body.medium() } else { body });
        if clicked {
            self.typing = None;
            self.picked = (!is_open).then(|| l.reference.clone());
            return (!is_open).then(|| Asked::Show(l.reference.clone()));
        }
        if !is_open {
            return None;
        }
        let inner = at.inset(14.0, 0.0);
        let says = |ui: &mut Ui, y: &mut f32, words: Said, style| {
            *y += ui.paragraph(Area::new(inner.x, *y, inner.w, 1e4), &words, STEP, style) + GAP;
        };
        *y += 4.0;
        says(ui, y, say!("{}.", l.says()), body);
        let then = l.then.as_ref().map(|t| &t.1);
        let mut asked = None;
        if let Some(curves) = &l.curves {
            draw(ui, inner, y, curves, then);
        }
        if !l.changes.is_empty() {
            ui.head(Area::new(at.x, *y, at.w, theme::HEAD_ROW), say!("What makes it calm"), "");
            *y += theme::HEAD_ROW + 4.0;
            for c in &l.changes {
                let mut row = Area::new(inner.x, *y, inner.w, STEP + 2.0);
                *y += row.h;
                ui.text(row.cut_right(inner.w * 0.42), Side::Left, Word(c.role), small);
                ui.text(row, Side::Left, say!("{}: {} instead of {}", c.reference, first(&c.to), first(&c.from)), body);
            }
            *y += 4.0;
            if let Some((steady, _)) = &l.then {
                says(ui, y, say!("The margin is then {}.", steady.words()), body);
            }
            let button = Area::new(inner.x, *y, 170.0, theme::BUTTON);
            *y += button.h + GAP;
            if ui.main_button(say!("Change these parts"), button) {
                asked = Some(Asked::Calm(Box::new(l.clone())));
            }
        }
        for c in &l.check {
            says(ui, y, c.clone(), body);
        }
        ui.head(Area::new(at.x, *y, at.w, theme::HEAD_ROW), say!("Counted with"), "");
        *y += theme::HEAD_ROW + 6.0;
        for spot in [(Spot::Input, word!("Input")), (Spot::Load, word!("Most at the output"))] {
            self.field(ui, at, y, l, spot);
        }
        for c in &l.counts {
            says(ui, y, say!("{c}."), small);
            *y -= 4.0;
        }
        // A chip that is not known, or that somebody described here.
        let is_described = self.typed.get(&l.reference).is_some_and(|t| t.sheet.iter().any(Option::is_some));
        if is_described || l.check.iter().any(|c| c.contains(code("Type it in"))) {
            *y += 4.0;
            ui.head(Area::new(at.x, *y, at.w, theme::HEAD_ROW), say!("From its data sheet"), "");
            *y += theme::HEAD_ROW + 6.0;
            for (spot, words, _) in SHEET {
                self.field(ui, at, y, l, (spot, words));
            }
        }
        *y += GAP;
        asked
    }
}

/// `10k` of `10k 1%`.
fn first(value: &str) -> &str {
    value.split_whitespace().next().unwrap_or(value)
}

fn hertz(v: f64) -> String {
    short(v, "Hz")
}

/// Gain, phase and the jump of the load, one below the other. With other parts in the green of wires.
pub(crate) fn draw(ui: &mut Ui, at: Area, y: &mut f32, now: &Curves, then: Option<&Curves>) {
    let green = theme::surface(ecad_scene::Surface::Ink(ecad_scene::Ink::Wire, None)).on_panel();
    let seen = |c: &Curves, of: fn(&(f64, f64, f64)) -> f64| -> Vec<[f64; 2]> {
        c.gain.iter().filter(|p| p.0 >= FROM).map(|p| [p.0.log10(), of(p)]).collect()
    };
    let (gain, left): (fn(&(f64, f64, f64)) -> f64, fn(&(f64, f64, f64)) -> f64) = (|p| p.1, |p| p.2);
    let end = now.gain.last().map_or(6.0, |p| p.0.log10());
    let along = [FROM.log10(), end.max(FROM.log10() + 1.0)];
    let mut ticks: Vec<(f64, String)> = [1e3f64, 1e4, 1e5, 1e6].into_iter().filter(|h| h.log10() <= along[1]).map(|h| (h.log10(), short(h, ""))).collect();
    if let Some(t) = ticks.last_mut() {
        t.1 = hertz(10f64.powf(t.0).round());
    }
    // Where it is as large as one.
    let crossing = now.gain.windows(2).find(|w| w[0].1 >= 0.0 && w[1].1 < 0.0).map(|w| {
        let part = w[0].1 / (w[0].1 - w[1].1);
        let of = |a: f64, b: f64| a + part * (b - a);
        (10f64.powf(of(w[0].0.log10(), w[1].0.log10())), 0.0, of(w[0].2, w[1].2))
    });
    let more = |of| then.map(|c| (seen(c, of), green)).into_iter().collect::<Vec<_>>();
    let line = |v: f64, words: &str, color: Color| (v, words.to_owned(), color);
    let edge = theme::PANEL_EDGE;
    let one = Plot {
        words: if then.is_some() { say!("Gain in dB, green with other parts") } else { say!("Gain in dB") },
        trace: seen(now, gain),
        more: more(gain),
        band: None,
        along,
        up: [-45.0, 65.0],
        ticks: ticks.clone(),
        levels: vec![line(0.0, "0", theme::CONTROL), line(40.0, "40", edge), line(-40.0, "-40", edge)],
        limit: None,
        dot: crossing.map(|c| ([c.0.log10(), 0.0], Some(hertz(c.0).into()))),
    };
    one.show(ui, at, y, |f, v| say!("{v:.0} dB at {}", hertz(10f64.powf(f))));
    let two = Plot {
        words: say!("Degrees left until it swings, calm from 45"),
        trace: seen(now, left),
        more: more(left),
        band: None,
        along,
        up: [-60.0, 180.0],
        ticks,
        levels: vec![line(0.0, "0", theme::ERROR), line(CALM, "45", theme::CONTROL), line(135.0, "135", edge)],
        limit: None,
        dot: crossing.map(|c| ([c.0.log10(), c.2], Some(format!("{:.0}°", c.2).into()))),
    };
    two.show(ui, at, y, |f, v| say!("{v:.0}° at {}", hertz(10f64.powf(f))));
    let long = [Some(now), then].into_iter().flatten().filter_map(|c| c.jump.curve.last()).map(|p| p.0).fold(1e-6, f64::max);
    let of = |c: &Curves| -> Vec<[f64; 2]> { c.jump.curve.iter().map(|p| [p.0, 1e3 * p.1]).collect() };
    let trace = of(now);
    let drawn = say!("Output in mV after {} A more", three(now.amps));
    let words = match (trace.is_empty(), then) {
        (false, _) => drawn,
        (true, Some(_)) => say!("{drawn} (now: swings on)"),
        (true, None) => {
            let words = say!("If more current is drawn at once, the output swings without an end.");
            *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), words, STEP, text(theme::SMALL, theme::ERROR)) + GAP;
            return;
        }
    };
    let ends = |f: fn(f64, f64) -> f64, from: f64| trace.iter().chain(then.map(of).unwrap_or_default().iter()).map(|p| p[1]).fold(from, f);
    // One that swings goes anywhere.
    let (low, high) = (ends(f64::min, -5.0).max(-1500.0), ends(f64::max, 5.0).min(1500.0));
    let each = plot::step(high - low, 3.5);
    let first = (low / each).ceil() as i64;
    let levels = (first..).map(|i| i as f64 * each).take_while(|v| *v <= high);
    let three = Plot {
        words,
        trace: trace.clone(),
        more: then.map(|c| (of(c), green)).into_iter().collect(),
        band: None,
        along: [0.0, long],
        up: [low * 1.15, high * 1.15],
        ticks: plot::times([0.0, long], 0.0),
        levels: levels.map(|v| (v, format!("{v:.0}"), if v == 0.0 { theme::CONTROL } else { edge })).collect(),
        limit: None,
        dot: None,
    };
    three.show(ui, at, y, |t, v| say!("{v:.0} mV after {}", plot::seconds(t)));
}

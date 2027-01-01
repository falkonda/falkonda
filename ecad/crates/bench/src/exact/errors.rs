//! What makes a reading wrong, and by how much: each cause is moved to the end of what it may be off, and a turned
//! solution of the circuit tells what that does to the number.

use super::converter::{Against, Converter};
use super::figures::{Figures, Source};
use super::mesh::{Item, Reach};
use super::meter::{Drive, Here, Meter};
use super::path::Stands;
use super::{Ask, Cause, Hiss, Lacks, Why};
use crate::element::Does;
use crate::noise::Noise;
use crate::view::View;
use crate::{Bench, known, spread};
use ecad_board::NetId;
use std::collections::HashMap;

/// Boltzmann's constant times 25 °C, and the charge of an electron.
const WARM: f64 = 1.380649e-23 * 298.15;
const CHARGE: f64 = 1.602e-19;
/// What is usual for resistors on the surface that nothing is told of: how much they change for a degree, and in
/// their first 1,000 hours.
const PPM: f64 = 100e-6;
/// Those of 0.1 % and better are made of thin film, which changes a quarter as much.
const THIN: f64 = 25e-6;
const AGES: f64 = 5e-4;
/// The same of supplies and references without figures.
const HELD: f64 = 0.05;
/// How loud what a converter can't help is, if its steps are all that is known.
const STEP: f64 = 0.288_675;
/// The lowest frequency that still counts as noise, in hertz. What is slower is drift.
const SLOWEST: f64 = 0.1;
const PER_DECADE: f64 = 12.0;

fn step(number: f64) -> &'static str {
    if number == 1.0 { "step" } else { "steps" }
}

/// What one cause does, in parts of the whole range.
#[derive(Clone, Debug)]
pub(crate) struct Push {
    pub part: Option<u32>,
    pub why: Why,
    pub told: String,
    pub is_usual: bool,
    pub new: f64,
    pub warm: f64,
    pub aged: f64,
    /// What is left of it after the program was set right, if that is known.
    pub left: Option<f64>,
    /// Done in the unit of what is measured already.
    pub is_own: bool,
}

pub(crate) struct Teller<'a, 'b> {
    pub bench: &'a Bench<'b>,
    pub meter: &'a Meter,
    pub own: Option<&'a Converter>,
    pub ask: &'a Ask,
    pub celsius: &'a [f64],
    pub figures: HashMap<u32, Figures>,
}

fn percent(part: f64) -> String {
    let p = part * 100.0;
    let places = if p >= 0.1 { 2 } else { 4 };
    let text = format!("{p:.places$}");
    format!("{} %", text.trim_end_matches('0').trim_end_matches('.'))
}

/// The change for a degree that the name of a part tells: `25ppm`.
fn ppm(about: &str) -> Option<f64> {
    let words = about.split(|c: char| c.is_whitespace() || matches!(c, '_' | ',' | '(' | ')' | '±'));
    words.filter_map(|w| w.split("PPM").next().filter(|_| w.contains("PPM"))?.parse::<f64>().ok()).find(|p| (0.05..2000.0).contains(p)).map(|p| p * 1e-6)
}

impl Teller<'_, '_> {
    fn view(&self) -> View<'_> {
        self.bench.view()
    }

    fn figures(&self, part: u32) -> &Figures {
        static NONE: std::sync::LazyLock<Figures> = std::sync::LazyLock::new(Figures::default);
        self.figures.get(&part).unwrap_or(&NONE)
    }

    /// How many degrees a part gets away from 25 °C, with what it is warmed by on the board.
    fn degrees(&self, part: Option<u32>) -> f64 {
        let (low, high) = self.ask.warm;
        let own = part.and_then(|p| self.celsius.get(p as usize)).map_or(0.0, |c| (c - self.bench.around).max(0.0));
        (high + own - 25.0).abs().max((25.0 - low - own).abs())
    }

    /// Most changes get smaller and smaller: after four times the hours they have doubled.
    fn ages(&self) -> f64 {
        (self.ask.years * 8766.0 / 1000.0).sqrt()
    }

    /// How much something holds its voltage off by: a part of it when new, for a degree, and after 1,000 hours.
    fn held(&self, net: NetId, element: Option<usize>) -> (Option<u32>, Why, String, bool, [f64; 3]) {
        let view = self.view();
        let Some(i) = element else {
            return (None, Why::Supply, format!("{}, ±{}", view.net_name(net), percent(HELD)), true, [HELD, 0.0, 0.0]);
        };
        let e = &self.bench.elements[i];
        let part = Some(e.part).filter(|p| (*p as usize) < self.bench.roles.parts.len());
        let figures = part.map(|p| self.figures(p).clone()).unwrap_or_default();
        let is_source = matches!(e.does, Does::Source { .. });
        let names = part.map(|p| view.names(p)).unwrap_or_default();
        let why = if !is_source && (known::reference(&names).is_some() || matches!(e.does, Does::Shunt { .. })) { Why::Reference } else { Why::Supply };
        let told = part.and_then(|p| spread::told(&view, p));
        let (off, is_usual) = match (figures.most("tol"), told) {
            (Some((t, _)), _) => (t, false),
            (_, Some(t)) => (t, false),
            _ if is_source => (HELD, true),
            _ => match part.map(|p| view.accuracy(p)) {
                Some((v, true)) => (v, false),
                _ if why == Why::Reference => (0.01, true),
                Some((v, _)) => (v, true),
                None => (HELD, true),
            },
        };
        // Two resistors may set it, which count by themselves.
        let set = self.bench.sets.iter().find(|s| s.element == i);
        let by: f64 = set.map_or(0.0, |s| {
            let tolerance = |p: u32| spread::told(&view, p).unwrap_or(0.01);
            s.by.iter().map(|(p, much)| (much * tolerance(*p)).powi(2)).sum::<f64>().sqrt()
        });
        let warm = figures.most("tc").map_or(if why == Why::Reference { 50e-6 } else { 0.0 }, |t| t.0);
        let aged = figures.most("age").map_or(if why == Why::Reference { 50e-6 } else { 0.0 }, |t| t.0);
        let with = if by > 0.0 { format!(", with the resistors that set it ±{}", percent(off + by)) } else { String::new() };
        let text = format!("{}, ±{}{with}", view.net_name(net), percent(off));
        (part, why, text, is_usual, [off + by, warm, aged])
    }

    /// Everything that moves the reading while `x` is measured, without noise.
    pub fn pushes(&self, x: f64) -> Option<(Here, Vec<Push>)> {
        let here = self.meter.at(x)?;
        let looks = self.meter.eye.looks;
        let reach = here.mesh.reach(0.0, &here.rest, &looks)?;
        let mut out: Vec<Push> = Vec::new();
        let view = self.view();
        let volts = |n: usize| here.rest.volts(n);
        for (i, (item, stands)) in here.mesh.items.iter().zip(&self.meter.path.stands).enumerate() {
            match (item, *stands) {
                (Item::Ohms { ends, ohms }, Stands::Resistor(part)) if !matches!(self.meter.drive, Drive::Ohms(own, _) if own == i) => {
                    let one = reach.amps([ends[1], ends[0]]) * (volts(ends[0]) - volts(ends[1])) / ohms;
                    if part as usize >= self.bench.roles.parts.len() || view.part_kind(part) != ecad_roles::Kind::Resistor {
                        continue;
                    }
                    let told = spread::told(&view, part).or_else(|| self.figures(part).number("tol"));
                    let usual = if view.footprint(part).lib_id.contains("THT") { 0.05 } else { 0.01 };
                    let about = view.about(part);
                    let warm = ppm(&about).or_else(|| self.figures(part).number("tc"));
                    let off = told.unwrap_or(usual);
                    let warm = warm.unwrap_or(if off < 1.5e-3 { THIN } else { PPM });
                    out.push(Push {
                        part: Some(part),
                        why: Why::Resistor,
                        told: format!("±{}, {:.0} ppm/K", percent(off), warm * 1e6),
                        is_usual: told.is_none(),
                        new: one * off,
                        warm: one * warm * self.degrees(Some(part)),
                        // Exact ones also stay as they are for longer.
                        aged: one * AGES.min(off / 10.0) * self.ages(),
                        is_own: false,
                        left: None,
                    });
                }
                (Item::Volts { volts: held, .. }, Stands::Held(net, element)) => {
                    let (part, why, told, is_usual, [new, warm, aged]) = self.held(net, element);
                    let one = reach.volts(i) * held;
                    out.push(Push { part, why, told, is_usual, new: one * new, warm: one * warm * self.degrees(part), aged: one * aged * self.ages(), is_own: false, left: None });
                }
                (Item::Amplifier { .. }, Stands::Amplifier(part)) => {
                    self.offset(part, reach.volts(i), &mut out);
                }
                (Item::Law { law, .. } | Item::Flow { law, .. }, Stands::Chip(part)) => {
                    let amps = |k: usize| here.rest.amps(k);
                    let (_, slopes) = law.line(&volts, &amps);
                    let gate = self.meter.path.gates.iter().find(|g| g.item == i && g.is_plus);
                    let of = |node: usize| slopes.iter().filter(|s| s.0 == super::formula::Place::Node(node)).map(|s| s.1).sum::<f64>();
                    // One volt more out of it.
                    let one = match item {
                        Item::Flow { ends, .. } => reach.amps(*ends),
                        _ => reach.volts(i),
                    };
                    if let Some(gate) = gate {
                        let times = of(gate.node);
                        self.offset(part, one * times, &mut out);
                        let gates = self.meter.path.gates.iter().filter(|g| g.item == i);
                        let made: f64 = gates.map(|g| of(g.node) * volts(g.node)).sum();
                        self.gain(part, one * made, &mut out);
                    }
                }
                _ => {}
            }
        }
        // Small currents into inputs.
        let mut done: Vec<(u32, usize)> = Vec::new();
        for gate in &self.meter.path.gates {
            if done.contains(&(gate.part, gate.item)) {
                continue;
            }
            done.push((gate.part, gate.item));
            if here.mesh.is_open(gate.node) {
                continue;
            }
            let pair: Vec<f64> = self.meter.path.gates.iter().filter(|g| (g.part, g.item) == (gate.part, gate.item)).map(|g| reach.amps([0, g.node])).collect();
            let figures = self.figures(gate.part);
            if let Some((ib, source)) = figures.most("ib") {
                let differ = figures.most("ios").map(|f| f.0);
                let sum: f64 = pair.iter().sum();
                let apart: f64 = pair.iter().map(|p| p.abs()).sum();
                let new = match differ {
                    Some(ios) => sum.abs() * ib + apart * ios / 2.0,
                    None => apart * ib,
                };
                let told = format!("bias current up to {}", super::sensor::Unit::Amps.text(ib));
                // It doubles every 10 °C in inputs that are gates.
                let more = if ib < 1e-9 { 2f64.powf((self.ask.warm.1 - 25.0) / 10.0) - 1.0 } else { 0.0 };
                out.push(Push { part: Some(gate.part), why: Why::Bias, told, is_usual: source == Source::Usual, new, warm: new * more, aged: 0.0, is_own: false, left: None });
            }
        }
        self.sensor(x, &mut out);
        self.converter(&here, &reach, &mut out);
        out.retain(|p| p.new != 0.0 || p.warm != 0.0 || p.aged != 0.0);
        Some((here, out))
    }

    fn offset(&self, part: u32, one: f64, out: &mut Vec<Push>) {
        let figures = self.figures(part);
        let volts = |v: f64| super::sensor::Unit::Volts.text(v);
        let Some((vos, _)) = figures.most("vos") else { return };
        let drift = figures.usual("drift").map(|d| d.0);
        let with = drift.map_or(String::new(), |d| format!(", {}/K", volts(d)));
        out.push(Push { part: Some(part), why: Why::Offset, told: format!("offset up to {}{with}", volts(vos)), is_usual: false, new: one * vos, warm: one * drift.unwrap_or(0.0) * self.degrees(Some(part)), aged: 0.0, is_own: false, left: None });
    }

    fn gain(&self, part: u32, made: f64, out: &mut Vec<Push>) {
        let figures = self.figures(part);
        let Some((off, _)) = figures.most("gerr") else { return };
        let drift = figures.most("gdrift").map_or(0.0, |d| d.0);
        out.push(Push { part: Some(part), why: Why::Gain, told: format!("gain ±{}", percent(off)), is_usual: false, new: made * off, warm: made * drift * self.degrees(Some(part)), aged: 0.0, is_own: false, left: None });
    }

    /// What the sensor itself is off by.
    fn sensor(&self, x: f64, out: &mut Vec<Push>) {
        let own = Some(self.meter.part).filter(|p| (*p as usize) < self.bench.roles.parts.len());
        if let Some(sensor) = self.meter.sensor {
            for (told, off) in sensor.own(x) {
                out.push(Push { part: own, why: Why::Sensor, told, is_usual: false, new: off, warm: 0.0, aged: 0.0, is_own: true, left: None });
            }
            return;
        }
        let Some(part) = own else { return };
        let figures = self.figures(part);
        if let Some((off, _)) = figures.most("total") {
            out.push(Push { part: own, why: Why::Sensor, told: format!("±{}", self.meter.unit.text(off)), is_usual: false, new: off, warm: 0.0, aged: 0.0, is_own: true, left: None });
        }
        if let Some((off, _)) = figures.most("gerr") {
            out.push(Push { part: own, why: Why::Sensor, told: format!("±{} of what it feels", percent(off)), is_usual: false, new: off * x, warm: 0.0, aged: 0.0, is_own: true, left: None });
        }
    }

    fn converter(&self, here: &Here, reach: &Reach, out: &mut Vec<Push>) {
        let Some(own) = self.own else { return };
        let eye = self.meter.eye;
        let figures = self.figures(own.part);
        let part = Some(own.part);
        let mut add = |why: Why, told: String, new: f64, warm: f64, left: Option<f64>| {
            out.push(Push { part, why, told, is_usual: false, new, warm, aged: 0.0, is_own: false, left });
        };
        let degrees = self.degrees(part);
        let full = eye.looks.full(&here.rest).abs();
        let volts = |v: f64| super::sensor::Unit::Volts.text(v);
        if let Some(steps) = eye.steps {
            let in_steps = |key: &str| figures.most(key).map(|(v, _)| (v, v / steps));
            let parts = ["off", "gerr", "inl", "offv"].iter().filter(|k| figures.most(k).is_some()).count();
            let bend = in_steps("inl");
            let range = own.ranges.get(self.ask.range.unwrap_or(own.usual)).copied().unwrap_or(full);
            let altogether = figures.at("totalv", "r", range).map(|t| (format!("off by up to {} altogether", volts(t.0)), t.0 / full));
            let altogether = altogether.or_else(|| in_steps("total").filter(|_| parts < 2).map(|(v, part)| (format!("off by up to {v} steps altogether"), part)));
            if let Some((told, part)) = altogether {
                // Sheets count half a step into that. Its line stays bent after the program was set right.
                let left = bend.map_or(part / 2.0, |b| b.1) + 0.5 / steps;
                add(Why::Converter, told, part, 0.0, Some(left));
            } else {
                if let Some((v, part)) = in_steps("off") {
                    add(Why::ConverterOffset, format!("zero off by up to {v} {}", step(v)), part, 0.0, None);
                }
                if let Some((v, part)) = bend {
                    add(Why::Bend, format!("its line bends by up to {v} {}", step(v)), part, 0.0, Some(part));
                }
                add(Why::Steps, format!("{steps} steps"), 0.5 / steps, 0.0, Some(0.5 / steps));
            }
        }
        if let Some((v, _)) = figures.most("offv") {
            let drift = figures.most("offdrift").map_or(0.0, |d| d.0);
            add(Why::ConverterOffset, format!("zero off by up to {}", volts(v)), v / full, drift * degrees / full, None);
        }
        if let Some((v, _)) = figures.most("gerr") {
            let drift = figures.most("gdrift").map_or(0.0, |d| d.0);
            let with = if own.against == Against::Own { ", with its reference" } else { "" };
            add(Why::ConverterGain, format!("±{} of what it reads{with}", percent(v)), here.read * v, here.read * drift * degrees, None);
        }
        let (plus, minus) = (eye.looks.plus, eye.looks.minus);
        let across = here.rest.volts(plus) - here.rest.volts(minus);
        if let Some(zin) = figures.number("zin") {
            let amps = across / zin;
            add(Why::Load, format!("its input resists {}", super::sensor::Unit::Ohms.text(zin)), reach.amps([plus, minus]) * amps, 0.0, None);
        }
        // What it takes at the pin of its reference makes that one lower, if a resistor is in front of it.
        if let (Some(amps), Some([a, b])) = (figures.number("iref"), eye.looks.against) {
            add(Why::Load, format!("its reference takes {}", super::sensor::Unit::Amps.text(amps)), reach.amps([a, b]) * amps, 0.0, None);
        }
        if let Some((leak, _)) = figures.most("leak") {
            let both = reach.amps([0, plus]).abs() + if minus == 0 { 0.0 } else { reach.amps([0, minus]).abs() };
            add(Why::Leak, format!("its input leaks up to {}", super::sensor::Unit::Amps.text(leak)), both * leak, 0.0, None);
        }
        // It takes a sip of charge with every sample. Without a capacitor that comes through the circuit in time or not.
        if let (Some(cs), Some(ts)) = (figures.number("cs"), figures.number("ts")) {
            let held: f64 = here.mesh.items.iter().filter_map(|i| match i {
                Item::Farads { ends, farads } if ends.contains(&plus) => Some(*farads),
                _ => None,
            }).sum();
            let ohms = reach.amps([0, plus]).abs() * full;
            let after = if held > 50.0 * cs { cs / held } else { (-ts / ((ohms + 1.0) * (cs + held))).exp() };
            if after > 1e-6 && held <= 50.0 * cs {
                add(Why::Settle, format!("{} in front of it, and no capacitor", super::sensor::Unit::Ohms.text(ohms)), here.read * after, 0.0, None);
            }
        }
    }

    /// Everything that shakes the reading while `x` is measured, in parts of the whole range.
    pub fn hiss(&self, here: &Here, noise: Option<&Noise>) -> Vec<(Hiss, f64)> {
        let meter = self.meter;
        let looks = meter.eye.looks;
        let figures = self.own.map(|o| self.figures(o.part)).cloned().unwrap_or_default();
        let count = f64::from(self.ask.samples.max(1));
        // One that adds up for a while doesn't see what is faster.
        let rate = self.ask.rate.or(figures.number("rate"));
        let adds_up = figures.number("rate").is_some();
        let (slow, fast) = self.ask.band.unwrap_or((SLOWEST, if adds_up { 3.0 * rate.unwrap_or(1e3) } else { figures.number("band").unwrap_or(1e7) }));
        let sinc = |x: f64| if x.abs() < 1e-6 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
        let passes = |hertz: f64| -> f64 {
            if self.ask.band.is_some() {
                return 1.0;
            }
            let many = match rate {
                _ if count == 1.0 => 1.0,
                Some(rate) if hertz < rate / 2.0 => (sinc(hertz * count / rate) / sinc(hertz / rate)).powi(2).max(0.0),
                Some(_) => 1.0 / count,
                None => if hertz < 10.0 { 1.0 } else { 1.0 / count },
            };
            many * if adds_up { rate.map_or(1.0, |r| sinc(hertz / r).powi(2)) } else { 1.0 }
        };
        let steps = ((fast / slow).log10() * PER_DECADE).ceil().max(2.0) as usize;
        let grid: Vec<f64> = (0..=steps).map(|k| slow * (fast / slow).powf(k as f64 / steps as f64)).collect();
        let reaches: Vec<Option<Reach>> = grid.iter().map(|f| here.mesh.reach(*f, &here.rest, &looks)).collect();
        // The sum over all frequencies of what one source gives.
        let sum = |density: &dyn Fn(f64, &Reach) -> f64| -> f64 {
            let at = |k: usize| reaches[k].as_ref().map_or(0.0, |r| density(grid[k], r) * passes(grid[k]));
            let all: Vec<f64> = (0..grid.len()).map(at).collect();
            (1..grid.len()).map(|k| {
                // Straight lines on paper with decades.
                let (f, g, a, b) = (grid[k - 1], grid[k], all[k - 1], all[k]);
                if a <= 0.0 || b <= 0.0 {
                    return (a + b) / 2.0 * (g - f);
                }
                let n = (b / a).ln() / (g / f).ln();
                if (n + 1.0).abs() < 1e-6 { a * f * (g / f).ln() } else { a * f / (n + 1.0) * ((g / f).powf(n + 1.0) - 1.0) }
            }).sum::<f64>().sqrt()
        };
        let mut out: Vec<(Hiss, f64)> = Vec::new();
        for (i, (item, stands)) in here.mesh.items.iter().zip(&meter.path.stands).enumerate() {
            match item {
                Item::Ohms { ends, ohms } if *ohms > 0.01 => {
                    let size = sum(&|_, r| r.of_amps(*ends).powi(2) * 4.0 * WARM / ohms);
                    let part = match stands {
                        Stands::Resistor(p) | Stands::Inside(p) | Stands::Driven(p) => Some(*p),
                        _ => Some(meter.part).filter(|p| (*p as usize) < self.bench.roles.parts.len()),
                    };
                    out.push((Hiss { part, why: Why::Resistor, told: "warmth".to_owned(), rms: 0.0 }, size));
                }
                Item::Amplifier { .. } | Item::Law { .. } | Item::Flow { .. } => {
                    let (Stands::Amplifier(part) | Stands::Chip(part)) = *stands else { continue };
                    let figures = self.figures(part);
                    let gates: Vec<_> = meter.path.gates.iter().filter(|g| g.item == i).collect();
                    let times = match item {
                        Item::Law { law, .. } | Item::Flow { law, .. } => {
                            let (_, slopes) = law.line(&|n| here.rest.volts(n), &|k| here.rest.amps(k));
                            let plus = gates.iter().find(|g| g.is_plus).map(|g| g.node);
                            plus.map_or(1.0, |n| slopes.iter().filter(|s| s.0 == super::formula::Place::Node(n)).map(|s| s.1).sum())
                        }
                        _ => 1.0,
                    };
                    let through = |r: &Reach| times * match item {
                        Item::Flow { ends, .. } => r.of_amps(*ends),
                        _ => r.of_volts(i),
                    };
                    let mut all = 0.0;
                    if let Some(en) = figures.number("en") {
                        let corner = figures.number("corner").unwrap_or(0.0);
                        all += sum(&|f, r| (through(r) * en).powi(2) * (1.0 + corner / f)).powi(2);
                    }
                    let current = figures.number("in").or_else(|| figures.number("ib").map(|ib| (2.0 * CHARGE * ib.abs()).sqrt()));
                    if let Some(own) = current {
                        for g in &gates {
                            all += sum(&|_, r| (r.of_amps([0, g.node]) * own).powi(2)).powi(2);
                        }
                    }
                    if all > 0.0 {
                        let told = figures.number("en").map_or("noise".to_owned(), |en| format!("{:.3} nV/√Hz", en * 1e9));
                        out.push((Hiss { part: Some(part), why: Why::Offset, told, rms: 0.0 }, all.sqrt()));
                    }
                }
                Item::Volts { .. } => {
                    let Stands::Held(_, Some(element)) = *stands else { continue };
                    let part = self.bench.elements[element].part;
                    let figures = self.figures(part);
                    let (slow, white) = (figures.number("npp"), figures.number("nd"));
                    if slow.is_some() || white.is_some() {
                        // From 0.1 to 10 Hz it goes up and down by 6.6 times its rms.
                        let flat = slow.map_or(0.0, |s| (s / 6.6).powi(2) / 100f64.ln());
                        let size = sum(&|f, r| r.of_volts(i).powi(2) * (flat / f + white.unwrap_or(0.0).powi(2)));
                        out.push((Hiss { part: Some(part), why: Why::Reference, told: "noise of the reference".to_owned(), rms: 0.0 }, size));
                    }
                }
                _ => {}
            }
        }
        self.ripple(here, noise, &passes, fast, &mut out);
        // The capacitance of an input works with the resistors before it, which the mesh has already. The converter adds
        // its own.
        if let Some(own) = self.own {
            let full = looks.full(&here.rest).abs();
            let steps = meter.eye.steps;
            let told = figures.at("noise", "r", own.ranges[self.ask.range.unwrap_or(own.usual).min(own.ranges.len() - 1)]);
            let loud = told.map(|(v, _)| v / full).or_else(|| Some(figures.number("nlsb")? / steps?));
            let rough = steps.map_or(0.0, |s| STEP / s);
            let all = loud.map_or(rough, |l| if l > rough { l } else { l.hypot(rough) });
            if all > 0.0 {
                let text = if loud.is_some() { "its own noise" } else { "its steps" };
                // Without noise the same step comes again and again.
                let many = if loud.is_some_and(|l| l > rough) { count.sqrt() } else { 1.0 };
                out.push((Hiss { part: Some(own.part), why: Why::Steps, told: text.to_owned(), rms: 0.0 }, all / many));
            }
        }
        out.retain(|h| h.1 > 0.0);
        out
    }

    /// What converters of the board leave on the supplies.
    fn ripple(&self, here: &Here, noise: Option<&Noise>, passes: &dyn Fn(f64) -> f64, fast: f64, out: &mut Vec<(Hiss, f64)>) {
        let Some(noise) = noise else { return };
        let looks = self.meter.eye.looks;
        for hum in &noise.supplies {
            for ripple in hum.ripples.iter().filter(|r| r.volts > 0.0 && r.hertz < fast) {
                let Some(reach) = here.mesh.reach(ripple.hertz, &here.rest, &looks) else { continue };
                let mut all = 0.0;
                for (i, stands) in self.meter.path.stands.iter().enumerate() {
                    // The supply that is measured shakes as well, and not only those around it.
                    let is_measured = self.meter.path.measured == Some(hum.net) && matches!(self.meter.drive, Drive::Volts(own) if own == i);
                    if is_measured || matches!(stands, Stands::Held(net, _) if *net == hum.net) {
                        all += reach.of_volts(i);
                    }
                }
                for (i, _) in self.meter.path.feeds.iter().filter(|f| f.1 == hum.net) {
                    let (Stands::Amplifier(part) | Stands::Chip(part)) = self.meter.path.stands[*i] else { continue };
                    let figures = self.figures(part);
                    let Some(psrr) = figures.number("psrr") else { continue };
                    let speed = ecad_roles::amps::find(&self.view().names(part)).map_or(1e6, |a| a.speed);
                    let less = 10f64.powf(-psrr.abs() / 20.0).max((ripple.hertz / speed).min(1.0));
                    all += reach.of_volts(*i) * less;
                }
                let size = all * ripple.volts / 8f64.sqrt() * passes(ripple.hertz).sqrt();
                if size > 0.0 {
                    let told = format!("{} of ripple on {} at {:.0} kHz", super::sensor::Unit::Volts.text(ripple.volts), self.view().net_name(hum.net), ripple.hertz / 1e3);
                    out.push((Hiss { part: Some(ripple.part), why: Why::Ripple, told, rms: 0.0 }, size));
                }
            }
        }
    }

    /// What should be known for a full answer, and isn't.
    pub fn lacks(&self) -> Vec<(u32, Lacks)> {
        let mut out: Vec<(u32, Lacks)> = Vec::new();
        let mut add = |part: u32, what: Lacks| {
            if !out.contains(&(part, what)) {
                out.push((part, what));
            }
        };
        for stands in &self.meter.path.stands {
            let (Stands::Amplifier(part) | Stands::Chip(part)) = *stands else { continue };
            let figures = self.figures(part);
            if part == self.meter.part && self.meter.sensor.is_none() {
                if figures.most("total").is_none() && figures.most("gerr").is_none() {
                    add(part, Lacks::Total);
                }
                continue;
            }
            if figures.most("vos").is_none() {
                add(part, Lacks::Offset);
            } else if figures.usual("drift").is_none() {
                add(part, Lacks::Drift);
            }
            let is_open = |g: &super::path::Gate| g.part == part && self.meter.path.mesh.is_open(g.node);
            if self.meter.path.gates.iter().any(is_open) {
                add(part, Lacks::Open);
            }
            if figures.number("en").is_none() {
                add(part, Lacks::Noise);
            }
            if matches!(stands, Stands::Chip(_)) && figures.most("gerr").is_none() {
                add(part, Lacks::Gain);
            }
        }
        if let Some(own) = self.own {
            let figures = self.figures(own.part);
            if self.meter.eye.steps.is_none() {
                add(own.part, Lacks::Bits);
            }
            if ["total", "totalv", "inl", "off", "offv", "gerr"].iter().all(|k| figures.most(k).is_none()) {
                add(own.part, Lacks::Total);
            }
            if own.against == Against::Own && ["gerr", "total", "totalv"].iter().all(|k| figures.most(k).is_none()) {
                add(own.part, Lacks::Reference);
            }
        }
        out
    }

    /// Parts whose figures are only remembered.
    pub fn remembered(&self) -> Vec<u32> {
        let parts = self.meter.path.stands.iter().filter_map(|s| match *s {
            Stands::Amplifier(p) | Stands::Chip(p) => Some(p),
            Stands::Held(_, Some(e)) => Some(self.bench.elements[e].part).filter(|p| (*p as usize) < self.bench.roles.parts.len()),
            _ => None,
        });
        let mut out: Vec<u32> = parts.chain(self.own.map(|o| o.part)).filter(|p| self.figures(*p).is_remembered()).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    pub fn cause(&self, push: &Push, slope: f64, set: f64) -> Cause {
        let per = if push.is_own { 1.0 } else { slope.abs() };
        Cause { part: push.part, why: push.why, told: push.told.clone(), is_usual: push.is_usual, new: push.new.abs() / per, set, warm: push.warm.abs() / per, aged: push.aged.abs() / per }
    }
}

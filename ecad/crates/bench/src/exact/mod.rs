//! How exactly a board measures: a weight, a temperature, a current, from where it comes in to the number in the
//! program.
//!
//! The way from a converter back to what it measures is found on the board (`path.rs`, `meter.rs`), and becomes a
//! small circuit. Each part on it may be off by what its data sheet or the drawing tells, and each makes noise
//! (`errors.rs`). What isn't known is said, and never guessed.

mod all;
mod converter;
mod errors;
mod figures;
mod formula;
mod mesh;
mod meter;
mod path;
mod sensor;
mod tell;

pub use all::{Exacts, Reading};
pub use sensor::{Sensor, Unit};

use crate::noise::Noise;
use crate::view::View;
use crate::{Bench, State};
use converter::{Against, Converter};
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind, PadRef};
use errors::Teller;
use figures::Figures;
use meter::Meter;
use path::{Stands, Start};
use rayon::prelude::*;
use std::collections::HashMap;

/// What a person says about it.
#[derive(Clone, PartialEq, Debug)]
pub struct Ask {
    /// From how cold to how warm it gets around the board, in °C.
    pub warm: (f64, f64),
    /// How old it gets.
    pub years: f64,
    /// So many samples the program takes the mean of.
    pub samples: u32,
    /// How many samples a second there are, if the converter doesn't say.
    pub rate: Option<f64>,
    /// Only noise between these frequencies counts, in hertz.
    pub band: Option<(f64, f64)>,
    /// Where it is looked at, in the unit of what is measured.
    pub at: Option<f64>,
    /// What hangs at a connector, or what a part is.
    pub sensors: Vec<(u32, Sensor)>,
    /// The range of a converter that the program takes, by its place among them.
    pub range: Option<usize>,
}

impl Default for Ask {
    fn default() -> Ask {
        Ask { warm: (0.0, 50.0), years: 10.0, samples: 1, rate: None, band: None, at: None, sensors: Vec::new(), range: None }
    }
}

/// Where a measurement ends, and where it may begin.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ends {
    /// Where the number is made, or the voltage is looked at.
    pub plus: PadRef,
    pub minus: Option<PadRef>,
    /// Where it comes in, if a person chose that.
    pub from: Option<u32>,
}

/// Where something wrong comes from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Why {
    Resistor,
    /// An amplifier that sees a voltage where there is none.
    Offset,
    Bias,
    Gain,
    Reference,
    Supply,
    Sensor,
    /// A converter of which only the sum of all its errors is known.
    Converter,
    ConverterOffset,
    ConverterGain,
    Bend,
    Steps,
    /// What the input of the converter takes.
    Load,
    Leak,
    /// The voltage isn't there yet when it is sampled.
    Settle,
    Ripple,
}

impl Why {
    /// In a word or two.
    pub fn says(self) -> &'static str {
        match self {
            Why::Resistor => "resistor",
            Why::Offset => "amplifier",
            Why::Bias => "bias current",
            Why::Gain => "gain",
            Why::Reference => "reference",
            Why::Supply => "supply",
            Why::Sensor => "sensor",
            Why::Converter => "converter",
            Why::ConverterOffset => "zero of the converter",
            Why::ConverterGain => "gain of the converter",
            Why::Bend => "line of the converter",
            Why::Steps => "steps of the converter",
            Why::Load => "load by the converter",
            Why::Leak => "leak of the converter",
            Why::Settle => "too slow for the converter",
            Why::Ripple => "ripple",
        }
    }
}

/// Something that makes the number wrong, in the unit of what is measured.
#[derive(Clone, PartialEq, Debug)]
pub struct Cause {
    pub part: Option<u32>,
    pub why: Why,
    /// The figure that it comes from: `±1 %, 100 ppm/K`.
    pub told: String,
    /// Whether that is only what is usual, as nothing tells it.
    pub is_usual: bool,
    /// At 25 °C and fresh from the factory.
    pub new: f64,
    /// What is left of that after the program was set right at two points.
    pub set: f64,
    /// What warmth and age add.
    pub warm: f64,
    pub aged: f64,
}

/// What shakes the number, in the unit of what is measured.
#[derive(Clone, PartialEq, Debug)]
pub struct Hiss {
    pub part: Option<u32>,
    pub why: Why,
    pub told: String,
    pub rms: f64,
}

/// A figure that nobody told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lacks {
    Offset,
    Drift,
    Noise,
    Gain,
    Total,
    Bits,
    Reference,
    Open,
}

impl Lacks {
    pub fn says(self) -> &'static str {
        match self {
            Lacks::Offset => "its offset",
            Lacks::Drift => "how its offset moves with warmth",
            Lacks::Noise => "its noise",
            Lacks::Gain => "how exact its gain is",
            Lacks::Total => "how exact it is",
            Lacks::Bits => "how many steps it has",
            Lacks::Reference => "how exact its reference is",
            Lacks::Open => "where the current of its inputs flows to",
        }
    }

    /// How to write it into the field `Figures` of the part.
    pub fn key(self) -> &'static str {
        match self {
            Lacks::Open => "",
            Lacks::Offset => "vos=-~-~0.001",
            Lacks::Drift => "drift=1e-6",
            Lacks::Noise => "en=10e-9",
            Lacks::Gain | Lacks::Reference => "gerr=-~-~0.01",
            Lacks::Total => "total=-~-~1",
            Lacks::Bits => "bits=12",
        }
    }
}

/// When a board is looked at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum When {
    /// Fresh, at 25 °C.
    New,
    /// Over all the warmth and years.
    Always,
    /// The same, if the program was set right at two points once.
    Set,
}

/// A part that could be better, and what the whole would be off by then.
#[derive(Clone, PartialEq, Debug)]
pub struct Better {
    pub part: Option<u32>,
    pub says: String,
    pub likely: f64,
}

/// How exactly one thing is measured.
#[derive(Clone, PartialEq, Debug)]
pub struct Exact {
    pub ends: Ends,
    /// What makes the number. None if only a voltage is looked at.
    pub converter: Option<u32>,
    /// Where it comes in. None for a supply of the board.
    pub from: Option<u32>,
    pub pads: Vec<PadRef>,
    /// The supply that is measured itself.
    pub supply: Option<NetId>,
    pub sensor: Option<Sensor>,
    pub unit: Unit,
    pub range: (f64, f64),
    /// Where all figures hold.
    pub at: f64,
    /// Two places where it is set right.
    pub marks: [f64; 2],
    /// The parts on the way.
    pub way: Vec<u32>,
    /// The largest first.
    pub causes: Vec<Cause>,
    pub hiss: Vec<Hiss>,
    /// One step of the converter, in the unit of what is measured.
    pub step: Option<f64>,
    pub lacks: Vec<(u32, Lacks)>,
    /// Parts whose figures, or their limits, nobody has compared with a data sheet yet.
    pub remembered: Vec<u32>,
    /// Parts at the way whose work isn't followed.
    pub unread: Vec<u32>,
    /// What is measured for some numbers in the program, from one end to the other.
    pub codes: Vec<(f64, f64)>,
    /// What it is likely off by at other values: value, fresh, always, set right.
    pub curve: Vec<(f64, [f64; 3])>,
}

fn likely(all: impl Iterator<Item = f64>) -> f64 {
    let (worst, squares) = all.fold((0.0, 0.0), |(w, s): (f64, f64), v| (w + v.abs(), s + v * v));
    worst.min((3.0 * squares).sqrt())
}

impl Cause {
    fn parts(&self, when: When) -> [f64; 3] {
        match when {
            When::New => [self.new, 0.0, 0.0],
            When::Always => [self.new, self.warm, self.aged],
            When::Set => [self.set, self.warm, self.aged],
        }
    }

    /// The part that it has of the whole.
    pub fn size(&self, when: When) -> f64 {
        likely(self.parts(when).into_iter())
    }
}

impl Exact {
    /// 997 of 1,000 boards are no further off than this, up or down.
    pub fn likely(&self, when: When) -> f64 {
        likely(self.causes.iter().flat_map(|c| c.parts(when)))
    }

    /// No board is, as long as each part keeps its promise.
    pub fn worst(&self, when: When) -> f64 {
        self.causes.iter().flat_map(|c| c.parts(when)).sum()
    }

    /// How much of it a cause has, from 0 to 1.
    pub fn share(&self, cause: &Cause, when: When) -> f64 {
        let squares = |c: &Cause| c.parts(when).iter().map(|v| v * v).sum::<f64>();
        let all: f64 = self.causes.iter().map(squares).sum();
        if all > 0.0 { squares(cause) / all } else { 0.0 }
    }

    /// How much one number differs from the next: rms.
    pub fn noise(&self) -> f64 {
        self.hiss.iter().map(|h| h.rms * h.rms).sum::<f64>().sqrt()
    }

    /// The causes with the largest first.
    pub fn first(&self, when: When) -> Vec<&Cause> {
        let mut all: Vec<&Cause> = self.causes.iter().collect();
        all.sort_by(|a, b| b.size(when).total_cmp(&a.size(when)));
        all
    }

    /// What a better part would bring, for the causes that matter.
    pub fn better(&self, when: When) -> Vec<Better> {
        let now = self.likely(when);
        let mut out: Vec<Better> = Vec::new();
        for cause in self.first(when).into_iter().take(4) {
            let (says, less) = match cause.why {
                Why::Resistor => ("a resistor with 0.1 % and 25 ppm/K", 0.1),
                Why::Offset => ("an amplifier that sets its own zero right, with 5 µV at most", 0.02),
                Why::Bias => ("an amplifier with inputs of CMOS", 0.01),
                Why::Gain | Why::ConverterGain => ("one whose gain is off by 0.1 % at most", 0.1),
                Why::Reference | Why::Supply => ("a reference with 0.1 % and 10 ppm/K", 0.1),
                Why::Sensor => ("a sensor of a better class", 0.4),
                Why::Converter | Why::ConverterOffset | Why::Bend | Why::Steps => ("a converter with more steps, such as 16 bits", 0.1),
                Why::Load | Why::Leak | Why::Settle => ("a capacitor of 100 nF at the converter, or an amplifier in front of it", 0.05),
                Why::Ripple => continue,
            };
            let others = self.causes.iter().map(|c| {
                // All of the same kind and figure are changed together, as both resistors of a divider.
                let is_it = c.why == cause.why && (c.part == cause.part || c.why == Why::Resistor && c.told == cause.told);
                (c, if is_it { less } else { 1.0 })
            });
            let after = likely(others.flat_map(|(c, by)| c.parts(when).map(|v| v * by)));
            let is_there = out.iter().any(|b| b.says == says);
            if !is_there && after < 0.93 * now {
                out.push(Better { part: cause.part, says: says.to_owned(), likely: after });
            }
        }
        out.sort_by(|a, b| a.likely.total_cmp(&b.likely));
        out
    }

    /// The slope and the start of the line from the number in the program to what is measured, if it is one.
    pub fn line(&self) -> Option<(f64, f64)> {
        let (&(a, x), &(b, y)) = (self.codes.first()?, self.codes.last()?);
        let slope = (y - x) / (b - a);
        let is_straight = self.codes.iter().all(|(c, v)| (x + (c - a) * slope - v).abs() < 2e-3 * (y - x).abs());
        (is_straight && slope.is_finite()).then_some((slope, x - a * slope))
    }
}

/// Names of nets that a program drives, even if they speak of a current.
const DRIVEN: [&str; 10] = ["PWM", "_SEL", "_EN", "SET", "_CTRL", "RESET", "_ALT", "ALERT", "_INT", "FAULT"];

/// Names of nets and pins that tell of something that is measured.
const MEASURED: [&str; 24] = [
    "ADC", "AIN", "ANALOG", "SENSE", "_MON", "MON_", "VBAT", "VSENS", "ISENS", "IMON", "VMON", "TEMP", "NTC", "THERM", "_FB", "MEAS", "CURRENT", "_AMP", "VDIV", "BATT",
    "A0", "A1", "A2", "A3",
];

impl Bench<'_> {
    /// Everything on the board that is measured, by what the circuit at each converter looks like.
    pub fn measured(&self, state: &State) -> Vec<Ends> {
        let view = self.view();
        let parts: Vec<Converter> = (0..self.parts.len() as u32).filter_map(|p| Converter::of(&view, p)).collect();
        let all: Vec<(&Converter, (PadRef, Option<PadRef>))> = parts.iter().flat_map(|c| c.channels.iter().map(move |ch| (c, *ch))).collect();
        let fits = |(own, (plus, minus)): &(&Converter, (PadRef, Option<PadRef>))| {
            if own.is_processor && !self.is_measured(state, own.part, *plus) {
                return None;
            }
            Some(Ends { plus: *plus, minus: *minus, from: None })
        };
        let mut out: Vec<Ends> = all.par_iter().filter_map(fits).collect();
        // Many can measure between two pins or from each of them to ground. What comes in at both from the same place
        // is one thing.
        let both: Vec<(Ends, bool)> = out.iter().filter(|e| e.minus.is_some() && out.iter().any(|o| o.plus == e.plus && o.minus.is_none())).map(|e| (*e, self.is_one(state, e))).collect();
        out.retain(|e| match both.iter().find(|b| b.0.plus == e.plus || b.0.minus == Some(e.plus)) {
            Some(b) => b.1 == e.minus.is_some(),
            None => true,
        });
        // The same net may be at two pins.
        let mut seen: Vec<(u32, NetId, Option<NetId>)> = Vec::new();
        out.retain(|e| {
            let key = (e.plus.part, view.net(e.plus), e.minus.map(|m| view.net(m)));
            let is_new = !seen.contains(&key);
            seen.push(key);
            is_new
        });
        out
    }

    /// Whether two pins of a converter look at one thing: a resistor with a current, or two wires of a plug that are
    /// called so.
    fn is_one(&self, state: &State, ends: &Ends) -> bool {
        let view = self.view();
        let Some(minus) = ends.minus else { return false };
        let of = |r: PadRef| {
            let path = path::Path::find(self, state, r.part, &[r]);
            let parts = path.starts.iter().filter_map(|s| match s {
                Start::Feels(p, _) | Start::Changes(p, _) | Start::Shunt(p, _) => Some((*p, None)),
                Start::Pad(o) => Some((o.part, Some(view.net_name(view.net(*o)).to_uppercase()))),
            });
            parts.collect::<Vec<_>>()
        };
        let (a, b) = (of(ends.plus), of(minus));
        let is_pair = |x: &Option<String>, y: &Option<String>| match (x, y) {
            (Some(x), Some(y)) if x != y => [("+", "-"), ("P", "N"), ("P", "M"), ("HI", "LO"), ("H", "L")].iter().any(|(p, n)| {
                let bare = |t: &str, end: &str| t.strip_suffix(end).map(str::to_owned);
                bare(x, p).is_some_and(|x| bare(y, n).is_some_and(|y| x == y))
            }),
            _ => true,
        };
        a.iter().any(|(p, x)| b.iter().any(|(q, y)| p == q && is_pair(x, y)))
    }

    /// Whether what is at a pin of a processor looks as if its voltage counts.
    fn is_measured(&self, state: &State, part: u32, r: PadRef) -> bool {
        let view = self.view();
        let net = view.net(r);
        let on = view.on(net);
        if matches!(view.kind(r), NetKind::Ground | NetKind::Supply) || on.len() > 12 {
            return false;
        }
        let is_digital = |o: &PadRef| matches!(view.part_kind(o.part), Kind::Switch | Kind::Led | Kind::Crystal | Kind::Transistor | Kind::Relay);
        if on.iter().any(is_digital) || view.is_bus(net) {
            return false;
        }
        let name = view.net_name(net).rsplit('/').next().unwrap_or("").to_uppercase();
        if DRIVEN.iter().any(|w| name.contains(w)) {
            return false;
        }
        let path = path::Path::find(self, state, part, &[r]);
        if path.starts.iter().any(|s| matches!(s, Start::Feels(..) | Start::Changes(..) | Start::Shunt(..))) || path.stands.iter().any(|s| matches!(s, Stands::Amplifier(_))) {
            return true;
        }
        let Some(node) = path.at(&view, r) else { return false };
        let ends = path.mesh.items.iter().filter_map(|i| match i {
            mesh::Item::Ohms { ends: [a, b], .. } if *a == node || *b == node => Some(a + b - node),
            _ => None,
        });
        let ends: Vec<usize> = ends.collect();
        // A divider: one to ground, another to somewhere else. One at a pin of another chip mostly only turns a digital
        // signal into another voltage.
        let is_outside = path.starts.iter().any(|s| matches!(s, Start::Pad(o) if matches!(view.part_kind(o.part), Kind::Connector | Kind::Battery))) || path.stands.iter().any(|s| matches!(s, Stands::Held(..)));
        if is_outside && ends.contains(&0) && ends.iter().any(|n| *n != 0) {
            return true;
        }
        let is_open = path.starts.iter().any(|s| matches!(s, Start::Pad(_)));
        is_open && MEASURED.iter().any(|w| if w.len() == 2 { name == *w } else { name.contains(w) })
    }

    /// The circuit at one place where a number is made, with what the converter goes by there.
    fn meter(&self, state: &State, ends: &Ends, view: &View, own: Option<Converter>, sensors: &[(u32, Sensor)], ask: &Ask) -> Option<(Option<Converter>, Meter)> {
        let Some(own) = own else { return Some((None, Meter::outside(self, state, ends.plus, ends.minus, sensors, ends.from)?)) };
        let (figures, named) = (Figures::named(own.name), Figures::of(view, own.part));
        let number = |key: &str| named.number(key).or_else(|| figures.number(key));
        let steps = number("bits").map(|b| 2f64.powf(if own.is_two { b - 1.0 } else { b }));
        let of = |own: &Converter| {
            let range = own.ranges[ask.range.unwrap_or(own.usual).min(own.ranges.len() - 1)];
            Meter::new(self, state, own, (ends.plus, ends.minus), sensors, ends.from, steps, range)
        };
        if let Some(meter) = of(&own) {
            return Some((Some(own), meter));
        }
        // What is fed by the same supply as the converter, such as half of it, always gives the same number. Then the
        // program goes by the reference in the chip, if there is one. It may also come out at a pin with nothing but a
        // capacitor.
        let Against::Pads(supply, _) = own.against else { return None };
        let on = view.on(view.net(supply));
        let is_free = on.iter().all(|o| o.part == own.part || view.part_kind(o.part) == Kind::Capacitor);
        let inner = if is_free {
            number("buffer")?
        } else if let Some(volts) = number("inner") {
            volts
        } else {
            number("tells").map(|_| state.volts[view.net(supply).0 as usize])?
        };
        let own = Converter { against: Against::Own, ranges: vec![inner], usual: 0, is_inner: true, is_free, ..own };
        let meter = of(&own)?;
        // No use if its voltage is above all that.
        let is_within = meter.path.measured.is_none_or(|net| (meter.range.0..=meter.range.1).contains(&state.volts[net.0 as usize]));
        is_within.then_some((Some(own), meter))
    }

    /// Whether what comes in there is a part of the voltage that the converter goes by, so that its number never changes.
    pub fn goes_by_itself(&self, state: &State, ends: &Ends) -> bool {
        let view = self.view();
        let Some(own) = Converter::of(&view, ends.plus.part).filter(|c| c.against != Against::Own) else { return false };
        let own = Converter { against: Against::Own, ranges: vec![10.0], usual: 0, is_inner: true, ..own };
        let meter = Meter::new(self, state, &own, (ends.plus, ends.minus), &[], ends.from, None, 10.0);
        meter.is_some_and(|m| m.path.measured.is_some())
    }

    /// How exactly something is measured. None if what comes in doesn't move the number, or if that isn't understood.
    /// `celsius` is how warm each part gets, if the whole board was looked at.
    pub fn exact(&self, state: &State, ends: &Ends, noise: Option<&Noise>, ask: &Ask) -> Option<Exact> {
        let view = self.view();
        let own = Converter::of(&view, ends.plus.part).filter(|c| c.channels.iter().any(|ch| ch.0 == ends.plus && ch.1 == ends.minus));
        let told = |part: u32| view.footprint(part).field("Sensor").and_then(Sensor::read);
        let mut sensors = ask.sensors.clone();
        sensors.extend((0..self.parts.len() as u32).filter_map(|p| Some((p, told(p)?))));
        let (own, meter) = self.meter(state, ends, &view, own, &sensors, ask)?;
        let mut parts: Vec<u32> = meter.path.stands.iter().filter_map(|s| match s {
            Stands::Resistor(p) | Stands::Amplifier(p) | Stands::Chip(p) | Stands::Inside(p) => Some(*p),
            Stands::Held(_, Some(e)) => Some(self.elements[*e].part),
            _ => None,
        }).collect();
        parts.retain(|p| (*p as usize) < self.parts.len());
        parts.sort_unstable();
        parts.dedup();
        let mut figures: HashMap<u32, Figures> = parts.into_iter().map(|p| (p, Figures::of(&view, p))).collect();
        if let Some(own) = &own {
            // A ready board is called otherwise than the chip on it.
            let named = Figures::of(&view, own.part);
            let mut named = if named.is_empty() { Figures::named(own.name) } else { named };
            if own.is_inner {
                named.goes_by_its_own(if own.is_free { "buffer" } else { "inner" });
            }
            figures.insert(own.part, named);
        }
        let teller = Teller { bench: self, meter: &meter, own: own.as_ref(), ask, celsius: &state.celsius, figures };
        let at = ask.at.unwrap_or_else(|| meter.usual()).clamp(meter.range.0, meter.range.1);
        let marks = meter.marks();
        // A program sets the number itself right. What a divider tells of a resistor is bent, so there it is the reading.
        let is_reading = meter.unit == Unit::Ohms;
        let reads = |x: f64| meter.at(x).map(|h| h.read);
        let tell = |x: f64| -> Option<Vec<Cause>> {
            let (_, pushes) = teller.pushes(x)?;
            let slope = meter.slope(x)?;
            let at_mark = |m: f64| Some((teller.pushes(m)?.1, meter.slope(m)?));
            let [first, second] = [at_mark(marks[0])?, at_mark(marks[1])?];
            // What the same cause does at both marks, where the program is told the truth.
            let same = |all: &(Vec<errors::Push>, f64), p: &errors::Push, k: usize| {
                let found = all.0.iter().filter(|o| (o.part, o.why) == (p.part, p.why) && o.is_own == p.is_own).nth(k);
                found.map_or(0.0, |o| match (o.is_own, is_reading) {
                    (true, true) => o.new * all.1,
                    (false, false) => o.new / all.1,
                    _ => o.new,
                })
            };
            let share = if is_reading {
                (reads(x)? - reads(marks[0])?) / (reads(marks[1])? - reads(marks[0])?)
            } else {
                (x - marks[0]) / (marks[1] - marks[0])
            };
            Some(pushes.iter().enumerate().map(|(i, p)| {
                let k = pushes[..i].iter().filter(|o| (o.part, o.why) == (p.part, p.why) && o.is_own == p.is_own).count();
                let here = if p.is_own { p.new } else { p.new / slope };
                let (a, b) = (same(&first, p, k), same(&second, p, k));
                let line = (a + (b - a) * share) / if is_reading { slope } else { 1.0 };
                // Steps and bends are another for each number.
                let set = p.left.map_or(here - line, |l| if p.is_own { l } else { l / slope });
                teller.cause(p, slope, set.abs())
            }).collect())
        };
        let mut causes = tell(at)?;
        causes.sort_by(|a, b| b.size(When::Always).total_cmp(&a.size(When::Always)));
        let here = meter.at(at)?;
        let slope = meter.slope(at)?;
        // Off by more than all that it can measure: then something of the circuit isn't understood.
        if likely(causes.iter().map(|c| c.new)) > 0.5 * (meter.range.1 - meter.range.0) {
            return None;
        }
        let mut hiss: Vec<Hiss> = Vec::new();
        for (mut h, size) in teller.hiss(&here, noise) {
            h.rms = size / slope.abs();
            match hiss.iter_mut().find(|o| (o.part, o.why, &o.told) == (h.part, h.why, &h.told)) {
                Some(o) => o.rms = o.rms.hypot(h.rms),
                None => hiss.push(h),
            }
        }
        hiss.sort_by(|a, b| b.rms.total_cmp(&a.rms));
        let (low, high) = meter.range;
        let spot = |k: usize, of: f64| low + (high - low) * (0.02 + 0.96 * k as f64 / of);
        let curve = (0..=12).filter_map(|k| {
            let x = spot(k, 12.0);
            let all = tell(x)?;
            let sum = |when| likely(all.iter().flat_map(|c| c.parts(when)));
            Some((x, [sum(When::New), sum(When::Always), sum(When::Set)]))
        });
        let codes = meter.eye.steps.map_or(Vec::new(), |steps| (0..=10).filter_map(|k| {
            let x = spot(k, 10.0);
            Some((meter.at(x)?.read * steps, x))
        }).collect());
        Some(Exact {
            ends: *ends,
            converter: own.as_ref().map(|o| o.part),
            from: Some(meter.part).filter(|p| (*p as usize) < self.parts.len()),
            pads: meter.pads.clone(),
            supply: meter.path.measured,
            sensor: meter.sensor,
            unit: meter.unit,
            range: meter.range,
            at,
            marks,
            way: meter.way(),
            causes,
            hiss,
            step: meter.eye.steps.map(|s| 1.0 / s / slope.abs()),
            lacks: teller.lacks(),
            remembered: teller.remembered(),
            unread: meter.path.unread.clone(),
            codes,
            curve: curve.collect(),
        })
    }

    /// Where else a measurement that ends there may begin: connectors, sensors and small resistors on the way.
    pub fn begins(&self, state: &State, ends: &Ends) -> Vec<u32> {
        let view = self.view();
        let own = Converter::of(&view, ends.plus.part);
        let mut pads = vec![ends.plus];
        pads.extend(ends.minus);
        if let Some(Against::Pads(a, b)) = own.as_ref().map(|o| o.against) {
            pads.push(a);
            pads.extend(b);
        }
        let path = path::Path::find(self, state, own.map_or(u32::MAX, |o| o.part), &pads);
        let mut out: Vec<u32> = path.starts.iter().map(|s| match s {
            Start::Feels(p, _) | Start::Changes(p, _) | Start::Shunt(p, _) => *p,
            Start::Pad(r) => r.part,
        }).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

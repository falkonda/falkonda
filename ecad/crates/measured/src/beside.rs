//! The whole comparison of a measurement with a simulation, in numbers and in words.

use ecad_say::{Said, say, word};
use crate::bus::{self, Bus, Logic};
use crate::curve::{Curve, Measured, Times, Unit};
use crate::line_up::{Fit, Simulated, line_up};
use crate::shape::Shape;
use crate::why::{Around, Reason, reasons, three, with_unit};

/// Points at which both curves are compared.
const POINTS: usize = 50_000;
/// Two levels, times or frequencies that differ by less than this say the same.
const SAME: f64 = 0.01;

/// A channel beside its signal.
#[derive(Clone, Debug)]
pub struct Row {
    pub channel: usize,
    pub signal: usize,
    /// From 0 to 1, if anything moves.
    pub alike: Option<f64>,
    pub real: Shape,
    pub ideal: Shape,
    /// The effective value of the difference, and the largest one with the time of the simulation. In volts, for
    /// channels that have some.
    pub apart: Option<(f64, f64, f64)>,
    pub reasons: Vec<Reason>,
    /// What is quicker than this can't be seen in the samples.
    pub finest: f64,
}

/// A bus that was measured, and whether it says what the simulated one says.
#[derive(Clone, Debug)]
pub struct Heard {
    pub bus: Bus,
    pub beside: Said,
    pub is_same: bool,
}

#[derive(Clone, Debug)]
pub struct Compared {
    pub fit: Fit,
    pub rows: Vec<Row>,
    pub buses: Vec<Heard>,
    /// The simulated time over which both are known.
    pub along: (f64, f64),
}

/// The time between two samples of a curve.
pub fn sampled(curve: &Curve) -> f64 {
    match &curve.times {
        Times::Even { step, .. } => *step,
        Times::At(all) if all.len() > 1 && !curve.holds => (all[all.len() - 1] - all[0]) / (all.len() - 1) as f64,
        Times::At(_) => 0.0,
    }
}

/// The lines of a measurement as buses see them.
pub fn lines(measured: &Measured) -> Vec<Logic> {
    measured.channels.iter().map(|c| Logic::of(&c.name, &c.curve)).collect()
}

impl Compared {
    /// Lines both up and compares them. `told` are channels with their signals, as far as somebody said it.
    pub fn of(measured: &Measured, signals: &[Simulated], told: &[(usize, usize)], around: &dyn Fn(usize) -> Around) -> Result<Compared, Said> {
        let fit = line_up(measured, signals, told)?;
        let along = fit.along(measured, signals);
        let back = |t: f64| (t - fit.shift) / fit.pace;
        let row = |p: &crate::line_up::Pair| {
            let (channel, signal) = (&measured.channels[p.channel], &signals[p.signal].curve);
            let own = channel.curve.span();
            let ends = signal.span();
            let (from, to) = ((back(ends.0)).max(own.0), back(ends.1).min(own.1));
            let real = Shape::of(&channel.curve, from, to);
            let ideal = Shape::of(signal, fit.shift + fit.pace * from, fit.shift + fit.pace * to);
            let has_volts = matches!(channel.unit, Unit::Volts);
            let apart = has_volts.then(|| {
                let (mut sum, mut worst) = (0.0, (0.0f64, 0.0));
                for i in 0..POINTS {
                    let t = from + (to - from) * i as f64 / (POINTS - 1) as f64;
                    let at = fit.shift + fit.pace * t;
                    let off = channel.curve.at(t) - signal.at(at);
                    sum += off * off;
                    if off.abs() > worst.0.abs() {
                        worst = (off, at);
                    }
                }
                ((sum / POINTS as f64).sqrt(), worst.0, worst.1)
            });
            let left = |t: f64, v: f64| v - p.gain * signal.at(fit.shift + fit.pace * t) - p.offset;
            let reasons = reasons(channel, p, &real, &ideal, fit.pace, sampled(&channel.curve), &around(p.signal), &left);
            Row { channel: p.channel, signal: p.signal, alike: p.alike.map(f64::abs), real, ideal, apart, reasons, finest: 2.5 * sampled(&channel.curve) }
        };
        let mut rows: Vec<Row> = fit.pairs.iter().map(row).collect();
        // What holds for the whole board is said once.
        for i in 1..rows.len() {
            let before: Vec<Reason> = rows[..i].iter().flat_map(|r| r.reasons.clone()).collect();
            rows[i].reasons.retain(|r| !before.contains(r));
        }
        let buses = said(measured, signals, &fit, along);
        Ok(Compared { fit, rows, buses, along })
    }

    /// The numbers of a channel beside those of its signal: what it is, measured, simulated, and whether they are
    /// the same.
    pub fn numbers(&self, row: &Row, unit: Unit) -> Vec<(&'static str, String, String, bool)> {
        let (a, b) = (&row.real, &row.ideal);
        let height = b.height().max(b.high.abs()).max(1e-3);
        let mut out = Vec::new();
        let name = if unit == Unit::Amperes { "A" } else { "V" };
        let mut level = |what, a: f64, b: f64| out.push((what, with_unit(rounded(a, height), name), with_unit(rounded(b, height), name), (a - b).abs() < 2.0 * SAME * height));
        if matches!(unit, Unit::Volts | Unit::Amperes) {
            if row.alike.is_some() {
                level(word!("High"), a.high, b.high);
                level(word!("Low"), a.low, b.low);
            } else {
                level(word!("Level"), a.mean, b.mean);
            }
        }
        let near = |a: f64, b: f64, by: f64| (a - b).abs() <= by * a.abs().max(b.abs());
        if let (Some(a), Some(b)) = (a.beat, b.beat) {
            out.push((word!("Frequency"), with_unit(a.0, "Hz"), with_unit(b.0, "Hz"), near(a.0, b.0, 0.1 * SAME)));
            out.push((word!("High for"), format!("{} %", three(100.0 * a.1)), format!("{} %", three(100.0 * b.1)), (a.1 - b.1).abs() < SAME));
        }
        if unit != Unit::Logic && row.alike.is_some() {
            for (what, a, b) in [(word!("Rises in"), a.rise, b.rise), (word!("Falls in"), a.fall, b.fall)] {
                if let (Some(a), Some(b)) = (a, b) {
                    out.push((what, with_unit(a, "s"), with_unit(b, "s"), near(a, b, 0.15) || a.max(b) <= row.finest));
                }
            }
        }
        out
    }

    /// Where the measurement lies, in a sentence.
    pub fn place(&self) -> Said {
        let mut text = say!("Its zero lies at {} of the simulation.", with_unit(self.fit.shift, "s"));
        if (self.fit.pace - 1.0).abs() > 1e-5 {
            text = text.then(say!("The real board runs {} % {}.", three(100.0 * (self.fit.pace - 1.0).abs()), if self.fit.pace > 1.0 { say!("faster") } else { say!("slower") }), " ");
        }
        if let Some(turn) = self.fit.repeats {
            text = text.then(say!("As it repeats, it fits as well {} beside.", with_unit(turn, "s")), " ");
        }
        text
    }
}

/// A value without what nobody could measure beside something so large.
fn rounded(v: f64, height: f64) -> f64 {
    let step = 10f64.powf((height * 1e-3).log10().floor());
    (v / step).round() * step
}

/// Reads out the buses, and beside them what the simulation says at that time.
fn said(measured: &Measured, signals: &[Simulated], fit: &Fit, along: (f64, f64)) -> Vec<Heard> {
    let found = bus::find(&lines(measured));
    let beside = |bus: Bus| {
        let of = |line: &usize| fit.pairs.iter().find(|p| p.channel == *line).map(|p| p.signal);
        let Some(own) = bus.lines.iter().map(of).collect::<Option<Vec<usize>>>() else {
            return Heard { bus, beside: say!("Its lines were not found in the simulation."), is_same: false };
        };
        // Under the names of the channels, so that both say the same.
        let lines: Vec<Logic> = own.iter().zip(&bus.lines).map(|(s, c)| Logic::of(&measured.channels[*c].name, &signals[*s].curve)).collect();
        let Some(ideal) = bus::find(&lines).into_iter().find(|b| b.kind == bus.kind) else {
            return Heard { bus, beside: say!("In the simulation nothing is said there."), is_same: false };
        };
        let words: Vec<bus::Word> = bus.words.iter().map(|w| bus::Word { from: fit.shift + fit.pace * w.from, to: fit.shift + fit.pace * w.to, ..w.clone() }).collect();
        let (count, first) = bus::differs(&words, &ideal.words, along);
        let what = if bus.kind == bus::Kind::Serial { say!("bytes") } else { say!("messages") };
        let text = match first {
            None if count == 0 => return Heard { bus, beside: say!("Nothing whole was said while both were seen."), is_same: true },
            None => return Heard { bus, beside: say!("The simulation says the same, {count} {what}."), is_same: true },
            Some((Some(a), Some(b))) => say!("measured {}, simulated {}", a.text, b.text),
            Some((Some(a), None)) => say!("measured {}, simulated nothing", a.text),
            Some((None, Some(b))) => say!("measured nothing, simulated {}", b.text),
            Some((None, None)) => Said::default(),
        };
        let at = first.and_then(|(a, b)| a.or(b)).map_or(0.0, |w| w.from);
        Heard { bus, beside: say!("After {count} {what} alike it differs at {}: {text}.", with_unit(at, "s")), is_same: false }
    };
    found.into_iter().map(beside).collect()
}

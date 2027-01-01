//! What the difference between a measured and a simulated curve probably comes from, in words.

use ecad_say::{Said, say};
use crate::curve::{Channel, Unit};
use crate::line_up::Pair;
use crate::shape::Shape;
use std::f64::consts::TAU;

/// What a difference has to be before anything is said about it: a part of the height.
const SOME: f64 = 0.03;
/// Edges that differ by less than this part of their time are the same.
const EDGE: f64 = 0.15;
/// An edge can't be told apart from the instrument below so many of its samples.
const SAMPLES: f64 = 2.0;
/// From 10 to 90 % through a resistor into a capacitor, in time constants.
const TIMES: f64 = 2.197;
/// A probe with its usual divider loads a net with so much, and with 1:1 with more.
const PROBE: f64 = 12e-12;

/// Three digits, without zeros at the end.
pub fn three(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0".into();
    }
    let digits = (2 - v.abs().log10().floor() as i32).clamp(0, 9);
    let text = format!("{v:.*}", digits as usize);
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text }
}

/// A number with its unit, `220 pF`.
pub fn with_unit(v: f64, unit: &str) -> String {
    let steps = [(1e6, "M"), (1e3, "k"), (1.0, ""), (1e-3, "m"), (1e-6, "µ"), (1e-9, "n"), (1e-12, "p")];
    let (scale, name) = steps.into_iter().find(|s| v.abs() >= 0.9995 * s.0).unwrap_or((1e-12, "p"));
    match v {
        0.0 => format!("0 {unit}"),
        _ => format!("{} {name}{unit}", three(v / scale)),
    }
}

/// What is known about a net beside its curve.
#[derive(Clone, Default, Debug)]
pub struct Around {
    /// The resistor that pulls it up, with its name, if nothing else does.
    pub pull: Option<(String, f64)>,
}

/// A likely reason, the surest first.
#[derive(Clone, PartialEq, Debug)]
pub struct Reason {
    pub text: Said,
    /// The probe or the instrument, not the board.
    pub is_probe: bool,
}

/// How strong the hum of the mains is on what is left of a curve, and at which frequency.
fn hum(channel: &Channel, left: &dyn Fn(f64, f64) -> f64) -> Option<(f64, f64)> {
    let (from, to) = channel.curve.span();
    if to - from < 0.04 {
        return None;
    }
    let count = 20_000.min(channel.curve.len());
    let of = |hertz: f64| {
        // Whole turns only.
        let long = ((to - from) * hertz).floor() / hertz;
        let (mut s, mut c) = (0.0, 0.0);
        for i in 0..count {
            let t = from + long * i as f64 / count as f64;
            let v = left(t, channel.curve.at(t));
            let (sin, cos) = (TAU * hertz * t).sin_cos();
            (s, c) = (s + v * sin, c + v * cos);
        }
        2.0 * s.hypot(c) / count as f64
    };
    [50.0, 60.0].map(|h| (of(h), h)).into_iter().max_by(|a, b| a.0.total_cmp(&b.0))
}

/// Says why. `left` gives what is left of a measured value at a time once the simulated one is taken away.
/// `sampled` is the time between two samples.
pub fn reasons(channel: &Channel, pair: &Pair, real: &Shape, ideal: &Shape, pace: f64, sampled: f64, around: &Around, left: &dyn Fn(f64, f64) -> f64) -> Vec<Reason> {
    let mut out = Vec::new();
    let mut add = |is_probe: bool, text: Said| out.push(Reason { text, is_probe });
    let height = ideal.height().max(ideal.high.abs()).max(1e-3);
    let has_volts = channel.unit == Unit::Volts;
    let moves = pair.alike.is_some();
    // Round edges make a line through both flatter, so what isn't the probe is judged by the heights.
    let share = if ideal.height() > 0.0 { real.height() / ideal.height() } else { 1.0 };
    let lifted = ((real.low - ideal.low) + (real.high - ideal.high)) / 2.0;
    if has_volts && moves {
        let near = |to: f64| (pair.gain / to - 1.0).abs() < 0.1;
        match pair.gain {
            g if g < 0.0 => add(true, say!("It is upside down: the channel is inverted, or the two wires of the probe are swapped.")),
            _ if near(10.0) => add(true, say!("All is ten times as high: the probe is at 1x, and the instrument thinks 10x.")),
            _ if near(0.1) => add(true, say!("All is a tenth as high: the probe is at 10x, and the instrument thinks 1x.")),
            _ if near(100.0) || near(0.01) => add(true, say!("All is off by a factor of 100: look at the setting of the probe.")),
            _ if (share - 0.5).abs() < 0.03 && (real.low - ideal.low).abs() < 0.05 * height => {
                add(true, say!("All is half as high: the input of the instrument is at 50 Ω instead of 1 MΩ, or something loads the net as much as what drives it."));
            }
            _ if share < 1.0 - 2.0 * SOME && real.low > ideal.low + SOME * height => {
                add(false, say!("It doesn't come down to where it should: something else holds it up, or what pulls it down is too weak."));
            }
            _ if share < 1.0 - 2.0 * SOME => add(false, say!("It gets only {:.0} % as high: something loads the net, or its supply is lower.", 100.0 * share)),
            _ if share > 1.0 + 2.0 * SOME => add(false, say!("It gets {:.0} % higher: its supply is higher than thought, or a load is missing.", 100.0 * (share - 1.0))),
            _ if lifted.abs() > SOME * height => {
                add(true, say!("All of it lies {} {}: the zero of the channel is off, or the ground of the board isn't that of the probe.", with_unit(lifted.abs(), "V"), if lifted > 0.0 { say!("higher") } else { say!("lower") }));
            }
            _ => {}
        }
    } else if has_volts && pair.offset.abs() > SOME * height {
        add(false, say!("It is {} {} than it should be. âBoard bring-upâ (`ecad first`) says which part is probably the cause.", with_unit(pair.offset.abs(), "V"), if pair.offset > 0.0 { say!("higher") } else { say!("lower") }));
    }
    if (pace - 1.0).abs() > 1e-3 && moves {
        let way = if pace > 1.0 { say!("faster") } else { say!("slower") };
        let text = match (pace - 1.0).abs() {
            p if p < 0.05 => say!("The board runs {} % {way}: a clock without a quartz is off by that much.", three(100.0 * p)),
            p => say!("The board runs {} % {way}: look at the part that sets its clock.", three(100.0 * p)),
        };
        add(false, text);
    }
    for (real, ideal, way, back) in [(real.rise, ideal.rise, say!("rises"), true), (real.fall, ideal.fall, say!("falls"), false)] {
        let (Some(a), Some(b), true) = (real, ideal, moves) else { continue };
        let a = a * pace;
        // The simulation of digital pins has no width of its edges, and the instrument sees no less than its samples.
        if (a - b).abs() < EDGE * a.max(b) || a.max(b) < SAMPLES * sampled {
            continue;
        }
        let times = say!("{} instead of {}", with_unit(a, "s"), with_unit(b, "s"));
        match &around.pull {
            _ if a < b => add(false, say!("It {way} faster, in {times}: there is less capacitance than thought, or a stronger driver.")),
            Some((name, ohms)) if back => {
                let more = (a - b) / TIMES / ohms;
                let probe = if more < 2.0 * PROBE { say!(", about what a probe adds") } else { Said::default() };
                add(false, say!("It {way} slower, in {times}: {} more than thought at {name} ({}){probe}.", with_unit(more, "F"), with_unit(*ohms, "Ω")));
            }
            _ => add(false, say!("It {way} slower, in {times}: more capacitance than thought, or a weaker driver.")),
        }
    }
    if has_volts && moves && real.over() > ideal.over() + 0.1 && pair.noise < 0.1 * height {
        add(true, say!("It goes {:.0} % beyond its height at the edges: often that is only the long ground wire of the probe. Try the short spring.", 100.0 * real.over()));
    }
    if let Some((volts, hertz)) = hum(channel, left).filter(|h| has_volts && h.0 > 0.02 * height && h.0 > 0.7 * pair.noise) {
        add(true, say!("{} of hum with {hertz} Hz from the mains: the ground clip has no contact, or the wires make a wide loop.", with_unit(volts, "V")));
    }
    out
}

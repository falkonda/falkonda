//! Which part of a circuit is probably not as drawn. No rule of thumb: the circuit is simulated again with other
//! values and with more capacitance at the nets that were measured, until the curves lie over each other.

use ecad_say::{Name, Said, say};
use ecad_measured::{Curve, Measured, Unit};
use ecad_measured::beside::Compared;
use ecad_measured::line_up::{Fit, Pair, Simulated, least, moves};
use ecad_measured::shape::Shape;
use ecad_measured::why::Around;
use ecad_measured::why::with_unit;
use crate::{Case, Circuit, Sources, Study, Vary, node_name};
use rayon::prelude::*;
use std::time::{Duration, Instant};

/// What parts are tried with first, and how much more capacitance at a net.
const FACTORS: [f64; 4] = [0.5, 0.8, 1.25, 2.0];
const MORE: [f64; 6] = [10e-12, 47e-12, 220e-12, 1e-9, 4.7e-9, 47e-9];
/// Parts and causes that are looked at closer.
const PARTS: usize = 80;
const CLOSER: usize = 5;
const ROUNDS: usize = 14;
const POINTS: usize = 4_000;
/// A difference has to be this part of the height, and a cause has to leave less than this part of it.
const SOME: f64 = 0.01;
const LEAVES: f64 = 0.45;
/// Causes that are about as good as the best one, in how much they leave.
const EQUAL: f64 = 0.12;
/// Beyond that nobody waits.
const PATIENCE: Duration = Duration::from_secs(20);
/// Signals that are as alike as this could be that of the next net, and so many are tried.
const ALIKE: f64 = 0.8;
const OTHERS: usize = 3;
/// What the capacitors at the nets are called in the circuit.
const OWN: &str = "CFALKONDA_MORE";

#[derive(Clone, PartialEq, Debug)]
pub struct Cause {
    /// `C1 has 14.7 nF instead of 10 nF`
    pub text: Said,
    /// The part that is to be changed, and its value. Nothing for more capacitance at a net.
    pub part: Option<(String, f64)>,
    /// The part of the difference that is left with it, from 0 to 1.
    pub leaves: f64,
}

struct Wanted<'a> {
    points: Vec<(f64, f64)>,
    signal: &'a str,
    height: f64,
}

/// The noise of a curve: what changes from each sample to the next.
fn noise(curve: &Curve) -> f64 {
    let mut steps: Vec<f32> = curve.values.windows(2).take(200_000).map(|w| (w[1] - w[0]).abs()).collect();
    if steps.is_empty() {
        return 0.0;
    }
    let middle = steps.len() / 2;
    f64::from(*steps.select_nth_unstable_by(middle, f32::total_cmp).1) / 0.6745 / std::f64::consts::SQRT_2
}

/// Finds likely causes, the best first. `command` is the analysis over time that gave the signals. `progress` says
/// whether to go on.
pub fn causes(
    circuit: &Circuit, sources: &Sources, command: &str, measured: &Measured, signals: &[Simulated], fit: &Fit, progress: &(dyn Fn(f64) -> bool + Sync),
) -> Result<Vec<Cause>, Said> {
    Ok(tried(circuit, sources, command, measured, signals, fit, progress)?.0)
}

/// Compares a measurement with an analysis over time and finds likely causes. `told` are channels with their signals.
/// A part with another value can make the signal at one net look like that of the next net, so channels of which
/// nobody said where they were are tried there too.
#[allow(clippy::too_many_arguments)]
pub fn explained(
    circuit: &Circuit, sources: &Sources, command: &str, measured: &Measured, signals: &[Simulated], told: &[(usize, usize)],
    around: &dyn Fn(usize) -> Around, progress: &(dyn Fn(f64) -> bool + Sync),
) -> Result<(Compared, Vec<Cause>), Said> {
    let first = Compared::of(measured, signals, told, around)?;
    let (causes, rest) = tried(circuit, sources, command, measured, signals, &first.fit, progress)?;
    let mut best = (first, causes, rest);
    if rest < SOME {
        return Ok((best.0, best.1));
    }
    let pairs: Vec<(usize, usize)> = best.0.fit.pairs.iter().map(|p| (p.channel, p.signal)).collect();
    let limit = 0.5 * rest;
    for p in best.0.fit.pairs.clone().iter().filter(|p| p.alike.is_some() && !told.iter().any(|t| t.0 == p.channel)) {
        for other in like(measured, signals, &best.0.fit, p) {
            let place = |q: &(usize, usize)| if q.0 == p.channel { (q.0, other) } else { *q };
            let there: Vec<(usize, usize)> = pairs.iter().map(place).collect();
            let Ok(compared) = Compared::of(measured, signals, &there, around) else { continue };
            let (causes, rest) = tried(circuit, sources, command, measured, signals, &compared.fit, progress)?;
            if rest < limit && rest < best.2 && !causes.is_empty() {
                best = (compared, causes, rest);
            }
        }
    }
    Ok((best.0, best.1))
}

/// Other signals that a channel looks like where it lies, the likest first.
fn like(measured: &Measured, signals: &[Simulated], fit: &Fit, pair: &Pair) -> Vec<usize> {
    const POINTS: usize = 2000;
    let own = &measured.channels[pair.channel].curve;
    let (a, b) = own.span();
    let (c, d) = signals[pair.signal].curve.span();
    let (a, b) = (a.max((c - fit.shift) / fit.pace), b.min((d - fit.shift) / fit.pace));
    let times: Vec<f64> = (0..POINTS).map(|i| a + (b - a) * (i as f64 + 0.5) / POINTS as f64).collect();
    let bare = |values: Vec<f64>| {
        let mean = values.iter().sum::<f64>() / POINTS as f64;
        let values: Vec<f64> = values.into_iter().map(|v| v - mean).collect();
        let size = values.iter().map(|v| v * v).sum::<f64>().sqrt();
        (values, size)
    };
    let (seen, size) = bare(times.iter().map(|t| own.at(*t)).collect());
    let alike = |s: &Simulated| {
        let (other, wide) = bare(times.iter().map(|t| s.curve.at(fit.shift + fit.pace * t)).collect());
        let sum: f64 = seen.iter().zip(&other).map(|(a, b)| a * b).sum();
        if size * wide > 0.0 { (sum / size / wide).abs() } else { 0.0 }
    };
    let mut all: Vec<(f64, usize)> = signals.iter().enumerate().filter(|(i, _)| *i != pair.signal).map(|(i, s)| (alike(s), i)).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.into_iter().take_while(|a| a.0 > ALIKE).take(OTHERS).map(|a| a.1).collect()
}

/// If nothing changes in a circuit, as its supplies are steady, something was measured while it was switched on. Gives that
/// analysis, with all capacitors empty at first, and its voltages.
pub fn switched_on(circuit: &Circuit, sources: &Sources, command: &str, signals: &[Simulated]) -> Option<(String, Vec<Simulated>)> {
    if signals.iter().any(|s| moves(&s.curve)) || command.to_lowercase().contains("uic") {
        return None;
    }
    let command = format!("{command} uic");
    let study = Study::new(circuit, sources, Some(&command)).ok()?;
    let names: Vec<String> = signals.iter().map(|s| s.name.clone()).collect();
    let record = study.run_with(None, &command, &names, &mut |_| true).ok()?;
    let one = |name: String| Some(Simulated { curve: of_run(&command, &record.axis, &record.curve(&name)?.samples)?, name });
    let all: Vec<Simulated> = names.into_iter().filter_map(one).collect();
    all.iter().any(|s| moves(&s.curve)).then_some((command, all))
}

/// Gives the causes, and what is left with the best of them, as a part of the height.
fn tried(
    circuit: &Circuit, sources: &Sources, command: &str, measured: &Measured, signals: &[Simulated], fit: &Fit, progress: &(dyn Fn(f64) -> bool + Sync),
) -> Result<(Vec<Cause>, f64), Said> {
    let begun = Instant::now();
    let goes = |part: f64| progress(part) && begun.elapsed() < PATIENCE;
    let mut wanted = Vec::new();
    let mut floor = 0.0;
    let mut slip: f64 = 0.0;
    for p in fit.pairs.iter().filter(|p| measured.channels[p.channel].unit == Unit::Volts) {
        let (channel, signal) = (&measured.channels[p.channel].curve, &signals[p.signal]);
        // A probe with the wrong setting is no fault of the circuit.
        let probe = [0.01, 0.1, 10.0, 100.0].into_iter().find(|f| (p.gain / f - 1.0).abs() < 0.1).unwrap_or(1.0);
        let (from, to) = fit.along(measured, signals);
        let own = channel.span();
        let (from, to) = (((from - fit.shift) / fit.pace).max(own.0), ((to - fit.shift) / fit.pace).min(own.1));
        let at = |i: usize| from + (to - from) * (i as f64 + 0.5) / POINTS as f64;
        let height = {
            let of = |f: fn(f32, f32) -> f32, z| f64::from(signal.curve.values.iter().copied().fold(z, f));
            (of(f32::max, f32::NEG_INFINITY) - of(f32::min, f32::INFINITY)).max(1e-3)
        };
        let points: Vec<(f64, f64)> = (0..POINTS).map(|i| (at(i), channel.at(at(i)) / probe)).collect();
        floor += (noise(channel) / probe / height).powi(2);
        // A slower edge looks like a later one, by up to as long as it takes. But no turn is taken for the next.
        let (real, ideal) = (Shape::of(channel, from, to), Shape::of(&signal.curve, fit.shift + fit.pace * from, fit.shift + fit.pace * to));
        let edge = [real.rise, real.fall, ideal.rise, ideal.fall].into_iter().flatten().fold(0.0, f64::max);
        let turn = real.beat.or(ideal.beat).map_or(to - from, |b| 1.0 / b.0);
        slip = slip.max((to - from) / 400.0).max(edge.min(turn / 5.0));
        wanted.push(Wanted { points, signal: &signal.name, height });
    }
    if wanted.is_empty() {
        return Ok((Vec::new(), 0.0));
    }
    let mut circuit = circuit.clone();
    for (i, w) in wanted.iter().enumerate() {
        let net = w.signal.trim_start_matches("V(").trim_end_matches(')');
        circuit.directives.push(format!("{OWN}{i} {} 0 1e-18", node_name(net)));
    }
    let command_words = command;
    let study = Study::new(&circuit, sources, Some(command))?;
    let command = study.commands.first().cloned().ok_or_else(|| say!("no analysis is given"))?;
    let names: Vec<String> = wanted.iter().map(|w| w.signal.to_owned()).collect();
    // The square of what is left, as a part of the heights. The instrument was started a bit later if edges come later.
    let judge = |curves: &[Curve]| {
        let at = |shift: f64| {
            let one = |(w, c): (&Wanted, &Curve)| {
                let sum: f64 = w.points.iter().map(|(t, v)| (v - c.at(shift + fit.pace * t)).powi(2)).sum();
                sum / w.points.len() as f64 / (w.height * w.height)
            };
            wanted.iter().zip(curves).map(one).sum::<f64>()
        };
        let best = least(fit.shift, slip, 12, &at);
        at(best)
    };
    let run = |case: Option<&Case>| -> Option<f64> {
        let record = study.run_with(case, &command, &names, &mut |_| goes(0.5)).ok().filter(|r| r.stopped.is_none())?;
        let curves: Vec<Curve> = names.iter().map(|n| of_run(command_words, &record.axis, &record.curve(n)?.samples)).collect::<Option<_>>()?;
        Some(judge(&curves))
    };
    let Some(plain) = run(None) else { return Ok((Vec::new(), 0.0)) };
    // What the instrument adds is there with every cause.
    let bare = |rest: f64| (rest - floor).max(0.0);
    let whole = bare(plain);
    if whole.sqrt() < SOME {
        return Ok((Vec::new(), whole.sqrt()));
    }
    let parts: Vec<Vary> = study.parts(&Default::default())?;
    let is_own = |p: &Vary| p.name.starts_with(OWN);
    let mut tries: Vec<(&Vary, f64)> = parts.iter().filter(|p| is_own(p)).flat_map(|p| MORE.map(|f| (p, f))).collect();
    tries.extend(parts.iter().filter(|p| !is_own(p) && p.value != 0.0).take(PARTS).flat_map(|p| FACTORS.map(|f| (p, p.value * f))));
    let value = |p: &Vary, v: f64| run(Case::steps(&parts, &p.name, &[v]).ok()?.first());
    let mut found: Vec<(f64, &Vary, f64)> = tries.par_iter().filter(|_| goes(0.3)).filter_map(|(p, v)| Some((value(p, *v)?, *p, *v))).collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut closer: Vec<(f64, &Vary, f64)> = Vec::new();
    for f in found {
        if f.0 < plain && closer.len() < CLOSER && closer.iter().all(|c| c.1.name != f.1.name) {
            closer.push(f);
        }
    }
    fn same<'a, F: Fn((f64, &'a Vary, f64)) -> (f64, &'a Vary, f64)>(f: F) -> F {
        f
    }
    let refine = same(|(best, p, v)| {
        // By factors, from the middle of a first try to the next ones.
        const GOLD: f64 = 0.618_033_988_749_895;
        let wide = if is_own(p) { 4.7f64.ln() } else { 2f64.ln() };
        let (mut a, mut b) = (v.abs().ln() - wide, v.abs().ln() + wide);
        let of = |x: f64| value(p, x.exp() * v.signum()).unwrap_or(f64::INFINITY);
        let (mut x, mut y) = (b - GOLD * (b - a), a + GOLD * (b - a));
        let (mut fx, mut fy) = (of(x), of(y));
        for _ in 0..ROUNDS {
            if !goes(0.8) {
                break;
            }
            if fx < fy {
                (b, y, fy) = (y, x, fx);
                x = b - GOLD * (b - a);
                fx = of(x);
            } else {
                (a, x, fx) = (x, y, fy);
                y = a + GOLD * (b - a);
                fy = of(y);
            }
        }
        let (near, at) = if fx < fy { (fx, x) } else { (fy, y) };
        if near < best { (near, p, at.exp() * v.signum()) } else { (best, p, v) }
    });
    let mut closer: Vec<(f64, &Vary, f64)> = closer.into_par_iter().map(refine).collect();
    closer.sort_by(|a, b| a.0.total_cmp(&b.0));
    let left = |f: f64| (bare(f) / whole).sqrt();
    let best = closer.first().map_or(1.0, |c| left(c.0));
    let rest = best * whole.sqrt();
    let told = closer.into_iter().filter(|c| left(c.0) < LEAVES && left(c.0) < best + EQUAL).map(|(rest, p, v)| {
        let unit = p.unit.symbol();
        let net = p.name.strip_prefix(OWN).and_then(|i| wanted.get(i.parse::<usize>().ok()?)).map(|w| w.signal);
        let text = match net {
            Some(net) => say!("{} more than thought at {}", with_unit(v, unit), Name(net.trim_start_matches("V(").trim_end_matches(')').trim_start_matches('/'))),
            None => say!("{} has {} instead of {}", Name(&p.name), with_unit(v, unit), with_unit(p.value, unit)),
        };
        Cause { text, part: net.is_none().then(|| (p.name.clone(), v)), leaves: left(rest) }
    });
    Ok((told.collect(), rest))
}

/// The same, with the time before it was switched on, if the analysis begins with that.
fn of_run(command: &str, axis: &[f64], samples: &crate::Samples) -> Option<Curve> {
    if !command.to_lowercase().contains("uic") {
        return of_record(axis, samples);
    }
    let crate::Samples::Real(v) = samples else { return None };
    let (first, last) = (*axis.first()?, *axis.last()?);
    let long = last - first;
    let times = [first - long, first - 1e-6 * long].into_iter().chain(axis.iter().copied()).collect();
    let volts: Vec<_> = [0.0, 0.0].into_iter().chain(v.iter().copied()).collect();
    (v.len() == axis.len()).then(|| Curve::of(times, &volts))
}

/// Curves of an analysis over time.
pub fn of_record(axis: &[f64], samples: &crate::Samples) -> Option<Curve> {
    match samples {
        crate::Samples::Real(v) if v.len() == axis.len() => Some(Curve::of(axis.to_vec(), v)),
        _ => None,
    }
}

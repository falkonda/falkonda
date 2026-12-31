//! Which part of a circuit is probably not as drawn. No rule of thumb: the circuit is simulated again with other
//! values and with more capacitance at the nets that were measured, until the curves lie over each other.

use crate::curve::{Curve, Measured, Unit};
use crate::line_up::{Fit, Simulated, least};
use crate::why::with_unit;
use ecad_simulate::{Case, Circuit, Sources, Study, Vary, node_name};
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
/// What the capacitors at the nets are called in the circuit.
const OWN: &str = "CFALKONDA_MORE";

#[derive(Clone, PartialEq, Debug)]
pub struct Cause {
    /// `C1 has 14.7 nF instead of 10 nF`
    pub text: String,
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
) -> Result<Vec<Cause>, String> {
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
        slip = slip.max((to - from) / 400.0);
        wanted.push(Wanted { points, signal: &signal.name, height });
    }
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut circuit = circuit.clone();
    for (i, w) in wanted.iter().enumerate() {
        let net = w.signal.trim_start_matches("V(").trim_end_matches(')');
        circuit.directives.push(format!("{OWN}{i} {} 0 1e-18", node_name(net)));
    }
    let study = Study::new(&circuit, sources, Some(command))?;
    let command = study.commands.first().cloned().ok_or("no analysis is given")?;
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
        let curves: Vec<Curve> = names.iter().map(|n| of_record(&record.axis, &record.curve(n)?.samples)).collect::<Option<_>>()?;
        Some(judge(&curves))
    };
    let Some(plain) = run(None) else { return Ok(Vec::new()) };
    // What the instrument adds is there with every cause.
    let bare = |rest: f64| (rest - floor).max(0.0);
    let whole = bare(plain);
    if whole.sqrt() < SOME {
        return Ok(Vec::new());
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
    let told = closer.into_iter().filter(|c| left(c.0) < LEAVES && left(c.0) < best + EQUAL).map(|(rest, p, v)| {
        let unit = p.unit.symbol();
        let net = p.name.strip_prefix(OWN).and_then(|i| wanted.get(i.parse::<usize>().ok()?)).map(|w| w.signal);
        let text = match net {
            Some(net) => format!("{} more than thought at {}", with_unit(v, unit), net.trim_start_matches("V(").trim_end_matches(')')),
            None => format!("{} has {} instead of {}", p.name, with_unit(v, unit), with_unit(p.value, unit)),
        };
        Cause { text, part: net.is_none().then(|| (p.name.clone(), v)), leaves: left(rest) }
    });
    Ok(told.collect())
}

/// Curves of an analysis over time.
pub fn of_record(axis: &[f64], samples: &ecad_simulate::Samples) -> Option<Curve> {
    match samples {
        ecad_simulate::Samples::Real(v) if v.len() == axis.len() => Some(Curve::of(axis.to_vec(), v)),
        _ => None,
    }
}

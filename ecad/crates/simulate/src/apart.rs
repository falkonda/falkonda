//! A circuit beside the same circuit on its board: what the copper changes, where the most, and why.

use ecad_say::{Said, say};
use crate::circuit::Circuit;
use crate::laid::{Laid, Way};
use crate::run::{Curve, Record, Study};
use crate::sources::Sources;
use crate::unit::Unit;
use crate::vary::level;
use ecad_sim::{Progress, Samples};

/// An edge that comes this part of the shown time earlier or later is no other voltage.
const SHIFT: f64 = 0.002;
/// What is so much weaker than the strongest frequency is not compared, in decibels.
const DEEP: f64 = 80.0;

/// What a circuit does on its board.
#[derive(Clone, Debug, Default)]
pub struct OnBoard {
    /// The signals by the names they have in the circuit, each where the board changes it the most.
    pub record: Record,
    /// In the order of the signals.
    pub apart: Vec<Apart>,
    /// What is not as in the schematic, or was left out.
    pub problems: Vec<Said>,
}

/// How a value is written, as [`Unit::write`] does.
pub type Writes = fn(Unit, f64) -> String;

/// How far a signal is from what it would be without the copper.
#[derive(Clone, PartialEq, Debug)]
pub struct Apart {
    pub signal: String,
    /// The part and the pin where the voltage differs the most.
    pub at: Option<[String; 2]>,
    /// On the board less in the circuit, in decibels for small signals, and where on the axis.
    pub by: f64,
    pub x: f64,
    pub unit: Unit,
    /// The copper from the source of the net to there.
    pub way: Way,
}

impl OnBoard {
    /// Runs an analysis with the copper in the circuit. `plain` is what came out without it, and `driven` the
    /// source that a small signal comes in by. `rest` has the voltages at rest without the copper, where the
    /// search begins.
    #[allow(clippy::too_many_arguments)]
    pub fn of(
        circuit: &Circuit,
        sources: &Sources,
        laid: &Laid,
        plain: &Record,
        rest: &Record,
        command: &str,
        driven: Option<&str>,
        signals: &[String],
        progress: Progress,
    ) -> Result<OnBoard, Said> {
        let mut out = OnBoard { problems: laid.problems.clone(), ..OnBoard::default() };
        // Of each signal the places it can be looked at.
        let places: Vec<Vec<(String, Option<[String; 2]>)>> = signals
            .iter()
            .map(|s| {
                let net = s.strip_prefix("V(").and_then(|s| s.strip_suffix(')')).unwrap_or_default();
                let nodes = laid.nodes(net);
                match nodes.is_empty() {
                    true => vec![(s.clone(), None)],
                    false => nodes
                        .into_iter()
                        .map(|(node, at)| (format!("V({node})"), Some(at.map(str::to_owned))))
                        .collect(),
                }
            })
            .collect();
        let names: Vec<String> = places.iter().flatten().map(|p| p.0.clone()).collect();
        // Coils and capacitors say nothing about what stands still.
        let first = command.split_whitespace().next().unwrap_or_default().to_lowercase();
        let is_steady = matches!(first.as_str(), ".op" | ".dc");
        let mut run = |has_coils: bool| {
            let mut circuit = circuit.clone();
            circuit.lay(laid, has_coils);
            circuit.directives.push(laid.starts(rest));
            let study = Study::new(&circuit, sources, Some(command))?;
            let case = driven.map(|name| study.driven_by(name)).transpose()?;
            let command = study.commands.first().cloned().ok_or_else(|| say!("no analysis is given"))?;
            study.run_with(case.as_ref(), &command, &names, progress)
        };
        let mut record = run(!is_steady)?;
        if !is_steady && record.stopped.as_ref().is_some_and(|why| why != "stopped") {
            let again = run(false)?;
            if again.stopped.is_none() {
                record = again;
                out.problems.push(say!("With the coils of the tracks no answer was found, so only their resistance counts"));
            }
        }
        for (signal, places) in signals.iter().zip(places) {
            let Some(old) = plain.curve(signal) else { continue };
            let mut best: Option<(f64, f64, usize)> = None;
            for (i, (name, ..)) in places.iter().enumerate() {
                let Some(new) = record.curve(name) else { continue };
                let (by, x) = apart((&plain.axis, old), (&record.axis, new));
                if best.is_none_or(|b| by.abs() > b.0.abs()) {
                    best = Some((by, x, i));
                }
            }
            let Some((by, x, i)) = best else { continue };
            let (name, at) = &places[i];
            let net = signal.trim_start_matches("V(").trim_end_matches(')');
            let way = if at.is_some() { laid.way(net, i) } else { Way::default() };
            let Some(at_curve) = record.curves.iter().position(|c| c.name == *name) else { continue };
            let curve = Curve { name: signal.clone(), ..record.curves[at_curve].clone() };
            let unit = if matches!(old.samples, Samples::Complex(_)) { Unit::Decibel } else { old.unit };
            out.apart.push(Apart { signal: signal.clone(), at: at.clone(), by, x, unit, way });
            out.record.curves.push(curve);
        }
        let Record { axis, unit, outer, stopped, .. } = record;
        out.record = Record { axis, unit, outer, stopped, curves: out.record.curves, problems: record.problems };
        Ok(out)
    }

    pub fn apart(&self, signal: &str) -> Option<&Apart> {
        self.apart.iter().find(|a| a.signal == signal)
    }
}

impl Curve {
    /// The largest value, whatever its sign.
    pub fn top(&self) -> f64 {
        let largest = |v: &mut dyn Iterator<Item = f64>| v.fold(0.0, f64::max);
        match &self.samples {
            Samples::Real(v) => largest(&mut v.iter().map(|v| v.abs())),
            Samples::Complex(v) => largest(&mut v.iter().map(|v| v.magnitude())),
        }
    }
}

impl Apart {
    /// Whether it is less than anybody could measure. `top` is the largest value of the signal.
    pub fn is_nothing(&self, top: f64) -> bool {
        match self.unit {
            Unit::Decibel => self.by.abs() < 0.01,
            // So little comes from the way of counting.
            Unit::VOLT => self.by.abs() <= (1e-4 * top.abs()).max(1e-5),
            _ => self.by.abs() <= (1e-4 * top.abs()).max(1e-6),
        }
    }

    /// `43 mV lower at U1 pin 8, after 2.1 ms`. `axis` is what is counted along the axis, if there is one, and
    /// `write` writes values.
    pub fn says(&self, axis: Option<Unit>, write: Writes) -> Said {
        let short = |v, unit| short(v, unit, write);
        let by = short(self.by.abs(), self.unit);
        let by = match (self.unit, self.by < 0.0) {
            (Unit::VOLT | Unit::Decibel, true) => say!("{by} lower"),
            (Unit::VOLT | Unit::Decibel, false) => say!("{by} higher"),
            (_, true) => say!("{by} less"),
            (_, false) => say!("{by} more"),
        };
        let by = match &self.at {
            Some([part, pin]) => say!("{by} at {part} pin {pin}"),
            None => by,
        };
        match axis {
            Some(Unit::SECOND) => say!("{by}, after {}", short(self.x, Unit::SECOND)),
            Some(unit) => say!("{by}, at {}", short(self.x, unit)),
            None => by,
        }
    }

    /// What the copper is that does it, for voltages: `35 mΩ and 4.2 nH up to there, 2.1 pF in all`.
    pub fn why(&self, write: Writes) -> Option<Said> {
        let short = |v, unit| short(v, unit, write);
        self.at.as_ref()?;
        let Way { ohms, henries, farads, is_open } = self.way;
        if is_open {
            return Some(say!("no copper leads there yet, so it counts as joined"));
        }
        let along = match (ohms > 0.0, henries > 0.0) {
            (true, true) => Some(say!("{} and {} up to there", short(ohms, Unit::OHM), short(henries, Unit::HENRY))),
            (true, false) => Some(say!("{} up to there", short(ohms, Unit::OHM))),
            _ => None,
        };
        let around = (farads > 0.0).then(|| short(farads, Unit::FARAD));
        match (along, around) {
            (Some(along), Some(around)) => Some(say!("{along}, {around} in all")),
            (None, Some(around)) => Some(say!("{around} in all")),
            (along, None) => along,
        }
    }
}

/// Three digits say enough about a difference.
fn short(v: f64, unit: Unit, write: Writes) -> String {
    if v == 0.0 || !v.is_finite() {
        return write(unit, v);
    }
    let k = 10f64.powi(2 - v.abs().log10().floor() as i32);
    write(unit, (v * k).round() / k)
}

/// The largest difference of two curves, new less old, and where it is.
fn apart(old: (&[f64], &Curve), new: (&[f64], &Curve)) -> (f64, f64) {
    let ((old_axis, old), (new_axis, new)) = (old, new);
    let mut best = (0.0, old_axis.first().copied().unwrap_or_default());
    let mut take = |by: f64, x: f64| {
        if by.is_finite() && by.abs() > f64::abs(best.0) {
            best = (by, x);
        }
    };
    if old_axis.len() == new_axis.len() && old_axis.iter().zip(new_axis).all(|(a, b)| (a - b).abs() <= 1e-9 * a.abs()) {
        let is_small = matches!(old.samples, Samples::Complex(_));
        let all = |c: &Curve| (0..old_axis.len()).map(|i| level(&c.samples, i)).collect::<Vec<f64>>();
        let (a, b) = (all(old), all(new));
        let top = a.iter().chain(&b).copied().fold(f64::MIN, f64::max);
        for (i, x) in old_axis.iter().enumerate() {
            if !is_small || a[i].max(b[i]) > top - DEEP {
                take(b[i] - a[i], *x);
            }
        }
        return best;
    }
    let (Some(from), Some(to)) = (old_axis.first(), old_axis.last()) else { return best };
    let shift = SHIFT * (to - from).abs();
    outside((old_axis, old), (new_axis, new), shift, |by, x| take(-by, x));
    outside((new_axis, new), (old_axis, old), shift, take);
    best
}

/// Tells for each point of a curve how far it is from all that another one is shortly before and after.
fn outside(own: (&[f64], &Curve), other: (&[f64], &Curve), shift: f64, mut tell: impl FnMut(f64, f64)) {
    let (axis, curve) = other;
    let (mut first, mut after) = (0, 0);
    for (i, &x) in own.0.iter().enumerate() {
        while first < axis.len() && axis[first] < x - shift {
            first += 1;
        }
        while after < axis.len() && axis[after] <= x + shift {
            after += 1;
        }
        let ends = [x - shift, x, x + shift].into_iter().filter_map(|x| curve.at(axis, x));
        let all = (first..after).map(|k| level(&curve.samples, k)).chain(ends);
        let (low, high) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        let value = level(&own.1.samples, i);
        if value > high {
            tell(value - high, x);
        } else if value < low {
            tell(value - low, x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(values: Vec<f64>) -> Curve {
        Curve { name: "V(a)".to_owned(), unit: Unit::VOLT, samples: Samples::Real(values) }
    }

    #[test]
    fn a_late_edge_is_no_other_voltage() {
        let axis: Vec<f64> = (0..1000).map(f64::from).collect();
        let more: Vec<f64> = (0..2000).map(|x| f64::from(x) / 2.0).collect();
        let step = |axis: &[f64], at: f64, high: f64| curve(axis.iter().map(|x| if *x < at { 0.0 } else { high }).collect());
        let (by, _) = apart((&axis, &step(&axis, 500.0, 5.0)), (&more, &step(&more, 501.0, 4.9)));
        assert!((by + 0.1).abs() < 1e-9, "{by}");
        let (by, x) = apart((&axis, &step(&axis, 500.0, 5.0)), (&more, &step(&more, 520.0, 5.0)));
        assert!((by + 5.0).abs() < 1e-9 && (500.0..520.0).contains(&x), "{by} at {x}");
    }
}

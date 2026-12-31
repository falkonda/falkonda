//! What a switching regulator sends out: the current that it draws in steps, and the voltage that jumps at its coil.

use super::limits::{FROM, TO};
use crate::noise::EDGE;
use ecad_sim::Complex;
use std::f64::consts::{PI, TAU};

/// A current over one turn, around its middle.
#[derive(Clone, PartialEq, Debug)]
pub enum Flow {
    /// Flows for `duty` of a turn, and rises by `more` while it does.
    Steps { amps: f64, more: f64, duty: f64 },
    /// Rises for `duty` of a turn and falls for the rest.
    Ramps { more: f64, duty: f64 },
    /// Any other, at places as far from each other.
    Any(Vec<f64>),
}

/// So far the duty may be off. Where a wave has nothing by the numbers, a real one has something.
const OFF: [f64; 5] = [0.94, 0.97, 1.0, 1.03, 1.06];

impl Flow {
    /// The wave of it that turns `k` times while the whole does once.
    fn wave(&self, k: usize) -> Complex {
        let turn = Complex::new(0.0, TAU * k as f64);
        let one = Complex::from(1.0);
        let after = |duty: f64| {
            let (sin, cos) = (TAU * k as f64 * duty).sin_cos();
            Complex::new(cos, -sin)
        };
        let twice = Complex::from(2.0);
        match self {
            Flow::Steps { amps, more, duty } => {
                let flat = Complex::from(amps - more / 2.0) * (one - after(*duty)) / turn;
                let own = turn * (*duty).into();
                let rises = (one - (one + own) * after(*duty)) / (turn * turn) * (more / duty).into();
                twice * (flat + rises)
            }
            Flow::Ramps { more, duty } => {
                twice * (one - after(*duty)) / (turn * turn) * (more / duty + more / (1.0 - duty)).into()
            }
            Flow::Any(shape) => {
                let count = shape.len();
                let mut sum = Complex::default();
                for (i, amps) in shape.iter().enumerate() {
                    let (sin, cos) = (TAU * ((k * i) % count) as f64 / count as f64).sin_cos();
                    sum += Complex::new(amps * cos, -amps * sin);
                }
                sum * (2.0 / count as f64).into()
            }
        }
    }

    /// The largest that this wave can be, as nobody knows the duty exactly.
    fn most(&self, k: usize) -> f64 {
        let with = |by: f64| match *self {
            Flow::Steps { amps, more, duty } => Flow::Steps { amps, more, duty: (duty * by).min(0.99) },
            Flow::Ramps { more, duty } => Flow::Ramps { more, duty: (duty * by).min(0.99) },
            Flow::Any(_) => self.clone(),
        };
        match self {
            Flow::Any(_) => self.wave(k).magnitude(),
            _ => OFF.iter().map(|&by| with(by).wave(k).magnitude()).fold(0.0, f64::max),
        }
    }
}

/// A switching regulator as a source of noise.
#[derive(Clone, PartialEq, Debug)]
pub struct Sender {
    pub part: u32,
    /// How often it switches, and whether that is a guess.
    pub hertz: f64,
    pub is_guess: bool,
    pub flow: Flow,
    /// How far the voltage at its coil jumps, and for which part of a turn it is up.
    pub jumps: f64,
    pub duty: f64,
    /// From there to the ground that the device stands on, in farads.
    pub stray: f64,
    /// How long a step takes, in seconds.
    pub edge: f64,
}

/// One tone of a sender: how often it turns, amperes, and volts at the coil.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Tone {
    pub hertz: f64,
    pub amps: f64,
    pub volts: f64,
}

impl Sender {
    pub(crate) fn new(part: u32, hertz: Option<f64>, usual: f64, flow: Flow, jumps: f64, duty: f64) -> Sender {
        let is_guess = hertz.is_none();
        Sender { part, hertz: hertz.unwrap_or(usual), is_guess, flow, jumps, duty, stray: 0.0, edge: EDGE }
    }

    /// All tones that are measured.
    pub(crate) fn tones(&self) -> Vec<Tone> {
        let first = (0.999 * FROM / self.hertz).ceil().max(1.0) as usize;
        let last = (TO / self.hertz) as usize;
        let jumps = Flow::Steps { amps: self.jumps, more: 0.0, duty: self.duty };
        let one = |k: usize| {
            let hertz = k as f64 * self.hertz;
            // Steps take their time.
            let edge = PI * hertz * self.edge;
            let soft = if edge > 1e-6 { (edge.sin() / edge).abs().max(0.2 / edge.max(1.0)) } else { 1.0 };
            Tone { hertz, amps: soft * self.flow.most(k), volts: soft * jumps.most(k) }
        };
        (first..=last).map(one).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The formulas against the same shapes added up point by point.
    #[test]
    fn waves_as_added_up() {
        const COUNT: usize = 20_000;
        let at = |i: usize| (i as f64 + 0.5) / COUNT as f64;
        let steps = |t: f64| if t < 0.3 { 2.0 + 0.5 * (t / 0.3 - 0.5) } else { 0.0 };
        let ramps = |t: f64| 0.8 * (if t < 0.3 { t / 0.3 } else { (1.0 - t) / 0.7 } - 0.5);
        let all: [(Flow, &dyn Fn(f64) -> f64); 2] = [
            (Flow::Steps { amps: 2.0, more: 0.5, duty: 0.3 }, &steps),
            (Flow::Ramps { more: 0.8, duty: 0.3 }, &ramps),
        ];
        for (flow, shape) in all {
            let added = Flow::Any((0..COUNT).map(|i| shape(at(i))).collect());
            for k in [1, 2, 5, 17] {
                let (a, b) = (flow.wave(k).magnitude(), added.wave(k).magnitude());
                assert!((a - b).abs() < 2e-3 * a.max(1e-2), "{flow:?} {k}: {a} {b}");
            }
        }
    }

    /// With a duty of one half, every second tone is nothing by the numbers. No real one is that exact.
    #[test]
    fn no_tone_is_nothing() {
        let flow = Flow::Steps { amps: 1.0, more: 0.0, duty: 0.5 };
        assert!(flow.wave(2).magnitude() < 1e-9);
        assert!(flow.most(2) > 0.02);
    }
}

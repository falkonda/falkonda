//! The control loop of a switched supply: how much of what the output does wrong comes back as a correction, and how late, at
//! each frequency. Where the correction is as large as the fault (the crossing), it must not come half a turn too late, or the
//! supply swings. How many degrees are left there is the phase margin.
//!
//! The models are the known ones: Ridley's for a chip that sets the peak of the current in the coil, with the ramp that it adds
//! and the sampling of its clock, and Vorperian's switch for one that sets the time. Against seven measured loops: see the tests.

use super::chips::Way;
use ecad_sim::Complex;
use std::f64::consts::{PI, TAU};

/// Below this a supply answers with a long ring, and a part that is a little off can let it swing.
pub const CALM: f64 = 45.0;
/// Below this it is as good as swinging.
pub const SWINGS: f64 = 25.0;

const ONE: Complex = Complex::new(1.0, 0.0);

/// Some equal capacitors side by side: farads that are really there, ohms and henries, each for one of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bank {
    pub count: usize,
    pub farads: f64,
    pub ohms: f64,
    pub henries: f64,
}

/// What the chip does with the voltage of its amplifier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sets {
    /// The current at which the coil stops being filled: amperes for each volt, and the ramp that is added, in amperes a second.
    Current { gain: f64, ramp: f64 },
    /// The time for which the switch is on: volts at the coil for each volt.
    Time { gain: f64 },
}

/// What compares the output with the reference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Amplifier {
    /// Sends a current into its parts: amperes for each volt, and how much it gains at most.
    Current { siemens: f64, most: f64 },
    /// Holds its input by what it sends back through its parts: hertz up to which it gains anything.
    Voltage { hertz: f64 },
}

/// The parts at the amplifier. Zero: is not there.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Parts {
    pub upper: f64,
    pub lower: f64,
    /// Beside the upper resistor: a capacitor and the resistor in series with it.
    pub forward: (f64, f64),
    /// The resistor and the capacitor in series with it, and the small capacitor beside both.
    pub ohms: f64,
    pub farads: f64,
    pub small: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub way: Way,
    pub hertz: f64,
    pub input: f64,
    pub output: f64,
    /// What is drawn from it.
    pub amps: f64,
    pub henries: f64,
    /// What the coil and the switches resist.
    pub ohms: f64,
    pub banks: Vec<Bank>,
    pub sets: Sets,
    pub amplifier: Amplifier,
    pub parts: Parts,
    /// Seconds from the moment in which the chip decides to that in which the switch has turned.
    pub delay: f64,
}

/// Where a loop is as large as one, and what is left there.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Margin {
    /// In hertz.
    pub crossing: f64,
    /// Degrees that are left at the crossing. Below zero it swings.
    pub degrees: f64,
    /// How many times larger the loop could be until it swings.
    pub times: f64,
}

/// What the output does when the load jumps.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Jump {
    /// Volts by which it falls at most, or rises when the load goes away.
    pub volts: f64,
    /// Seconds until it stays within a tenth of that.
    pub rests: f64,
    /// Seconds and volts, for a plot.
    pub curve: Vec<(f64, f64)>,
}

fn at(re: f64, im: f64) -> Complex {
    Complex::new(re, im)
}

fn real(v: f64) -> Complex {
    at(v, 0.0)
}

fn beside(all: &[Complex]) -> Complex {
    ONE / all.iter().fold(real(0.0), |sum, z| sum + ONE / *z)
}

/// A capacitor with its resistor. One that is not there resists all.
fn series(ohms: f64, farads: f64, w: f64) -> Complex {
    if farads > 0.0 { at(ohms, -1.0 / (w * farads)) } else { real(1e15) }
}

fn size(z: Complex) -> f64 {
    z.re.hypot(z.im)
}

impl Control {
    /// The part of the time in which the main switch is on.
    fn on(&self) -> f64 {
        if self.way == Way::Up { 1.0 - self.input / self.output } else { self.output / self.input }.clamp(0.02, 0.98)
    }

    /// Of the capacitors and the load.
    fn load(&self, w: f64) -> Complex {
        let mut all: Vec<Complex> = vec![real(self.output / self.amps.max(1e-6))];
        for b in &self.banks {
            let n = b.count as f64;
            all.push(at(b.ohms / n, (w * b.henries - 1.0 / (w * b.farads)) / n));
        }
        beside(&all)
    }

    /// What the ramp and the clock make of a current that is set by its peak: how much it gives way to the output, in siemens,
    /// and what is left of a change that comes at this frequency.
    fn sampled(&self, ramp: f64, w: f64) -> (f64, Complex) {
        let on = self.on();
        let fills = if self.way == Way::Up { self.input } else { self.input - self.output }.max(0.02 * self.input) / self.henries;
        let gives = (1.0 - on) * (1.0 + ramp / fills) - 0.5;
        let half = PI * self.hertz;
        let sampling = ONE / at(1.0 - (w / half).powi(2), w / half * PI * gives);
        (gives.max(0.0) / (self.hertz * self.henries), sampling)
    }

    fn late(&self, w: f64) -> Complex {
        let (sin, cos) = (w * self.delay).sin_cos();
        at(cos, -sin)
    }

    /// From the amplifier to the output, and what the output is by itself for a load that changes, in ohms.
    fn stage(&self, w: f64) -> (Complex, Complex) {
        let load = self.load(w);
        match self.sets {
            Sets::Current { gain, ramp } => {
                let (gives, sampling) = self.sampled(ramp, w);
                if self.way == Way::Up {
                    let off = 1.0 - self.on();
                    let ohms = self.output / self.amps.max(1e-6);
                    // It fills its coil first, and the output gets less for that long.
                    let wrong = at(1.0, -w * self.henries / (off * off * ohms));
                    let source = beside(&[load, real(ohms), real(1.0 / (gives * off * off).max(1e-9))]);
                    return (real(gain * off) * wrong * sampling * source * self.late(w), source);
                }
                let source = beside(&[load, real(1.0 / gives.max(1e-9))]);
                (real(gain) * sampling * source * self.late(w), source)
            }
            Sets::Time { gain } => {
                let coil = at(self.ohms, w * self.henries);
                (real(gain) * load / (load + coil) * self.late(w), beside(&[load, coil]))
            }
        }
    }

    /// From the output to the amplifier's end, turned so that it helps.
    fn amplified(&self, w: f64) -> Complex {
        let p = &self.parts;
        let upper = if p.forward.0 > 0.0 { beside(&[real(p.upper.max(1e-3)), series(p.forward.1, p.forward.0, w)]) } else { real(p.upper.max(1e-3)) };
        let lower = if p.lower > 0.0 { real(p.lower) } else { real(1e15) };
        let back = beside(&[series(p.ohms, p.farads, w), series(0.0, p.small, w)]);
        match self.amplifier {
            Amplifier::Current { siemens, most } => lower / (lower + upper) * real(siemens) * beside(&[back, real(most / siemens)]),
            Amplifier::Voltage { hertz } => {
                let own = at(1e-4, w / (TAU * hertz));
                let ideal = back / upper;
                ideal / (ONE + own * (ONE + back / beside(&[upper, lower])))
            }
        }
    }

    /// The whole loop at a frequency: how large, and how many degrees are left until it swings.
    pub fn at(&self, hertz: f64) -> (f64, f64) {
        let t = self.whole(TAU * hertz);
        // It begins below a quarter turn late and only gets later, so its angle is known although a circle is not.
        let late = t.im.atan2(t.re).to_degrees();
        (size(t), 180.0 + if late > 90.0 { late - 360.0 } else { late })
    }

    fn whole(&self, w: f64) -> Complex {
        self.stage(w).0 * self.amplified(w)
    }

    /// The last frequency at which the loop is as large as one, and what is left there.
    pub fn margin(&self) -> Margin {
        let steps = 800;
        let (low, high) = (100.0f64, self.hertz);
        let hertz = |i: usize| low * (high / low).powf(i as f64 / steps as f64);
        let between = |a: f64, b: f64, is: &dyn Fn(f64) -> bool| {
            let (mut a, mut b) = (a, b);
            for _ in 0..30 {
                let m = (a * b).sqrt();
                if is(m) { a = m } else { b = m }
            }
            (a * b).sqrt()
        };
        let mut out = Margin { crossing: 0.0, degrees: 90.0, times: f64::INFINITY };
        let mut least = f64::INFINITY;
        for i in 1..=steps {
            let (a, b) = (hertz(i - 1), hertz(i));
            let (was, is) = (self.at(a), self.at(b));
            if was.0 >= 1.0 && is.0 < 1.0 {
                let f = between(a, b, &|f| self.at(f).0 >= 1.0);
                let degrees = self.at(f).1;
                if degrees < least {
                    least = degrees;
                    out.crossing = f;
                    out.degrees = degrees;
                }
            }
            if was.1 >= 0.0 && is.1 < 0.0 && b < 0.95 * self.hertz {
                let f = between(a, b, &|f| self.at(f).1 >= 0.0);
                out.times = out.times.min(1.0 / self.at(f).0);
            }
        }
        out
    }

    /// The load jumps by so many amperes, up or down. A coil that cannot follow makes it worse than the loop alone.
    pub fn jump(&self, amps: f64) -> Jump {
        let margin = self.margin();
        if margin.degrees <= 0.0 || margin.crossing <= 0.0 {
            return Jump { volts: f64::INFINITY, rests: f64::INFINITY, curve: Vec::new() };
        }
        // The answer to a step is the sum of all that swings in it: u(t) = 2/π ∫ Re Z(ω) sin(ωt)/ω dω.
        let (low, high, steps) = (margin.crossing / 3000.0, margin.crossing * 300.0, 3000);
        let ratio = (high / low).powf(1.0 / steps as f64);
        let all: Vec<(f64, f64)> = (0..=steps)
            .map(|i| {
                let w = TAU * low * ratio.powi(i);
                let (stage, source) = self.stage(w);
                (w, (source / (ONE + stage * self.amplified(w))).re)
            })
            .collect();
        let volts = |t: f64| {
            // Between two frequencies the real part is a straight line of ln ω, and the sine is summed exactly by its middle.
            let mut sum = 0.0;
            for pair in all.windows(2) {
                let ((a, x), (b, y)) = (pair[0], pair[1]);
                let turns = (b - a) * t;
                let middle = (a * b).sqrt();
                let part = if turns > 0.5 { ((a * t).cos() - (b * t).cos()) / (t * middle) } else { (middle * t).sin() * (b / a).ln() };
                sum += 0.5 * (x + y) * part;
            }
            2.0 / PI * sum
        };
        let end = 12.0 / margin.crossing;
        let mut curve: Vec<(f64, f64)> = (0..=240).map(|i| end * f64::from(i) / 240.0).map(|t| (t, if t > 0.0 { volts(t) * amps } else { 0.0 })).collect();
        let by_loop = curve.iter().map(|c| c.1.abs()).fold(0.0, f64::max);
        let farads: f64 = self.banks.iter().map(|b| b.count as f64 * b.farads).sum();
        // Volts that are left to turn the current in the coil round.
        let across = if amps > 0.0 { if self.way == Way::Up { self.input } else { self.input - self.output } } else if self.way == Way::Up { self.output - self.input } else { self.output };
        let by_coil = amps * amps * self.henries / (2.0 * farads * across.max(0.05 * self.output));
        if by_coil > by_loop && by_loop > 0.0 {
            curve.iter_mut().for_each(|c| c.1 *= by_coil / by_loop);
        }
        let most = by_loop.max(by_coil);
        let rests = curve.iter().rev().find(|c| c.1.abs() > 0.1 * most).map_or(0.0, |c| c.0);
        Jump { volts: most, rests, curve }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bank(count: usize, micro: f64, milli: f64) -> Bank {
        Bank { count, farads: micro * 1e-6, ohms: milli * 1e-3, henries: 0.5e-9 }
    }

    struct Measured {
        name: &'static str,
        control: Control,
        /// Hertz and degrees at the crossing.
        told: (f64, f64),
    }

    fn all() -> Vec<Measured> {
        let mut out = Vec::new();
        // Sheet of the SGM61060, page 10 (curve), 4, 20 and 23 (parts). Its own numbers for the power stage on page 23 need 148 µF
        // and next to no load.
        let c = Control {
            way: Way::Down, hertz: 500e3, input: 5.0, output: 1.2, amps: 0.1, henries: 1e-6, ohms: 0.02,
            banks: vec![bank(5, 148.0 / 5.0, 3.0)],
            sets: Sets::Current { gain: 19.0, ramp: 0.75 * 12.0 * 500e3 },
            amplifier: Amplifier::Current { siemens: 265e-6, most: 3000.0 },
            parts: Parts { upper: 20e3, lower: 20e3, forward: (150e-12, 0.0), ohms: 20e3, farads: 2.2e-9, small: 0.0 },
            delay: 0.0,
        };
        out.push(Measured { name: "SGM61060", control: c, told: (47.3e3, 67.0) });
        // Sheet of the SGM61184, page 10 (curves), 4, 20 and 23 (parts).
        let c = |forward| Control {
            way: Way::Down, hertz: 700e3, input: 12.0, output: 1.8, amps: 0.36, henries: 1e-6, ohms: 0.012,
            banks: vec![bank(4, 126.8 / 4.0, 3.0)],
            sets: Sets::Current { gain: 17.0, ramp: 0.75 * 14.5 * 700e3 },
            amplifier: Amplifier::Current { siemens: 1160e-6, most: 1e4 },
            parts: Parts { upper: 12.1e3, lower: 6.04e3, forward, ohms: 10e3, farads: 3.3e-9, small: 24e-12 },
            delay: 0.0,
        };
        out.push(Measured { name: "SGM61184", control: c((0.0, 0.0)), told: (71.2e3, 50.2) });
        out.push(Measured { name: "SGM61184, 180 pF", control: c((180e-12, 390.0)), told: (97.9e3, 67.2) });
        // Richtek AN028: figures 5, 12 and 17, its own chip.
        let sensed = 1.0 / 5.2;
        let c = Control {
            way: Way::Down, hertz: 340e3, input: 12.0, output: 3.3, amps: 3.0, henries: 10e-6, ohms: 0.01,
            banks: vec![bank(1, 44.0, 5.0)],
            sets: Sets::Current { gain: 5.2, ramp: 0.507 * 340e3 / sensed },
            amplifier: Amplifier::Current { siemens: 1.25e-3, most: 2.5e5 },
            parts: Parts { upper: 2.375e3, lower: 0.925e3, forward: (0.0, 0.0), ohms: 5.911e3, farads: 6.23e-9, small: 158e-12 },
            delay: 0.0,
        };
        out.push(Measured { name: "Richtek AN028", control: c, told: (43e3, 42.0) });
        // A board of Würth with three sets of parts, shown by Rohde & Schwarz (Oscilloscope Days 2024, part 1b, pages 11 to 20).
        let c = |ohms, farads, forward, small| Control {
            way: Way::Down, hertz: 510e3, input: 19.0, output: 5.0, amps: 2.0, henries: 10e-6, ohms: 0.075,
            banks: vec![bank(1, 227.5, 20.0)],
            sets: Sets::Time { gain: 22.9 },
            amplifier: Amplifier::Voltage { hertz: 10e6 },
            parts: Parts { upper: 4.33e3, lower: 825.0, forward: (forward, 82.0), ohms, farads, small },
            delay: 0.0,
        };
        out.push(Measured { name: "Würth board, A", control: c(10e3, 4.7e-9, 4.7e-9, 3.3e-9), told: (18.9e3, 16.0) });
        out.push(Measured { name: "Würth board, B", control: c(2.55e3, 10e-9, 4.7e-9, 1.5e-9), told: (17.6e3, 51.4) });
        out.push(Measured { name: "Würth board, B+C", control: c(2.55e3, 10e-9, 9.4e-9, 1.5e-9), told: (28.4e3, 63.6) });
        out
    }

    #[test]
    fn seven_measured_loops() {
        let mut off = (0.0f64, 0.0f64);
        for m in all() {
            let got = m.control.margin();
            let (crossing, degrees) = (got.crossing / m.told.0 - 1.0, got.degrees - m.told.1);
            println!("{:<18} crossing {:>5.1} kHz, told {:>5.1} ({:+.0}%)   margin {:>4.0}°, told {:>3.0} ({:+.0})   x{:.1}", m.name, got.crossing / 1e3, m.told.0 / 1e3, 100.0 * crossing, got.degrees, m.told.1, degrees, got.times);
            assert!(crossing.abs() < 0.4 && degrees.abs() < 13.0, "{}", m.name);
            off = (off.0 + crossing.abs() / 7.0, off.1 + degrees.abs() / 7.0);
        }
        println!("on average {:.0}% and {:.0}° off", 100.0 * off.0, off.1);
        assert!(off.0 < 0.2 && off.1 < 9.0);
    }
}

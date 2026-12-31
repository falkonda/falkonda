//! Whether a supply stays calm: its control loop with the real parts around the chip, when they are fresh and when they are worn, at
//! each input and load. And the parts at the amplifier of the chip that make it calm.

use super::chips::{Loop, Net, Way};
use super::control::{Amplifier, Bank, Control, Jump, Margin, Parts, Sets};
use super::power::{ESL, ESR, steps_up};
use super::values::{of_hundred, single};
use std::f64::consts::TAU;

/// Below this many degrees a supply answers with a long ring, and a part that is a little off can let it swing.
pub const CALM: f64 = 45.0;
/// Below this it is as good as swinging.
pub const SWINGS: f64 = 25.0;
/// What is wanted when the parts are chosen here, also in the worst case.
const WANTED: f64 = 55.0;
/// The ramp that a chip adds, for each ampere at which it stops: so it fits the measured loops of two chips. See `control.rs`.
const RAMP: f64 = 0.75;
/// What a ceramic capacitor has at its best and at its worst, against what is counted: fresh ones on the large side, and those that
/// lost to heat, cold and ten years.
const FARADS: [f64; 2] = [1.3, 0.7];
/// The same for a coil, whose makers allow a fifth both ways, and which gives way a little when it is full.
const HENRIES: [f64; 2] = [1.2, 0.7];

/// What is known about the control loop of a supply.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Steady {
    /// Nothing switches, and the capacitors are those of the sheet.
    #[default]
    Linear,
    /// The margin as usual, and the fewest degrees over all inputs, loads and tolerances of its parts.
    Known { usual: Margin, least: f64 },
    /// The sheet says where it crosses, and nothing about the margin.
    Crossing(f64),
    /// The sheet says nothing.
    Silent,
}

impl Steady {
    /// For a table: how many degrees are left, or that nobody knows.
    pub fn words(&self) -> String {
        match self {
            Steady::Linear => "Nothing switches".into(),
            Steady::Known { usual, least } => format!("{:.0}°, at worst {:.0}°", usual.degrees, least),
            Steady::Crossing(_) | Steady::Silent => "Not known".into(),
        }
    }

    /// Whether it is calm, as far as one knows.
    pub fn is_calm(&self) -> Option<bool> {
        match self {
            Steady::Linear => Some(true),
            Steady::Known { least, .. } => Some(*least >= CALM),
            _ => None,
        }
    }
}

/// The curves of a loop, for a plot.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Curves {
    /// Hertz, decibels, and degrees that are left.
    pub gain: Vec<(f64, f64, f64)>,
    /// What the output does when the load jumps by so many amperes.
    pub amps: f64,
    pub jump: Jump,
}

/// A supply as its loop sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Circuit {
    pub way: Way,
    pub control: Loop,
    pub hertz: f64,
    pub input: (f64, f64),
    pub output: f64,
    pub amps: f64,
    pub henries: f64,
    /// Of the coil and the switches.
    pub ohms: f64,
    /// Capacitors at the output, with what each of them has for a wave of a few millivolts: how many, farads, ohms, henries.
    pub banks: Vec<Bank>,
    pub parts: Parts,
}

/// So many ceramic capacitors with so many farads left altogether.
pub fn ceramics(count: usize, farads: f64) -> Bank {
    Bank { count, farads: farads / count.max(1) as f64, ohms: ESR, henries: ESL }
}

impl Circuit {
    /// Its loop with this input and load, and with parts that are so much off. `None` if the sheet does not say enough.
    fn at(&self, input: f64, amps: f64, farads: f64, henries: f64) -> Option<Control> {
        let Loop::Open { siemens, most, gain, stops } = self.control else { return None };
        let way = if steps_up(self.way, input, self.output) { Way::Up } else { Way::Down };
        Some(Control {
            way,
            hertz: self.hertz,
            input,
            output: self.output,
            amps,
            henries: henries * self.henries,
            ohms: self.ohms,
            banks: self.banks.iter().map(|b| Bank { farads: farads * b.farads, ..*b }).collect(),
            sets: Sets::Current { gain, ramp: RAMP * stops * self.hertz },
            amplifier: Amplifier::Current { siemens, most },
            parts: self.parts,
            delay: 0.0,
        })
    }

    /// In the middle of its inputs, with its whole load.
    fn usual(&self) -> Option<Control> {
        self.at((self.input.0 * self.input.1).sqrt(), self.amps, 1.0, 1.0)
    }

    pub fn steady(&self) -> Steady {
        let Some(usual) = self.usual() else {
            let farads: f64 = self.banks.iter().map(|b| b.count as f64 * b.farads).sum();
            return match self.control {
                Loop::Crossing(product) => Steady::Crossing(product / (self.output * farads)),
                _ => Steady::Silent,
            };
        };
        let mut least = f64::MAX;
        for input in [self.input.0, self.input.1] {
            for amps in [0.1 * self.amps, self.amps] {
                for farads in FARADS {
                    for henries in HENRIES {
                        if let Some(c) = self.at(input, amps, farads, henries) {
                            least = least.min(c.margin().degrees);
                        }
                    }
                }
            }
        }
        Steady::Known { usual: usual.margin(), least }
    }

    /// Its curves, and the output while the load jumps by half of all that it gives.
    pub fn curves(&self) -> Option<Curves> {
        let usual = self.usual()?;
        let gain = (0..=160).map(|i| 100.0 * (self.hertz / 100.0).powf(f64::from(i) / 160.0)).map(|f| {
            let (size, left) = usual.at(f);
            (f, 20.0 * size.log10(), left)
        });
        let amps = self.amps / 2.0;
        Some(Curves { gain: gain.collect(), amps, jump: usual.jump(amps) })
    }

    /// Chooses the resistor and the capacitors at the end of the amplifier, and the one beside the upper resistor: as fast as a tenth of the
    /// switching allows, and slower until it is calm in the worst case too.
    pub fn calmed(&self) -> Option<Parts> {
        let Loop::Open { siemens, gain, .. } = self.control else { return None };
        let farads: f64 = self.banks.iter().map(|b| b.count as f64 * b.farads).sum();
        let own = self.banks.iter().map(|b| b.ohms / b.count.max(1) as f64).fold(f64::MAX, f64::min);
        let p = self.parts;
        let part = if p.lower > 0.0 { p.lower / (p.lower + p.upper) } else { 1.0 };
        let off = if self.way == Way::Up { self.input.0 / self.output } else { 1.0 };
        let mut best: Option<(f64, Parts)> = None;
        let mut crossing = self.hertz / 10.0;
        if self.way == Way::Up {
            // It fills its coil first and gives less that long: it must be slower than that.
            let wrong = off * off * self.output / self.amps / (TAU * self.henries);
            crossing = crossing.min(wrong / 4.0);
        }
        for _ in 0..14 {
            let ohms = of_hundred(TAU * crossing * farads / (siemens * part * gain * off));
            // The output with its load gives way from here on. Much slower than the crossing it would creep back after a jump.
            let gives = self.amps / (TAU * self.output * farads);
            let zero = gives.clamp(crossing / 12.0, crossing / 6.0);
            let slow = single(1.0 / (TAU * ohms * zero));
            // Takes the steps of the switches away, far above the crossing.
            let small = single((own * farads / ohms).max(1.0 / (TAU * ohms * 0.5 * self.hertz)));
            for forward in [0.0, single(1.0 / (TAU * p.upper.max(1.0) * crossing * 2.0 * part.max(0.05)))] {
                if forward > 0.0 && (part > 0.9 || p.upper <= 0.0) {
                    continue;
                }
                let parts = Parts { forward: (forward, 0.0), ohms, farads: slow, small, ..p };
                let Steady::Known { least, .. } = (Circuit { parts, ..self.clone() }).steady() else { return None };
                if best.is_none_or(|b| least > b.0 + 3.0) {
                    best = Some((least, parts));
                }
            }
            if best.is_some_and(|b| b.0 >= WANTED) {
                break;
            }
            crossing *= 0.82;
        }
        best.map(|b| b.1)
    }
}

/// Whether a part between these two belongs to the loop, and may be changed to calm it.
#[allow(dead_code)]
pub fn is_of_loop(between: (Net, Net)) -> bool {
    matches!(between, (Net::Compare, _) | (_, Net::Compare) | (Net::Middle, _) | (_, Net::Middle))
}

//! What a device may send back into its supply, as the standards say, and what it is measured with.

use ecad_say::{Said, say};
use crate::web::Link;
use ecad_sim::Complex;
use std::f64::consts::TAU;

/// From where to where all of these measure, in hertz.
pub const FROM: f64 = 150e3;
pub const TO: f64 = 30e6;

/// Whose limits count.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Rule {
    /// CISPR 32 class B, which EN 55032 and FCC part 15 have as well: what stands in homes.
    Home,
    /// Class A of the same: offices and factories only.
    Office,
    /// CISPR 25, which EN 55025 took over: in cars. Its classes go from 1 to 5, the strictest.
    Car(u8),
}

/// In decibels over a microvolt. A detector for the peak, one that hears as people do, and one for the mean.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Limit {
    pub peak: Option<f64>,
    pub quasi: f64,
    pub mean: f64,
}

/// Bands of CISPR 25 from 150 kHz to 30 MHz by the voltage method: megahertz, the three limits of class 5, and how
/// much more each class below may have.
const BANDS: [([f64; 2], [f64; 3], f64); 4] = [
    ([0.15, 0.30], [70.0, 57.0, 50.0], 10.0),
    ([0.53, 1.8], [54.0, 41.0, 34.0], 8.0),
    ([5.9, 6.2], [53.0, 40.0, 33.0], 6.0),
    ([26.0, 28.0], [44.0, 31.0, 24.0], 6.0),
];

impl Rule {
    pub const ALL: [Rule; 7] =
        [Rule::Home, Rule::Office, Rule::Car(5), Rule::Car(4), Rule::Car(3), Rule::Car(2), Rule::Car(1)];

    pub fn name(self) -> Said {
        match self {
            Rule::Home => say!("CISPR 32 class B"),
            Rule::Office => say!("CISPR 32 class A"),
            Rule::Car(class) => say!("CISPR 25 class {class}"),
        }
    }

    /// Where such devices are used.
    pub fn used(self) -> Said {
        match self {
            Rule::Home => say!("for homes, the same as FCC part 15 class B"),
            Rule::Office => say!("for offices and factories, not for homes"),
            Rule::Car(5) => say!("for cars, the strictest"),
            Rule::Car(_) => say!("for cars"),
        }
    }

    /// As it is typed: `b`, `a`, `25-5`.
    pub fn read(text: &str) -> Option<Rule> {
        let text = text.trim().to_ascii_lowercase().replace([' ', '_'], "-");
        let last = text.rsplit('-').next()?.trim_start_matches("class");
        match last {
            "b" | "home" => Some(Rule::Home),
            "a" | "office" => Some(Rule::Office),
            _ => {
                let class = last.parse().ok().filter(|c| (1..=5).contains(c))?;
                let is_car = text == last || ["25", "cispr25", "cispr-25", "car"].iter().any(|n| text.starts_with(n));
                is_car.then_some(Rule::Car(class))
            }
        }
    }

    /// None where nothing is asked for.
    pub fn at(self, hertz: f64) -> Option<Limit> {
        if !(0.999 * FROM..=1.001 * TO).contains(&hertz) {
            return None;
        }
        let mega = hertz / 1e6;
        // From one to the other along a line over the logarithm of the frequency.
        let falls = |from: f64| from - 10.0 * (mega / 0.15).ln() / (0.5f64 / 0.15).ln();
        let both = |quasi: f64, less: f64| Some(Limit { peak: None, quasi, mean: quasi - less });
        match self {
            Rule::Home if mega < 0.5 => both(falls(66.0), 10.0),
            Rule::Home if mega <= 5.0 => both(56.0, 10.0),
            Rule::Home => both(60.0, 10.0),
            Rule::Office if mega < 0.5 => both(79.0, 13.0),
            Rule::Office => both(73.0, 13.0),
            Rule::Car(class) => {
                let (_, [peak, quasi, mean], step) = BANDS.iter().find(|b| (b.0[0]..=b.0[1]).contains(&mega))?;
                let more = f64::from(5 - class.clamp(1, 5)) * step;
                Some(Limit { peak: Some(peak + more), quasi: quasi + more, mean: mean + more })
            }
        }
    }

    pub fn bench(self) -> Setup {
        match self {
            Rule::Car(_) => Setup::CAR,
            _ => Setup::HOME,
        }
    }
}

/// How it is measured: a network at the end of the cable that is the same everywhere, one for each wire, with the
/// receiver of 50 ohms on it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Setup {
    /// The coil in it, in henries.
    pub henries: f64,
    /// From the wire to the receiver, in farads.
    pub farads: f64,
    /// What holds the other end of the coil still.
    pub behind: (f64, f64),
    /// The cable to the device, for the current that goes in one wire and back in the other, and for the current
    /// that goes the same way in both, in henries.
    pub cable: [f64; 2],
}

/// The receiver, with the resistor that is always there.
const RECEIVER: f64 = 50.0 * 1000.0 / 1050.0;

impl Setup {
    /// 5 µH and 0.2 m of wires, 5 cm above a plate.
    pub const CAR: Setup = Setup { henries: 5e-6, farads: 0.1e-6, behind: (0.0, 1e-6), cable: [0.15e-6, 0.12e-6] };
    /// 50 µH and 0.8 m of cable.
    pub const HOME: Setup = Setup { henries: 50e-6, farads: 0.25e-6, behind: (5.0, 8e-6), cable: [0.5e-6, 0.6e-6] };

    /// From one wire to the plate.
    pub fn ohms(&self, s: Complex) -> Complex {
        let one = Complex::from(1.0);
        let series = |ohms, henries, farads| Link::Series { ohms, henries, farads }.gives(s);
        one / (series(RECEIVER, 0.0, self.farads) + series(self.behind.0, self.henries, self.behind.1))
    }

    /// The part of the voltage of a wire that the receiver gets.
    pub fn hears(&self, s: Complex) -> Complex {
        let receiver = Complex::from(RECEIVER);
        receiver / (receiver + Complex::from(1.0) / (s * self.farads.into()))
    }
}

/// Volts that turn, as the receiver tells them.
pub fn decibels(volts: f64) -> f64 {
    20.0 * (volts.max(1e-12) / 2f64.sqrt() * 1e6).log10()
}

pub(crate) fn turning(hertz: f64) -> Complex {
    Complex::new(0.0, TAU * hertz)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_as_in_the_standards() {
        let mean = |rule: Rule, mega: f64| rule.at(mega * 1e6).map(|l| l.mean);
        assert_eq!(mean(Rule::Home, 0.15), Some(56.0));
        assert!((mean(Rule::Home, 0.4999).unwrap() - 46.0).abs() < 0.01);
        assert_eq!(mean(Rule::Home, 3.0), Some(46.0));
        assert_eq!(mean(Rule::Home, 30.0), Some(50.0));
        assert_eq!(mean(Rule::Office, 0.2), Some(66.0));
        assert_eq!(mean(Rule::Office, 10.0), Some(60.0));
        assert_eq!(mean(Rule::Car(5), 1.0), Some(34.0));
        assert_eq!(Rule::Car(1).at(1e6), Some(Limit { peak: Some(86.0), quasi: 73.0, mean: 66.0 }));
        assert_eq!(Rule::Car(3).at(27e6), Some(Limit { peak: Some(56.0), quasi: 43.0, mean: 36.0 }));
        assert_eq!(mean(Rule::Car(5), 3.0), None);
        assert_eq!(mean(Rule::Home, 40.0), None);
    }

    #[test]
    fn typed_as_people_do() {
        for (text, rule) in [
            ("b", Rule::Home),
            ("Class A", Rule::Office),
            ("cispr 32 class b", Rule::Home),
            ("5", Rule::Car(5)),
            ("25-3", Rule::Car(3)),
            ("cispr 25 class 4", Rule::Car(4)),
        ] {
            assert_eq!(Rule::read(text), Some(rule), "{text}");
        }
        assert_eq!(Rule::read("6"), None);
        assert_eq!(Rule::read("cispr 32 class 5"), None);
    }

    /// Both networks are 50 ohms from some megahertz on, and much less at 150 kHz.
    #[test]
    fn networks() {
        let ohms = |setup: Setup, hertz: f64| setup.ohms(turning(hertz)).magnitude();
        assert!((ohms(Setup::HOME, 10e6) - 47.6).abs() < 1.0);
        assert!((ohms(Setup::CAR, 30e6) - 47.6).abs() < 1.0);
        assert!((3.0..8.0).contains(&ohms(Setup::CAR, 150e3)), "{}", ohms(Setup::CAR, 150e3));
        assert!((30.0..42.0).contains(&ohms(Setup::HOME, 150e3)), "{}", ohms(Setup::HOME, 150e3));
    }
}

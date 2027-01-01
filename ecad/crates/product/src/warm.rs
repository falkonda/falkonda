//! How much a wire may carry before it gets too warm.
//!
//! The table is the one that wire makers print for single wires of equipment in air of 30 °C ("Suggested ampacities, all
//! single-conductor insulation types"). It is reckoned to another room and another limit by the heat that a wire gives off,
//! which grows with how much warmer it is than the air, while its own heat grows with the square of the current. Many wires
//! with current in one bundle keep each other warm: for that there are the factors of the NEC.

use crate::family::WIRES;

/// Where the numbers are from, for whoever wants to look them up.
pub const SOURCES: &str = "IEWC, Suggested Ampacities (single wire in air of 30 °C); NEC 2020, table 310.15(C)(1) for several wires in one bundle";

/// What the insulation stands, in °C: the columns of the table.
const CLASSES: [f64; 6] = [80.0, 90.0, 105.0, 125.0, 150.0, 200.0];
/// Copper in mm², and amperes for each class. One line for each of AWG 30, 28, 26, 24, 22, 20, 18, 16, 14.
const AMPS: [(f64, [f64; 6]); 9] = [
    (0.05, [2.0, 3.0, 3.0, 3.0, 3.0, 4.0]),
    (0.08, [3.0, 4.0, 4.0, 5.0, 5.0, 6.0]),
    (0.14, [4.0, 5.0, 5.0, 6.0, 6.0, 7.0]),
    (0.22, [6.0, 7.0, 7.0, 8.0, 8.0, 10.0]),
    (0.34, [8.0, 9.0, 10.0, 11.0, 12.0, 13.0]),
    (0.5, [10.0, 12.0, 13.0, 14.0, 15.0, 17.0]),
    (0.75, [15.0, 16.0, 18.0, 20.0, 22.0, 24.0]),
    (1.5, [18.0, 20.0, 24.0, 26.0, 29.0, 32.0]),
    (2.5, [20.0, 25.0, 33.0, 40.0, 40.0, 45.0]),
];
/// The air of the table.
const AIR: f64 = 30.0;
/// So many wires with current in one bundle, and how much of its amperes each keeps.
const CROWD: [(usize, f64); 7] = [(3, 1.0), (6, 0.8), (9, 0.7), (20, 0.5), (30, 0.45), (40, 0.4), (usize::MAX, 0.35)];

/// How warm it is where a cable runs, and how warm its copper may get. In °C.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Warmth {
    pub around: f64,
    pub most: f64,
}

impl Default for Warmth {
    /// Inside of a case, with the cheapest insulation and some room to its limit.
    fn default() -> Warmth {
        Warmth { around: 50.0, most: 70.0 }
    }
}

impl Warmth {
    /// The next one that can be: from -40 to 180 °C around, and at least 5 °C more in the copper.
    pub fn tidy(self) -> Warmth {
        let around = self.around.clamp(-40.0, 180.0);
        Warmth { around, most: self.most.clamp(around + 5.0, CLASSES[5]) }
    }

    /// What the insulation has to stand.
    pub fn class(self) -> f64 {
        CLASSES.into_iter().find(|c| *c >= self.most).unwrap_or(CLASSES[5])
    }

    /// The amperes at which the copper is just as warm as it may be, with so many wires with current beside it, itself
    /// among them.
    pub fn amps(self, mm2: f64, crowd: usize) -> f64 {
        let own = self.tidy();
        let column = CLASSES.iter().position(|c| *c == own.class()).unwrap_or(5);
        let table = at(mm2, column);
        let less = CROWD.iter().find(|c| crowd <= c.0).map_or(0.35, |c| c.1);
        table * ((own.most - own.around) / (own.class() - AIR)).sqrt() * less
    }

    /// How warm the copper gets with so many amperes.
    pub fn warms(self, amps: f64, mm2: f64, crowd: usize) -> f64 {
        let own = self.tidy();
        own.around + (own.most - own.around) * (amps / own.amps(mm2, crowd)).powi(2)
    }
}

/// The table, with what lies between two of its lines on a straight line in logarithms.
fn at(mm2: f64, column: usize) -> f64 {
    let last = AMPS.len() - 1;
    let i = AMPS.iter().position(|a| a.0 >= mm2).unwrap_or(last).clamp(1, last);
    let (low, high) = (AMPS[i - 1], AMPS[i]);
    let part = (mm2 / low.0).ln() / (high.0 / low.0).ln();
    // Beyond its ends it goes on with the usual slope, which is a little less than that of the copper.
    let part = if mm2 > AMPS[last].0 || mm2 < AMPS[0].0 { part.clamp(0.0, 1.0) } else { part };
    let inside = low.1[column] * (high.1[column] / low.1[column]).powf(part);
    let beyond = (mm2 / mm2.clamp(AMPS[0].0, AMPS[last].0)).powf(0.6);
    inside * beyond
}

/// How much a wire may carry: no more than keeps it cool enough, and no more than 10 A for each mm², so that the contacts at
/// its ends, whose amperes go by the thickest wire that fits, stay cool as well.
pub fn carries(mm2: f64, warmth: Warmth, crowd: usize) -> f64 {
    crate::family::carries(mm2).min(warmth.amps(mm2, crowd))
}

/// The thinnest wire for so many amperes.
pub fn thinnest(amps: f64, warmth: Warmth, crowd: usize) -> Option<f64> {
    WIRES.iter().map(|w| w.0).find(|w| carries(*w, warmth, crowd) >= amps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_the_table_says() {
        let air = |class: f64| Warmth { around: 30.0, most: class };
        for (mm2, amps) in AMPS {
            for (class, a) in CLASSES.into_iter().zip(amps) {
                assert!((air(class).amps(mm2, 1) - a).abs() < 1e-9, "{mm2} mm² at {class} °C");
            }
        }
        // By hand: 6 A · √(20 / 50) = 3.79 A, and 80 % of it with five wires beside each other.
        let usual = Warmth::default();
        assert!((usual.amps(0.22, 2) - 3.7947).abs() < 1e-3 && (usual.amps(0.22, 5) - 3.0358).abs() < 1e-3);
        // Half of that current warms a quarter as much.
        assert!((usual.warms(3.7947 / 2.0, 0.22, 2) - 55.0).abs() < 0.01);
    }

    #[test]
    fn more_copper_carries_more_and_more_heat_less() {
        for crowd in [1, 5, 12, 50] {
            let all: Vec<f64> = (1..100).map(|i| Warmth::default().amps(0.03 * f64::from(i), crowd)).collect();
            assert!(all.windows(2).all(|w| w[0] <= w[1] + 1e-9), "{all:?}");
        }
        let hot = Warmth { around: 65.0, most: 70.0 };
        assert!(hot.amps(0.5, 1) < Warmth::default().amps(0.5, 1));
        assert!(thinnest(3.0, hot, 1) > thinnest(3.0, Warmth::default(), 1));
        // Nonsense is put right and not reckoned with.
        assert!(Warmth { around: 90.0, most: 20.0 }.amps(0.5, 1) > 0.0);
    }
}

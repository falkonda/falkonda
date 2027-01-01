//! What protection lets through, and what chips bear.
//!
//! Data sheets of chips rarely tell what a pin bears in the first hundred nanoseconds, as people in
//! laboratories measure it with pulses of that length. Two that were measured in public: 4 A at 52 V for
//! the bus pin of a CAN driver, 9 A at 32 V for a pin of a microcontroller (zur Nieden, Scheier and others,
//! "System of ESD thermal failures and protection strategies on system level", TU Dortmund 2014). The
//! weaker one stands for all whose figure nobody told.

use super::circuit::{Bend, Run, through};
use crate::guard;
use crate::view::View;

/// The length of the pulse that limits are measured with, in seconds.
pub(crate) const PULSE: f64 = 100e-9;
/// What a pin bears for so long, in amperes.
pub(crate) const AMPS: f64 = 4.0;
/// The diodes inside of a chip: their voltage and what they resist.
pub(crate) const BODY: f64 = 0.7;
pub(crate) const PIN: f64 = 3.0;
/// What a pin holds, in farads.
pub(crate) const HOLDS: f64 = 5e-12;
/// A gate bears so many times the voltage that it is made for, for some nanoseconds, and breaks through at
/// so many times.
pub(crate) const GATE: f64 = 1.5;
pub(crate) const GATE_BREAKS: f64 = 2.5;
/// A transistor breaks through at so many times the voltage that it is made for, and is taken as made for so
/// many volts if nobody knows.
pub(crate) const BREAKS: f64 = 1.2;
pub(crate) const RATED: f64 = 40.0;
/// What a transistor bears for so short a time, compared with what it carries for ever.
pub(crate) const TIMES: f64 = 3.0;

/// Chips with a protection for sparks at the pins of their plug. From memory of their data sheets.
const HARD: [(&str, f64); 7] = [
    ("MAX3232E", 8.0), ("MAX3221E", 8.0), ("SP3232E", 8.0), ("TRS3232E", 8.0), ("ST3232E", 8.0), ("THVD14", 8.0),
    ("THVD24", 8.0),
];

/// Small diodes for the lines of a plug, by a word of their name: from which voltage on they conduct, and what
/// they resist. Read off public curves. What is left is taken as usual ones are.
const SMALL: [(&str, Bend); 4] =
    [("USBLC6", (7.0, 1.2)), ("TPD", (9.0, 0.65)), ("PRTR5V", (7.5, 1.0)), ("PUSB3", (6.0, 0.5))];
const USUAL: Bend = (8.0, 0.8);
/// Backwards.
pub(crate) const BACK: Bend = (1.3, 0.55);

#[derive(Clone, Debug)]
pub(crate) enum Bears {
    /// So many amperes for [`PULSE`]. `to`: the supply of this voltage that its upper diode leads to.
    Current { up: Bend, to: String, supply: f64, down: Bend, amps: f64, is_told: bool },
    /// So many volts against `to`.
    Voltage { to: String, volts: f64, is_told: bool },
}

/// The voltage that the name of a small protection diode has in it: `PESD12VL1BA`, `SP0504`, `ESD5V0S1`.
fn made_for(names: &str) -> Option<f64> {
    let word = names.split([' ', '_']).next()?;
    if word.starts_with("SM712") {
        return Some(12.0);
    }
    // `5V0`, `3V3`, `12V`, `24V`.
    let bytes = word.as_bytes();
    for at in (1..bytes.len()).filter(|&i| bytes[i] == b'V' && bytes[i - 1].is_ascii_digit()) {
        let from = (0..at).rev().take_while(|&i| bytes[i].is_ascii_digit() || bytes[i] == b'.').last()?;
        let after: String = word[at + 1..].chars().take_while(char::is_ascii_digit).take(1).collect();
        let volts: f64 = format!("{}.{after}0", word[from..at].trim_end_matches('.')).parse().ok()?;
        if (2.0..100.0).contains(&volts) {
            return Some(volts);
        }
    }
    // `SM05`, `GSOT12`, `ESD9B5.0`.
    ["GSOT", "SMS", "SM"].iter().find_map(|family| {
        let digits: String = word.strip_prefix(family)?.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok().filter(|v| (3.0..=36.0).contains(v))
    })
}

/// What a protection does with a voltage at its line, and with one below ground.
pub(crate) fn protection(view: &View, part: u32) -> (Bend, Bend) {
    let names = view.names(part);
    let about = view.about(part);
    let has = |words: &[&str]| words.iter().any(|w| about.contains(w));
    let small = guard::SMALL;
    let mut up = guard::read(&names);
    if up == small {
        let known = SMALL.iter().find(|s| names.contains(s.0)).map(|s| s.1);
        up = known.or_else(|| made_for(&names).map(scaled)).unwrap_or(USUAL);
    }
    if has(&["VARISTOR", "MLV", "MOV"]) {
        // The voltage in its name is what it works at. At amperes it holds more than twice that.
        let volts = made_for(&names).unwrap_or(14.0);
        up = (2.0 * volts, 0.5 + 0.03 * volts);
        return (up, up);
    }
    // Two in a row in one package let through the same both ways: `CA`, `B`.
    let word = names.split([' ', '_']).next().unwrap_or("");
    let is_even = has(&["BIDIRECTIONAL", "BIDIR", "BOTH DIRECTIONS", "BOTH WAYS"]) || word.ends_with("CA") || word.starts_with("PESD") && (word.contains("BA") || word.contains("BL"));
    (up, if is_even { up } else { BACK })
}

/// A usual protection for a line of so many volts.
pub(crate) fn usual_for(volts: f64) -> Bend {
    if volts <= 5.3 { USUAL } else { scaled(volts) }
}

/// For another voltage than the usual 5 V.
fn scaled(volts: f64) -> Bend {
    let times = (volts / 5.0).max(1.0);
    (if volts < 4.5 { volts + 2.0 } else { 1.2 * volts + 1.5 }, 0.7 * times.powf(0.8))
}

/// The amperes that a pin of a chip bears for [`PULSE`], and whether that is told: by the field `ESD` of
/// the part, such as `8kV` at the plug as in the test of the standard, or `2kV HBM`, or known of its family.
pub(crate) fn bears(view: &View, part: u32) -> (f64, bool) {
    let field = ["ESD", "Esd", "ESD Rating"].iter().find_map(|n| view.footprint(part).field(n));
    if let Some(amps) = field.and_then(read) {
        return (amps, true);
    }
    let names = view.names(part);
    // Pulses of the standard are about as strong as 100 ns of 2 A for each kilovolt.
    HARD.iter().find(|h| names.contains(h.0)).map_or((AMPS, false), |h| (2.0 * h.1, true))
}

/// The two rules of thumb are those of <https://www.hppi.de/files/TLP_HBM_IEC_Correlation.pdf>.
pub(crate) fn read(text: &str) -> Option<f64> {
    let text = text.to_uppercase().replace([' ', '±'], "");
    let digits: String = text.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let number: f64 = digits.parse().ok()?;
    let unit = &text[text.find(&digits)? + digits.len()..];
    if unit.starts_with('A') {
        return Some(number).filter(|a| (0.1..200.0).contains(a));
    }
    let kilovolts = if unit.starts_with("KV") { number } else if unit.starts_with('V') { number / 1e3 } else { return None };
    let amps = if text.contains("HBM") { kilovolts / 1.5 } else { 2.0 * kilovolts };
    Some(amps).filter(|a| (0.1..200.0).contains(a))
}

/// What a victim gets of a spark.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Gets {
    /// The highest voltage at it, and the strongest current into it, with their signs.
    pub volts: f64,
    pub amps: f64,
    /// Compared with what it bears.
    pub share: f64,
}

impl Bears {
    /// The node that it looks at, besides its own.
    pub fn to(&self) -> &str {
        match self {
            Bears::Current { to, .. } | Bears::Voltage { to, .. } => to,
        }
    }

    /// The current into it at a moment.
    pub fn amps(&self, volts: f64, at_other: f64) -> f64 {
        match self {
            Bears::Current { up, to, down, .. } => {
                // With a supply, its lower diode still leads to ground.
                let below = if to == "0" || matches!(self, Bears::Current { supply, .. } if *supply == 0.0) { volts - at_other } else { volts };
                through(*up, volts - at_other) - through(*down, -below)
            }
            Bears::Voltage { .. } => 0.0,
        }
    }

    /// Heat has no time to go away far, so a pulse of a quarter of the time may have twice the power (Wunsch
    /// and Bell). The worst stretch of what comes counts.
    pub fn gets(&self, run: &Run, volts: &[f64], other: &[f64]) -> Gets {
        let most = |values: &mut dyn Iterator<Item = f64>| values.fold(0.0_f64, |m, v| if v.abs() > m.abs() { v } else { m });
        match self {
            Bears::Voltage { volts: bears, .. } => {
                let top = most(&mut volts.iter().zip(other).map(|(v, o)| v - o));
                Gets { volts: top, amps: 0.0, share: top.abs() / bears }
            }
            Bears::Current { up, supply, down, amps: bears, .. } => {
                let amps: Vec<f64> = volts.iter().zip(other).map(|(v, o)| self.amps(*v, *o)).collect();
                let limit = |i: f64| match i > 0.0 {
                    true => (supply + up.0 + up.1 * bears) * bears,
                    false => (down.0 + down.1 * bears) * bears,
                };
                // As part of what it bears, summed up over time.
                let mut sum = vec![0.0; amps.len()];
                for i in 1..amps.len() {
                    let part = volts[i].abs() * amps[i].abs() / limit(amps[i]);
                    sum[i] = sum[i - 1] + part * (run.times[i] - run.times[i - 1]);
                }
                let mut share = 0.0_f64;
                for long in [1.0, 2.0, 4.0, 8.0, 15.0, 30.0, 50.0, 80.0, 120.0, 180.0, 260.0].map(|ns| ns * 1e-9) {
                    let mut from = 0;
                    for to in 0..amps.len() {
                        while run.times[to] - run.times[from] > long {
                            from += 1;
                        }
                        share = share.max((sum[to] - sum[from]) / (long * PULSE).sqrt());
                    }
                }
                Gets { volts: most(&mut volts.iter().copied()), amps: most(&mut amps.iter().copied()), share }
            }
        }
    }

    pub fn is_told(&self) -> bool {
        match self {
            Bears::Current { is_told, .. } | Bears::Voltage { is_told, .. } => *is_told,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shock::circuit::{Piece, joined, solve, write};
    use crate::shock::gun;

    #[test]
    fn reads_what_a_chip_is_said_to_bear() {
        assert_eq!(read("±8kV contact"), Some(16.0));
        assert_eq!(read("2kV HBM"), Some(2.0 / 1.5));
        assert_eq!(read("2000 V HBM"), Some(2.0 / 1.5));
        assert_eq!(read("5.5A"), Some(5.5));
        assert_eq!(read("yes"), None);
    }

    #[test]
    fn reads_small_ones() {
        for (name, volts) in [("PESD5V0S1BA", 5.0), ("PESD12VL1BA", 12.0), ("ESD9B3V3", 3.3), ("GSOT24C", 24.0), ("SM712", 12.0)] {
            assert_eq!(made_for(name), Some(volts), "{name}");
        }
        assert_eq!(made_for("TPD4E05U06DQA"), None);
    }

    /// The example of Texas Instruments for choosing a protection (SLAA530): 8 kV, a diode that holds 9.5 V
    /// against 1 Ω, 2.2 nF beside it, 16 Ω in the line, and a pin of 2.6 V and 1.15 Ω that bears 1.47 A for
    /// 100 ns. They come to 26.5 V at the diode, and find that the pin bears it.
    #[test]
    fn agrees_with_the_example_of_texas_instruments() {
        let pin = (2.6, 1.15);
        let bears = Bears::Current { up: pin, to: "0".to_owned(), supply: 0.0, down: pin, amps: 1.47, is_told: true };
        let gets = |ohms: f64| {
            let pieces = [
                joined(Piece::Clamp { up: (9.5, 1.0), down: (9.5, 1.0) }, "t", "0"),
                joined(Piece::Capacitor(2.2e-9, crate::capacitor::Make::Steady, 0.05, 5e-10), "t", "0"),
                joined(Piece::Resistor(ohms), "t", "c"),
                joined(Piece::Clamp { up: pin, down: pin }, "c", "0"),
            ];
            let mut text = "* SEED\n".to_owned();
            write(&pieces, &mut text);
            gun::write("t", 8000.0, &mut text);
            let run = solve(&text, 300e-9, &["t", "c", "0"], &[]).unwrap();
            let top = run.volts[0].iter().copied().fold(0.0, f64::max);
            (top, bears.gets(&run, &run.volts[1], &run.volts[2]))
        };
        let (top, own) = gets(16.0);
        println!("{top:.1} V at the diode, {own:?}");
        assert!((top / 26.5 - 1.0).abs() < 0.15, "{top}");
        assert!(own.share < 1.0, "{own:?}");
        assert!(gets(1.0).1.share > 1.0);
    }

    /// Two chips that were measured without any protection: a gun at their pin destroyed them at 5.5 kV and at
    /// 2.5 kV. What they bear for 100 ns was measured apart from that. See the top of this file.
    #[test]
    fn chips_fail_where_they_were_measured_to() {
        for (name, volts, amps, measured) in [("XC866", 32.0, 9.0, 5.5), ("TJA1041", 52.0, 4.0, 2.5)] {
            // About as steep as such pins are.
            let up = (volts - 1.0 * amps, 1.0);
            let bears = Bears::Current { up, to: "0".to_owned(), supply: 0.0, down: up, amps, is_told: true };
            let share = |kilovolts: f64| {
                let mut text = format!("* pin\nB1 t 0 I={:e}*(v(t)-{a:e}+sqrt((v(t)-{a:e})*(v(t)-{a:e})+0.0025))\nR1 t 0 1e6\n", 0.5 / up.1, a = up.0);
                gun::write("t", kilovolts * 1e3, &mut text);
                let run = solve(&text, 300e-9, &["t", "0"], &[]).unwrap();
                bears.gets(&run, &run.volts[0], &run.volts[1]).share
            };
            let (mut low, mut high) = (0.5, 20.0);
            for _ in 0..12 {
                let middle = f64::sqrt(low * high);
                if share(middle) < 1.0 { low = middle } else { high = middle }
            }
            println!("{name}: {low:.2} kV, measured {measured} kV");
            assert!((low / measured - 1.0).abs() < 0.25, "{name}: {low}");
        }
    }
}

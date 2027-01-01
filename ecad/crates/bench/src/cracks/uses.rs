//! What a board has to bear, by where it is used. Nobody has to know a number, but each can be told instead.

use super::shake::Shake;

/// How warm and cold come in turn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Warmth {
    /// How many degrees the air around the board goes up and down. What a part makes by itself comes on top.
    pub air: f64,
    /// At least so many degrees in all, also for a part that makes no warmth.
    pub whole: f64,
    /// The cold end, in °C.
    pub cold: f64,
    pub a_year: f64,
    /// Minutes that it stays warm.
    pub stays: f64,
}

/// Where a board is used.
#[derive(Clone, PartialEq, Debug)]
pub struct Use {
    /// For the command.
    pub key: &'static str,
    pub says: &'static str,
    pub warmth: Warmth,
    /// How it is shaken, and for how many hours a year.
    pub shake: Option<(Shake, f64)>,
    /// How many metres it falls, if it does.
    pub fall: Option<f64>,
    /// Where the numbers come from.
    pub from: &'static str,
}

/// From (m/s²)² to g².
const fn g2(v: f64) -> f64 {
    v / (super::plate::G * super::plate::G)
}

const JESD47: &str = "warm and cold: JESD47G, as told by DfR Solutions, Temperature Cycling and Fatigue in Electronics";

impl Use {
    /// All that can be picked, the calmest first.
    pub fn all() -> Vec<Use> {
        let warmth = |air, whole, cold, a_year, stays| Warmth { air, whole, cold, a_year, stays };
        // ISO 16750-3:2012, test IV: 8 hours are the life of a car, for which 15 years are taken.
        let body = || (Shake::Random(vec![(10.0, g2(30.0)), (400.0, g2(0.2)), (1000.0, g2(0.2))]), 8.0 / 15.0);
        // Test I, 22 hours.
        let engine = Shake::Random(vec![(10.0, g2(10.0)), (100.0, g2(10.0)), (300.0, g2(0.51)), (500.0, g2(20.0)), (2000.0, g2(20.0))]);
        let truck = Shake::Random(vec![(10.0, 0.015), (40.0, 0.015), (500.0, 0.00015)]);
        // 0.3 m²/s³ from 10 to 200 Hz and 0.1 above.
        let machine = Shake::Random(vec![(10.0, g2(0.3)), (200.0, g2(0.3)), (201.0, g2(0.1)), (500.0, g2(0.1))]);
        vec![
            Use {
                key: "desk",
                says: "at home on a desk",
                warmth: warmth(10.0, 40.0, 20.0, 400.0, 120.0),
                shake: None,
                fall: Some(0.75),
                from: JESD47,
            },
            Use {
                key: "pocket",
                says: "in a pocket",
                warmth: warmth(15.0, 15.0, 15.0, 375.0, 120.0),
                shake: None,
                fall: Some(1.1),
                from: "warm and cold as for a phone in JESD47G; a fall of 1.1 m is condition B of JESD22-B111, 1500 g for 0.5 ms",
            },
            Use {
                key: "outside",
                says: "outside in a box",
                warmth: warmth(25.0, 25.0, 0.0, 367.0, 480.0),
                shake: None,
                fall: None,
                from: JESD47,
            },
            Use {
                key: "machine",
                says: "on a machine",
                warmth: warmth(15.0, 30.0, 20.0, 300.0, 480.0),
                shake: Some((machine, 4000.0)),
                fall: None,
                from: "warm and cold: JESD47G; shaking: class 3M5 as in the manual of the drive MOVI-ONE, for 4000 hours a year",
            },
            Use {
                key: "truck",
                says: "in a truck or van",
                warmth: warmth(45.0, 45.0, 10.0, 730.0, 120.0),
                shake: Some((truck, 30.0)),
                fall: None,
                from: "shaking: MIL-STD-810, lorry on a US highway, an hour for 1600 km, 48,000 km a year; warmth as in a car",
            },
            Use {
                key: "car",
                says: "in a car, with the people",
                warmth: warmth(45.0, 45.0, 10.0, 730.0, 120.0),
                shake: Some(body()),
                fall: None,
                from: "shaking: ISO 16750-3, test IV; two cold starts a day for 15 years: Bosch, IEEE 802.3 RTPGE, July 2012",
            },
            Use {
                key: "bonnet",
                says: "in a car, under the bonnet",
                warmth: warmth(80.0, 80.0, 10.0, 730.0, 120.0),
                shake: Some(body()),
                fall: None,
                from: "shaking: ISO 16750-3, test IV; warmth: Bosch, IEEE 802.3 RTPGE, July 2012, control units close to the engine",
            },
            Use {
                key: "engine",
                says: "on the engine of a car",
                warmth: warmth(95.0, 95.0, 10.0, 730.0, 120.0),
                shake: Some((engine, 22.0 / 15.0)),
                fall: None,
                from: "shaking: ISO 16750-3, test I, without its part for single strokes of the engine; warmth: Bosch, as above, up to 105 °C",
            },
        ]
    }

    /// By its word, or by a part of what it says.
    pub fn named(text: &str) -> Option<Use> {
        let text = text.trim().to_lowercase();
        let all = Use::all();
        let exact = all.iter().find(|u| u.key == text || u.says == text);
        let mut near = all.iter().filter(|u| text.len() > 2 && u.says.contains(&text));
        exact.or_else(|| near.next().filter(|_| near.next().is_none())).cloned()
    }

    /// In one line.
    pub fn sums_up(&self) -> String {
        let w = self.warmth;
        let mut out = match w.a_year > 0.0 {
            true => format!("{} times a year {:.0} °C colder and warmer", w.a_year.round(), w.whole.max(w.air)),
            false => "always as warm".to_owned(),
        };
        if let Some((shake, hours)) = &self.shake {
            let hours = if *hours >= 10.0 { format!("{hours:.0}") } else { format!("{hours:.1}") };
            out += &match shake {
                Shake::Sine { hertz, g } => format!(", shaken with {g} g at {hertz} Hz for {hours} hours a year"),
                Shake::Random(points) => format!(", shaken with {:.1} g for {hours} hours a year", super::shake::strength(points)),
            };
        }
        if let Some(metres) = self.fall {
            out += &format!(", falls from {metres} m");
        }
        out
    }
}

/// The numbers of a use that a person tells, in words of the command.
impl Use {
    /// Where nothing happens, to be filled.
    pub fn nothing() -> Use {
        let warmth = Warmth { air: 0.0, whole: 0.0, cold: 20.0, a_year: 0.0, stays: 120.0 };
        Use { key: "own", says: "with these numbers", warmth, shake: None, fall: None, from: "what was told" }
    }

    /// `60=2/day` or `60 °C, 2 a day`: 60 °C colder and warmer, two times a day.
    pub fn warm(&mut self, text: &str) -> Result<(), String> {
        let wrong = || format!("`{text}` should look like 60=2/day: how many °C colder and warmer it gets, and how often");
        let end = text.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ' '))).ok_or_else(wrong)?;
        let (degrees, often) = text.split_at(end);
        // 1e3 is not 1.
        if often.starts_with(['e', 'E']) {
            return Err(wrong());
        }
        let often = often.trim_start_matches(|c: char| !c.is_ascii_digit());
        let degrees = number(degrees).filter(|d| (0.1..=200.0).contains(d)).ok_or_else(wrong)?;
        let a_year = crate::often(often).ok_or_else(wrong)?.a_day(24.0) * 365.25;
        // Half of what is left of a turn it stays warm, a minute at least.
        let stays = (365.25 * 1440.0 / a_year / 4.0).clamp(1.0, 480.0);
        self.warmth = Warmth { air: degrees, whole: degrees, a_year, stays, ..self.warmth };
        Ok(())
    }

    /// `3@120=20` or `3 g, 120 Hz, 20 hours`: for so many hours a year. Or `10:0.015,40:0.015,500:0.00015=30`: g²/Hz at each Hz.
    pub fn shaken(&mut self, text: &str) -> Result<(), String> {
        let wrong = || format!("`{text}` should look like 3@120=20 (3 g at 120 Hz, 20 hours a year) or 10:0.015,40:0.015,500:0.00015=30 (g²/Hz at each Hz)");
        let own: Vec<f64> = text.split(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-'))).filter(|w| !w.is_empty()).filter_map(number).collect();
        if let ([g, hertz, hours], false) = (&own[..], text.contains(':')) {
            if !(*g > 0.0 && *hertz > 0.0 && (0.0..=8766.0).contains(hours)) {
                return Err(wrong());
            }
            self.shake = (*hours > 0.0).then_some((Shake::Sine { hertz: *hertz, g: *g }, *hours));
            return Ok(());
        }
        let (how, hours) = text.split_once('=').ok_or_else(wrong)?;
        let hours = number(hours).filter(|h| (0.0..=8766.0).contains(h)).ok_or_else(wrong)?;
        let pair = |text: &str, between: char| {
            let (a, b) = text.split_once(between)?;
            Some((number(a)?, number(b)?)).filter(|p| p.0 > 0.0 && p.1 > 0.0)
        };
        let all: Option<Vec<(f64, f64)>> = how.split(',').map(|p| pair(p, ':')).collect();
        let shake = Shake::Random(all.filter(|a| a.len() >= 2 && a.windows(2).all(|w| w[0].0 < w[1].0)).ok_or_else(wrong)?);
        self.shake = (hours > 0.0).then_some((shake, hours));
        Ok(())
    }

    /// From so many metres, 0 for never.
    pub fn falls(&mut self, text: &str) -> Result<(), String> {
        let metres = number(text.trim().trim_end_matches('m')).filter(|m| *m == 0.0 || (0.01..=20.0).contains(m));
        let metres = metres.ok_or_else(|| format!("`{text}` should be the metres that it falls, such as 1.5"))?;
        self.fall = (metres > 0.0).then_some(metres);
        Ok(())
    }
}

fn number(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|n| n.is_finite())
}

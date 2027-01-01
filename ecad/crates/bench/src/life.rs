//! How long parts last that age by themselves. So far these are capacitors with something wet or a
//! plastic inside: they dry out, the faster the warmer they are.
//!
//! The rule is that of a maker, for its own capacitors and used for those of all others: Nippon
//! Chemi-Con, "Lifetime Estimation", CAT. No. E1001A
//! (<https://www.chemi-con.co.jp/products/relatedfiles/capacitor/catalog/al-technote-e.pdf>). A
//! capacitor lasts twice as long for each 10 °C that it is colder than what its hours are told for. What
//! ripple warms it by itself counts double in one with a wet inside, as only its core gets that warm. The
//! same maker has notes for those with a plastic (`al-lifetimecp-e.pdf`) and with both
//! (`al-lifetimehybrid-e.pdf`). It asks to take 40 °C for all that is colder, and tells no more than 15
//! years, as then the rubber of the seal is old.
//!
//! How much ripple warms a can is from Nichicon, "Application Guidelines for Aluminum Electrolytic
//! Capacitors", CAT. 8101C, table 2-4.
//!
//! The hours have to come from the drawing or from a table by order number. Without them there is
//! no number at all.

use ecad_say::{Said, code, say};
use crate::capacitor::{Make, make};
use crate::made::By;
use crate::note::{During, Note, degrees};
use crate::view::View;
use crate::{Bench, Runs, State};
use ecad_roles::Kind;

/// The rule holds from here on, in °C. What is colder is taken as this.
const COLDEST: f64 = 40.0;
/// The longest that the rule tells, in hours: 15 years.
pub const LONGEST: f64 = 15.0 * YEAR;
/// Hours in a year.
const YEAR: f64 = 8766.0;
/// Whoever leaves a board on all the time should know of a part that lasts less than this, in hours.
const SHORT: f64 = 3.0 * YEAR;

/// How a part ages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aging {
    /// An aluminium capacitor with a wet inside, the usual kind.
    Wet,
    /// With a plastic that conducts.
    Polymer,
    /// With both.
    Hybrid,
}

/// How long the maker lets a part last at least, at the highest temperature that it is made for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Endures {
    pub hours: f64,
    pub celsius: f64,
    pub by: By,
}

/// How long a part lasts if the board stays in one state all the time.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lasts {
    /// Of the board where it stands.
    pub celsius: f64,
    /// How much warmer ripple makes its inside, in degrees.
    pub warmer: f64,
    /// None if nothing tells its hours, or if it gets warmer than it is made for.
    pub hours: Option<f64>,
}

/// A part that ages.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Life {
    pub part: u32,
    pub aging: Aging,
    pub endures: Option<Endures>,
    pub normal: Lasts,
    /// With all chips at their most, all the time.
    pub most: Lasts,
}

impl Life {
    /// Whether it gets warmer than it is made for while the board does that.
    pub fn is_over(&self, lasts: &Lasts) -> bool {
        self.endures.is_some_and(|e| lasts.celsius + lasts.warmer > e.celsius)
    }
}

/// How many hours a part lasts at a temperature around it, with an inside that is `warmer` by itself.
pub fn hours(aging: Aging, told: (f64, f64), celsius: f64, warmer: f64, diameter: f64) -> f64 {
    let (hours, made_for) = told;
    let colder = made_for - celsius.max(COLDEST);
    let (base, own): (f64, f64) = match aging {
        Aging::Wet => (2.0, 5.0),
        Aging::Polymer => (2.0, 10.0),
        // Small cans gain less from being cold.
        Aging::Hybrid if diameter <= 6.5 => (1.7, 10.0),
        Aging::Hybrid => (2.0, 10.0),
    };
    (hours * base.powf(colder / 10.0) * base.powf(-warmer / own)).min(LONGEST)
}

/// A time in words that a person can picture: `9 months`, `4.2 years`.
pub fn years(hours: f64) -> Said {
    let years = hours / YEAR;
    match years {
        _ if hours >= LONGEST => say!("15 years"),
        y if y >= 9.95 => say!("{y:.0} years"),
        y if y >= 1.95 => say!("{y:.1} years"),
        y if y >= 0.25 => say!("{:.0} months", 12.0 * y),
        _ => say!("{:.0} days", hours / 24.0),
    }
}

/// The diameter and the height of a can, in millimetres, from the name of its footprint, such as
/// `CP_Radial_D10.0mm_P5.00mm` or `CP_Elec_8x10.5`. What isn't told is as is common.
fn can(name: &str) -> (f64, f64) {
    let number = |text: &str| {
        let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
        text[..end].trim_end_matches('.').parse::<f64>().ok().filter(|v| (2.0..=100.0).contains(v))
    };
    let after = |mark: &str| name.match_indices(mark).find_map(|(i, _)| number(&name[i + mark.len()..]));
    if let Some(across) = after("_D").or_else(|| after("-D")) {
        return (across, after("_L").or_else(|| after("_H")).unwrap_or(1.5 * across));
    }
    let word = name.split('_').find_map(|w| {
        let (a, b) = w.split_once(['x', 'X'])?;
        Some((number(a)?, number(b)?))
    });
    word.unwrap_or((6.3, 7.7))
}

/// Nichicon's table 2-4: for cans of a diameter in millimetres the heat that they give away, in milliwatts
/// for each degree and square centimetre, and how much of the warmth of the core arrives at the case.
const CANS: [(f64, f64, f64); 13] = [
    (5.0, 2.18, 1.0),
    (6.3, 2.16, 1.0),
    (8.0, 2.13, 0.94),
    (10.0, 2.10, 0.90),
    (12.5, 2.05, 0.85),
    (16.0, 2.00, 0.80),
    (18.0, 1.96, 0.77),
    (20.0, 1.93, 0.75),
    (22.0, 1.88, 0.74),
    (25.0, 1.84, 0.71),
    (30.0, 1.75, 0.67),
    (35.0, 1.66, 0.64),
    (40.0, 1.58, 0.62),
];

/// How much warmer than what is around it the core of a can gets by some watts, in degrees.
fn warmer(watts: f64, (diameter, height): (f64, f64)) -> f64 {
    let row = CANS.iter().find(|c| diameter <= c.0 + 0.05).unwrap_or(&CANS[CANS.len() - 1]);
    // The sides and the top, in square centimetres.
    let area = std::f64::consts::PI / 4.0 * diameter * (diameter + 4.0 * height) / 100.0;
    watts / (row.1 * 1e-3 * area) / row.2
}

/// The hours in a text such as `2000 Hrs @ 105°C`, `5,000h` or `105C 2000h`, with the highest temperature
/// in it.
fn read(text: &str) -> (Option<f64>, Option<f64>) {
    let text = text.to_uppercase().replace("DEG", "°").replace("° C", "°C").replace('℃', "°C");
    let bytes = text.as_bytes();
    let (mut hours, mut celsius) = (None, None);
    let mut i = 0;
    while i < bytes.len() {
        let is_start = bytes[i].is_ascii_digit()
            && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'.'));
        if !is_start {
            i += 1;
            continue;
        }
        let end = i + bytes[i..].iter().take_while(|b| b.is_ascii_digit() || matches!(b, b'.' | b',')).count();
        // `5,000` is one number, `10V,` is none.
        let own = text[i..end].trim_end_matches([',', '.']);
        let is_grouped = own.split(',').skip(1).all(|g| g.len() == 3);
        let number = own.replace(',', "").parse::<f64>().ok().filter(|_| is_grouped);
        i = end;
        let Some(number) = number else { continue };
        let rest = text[end..].trim_start_matches([' ', '-']);
        let word: String = rest.chars().take_while(|c| c.is_alphabetic() || *c == '°').collect();
        match word.as_str() {
            "H" | "HR" | "HRS" | "HOUR" | "HOURS" => hours = hours.or(Some(number)),
            "KH" | "KHRS" => hours = hours.or(Some(1000.0 * number)),
            "°C" | "C" | "°" => celsius = Some(number.max(celsius.unwrap_or(number))),
            _ => {}
        }
    }
    (
        hours.filter(|h| (500.0..=100_000.0).contains(h)),
        celsius.filter(|c| (60.0..=200.0).contains(c)),
    )
}

/// The shortest endurance in a series of Panasonic, by the letters of its order numbers, from the overview of
/// its capacitors with leads (<https://industrial.panasonic.com/kr/products/pt/aluminum-cap-lead/lineup>).
/// Large cans of the same series last longer. Series whose hours changed over the years are left out.
const SERIES: [(&str, &str, f64, f64); 5] = [
    ("EEUFR", "", 5000.0, 105.0),
    ("EEUEE", "", 8000.0, 105.0),
    ("EEUEB", "", 5000.0, 105.0),
    ("ECA", "HG", 1000.0, 105.0),
    ("ECA", "M", 2000.0, 85.0),
];

fn by_number(names: &str) -> Option<(f64, f64)> {
    let words = names.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ',' | '/'));
    words.map(|w| w.replace('-', "")).find_map(|word| {
        let own = SERIES.iter().find(|(first, series, ..)| {
            let Some(rest) = word.strip_prefix(first) else { return false };
            // The voltage as a digit and a letter, then the series, then the value: `1VHG102`.
            let is_volts = |r: &str| {
                let b = r.as_bytes();
                b.len() > 2 && b[0].is_ascii_digit() && b[1].is_ascii_alphabetic()
            };
            if series.is_empty() {
                return is_volts(rest);
            }
            is_volts(rest)
                && rest.get(2..).and_then(|r| r.strip_prefix(series)).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
        })?;
        Some((own.2, own.3))
    })
}

/// How long the maker lets a capacitor last, if the board or its order number tells.
fn endures(view: &View, part: u32) -> Option<Endures> {
    let f = view.footprint(part);
    let fields = |fits: &dyn Fn(&str) -> bool| -> Vec<(Option<f64>, Option<f64>)> {
        let own = f.texts.iter().filter(|t| t.field.as_deref().is_some_and(|n| fits(&n.to_lowercase())));
        own.map(|t| read(&t.text)).collect()
    };
    let named = |name: &str| ["life", "endurance", code("load life")].iter().any(|w| name.starts_with(w) && !name.starts_with("lifecycle") && !name.starts_with("life cycle"));
    let about = |name: &str| name == "value" || name.ends_with("description");
    let warm = |name: &str| name.contains("temp") && !name.contains("coeff");
    let told = fields(&named).into_iter().chain(fields(&about));
    let warmest = || {
        let all = fields(&warm).into_iter().chain(fields(&about)).filter_map(|t| t.1);
        all.max_by(f64::total_cmp)
    };
    let drawn = told.filter(|t| t.0.is_some()).find_map(|(hours, celsius)| {
        Some(Endures { hours: hours?, celsius: celsius.or_else(warmest)?, by: By::Drawing })
    });
    drawn.or_else(|| {
        let (hours, celsius) = by_number(&view.names(part))?;
        Some(Endures { hours, celsius, by: By::Library })
    })
}

impl Bench<'_> {
    /// How a part ages by itself, if it does.
    fn aging(&self, part: u32) -> Option<Aging> {
        let view = self.view();
        if view.part_kind(part) != Kind::Capacitor || view.is_absent(part) {
            return None;
        }
        let about = view.about(part);
        let is = |words: &[&str]| words.iter().any(|w| about.contains(w));
        // Those with tantalum don't dry out.
        if is(&["TANTAL", "POSCAP", "NIOBIUM"]) {
            return None;
        }
        // Its value only matters for ceramic ones.
        match make(&view, part, 1e-6) {
            Make::Aluminium | Make::Polymer if is(&["HYBRID"]) => Some(Aging::Hybrid),
            Make::Aluminium => Some(Aging::Wet),
            Make::Polymer => Some(Aging::Polymer),
            _ => None,
        }
    }

    /// How a capacitor that dries out ages, if it is one, and how long it lasts if that is known, with so many degrees around it.
    pub fn ages_at(&self, part: u32, celsius: f64) -> Option<(Aging, Option<f64>)> {
        let aging = self.aging(part)?;
        let view = self.view();
        let lib = &view.footprint(part).lib_id;
        let can = can(lib.rsplit(':').next().unwrap_or(""));
        let told = endures(&view, part).filter(|e| celsius <= e.celsius);
        Some((aging, told.map(|e| hours(aging, (e.hours, e.celsius), celsius, 0.0, can.0))))
    }

    /// How long the parts last that age by themselves, the shortest first and those of which nothing is known
    /// at the end.
    pub fn lives(&self, runs: &Runs) -> Vec<Life> {
        let view = self.view();
        let held: Vec<_> = runs.noise.supplies.iter().flat_map(|s| &s.capacitors).collect();
        let parts = 0..self.parts.len() as u32;
        let mut out: Vec<Life> = parts
            .filter_map(|part| {
                let aging = self.aging(part)?;
                let lib = &view.footprint(part).lib_id;
                let can = can(lib.rsplit(':').next().unwrap_or(""));
                // Ripple is known while all take their most. In normal use it is hardly ever more.
                let watts = held.iter().filter(|h| h.part == part).map(|h| h.ripple * h.ripple * h.ohms);
                let warmer = warmer(watts.fold(0.0, f64::max), can);
                let endures = endures(&view, part);
                let lasts = |state: &State| {
                    let celsius = state.celsius[part as usize];
                    let is_known = |e: &Endures| celsius + warmer <= e.celsius;
                    let own = endures.filter(is_known);
                    let hours = own.map(|e| hours(aging, (e.hours, e.celsius), celsius, warmer, can.0));
                    Lasts { celsius, warmer, hours }
                };
                let (normal, most) = (lasts(&runs.normal), lasts(runs.hardest(part)));
                Some(Life { part, aging, endures, normal, most })
            })
            .collect();
        // What gets too warm comes first.
        let order = |l: &Life| match l.endures {
            None => f64::MAX,
            Some(_) => l.normal.hours.map_or(-1.0, |h| h + l.most.hours.unwrap_or(0.0) * 1e-6),
        };
        out.sort_by(|a, b| order(a).total_cmp(&order(b)));
        out
    }

    /// Parts that are worn out soon.
    pub fn life_notes(&self, lives: &[Life]) -> Vec<Note> {
        let view = self.view();
        let note = |l: &Life| {
            let e = l.endures?;
            let name = view.name(l.part);
            let note = |is_bad: bool, text: Said| {
                Some(Note { part: Some(l.part), net: None, during: None::<During>, is_bad, text })
            };
            let inside = |s: &Lasts| degrees(s.celsius + s.warmer);
            let made_for = format!("{} °C", e.celsius);
            if l.is_over(&l.normal) {
                return note(true, say!("{name} gets {} warm in normal use, and is made for {made_for}. It dries out soon.", inside(&l.normal)));
            }
            if l.is_over(&l.most) {
                return note(false, say!("{name} gets {} warm when all chips take their most, and is made for {made_for}. It dries out soon if that goes on.", inside(&l.most)));
            }
            let hours = l.normal.hours.filter(|h| *h < SHORT)?;
            note(false, say!(
                "{name} is worn out after about {} without pause: it gets {} warm, and is made for {} hours at {made_for}. A cooler place or one made for more hours helps.",
                years(hours), inside(&l.normal), e.hours
            ))
        };
        lives.iter().filter_map(note).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, part: f64) {
        assert!((a - b).abs() <= part * b.abs(), "{a} is not near {b}");
    }

    #[test]
    fn lasts_twice_as_long_for_ten_degrees() {
        let of = |celsius: f64, warmer: f64| hours(Aging::Wet, (2000.0, 105.0), celsius, warmer, 10.0);
        // The example of another maker: 2,000 hours at 105 °C are 32,000 at 65 °C (Würth).
        near(of(65.0, 0.0), 32_000.0, 1e-9);
        near(of(105.0, 0.0), 2000.0, 1e-9);
        // Five degrees by its own ripple are as bad as ten around it.
        near(of(65.0, 5.0), of(75.0, 0.0), 1e-9);
        // Nothing lasts for ever, and nothing gains from being colder than 40 °C.
        assert_eq!(of(20.0, 0.0), LONGEST);
        let short = |celsius: f64| hours(Aging::Wet, (1000.0, 85.0), celsius, 0.0, 10.0);
        near(short(20.0), 1000.0 * 2_f64.powf(4.5), 1e-9);
        let of = |across: f64| hours(Aging::Hybrid, (4000.0, 125.0), 115.0, 0.0, across);
        assert_eq!((of(6.3), of(10.0)), (6800.0, 8000.0));
    }

    #[test]
    fn reads_what_is_written() {
        assert_eq!(read("2000 Hrs @ 105°C"), (Some(2000.0), Some(105.0)));
        assert_eq!(read("5,000h"), (Some(5000.0), None));
        assert_eq!(read("1000uF 35V 105C 2000h radial"), (Some(2000.0), Some(105.0)));
        assert_eq!(read("-40°C ~ 125°C"), (None, Some(125.0)));
        assert_eq!(read("10 kh at 105 ℃"), (Some(10_000.0), Some(105.0)));
        assert_eq!(read("100uF, 25V, 20%, 6.3x7.7mm"), (None, None));
        assert_eq!(read("Aluminum Electrolytic Capacitors - SMD 4000 hours, +105 degC"), (Some(4000.0), Some(105.0)));
        assert_eq!(read("CP1H 12H"), (None, None));
    }

    #[test]
    fn knows_some_series() {
        assert_eq!(by_number("1000U EEU-FR1V102 CP_RADIAL"), Some((5000.0, 105.0)));
        assert_eq!(by_number("ECA-1VHG102"), Some((1000.0, 105.0)));
        assert_eq!(by_number("ECA1VM102"), Some((2000.0, 85.0)));
        assert_eq!(by_number("EEUFC1V102"), None);
        assert_eq!(by_number("ECAP"), None);
    }

    #[test]
    fn finds_the_size_of_a_can() {
        assert_eq!(can("CP_Radial_D10.0mm_P5.00mm"), (10.0, 15.0));
        assert_eq!(can("CP_Elec_8x10.5"), (8.0, 10.5));
        assert_eq!(can("CP_Radial_D12.5mm_L20.0mm_P5.00mm"), (12.5, 20.0));
        assert_eq!(can("Something"), (6.3, 7.7));
    }

    #[test]
    fn ripple_warms_a_can() {
        // 10 mm across and 20 mm high: 7.07 cm², which give away 14.8 mW for each degree.
        near(warmer(0.0148, (10.0, 20.0)), 1.0 / 0.9, 0.01);
    }

    #[test]
    fn tells_times_in_words() {
        assert_eq!(years(700.0), "29 days");
        assert_eq!(years(8766.0), "12 months");
        assert_eq!(years(4.24 * YEAR), "4.2 years");
        assert_eq!(years(LONGEST), "15 years");
    }
}

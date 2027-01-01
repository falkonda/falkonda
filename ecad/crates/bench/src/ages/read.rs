//! Reads what a data sheet promises, as people write it into a field and as it stands in `ages.txt`.

use ecad_say::{Said, say};
use std::sync::LazyLock;

/// What a part lasts under some load.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(crate) struct Point {
    pub hours: Option<f64>,
    pub times: Option<f64>,
    pub celsius: Option<f64>,
    pub amps: Option<f64>,
    pub volts: Option<f64>,
    /// Its volts are of direct current.
    pub is_direct: bool,
    /// Without any current through the contacts.
    pub is_mechanical: bool,
}

/// All that a text tells.
#[derive(Clone, PartialEq, Default, Debug)]
pub(crate) struct Figures {
    pub points: Vec<Point>,
    /// How long a memory remembers, in years.
    pub remembers: Option<f64>,
    /// In ampere hours.
    pub capacity: Option<f64>,
}

impl Figures {
    /// Hours, or how often, each with something else that is told beside it.
    fn with(&self, amount: impl Fn(&Point) -> Option<f64>, beside: impl Fn(&Point) -> Option<f64>) -> Vec<(f64, f64)> {
        self.points.iter().filter(|p| !p.is_mechanical).filter_map(|p| Some((amount(p)?, beside(p)?))).collect()
    }

    pub fn hours_by_celsius(&self) -> Vec<(f64, f64)> {
        self.with(|p| p.hours, |p| p.celsius)
    }

    pub fn hours_by_volts(&self) -> Vec<(f64, f64)> {
        self.with(|p| p.hours, |p| p.volts)
    }

    pub fn times_by_amps(&self) -> Vec<(f64, f64)> {
        self.with(|p| p.times, |p| p.amps)
    }

    /// The same for contacts that switch some volts of direct current. Above `calm` volts it counts only if it is told
    /// for as many.
    pub fn times_by_amps_at(&self, volts: f64, calm: f64) -> Vec<(f64, f64)> {
        let high = |p: &Point| p.is_direct && p.volts.is_some_and(|v| v > calm);
        if volts > calm {
            return self.with(|p| p.times.filter(|_| high(p) && p.volts.is_some_and(|v| v >= 0.99 * volts)), |p| p.amps);
        }
        let usual = self.with(|p| p.times.filter(|_| !high(p)), |p| p.amps);
        if usual.is_empty() { self.times_by_amps() } else { usual }
    }

    pub fn hours(&self) -> Option<f64> {
        self.points.iter().find_map(|p| p.hours)
    }

    pub fn times(&self) -> Option<f64> {
        self.points.iter().filter(|p| !p.is_mechanical).find_map(|p| p.times)
    }

    pub fn mechanical(&self) -> Option<f64> {
        self.points.iter().filter(|p| p.is_mechanical).find_map(|p| p.times)
    }

    fn is_empty(&self) -> bool {
        self.points.is_empty() && self.remembers.is_none() && self.capacity.is_none()
    }
}

/// The numbers of a text, each with the word behind it, in capitals.
fn numbers(text: &str) -> Vec<(f64, String)> {
    let text = text.to_uppercase().replace("DEG", "°").replace("° C", "°C").replace('℃', "°C").replace('@', " AT ");
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < chars.len() {
        let is_start = chars[i].is_ascii_digit() && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '.'));
        if !is_start {
            i += 1;
            continue;
        }
        let from = i;
        while i < chars.len()
            && (chars[i].is_ascii_digit()
                || chars[i] == '.'
                // `100,000` is one number.
                || chars[i] == ',' && chars[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count() == 3)
        {
            i += 1;
        }
        let own: String = chars[from..i].iter().filter(|c| **c != ',').collect();
        let Ok(mut number) = own.trim_end_matches('.').parse::<f64>() else { continue };
        // `100k` and `1M`, but not `100 kh`.
        let next = |k: usize| chars.get(i + k).copied().unwrap_or(' ');
        if matches!(next(0), 'K' | 'M') && !next(1).is_alphabetic() {
            number *= if next(0) == 'K' { 1e3 } else { 1e6 };
            i += 1;
        }
        while matches!(next_at(&chars, i), ' ' | '-' | '/') {
            i += 1;
        }
        let word: String = chars[i..].iter().take_while(|c| c.is_alphabetic() || **c == '°').collect();
        i += word.chars().count();
        // `110 V DC` is `110 VDC`.
        let is_direct = word == "V" && chars[i..].iter().skip_while(|c| **c == ' ').take(2).eq(['D', 'C'].iter());
        let word = if is_direct { "VDC".to_owned() } else { word };
        out.push((number, word));
    }
    out
}

fn next_at(chars: &[char], i: usize) -> char {
    chars.get(i).copied().unwrap_or('\n')
}

/// What stands in a text such as `57500 h at 40 °C, 27500 h at 70 °C`, `100000 at 10 A` or `500 charges`. None if
/// there is nothing in it that could be read.
pub(crate) fn figures(text: &str) -> Option<Figures> {
    let mut out = Figures::default();
    // What stands before the first amount belongs to it: `105 °C 2000 h`.
    let mut before = Point::default();
    for (number, word) in numbers(text) {
        let mut add = |hours: Option<f64>, times: Option<f64>, is_mechanical: bool| {
            out.points.push(Point { hours, times, is_mechanical, ..std::mem::take(&mut before) });
        };
        match word.as_str() {
            "H" | "HR" | "HRS" | "HOUR" | "HOURS" => add(Some(number), None, false),
            "KH" | "KHRS" => add(Some(1e3 * number), None, false),
            "MECHANICAL" => add(None, Some(number), true),
            "" | "AT" | "TIMES" | "TIME" | "X" | "CYCLE" | "CYCLES" | "OPS" | "OPERATIONS" | "CHARGES" | "MATINGS"
            | "INSERTIONS" | "WRITES" | "ERASES" | "TURNS" | "PRESSES" | "SWITCHINGS" => add(None, Some(number), false),
            "Y" | "YEAR" | "YEARS" => out.remembers = Some(number),
            "MAH" => out.capacity = Some(1e-3 * number),
            "AH" => out.capacity = Some(number),
            "°C" | "C" | "°" => out.points.last_mut().unwrap_or(&mut before).celsius = Some(number),
            "A" => out.points.last_mut().unwrap_or(&mut before).amps = Some(number),
            "MA" => out.points.last_mut().unwrap_or(&mut before).amps = Some(1e-3 * number),
            "V" | "VAC" | "VDC" => {
                let point = out.points.last_mut().unwrap_or(&mut before);
                (point.volts, point.is_direct) = (Some(number), word == "VDC");
            }
            _ => {}
        }
    }
    (!out.is_empty()).then_some(out)
}

/// How often something is used.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Often {
    /// However long the board is on.
    ADay(f64),
    /// While the board is on.
    AnHour(f64),
}

impl Often {
    /// How often a day that is, if the board is on for so many hours of it.
    pub fn a_day(self, hours: f64) -> f64 {
        match self {
            Often::ADay(times) => times,
            Often::AnHour(times) => times * hours,
        }
    }

    pub fn says(self) -> Said {
        match self {
            Often::ADay(times) => super::rate(times),
            Often::AnHour(times) if times >= 59.5 => say!("{} while it is on", super::times(times / 60.0, say!("a minute"))),
            Often::AnHour(times) => say!("{} while it is on", super::times(times, say!("an hour"))),
        }
    }
}

/// How often something is used: `20/day`, `3 per hour`, `once a week`, `2 a month`. By the hour or shorter, it means
/// while the board is on.
pub fn often(text: &str) -> Option<Often> {
    let text = text.trim().to_lowercase().replace("once", "1").replace("twice", "2").replace("daily", "/day");
    let end = text.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ','))).unwrap_or(text.len());
    let number = match &text[..end] {
        "" if text.starts_with('/') => 1.0,
        own => own.replace(',', "").parse::<f64>().ok()?,
    };
    let unit = text[end..].split(|c: char| !c.is_alphabetic()).rfind(|w| !w.is_empty()).unwrap_or("day");
    let days = match unit {
        "second" | "s" | "seconds" => return (number > 0.0).then_some(Often::AnHour(3600.0 * number)),
        "minute" | "min" | "minutes" => return (number > 0.0).then_some(Often::AnHour(60.0 * number)),
        "hour" | "h" | "hours" => return (number > 0.0).then_some(Often::AnHour(number)),
        "day" | "d" | "days" | "times" => 1.0,
        "week" | "weeks" => 7.0,
        "month" | "months" => 365.25 / 12.0,
        "year" | "years" => 365.25,
        _ => return None,
    };
    (number > 0.0).then_some(Often::ADay(number / days))
}

/// A row of `ages.txt`.
pub(crate) struct Row {
    names: Vec<&'static str>,
    pub kind: &'static str,
    /// Taken from one part of its kind for all.
    pub is_usual: bool,
    /// None if they aren't known.
    pub figures: Option<Figures>,
    pub source: &'static str,
}

static ROWS: LazyLock<Vec<Row>> = LazyLock::new(|| {
    let lines = include_str!("ages.txt").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty());
    let row = |line: &'static str| {
        let own: Vec<&str> = line.split('|').map(str::trim).collect();
        let [names, kind, told, source] = own[..] else { panic!("{line}") };
        let (kind, usual) = kind.split_once(' ').unwrap_or((kind, ""));
        Row {
            names: names.split_whitespace().collect(),
            kind,
            is_usual: usual == "usual",
            figures: (told != "-").then(|| figures(told).unwrap_or_else(|| panic!("{line}"))),
            source,
        }
    };
    lines.map(row).collect()
});

/// The row of a kind that fits names in capitals best.
pub(crate) fn row(names: &str, kind: &str) -> Option<&'static Row> {
    let own = ROWS.iter().filter(|r| r.kind == kind);
    let fits = own.filter_map(|r| {
        let fits = r.names.iter().filter(|n| crate::relay::find(names, n).is_some());
        Some((fits.map(|n| n.len()).max()?, r))
    });
    fits.max_by_key(|f| f.0).map(|f| f.1)
}

/// Whether one of these is a word in names in capitals. A number behind it doesn't matter.
pub(crate) fn has_word(names: &str, words: &[&str]) -> bool {
    let bare = |w: &str| w.trim_end_matches(|c: char| c.is_ascii_digit()).to_owned();
    names.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| words.contains(&w) || words.contains(&bare(w).as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_data_sheets_say() {
        let of = |text: &str| figures(text).unwrap_or_else(|| panic!("{text}"));
        assert_eq!(of("57500 h at 40 °C, 27,500 h at 70 °C").hours_by_celsius(), [(57_500.0, 40.0), (27_500.0, 70.0)]);
        assert_eq!(of("L10 60000 hrs @ 40°C").hours_by_celsius(), [(60_000.0, 40.0)]);
        assert_eq!(of("40 °C 50 kh").hours_by_celsius(), [(50_000.0, 40.0)]);
        let relay = of("100k at 10 A 250 V AC, 10,000,000 mechanical");
        assert_eq!((relay.times_by_amps(), relay.mechanical()), (vec![(100e3, 10.0)], Some(1e7)));
        assert_eq!(of("1500 h at 14 V").hours_by_volts(), [(1500.0, 14.0)]);
        assert_eq!((of("500 charges").times(), of("10000").times()), (Some(500.0), Some(10_000.0)));
        let memory = of("100000 times, 20 years");
        assert_eq!((memory.times(), memory.remembers), (Some(1e5), Some(20.0)));
        assert_eq!((of("LiPo 1200mAh 3.7V").capacity, of("2.6 Ah").capacity), (Some(1.2), Some(2.6)));
        let direct = of("100000 at 10 A 250 V AC, 50000 at 0.3 A 110 V DC, 80000 at 10 A 30VDC");
        assert_eq!(direct.times_by_amps_at(12.0, 30.0), [(100e3, 10.0), (80e3, 10.0)]);
        assert_eq!(direct.times_by_amps_at(48.0, 30.0), [(50e3, 0.3)]);
        assert_eq!(direct.times_by_amps_at(220.0, 30.0), []);
        assert_eq!((figures("long"), figures("100nF")), (None, None));
    }

    #[test]
    fn reads_how_often() {
        for (text, a_day) in [
            ("20/day", 20.0), ("20", 20.0), ("3 per hour", 72.0), ("once a week", 1.0 / 7.0), ("daily", 1.0),
            ("1,000 a day", 1000.0), ("2 times a day", 2.0), ("0.5/minute", 720.0),
        ] {
            assert!((often(text).unwrap_or_else(|| panic!("{text}")).a_day(24.0) / a_day - 1.0).abs() < 1e-9, "{text}");
        }
        // By the hour it happens only while the board is on.
        assert_eq!((often("3 per hour").unwrap().a_day(8.0), often("20/day").unwrap().a_day(8.0)), (24.0, 20.0));
        let says = |text| often(text).unwrap().says();
        assert_eq!(says("1/minute"), "once a minute while it is on");
        assert_eq!((says("4 an hour"), says("0.5/h")), ("4 times an hour while it is on".into(), "0.5 times an hour while it is on".into()));
        assert_eq!(says("500 a day"), "500 times a day");
        assert_eq!((often("often"), often("0/day"), often("3/moon")), (None, None, None));
    }

    #[test]
    fn finds_the_row_that_fits_best() {
        let of = |names: &str, kind: &str| row(names, kind).and_then(|r| r.figures.as_ref()?.times());
        assert_eq!(of("USB_C_RECEPTACLE_GCT_USB4105", "plug"), Some(20e3));
        assert_eq!(of("USB_C_RECEPTACLE", "plug"), Some(10e3));
        assert_eq!(of("USB_B_MICRO", "plug"), Some(10e3));
        assert_eq!(of("ESP32-C6-WROOM-1", "memory"), Some(1e5));
        assert!(row("STM32F103C8T6", "memory").is_some_and(|r| r.figures.is_none()));
        assert!(row("LM358", "memory").is_none());
        assert!(row("LIR2032", "cell").is_none());
        // All that is in the table can be read, and says where it stands.
        assert!(ROWS.iter().all(|r| r.figures.is_none() || r.source.len() > 5));
    }

    #[test]
    fn words_are_whole() {
        assert!(has_word("FAN_4PIN", &["FAN"]) && has_word("FAN2", &["FAN"]) && has_word("DC FAN", &["FAN"]));
        assert!(!has_word("INFANT FANOUT", &["FAN"]));
    }
}

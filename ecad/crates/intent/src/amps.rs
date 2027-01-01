//! How much current a supply may have to carry, from the parts that feed or guard it.

use std::collections::HashMap;
use std::sync::LazyLock;

/// The most that common regulators give, in amperes, by the start of their names. Taken from the
/// descriptions in KiCad's symbol libraries.
static REGULATORS: LazyLock<HashMap<&str, f64>> = LazyLock::new(|| {
    let lines = include_str!("regulators.txt").lines();
    lines.filter_map(|l| l.split_once(' ')).filter_map(|(n, a)| Some((n, a.parse().ok()?))).collect()
});

/// What a regulator can give at most: as its description says, or as its name is known for. A switch
/// for a supply has a rating as well, but passes on whatever is asked for, often far less.
pub fn of_regulator<'a>(value: &str, descriptions: impl Iterator<Item = &'a str>) -> Option<f64> {
    let descriptions: Vec<&str> = descriptions.collect();
    if descriptions.iter().any(|d| is_switch(d)) {
        return None;
    }
    descriptions.into_iter().find_map(in_words).or_else(|| {
        let value = value.to_uppercase();
        value.split(|c: char| c.is_whitespace() || c == '_').find_map(|word| {
            let ends = (3..=word.len()).rev().filter(|&i| word.is_char_boundary(i));
            ends.filter_map(|i| REGULATORS.get(&word[..i])).next().copied()
        })
    })
}

/// `Load Switch`, `Power Distribution Switch` or `Switches a supply`, but not `Switching Regulator`, `4-Switch Boost`
/// or the `2.5A switch` that is part of a regulator. An electronic fuse is one too.
pub fn is_switch(text: &str) -> bool {
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).collect();
    let is = |i: usize, all: &[&str]| words.get(i).is_some_and(|w| all.iter().any(|a| w.eq_ignore_ascii_case(a)));
    let is_part = |i: usize| {
        let amps = words[i].trim_end_matches(['A', 'm']);
        amps.parse::<u32>().is_ok() || is(i, &["the", "one", "with", "transistor", "outside"])
    };
    let is_supply = |i: usize| (i + 1..i + 5).any(|k| is(k, &["supply", "supplies", "ground"]));
    let is_it = |i: usize| {
        is(i, &["switch"]) && (i == 0 || !is_part(i - 1)) || is(i, &["switches"]) && is_supply(i)
    };
    (0..words.len()).any(is_it) || text.starts_with("Electronic fuse")
}

/// The first current in a text that is worth to be called a rating, such as `600mA` in
/// `600mA low dropout linear regulator` or `4-A` in `3-V to 16-V input, 4-A buck converter`.
pub fn in_words(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    let is_number = |b: u8| b.is_ascii_digit() || b == b'.';
    let mut at = 0;
    while at < bytes.len() {
        if !bytes[at].is_ascii_digit() {
            at += 1;
            continue;
        }
        let start = at;
        while at < bytes.len() && is_number(bytes[at]) {
            at += 1;
        }
        // Digits inside a name, such as `SOT-23-5` or `LM2596A`, are no current.
        let before = start.checked_sub(1).map(|i| bytes[i]);
        if before.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'-' && start > 1 && bytes[start - 2].is_ascii_alphanumeric()) {
            continue;
        }
        let rest = text[at..].trim_start_matches([' ', '-']);
        let (rest, scale) = rest.strip_prefix('m').map_or((rest, 1.0), |r| (r, 1000.0));
        let Some(rest) = rest.strip_prefix('A') else { continue };
        // `24AOut` is fine, but `2Ah` and `3AWG` are something else.
        let next = rest.chars().next();
        if next.is_some_and(|c| c.is_alphanumeric()) && !rest.starts_with("Out") {
            continue;
        }
        let amps = text[start..at].trim_end_matches('.').parse::<f64>().ok()? / scale;
        if (0.02..=200.0).contains(&amps) {
            return Some(amps);
        }
    }
    None
}

/// The rating of a fuse, from values such as `500mA`, `2A 32V` or `Polyfuse 1.1A`.
pub fn of_fuse<'a>(value: &'a str, descriptions: impl Iterator<Item = &'a str>) -> Option<f64> {
    std::iter::once(value).chain(descriptions).find_map(|text| {
        let words = text.to_uppercase();
        let words = words.replace("MA", "mA").replace(['/', '_', ',', '(', ')'], " ");
        in_words(&words)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::iter::empty;

    #[test]
    fn reads_ratings() {
        let fuse = |v| of_fuse(v, empty());
        assert_eq!(fuse("500mA"), Some(0.5));
        assert_eq!(fuse("500ma"), Some(0.5));
        assert_eq!(fuse("2A 32V"), Some(2.0));
        assert_eq!(fuse("2A-16V"), Some(2.0));
        assert_eq!(fuse("24 V 1.5 A"), Some(1.5));
        assert_eq!(fuse("Polyfuse 1.1A"), Some(1.1));
        assert_eq!(fuse("MF-R"), None);
        assert_eq!(of_fuse("0603L075SL", ["750mA-6V"].into_iter()), Some(0.75));
    }

    #[test]
    fn knows_regulators() {
        let known = |v| of_regulator(v, empty());
        assert_eq!(known("AMS1117-3.3"), Some(1.0));
        assert_eq!(known("AP2112K-3.3"), Some(0.6));
        assert_eq!(known("LM2596S-5"), Some(3.0));
        assert_eq!(known("STM32F103"), None);
        assert_eq!(known(""), None);
        let described = |d| of_regulator("AP22615", [d].into_iter());
        assert_eq!(described("Power Distribution Switch, High Side, 5.5 V, 3.6 A"), None);
        assert_eq!(described("4-Switch Buck-Boost, 3A"), Some(3.0));
        assert_eq!(described("Switches the supply of a USB socket, limits the current, 3A"), None);
        assert_eq!(described("Four switches for the supply, protect themselves, 2A"), None);
        assert_eq!(described("Electronic fuse, 2.7V to 19V, 0.125A to 2A, SO-8"), None);
        assert_eq!(described("Step-up switching regulator, 3-12V input, 2.5A switch, VSON-10"), Some(2.5));
    }

    #[test]
    fn reads_descriptions() {
        for (text, amps) in [
            ("DC/DC Synchronous Regulator, Adjustable, 3V to 24VIn, 0.6V to 22V/24AOut, 1MHz", Some(24.0)),
            ("Switching Voltage Regulators 3-V to 16-V input voltage, 4-A FCCM mode, SOT-563", Some(4.0)),
            ("Power Switch, High Side, 1 Output, 5.5 V, 3.6 A, 0.04 ohm, TSOT-26-6", Some(3.6)),
            ("Linear Voltage Regulator IC Positive Fixed 1 Output 300mA TSOT-23-5", Some(0.3)),
            ("60V, 3 uA quiescent current, 100mA LDO", Some(0.1)),
            ("Ultra-Low Power Battery Gas Gauge, DFN-10", None),
            ("Charger for 2Ah cells, 18AWG", None),
            ("LM2596A regulator, SOT-23-5A", None),
        ] {
            assert_eq!(in_words(text), amps, "{text}");
        }
    }
}

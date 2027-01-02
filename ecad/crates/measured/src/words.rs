//! Numbers, units and names as instruments write them.

use crate::curve::Unit;

/// A number, with a comma in it where that is the custom. Nothing and what is out of range are `NaN` and infinite.
pub fn number(text: &str, has_comma: bool) -> Option<f64> {
    let text = text.trim().trim_matches('"').trim();
    match text {
        "" | "X" | "x" | "-" | "--" => return None,
        "∞" | "+∞" => return Some(f64::INFINITY),
        "-∞" | "−∞" => return Some(f64::NEG_INFINITY),
        _ => {}
    }
    if !text.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c)) && !text.starts_with("Inf") {
        return None;
    }
    match has_comma && text.contains(',') {
        true => text.replacen(',', ".", 1).parse().ok(),
        false => text.parse().ok(),
    }
}

/// `100 MHz`, `1.00uS` or `CH1:0.0000001 CH2:0.0000001` as a number, and whether it is a frequency.
pub fn amount(text: &str) -> Option<(f64, bool)> {
    let text = text.trim().trim_matches('"').trim();
    let text = match text.split_once(':') {
        Some((name, rest)) if !name.starts_with(|c: char| c.is_ascii_digit() || c == '-') => rest.trim(),
        _ => text,
    };
    let is_part = |(i, c): &(usize, char)| {
        c.is_ascii_digit() || "+-.".contains(*c) || (*c == 'e' || *c == 'E') && text[i + 1..].starts_with(|n: char| n.is_ascii_digit() || "+-".contains(n))
    };
    let end = text.char_indices().find(|c| !is_part(c)).map_or(text.len(), |c| c.0);
    let value: f64 = text[..end].parse().ok()?;
    let unit = text[end..].trim();
    let is_rate = ["hz", "sa/s", "s/s"].iter().any(|u| unit.to_lowercase().ends_with(u));
    let bare = unit.trim_end_matches("Hz").trim_end_matches("HZ").trim_end_matches("Sa/s").trim_end_matches("S/s");
    Some((value * prefix(if is_rate { bare } else { bare.trim_end_matches(['s', 'S']) })?, is_rate))
}

fn prefix(text: &str) -> Option<f64> {
    Some(match text.trim() {
        "p" => 1e-12,
        "n" | "N" => 1e-9,
        "u" | "µ" | "μ" | "U" => 1e-6,
        "m" => 1e-3,
        "k" | "K" => 1e3,
        "M" => 1e6,
        "G" => 1e9,
        t if t.is_empty() || t.starts_with(char::is_whitespace) || t.starts_with(',') => 1.0,
        _ => return None,
    })
}

/// What a column counts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Counts {
    /// So many seconds each.
    Time(f64),
    Value(Unit, f64),
    /// The number of the sample.
    Place,
    Hertz,
}

/// Reads a text that is nothing but a unit.
pub fn unit(text: &str) -> Option<Counts> {
    let text = text.trim().trim_matches(['(', ')', '[', ']', '"']).trim();
    let bare = text.trim_end_matches(" DC").trim_end_matches(" AC").trim_end_matches(" RMS").trim();
    Some(match bare.to_lowercase().as_str() {
        "s" | "sec" | "second" | "seconds" => Counts::Time(1.0),
        "ms" => Counts::Time(1e-3),
        "us" | "µs" | "μs" => Counts::Time(1e-6),
        "ns" => Counts::Time(1e-9),
        "ps" => Counts::Time(1e-12),
        "v" | "volt" | "volts" => Counts::Value(Unit::Volts, 1.0),
        "mv" => Counts::Value(Unit::Volts, if bare.starts_with('M') { 1e6 } else { 1e-3 }),
        "uv" | "µv" | "μv" => Counts::Value(Unit::Volts, 1e-6),
        "kv" => Counts::Value(Unit::Volts, 1e3),
        "a" | "amp" | "ampere" | "amperes" => Counts::Value(Unit::Amperes, 1.0),
        "ma" => Counts::Value(Unit::Amperes, 1e-3),
        "ua" | "µa" | "μa" => Counts::Value(Unit::Amperes, 1e-6),
        "sequence" => Counts::Place,
        "logic" => Counts::Value(Unit::Logic, 1.0),
        "hz" | "khz" | "mhz" | "ghz" | "hertz" => Counts::Hertz,
        _ => return None,
    })
}

/// Splits `Channel 1 (V)`, `CH1 in V`, `Time[s]` or `CH1_Voltage(mV)` into its name and its unit.
pub fn named(text: &str) -> (String, Option<Counts>) {
    let text = text.trim().trim_matches('"').trim();
    if let Some(all) = unit(text)
        && text.len() > 1
    {
        return (String::new(), Some(all));
    }
    let tail = text.char_indices().rev().find(|(_, c)| "([".contains(*c));
    if let (Some((at, _)), true) = (tail, text.ends_with([')', ']']))
        && let Some(counts) = unit(&text[at..])
    {
        return (text[..at].trim().trim_end_matches("_Voltage").to_owned(), Some(counts));
    }
    if let Some((name, last)) = text.rsplit_once("in ")
        && let Some(counts) = unit(last)
    {
        return (name.trim().to_owned(), Some(counts));
    }
    // `CH1V`, as newer ones of Rigol write it.
    if let Some(name) = text.strip_suffix('V').filter(|n| n.starts_with("CH") && n.ends_with(|c: char| c.is_ascii_digit())) {
        return (name.to_owned(), Some(Counts::Value(Unit::Volts, 1.0)));
    }
    (text.to_owned(), None)
}

/// Only letters and digits, all small.
pub fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

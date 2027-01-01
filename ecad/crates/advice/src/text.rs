//! How tips write numbers.

use ecad_geom::{MM, Nm};
use ecad_say::{Said, say};

/// A number with at most so many digits behind the point, and none that say nothing.
pub fn number(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text,
    }
}

/// A length on the board, such as `0.35 mm`.
pub fn size(length: Nm) -> Said {
    Said::measure(format!("{} mm", number(f64::from(length) / f64::from(MM), 3)))
}

/// Such as `C1, C2 and 5 more`.
pub fn list(all: &[&str]) -> Said {
    listed(all.iter().map(|n| Said::name((*n).to_owned())).collect())
}

/// The same for things that have words.
pub fn listed(mut all: Vec<Said>) -> Said {
    const MOST: usize = 8;
    let more = all.len() + 1 - MOST.min(all.len());
    if all.len() <= MOST {
        return Said::join(all, ", ");
    }
    all.truncate(MOST - 1);
    say!("{} and {more} more", Said::join(all, ", "))
}

/// The name of a net without the sheets it is on. A net that is named after a pin, such as
/// `Net-(U6-SW-Pad2)`, becomes `U6 SW`.
pub fn net(name: &str) -> String {
    let last = name.rsplit('/').next().unwrap_or("");
    let pin = name.strip_prefix("Net-(").and_then(|n| n.strip_suffix(')'));
    let Some((part, pin)) = pin.and_then(|p| p.split_once('-')) else { return last.to_owned() };
    match pin.strip_prefix("Pad") {
        Some(number) => format!("{part} pad {number}"),
        None => format!("{part} {}", pin.split("-Pad").next().unwrap_or(pin)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_nets_are_called() {
        for (name, short) in [
            ("/USB/D+", "D+"),
            ("GND", "GND"),
            ("Net-(U6-SW)", "U6 SW"),
            ("Net-(IC29-SW-Pad10)", "IC29 SW"),
            ("Net-(C408-Pad1)", "C408 pad 1"),
        ] {
            assert_eq!(net(name), short);
        }
    }

    #[test]
    fn writes_short_numbers() {
        assert_eq!(number(103.499_999, 0), "103");
        assert_eq!(number(10.0, 1), "10");
        assert_eq!(number(0.0, 0), "0");
        assert_eq!(
            (size(350_000), size(127_000), size(2_000_000)),
            (Said::measure("0.35 mm"), Said::measure("0.127 mm"), Said::measure("2 mm"))
        );
    }
}

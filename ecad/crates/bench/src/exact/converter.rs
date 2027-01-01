//! The chips that turn voltages into numbers, with the pins that they measure at.

use crate::view::View;
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind, PadRef};
use std::sync::LazyLock;

/// What a converter measures against.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Against {
    Pads(PadRef, Option<PadRef>),
    /// Something in the chip.
    Own,
}

/// A converter on a board.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Converter {
    pub part: u32,
    /// The name that it has in the table, for what is known of it.
    pub name: &'static str,
    /// Plus and minus of each channel.
    pub channels: Vec<(PadRef, Option<PadRef>)>,
    pub against: Against,
    /// The ends of its ranges, see `converters.txt`, and which of them holds if nobody tells.
    pub ranges: Vec<f64>,
    pub usual: usize,
    pub is_two: bool,
    /// Pins at which it holds a voltage.
    pub makes: Vec<(PadRef, f64)>,
    /// Whether its pins can be used for anything else as well.
    pub is_processor: bool,
    /// Whether it goes by the reference in the chip instead of its supply.
    pub is_inner: bool,
    /// The same, and its pin for a reference has nothing but capacitors.
    pub is_free: bool,
}

struct Line {
    names: Vec<&'static str>,
    channels: Vec<(&'static str, Option<&'static str>)>,
    /// Empty if it has its own.
    against: [Vec<&'static str>; 2],
    ranges: Vec<f64>,
    usual: usize,
    is_two: bool,
    makes: Option<(&'static str, f64)>,
    is_processor: bool,
}

static TABLE: LazyLock<Vec<Line>> = LazyLock::new(|| {
    let (chips, processors) = include_str!("converters.txt").split_once("# Processors.").expect("both parts");
    let of = |text: &'static str, is_processor: bool| {
        let lines = text.lines().filter(|l| l.contains(" | ") && !l.starts_with('#'));
        lines.map(move |l| line(l, is_processor)).collect::<Vec<_>>()
    };
    let mut all = of(chips, false);
    all.extend(of(processors, true));
    all
});

fn line(text: &'static str, is_processor: bool) -> Line {
    let parts: Vec<&'static str> = text.split(" | ").map(str::trim).collect();
    let [names, channels, against, ranges, sides, makes @ ..] = &parts[..] else { panic!("too short: {text}") };
    let two = |t: &'static str| t.split_once(':').map_or((t, None), |(a, b)| (a, Some(b)));
    let list = |t: &'static str| t.split(',').collect::<Vec<_>>();
    let against = match two(against) {
        ("own", _) => [Vec::new(), Vec::new()],
        (plus, minus) => [list(plus), minus.map(list).unwrap_or_default()],
    };
    let all: Vec<&str> = ranges.split(' ').collect();
    Line {
        names: names.split('|').collect(),
        channels: channels.split(' ').map(two).collect(),
        against,
        usual: all.iter().position(|r| r.ends_with('*')).expect("one is usual"),
        ranges: all.iter().map(|r| r.trim_end_matches('*').parse().expect("a number")).collect(),
        is_two: *sides == "two",
        makes: makes.first().and_then(|m| m.split_once('=')).map(|(p, v)| (p, v.parse().expect("volts"))),
        is_processor,
    }
}

/// Whether a pin has a name of the table, in which `#` is a digit: the same one at both pins of a channel.
fn fits(wanted: &str, name: &str) -> Option<Option<char>> {
    if wanted == name {
        return Some(None);
    }
    let (before, after) = wanted.split_once('#')?;
    let mut rest = name.strip_prefix(before)?.chars();
    let digit = rest.next().filter(char::is_ascii_digit)?;
    (rest.as_str() == after.replace('#', &digit.to_string())).then_some(Some(digit))
}

/// The names of a pin: as it stands there, and each word of it.
fn words(name: &str) -> Vec<String> {
    let mut all = vec![name.to_owned()];
    let is_edge = |c: char| matches!(c, '/' | ' ' | '-' | '_' | '(' | ')');
    all.extend(name.split(is_edge).filter(|w| w.len() > 2).map(str::to_owned));
    all
}

impl Converter {
    pub fn of(view: &View, part: u32) -> Option<Converter> {
        if view.part_kind(part) != Kind::Chip && view.ready(part).is_none() || view.is_absent(part) {
            return None;
        }
        let names = match view.ready(part).and_then(|_| view.processor(part)) {
            Some(chip) => chip.name().to_uppercase(),
            None => view.names(part),
        };
        let is_edge = |c: char| c.is_whitespace() || matches!(c, '_' | '/' | '(' | ')' | ',');
        let starts = |n: &&&str| names.split(is_edge).any(|w| w.starts_with(**n));
        let fitting = TABLE.iter().filter_map(|l| Some((l, *l.names.iter().filter(starts).max_by_key(|n| n.len())?)));
        let (line, name) = fitting.max_by_key(|(_, n)| n.len())?;
        let pads = view.by_number(part);
        let leads = |r: &PadRef| view.net(*r) != NetId::NONE && view.on(view.net(*r)).iter().any(|o| o.part != part);
        let named = |wanted: &str| {
            let own = |r: &PadRef| {
                let pin = view.pin(*r);
                let exact = fits(wanted, &pin);
                exact.or_else(|| line.is_processor.then(|| words(&pin).iter().find_map(|w| fits(wanted, w)))?)
            };
            pads.iter().filter(|r| leads(r)).filter_map(|r| Some((*r, own(r)?))).collect::<Vec<_>>()
        };
        let mut channels: Vec<(PadRef, Option<PadRef>)> = Vec::new();
        for (plus, minus) in &line.channels {
            for (a, digit) in named(plus) {
                let other = minus.and_then(|m| named(m).into_iter().find(|b| b.1 == digit && b.0 != a).map(|b| b.0));
                if minus.is_some() && other.is_none() || channels.iter().any(|c| c.0 == a && c.1 == other) {
                    continue;
                }
                channels.push((a, other));
            }
        }
        let first = |all: &[&str]| all.iter().find_map(|n| named(n).first().map(|f| f.0));
        let against = match line.against[0].is_empty() {
            true => Against::Own,
            false => Against::Pads(
                first(&line.against[0]).or_else(|| {
                    let is_supply = |r: &&PadRef| leads(r) && view.kind(**r) == NetKind::Supply;
                    view.ready(part).and(pads.iter().find(is_supply).copied())
                })?,
                first(&line.against[1]).filter(|r| view.kind(*r) != NetKind::Ground),
            ),
        };
        let makes = line.makes.and_then(|(pin, volts)| Some((named(pin).first()?.0, volts)));
        (!channels.is_empty()).then(|| Converter {
            part,
            name,
            channels,
            against,
            ranges: line.ranges.clone(),
            usual: line.usual,
            is_two: line.is_two,
            makes: makes.into_iter().collect(),
            is_processor: line.is_processor,
            is_inner: false,
            is_free: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_sound() {
        for line in TABLE.iter() {
            assert!(!line.names.is_empty() && line.names.iter().all(|n| n.len() > 2), "{:?}", line.names);
            assert!(!line.channels.is_empty() && line.ranges[line.usual] > 0.0);
        }
    }

    #[test]
    fn digits_stand_for_channels() {
        assert_eq!(fits("CH#", "CH3"), Some(Some('3')));
        assert_eq!(fits("CH#+", "CH3+"), Some(Some('3')));
        assert_eq!(fits("IN+#", "IN+#"), Some(None));
        assert_eq!(fits("V#GND", "V7GND"), Some(Some('7')));
        assert_eq!(fits("CH#", "CHX"), None);
    }
}

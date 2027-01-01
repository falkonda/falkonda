//! What flags say, as words or as bits.

use super::tree::{Item, Word};

/// How the copper of an area reaches a pin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spokes {
    /// At 45 degrees.
    Slanted,
    Straight,
    Solid,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flags {
    /// A hole without copper.
    pub is_hole: bool,
    pub has_no_paste: bool,
    /// Other things stay away from this area.
    pub is_cleared: bool,
    /// Areas stay away from this line.
    pub clears: bool,
    /// All pieces of an area are there, not only the largest.
    pub is_full: bool,
    pub is_name_hidden: bool,
    pub is_below: bool,
    pub is_square: bool,
    pub is_octagon: bool,
    pub is_locked: bool,
    /// A line that is no copper, but a connection still to be made.
    pub is_rat: bool,
    /// By layer, counted from 0. Without a layer it is all of them.
    pub spokes: Vec<(Option<usize>, Spokes)>,
    /// Another form of a pin, only in pcb-rnd.
    pub shape: Option<u32>,
}

impl Flags {
    pub fn spokes_on(&self, layer: usize) -> Option<Spokes> {
        self.spokes.iter().find(|s| s.0.is_none_or(|l| l == layer)).map(|s| s.1)
    }
}

/// The flags in a value of something. Which bit is what depends on the kind of the thing.
pub fn of(item: &Item, at: usize) -> Flags {
    match item.words.get(at) {
        Some(Word::Text(t)) => words(t),
        Some(Word::Number(_)) => bits(item.number(at) as u64, &item.name.to_ascii_lowercase()),
        None => Flags::default(),
    }
}

fn bits(b: u64, kind: &str) -> Flags {
    let has = |bit: u64| b & bit != 0;
    let is_pin = matches!(kind, "pin" | "via");
    let is_line = matches!(kind, "line" | "arc");
    Flags {
        is_hole: is_pin && has(0x8),
        has_no_paste: kind == "pad" && has(0x8),
        is_cleared: kind == "polygon" && has(0x10),
        is_rat: kind == "line" && has(0x10),
        is_name_hidden: kind == "element" && has(0x10),
        clears: is_line && has(0x20),
        is_full: kind == "polygon" && has(0x20),
        is_below: !is_pin && !is_line && has(0x80),
        is_square: has(0x100) && (is_pin || kind == "pad"),
        is_octagon: is_pin && has(0x800),
        is_locked: has(0x2000),
        // A bit for each layer. An even older one was for all of them.
        spokes: match is_pin {
            true if b >> 16 & 0xff != 0 => (0..8).filter(|l| has(0x1_0000 << l)).map(|l| (Some(l), Spokes::Slanted)).collect(),
            true if has(0x400) => vec![(None, Spokes::Slanted)],
            _ => Vec::new(),
        },
        shape: None,
    }
}

fn words(text: &str) -> Flags {
    let mut out = Flags::default();
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find([',', '(']).unwrap_or(rest.len());
        let (name, mut after) = rest.split_at(end);
        let mut inside = "";
        if let Some(a) = after.strip_prefix('(') {
            let close = a.find(')').unwrap_or(a.len());
            inside = &a[..close];
            after = a.get(close + 1..).unwrap_or("");
        }
        rest = after.strip_prefix(',').unwrap_or(after);
        match name.trim() {
            "hole" => out.is_hole = true,
            "nopaste" => out.has_no_paste = true,
            "clearpoly" => out.is_cleared = true,
            "clearline" => out.clears = true,
            "fullpoly" => out.is_full = true,
            "hidename" => out.is_name_hidden = true,
            "onsolder" => out.is_below = true,
            "square" => out.is_square = true,
            "octagon" => out.is_octagon = true,
            "lock" => out.is_locked = true,
            "rat" => out.is_rat = true,
            "shape" => out.shape = inside.trim().parse().ok(),
            "thermal" => out.spokes = inside.split(',').flat_map(spokes).collect(),
            _ => {}
        }
        if rest.len() == text.len() {
            break;
        }
    }
    out
}

/// `3X` or `0-3S`.
fn spokes(text: &str) -> Vec<(Option<usize>, Spokes)> {
    let text = text.trim();
    let digits = text.trim_end_matches(|c: char| !c.is_ascii_digit());
    let how = match text[digits.len()..].chars().next() {
        Some('S') => Spokes::Solid,
        Some('+') => Spokes::Straight,
        _ => Spokes::Slanted,
    };
    let (from, to) = digits.split_once('-').unwrap_or((digits, digits));
    match (from.parse::<usize>(), to.parse::<usize>()) {
        (Ok(a), Ok(b)) if b < 64 => (a..=b).map(|l| (Some(l), how)).collect(),
        _ => Vec::new(),
    }
}

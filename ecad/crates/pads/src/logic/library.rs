//! Libraries as text: types of parts (`.p`) and drawings of symbols (`.c`).

use super::design::*;
use super::text::{Reader, usual_role};
use ecad_geom::pt;
use std::collections::BTreeMap;

/// A type of part with what only libraries say about it.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Kind {
    pub of: Type,
    /// The pins of the footprint in its order, if they have other names than there.
    pub names: Vec<String>,
}

/// The drawings of a file, and how many could not be read.
pub fn drawings(data: &[u8]) -> (BTreeMap<String, Drawing>, usize) {
    let mut r = Reader::new(data);
    r.next();
    r.drawings();
    let mut all = r.design.drawings;
    if is_one_higher(&all) {
        all.values_mut().flat_map(|d| &mut d.pins).for_each(|p| p.stand.mirror >>= 1);
    }
    (all, r.design.skipped.values().map(|(_, n)| n).sum())
}

/// Whether mirrored pins have 2 and 4 in place of 1 and 2, as in the files of PADS itself, where the
/// lowest bit is the angle. Files that only have a 2 are told by the pins on the right, which have to
/// lead to the left.
fn is_one_higher(all: &BTreeMap<String, Drawing>) -> bool {
    let pins = || all.values().flat_map(|d| d.pins.iter().map(move |p| (d, p)));
    if pins().any(|(_, p)| p.stand.mirror & 1 != 0) {
        return false;
    }
    let is_right = |d: &Drawing, x: i32| {
        let xs = || d.pieces.iter().flat_map(|p| &p.corners).map(|c| c.at.x);
        let ends = xs().min().zip(xs().max());
        ends.is_some_and(|(a, b)| i64::from(x) * 2 > i64::from(a) + i64::from(b))
    };
    pins().any(|(d, p)| match p.stand.mirror {
        2 => p.stand.angle == 0 && is_right(d, p.stand.at.x),
        m => m != 0,
    })
}

/// The types of parts of a file, and how many could not be read.
pub fn kinds(data: &[u8]) -> (Vec<Kind>, usize) {
    let mut r = Reader::new(data);
    r.next();
    let (mut out, mut odd) = (Vec::new(), 0);
    let mut in_step = true;
    while let Some(line) = r.next() {
        let Some((mut of, pins)) = head(&line) else {
            odd += usize::from(in_step);
            in_step = false;
            continue;
        };
        in_step = true;
        r.type_body(&mut of);
        let names = r.words(pins);
        out.push(Kind { of, names });
    }
    (out, odd)
}

/// `name footprints unit family values gates signals pins flags`. Gives how many pins have names.
fn head(line: &str) -> Option<(Type, usize)> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let unit = words.len().checked_sub(7)?;
    let count = |i: usize| words[i].parse::<u32>().ok();
    let _all = [count(unit + 2)?, count(unit + 3)?, count(unit + 4)?, count(unit + 6)?];
    let pins = count(unit + 5)? as usize;
    if !matches!(words[unit], "I" | "M") || unit == 0 {
        return None;
    }
    // Parts that are never on a board have no footprint.
    let (name, footprints) = match unit {
        1 => (words[0].to_owned(), ""),
        _ => (words[..unit - 1].join(" "), words[unit - 1]),
    };
    let footprints = footprints.split(':').filter(|f| !f.is_empty()).map(str::to_owned);
    let of = Type {
        role: usual_role(&name),
        name,
        family: words[unit + 1].to_owned(),
        footprints: footprints.collect(),
        ..Type::default()
    };
    Some((of, pins))
}

/// The drawing of a pin that every library of PADS has under this name. Files with parts name
/// them, but do not bring them along.
fn usual_pin(name: &str) -> Option<Drawing> {
    let line = |end: i32| Piece {
        kind: PieceKind::Open,
        width: 10,
        style: -1,
        corners: [pt(0, 0), pt(end, 0)].map(|at| Corner { at, arc: None }).to_vec(),
    };
    let bubble = |from: i32| Piece {
        kind: PieceKind::Circle,
        corners: [pt(from, 0), pt(from + 50, 0)].map(|at| Corner { at, arc: None }).to_vec(),
        ..line(0)
    };
    let pieces = match name {
        "PIN" => vec![line(200)],
        "PINSHORT" => vec![line(100)],
        "PINB" => vec![line(140), bubble(140)],
        "PINORB" => vec![line(180), bubble(180)],
        "PINVRTS" => vec![Piece {
            corners: [pt(0, 0), pt(0, -100)].map(|at| Corner { at, arc: None }).to_vec(),
            ..line(0)
        }],
        _ => return None,
    };
    Some(Drawing { name: name.to_owned(), pieces, ..Drawing::default() })
}

/// Adds the usual drawings of pins that these use, but do not have.
pub fn add_usual_pins(all: &mut BTreeMap<String, Drawing>) {
    let used: Vec<String> =
        all.values().flat_map(|d| &d.pins).map(|p| p.drawing.clone()).collect();
    for name in used {
        if !all.contains_key(&name)
            && let Some(pin) = usual_pin(&name)
        {
            all.insert(name, pin);
        }
    }
}

/// A plain box for a gate that the library gives no drawing: the first half of its pins on the
/// left and the others on the right.
pub fn plain_box(name: &str, gate: &Gate) -> Drawing {
    const STEP: i32 = 100;
    let count = gate.pins.len();
    let left = count.div_ceil(2);
    let widest = |pins: &[GatePin]| {
        pins.iter().map(|p| p.name.chars().count()).max().unwrap_or(0).min(60) as i32
    };
    let (a, b) = gate.pins.split_at(left);
    // Room for the names, in whole steps so that all pins are on the grid.
    let width = ((widest(a) + widest(b) + 4) * 60).max(400);
    let width = (width + 2 * STEP - 1) / (2 * STEP) * (2 * STEP);
    let (x, top) = (width / 2, (left as i32 - 1) / 2 * STEP);
    let place = |i: usize| match i.checked_sub(left) {
        Some(i) => (pt(x + 200, top - i as i32 * STEP), 180),
        None => (pt(-x - 200, top - i as i32 * STEP), 0),
    };
    let bottom = top - (left.max(1) as i32 - 1) * STEP;
    let corners = [(-x, top + STEP), (x, top + STEP), (x, bottom - STEP), (-x, bottom - STEP), (-x, top + STEP)];
    let label = |name: &str, at: ecad_geom::Pt, hold: u8| Label {
        look: Look { at, height: 100, line: 10, hold: Hold(hold), ..Look::default() },
        name: name.to_owned(),
        ..Label::default()
    };
    Drawing {
        name: name.to_owned(),
        number_size: (100, 10),
        name_size: (100, 10),
        labels: vec![
            label("REF-DES", pt(-x, top + STEP + 40), 0),
            label("PART-TYPE", pt(-x, bottom - STEP - 40), 2),
        ],
        pieces: vec![Piece {
            kind: PieceKind::Closed,
            width: 10,
            style: -1,
            corners: corners.map(|(x, y)| Corner { at: pt(x, y), arc: None }).to_vec(),
        }],
        pins: (0..count)
            .map(|i| {
                let (at, angle) = place(i);
                Terminal {
                    stand: Stand { at, angle, mirror: 0 },
                    drawing: "PIN".to_owned(),
                    ..Terminal::default()
                }
            })
            .collect(),
        ..Drawing::default()
    }
}

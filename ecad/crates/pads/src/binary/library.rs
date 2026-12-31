//! Libraries as PADS itself saves them: `.pd9` with footprints and `.pt9` with types of parts.
//!
//! A head of 24 bytes, then a directory with room for as many entries as the head says, then the
//! records. An entry has the place of a record, its length, a number, the time and the name.
//! Things that were deleted stay in the file without an entry. No file with drawings of symbols
//! (`.ld9`) or lines (`.ln9`) was ever at hand that had anything in it.

use super::drawings::{piece_kind, shape};
use super::file::Record;
use super::parts::form;
use super::{angle, length};
use crate::design::*;
use crate::logic::design as logic;
use crate::logic::library::Kind;
use ecad_geom::Vec2;

const HEAD: usize = 24;
const ENTRY: usize = 64;
/// The version of the files at hand, which are from PADS 9.
const VERSION: usize = 6;
/// Names take up 40 letters and a zero.
const NAME: usize = 41;
/// A type of part without gates.
const PLAIN_KIND: usize = 186;
const SLOT: u8 = 8;
const HOLE_ONLY: u8 = 2;

/// Reads one thing after another. What lies behind the end is nought, and `over` says so.
struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
    over: bool,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Cursor<'a> {
        Cursor { data, at: 0, over: false }
    }

    fn take(&mut self, count: usize) -> Record<'a> {
        let end = self.at.saturating_add(count);
        self.over |= end > self.data.len();
        let out = self.data.get(self.at..end.min(self.data.len())).unwrap_or_default();
        self.at = end;
        Record(out)
    }

    fn half(&mut self) -> usize {
        let r = self.take(2);
        usize::from(u16::from_le_bytes([r.byte(0), r.byte(1)]))
    }

    /// So many records, unless they reach over the end.
    fn records(&mut self, count: usize, size: usize) -> Vec<Record<'a>> {
        if count.saturating_mul(size) > self.data.len().saturating_sub(self.at) {
            self.over = true;
            return Vec::new();
        }
        (0..count).map(|_| self.take(size)).collect()
    }

    /// A text that ends with a zero.
    fn until_zero(&mut self) -> String {
        let rest = self.data.get(self.at..).unwrap_or_default();
        let count = rest.iter().position(|b| *b == 0).unwrap_or(rest.len());
        self.take(count + 1).text(0, count)
    }

    /// Texts: first how all of them look and their flags, then what they say.
    fn texts(&mut self, count: usize) -> Vec<(String, Text, i32)> {
        let along = |n: u8| match n & 15 {
            0 => Along::Start,
            1 => Along::Middle,
            _ => Along::End,
        };
        let looks: Vec<_> = self.records(count, 36);
        let one = |r: Record| {
            let look = Text {
                at: Vec2::new(length(r.int(2)), length(r.int(3))),
                angle: angle(r.int(4)),
                layer: half(r, 26),
                height: length(r.int(0)),
                width: length(r.int(1)),
                mirrored: r.int(5) & 1 != 0,
                across: along(r.byte(29)),
                up: along(r.byte(29) >> 4),
                ..Text::default()
            };
            let long = half(r, 24).max(0) as usize;
            (self.take(long).text(0, long), look, i32::from(r.byte(28)))
        };
        looks.into_iter().map(one).collect()
    }

    /// Whether all of it was read, and nothing more.
    fn is_done(&self) -> bool {
        !self.over && self.at == self.data.len()
    }
}

fn half(r: Record, at: usize) -> i32 {
    i32::from(i16::from_le_bytes([r.byte(at), r.byte(at + 1)]))
}

/// The records of a library in the order of their names.
pub fn records(data: &[u8]) -> Option<Vec<(String, &[u8])>> {
    let head = Record(data.get(..HEAD)?);
    let (room, count) = (head.index(1)?, head.index(2)?);
    let start = room.checked_mul(ENTRY)?.checked_add(HEAD)?;
    if half(head, 0) != VERSION as i32 || room == 0 || count > room || start > data.len() {
        return None;
    }
    let all = data[HEAD..start].chunks(ENTRY).take(count).map(|e| {
        let e = Record(e);
        let from = start.checked_add(e.index(1)?)?;
        Some((e.text(20, 40), data.get(from..from.checked_add(e.index(2)?)?)?))
    });
    all.collect()
}

/// Whether a file is a library that PADS saved itself. What is in it only its ending says.
pub fn is_library(data: &[u8]) -> bool {
    records(data).is_some()
}

/// The footprints, and the names of those that could not be read to their end.
pub fn footprints(data: &[u8]) -> Option<(Vec<Decal>, Vec<String>)> {
    let (mut out, mut odd) = (Vec::new(), Vec::new());
    for (name, data) in records(data)? {
        match footprint(data) {
            (decal, true) => out.push(decal),
            // Pins and pads come first, so they are right.
            (decal, false) => {
                odd.push(name);
                out.push(Decal { pieces: Vec::new(), texts: Vec::new(), ..decal });
            }
        }
    }
    Some((out, odd))
}

/// Name, unit, how much there is of everything, pins, stacks, their rows, attributes, labels, their
/// names, and a drawing with its own name, pieces, corners, arcs and fonts.
fn footprint(data: &[u8]) -> (Decal, bool) {
    let mut c = Cursor::new(data);
    let mut out = Decal { name: c.take(NAME).text(0, NAME), ..Decal::default() };
    let _unit = c.take(1);
    let (pins, stacks, values, labels) = (c.half(), c.half(), c.half(), c.half());
    c.take(2);
    for r in c.records(pins, 32) {
        let name = r.text(16, 16);
        let name = if name.is_empty() { (out.pins.len() + 1).to_string() } else { name };
        out.pins.push(Pin { name, at: Vec2::new(length(r.int(0)), length(r.int(1))) });
    }
    let mut known = true;
    let stacks = c.records(stacks, 20);
    for s in stacks {
        let mark = s.byte(3);
        let mut stack =
            Stack { drill: length(s.int(1)), plated: mark & HOLE_ONLY == 0, ..Stack::default() };
        if mark & SLOT != 0 {
            let (length, angle) = (length(s.int(2)), angle(s.int(3)));
            stack.slot = Some(Slot { angle, length, offset: self::length(s.int(4)) });
        }
        for r in c.records(usize::from(s.byte(2)), 24) {
            let words = [r.int(1), r.int(2) & 0x00ff_ffff | i32::from(r.byte(19)) << 24];
            let is_thermal = matches!(r.byte(18), 6 | 7);
            let words = if is_thermal { words } else { [r.int(1), r.int(2)] };
            let form = form(r.byte(18), words, length(r.int(5)), angle(r.int(3)));
            known &= form.is_some();
            let form = form.unwrap_or(Form::Odd);
            stack.rows.push(Copper { layer: half(r, 16), size: length(r.int(0)), form });
        }
        out.stacks.insert(half(s, 0).max(0) as usize, stack);
    }
    for _ in 0..values {
        let pair = c.until_zero();
        let (name, value) = pair.split_once('\u{1}').unwrap_or((&pair, ""));
        out.values.push((name.to_owned(), value.to_owned()));
    }
    for (name, look, flags) in c.texts(labels) {
        out.labels.push(crate::library::label(&name, look, flags));
    }
    if c.over || !known {
        return (out, false);
    }
    let _name = c.take(NAME + 1);
    let (_kind, fonts, texts) = (c.half(), c.half(), c.half());
    let _place = c.take(8);
    let (pieces, _) = (c.half(), c.half());
    let pieces = c.records(pieces, 12);
    let corners: Vec<Vec<Record>> =
        pieces.iter().map(|p| c.records(half(*p, 6).max(0) as usize, 12)).collect();
    let arcs = corners.iter().flatten().map(|r| half(*r, 8) + 1).max().unwrap_or(0).max(0);
    let arcs = c.records(arcs as usize, 24);
    for (text, look, _) in c.texts(texts) {
        out.texts.push(Text { text: text.trim_end().to_owned(), ..look });
    }
    c.records(fonts, 36);
    for (p, corners) in pieces.iter().zip(corners) {
        let Some((kind, circle, closed)) = piece_kind(p.byte(10)) else { return (out, false) };
        let corners = corners.iter().map(|r| {
            let arc = usize::try_from(half(*r, 8)).ok().and_then(|i| arcs.get(i));
            let arc = arc.map(|a| {
                let middle = |i: usize| f64::midpoint(length(a.int(i)), length(a.int(i + 2)));
                Arc { center: Vec2::new(middle(0), middle(1)), sweep: angle(a.int(5)) }
            });
            Corner { at: Vec2::new(length(r.int(0)), length(r.int(1))), arc }
        });
        let last = half(*p, 8);
        let is_area = kind == PieceKind::Keepout;
        out.pieces.push(Piece {
            kind,
            shape: shape(corners.collect(), circle, closed),
            width: length(p.int(0)),
            style: if kind == PieceKind::Line { (-1 - last).max(0) } else { 0 },
            layer: half(*p, 4),
            limits: if is_area { Limits::of_bits(last) } else { Limits::default() },
            pin: usize::try_from(last).ok().filter(|_| !is_area && kind != PieceKind::Line),
            tag: 0,
        });
    }
    let done = c.is_done();
    (out, done)
}

/// The types of parts, and the names of those that have more than their pins and footprints.
pub fn kinds(data: &[u8]) -> Option<(Vec<Kind>, Vec<String>)> {
    let (mut out, mut odd) = (Vec::new(), Vec::new());
    for (name, data) in records(data)? {
        let (kind, is_done) = kind(data);
        if !is_done {
            odd.push(name);
        }
        out.push(kind);
    }
    Some((out, odd))
}

/// Name, how many gates and footprints it has, family, the letters its parts begin with, then the
/// pins and the footprints.
fn kind(data: &[u8]) -> (Kind, bool) {
    let mut c = Cursor::new(data);
    let head = c.take(PLAIN_KIND);
    let (gates, footprints) = (half(head, 48).max(0) as usize, half(head, 52).max(0) as usize);
    let name = head.text(0, NAME);
    let mut of = logic::Type {
        role: crate::logic::text::usual_role(&name),
        name,
        family: head.text(54, 4),
        prefix: head.text(58, 16),
        ..logic::Type::default()
    };
    for _ in 0..gates.min(1_000) {
        let count = c.half();
        c.take(2);
        let pins = c.records(count, 24);
        of.gates.push(logic::Gate { pins: pins.iter().map(pin).collect(), ..logic::Gate::default() });
    }
    // Names of pins and drawings have never been seen, so where they are is not known.
    let is_plain = of.gates.iter().flat_map(|g| &g.pins).all(|p| p.kind.is_ascii_uppercase());
    let names = c.records(footprints, NAME);
    if c.is_done() && is_plain {
        of.footprints = names.iter().map(|r| r.text(0, NAME)).filter(|n| !n.is_empty()).collect();
        return (Kind { of, names: Vec::new() }, true);
    }
    of.gates.clear();
    // They are last in all files at hand.
    let from = data.len().saturating_sub(NAME * footprints.min(16));
    let names = data[from..].chunks(NAME).map(|r| Record(r).text(0, NAME));
    let is_name = |n: &String| !n.is_empty() && n.chars().all(|c| !c.is_control());
    of.footprints = names.filter(is_name).collect();
    (Kind { of, names: Vec::new() }, false)
}

fn pin(r: &Record) -> logic::GatePin {
    logic::GatePin {
        number: r.text(8, 16),
        swap: half(*r, 4),
        kind: char::from(r.byte(7)),
        name: String::new(),
    }
}

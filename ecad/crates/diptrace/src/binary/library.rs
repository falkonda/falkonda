//! Libraries: parts with their patterns (`.eli`) and patterns alone (`.lib`).

use super::board::{Pad, SHAPE};
use super::bytes::{Bytes, Row};
use super::schematic::{Drawn, Pattern, drawing};

/// A part of a component, as it is drawn on a sheet.
#[derive(Debug, Default)]
pub struct Part {
    pub row: Row,
    /// Two pads each that are one inside of the part, by their numbers in the file.
    pub joined: Vec<Row>,
    pub pattern: Pattern,
    pub other_names: Vec<Row>,
    pub pins: Vec<Row>,
    pub shapes: Vec<Drawn>,
    pub fields: Vec<Row>,
    pub spice: Row,
    /// Data sheet and maker.
    pub source: Row,
}

#[derive(Debug, Default)]
pub struct Parts {
    pub version: i64,
    /// The parts of each component.
    pub all: Vec<Vec<Part>>,
}

/// What pads have since version 21 of libraries: an order of openings in the mask and the paste.
#[derive(Debug, Default)]
pub struct More {
    /// Roundness of corners, angle and the offset of the copper.
    pub form: Row,
    /// Where the metal of the part is, with its corners.
    pub terminals: Vec<(Row, Vec<Row>)>,
    pub paste: [Vec<Row>; 2],
}

#[derive(Debug, Default)]
pub struct Alone {
    pub pattern: Pattern,
    /// Letters before the number, and what stands in the place of a value.
    pub about: Row,
    /// Descriptions and maker, of newer libraries.
    pub notes: Row,
    pub more: Vec<More>,
    /// The texts and their places, of newer libraries.
    pub shapes: Vec<(Row, Vec<Row>, Row, Vec<Row>)>,
    pub link: Row,
}

#[derive(Debug, Default)]
pub struct Patterns {
    pub version: i64,
    pub all: Vec<Alone>,
}

const HOLE: &str = "b r4 b";
const DIMENSION: &str = "b2 i10 r7 i b s i r2 b r i2 s";

fn categories(b: &mut Bytes) -> Option<()> {
    b.many(|b| {
        b.row("s i")?;
        b.many(|b| {
            b.row("s i")?;
            b.rows("s i")
        })
    })?;
    Some(())
}

fn category(b: &mut Bytes) -> Option<Vec<Row>> {
    b.row("s i")?;
    b.rows("s2 i2")
}

pub fn parts(b: &mut Bytes) -> Option<Parts> {
    let version = b.int()?;
    b.wide = version >= 21;
    b.row("s2")?;
    categories(b)?;
    b.rows("s")?;
    let all = b.many(|b| b.many(|b| part(b, version)))?;
    Some(Parts { version, all })
}

fn part(b: &mut Bytes, version: i64) -> Option<Part> {
    let new = version >= 26;
    let row = b.row("b i s i4 r2 s3 b")?;
    let joined = b.rows("i2")?;
    let mut pattern = Pattern { row: b.row("i b4 i2 r2 b r b i r4 i b r2 i")?, name: b.row("s r4")?, ..Pattern::default() };
    b.rows("r2")?;
    pattern.pads = b.many(|b| {
        let row = b.row("b i r2 s2 r4 i b i b")?;
        let corners = b.rows("r2")?;
        Some(Pad { row, corners, spokes: Vec::new(), end: b.row(if new { "b2 i4 r2" } else { "b6 r2" })? })
    })?;
    pattern.shapes = b.many(|b| Some((b.row(SHAPE)?, b.rows("r2")?)))?;
    pattern.holes = b.rows(HOLE)?;
    pattern.dimensions = b.rows(DIMENSION)?;
    b.many(|b| {
        b.row("b i")?;
        b.list(3, |b| b.rows("i"))
    })?;
    pattern.fields = b.rows("s2 i")?;
    pattern.model = b.row("s r9 b2 i2")?;
    category(b)?;
    let other_names = b.rows("s")?;
    let pins = b.rows(if new { "b i3 r3 s2 b r4 i b s i r3" } else { "b i3 r3 s2 b r4 i b s i r2" })?;
    let shapes = drawing(b)?;
    b.many(|b| {
        b.row("b i")?;
        b.list(2, |b| b.rows("i"))
    })?;
    let fields = b.rows("s2 i")?;
    let spice = b.row("i s")?;
    b.rows("s")?;
    b.int()?;
    b.rows("b")?;
    let source = b.row("s2")?;
    category(b)?;
    Some(Part { row, joined, pattern, other_names, pins, shapes, fields, spice, source })
}

pub fn patterns(b: &mut Bytes) -> Option<Patterns> {
    let version = b.int()?;
    b.wide = version >= 18;
    let head = b.row("i s2")?;
    categories(b)?;
    let all = b.list(head.int(0), |b| alone(b, version))?;
    Some(Patterns { version, all })
}

fn more(b: &mut Bytes) -> Option<More> {
    let terminals = b.many(|b| Some((b.row("i r6")?, b.rows("r2")?)))?;
    b.row("r4")?;
    let paste = [b.rows("r4")?, b.rows("r4")?];
    Some(More { form: Row::default(), terminals, paste })
}

fn alone(b: &mut Bytes, version: i64) -> Option<Alone> {
    let new = version >= 21;
    let mut out = Alone::default();
    let row = b.row("b4 r4 b r b i4 r2 i b r2 i")?;
    b.rows("r2")?;
    if new {
        // Those of the pad that new ones begin as.
        b.row("r3")?;
        more(b)?;
        b.row("i4 r2")?;
    }
    let p = &mut out.pattern;
    p.pads = b.many(|b| {
        let mut row = b.row(if new { "i r2" } else { "i r2 b" })?;
        // Older ones know pads that are turned by a quarter.
        let turned = if new { super::bytes::Value::Flag(false) } else { row.0.pop()? };
        row.0.insert(0, turned);
        row.0.extend(b.row("s2 r4 i b i b")?.0);
        let corners = b.rows("r2")?;
        let end = b.row(if version >= 19 { "b2 i4 r2" } else { "b6 r2" })?;
        if new {
            let form = b.row("i r4")?;
            out.more.push(More { form: Row(form.0[1..].to_vec()), ..more(b)? });
        }
        Some(Pad { row, corners, spokes: Vec::new(), end })
    })?;
    if new {
        out.shapes = b.many(|b| {
            let shape = b.row("i b i s b i r2 i r")?;
            let points = b.rows("r2")?;
            let end = b.row("r i3 r")?;
            let texts = b.rows("s")?;
            b.row("b i")?;
            Some((shape, points, end, texts))
        })?;
    } else {
        p.shapes = b.many(|b| Some((b.row(SHAPE)?, b.rows("r2")?)))?;
    }
    p.holes = b.rows(if new { "b r4 b i" } else { HOLE })?;
    p.dimensions = b.rows(if new { "b2 i10 r7 i b s i r2 b r i2 s i" } else { DIMENSION })?;
    p.name = b.row("s")?;
    out.about = b.row("s2 r2")?;
    if new {
        out.notes = b.row("b2 i2 s3 b2 s")?;
        b.rows("b i r2")?;
    } else {
        b.many(|b| {
            b.row("b i")?;
            b.list(4, |b| b.rows("i"))
        })?;
    }
    p.fields = b.rows("s2 i")?;
    p.model = b.row(if version >= 24 { "s r9 b s b" } else { "s r9 b2" })?;
    p.row = row;
    out.link = match version {
        22.. => {
            b.row("i r3 c i b i")?;
            b.row("s")?
        }
        21 => {
            b.row("i r3 c i2")?;
            b.row("s")?
        }
        _ => {
            b.row("i2")?;
            b.row("s")?
        }
    };
    category(b)?;
    b.rows("s")?;
    b.rows("b")?;
    if version >= 23 {
        b.row("b10")?;
    }
    Some(out)
}

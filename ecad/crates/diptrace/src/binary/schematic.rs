//! A schematic file, `.dch`, as the rows in which it is written. What the values mean is in
//! `schematic/`.

use super::board::{Block, Pad, SHAPE, blocks};
use super::bytes::{Bytes, Row};

/// The first version with two bytes for each letter.
const WIDE: i64 = 33;

/// A shape with its points and how a text stands.
pub type Drawn = (Row, Vec<Row>, Row);

#[derive(Debug, Default)]
pub struct Schematic {
    pub version: i64,
    /// Grid, the sheet that is shown, and two switches.
    pub head: Row,
    /// Name and kind of each sheet.
    pub sheets: Vec<Row>,
    pub settings: Row,
    pub classes: Vec<Row>,
    pub parts: Vec<Part>,
    /// The ends of buses that lead to other sheets.
    pub connectors: Vec<Row>,
    pub shapes: Vec<Drawn>,
    pub nets: Vec<Net>,
    pub buses: Vec<Bus>,
    pub pages: Vec<Page>,
    pub tables: Vec<Table>,
    /// Among others: whether title blocks, the edge of the sheet and its zones are shown.
    pub shown: Row,
    pub end: usize,
}

#[derive(Debug, Default)]
pub struct Part {
    pub row: Row,
    /// Own fields: name, text, kind.
    pub fields: Vec<Row>,
    pub source: Row,
    pub spice: Vec<Row>,
    pub sheet_of_data: Row,
    pub pins: Vec<Row>,
    pub shapes: Vec<Drawn>,
    /// Two pads each that are one inside of the part, by their numbers in the file.
    pub joined: Vec<Row>,
    pub pattern: Pattern,
}

#[derive(Debug, Default)]
pub struct Pattern {
    pub row: Row,
    pub name: Row,
    pub fields: Vec<Row>,
    pub pads: Vec<Pad>,
    pub shapes: Vec<(Row, Vec<Row>)>,
    pub holes: Vec<Row>,
    pub dimensions: Vec<Row>,
    pub model: Row,
}

#[derive(Debug, Default)]
pub struct Net {
    pub row: Row,
    /// Part and pin, by their places in the lists.
    pub pins: Vec<Row>,
    pub wires: Vec<(Row, Vec<Row>)>,
}

#[derive(Debug, Default)]
pub struct Bus {
    pub row: Row,
    pub nets: Vec<Row>,
    pub wires: Vec<(Row, Vec<Row>)>,
}

#[derive(Debug, Default)]
pub struct Page {
    /// Where it is, its size and margins.
    pub row: Row,
    pub blocks: Vec<Block>,
    pub zones: Row,
}

#[derive(Debug, Default)]
pub struct Table {
    pub row: Row,
    pub columns: Vec<Row>,
    pub rows: Vec<Row>,
    pub cells: Vec<Row>,
    pub end: Row,
}

pub fn read(b: &mut Bytes) -> Option<Schematic> {
    let mut out = Schematic { version: b.int()?, ..Schematic::default() };
    b.wide = out.version >= WIDE;
    out.head = b.row("r i3")?;
    out.sheets = b.rows("s i")?;
    out.settings = b.row("i5 b r2 s2 b r2")?;
    out.classes = b.rows("s i r2 i")?;
    out.parts = b.many(part)?;
    out.connectors = b.rows("b3 r2 i5 s b")?;
    out.shapes =
        b.many(|b| Some((b.row("b2 i3 c3 i3 r s2 i")?, b.rows("r2")?, b.row("i2 b2 r2")?)))?;
    out.nets = b.many(|b| {
        let (row, pins) = (b.row("b4 i4 s r2 i b")?, b.rows("i2")?);
        let wires = b.many(|b| {
            let wire = (b.row("i12 b")?, b.rows("r2 i")?);
            b.row("b i b i")?;
            Some(wire)
        })?;
        b.row("b2 c")?;
        Some(Net { row, pins, wires })
    })?;
    out.buses = b.many(|b| {
        let (row, nets) = (b.row("b2 i5 s")?, b.rows("i")?);
        let wires = b.many(|b| {
            let wire = (b.row("i12")?, b.rows("r2 i")?);
            b.row("b i")?;
            Some(wire)
        })?;
        b.row("b")?;
        b.rows("i")?;
        Some(Bus { row, nets, wires })
    })?;
    b.rows("b2 i r2")?;
    out.pages = b.many(|b| {
        Some(Page { row: b.row("r6")?, blocks: blocks(b)?, zones: b.row("b i3 s i b r2 i2 r2 i")? })
    })?;
    out.tables = b.many(|b| {
        let row = b.row("b2 i6 c r6 s2")?;
        let (columns, rows) = (b.rows("r")?, b.rows("r")?);
        let count = i64::try_from(columns.len().checked_mul(rows.len())?).ok()?;
        let cells = b.list(count, |b| b.row("b i3 c s2 r4 b r2"))?;
        Some(Table { row, columns, rows, cells, end: b.row("b2 r2 b")? })
    })?;
    out.end = b.at;
    // Newer files say more, and the reader for that can fail without a loss of the drawing.
    out.shown = b.row("r b c i2 b9").unwrap_or_default();
    Some(out)
}

/// The drawing of a symbol.
pub fn drawing(b: &mut Bytes) -> Option<Vec<Drawn>> {
    b.many(|b| Some((b.row("b i3 c i s2 r")?, b.rows("r2")?, b.row("b2 r2")?)))
}

fn part(b: &mut Bytes) -> Option<Part> {
    let row = b.row("b2 i7 r4 s5 i2 b i2 s2 b i3 r4 s i")?;
    let fields = b.rows("s2 i")?;
    let source = b.row("i2 b r s i")?;
    let spice = b.rows("s")?;
    let sheet_of_data = b.row("s2 b2")?;
    let pins = b.rows("b i4 r3 s2 b2 r4 i b2 s b i r2")?;
    let shapes = drawing(b)?;
    let joined = b.rows("i2")?;
    let pattern = Pattern {
        row: b.row("i b4 i2 r2 b r b i r4 i b r2 i")?,
        name: b.row("s r4 b")?,
        fields: b.rows("s2 i")?,
        pads: {
            b.rows("r2")?;
            b.many(|b| {
                Some(Pad {
                    row: b.row("b i r2 s2 r4 i b i b")?,
                    corners: b.rows("r2")?,
                    spokes: Vec::new(),
                    end: b.row("b6 r2")?,
                })
            })?
        },
        shapes: b.many(|b| Some((b.row(SHAPE)?, b.rows("r2")?)))?,
        holes: b.rows("b r4 b")?,
        dimensions: b.rows("b2 i10 r7 i b s i r2 b r i2 s")?,
        model: b.row("s r9 b2")?,
    };
    Some(Part { row, fields, source, spice, sheet_of_data, pins, shapes, joined, pattern })
}

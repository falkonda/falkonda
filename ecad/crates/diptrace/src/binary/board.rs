//! A board file, `.dip`, as the rows in which it is written. What the values mean is in
//! `design/board.rs`.

use super::bytes::{Bytes, Row};

/// A shape of a pattern.
pub const SHAPE: &str = "i r6 b i s s b i r2 i2 r";

/// The first version with two bytes for each letter.
const WIDE: i64 = 39;

#[derive(Debug, Default)]
pub struct Board {
    pub version: i64,
    /// Origin and grid.
    pub head: Row,
    pub outline: Vec<Row>,
    pub layers: Vec<Row>,
    pub settings: Row,
    /// Layers without copper that the owner made.
    pub more_layers: Vec<Row>,
    pub vias: Vec<Row>,
    pub classes: Vec<Class>,
    pub parts: Vec<Part>,
    pub nets: Vec<Net>,
    pub shapes: Vec<Shape>,
    pub sheet: Row,
    pub blocks: Vec<Block>,
    pub pours: Vec<Pour>,
    /// Where the part that is read ends.
    pub end: usize,
}

#[derive(Debug, Default)]
pub struct Class {
    pub row: Row,
    /// Widths and clearances, one for all layers or one each.
    pub layers: Vec<Row>,
    pub vias: Vec<Row>,
    /// Whether tracks may run on each layer. Empty for all of them.
    pub allowed: Vec<Row>,
}

#[derive(Debug, Default)]
pub struct Part {
    pub row: Row,
    /// Own fields: name, text, kind.
    pub fields: Vec<Row>,
    pub source: Row,
    pub place: Row,
    pub pads: Vec<Pad>,
    pub shapes: Vec<(Row, Vec<Row>)>,
    pub holes: Vec<Row>,
    pub dimensions: Vec<Row>,
    pub model: Row,
}

#[derive(Debug, Default)]
pub struct Pad {
    pub row: Row,
    pub corners: Vec<Row>,
    pub spokes: Vec<Row>,
    pub end: Row,
}

#[derive(Debug, Default)]
pub struct Net {
    pub row: Row,
    pub pads: Vec<Row>,
    pub traces: Vec<(Row, Vec<Row>)>,
}

#[derive(Debug, Default)]
pub struct Shape {
    pub row: Row,
    pub points: Vec<Row>,
    pub text: Row,
}

/// The table in a corner of the sheet, with who drew it and when.
#[derive(Debug, Default)]
pub struct Block {
    pub row: Row,
    pub sizes: Vec<Row>,
    pub cells: Vec<Row>,
    pub texts: Vec<Row>,
}

#[derive(Debug, Default)]
pub struct Pour {
    pub row: Row,
    pub outline: Vec<Row>,
    /// The lines the copper is drawn with.
    pub lines: Vec<Row>,
    pub regions: Vec<(Vec<Row>, i64)>,
    pub width: Row,
    pub spokes: Vec<Row>,
    pub tail: Row,
}

pub fn read(b: &mut Bytes) -> Option<Board> {
    let mut board = Board { version: b.int()?, ..Board::default() };
    b.wide = board.version >= WIDE;
    board.head = b.row("r i2 s b r4")?;
    board.outline = b.rows("r2 b")?;
    b.row("b i2 r2 b r4 b3")?;
    board.layers = b.rows("b i c s i3 r b")?;
    board.settings = b.row("i6 s r2 b r2 b5 s2 b")?;
    // Layers without copper: name, color, two numbers.
    board.more_layers = b.rows("s c i2")?;
    b.int()?;
    board.vias = b.rows("s b r2 i2")?;
    board.classes = b.many(|b| {
        let row = b.row("s i b4")?;
        let layers = b.rows("r25")?;
        b.row("r2")?;
        let vias = b.rows("i")?;
        b.row("b4 i2 r3")?;
        // The layers its nets may use, if not all.
        let allowed = b.rows("b")?;
        b.int()?;
        Some(Class { row, layers, vias, allowed })
    })?;
    b.row("b i")?;
    board.parts = b.many(part)?;
    b.rows("b r4 i4 b")?;
    board.nets = b.many(|b| {
        Some(Net {
            row: b.row("b2 i5 r2 s r2 b8 i")?,
            pads: b.rows("i2")?,
            traces: b.many(|b| Some((b.row("i6 k2 b3 i2")?, b.rows("r2 i2 r2 b i b i r i2 b")?)))?,
        })
    })?;
    board.shapes = b.many(|b| {
        Some(Shape {
            row: b.row("b2 i b i6 c3 r")?,
            points: b.rows("r2")?,
            text: b.row("s2 b i b r2 i b")?,
        })
    })?;
    b.rows("b3 i r2")?;
    board.sheet = b.row("r6")?;
    board.blocks = blocks(b)?;
    b.row("b i3 s i b r3 i")?;
    board.pours = b.many(|b| {
        Some(Pour {
            row: b.row("b3 r3 i3")?,
            outline: b.rows("r2")?,
            lines: b.rows("r4 i")?,
            regions: b.many(|b| Some((b.rows("r2")?, b.int()?)))?,
            width: b.row("i2 r2")?,
            spokes: b.rows("r5 i")?,
            tail: b.row("b4 r b3 i b2 i r b2 i")?,
        })
    })?;
    board.end = b.at;
    Some(board)
}

fn part(b: &mut Bytes) -> Option<Part> {
    let row = b.row("b2 i7 b i4 r4 b i b i r2 b2")?;
    let fields = b.rows("s2 i")?;
    let source = b.row("i2 r b s i")?;
    b.rows("r2")?;
    let place = b.row("b4 r4 b r b2 i2 s r6 i2 s4")?;
    let pads = b.many(|b| {
        Some(Pad {
            row: b.row("b i2 r2 s2 r4 i b i b")?,
            corners: b.rows("r2")?,
            spokes: {
                b.row("b i2")?;
                b.rows("i3 r")?
            },
            end: b.row("b5 r2 b")?,
        })
    })?;
    let shapes = b.many(|b| Some((b.row(SHAPE)?, b.rows("r2")?)))?;
    let holes = b.rows("b r4 b")?;
    let dimensions = b.rows("b2 i10 r7 i b s i r2 b r i2 s")?;
    let model = b.row("s r9 b2")?;
    Some(Part { row, fields, source, place, pads, shapes, holes, dimensions, model })
}

/// The six tables for the corners of a sheet.
pub fn blocks(b: &mut Bytes) -> Option<Vec<Block>> {
    (0..6)
        .map(|_| {
            let row = b.row("s r2 i2")?;
            Some(Block {
                sizes: b.list(row.int(3).checked_add(row.int(4))?, |b| b.row("r"))?,
                cells: b.list(row.int(3).checked_mul(row.int(4))?, |b| b.row("i b4"))?,
                texts: b.rows("b i3 b3 s2 r4 b r2")?,
                row,
            })
        })
        .collect()
}

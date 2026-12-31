//! The end of a board file. Each version of DipTrace adds to it, so what is needed is looked for
//! and not read in a row.

use super::board::Board;
use super::bytes::{Bytes, Row};

#[derive(Debug, Default)]
pub struct Details {
    pub dimensions: Vec<Row>,
    /// Usual widths of lines.
    pub widths: Row,
    pub clearances: Vec<Row>,
    pub sizes: Vec<Row>,
    /// Number of the copper layer or -1, name, kind, whether the thickness is given, thickness,
    /// constant, width of tracks.
    pub stack: Vec<Row>,
    /// For each part: width, height and angle of what is not turned yet. Empty if the file has
    /// none or if it can't be found.
    pub turns: Vec<Row>,
    /// For each part its pads, with those that are none.
    pub pads: Vec<Vec<PadDetail>>,
}

#[derive(Debug, Default)]
pub struct PadDetail {
    /// Roundness of corners, angle and the offset of the copper.
    pub row: Row,
    pub terminals: usize,
}

/// The first version with parts turned by any angle, and pads with more than a size.
const TURNED: i64 = 47;

pub fn read(b: &mut Bytes, board: &Board) -> Details {
    let mut out = Details::default();
    b.at = board.end;
    if usual(b, &mut out).is_none() {
        b.at = board.end;
    }
    let from = b.at;
    out.stack = find(b, from, |b| stack(b, board.layers.len() as i64)).unwrap_or_default();
    if board.version >= TURNED {
        let at = b.at.max(from);
        if let Some((turns, pads)) = parts(b, at, board) {
            (out.turns, out.pads) = (turns, pads);
        }
    }
    out
}

fn usual(b: &mut Bytes, out: &mut Details) -> Option<()> {
    let dimensions = b.rows("b3 i10 r7 i b s i r2 b r i2 b2 i b i")?;
    b.row("r b r b2 c b8 i2 b")?;
    let widths = b.row("r4")?;
    b.row("b3 i r5 i r2 s b8")?;
    let clearances = b.rows("r42")?;
    let sizes = b.rows("r6")?;
    (out.dimensions, out.widths, out.clearances, out.sizes) = (dimensions, widths, clearances, sizes);
    Some(())
}

/// The first place where `read` finds what it wants. Leaves off behind it.
fn find<T>(b: &mut Bytes, from: usize, read: impl Fn(&mut Bytes) -> Option<T>) -> Option<T> {
    for at in from..b.data.len() {
        b.at = at;
        if let Some(found) = read(b) {
            return Some(found);
        }
    }
    b.at = from;
    None
}

fn stack(b: &mut Bytes, copper: i64) -> Option<Vec<Row>> {
    let count = b.int().filter(|n| (copper..=4 * copper + 8).contains(n))?;
    let mut next = 0;
    let all = b.list(count, |b| {
        let copper = b.int()?;
        if copper != -1 {
            (copper == next).then_some(())?;
            next += 1;
        }
        let mut row = Row(vec![super::bytes::Value::Int(copper)]);
        row.0.extend(b.row("s i b r3")?.0);
        ((0..=2).contains(&row.int(2)) && row.int(4) >= 0 && (row.int(2) == 2) == (copper == -1)).then_some(row)
    })?;
    (next == copper && copper > 0).then_some(all)
}

/// A length that a pad can have.
fn is_near(v: i64) -> bool {
    v.abs() < 9_000_000
}

fn pad(b: &mut Bytes) -> Option<PadDetail> {
    let kinds = b.row("i2")?;
    ((-1..4).contains(&kinds.int(0)) && (-1..4).contains(&kinds.int(1))).then_some(())?;
    let row = b.row("r4")?;
    ((-10_000..=1_000_000).contains(&row.int(0)) && row.int(1).abs() < 63_000).then_some(())?;
    (is_near(row.int(2)) && is_near(row.int(3))).then_some(())?;
    let count = b.int().filter(|n| (0..1_000).contains(n))?;
    let terminals = b.list(count, |b| {
        b.row("i r6")?;
        b.rows("r2")
    })?;
    // How much of the pad the paste covers.
    let paste = b.row("r4")?;
    ((0..=1_000_000).contains(&paste.int(0)) && (1..4).all(|i| (0..9_000_000).contains(&paste.int(i)))).then_some(())?;
    b.rows("r4")?;
    b.rows("r4")?;
    Some(PadDetail { row, terminals: terminals.len() })
}

type Parts = (Vec<Row>, Vec<Vec<PadDetail>>);

/// What is said about each part: how it is turned, a while later its pads.
fn parts(b: &mut Bytes, from: usize, board: &Board) -> Option<Parts> {
    let mut out = Parts::default();
    let mut at = from;
    for p in &board.parts {
        let (w, h) = (p.place.int(15), p.place.int(16));
        let turn = find(b, at, |b| {
            let row = b.row("r3 b2 i3 b6")?;
            let size = (row.int(0), row.int(1));
            let is_it = (size == (w, h) || size == (h, w)) && (0..63_000).contains(&row.int(2));
            is_it.then_some(row)
        })?;
        let count = p.pads.len() as i64;
        let start = b.at;
        let pads = find(b, start, |b| b.list(count, pad))?;
        // Those of another part would be further away than this.
        (b.at < start + 4_000 + 4_000 * p.pads.len()).then_some(())?;
        at = b.at;
        out.0.push(turn);
        out.1.push(pads);
    }
    Some(out)
}

//! Pin headers and the sockets for them, with a pitch of 2.54 mm and leads through the board.
//!
//! Pins of 0.64 mm square, holes of 1.0 mm: Harwin M20. Würth 613 xxx 110 21 has the angled ones: the
//! plastic begins 1.5 mm after the last row, is 2.54 mm deep, and the pins stand out by 6 mm.

use crate::draw::{Page, Point, mm};
use std::fmt::Write;

const PITCH: f64 = 2.54;
const HALF: f64 = PITCH / 2.0;
const PIN: f64 = 0.64;
const HOLE: f64 = 1.0;
/// Leaves a ring of 0.35 mm, and 0.84 mm between two pads.
const PAD: f64 = 1.7;
/// Around connectors, so that a hand can get at them.
const ROOM: f64 = 0.5;
/// From the last row to the plastic of an angled one, how deep that is, and the free pins.
const ANGLED: [f64; 3] = [1.5, 2.54, 6.0];
/// A socket is a little longer than its row, by 2.94 mm in all: Harwin M20-782.
const END: f64 = 1.47;
const LONGEST: u32 = 40;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Upright,
    Angled,
    Socket,
}

pub(crate) fn headers() -> Vec<(String, String)> {
    all(&[Kind::Upright, Kind::Angled])
}

pub(crate) fn sockets() -> Vec<(String, String)> {
    all(&[Kind::Socket])
}

fn all(kinds: &[Kind]) -> Vec<(String, String)> {
    let each = kinds.iter().flat_map(|&k| [1, 2].map(|columns| (k, columns)));
    each.flat_map(|(k, columns)| (1..=LONGEST).map(move |rows| file(k, columns, rows))).collect()
}

fn file(kind: Kind, columns: u32, rows: u32) -> (String, String) {
    let (what, way, about) = match kind {
        Kind::Upright => ("PinHeader", "Vertical", "Pin header, upright"),
        Kind::Angled => ("PinHeader", "Horizontal", "Pin header, angled, pins of 6 mm"),
        Kind::Socket => ("PinSocket", "Vertical", "Socket for a pin header, upright"),
    };
    let name = format!("{what}_{columns}x{rows:02}_P{PITCH}mm_{way}");
    // Seen from above, a socket has its second column at the other side: so pin 1 meets pin 1 when a
    // board with a header is put on it from above.
    let side = if kind == Kind::Socket { -1.0 } else { 1.0 };
    let last = (columns - 1) as f64 * PITCH;
    let down = (rows - 1) as f64 * PITCH;
    // The plastic, from its upper left corner to its lower right one.
    let (from, to): (Point, Point) = match kind {
        Kind::Angled => {
            let x = last + ANGLED[0];
            ((x, -HALF), (x + ANGLED[1], down + HALF))
        }
        Kind::Upright => ((-HALF, -HALF), (last + HALF, down + HALF)),
        Kind::Socket => ((-last - HALF, -END), (HALF, down + END)),
    };
    let left = if kind == Kind::Angled { -HALF } else { from.0 };
    let right = if kind == Kind::Angled { to.0 + ANGLED[2] } else { to.0 };
    let (top, bottom) = (from.1 - ROOM, to.1 + ROOM);
    let about = format!("{about}, {columns} x {rows}, pitch {PITCH} mm, through the board");
    let tags = if kind == Kind::Socket { "pin socket strip" } else { "pin header strip" };
    let mut page = Page::part(&name, &about, tags, (from.0 + to.0) / 2.0, [top, bottom]);

    // The plastic, with a corner cut off at the first pin.
    let cut = HALF / 2.0;
    let mark = if kind == Kind::Socket { to.0 } else { from.0 };
    let inner = if kind == Kind::Socket { to.0 - cut } else { from.0 + cut };
    let other = if kind == Kind::Socket { from.0 } else { to.0 };
    let shape =
        [(inner, from.1), (other, from.1), (other, to.1), (mark, to.1), (mark, from.1 + cut)];
    page.shape(&shape, 0.1, "F.Fab");
    // The printed line lies just outside of it. Another one beside the first pin tells where that is.
    let off = 0.11;
    let (l, h) = ((from.0 - off, from.1 - off), (to.0 + off, to.1 + off));
    page.shape(&[l, (h.0, l.1), h, (l.0, h.1)], 0.12, "F.SilkS");
    let beside = if kind == Kind::Socket { h.0 + 0.24 } else { left - off - 0.24 };
    page.line((beside, -HALF), (beside, HALF), 0.12, "F.SilkS");
    if kind == Kind::Angled {
        let half = PIN / 2.0;
        for row in 0..rows {
            let y = row as f64 * PITCH;
            let end = [(to.0, y - half), (right, y - half), (right, y + half), (to.0, y + half)];
            page.shape(&end, 0.1, "F.Fab");
            let (a, b) = (h.0, right + off);
            let (u, d) = (y - half - off, y + half + off);
            page.line((a, u), (b, u), 0.12, "F.SilkS");
            page.line((b, u), (b, d), 0.12, "F.SilkS");
            page.line((b, d), (a, d), 0.12, "F.SilkS");
        }
    }
    let (l, h) = ((left - ROOM, top), (right + ROOM, bottom));
    page.shape(&[l, (h.0, l.1), h, (l.0, h.1)], 0.05, "F.CrtYd");

    let mut text = String::new();
    for i in 0..columns * rows {
        let (x, y) = (side * (i % columns) as f64 * PITCH, (i / columns) as f64 * PITCH);
        let shape = if i == 0 { "rect" } else { "circle" };
        let _ = write!(
            text,
            "(pad \"{}\" thru_hole {shape} (at {} {}) (size {PAD} {PAD}) (drill {}) \
             (layers \"*.Cu\" \"*.Mask\") (remove_unused_layers no))",
            i + 1,
            mm(x),
            mm(y),
            mm(HOLE)
        );
    }
    // Where KiCad and this program have the 3D body.
    let _ = write!(
        text,
        "(model \"${{KICAD10_3DMODEL_DIR}}/Connector_{what}_{PITCH}mm.3dshapes/{name}.step\" \
         (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
    );
    page.add(&text);
    (name, page.write())
}

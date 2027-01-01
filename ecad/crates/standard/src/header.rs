//! Pin headers and the sockets for them, with leads through the board.
//!
//! - 2.54 mm: pins of 0.64 mm square, holes of 1.0 mm: Harwin M20. Würth 613 xxx 110 21 has the angled ones:
//!   the plastic begins 1.5 mm after the last row, is 2.54 mm deep, and the pins stand out by 6 mm.
//! - 2.00 mm: pins of 0.5 mm, holes of 0.8 mm, plastic of 2 mm for each row: Adam Tech 2PH, Würth WR-PHD.
//! - 1.27 mm, two rows: pins of 0.4 mm, holes of 0.65 mm, for sockets 0.7 mm: Harwin M50, whose sockets
//!   are 0.5 mm longer than n times the pitch. Plastic 3.4 mm wide, sockets 3.0 mm: Würth 622 xxx 211 21
//!   and 622 xxx 218 21. One row has plastic of up to 2.5 mm: GCT BD020 and
//!   Connfly; that of Adam Tech HPH1 is 2.1 mm.
//! - 1.00 mm: pins of 0.3 mm, holes of 0.5 mm, plastic of 1.3 mm for one row and 2.3 mm for two: GCT BC020,
//!   BC025 and BC035, Chip Quik HDR100MET40M. Sockets with one row: GCT BC065, plastic of 1.5 mm that begins
//!   0.46 mm beside the row and is 0.5 mm longer than n times the pitch.
//! - Sockets of 2.54 mm, angled: plastic 8.5 mm deep, 1.5 to 1.6 mm behind the row: Sullins PPPC-LGBN, Platan
//!   PBS-R. Those of 2.00 mm: 6.35 mm deep, Würth 621 1xx 284 621, and as far behind the row as headers are.
//! - Sockets of 2.00 mm: holes of 0.8 mm, 2.6 mm longer than from the first pin to the last: GCT BF085. Plastic of
//!   2 mm for each row: Platan PBS2 and PBD2. Sockets of 1.27 mm with one row are 2.54 mm wide: Platan PBS1.27.
//! - 2.00 mm, angled: the plastic begins 1.5 mm after the last row, is 2 mm deep, and the pins stand out by
//!   4 mm: TE 2823090, Adam Tech 2PH1R (3.9 mm).
//! - 1.27 mm, angled: the front of the plastic is 1.5 mm from the last row, the plastic 1 mm deep, and the pins
//!   stand out by 4 mm: Harwin M50-390 and M50-393.

use crate::draw::{Page, Point, mm};
use std::fmt::Write;

struct Grid {
    pitch: f64,
    pin: f64,
    /// Of the holes for headers and for sockets.
    hole: [f64; 2],
    pad: f64,
    /// How wide the plastic is that stands on one row, and on two. `None` where no source tells.
    header: [Option<f64>; 2],
    socket: [Option<f64>; 2],
    /// A socket is so much longer than its row, at each end.
    end: f64,
    /// The plastic of a socket with one row has its middle so far beside the row.
    aside: f64,
    /// Of angled ones: from the last row to the plastic, how deep that is, and the free pins.
    angled: [f64; 3],
    /// Of angled sockets: from the last row to the plastic, and how deep that is.
    lying: [f64; 2],
}

/// The pad leaves a ring of 0.35 mm, and 0.84 mm between two pads. A socket is 2.94 mm longer than its
/// row: Harwin M20-782.
const LARGE: Grid = Grid {
    pitch: 2.54,
    pin: 0.64,
    hole: [1.0, 1.0],
    pad: 1.7,
    header: [Some(2.54), Some(5.08)],
    socket: [Some(2.54), Some(5.08)],
    end: 1.47,
    aside: 0.0,
    angled: [1.5, 2.54, 6.0],
    lying: [1.52, 8.5],
};
/// A ring of 0.27 mm, and 0.65 mm between pads.
const MIDDLE: Grid = Grid {
    pitch: 2.0,
    pin: 0.5,
    hole: [0.8, 0.8],
    pad: 1.35,
    header: [Some(2.0), Some(4.0)],
    socket: [Some(2.0), Some(4.0)],
    end: 1.3,
    aside: 0.0,
    angled: [1.5, 2.0, 4.0],
    lying: [1.5, 6.35],
};
/// A ring of 0.17 mm, for sockets 0.15 mm, and 0.27 mm between pads.
const SMALL: Grid = Grid {
    pitch: 1.27,
    pin: 0.4,
    hole: [0.65, 0.7],
    pad: 1.0,
    header: [Some(2.5), Some(3.4)],
    socket: [Some(2.54), Some(3.0)],
    end: 0.885,
    aside: 0.0,
    angled: [0.5, 1.0, 4.0],
    lying: [0.0; 2],
};
/// A ring of 0.17 mm, and 0.15 mm between pads.
const TINY: Grid = Grid {
    pitch: 1.0,
    pin: 0.3,
    hole: [0.5, 0.5],
    pad: 0.85,
    header: [Some(1.3), Some(2.3)],
    socket: [Some(1.5), None],
    end: 0.75,
    aside: -0.29,
    angled: [0.0; 3],
    lying: [0.0; 2],
};

/// Around connectors, so that a hand can get at them.
const ROOM: f64 = 0.5;
const LONGEST: u32 = 40;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Upright,
    Angled,
    Socket,
    AngledSocket,
}

impl Kind {
    fn is_socket(self) -> bool {
        matches!(self, Kind::Socket | Kind::AngledSocket)
    }
}

pub(crate) fn headers() -> Vec<(String, String)> {
    all(&LARGE, &[Kind::Upright, Kind::Angled])
}

pub(crate) fn sockets() -> Vec<(String, String)> {
    all(&LARGE, &[Kind::Socket, Kind::AngledSocket])
}

pub(crate) fn headers_2_00() -> Vec<(String, String)> {
    all(&MIDDLE, &[Kind::Upright, Kind::Angled])
}

pub(crate) fn headers_1_00() -> Vec<(String, String)> {
    all(&TINY, &[Kind::Upright])
}

pub(crate) fn headers_1_27() -> Vec<(String, String)> {
    all(&SMALL, &[Kind::Upright, Kind::Angled])
}

pub(crate) fn sockets_1_00() -> Vec<(String, String)> {
    all(&TINY, &[Kind::Socket])
}

pub(crate) fn sockets_2_00() -> Vec<(String, String)> {
    all(&MIDDLE, &[Kind::Socket, Kind::AngledSocket])
}

pub(crate) fn sockets_1_27() -> Vec<(String, String)> {
    all(&SMALL, &[Kind::Socket])
}

fn all(grid: &Grid, kinds: &[Kind]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for &kind in kinds {
        let widths = if kind.is_socket() { grid.socket } else { grid.header };
        for (columns, width) in [1, 2].into_iter().zip(widths) {
            let Some(width) = width else { continue };
            // There is no socket of 1.00 mm with a single contact.
            let least = if kind.is_socket() && grid.pitch == 1.0 { 2 } else { 1 };
            out.extend((least..=LONGEST).map(|rows| file(grid, kind, columns, rows, width)));
        }
    }
    out
}

/// `width` is that of the plastic, across the rows.
fn file(grid: &Grid, kind: Kind, columns: u32, rows: u32, width: f64) -> (String, String) {
    let &Grid { pitch, pin, pad, .. } = grid;
    let half = pitch / 2.0;
    let (what, way, about) = match kind {
        Kind::Upright => ("PinHeader", "Vertical", "Pin header, upright"),
        Kind::Angled => ("PinHeader", "Horizontal", "Pin header, angled"),
        Kind::Socket => ("PinSocket", "Vertical", "Socket for a pin header, upright"),
        Kind::AngledSocket => ("PinSocket", "Horizontal", "Socket for a pin header, angled"),
    };
    let name = format!("{what}_{columns}x{rows:02}_P{pitch:.2}mm_{way}");
    // Seen from above, a socket has its second column at the other side: so pin 1 meets pin 1 when a
    // board with a header is put on it from above.
    let side = if kind.is_socket() { -1.0 } else { 1.0 };
    let last = (columns - 1) as f64 * pitch;
    let down = (rows - 1) as f64 * pitch;
    // The plastic, from its upper left corner to its lower right one.
    let (from, to): (Point, Point) = match kind {
        Kind::Angled => {
            let x = last + grid.angled[0];
            ((x, -half), (x + grid.angled[1], down + half))
        }
        Kind::AngledSocket => {
            let x = -last - grid.lying[0];
            ((x - grid.lying[1], -half), (x, down + half))
        }
        Kind::Upright => {
            ((last / 2.0 - width / 2.0, -half), (last / 2.0 + width / 2.0, down + half))
        }
        Kind::Socket => {
            let middle = if columns == 1 { grid.aside } else { -last / 2.0 };
            ((middle - width / 2.0, -grid.end), (middle + width / 2.0, down + grid.end))
        }
    };
    let left = if kind == Kind::Angled { -half } else { from.0 };
    let right = if kind == Kind::Angled {
        to.0 + grid.angled[2]
    } else if kind == Kind::AngledSocket {
        half
    } else {
        to.0
    };
    let (top, bottom) = (from.1 - ROOM, to.1 + ROOM);
    let about = format!("{about}, {columns} x {rows}, pitch {pitch} mm, through the board");
    let about = match kind {
        Kind::Angled => format!("{about}, pins of {} mm", grid.angled[2]),
        _ => about,
    };
    let tags = if kind.is_socket() { "pin socket strip" } else { "pin header strip" };
    let mut page = Page::part(&name, &about, tags, (from.0 + to.0) / 2.0, [top, bottom]);

    // The plastic, with a corner cut off at the first pin.
    let cut = half / 2.0;
    let mark = if kind.is_socket() { to.0 } else { from.0 };
    let inner = if kind.is_socket() { to.0 - cut } else { from.0 + cut };
    let other = if kind.is_socket() { from.0 } else { to.0 };
    let shape =
        [(inner, from.1), (other, from.1), (other, to.1), (mark, to.1), (mark, from.1 + cut)];
    page.shape(&shape, 0.1, "F.Fab");
    // The printed line lies just outside of it. Another one beside the first pin tells where that is.
    let off = 0.11;
    let (l, h) = ((from.0 - off, from.1 - off), (to.0 + off, to.1 + off));
    page.shape(&[l, (h.0, l.1), h, (l.0, h.1)], 0.12, "F.SilkS");
    let beside = if kind.is_socket() { h.0.max(right) + 0.24 } else { left - off - 0.24 };
    page.line((beside, -half), (beside, half), 0.12, "F.SilkS");
    if kind == Kind::Angled {
        let half = pin / 2.0;
        for row in 0..rows {
            let y = row as f64 * pitch;
            let end = [(to.0, y - half), (right, y - half), (right, y + half), (to.0, y + half)];
            page.shape(&end, 0.1, "F.Fab");
            let (a, b) = (h.0, right + off);
            let (u, d) = (y - half - off, y + half + off);
            page.line((a, u), (b, u), 0.12, "F.SilkS");
            page.line((b, u), (b, d), 0.12, "F.SilkS");
            page.line((b, d), (a, d), 0.12, "F.SilkS");
        }
    }
    if kind == Kind::AngledSocket {
        for row in 0..rows {
            let (y, half) = (row as f64 * pitch, pin / 2.0);
            let leg = [(to.0, y - half), (half, y - half), (half, y + half), (to.0, y + half)];
            page.shape(&leg, 0.1, "F.Fab");
        }
    }
    let (l, h) = ((left - ROOM, top), (right + ROOM, bottom));
    page.shape(&[l, (h.0, l.1), h, (l.0, h.1)], 0.05, "F.CrtYd");

    let hole = grid.hole[usize::from(kind.is_socket())];
    let mut text = String::new();
    for i in 0..columns * rows {
        let (x, y) = (side * (i % columns) as f64 * pitch, (i / columns) as f64 * pitch);
        let shape = if i == 0 { "rect" } else { "circle" };
        let _ = write!(
            text,
            "(pad \"{}\" thru_hole {shape} (at {} {}) (size {pad} {pad}) (drill {}) \
             (layers \"*.Cu\" \"*.Mask\") (remove_unused_layers no))",
            i + 1,
            mm(x),
            mm(y),
            mm(hole)
        );
    }
    // Where KiCad and this program have the 3D body.
    let _ = write!(
        text,
        "(model \"${{KICAD10_3DMODEL_DIR}}/Connector_{what}_{pitch:.2}mm.3dshapes/{name}.step\" \
         (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
    );
    page.add(&text);
    (name, page.write())
}

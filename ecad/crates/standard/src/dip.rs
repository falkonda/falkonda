//! Chips with two rows of leads through the board, by JEDEC MS-001 (0.3 inches from row to row) and
//! MS-011 (0.6 inches). The sizes are those that Renesas prints from these, for lengths also Amkor. And
//! the sockets for them: Preci-Dip and Mill-Max, both series 110.

use crate::draw::{Page, ROOM, mm};
use std::fmt::Write;

const PITCH: f64 = 2.54;
/// Leads are at most 0.558 by 0.381 mm, which is 0.68 mm from corner to corner.
const HOLE: f64 = 0.8;
const PAD: f64 = 1.6;
/// Longer ones hold better, and are easier to solder by hand.
const LONG: f64 = 2.4;

struct Family {
    /// From row to row.
    between: f64,
    /// Of the body, across.
    width: [f64; 2],
    /// Pins, and how long the body is.
    lengths: &'static [(u32, [f64; 2])],
}

const FAMILIES: [Family; 2] = [
    Family {
        between: 7.62,
        width: [6.10, 7.11],
        lengths: &[
            (8, [9.01, 10.16]),
            (14, [18.66, 19.68]),
            (16, [18.66, 19.68]),
            (18, [22.35, 23.37]),
            (20, [24.89, 26.90]),
            (24, [31.24, 32.51]),
            (28, [34.20, 35.56]),
        ],
    },
    Family {
        between: 15.24,
        width: [12.32, 14.73],
        lengths: &[(24, [29.30, 32.70]), (28, [35.10, 39.70]), (40, [50.30, 53.20])],
    },
];

/// Rows apart, how wide a socket is, and how many contacts there are. It is 1.27 mm longer than its row
/// at each end, within 0.1 mm. The round tail of 0.51 mm goes through the hole of a lead.
const SOCKETS: [(f64, f64, &[u32]); 4] = [
    (7.62, 10.1, &[4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 28]),
    (10.16, 12.6, &[22, 24]),
    (15.24, 17.7, &[24, 28, 32, 40, 42, 48]),
    (22.86, 25.3, &[64]),
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (between, width, counts) in SOCKETS {
        for &pins in counts {
            let length = pins as f64 / 2.0 * PITCH;
            out.extend([false, true].map(|l| file(between, width, pins, length, l, true)));
        }
    }
    for family in &FAMILIES {
        for &(pins, length) in family.lengths {
            let (between, width) = (family.between, family.width[1]);
            // The largest one that there is, so that nothing is put too near.
            out.extend([false, true].map(|l| file(between, width, pins, length[1], l, false)));
        }
    }
    out
}

fn file(
    between: f64,
    width: f64,
    pins: u32,
    length: f64,
    is_long: bool,
    is_socket: bool,
) -> (String, String) {
    let socket = if is_socket { "_Socket" } else { "" };
    let model = format!("DIP-{pins}_W{between}mm{socket}");
    let name = if is_long { format!("{model}_LongPads") } else { model.clone() };
    let more = if is_long { ", long pads" } else { "" };
    let what = if is_socket { "Socket for a DIP" } else { "DIP" };
    let about = format!("{what}, {pins} leads through the board, rows {between} mm apart{more}");
    let rows = pins / 2;
    let down = (rows - 1) as f64 * PITCH;
    let middle = (between / 2.0, down / 2.0);
    // Half of the body.
    let half = (width / 2.0, length / 2.0);
    let long = if is_long { LONG } else { PAD };
    let end =
        ((middle.0 + long / 2.0).max(half.0) + ROOM, (middle.1 + PAD / 2.0).max(half.1) + ROOM);
    let ends = [middle.1 - end.1, middle.1 + end.1];
    let mut page = Page::part(&name, &about, "DIP", middle.0, ends);
    let at = |x: f64, y: f64| (middle.0 + x, middle.1 + y);
    let (x, y) = end;
    page.shape(&[at(-x, -y), at(x, -y), at(x, y), at(-x, y)], 0.05, "F.CrtYd");
    let ((x, y), cut) = (half, 1.0);
    let body = [at(cut - x, -y), at(x, -y), at(x, y), at(-x, y), at(-x, cut - y)];
    page.shape(&body, 0.1, "F.Fab");
    // Printed between the rows, with the notch that these parts have above their first pin.
    let x = (middle.0 - long / 2.0 - 0.26).min(half.0 + 0.11);
    let (y, notch) = (half.1 + 0.11, 1.0);
    let line = [at(-notch, -y), at(-x, -y), at(-x, y), at(x, y), at(x, -y), at(notch, -y)];
    for pair in line.windows(2) {
        page.line(pair[0], pair[1], 0.12, "F.SilkS");
    }
    let (a, b, c) = (at(-notch, -y), at(0.0, notch - y), at(notch, -y));
    let mut text = format!(
        "(fp_arc (start {} {}) (mid {} {}) (end {} {}) (stroke (width 0.12) (type solid)) \
             (layer \"F.SilkS\"))",
        mm(c.0),
        mm(c.1),
        mm(b.0),
        mm(b.1),
        mm(a.0),
        mm(a.1)
    );
    for i in 0..pins {
        // Down at the left, and up again at the right.
        let (x, row) = if i < rows { (0.0, i) } else { (between, pins - 1 - i) };
        let shape = match i {
            0 => "roundrect",
            _ if is_long => "oval",
            _ => "circle",
        };
        let round = if i == 0 { " (roundrect_rratio 0.15)" } else { "" };
        let _ = write!(
            text,
            "(pad \"{}\" thru_hole {shape} (at {} {}) (size {} {}) (drill {}) \
                 (layers \"*.Cu\" \"*.Mask\") (remove_unused_layers no){round})",
            i + 1,
            mm(x),
            mm(row as f64 * PITCH),
            mm(long),
            mm(PAD),
            mm(HOLE)
        );
    }
    let _ = write!(
        text,
        "(model \"${{KICAD10_3DMODEL_DIR}}/Package_DIP.3dshapes/{model}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
    );
    page.add(&text);
    (name, page.write())
}

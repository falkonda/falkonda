//! Chips with two rows of leads through the board, by JEDEC MS-001 (0.3 inches from row to row) and
//! MS-011 (0.6 inches). The sizes are those that Renesas prints from these, for lengths also Amkor.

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

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for family in &FAMILIES {
        for &(pins, length) in family.lengths {
            out.push(family.file(pins, length, false));
            out.push(family.file(pins, length, true));
        }
    }
    out
}

impl Family {
    fn file(&self, pins: u32, length: [f64; 2], is_long: bool) -> (String, String) {
        let between = self.between;
        let model = format!("DIP-{pins}_W{between}mm");
        let name = if is_long { format!("{model}_LongPads") } else { model.clone() };
        let more = if is_long { ", long pads" } else { "" };
        let about = format!("DIP, {pins} leads through the board, rows {between} mm apart{more}");
        let rows = pins / 2;
        let down = (rows - 1) as f64 * PITCH;
        let middle = (between / 2.0, down / 2.0);
        // Half of the body, with the largest one that there is, so that nothing is put too near.
        let half = (self.width[1] / 2.0, length[1] / 2.0);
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
}

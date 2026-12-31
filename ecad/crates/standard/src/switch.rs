//! DIP switches with leads through the board, two rows 7.62 mm apart.
//!
//! - Holes: 0.97 mm at Bourns (SDS, SDP) and APEM (DS, DP), 0.9 mm at Schurter DMTH, 1.0 mm at DSTH; their
//!   leads are 0.6 mm wide. Here 0.95 mm for all of them.
//! - High slide switches: body 9.9 mm wide at Bourns and Schurter DSTH; length by the table of CTS 204, up to
//!   2.18 mm more than the pitch times the number.
//! - Low ones: body 6.4 mm wide at Schurter DMTH, 6.68 mm at CTS 219.
//! - CTS 194: body 9.78 mm wide, levers 1.14 mm longer, length by its table.
//! - Piano: body 10.8 mm wide at Bourns SDP, APEM DP and Same Sky DS02, 12.57 mm with the levers.

use crate::draw::{Page, Point, mm};
use std::fmt::Write;

const PITCH: f64 = 2.54;
const ROWS: f64 = 7.62;
const HOLE: f64 = 0.95;
const PAD: f64 = 1.65;
const ROOM: f64 = 0.25;

struct Switch {
    /// What stands in the name between the kind and the pitch; `{long}` for the length, `{n}` for the number.
    name: &'static str,
    more: &'static str,
    about: &'static str,
    /// Across the rows, and how much longer than the pitch times the number.
    body: [f64; 2],
    /// How far levers stand out at the side of the first pin.
    lever: f64,
}

const SWITCHES: [Switch; 4] = [
    Switch {
        name: "Slide_9.78x{long}mm",
        more: "",
        about: "slide",
        body: [9.78, 2.18],
        lever: 0.0,
    },
    Switch {
        name: "Slide_6.7x{long}mm",
        more: "_LowProfile",
        about: "slide, low",
        body: [6.7, 1.56],
        lever: 0.0,
    },
    Switch {
        name: "Piano_10.8x{long}mm",
        more: "",
        about: "levers at the side",
        body: [10.8, 1.56],
        lever: 1.8,
    },
    Switch {
        name: "Piano_CTS_Series194-{n}MSTN",
        more: "",
        about: "levers at the side, CTS 194 and 195",
        body: [9.78, 2.18],
        lever: 1.14,
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    let least = |s: &Switch| if s.name.contains("CTS") { 2 } else { 1 };
    SWITCHES.iter().flat_map(|s| (least(s)..=12).map(|n| s.file(n))).collect()
}

impl Switch {
    fn file(&self, count: u32) -> (String, String) {
        let [wide, more] = self.body;
        let long = f64::from(count) * PITCH + more;
        let kind = self.name.replace("{long}", &mm(long)).replace("{n}", &count.to_string());
        let name = format!("SW_DIP_SPSTx{count:02}_{kind}_W7.62mm_P2.54mm{}", self.more);
        let about = format!(
            "DIP switch, {count} x on and off, {}, body {} x {} mm, through the board",
            self.about,
            mm(wide),
            mm(long)
        );
        let last = f64::from(count - 1) * PITCH;
        let (left, right) = ((ROWS - wide) / 2.0, (ROWS + wide) / 2.0);
        let (top, bottom) = ((last - long) / 2.0, (last + long) / 2.0);
        let ends = [top - ROOM, bottom + ROOM];
        let mut page = Page::part(&name, &about, "DIP switch SPST through hole", ROWS / 2.0, ends);
        let cut = 1.0;
        let body: [Point; 5] =
            [(left + cut, top), (right, top), (right, bottom), (left, bottom), (left, top + cut)];
        page.shape(&body, 0.1, "F.Fab");
        let tip = left - self.lever;
        if self.lever > 0.0 {
            for i in 0..count {
                let y = f64::from(i) * PITCH;
                let half = 0.635;
                let lever = [(left, y - half), (tip, y - half), (tip, y + half), (left, y + half)];
                page.shape(&lever, 0.1, "F.Fab");
            }
        }
        let ring = PAD / 2.0;
        let (a, b) = (tip.min(-ring) - ROOM, right.max(ROWS + ring) + ROOM);
        page.shape(&[(a, ends[0]), (b, ends[0]), (b, ends[1]), (a, ends[1])], 0.05, "F.CrtYd");
        // Printed around the body, but only between the pads where it lies above them.
        let off = 0.11;
        let clear = ring + 0.26;
        let sides = [(left - off).min(-clear), (right + off).max(ROWS + clear)];
        let covers = left - off < clear;
        let sides = if covers { sides } else { [left - off, right + off] };
        let (up, down) = (top - off, bottom + off);
        page.shape(
            &[(sides[0], up), (sides[1], up), (sides[1], down), (sides[0], down)],
            0.12,
            "F.SilkS",
        );
        // Beside the first pin.
        let mark = sides[0].min(tip - off).min(-clear) - 0.24;
        page.line((mark, -ring), (mark, ring), 0.12, "F.SilkS");
        let mut out = String::new();
        for i in 0..2 * count {
            let (x, row) = if i < count { (0.0, i) } else { (ROWS, 2 * count - 1 - i) };
            let shape = if i == 0 { "rect" } else { "circle" };
            let _ = write!(
                out,
                "(pad \"{}\" thru_hole {shape} (at {} {}) (size {PAD} {PAD}) (drill {HOLE}) \
                 (layers \"*.Cu\" \"*.Mask\") (remove_unused_layers no))",
                i + 1,
                mm(x),
                mm(f64::from(row) * PITCH)
            );
        }
        let _ = write!(
            out,
            "(model \"${{KICAD10_3DMODEL_DIR}}/Button_Switch_THT.3dshapes/{name}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        );
        page.add(&out);
        (name, page.write())
    }
}

//! Places to solder a wire to. The name gives the copper of the wire and what is around it; the rest
//! follows from that: a hole a quarter wider than the copper, a ring of 0.5 mm that is at least as wide as
//! the insulation, and holes that hold the cable, wide enough for it and six times its thickness away.

use crate::draw::{Page, ROOM, mm};
use std::fmt::Write;

/// Copper in square millimetres, how thick it is, and the wire with its insulation.
const WIRES: [(&str, f64, f64); 18] = [
    ("0.1", 0.4, 1.0),
    ("0.127", 0.48, 1.0),
    ("0.15", 0.5, 1.5),
    ("0.25", 0.65, 1.7),
    ("0.25", 0.65, 2.0),
    ("0.5", 0.9, 2.1),
    ("0.5", 0.9, 2.3),
    ("0.75", 1.25, 2.3),
    ("0.75", 1.25, 3.5),
    ("1", 1.4, 2.7),
    ("1", 1.4, 3.9),
    ("1.5", 1.7, 3.0),
    ("1.5", 1.7, 3.9),
    ("2", 2.0, 3.9),
    ("2.5", 2.4, 3.6),
    ("2.5", 2.4, 4.4),
    ("4", 3.0, 6.0),
    ("6", 3.5, 7.0),
];

/// How wide pads without a hole are. They are twice as long.
const PADS: [f64; 6] = [1.0, 1.5, 2.0, 3.0, 4.0, 5.0];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (copper, thick, around) in WIRES {
        for count in 1..=6 {
            for holds in 0..=2 {
                out.push(wires(copper, thick, around, count, holds));
            }
        }
    }
    out.extend(PADS.map(pad));
    out
}

/// So far as drills come, in steps of 0.05 mm.
fn hole(thick: f64) -> f64 {
    ((thick + 0.2).max(thick * 1.25) * 20.0 - 1e-6).ceil() / 20.0
}

/// One more wire fits between two, and 2 mm of board stay between pads and between holes for the cable.
fn pitch(thick: f64, around: f64) -> f64 {
    let ring = (hole(thick) + 1.0).max(around);
    (2.0 * around).max(ring + 2.0).max(around + 0.5 + 2.0)
}

fn wires(copper: &str, thick: f64, around: f64, count: usize, holds: usize) -> (String, String) {
    let hole = hole(thick);
    let ring = (hole + 1.0).max(around);
    let pitch = pitch(thick, around);
    let apart = if count > 1 { format!("_P{}mm", mm(pitch)) } else { String::new() };
    let relief = ["", "_Relief", "_Relief2x"][holds];
    let name = format!(
        "SolderWire-{copper}sqmm_1x{count:02}{apart}_D{}mm_OD{}mm{relief}",
        mm(thick),
        mm(around)
    );
    let held = ["", ", a hole that holds each", ", two holes that hold each"][holds];
    let plural = if count > 1 { "wires" } else { "wire" };
    let about = format!(
        "Place to solder {count} {plural} of {copper} mm2, copper {} mm, with insulation {} mm{held}",
        mm(thick),
        mm(around)
    );
    let long = (count - 1) as f64 * pitch;
    let wide = around + 0.5;
    let far = |i: usize| i as f64 * 6.0 * around;
    let side = (ring / 2.0).max(if holds > 0 { wide / 2.0 } else { 0.0 });
    let [top, right] = [-ring / 2.0 - 0.5, long + side + 0.5];
    let bottom = if holds > 0 { far(holds) + wide / 2.0 } else { ring / 2.0 } + 0.5;
    // An arrow beside wire 1.
    let tip = -ring / 2.0 - 0.3;
    let left = if count > 1 { (tip - 0.4 - ROOM).min(-side - 0.5) } else { -side - 0.5 };
    let mut page = Page::new(&name, &about, "wire cable solder", long / 2.0, [top, bottom]);
    page.shape(&[(left, top), (right, top), (right, bottom), (left, bottom)], 0.05, "F.CrtYd");
    if count > 1 {
        page.fill(&[(tip, 0.0), (tip - 0.4, -0.25), (tip - 0.4, 0.25)], "F.SilkS");
    }
    let mut out = String::new();
    for i in 0..count {
        let x = i as f64 * pitch;
        let half = around / 2.0;
        let end = if holds > 0 { far(holds) } else { half };
        page.shape(
            &[(x - half, -half), (x + half, -half), (x + half, end), (x - half, end)],
            0.1,
            "F.Fab",
        );
        // The cable lies on the board from the pad to the first hole, and below it to the second.
        for (n, layer) in ["F.SilkS", "B.SilkS"].iter().enumerate().take(holds) {
            let from = if n == 0 { ring / 2.0 } else { far(1) + wide / 2.0 } + 0.3;
            let to = far(n + 1) - wide / 2.0 - 0.3;
            for x in [x - half - 0.11, x + half + 0.11] {
                page.line((x, from), (x, to), 0.12, layer);
            }
        }
        let (shape, corners) = match i {
            0 => ("roundrect", format!(" (roundrect_rratio {})", mm((0.25 / ring).min(0.25)))),
            _ => ("circle", String::new()),
        };
        let _ = write!(
            out,
            "(pad \"{}\" thru_hole {shape} (at {} 0) (size {2} {2}) (drill {3}) \
             (layers \"*.Cu\" \"*.Mask\"){corners})",
            i + 1,
            mm(x),
            mm(ring),
            mm(hole)
        );
        for n in 1..=holds {
            let _ = write!(
                out,
                "(pad \"\" np_thru_hole circle (at {} {}) (size {2} {2}) (drill {2}) \
                 (layers \"*.Cu\" \"*.Mask\"))",
                mm(x),
                mm(far(n)),
                mm(wide)
            );
        }
    }
    page.add(&out);
    (name, page.write())
}

fn pad(wide: f64) -> (String, String) {
    let long = 2.0 * wide;
    let size = format!("{}x{}mm", mm(wide), mm(long));
    let name = format!("SolderWirePad_1x01_SMD_{size}");
    let about = format!("Pad to solder a wire to, {} x {} mm", mm(wide), mm(long));
    let [x, y] = [wide / 2.0 + ROOM, long / 2.0 + ROOM];
    let mut page = Page::new(&name, &about, "wire cable solder", 0.0, [-y, y]);
    page.shape(&[(-x, -y), (x, -y), (x, y), (-x, y)], 0.05, "F.CrtYd");
    let [a, b] = [wide / 2.0, long / 2.0];
    page.shape(&[(-a, -b), (a, -b), (a, b), (-a, b)], 0.1, "F.Fab");
    page.add(&format!(
        "(pad \"1\" smd roundrect (at 0 0) (size {} {}) (layers \"F.Cu\" \"F.Mask\") \
         (roundrect_rratio {}))",
        mm(wide),
        mm(long),
        mm((0.25 / wide).min(0.25))
    ));
    (name, page.write())
}

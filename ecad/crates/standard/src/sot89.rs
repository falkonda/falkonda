//! SOT-89: three leads at the left, of which the one in the middle is the metal under the chip too.
//!
//! Sizes: Diodes (SOT89, FCX593), Union IC and NXP SOT89, which agree within 0.05 mm. Pads: those that Diodes
//! recommends. The formula of IPC-7351B has no case for metal that begins at a lead.

use crate::draw::{BY_HAND, Page, ROOM, mm};
use std::fmt::Write;

/// From the ends of the leads to that of the metal, and the pads of the leads.
const LONG: f64 = 4.6;
const LEAD: [f64; 2] = [1.3, 0.9];
const PITCH: f64 = 1.5;
/// How long the lead in the middle is up to the metal, and half of the metal's width.
const NECK: f64 = 1.475;
const HALF: f64 = 0.8665;
/// Half of the body, and where the pads begin: the body stands out less at the side of the metal.
const BODY: [f64; 2] = [1.25, 2.25];
const LEFT: f64 = -2.6;

pub(crate) fn all() -> Vec<(String, String)> {
    vec![file("SOT-89-3", 0.0), file("SOT-89-3_Handsoldering", BY_HAND)]
}

/// `more` is how much further out the pads of the leads begin.
fn file(name: &str, more: f64) -> (String, String) {
    let about = "SOT-89, 3 leads, the one in the middle is the metal under the chip, pitch 1.5 mm, \
                 pads as Diodes wants them";
    let longer = if more > 0.0 { ", longer for soldering by hand" } else { "" };
    let about = &format!("{about}{longer}");
    let right = LEFT + LONG;
    let mut page = Page::flat(name, about, "SOT-89 TO-243", 0.6, [-BODY[1] - ROOM, BODY[1] + ROOM]);
    let [x, y] = BODY;
    // The corner that is cut shows lead 1.
    let cut = 1.0;
    page.shape(&[(cut - x, -y), (x, -y), (x, y), (-x, y), (-x, cut - y)], 0.1, "F.Fab");
    let (a, b, h) = (LEFT - more - ROOM, right + ROOM, y + ROOM);
    page.shape(&[(a, -h), (b, -h), (b, h), (a, h)], 0.05, "F.CrtYd");
    for s in [-1.0, 1.0] {
        let y = s * (y + 0.11);
        page.line((-x, y), (x + 0.11, y), 0.12, "F.SilkS");
        page.line((x + 0.11, y), (x + 0.11, s * (HALF + 0.31)), 0.12, "F.SilkS");
    }
    let lead = LEFT + (LEAD[0] - more) / 2.0;
    let tip = -PITCH - LEAD[1] / 2.0 - 0.2;
    page.fill(&[(lead, tip), (lead - 0.24, tip - 0.33), (lead + 0.24, tip - 0.33)], "F.SilkS");
    let mut out = String::new();
    for (number, side) in [("1", -1.0), ("3", 1.0)] {
        let _ = write!(
            out,
            "(pad \"{number}\" smd roundrect (at {} {}) (size {} {}) \
             (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio 0.25))",
            mm(lead),
            mm(side * PITCH),
            mm(LEAD[0] + more),
            mm(LEAD[1])
        );
    }
    let middle = LEFT + (NECK - more) / 2.0;
    let _ = write!(
        out,
        "(pad \"2\" smd custom (at {} 0) (size {} {}) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") \
         (options (clearance outline) (anchor rect)) (primitives (gr_poly (pts",
        mm(middle),
        mm(NECK + more),
        mm(LEAD[1])
    );
    let (from, to) = ((NECK + more) / 2.0, right - middle);
    for (x, y) in [(from, -HALF), (to, -HALF), (to, HALF), (from, HALF)] {
        let _ = write!(out, " (xy {} {})", mm(x), mm(y));
    }
    out.push_str(") (width 0) (fill yes))))");
    out.push_str(
        "(model \"${KICAD10_3DMODEL_DIR}/Package_TO_SOT_SMD.3dshapes/SOT-89-3.step\" \
         (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))",
    );
    page.add(&out);
    (name.to_owned(), page.write())
}

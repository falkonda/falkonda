//! Memories with leads bent below the body (SOJ), by the sheets of ISSI and Renesas.

use crate::draw::{Page, ROOM, mm};
use std::fmt::Write;

const PITCH: f64 = 1.27;

/// As the name has the width, then how wide body and leads are at most, how far apart the leads touch the
/// board at least, and leads and length of the body.
type Wide = (&'static str, [f64; 3], &'static [(u32, f64)]);
const CHIPS: [Wide; 2] = [
    // 7.49 to 7.75, 8.26 to 8.76, 6.27 to 7.29 mm.
    ("7.62", [7.75, 8.76, 6.27], &[(24, 15.875), (28, 18.415), (32, 20.955)]),
    // 10.03 to 10.29, 11.05 to 11.30, 9.2 to 9.6 mm.
    ("10.16", [10.29, 11.3, 9.2], &[(28, 18.415), (32, 20.955), (36, 23.495), (44, 28.575)]),
];

pub(crate) fn all() -> Vec<(String, String)> {
    let each = |(across, sizes, lengths): Wide| {
        lengths.iter().map(move |&(leads, long)| file(across, sizes, leads, long))
    };
    CHIPS.into_iter().flat_map(each).collect()
}

fn file(across: &str, [body, tips, touch]: [f64; 3], leads: u32, long: f64) -> (String, String) {
    let name = format!("SOJ-{leads}_{across}x{long}mm_P{PITCH}mm");
    let about =
        format!("SOJ, {leads} leads bent below the body, {across} x {long} mm, pitch {PITCH} mm");
    // 0.35 mm for solder outside, and inside the half of what lies on the board and as much again.
    let (inner, outer) = (touch / 2.0 - 0.65, tips / 2.0 + 0.35);
    let (x, y) = (body / 2.0, long / 2.0);
    let end = [outer + ROOM, y + ROOM];
    let mut page = Page::flat(&name, &about, "SOJ", 1.0, [-end[1], end[1]]);
    let cut = 1.0;
    page.shape(&[(cut - x, -y), (x, -y), (x, y), (-x, y), (-x, cut - y)], 0.1, "F.Fab");
    let [a, b] = end;
    page.shape(&[(-a, -b), (a, -b), (a, b), (-a, b)], 0.05, "F.CrtYd");
    let (rows, wide) = (leads / 2, 0.6);
    let first = -((rows - 1) as f64) * PITCH / 2.0;
    // At the ends of the body, down to where the pads begin.
    let (line, side) = (y + 0.11, x + 0.11);
    let to = -first + wide / 2.0 + 0.26;
    for sign in [-1.0, 1.0] {
        page.line((-side, sign * line), (side, sign * line), 0.12, "F.SilkS");
        for end in [-side, side] {
            if line - to > 0.1 {
                page.line((end, sign * line), (end, sign * to), 0.12, "F.SilkS");
            }
        }
    }
    let tip = -outer - 0.2;
    page.fill(&[(tip, first), (tip - 0.34, first - 0.24), (tip - 0.34, first + 0.24)], "F.SilkS");
    let mut out = String::new();
    for i in 0..leads {
        let (sign, row) = if i < rows { (-1.0, i) } else { (1.0, leads - 1 - i) };
        let _ = write!(
            out,
            "(pad \"{}\" smd roundrect (at {} {}) (size {} {wide}) \
             (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio 0.25))",
            i + 1,
            mm(sign * (inner + outer) / 2.0),
            mm(first + row as f64 * PITCH),
            mm(outer - inner)
        );
    }
    // The only one that has a body; for the others the program makes one by the size.
    if leads == 36 {
        let _ = write!(
            out,
            "(model \"${{KICAD10_3DMODEL_DIR}}/Package_SO.3dshapes/{name}.step\" \
         (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        );
    }
    page.add(&out);
    (name, page.write())
}

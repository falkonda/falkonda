//! Piezo buzzers with two leads, by TDK's table. They have no plus and minus.

use crate::draw::{Page, mm};
use std::fmt::Write;

/// Name, diameter, height, and how far the leads are apart.
const TDK: [(&str, f64, f64, f64); 7] = [
    ("PS1240P02BT", 12.2, 6.5, 5.0),
    ("PS1240P02CT3", 12.2, 3.5, 5.0),
    ("PS1440P02BT", 14.0, 8.0, 5.0),
    ("PS1420P02CT", 14.0, 11.0, 5.0),
    ("PS1720P02", 17.0, 8.0, 10.0),
    ("PS1740P02E", 17.0, 7.5, 10.0),
    ("PS1740P02CE", 17.0, 4.6, 10.0),
];

pub(crate) fn all() -> Vec<(String, String)> {
    TDK.iter().map(|&(part, wide, high, pitch)| file(part, wide, high, pitch)).collect()
}

fn file(part: &str, wide: f64, high: f64, pitch: f64) -> (String, String) {
    let name = format!("Buzzer_TDK_{part}_D{wide:.1}mm_H{high:.1}mm");
    let about =
        format!("Piezo buzzer TDK {part}, {wide} mm wide, {high} mm high, no plus and minus");
    let (middle, half) = (pitch / 2.0, wide / 2.0);
    // The makers allow 0.5 mm more.
    let room = half + 0.5;
    let mut page = Page::part(&name, &about, "buzzer beeper piezo sound", middle, [-room, room]);
    let mut out = String::new();
    for (radius, width, layer) in
        [(room, 0.05, "F.CrtYd"), (half, 0.1, "F.Fab"), (half + 0.11, 0.12, "F.SilkS")]
    {
        let _ = write!(
            out,
            "(fp_circle (center {0} 0) (end {1} 0) (stroke (width {width}) (type solid)) \
             (fill none) (layer \"{layer}\"))",
            mm(middle),
            mm(middle + radius)
        );
    }
    // Leads of 0.65 by 0.45 mm at most.
    for (number, shape, x) in [("1", "rect", 0.0), ("2", "circle", pitch)] {
        let _ = write!(
            out,
            "(pad \"{number}\" thru_hole {shape} (at {} 0) (size 2 2) (drill 1) \
             (layers \"*.Cu\" \"*.Mask\"))",
            mm(x)
        );
    }
    if part == "PS1240P02BT" {
        let _ = write!(
            out,
            "(model \"${{KICAD10_3DMODEL_DIR}}/Buzzer_Beeper.3dshapes/{name}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        );
    }
    page.add(&out);
    (name, page.write())
}

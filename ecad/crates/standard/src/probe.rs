//! Places to measure at that are only copper, and holes for a wire to hook a probe to.

use crate::draw::{Page, ROOM, mm};
use std::fmt::Write;

/// Pads, and beside them the hole of those that go through. Probes of test machines want 1 mm, and
/// 0.5 mm if there is no other way; those of a hand like 1.5 mm and more.
const PADS: [(f64, Option<f64>); 9] = [
    (0.5, None),
    (0.75, None),
    (1.0, Some(0.5)),
    (1.25, None),
    (1.5, Some(0.7)),
    (2.0, Some(1.0)),
    (2.5, Some(1.2)),
    (3.0, Some(1.5)),
    (4.0, Some(2.0)),
];
/// Holes for the tip of a probe, or for a plug of 2 and 4 mm.
const HOLES: [f64; 4] = [2.0, 3.0, 4.0, 5.0];
const RING: f64 = 0.5;
/// Two holes for a bent wire: how far apart, and how wide.
const BRIDGES: [(&str, f64, f64); 9] = [
    ("2.0", 2.0, 0.7),
    ("2.54", 2.54, 0.7),
    ("2.54", 2.54, 1.0),
    ("2.54", 2.54, 1.3),
    ("3.81", 3.81, 1.3),
    ("5.08", 5.08, 0.7),
    ("5.08", 5.08, 1.3),
    ("6.35", 6.35, 1.3),
    ("7.62", 7.62, 1.3),
];
/// Two nets side by side: how far apart, how wide the holes, how wide the pads.
const PAIRS: [(&str, f64, f64, f64); 2] = [("2.54", 2.54, 0.8, 1.4), ("5.08", 5.08, 1.3, 2.6)];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (size, hole) in PADS {
        for round in [true, false] {
            let shape = if round { "circle" } else { "rect" };
            let what = match round {
                true => format!("D{size:?}mm"),
                false => format!("{size:?}x{size:?}mm"),
            };
            let name = format!("TestPoint_Pad_{what}");
            let about = format!("Test point, a pad of {} mm", mm(size));
            out.push(one(&name, &about, shape, size, None));
            if let Some(hole) = hole {
                let name = format!("TestPoint_THTPad_{what}_Drill{hole:?}mm");
                let about = format!("{about} with a hole of {} mm", mm(hole));
                out.push(one(&name, &about, shape, size, Some(hole)));
            }
        }
    }
    for hole in HOLES {
        let name = format!("TestPoint_Plated_Hole_D{hole:?}mm");
        let about = format!("Test point, a plated hole of {} mm", mm(hole));
        out.push(one(&name, &about, "circle", hole + 2.0 * RING, Some(hole)));
    }
    for (pitch, apart, hole) in BRIDGES {
        let name = format!("TestPoint_Bridge_Pitch{pitch}mm_Drill{hole:?}mm");
        let about = format!("Test point, a bent wire in two holes of {} mm", mm(hole));
        out.push(two(&name, &about, ["1", "1"], apart, hole, 2.0 * hole));
    }
    for (pitch, apart, hole, pad) in PAIRS {
        let name = format!("TestPoint_2Pads_Pitch{pitch}mm_Drill{hole:?}mm");
        let about = format!("Two test points side by side, holes of {} mm", mm(hole));
        out.push(two(&name, &about, ["1", "2"], apart, hole, pad));
    }
    out
}

fn pad(number: &str, shape: &str, x: f64, size: f64, hole: Option<f64>) -> String {
    let (x, size) = (mm(x), mm(size));
    match hole {
        Some(hole) => format!(
            "(pad \"{number}\" thru_hole {shape} (at {x} 0) (size {size} {size}) (drill {}) \
             (layers \"*.Cu\" \"*.Mask\") (remove_unused_layers no))",
            mm(hole)
        ),
        None => format!(
            "(pad \"{number}\" smd {shape} (at {x} 0) (size {size} {size}) \
             (layers \"F.Cu\" \"F.Mask\"))"
        ),
    }
}

fn one(name: &str, about: &str, shape: &str, size: f64, hole: Option<f64>) -> (String, String) {
    let (half, line) = (size / 2.0, size / 2.0 + 0.2);
    let end = line + ROOM;
    let mut page = Page::new(name, about, "test point", 0.0, [-end, end]);
    if shape == "circle" {
        page.round(line, 0.0, "F.SilkS", 0.12);
        page.round(end, 0.0, "F.CrtYd", 0.05);
        page.round(half, 0.0, "F.Fab", 0.1);
    } else {
        for (h, width, layer) in
            [(line, 0.12, "F.SilkS"), (end, 0.05, "F.CrtYd"), (half, 0.1, "F.Fab")]
        {
            page.shape(&[(-h, -h), (h, -h), (h, h), (-h, h)], width, layer);
        }
    }
    page.add(&pad("1", shape, 0.0, size, hole));
    (name.to_owned(), page.write())
}

fn two(
    name: &str,
    about: &str,
    numbers: [&str; 2],
    apart: f64,
    hole: f64,
    size: f64,
) -> (String, String) {
    let line = size / 2.0 + 0.2;
    let end = line + ROOM;
    let is_bridge = numbers[0] == numbers[1];
    let mut page = match is_bridge {
        true => Page::part(name, about, "test point wire", apart / 2.0, [-end, end]),
        false => Page::new(name, about, "test point", apart / 2.0, [-end, end]),
    };
    for (h, width, layer) in [(line, 0.12, "F.SilkS"), (end, 0.05, "F.CrtYd")] {
        page.shape(&[(-h, -h), (apart + h, -h), (apart + h, h), (-h, h)], width, layer);
    }
    page.line((0.0, 0.0), (apart, 0.0), 0.1, "F.Fab");
    let mut text = pad(numbers[0], "circle", 0.0, size, Some(hole));
    text += &pad(numbers[1], "circle", apart, size, Some(hole));
    if is_bridge {
        let _ = write!(
            text,
            "(model \"${{KICAD10_3DMODEL_DIR}}/TestPoint.3dshapes/{name}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        );
    }
    page.add(&text);
    (name.to_owned(), page.write())
}

//! Light resistors: a disc, with its sides cut off if it is wider than long, on two wires. The name tells the
//! body and how far the wires are apart. The wires are 0.5 to 0.6 mm thick in the sheets of all makers.

use crate::draw::{Page, Point, ROOM, mm};

const WIRE: f64 = 0.6;
const HOLE: f64 = 0.8;

/// 5.1 mm is 0.2 inch in the 7 mm one. The name, how long and wide the body is, and how far apart the wires are.
const DISCS: [(&str, [f64; 2], f64); 10] = [
    ("4.9x4.2mm_P2.54mm", [4.9, 4.2], 2.54),
    ("5.0x4.1mm_P3mm", [5.0, 4.1], 3.0),
    ("5.1x4.3mm_P3.4mm", [5.1, 4.3], 3.4),
    ("7x6mm_P5.1mm", [7.0, 6.0], 5.08),
    ("10x8.5mm_P7.6mm", [10.0, 8.5], 7.6),
    ("11x9.4mm_P8.2mm", [11.0, 9.4], 8.2),
    ("12x10.8mm_P9.0mm", [12.0, 10.8], 9.0),
    ("D6.4mm_P3.4mm", [6.4, 6.4], 3.4),
    ("D13.8mm_P9.0mm", [13.8, 13.8], 9.0),
    ("D20mm_P17.5mm", [20.0, 20.0], 17.5),
];

pub(crate) fn resistors() -> Vec<(String, String)> {
    DISCS.iter().map(|(name, size, pitch)| draw(name, *size, *pitch)).collect()
}

fn draw(size_of: &str, [long, wide]: [f64; 2], pitch: f64) -> (String, String) {
    assert!(HOLE - WIRE > 0.149, "the wire does not fit");
    let name = format!("R_LDR_{size_of}_Vertical");
    let about = match long == wide {
        true => format!("Light resistor, {long} mm thick, wires {pitch} mm apart"),
        false => format!("Light resistor, {long} x {wide} mm, wires {pitch} mm apart"),
    };
    let middle = pitch / 2.0;
    let end = wide / 2.0 + ROOM;
    let mut page =
        Page::part(&name, &about, "light resistor LDR photoresistor", middle, [-end, end]);
    let (left, right) = (middle - long / 2.0 - ROOM, middle + long / 2.0 + ROOM);
    page.shape(&[(left, -end), (right, -end), (right, end), (left, end)], 0.05, "F.CrtYd");
    for (more, width, layer) in [(0.0, 0.1, "F.Fab"), (0.11, 0.12, "F.SilkS")] {
        let (radius, side) = (long / 2.0 + more, wide / 2.0 + more);
        let cut = (radius * radius - side * side).max(0.0).sqrt();
        if long > wide {
            for y in [-side, side] {
                page.line((middle - cut, y), (middle + cut, y), width, layer);
            }
        }
        for way in [-1.0, 1.0] {
            // From the lower to the upper end at the right, the other way round at the left.
            let ends: [Point; 3] = [(-1.0, cut), (0.0, radius), (1.0, cut)]
                .map(|(y, x)| (middle + way * x, way * y * side));
            let [a, b, c] = ends.map(|(x, y)| format!("{} {}", mm(x), mm(y)));
            page.add(&format!(
                "(fp_arc (start {a}) (mid {b}) (end {c}) (stroke (width {width}) (type solid)) \
                 (layer \"{layer}\"))"
            ));
        }
    }
    for (number, x) in [("1", 0.0), ("2", pitch)] {
        page.add(&format!(
            "(pad \"{number}\" thru_hole circle (at {} 0) (size {1} {1}) (drill {HOLE}) \
             (layers \"*.Cu\" \"*.Mask\"))",
            mm(x),
            mm(2.0 * HOLE)
        ));
    }
    page.add(&format!(
        "(model \"${{KICAD10_3DMODEL_DIR}}/OptoDevice.3dshapes/{name}.step\" \
         (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
    ));
    (name, page.write())
}

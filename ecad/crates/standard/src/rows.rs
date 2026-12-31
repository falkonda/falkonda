//! Parts whose wires stand in a row or in a square: bridge rectifiers, shunts, resistors in a row. All by the
//! sheets of Vishay, some bridges by those of GeneSiC and MCC.

use crate::draw::{Page, ROOM, mm};
use std::fmt::Write;

struct Part {
    library: &'static str,
    name: String,
    about: String,
    tags: &'static str,
    /// Its middle and its size.
    middle: [f64; 2],
    size: [f64; 2],
    pads: Vec<[f64; 2]>,
    /// The thickest that the wire can be, corner to corner if it is flat.
    wire: f64,
    hole: f64,
    /// The first pad has corners, and what is printed shows it.
    has_first: bool,
}

/// Name, width of the body, depth with room on both sides, as the wires are not in its middle, how far apart the wires are, the thickest wire, hole. GBL005 (88609):
/// wires of 1.02 x 0.56 mm. KBL005 (88655) and KBU8 (88658): 1.3 mm. G3SBA20 (88606): 1.27 x 0.66 mm. 2KBP (88532): 0.86 mm.
const BRIDGES: [(&str, f64, f64, f64, f64, f64); 5] = [
    ("KBL", 19.0, 9.1, 5.08, 1.3, 1.6),
    ("GBL", 20.9, 5.1, 5.08, 1.17, 1.6),
    ("GBU", 22.3, 4.6, 5.08, 1.44, 1.6),
    ("KBU", 23.2, 10.4, 5.08, 1.3, 1.6),
    ("KBPM", 15.2, 5.1, 3.85, 0.86, 1.2),
];

/// Name, side of the body, how far apart the wires are, the thickest wire, hole (95250).
const SQUARES: [(&str, f64, f64, f64, f64); 2] =
    [("KBPC1", 16.7, 10.5, 0.9, 1.1), ("KBPC6", 15.75, 10.4, 1.1, 1.3)];

/// Where the wires are in the corners: what the name says, side of the body, how far apart the wires are, how far
/// the first is from the corner of their square, the thickest wire, hole. GeneSiC BR-6 and MCC PB-6, GeneSiC BR-10,
/// GeneSiC KBPC-W and MCC GBPC: there the first wire stands nearer to the second.
const CORNERS: [([&str; 2], f64, f64, f64, f64, f64); 6] = [
    (["15.1x15.1x6.3mm_P10.9mm", "PB10"], 15.1, 10.9, 0.0, 1.1, 1.3),
    (["15.2x15.2x6.3mm_P10.9mm", "KBPC6"], 15.2, 10.9, 0.0, 1.1, 1.3),
    (["15.7x15.7x6.3mm_P10.8mm", "BR-6, PB-6"], 15.7, 10.8, 0.0, 1.1, 1.3),
    (["19.0x19.0x6.8mm_P12.7mm", "BR-10"], 19.0, 12.7, 0.0, 1.3, 1.5),
    (["28.6x28.6x7.3mm_P18.0mm_P11.6mm", "KBPC-W"], 28.6, 18.0, 6.4, 1.07, 1.4),
    (["GeneSiC_KBPC_W", "KBPC-W"], 28.55, 18.1, 6.7, 1.07, 1.3),
];

/// Round ones, by the diameter in the name and how far apart the wires are. Diodes and Vishay W005G (88769): 8.84 to
/// 9.86 mm, wires of 0.71 to 0.81 mm that stand 4.6 to 5.6 mm apart.
const ROUND: [(&str, f64, f64); 3] = [("8.9", 8.9, 5.08), ("9.0", 9.0, 5.0), ("9.8", 9.8, 5.08)];

/// Vishay CPSL (30217): length and depth of the body, how far apart the inner wires are, the outer ones,
/// and the power. The wires are 0.914 mm thick.
const SHUNTS: [([&str; 2], &str, &str, &str); 5] = [
    (["22.2", "8.0"], "14.30", "25.40", "3 W"),
    (["22.2", "9.5"], "14.30", "25.40", "5 W"),
    (["35.3", "9.5"], "25.40", "38.10", "7 W"),
    (["47.6", "9.5"], "34.93", "50.80", "10 W"),
    (["47.6", "12.7"], "34.93", "50.80", "15 W"),
];

fn number(text: &str) -> f64 {
    text.parse().expect("the tables above hold numbers")
}

pub(crate) fn diodes() -> Vec<(String, String)> {
    let part = |name: &str, about, middle, size, pads, wire, hole| Part {
        library: "Diode_THT",
        name: format!("Diode_Bridge_Vishay_{name}"),
        about,
        tags: "diode bridge rectifier",
        middle,
        size,
        pads,
        wire,
        hole,
        has_first: true,
    };
    let mut out = Vec::new();
    for (name, wide, deep, pitch, wire, hole) in BRIDGES {
        let about =
            format!("Bridge rectifier, Vishay {name}, wires in a row, {pitch} mm apart, plus is 1");
        let pads = (0..4).map(|i| [f64::from(i) * pitch, 0.0]).collect();
        out.push(part(name, about, [1.5 * pitch, 0.0], [wide, deep], pads, wire, hole));
    }
    for (name, side, pitch, wire, hole) in SQUARES {
        let about =
            format!("Bridge rectifier, Vishay {name}, wires in a square of {pitch} mm, plus is 1");
        let pads = vec![[0.0, 0.0], [0.0, pitch], [pitch, pitch], [pitch, 0.0]];
        out.push(part(name, about, [pitch / 2.0; 2], [side; 2], pads, wire, hole));
    }
    for ([name, kind], side, pitch, inward, wire, hole) in CORNERS {
        let about =
            format!("Bridge rectifier, {kind}, wires in the corners, {pitch} mm apart, plus is 1");
        let near = pitch - inward;
        let mut pads = vec![[0.0, 0.0], [0.0, near], [pitch, near], [pitch, -inward]];
        let middle = [pitch / 2.0, near - pitch / 2.0];
        if name.starts_with("GeneSiC") {
            // The two for alternating current the other way round.
            pads.swap(1, 3);
        }
        let mut one = part("", about, middle, [side; 2], pads, wire, hole);
        one.name = format!("Diode_Bridge_{name}");
        out.push(one);
    }
    // Leads bent down at both sides. Vishay B2M (88898): up to 0.71 x 0.41 mm. MCC DB-1 (DS-353): up to 0.56 mm wide.
    for (kind, width, pitch, size, wire, hole) in [
        ("Vishay MBM", 5.08, 2.54, [3.9, 4.69], 0.82, 1.0),
        ("DB-1", 7.62, 5.08, [6.35, 8.32], 0.65, 0.8),
    ] {
        let about = format!(
            "Bridge rectifier, {kind}, rows {width} mm apart, leads {pitch} mm apart, plus is 1"
        );
        let pads = vec![[0.0, 0.0], [0.0, pitch], [width, pitch], [width, 0.0]];
        let mut one = part("", about, [width / 2.0, pitch / 2.0], size, pads, wire, hole);
        one.name = format!("Diode_Bridge_DIP-4_W{width:.2}mm_P{pitch:.2}mm");
        out.push(one);
    }
    out.iter().map(Part::file).chain(ROUND.map(round)).collect()
}

fn round((size, wide, pitch): (&str, f64, f64)) -> (String, String) {
    let name = format!("Diode_Bridge_Round_D{size}mm");
    let about = format!(
        "Bridge rectifier, round, {size} mm wide, wires in a square of {pitch} mm, plus is 1"
    );
    let (middle, radius) = (pitch / 2.0, wide / 2.0);
    let (from, to) = (middle - radius, middle + radius);
    let mut page =
        Page::part(&name, &about, "diode bridge rectifier WOB", middle, [from - ROOM, to + ROOM]);
    let (a, b) = (from - ROOM, to + ROOM);
    page.shape(&[(a, a), (b, a), (b, b), (a, b)], 0.05, "F.CrtYd");
    let mut text = String::new();
    for (radius, width, layer) in [(radius, 0.1, "F.Fab"), (radius + 0.11, 0.12, "F.SilkS")] {
        let _ = write!(
            text,
            "(fp_circle (center {0} {0}) (end {1} {0}) (stroke (width {width}) (type solid)) (fill no) \
             (layer \"{layer}\"))",
            mm(middle),
            mm(middle + radius)
        );
    }
    // A corner outside of the circle, at the first pad.
    let corner = middle - 0.87 * radius;
    page.line((corner, corner), (corner + 0.8, corner), 0.12, "F.SilkS");
    page.line((corner, corner), (corner, corner + 0.8), 0.12, "F.SilkS");
    for (i, [x, y]) in [[0.0, 0.0], [0.0, pitch], [pitch, pitch], [pitch, 0.0]].iter().enumerate() {
        let (shape, corners) =
            if i == 0 { ("roundrect", " (roundrect_rratio 0.15)") } else { ("circle", "") };
        let _ = write!(
            text,
            "(pad \"{}\" thru_hole {shape} (at {} {}) (size 2 2) (drill 1) \
             (layers \"*.Cu\" \"*.Mask\") (remove_unused_layers no){corners})",
            i + 1,
            mm(*x),
            mm(*y)
        );
    }
    let _ = write!(
        text,
        "(model \"${{KICAD10_3DMODEL_DIR}}/Diode_THT.3dshapes/{name}.step\" \
         (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
    );
    page.add(&text);
    (name, page.write())
}

pub(crate) fn resistors() -> Vec<(String, String)> {
    let mut out = Vec::new();
    // Vishay CSC (31509): a body 0.25 mm shorter than the pins times 2.54 mm, wires of 0.53 x 0.38 mm.
    for pins in 4..=12_u32 {
        let pads: Vec<_> = (0..pins).map(|i| [f64::from(i) * 2.54, 0.0]).collect();
        out.push(Part {
            library: "Resistor_THT",
            name: format!("R_Array_SIP{pins}"),
            about: format!("Resistors in one body, {pins} pins in a row, 2.54 mm apart"),
            tags: "resistor array network SIP",
            middle: [f64::from(pins - 1) * 1.27, 0.0],
            size: [f64::from(pins) * 2.54 - 0.25, 2.49],
            pads,
            wire: 0.65,
            hole: 0.8,
            has_first: true,
        });
    }
    for ([l, w], inner, outer, power) in SHUNTS {
        let (all, between) = (number(outer), number(inner));
        let side = (all - between) / 2.0;
        out.push(Part {
            library: "Resistor_THT",
            name: format!("R_Axial_Shunt_L{l}mm_W{w}mm_PS{inner}mm_P{outer}mm"),
            about: format!(
                "Resistor to measure a current, Vishay CPSL, {power}, 1 and 4 for the current, 2 and 3 to \
                 measure"
            ),
            tags: "resistor shunt four terminals",
            middle: [all / 2.0, 0.0],
            size: [number(l), number(w)],
            pads: [0.0, side, all - side, all].map(|x| [x, 0.0]).to_vec(),
            wire: 0.94,
            hole: 1.5,
            has_first: false,
        });
    }
    out.iter().map(Part::file).collect()
}

impl Part {
    fn file(&self) -> (String, String) {
        assert!(self.hole - self.wire > 0.149, "{}: the wire does not fit", self.name);
        // Less where leads stand near to each other.
        let pad = if self.name.contains("DIP") { self.hole + 0.6 } else { 2.0 * self.hole };
        let ring = pad / 2.0;
        let ([a, b], [x, y]) = (self.middle, self.size.map(|s| s / 2.0));
        let (left, right, up, down) = (a - x, a + x, b - y, b + y);
        // The outermost of body and pads.
        let mut all = [left, right, up, down];
        for [x, y] in &self.pads {
            all[0] = all[0].min(x - ring);
            all[1] = all[1].max(x + ring);
            all[2] = all[2].min(y - ring);
            all[3] = all[3].max(y + ring);
        }
        let [l, r, u, d] = [all[0] - ROOM, all[1] + ROOM, all[2] - ROOM, all[3] + ROOM];
        let mut page = Page::part(&self.name, &self.about, self.tags, a, [u, d]);
        page.shape(&[(l, u), (r, u), (r, d), (l, d)], 0.05, "F.CrtYd");
        if self.has_first {
            let cut = 1.0;
            page.shape(
                &[(left + cut, up), (right, up), (right, down), (left, down), (left, up + cut)],
                0.1,
                "F.Fab",
            );
        } else {
            page.shape(&[(left, up), (right, up), (right, down), (left, down)], 0.1, "F.Fab");
        }
        self.print(&mut page, [left - 0.11, right + 0.11, up - 0.11, down + 0.11], ring + 0.26);
        let mut text = String::new();
        for (i, [x, y]) in self.pads.iter().enumerate() {
            let (shape, round) = match i {
                0 if self.has_first => ("roundrect", " (roundrect_rratio 0.15)"),
                _ => ("circle", ""),
            };
            let _ = write!(
                text,
                "(pad \"{}\" thru_hole {shape} (at {} {}) (size {pad} {pad}) (drill {}) \
                 (layers \"*.Cu\" \"*.Mask\") (remove_unused_layers no){round})",
                i + 1,
                mm(*x),
                mm(*y),
                mm(self.hole)
            );
        }
        let _ = write!(
            text,
            "(model \"${{KICAD10_3DMODEL_DIR}}/{}.3dshapes/{}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))",
            self.library, self.name
        );
        page.add(&text);
        (self.name.clone(), page.write())
    }

    /// Around the body, open where a pad is in the way, and further out where pads are wider than it.
    fn print(&self, page: &mut Page, [left, right, up, down]: [f64; 4], clear: f64) {
        for y in [up, down] {
            let far = |p: &&[f64; 2]| (p[1] - y).abs() < clear;
            // Pads that touch the line push it outwards, if they stand in a row.
            let is_row = self.pads.iter().all(|p| p[1] == self.pads[0][1]);
            let is_near = self.pads.iter().any(|p| far(&p));
            let y = match is_row && is_near {
                true if y < self.middle[1] => self.middle[1] - clear,
                true => self.middle[1] + clear,
                false => y,
            };
            page.line((left, y), (right, y), 0.12, "F.SilkS");
        }
        let row = self.pads.iter().all(|p| p[1] == self.pads[0][1]);
        let (up, down) = match row {
            true => (up.min(self.middle[1] - clear), down.max(self.middle[1] + clear)),
            false => (up, down),
        };
        for x in [left, right] {
            let near = self.pads.iter().any(|p| (p[0] - x).abs() < clear);
            if near {
                let middle = self.middle[1];
                if middle - clear - up > 0.1 {
                    page.line((x, up), (x, middle - clear), 0.12, "F.SilkS");
                    page.line((x, middle + clear), (x, down), 0.12, "F.SilkS");
                }
            } else {
                page.line((x, up), (x, down), 0.12, "F.SilkS");
            }
        }
        if self.has_first {
            // A corner outside of the frame, at the first pad.
            let (x, y) = (left - 0.25, up - 0.25);
            page.line((x, y), (x + 1.5, y), 0.12, "F.SilkS");
            page.line((x, y), (x, y + 1.5), 0.12, "F.SilkS");
        }
    }
}

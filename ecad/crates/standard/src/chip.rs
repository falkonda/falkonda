//! Resistors, ceramic capacitors, inductors, LEDs and resettable fuses: a block with a contact at each end.
//!
//! The pads follow from the sizes of the parts by IPC-7351B, for solder in the middle of the range
//! (`ecad-package`). Each size is that of two makers together, so that the parts of both fit.

use crate::draw::{Page, mm, two_pads};
use ecad_package::{Density, Package, Size};
use std::fmt::Write;

/// Length, width and one contact at the side of the board, each as least and most.
struct Chip {
    /// In inches and in millimetres, as people name them.
    names: &'static str,
    length: [f64; 2],
    width: [f64; 2],
    contact: [f64; 2],
    /// Pads for soldering by hand, as the name has to tell them: how long and how wide.
    by_hand: [f64; 2],
    /// Pads that the makers agree on: the room between them, how long and how wide.
    given: Option<[f64; 3]>,
    /// Pads by the formula stay this far apart at least.
    apart: f64,
}

const fn chip(
    names: &'static str,
    length: [f64; 2],
    width: [f64; 2],
    contact: [f64; 2],
    by_hand: [f64; 2],
) -> Chip {
    Chip { names, length, width, contact, by_hand, given: None, apart: 0.0 }
}

/// Yageo RC_L (I2) and Vishay D/CRCW e3 (T2), the two smallest Yageo and Panasonic ERJ.
const RESISTORS: [Chip; 14] = [
    // With contacts at the long sides: Vishay RCWE and RCL. And Vishay WSL2816.
    chip("0612_1632", [1.40, 1.80], [3.00, 3.40], [0.20, 0.55], [1.18, 3.40]),
    chip("1020_2550", [2.30, 2.70], [4.80, 5.20], [0.25, 0.70], [1.33, 5.20]),
    chip("1225_3264", [3.00, 3.40], [6.10, 6.50], [0.60, 1.00], [1.47, 6.45]),
    chip("2816_7142", [6.85, 7.35], [3.95, 4.45], [1.32, 2.74], [3.20, 4.45]),
    chip("01005_0402", [0.38, 0.42], [0.18, 0.22], [0.07, 0.13], [0.57, 0.30]),
    chip("0201_0603", [0.57, 0.63], [0.27, 0.33], [0.10, 0.20], [0.64, 0.40]),
    chip("0402_1005", [0.95, 1.05], [0.45, 0.55], [0.10, 0.35], [0.72, 0.64]),
    chip("0603_1608", [1.50, 1.70], [0.70, 0.95], [0.10, 0.50], [0.98, 0.95]),
    chip("0805_2012", [1.90, 2.20], [1.10, 1.40], [0.10, 0.55], [1.20, 1.40]),
    chip("1206_3216", [3.00, 3.30], [1.45, 1.75], [0.20, 0.60], [1.30, 1.75]),
    chip("1210_3225", [3.00, 3.40], [2.30, 2.75], [0.20, 0.70], [1.30, 2.65]),
    chip("1218_3246", [3.00, 3.30], [4.45, 4.75], [0.20, 0.60], [1.22, 4.75]),
    chip("2010_5025", [4.85, 5.15], [2.35, 2.65], [0.30, 0.80], [1.40, 2.65]),
    chip("2512_6332", [6.10, 6.50], [2.95, 3.30], [0.30, 0.80], [1.40, 3.35]),
];

/// Kemet X7R commercial, with Samsung CL up to 1812 and Vishay VJ (P) for the others. The two smallest
/// are Samsung's, Kyocera AVX CM's and Murata's (GRM033).
const CAPACITORS: [Chip; 13] = [
    // Kyocera AVX, and Knowles with Kemet.
    chip("0504_1310", [1.02, 1.32], [0.77, 1.27], [0.13, 0.38], [0.83, 1.28]),
    chip("2220_5750", [5.30, 6.10], [4.60, 5.40], [0.25, 1.10], [1.97, 5.40]),
    chip("01005_0402", [0.38, 0.42], [0.18, 0.22], [0.07, 0.14], [0.57, 0.30]),
    chip("0201_0603", [0.57, 0.63], [0.27, 0.33], [0.10, 0.20], [0.64, 0.40]),
    chip("0402_1005", [0.95, 1.05], [0.45, 0.55], [0.15, 0.40], [0.74, 0.62]),
    chip("0603_1608", [1.45, 1.75], [0.65, 0.95], [0.10, 0.50], [1.08, 0.95]),
    chip("0805_2012", [1.80, 2.20], [1.05, 1.45], [0.20, 0.75], [1.18, 1.45]),
    chip("1206_3216", [3.00, 3.40], [1.40, 1.80], [0.20, 0.80], [1.33, 1.80]),
    chip("1210_3225", [2.90, 3.50], [2.30, 2.70], [0.25, 0.90], [1.33, 2.70]),
    chip("1808_4520", [4.20, 5.20], [1.78, 2.31], [0.25, 0.95], [1.72, 2.30]),
    chip("1812_4532", [4.10, 4.90], [2.90, 3.50], [0.25, 1.10], [1.57, 3.40]),
    chip("1825_4564", [4.20, 4.85], [6.00, 6.80], [0.25, 0.95], [1.57, 6.80]),
    chip("2225_5664", [5.20, 6.00], [6.00, 6.80], [0.25, 0.95], [1.80, 6.60]),
];

const fn coil(
    names: &'static str,
    [length, width, contact]: [[f64; 2]; 3],
    apart: f64,
    by_hand: [f64; 2],
) -> Chip {
    Chip { names, length, width, contact, by_hand, given: None, apart }
}

/// Taiyo Yuden BK and LSMC/LSMG, Vishay ILHB and ILBB. Ferrite beads are the same. The contacts can be
/// so long that the pads would nearly meet, so they stay as far apart as Vishay wants them (1210
/// like 1206, which is as long).
const INDUCTORS: [Chip; 7] = [
    coil("0402_1005", [[0.85, 1.15], [0.35, 0.65], [0.15, 0.35]], 0.4, [0.77, 0.64]),
    coil("0603_1608", [[1.40, 1.80], [0.60, 1.00], [0.10, 0.50]], 0.7, [1.05, 0.95]),
    coil("0805_2012", [[1.80, 2.30], [1.05, 1.45], [0.20, 0.80]], 1.0, [1.05, 1.20]),
    coil("1206_3216", [[2.90, 3.50], [1.40, 1.80], [0.20, 0.80]], 2.0, [1.22, 1.90]),
    coil("1210_3225", [[2.90, 3.50], [2.20, 2.80], [0.20, 0.80]], 2.0, [1.42, 2.65]),
    coil("1806_4516", [[4.20, 4.80], [1.40, 1.80], [0.20, 1.00]], 3.0, [1.45, 1.90]),
    coil("1812_4532", [[4.10, 4.90], [2.90, 3.50], [0.20, 1.50]], 3.0, [1.30, 3.40]),
];

const fn fuse(
    names: &'static str,
    length: [f64; 2],
    width: [f64; 2],
    given: [f64; 3],
    by_hand: [f64; 2],
) -> Chip {
    Chip { names, length, width, contact: [0.2, 0.6], by_hand, given: Some(given), apart: 0.0 }
}

/// Bourns MF-PSMF, NSMF, USHT, MSMF, LSMF and Schurter PFTL. They say how long the contacts are at
/// least but not at most, so the pads are those that both recommend.
const FUSES: [Chip; 5] = [
    fuse("0805_2012", [2.00, 2.30], [1.20, 1.50], [1.2, 1.0, 1.5], [1.15, 1.40]),
    fuse("1206_3216", [3.00, 3.50], [1.40, 1.80], [2.0, 1.0, 1.6], [1.42, 1.75]),
    fuse("1210_3225", [3.00, 3.43], [2.35, 2.80], [2.0, 1.0, 2.5], [1.42, 2.65]),
    fuse("1812_4532", [4.37, 4.83], [3.07, 3.41], [2.7, 1.5, 3.2], [1.30, 3.40]),
    fuse("2920_7451", [6.73, 7.98], [4.80, 5.44], [4.6, 2.0, 5.3], [2.10, 5.45]),
];

/// Wuerth WL-SMCW: size, and the pads that they want. Vishay's TLMx1100 and VLMx1300 are the same size
/// as the first. Lead 1 is the cathode.
const LEDS: [Chip; 4] = [
    // Vishay VLMW1500: 0.35 mm between pads of 0.6 mm make its 1.55 mm.
    Chip {
        contact: [0.15, 0.35],
        ..fuse("0402_1005", [0.90, 1.10], [0.40, 0.60], [0.35, 0.6, 0.5], [0.77, 0.64])
    },
    fuse("0603_1608", [1.50, 1.70], [0.70, 0.90], [0.8, 0.8, 0.8], [1.05, 0.95]),
    fuse("0805_2012", [1.90, 2.10], [1.15, 1.35], [1.0, 1.1, 1.3], [1.15, 1.40]),
    fuse("1206_3216", [3.10, 3.30], [1.50, 1.70], [1.6, 1.4, 1.6], [1.42, 1.75]),
];

/// Diodes without leads: AVX SD, and Comchip CDBCT for the largest. Lead 1 is the cathode.
const DIODES: [Chip; 4] = [
    chip("0603_1608", [1.50, 1.70], [0.80, 1.00], [0.30, 0.40], [1.05, 0.95]),
    chip("0805_2012", [1.90, 2.10], [1.20, 1.40], [0.35, 0.55], [1.15, 1.40]),
    chip("2114_3652", [5.10, 5.30], [3.50, 3.70], [1.05, 1.25], [1.85, 3.75]),
    chip("3220_8050", [7.90, 8.10], [4.90, 5.10], [1.85, 2.05], [2.65, 5.15]),
];

/// Fuses that blow once: Littelfuse 435 and 438, TE 0402SFF and 0603SFF.
const SMALL_FUSES: [Chip; 2] = [
    chip("0402_1005", [0.90, 1.10], [0.41, 0.61], [0.15, 0.35], [0.77, 0.64]),
    chip("0603_1608", [1.45, 1.75], [0.65, 0.95], [0.21, 0.51], [1.05, 0.95]),
];

pub(crate) fn resistors() -> Vec<(String, String)> {
    let mut all = all("R", "Resistor", "Resistor_SMD", &RESISTORS);
    all.extend(ROUND.iter().map(Round::file));
    all
}

/// A resistor that is a small rod.
struct Round {
    name: &'static str,
    size: &'static str,
    long: [f64; 2],
    thick: [f64; 2],
    /// The room between the pads, how long and how wide they are.
    pads: [f64; 3],
}

/// Vishay MMU, MMA and MMB (28963), and the pads that they want for both ways of soldering (28707,
/// 28718: those for a wave of solder, which are the larger ones).
const ROUND: [Round; 3] = [
    Round {
        name: "MicroMELF_MMU-0102",
        size: "0102",
        long: [2.1, 2.2],
        thick: [1.0, 1.1],
        pads: [0.7, 1.2, 1.5],
    },
    Round {
        name: "MiniMELF_MMA-0204",
        size: "0204",
        long: [3.4, 3.6],
        thick: [1.3, 1.4],
        pads: [1.5, 1.5, 1.8],
    },
    Round {
        name: "MELF_MMB-0207",
        size: "0207",
        long: [5.65, 5.8],
        thick: [2.0, 2.2],
        pads: [2.8, 2.1, 2.6],
    },
];

impl Round {
    fn file(&self) -> (String, String) {
        let [between, long, wide] = self.pads;
        let (inner, outer) = (between / 2.0, between / 2.0 + long);
        let name = format!("R_{}", self.name);
        let about = format!("Resistor, round, size {}, pads as the maker wants them", self.size);
        let [x, y] = [self.long, self.thick].map(|[least, most]| (least + most) / 4.0);
        let end = [outer + 0.25, y.max(wide / 2.0) + 0.42];
        let text = (x / 2.0).min(1.2 * y).clamp(0.25, 1.0);
        let mut page = Page::flat(&name, &about, "resistor melf", text, [-end[1], end[1]]);
        page.shape(&[(-x, -y), (x, -y), (x, y), (-x, y)], 0.1, "F.Fab");
        let [a, b] = end;
        page.shape(&[(-a, -b), (a, -b), (a, b), (-a, b)], 0.05, "F.CrtYd");
        // Beside the pads, so that they can be seen around the part.
        let line = wide / 2.0 + 0.26;
        for side in [-1.0, 1.0] {
            page.line((-inner, side * line), (inner, side * line), 0.12, "F.SilkS");
        }
        page.add(&two_pads(inner, outer, wide));
        page.add(&format!(
            "(model \"${{KICAD10_3DMODEL_DIR}}/Resistor_SMD.3dshapes/{name}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        ));
        (name, page.write())
    }
}

pub(crate) fn capacitors() -> Vec<(String, String)> {
    all("C", "Capacitor", "Capacitor_SMD", &CAPACITORS)
}

pub(crate) fn inductors() -> Vec<(String, String)> {
    all("L", "Inductor", "Inductor_SMD", &INDUCTORS)
}

pub(crate) fn leds() -> Vec<(String, String)> {
    all("LED", "LED", "LED_SMD", &LEDS)
}

pub(crate) fn fuses() -> Vec<(String, String)> {
    let mut out = all("Fuse", "Fuse", "Fuse", &SMALL_FUSES);
    out.extend(all("Fuse", "Fuse", "Fuse", &FUSES));
    out
}

pub(crate) fn diodes() -> Vec<(String, String)> {
    all("D", "Diode", "Diode_SMD", &DIODES)
}

fn all(letter: &str, what: &str, library: &str, chips: &[Chip]) -> Vec<(String, String)> {
    chips
        .iter()
        .flat_map(|c| [false, true].map(|hand| c.file(letter, what, library, hand)))
        .collect()
}

impl Chip {
    fn file(&self, letter: &str, what: &str, library: &str, by_hand: bool) -> (String, String) {
        let size = |[least, most]: [f64; 2]| Size::between(least, most);
        let package = Package::Chip {
            name: letter.to_owned(),
            length: size(self.length),
            width: size(self.width),
            contact: size(self.contact),
            has_first: false,
        };
        // The pad at the right: its inner and outer end, and its width.
        let pad = |density: Density| -> [f64; 3] {
            let made = package.footprint(density).expect("the sizes above are those of parts");
            let pad = made.pads[1].1;
            [pad.at.0 - pad.size.0 / 2.0, pad.at.0 + pad.size.0 / 2.0, pad.size.1]
        };
        let [mut inner, mut outer, mut wide] = pad(Density::Nominal);
        inner = inner.max(self.apart / 2.0);
        if let Some([between, long, width]) = self.given {
            (inner, outer, wide) = (between / 2.0, between / 2.0 + long, width);
        }
        let is_small = self.length[1] < 0.8;
        let mut long = outer - inner;
        let model = format!("{letter}_{}Metric", self.names);
        let mut name = model.clone();
        let mut room = if self.length[1] < 1.6 { 0.15 } else { 0.25 };
        if by_hand {
            // They reach out as far as the most solder needs, as the tip of the iron goes there.
            // Between them stay 0.4 mm, so that the solder does not join them.
            [long, wide] = self.by_hand;
            // The smallest have no room for that: their pads begin where the others do.
            if !is_small {
                inner = (pad(Density::Most)[1] - long).max(0.2);
            }
            outer = inner + long;
            let _ = write!(name, "_Pad{long:.2}x{wide:.2}mm_HandSolder");
            room = 0.25;
        }
        let half = [self.length, self.width].map(|[least, most]| (least + most) / 4.0);
        let (inch, metric) = self.names.split_once('_').expect("both are there");
        let hand = if by_hand { ", long pads for soldering by hand" } else { "" };
        let by =
            if self.given.is_some() { "pads as the makers want them" } else { "pads by IPC-7351B" };
        let has_cathode = ["LED", "D"].contains(&letter);
        let first = if has_cathode { ", cathode at 1" } else { "" };
        let about = format!("{what}, size {inch} (metric {metric}){first}, {by}{hand}");
        let end = [outer + room, half[1].max(wide / 2.0) + room];
        let tags = what.to_lowercase();
        let text = (half[0] / 2.0).min(1.2 * half[1]).clamp(0.25, 1.0);
        let mut page = Page::flat(&name, &about, &tags, text, [-end[1], end[1]]);
        let [x, y] = half;
        if has_cathode {
            // The corner that is cut shows the cathode.
            let cut = 0.4 * y;
            page.shape(&[(cut - x, -y), (x, -y), (x, y), (-x, y), (-x, cut - y)], 0.1, "F.Fab");
        } else {
            page.shape(&[(-x, -y), (x, -y), (x, y), (-x, y)], 0.1, "F.Fab");
        }
        let [x, y] = end;
        page.shape(&[(-x, -y), (x, -y), (x, y), (-x, y)], 0.05, "F.CrtYd");
        // Printed only between the pads, 0.2 mm away from them.
        let (x, y) = (inner - 0.26, half[1] + 0.11);
        if has_cathode {
            // Around the cathode, so that it shows with the part in place.
            let (left, y) = (-end[0] + 0.01, y.max(wide / 2.0 + 0.24));
            for (a, b) in [((0.0, -y), (left, -y)), ((left, -y), (left, y)), ((left, y), (0.0, y))]
            {
                page.line(a, b, 0.12, "F.SilkS");
            }
        } else if x > 0.1 {
            page.line((-x, -y), (x, -y), 0.12, "F.SilkS");
            page.line((-x, y), (x, y), 0.12, "F.SilkS");
        }
        let mut out = String::new();
        let round = f64::min(0.25 / long.min(wide), 0.25);
        for (number, side) in [("1", -1.0), ("2", 1.0)] {
            let _ = write!(
                out,
                "(pad \"{number}\" smd roundrect (at {} 0) (size {} {}) \
                 (layers \"F.Cu\" \"F.Mask\"{}) (roundrect_rratio {}))",
                mm(side * (outer - long / 2.0)),
                mm(long),
                mm(wide),
                if is_small { "" } else { " \"F.Paste\"" },
                mm(round)
            );
            if is_small {
                // Less solder, and further from the middle: it would join the two pads, or pull the part
                // up at one end.
                let (from, to) = (inner + 0.09, outer - 0.03);
                let _ = write!(
                    out,
                    "(pad \"\" smd roundrect (at {} 0) (size {} {}) (layers \"F.Paste\") (roundrect_rratio 0.25))",
                    mm(side * (from + to) / 2.0),
                    mm(to - from),
                    mm(wide - 0.04)
                );
            }
        }
        // KiCad has no body for these and for the two largest fuses. The program then makes one from the
        // drawing.
        let has_none = self.names.starts_with("0504") || self.names.starts_with("1225");
        if !has_none && (self.given.is_none() || self.length[1] < 4.0) {
            let _ = write!(
                out,
                "(model \"${{KICAD10_3DMODEL_DIR}}/{library}.3dshapes/{model}.step\" \
                 (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
            );
        }
        page.add(&out);
        (name, page.write())
    }
}

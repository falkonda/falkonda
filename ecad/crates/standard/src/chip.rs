//! Resistors and ceramic capacitors: a block with a contact at each end.
//!
//! The pads follow from the sizes of the parts by IPC-7351B, for solder in the middle of the range
//! (`ecad-package`). Each size is that of two makers together, so that the parts of both fit.

use crate::draw::{Page, mm};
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
}

const fn chip(
    names: &'static str,
    length: [f64; 2],
    width: [f64; 2],
    contact: [f64; 2],
    by_hand: [f64; 2],
) -> Chip {
    Chip { names, length, width, contact, by_hand }
}

/// Yageo RC_L (I2) and Vishay D/CRCW e3 (T2).
const RESISTORS: [Chip; 8] = [
    chip("0402_1005", [0.95, 1.05], [0.45, 0.55], [0.10, 0.35], [0.72, 0.64]),
    chip("0603_1608", [1.50, 1.70], [0.70, 0.95], [0.10, 0.50], [0.98, 0.95]),
    chip("0805_2012", [1.90, 2.20], [1.10, 1.40], [0.10, 0.55], [1.20, 1.40]),
    chip("1206_3216", [3.00, 3.30], [1.45, 1.75], [0.20, 0.60], [1.30, 1.75]),
    chip("1210_3225", [3.00, 3.40], [2.30, 2.75], [0.20, 0.70], [1.30, 2.65]),
    chip("1218_3246", [3.00, 3.30], [4.45, 4.75], [0.20, 0.60], [1.22, 4.75]),
    chip("2010_5025", [4.85, 5.15], [2.35, 2.65], [0.30, 0.80], [1.40, 2.65]),
    chip("2512_6332", [6.10, 6.50], [2.95, 3.30], [0.30, 0.80], [1.40, 3.35]),
];

/// Kemet X7R commercial, with Samsung CL up to 1812 and Vishay VJ (P) for the others.
const CAPACITORS: [Chip; 9] = [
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

pub(crate) fn resistors() -> Vec<(String, String)> {
    all("R", "Resistor", &RESISTORS)
}

pub(crate) fn capacitors() -> Vec<(String, String)> {
    all("C", "Capacitor", &CAPACITORS)
}

fn all(letter: &str, what: &str, chips: &[Chip]) -> Vec<(String, String)> {
    chips.iter().flat_map(|c| [false, true].map(|hand| c.file(letter, what, hand))).collect()
}

impl Chip {
    fn file(&self, letter: &str, what: &str, by_hand: bool) -> (String, String) {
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
        let mut long = outer - inner;
        let model = format!("{letter}_{}Metric", self.names);
        let mut name = model.clone();
        let mut room = if self.length[1] < 1.6 { 0.15 } else { 0.25 };
        if by_hand {
            // They reach out as far as the most solder needs, as the tip of the iron goes there.
            // Between them stay 0.4 mm, so that the solder does not join them.
            [long, wide] = self.by_hand;
            inner = (pad(Density::Most)[1] - long).max(0.2);
            outer = inner + long;
            let _ = write!(name, "_Pad{long:.2}x{wide:.2}mm_HandSolder");
            room = 0.25;
        }
        let half = [self.length, self.width].map(|[least, most]| (least + most) / 4.0);
        let (inch, metric) = self.names.split_once('_').expect("both are there");
        let hand = if by_hand { ", long pads for soldering by hand" } else { "" };
        let about = format!("{what}, size {inch} (metric {metric}), pads by IPC-7351B{hand}");
        let end = [outer + room, half[1].max(wide / 2.0) + room];
        let tags = what.to_lowercase();
        let text = (half[0] / 2.0).min(1.2 * half[1]).clamp(0.25, 1.0);
        let mut page = Page::flat(&name, &about, &tags, text, [-end[1], end[1]]);
        for ([x, y], width, layer) in [(half, 0.1, "F.Fab"), (end, 0.05, "F.CrtYd")] {
            page.shape(&[(-x, -y), (x, -y), (x, y), (-x, y)], width, layer);
        }
        // Printed only between the pads, 0.2 mm away from them.
        let (x, y) = (inner - 0.26, half[1] + 0.11);
        if x > 0.1 {
            page.line((-x, -y), (x, -y), 0.12, "F.SilkS");
            page.line((-x, y), (x, y), 0.12, "F.SilkS");
        }
        let mut out = String::new();
        let round = f64::min(0.25 / long.min(wide), 0.25);
        for (number, side) in [("1", -1.0), ("2", 1.0)] {
            let _ = write!(
                out,
                "(pad \"{number}\" smd roundrect (at {} 0) (size {} {}) \
                 (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio {}))",
                mm(side * (outer - long / 2.0)),
                mm(long),
                mm(wide),
                mm(round)
            );
        }
        let _ = write!(
            out,
            "(model \"${{KICAD10_3DMODEL_DIR}}/{what}_SMD.3dshapes/{model}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        );
        page.add(&out);
        (name, page.write())
    }
}

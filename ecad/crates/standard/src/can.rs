//! Electrolytic capacitors: an upright can on a square foot of plastic, with a flat lead to each side.

use crate::draw::{Page, ROOM, two_pads};

/// How thick the can is, how high (as the names have it), and the pads that two makers want: the room
/// between them, how long and how wide.
struct Can {
    thick: &'static str,
    heights: &'static [&'static str],
    /// Those that work either way round.
    both_ways: &'static [&'static str],
    pads: [f64; 3],
}

/// The foot is 0.3 mm longer than the can is thick (Kyocera AVX APA, Lelon VEJ). The leads are at
/// most 1.3 mm wide. Pads: 4 mm Nichicon and Panasonic FK, 5 and 6.3 mm Nichicon and AVX, 8 mm (low)
/// Nichicon with the length of Panasonic, 8 mm (high) and 10 mm AVX and Panasonic.
const CANS: [Can; 6] = [
    Can {
        thick: "4",
        heights: &["3", "3.9", "4.5", "5.3", "5.4", "5.7", "5.8"],
        both_ways: &["5.4", "5.8"],
        pads: [1.0, 2.6, 1.6],
    },
    Can {
        thick: "5",
        heights: &["3", "3.9", "4.4", "4.5", "5.3", "5.4", "5.7", "5.8", "5.9"],
        both_ways: &["5.4", "5.8"],
        pads: [1.4, 3.0, 1.6],
    },
    Can {
        thick: "6.3",
        heights: &[
            "3", "3.9", "4.5", "4.9", "5.2", "5.3", "5.4", "5.7", "5.8", "5.9", "7.7", "9.9",
        ],
        both_ways: &["5.4", "5.8", "7.7"],
        pads: [1.9, 3.5, 1.6],
    },
    Can {
        thick: "8",
        heights: &["5.4", "6.2", "6.5", "6.7", "6.9"],
        both_ways: &["5.4", "6.2"],
        pads: [2.1, 4.0, 2.5],
    },
    Can {
        thick: "8",
        heights: &["10", "10.5", "11.9"],
        both_ways: &["10.2"],
        pads: [3.1, 4.2, 2.2],
    },
    Can {
        thick: "10",
        heights: &["7.7", "7.9", "10", "10.5", "12.5", "12.6", "14.3"],
        both_ways: &["10.2"],
        pads: [4.5, 4.4, 2.2],
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    let one = |c: &Can| {
        let plus = c.heights.iter().map(|high| c.file(high, true));
        plus.chain(c.both_ways.iter().map(|high| c.file(high, false))).collect::<Vec<_>>()
    };
    CANS.iter().flat_map(one).collect()
}

impl Can {
    fn file(&self, high: &str, has_plus: bool) -> (String, String) {
        let thick: f64 = self.thick.parse().expect("it is a number");
        let [between, long, wide] = self.pads;
        let (inner, outer) = (between / 2.0, between / 2.0 + long);
        let name = format!("{}_Elec_{}x{high}", if has_plus { "CP" } else { "C" }, self.thick);
        let kind = if has_plus { ", plus at 1" } else { ", works either way round" };
        let about = format!(
            "Electrolytic capacitor, {} mm thick, {high} mm high{kind}, pads as the makers want them",
            self.thick
        );
        let half = thick / 2.0 + 0.15;
        // Corners are cut at the side of the plus.
        let cut = if has_plus { (thick / 4.0).min(1.0) } else { 0.0 };
        let foot = |half: f64| {
            let mut all = vec![(half, -half), (half, half), (cut - half, half)];
            if has_plus {
                all.extend([(-half, half - cut), (-half, cut - half)]);
            }
            all.push((cut - half, -half));
            all
        };
        let top = half + ROOM;
        let mut page = Page::flat(
            &name,
            &about,
            "capacitor electrolytic",
            (thick / 6.0).min(1.0),
            [-top, top],
        );
        page.round(thick / 2.0, 0.0, "F.Fab", 0.1);
        page.shape(&foot(half), 0.1, "F.Fab");
        // Other parts may stand beside the pads, at the corners of the foot.
        let (far, near) = (outer + ROOM, wide / 2.0 + ROOM);
        let mut around = Vec::new();
        for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            let mut corner = [(far * x, near * y), (top * x, near * y), (top * x, top * y)];
            if x * y < 0.0 {
                corner.reverse();
            }
            around.extend(corner);
        }
        page.shape(&around, 0.05, "F.CrtYd");
        // The foot, open where the pads are.
        let (edge, open) = (half + 0.11, wide / 2.0 + 0.26);
        for side in [-1.0, 1.0] {
            let y = side * edge;
            page.line((edge, side * open), (edge, y), 0.12, "F.SilkS");
            page.line((edge, y), (cut - edge, y), 0.12, "F.SilkS");
            if has_plus {
                let to = edge - cut;
                page.line((cut - edge, y), (-edge, side * to), 0.12, "F.SilkS");
                if to > open {
                    page.line((-edge, side * to), (-edge, side * open), 0.12, "F.SilkS");
                }
            } else {
                page.line((-edge, y), (-edge, side * open), 0.12, "F.SilkS");
            }
        }
        if has_plus {
            // A plus outside, where it can be seen with the part in place.
            let arm = thick / 16.0;
            let (x, y) = (-edge - 0.16 - arm, -open - 0.1 - arm);
            page.line((x - arm, y), (x + arm, y), 0.12, "F.SilkS");
            page.line((x, y - arm), (x, y + arm), 0.12, "F.SilkS");
        }
        page.add(&two_pads(inner, outer, wide));
        page.add(&format!(
            "(model \"${{KICAD10_3DMODEL_DIR}}/Capacitor_SMD.3dshapes/{name}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))",
        ));
        (name, page.write())
    }
}

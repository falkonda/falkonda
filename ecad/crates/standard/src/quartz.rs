//! Crystals: those for the surface by the sheets of the makers, and watch crystals in a small can.

use crate::draw::{BY_HAND, Page, ROOM, mm};
use std::fmt::Write;

struct Crystal {
    /// Of the name, with the size of the body at its end.
    name: &'static str,
    pins: usize,
    /// The middle of the pad at the right below, and its size.
    at: [f64; 2],
    size: [f64; 2],
    has_hand: bool,
    has_body: bool,
}

const fn two(name: &'static str, x: f64, size: [f64; 2]) -> Crystal {
    Crystal { name, pins: 2, at: [x, 0.0], size, has_hand: true, has_body: true }
}

const fn four(name: &'static str, at: [f64; 2], size: [f64; 2]) -> Crystal {
    Crystal { name, pins: 4, at, size, has_hand: true, has_body: true }
}

const CRYSTALS: [Crystal; 25] = [
    // The sheets of Micro Crystal.
    two("Crystal_SMD_MicroCrystal_CC4V-T1A-2Pin_5.0x1.9mm", 2.1, [1.3, 2.2]),
    two("Crystal_SMD_MicroCrystal_CC5V-T1A-2Pin_4.1x1.5mm", 1.7, [1.1, 1.9]),
    two("Crystal_SMD_MicroCrystal_CC7V-T1A-2Pin_3.2x1.5mm", 1.25, [1.0, 1.8]),
    two("Crystal_SMD_MicroCrystal_CC8V-T1A-2Pin_2.0x1.2mm", 0.75, [0.8, 1.5]),
    two("Crystal_SMD_MicroCrystal_CM9V-T1A-2Pin_1.6x1.0mm", 0.6, [0.6, 1.2]),
    // The size of a CC7V, which other makers have too.
    Crystal { has_hand: false, ..two("Crystal_SMD_3215-2Pin_3.2x1.5mm", 1.25, [1.0, 1.8]) },
    // Abracon.
    Crystal { has_body: false, ..two("Crystal_SMD_Abracon_ABM3-2Pin_5.0x3.2mm", 2.05, [1.9, 2.4]) },
    Crystal {
        has_hand: false,
        has_body: false,
        ..two("Crystal_SMD_Abracon_ABM7-2Pin_6.0x3.5mm", 2.15, [1.9, 2.6])
    },
    Crystal {
        has_hand: false,
        ..four("Crystal_SMD_Abracon_ABM3B-4Pin_5.0x3.2mm", [2.0, 1.2], [1.8, 1.2])
    },
    // Seiko Epson. The last two sizes are those of a whole kind, by the lands of FA-128 and FA-238.
    Crystal {
        has_hand: false,
        has_body: false,
        ..four("Crystal_SMD_SeikoEpson_FA128-4Pin_2.0x1.6mm", [0.725, 0.575], [0.95, 0.85])
    },
    four("Crystal_SMD_SeikoEpson_FA238-4Pin_3.2x2.5mm", [1.1, 0.8], [1.4, 1.2]),
    four("Crystal_SMD_SeikoEpson_FA238V-4Pin_3.2x2.5mm", [1.2, 0.95], [1.4, 1.2]),
    four("Crystal_SMD_SeikoEpson_TSX3225-4Pin_3.2x2.5mm", [1.1, 0.8], [1.4, 1.15]),
    Crystal {
        has_body: false,
        ..four("Crystal_SMD_SeikoEpson_MC146-4Pin_6.7x1.5mm", [3.15, 0.45], [1.2, 0.6])
    },
    Crystal {
        has_body: false,
        ..four("Crystal_SMD_SeikoEpson_MC156-4Pin_7.1x2.5mm", [2.54, 1.25], [1.2, 1.5])
    },
    Crystal {
        has_body: false,
        ..four("Crystal_SMD_SeikoEpson_MC306-4Pin_8.0x3.2mm", [2.75, 1.6], [1.3, 1.9])
    },
    Crystal {
        has_body: false,
        ..two("Crystal_SMD_SeikoEpson_MC405-2Pin_9.6x4.1mm", 4.0, [4.1, 4.1])
    },
    Crystal {
        has_body: false,
        ..four("Crystal_SMD_SeikoEpson_MC406-4Pin_9.6x4.1mm", [4.0, 1.16], [4.1, 1.52])
    },
    four("Crystal_SMD_SeikoEpson_MA406-4Pin_11.7x4.0mm", [4.8, 1.8], [1.8, 1.9]),
    two("Crystal_SMD_SeikoEpson_MA505-2Pin_12.7x5.1mm", 5.55, [4.1, 5.6]),
    four("Crystal_SMD_SeikoEpson_MA506-4Pin_12.7x5.1mm", [5.55, 1.775], [4.1, 2.05]),
    Crystal {
        has_hand: false,
        ..four("Crystal_SMD_2016-4Pin_2.0x1.6mm", [0.725, 0.575], [0.95, 0.85])
    },
    // 1.9 by 1.1 mm, 3.7 mm from middle to middle, and 1.2 mm between them make the 2.3 mm of the sheet.
    Crystal {
        has_body: false,
        ..four("Crystal_SMD_EuroQuartz_MJ-4Pin_5.0x3.2mm", [1.85, 1.15], [1.9, 1.1])
    },
    four("Crystal_SMD_3225-4Pin_3.2x2.5mm", [1.1, 0.8], [1.4, 1.2]),
    // A ceramic resonator of Murata, with its two capacitors inside.
    Crystal { pins: 3, ..two("Resonator_SMD_Murata_CSTxExxV-3Pin_3.0x1.1mm", 1.2, [0.4, 1.9]) },
];

/// A can with wires, that stands or lies.
struct Can {
    /// The middle part of the name.
    kind: &'static str,
    ways: &'static [&'static str],
    /// How wide it is where the wires leave it, how thick, and its length.
    size: [f64; 3],
    pins: usize,
    /// From the first hole to the last one.
    pitch: f64,
    pad: f64,
    hole: f64,
    /// From the holes to a can that lies, so that the wires can be bent.
    start: f64,
}

const STANDING: &[&str] = &["Vertical"];
const ANY: &[&str] = &["Vertical", "Horizontal", "Horizontal_1EP_style1", "Horizontal_1EP_style2"];

/// Micro Crystal, sheet of the DS series 8.5: the wires are 0.26, 0.21 and 0.19 mm thick and leave the can
/// 0.7 mm apart or less. They are spread on the board, as KiCad has them.
const fn watch(kind: &'static str, ways: &'static [&'static str], size: [f64; 2], p: f64) -> Can {
    let start = if size[0] > 1.5 { 2.5 } else { 2.0 };
    let size = [size[0], size[0], size[1]];
    Can { kind, ways, size, pins: 2, pitch: p, pad: 1.0, hole: 0.5, start }
}

/// Wires of 0.43 mm, up to 0.05 more, and 0.35 mm for the small ones.
const fn holder(kind: &'static str, ways: &'static [&'static str], size: [f64; 3], p: f64) -> Can {
    let start = if size[0] > 9.0 { 2.5 } else { 1.5 };
    Can { kind, ways, size, pins: 2, pitch: p, pad: 1.5, hole: 0.8, start }
}

const CANS: [Can; 13] = [
    watch("DS26_D2.0mm_L6.0mm", ANY, [2.0, 6.0], 1.9),
    watch("DS15_D1.5mm_L5.0mm", ANY, [1.5, 5.0], 1.7),
    // The sheet says 4.45 mm now.
    watch("DS10_D1.0mm_L4.3mm", ANY, [1.0, 4.45], 1.5),
    watch("Round_D2.0mm", STANDING, [2.0, 6.0], 1.9),
    watch("Round_D1.5mm", STANDING, [1.5, 5.0], 1.7),
    watch("Round_D1.0mm", STANDING, [1.0, 4.45], 1.5),
    // Sheets of several makers of the holders HC-49/U, HC-51/U and HC-52/U (UM-1 is 8 mm high, UM-5 6 mm).
    holder("HC49-U", ANY, [11.05, 4.65, 13.46], 4.88),
    Can { pins: 3, ..holder("HC49-U-3Pin", STANDING, [11.05, 4.65, 13.46], 4.88) },
    Can { pad: 2.3, hole: 1.2, ..holder("HC51-U", STANDING, [19.23, 9.3, 0.0], 12.34) },
    holder("HC52-8mm", ANY, [7.9, 3.2, 8.0], 3.76),
    holder("HC52-6mm", ANY, [7.9, 3.2, 6.0], 3.76),
    holder("HC52-U", STANDING, [7.9, 3.2, 0.0], 3.76),
    Can { pins: 3, ..holder("HC52-U-3Pin", STANDING, [7.9, 3.2, 0.0], 3.76) },
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = crate::wire::crystals();
    for crystal in &CRYSTALS {
        out.push(crystal.file(false));
        if crystal.has_hand {
            out.push(crystal.file(true));
        }
    }
    for can in &CANS {
        out.extend(can.ways.iter().map(|way| can.file(way)));
    }
    out
}

fn model(name: &str) -> String {
    format!(
        "(model \"${{KICAD10_3DMODEL_DIR}}/Crystal.3dshapes/{name}.step\" \
         (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
    )
}

fn flat_pad(number: usize, [x, y]: [f64; 2], [w, h]: [f64; 2]) -> String {
    format!(
        "(pad \"{number}\" smd roundrect (at {} {}) (size {} {}) \
         (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio {}))",
        mm(x),
        mm(y),
        mm(w),
        mm(h),
        mm((0.25 / w.min(h)).min(0.25))
    )
}

impl Crystal {
    fn file(&self, by_hand: bool) -> (String, String) {
        let name = format!("{}{}", self.name, if by_hand { "_HandSoldering" } else { "" });
        let sizes = self.name.rsplit('_').next().and_then(|t| t.strip_suffix("mm"));
        let (long, wide) = sizes.and_then(|t| t.split_once('x')).expect("the name ends with sizes");
        let [x, y] = [long, wide].map(|t| t.parse::<f64>().expect("a size") / 2.0);
        let (mut at, mut size) = (self.at, self.size);
        if by_hand && self.pins == 3 {
            // To both sides, as each pad is in the middle.
            size[1] += 1.2;
        } else if by_hand {
            // The outer end goes further out, along the pad.
            let i = usize::from(self.pins == 4 && size[1] > size[0]);
            size[i] += BY_HAND;
            at[i] += BY_HAND / 2.0;
        }
        let what = if self.pins == 3 { "Ceramic resonator" } else { "Crystal" };
        let more = if by_hand { ", longer pads for soldering by hand" } else { "" };
        let about = format!("{what} for the surface, {} pads, {long} x {wide} mm{more}", self.pins);
        let [out_x, out_y] = [0, 1].map(|i| at[i] + size[i] / 2.0);
        let end = [x.max(out_x) + ROOM, y.max(out_y) + ROOM];
        let inside = (0.3 * x).clamp(0.25, 1.0);
        let tags = if self.pins == 3 { "ceramic resonator filter" } else { "crystal quartz" };
        let mut page = Page::flat(&name, &about, tags, inside, [-end[1], end[1]]);
        page.shape(&[(-x, -y), (x, -y), (x, y), (-x, y)], 0.1, "F.Fab");
        let [a, b] = end;
        page.shape(&[(-a, -b), (a, -b), (a, b), (-a, b)], 0.05, "F.CrtYd");
        // Beside the body: from corner to corner where the pads are narrower, else between them.
        let line = y + 0.11;
        let is_free = line - out_y > 0.25;
        let to = if is_free { x + 0.11 } else { at[0] - size[0] / 2.0 - 0.26 };
        for side in [-1.0, 1.0] {
            if to > 0.15 && self.pins != 3 {
                page.line((-to, side * line), (to, side * line), 0.12, "F.SilkS");
            }
        }
        // At the short ends, where the pads leave room.
        let clear = at[1] - size[1] / 2.0 - 0.26;
        let edge = x + 0.11;
        for side in [-1.0, 1.0] {
            if self.pins == 3 {
                page.line((side * (edge + 0.1), -y), (side * (edge + 0.1), y), 0.12, "F.SilkS");
            } else if edge - out_x > 0.25 {
                page.line((side * edge, -line), (side * edge, line), 0.12, "F.SilkS");
            } else if clear > 0.15 {
                page.line((side * edge, -clear), (side * edge, clear), 0.12, "F.SilkS");
            }
        }
        // Points at the first pad. One of these has it at the right, as nothing depends on it.
        let is_turned = self.name.contains("_3215-");
        let side = if is_turned { 1.0 } else { -1.0 };
        let tip = side * (x.max(out_x) + if self.pins == 3 { 0.45 } else { 0.25 });
        page.fill(
            &[(tip, at[1]), (tip + side * 0.34, at[1] - 0.24), (tip + side * 0.34, at[1] + 0.24)],
            "F.SilkS",
        );
        let mut out = String::new();
        let places: &[[f64; 2]] = match self.pins {
            2 => &[[-1.0, 0.0], [1.0, 0.0]],
            3 => &[[-1.0, 0.0], [0.0, 0.0], [1.0, 0.0]],
            _ => &[[-1.0, 1.0], [1.0, 1.0], [1.0, -1.0], [-1.0, -1.0]],
        };
        for (i, [sx, sy]) in places.iter().enumerate() {
            let sx = if is_turned { -sx } else { *sx };
            out += &flat_pad(i + 1, [sx * at[0], sy * at[1]], size);
        }
        if self.has_body {
            out += &model(self.name);
        }
        page.add(&out);
        (name, page.write())
    }
}

impl Can {
    fn file(&self, way: &str) -> (String, String) {
        let name = format!("Crystal_{}_{way}", self.kind);
        let ([wide, thick, long], pitch, pad) = (self.size, self.pitch, self.pad);
        let (middle, ring) = (pitch / 2.0, pad / 2.0);
        let (x, y) = (wide / 2.0, thick / 2.0);
        let is_lying = way.starts_with("Horizontal");
        let has_copper = way.contains("1EP");
        let has_holes = way.ends_with("style2");
        let how = match (is_lying, has_copper, has_holes) {
            (false, ..) => "standing",
            (true, false, _) => "lying",
            (true, _, false) => "lying on copper that it can be soldered to",
            (true, _, true) => "lying on copper, with holes for a wire over it",
        };
        let what = if wide == thick { "Watch crystal in a round can" } else { "Crystal in a can" };
        let more = if self.pins == 3 { ", the wire in the middle is the can" } else { "" };
        let tall = if long > 0.0 { format!(" x {}", mm(long)) } else { String::new() };
        let sizes = format!("{} x {}{tall} mm", mm(wide), mm(thick));
        let about = format!("{what}, {sizes}, {how}, wires {} mm apart{more}", mm(pitch));
        // Copper below, and how far from the middle the holes for a wire are.
        let copper = [wide + 0.5, long];
        let (tie, tie_hole) = if wide == thick { (1.0, 0.5) } else { (1.2, 0.8) };
        let beside = copper[0] / 2.0 + 0.25;
        let mut across = x.max(middle + ring);
        let (mut up, mut down) = (ring.max(y), ring.max(y));
        if is_lying {
            (up, down) = (ring, self.start + long);
        }
        if has_copper {
            across = across.max(copper[0] / 2.0);
        }
        if has_holes {
            across = across.max(beside + tie / 2.0);
        }
        (across, up, down) = (across + ROOM, up + ROOM, down + ROOM);
        let mut page = Page::part(&name, &about, "crystal quartz", middle, [-up, down]);
        let (left, right) = (middle - across, middle + across);
        page.shape(&[(left, -up), (right, -up), (right, down), (left, down)], 0.05, "F.CrtYd");
        let mut out = String::new();
        // What is printed stays so far from the middle of a pad.
        let clear = ring + 0.26;
        if is_lying {
            let end = self.start + long;
            let frame = |by: f64| {
                let (a, b) = (middle - x - by, middle + x + by);
                [(a, self.start - by), (b, self.start - by), (b, end + by), (a, end + by)]
            };
            page.shape(&frame(0.0), 0.1, "F.Fab");
            for (hole, side) in [(0.0, -1.0), (pitch, 1.0)] {
                // The wires of the round ones leave the can beside each other.
                let foot = if wide == thick { middle + side * 0.15 * thick } else { hole };
                page.line((hole, 0.0), (foot, self.start), 0.1, "F.Fab");
            }
            if !has_copper {
                page.shape(&frame(0.11), 0.12, "F.SilkS");
                for hole in [0.0, pitch] {
                    if wide != thick && self.start - 0.11 - clear > 0.15 {
                        page.line((hole, clear), (hole, self.start - 0.11), 0.12, "F.SilkS");
                    }
                }
            } else {
                let to = copper[0] / 2.0 + 0.27;
                page.line((middle - to, end + 0.27), (middle + to, end + 0.27), 0.12, "F.SilkS");
            }
        } else {
            for (by, width, layer) in [(0.0, 0.1, "F.Fab"), (0.11, 0.12, "F.SilkS")] {
                // Round at both ends. What is printed keeps away from the pads.
                let mut high = y + by;
                if layer == "F.SilkS" {
                    high = high.max(clear);
                }
                let turn = x - y;
                let from = middle - turn.max(0.0);
                let to = middle + turn.max(0.0);
                let is_open = layer == "F.SilkS" && x + by < middle + clear;
                if is_open {
                    page.line((0.0, -high), (pitch, -high), width, layer);
                    page.line((0.0, high), (pitch, high), width, layer);
                    continue;
                }
                if turn > 0.0 {
                    page.line((from, -high), (to, -high), width, layer);
                    page.line((from, high), (to, high), width, layer);
                }
                for (foot, side) in [(from, -1.0), (to, 1.0)] {
                    let _ = write!(
                        out,
                        "(fp_arc (start {0} {1}) (mid {2} 0) (end {0} {3}) \
                         (stroke (width {width}) (type solid)) (layer \"{layer}\"))",
                        mm(foot),
                        mm(side * -high),
                        mm(foot + side * high),
                        mm(side * high)
                    );
                }
            }
        }
        let drilled = |number: usize, shape: &str, [x, y]: [f64; 2], pad: f64, hole: f64| {
            format!(
                "(pad \"{number}\" thru_hole {shape} (at {} {}) (size {pad} {pad}) (drill {hole}) \
                 (layers \"*.Cu\" \"*.Mask\") (remove_unused_layers no))",
                mm(x),
                mm(y)
            )
        };
        for i in 0..self.pins {
            let x = i as f64 * pitch / (self.pins - 1) as f64;
            out += &drilled(i + 1, "circle", [x, 0.0], pad, self.hole);
        }
        let at = self.start + long / 2.0;
        if has_copper {
            out += &flat_pad(3, [middle, at], copper);
        }
        if has_holes {
            for side in [-1.0, 1.0] {
                out += &drilled(3, "rect", [middle + side * beside, at], tie, tie_hole);
            }
        }
        // KiCad has no bodies for the small ones that lie.
        if !is_lying || !self.kind.starts_with("DS") {
            out += &model(&name);
        }
        page.add(&out);
        (name, page.write())
    }
}

//! Steel spacers of Würth that are soldered to the surface: rings of copper around a hole that is not
//! plated. Sizes from the sheets of one or two heights of each series, as all heights stand on the same ring.

use crate::draw::{Page, ROOM, mm};
use std::f64::consts::{FRAC_PI_4, PI};
use std::fmt::Write;

struct Spacer {
    name: &'static str,
    /// Of the order number, before and after the height.
    code: [&'static str; 2],
    /// In tenths of a millimetre.
    heights: &'static [u32],
    kind: Kind,
    about: &'static str,
    /// The largest diameter of the steel, and the hole in the board.
    body: f64,
    hole: f64,
    /// Where the copper around it begins and ends.
    pad: [f64; 2],
    /// Where solder paste begins and ends, and the gap between its parts.
    paste: [f64; 3],
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    /// The name says how deep the thread is.
    Deep,
    /// The same without a hole in the board.
    Closed,
    /// A pin in a small hole holds it in place while it is soldered.
    Pin,
    Reverse,
    Rivet,
    /// With the thread outside, and a pin as well.
    Bolt,
}

const WHOLE: &[u32] = &[10, 20, 30, 40, 50, 60, 70, 80, 90, 100];
const M3: &[u32] = &[10, 15, 20, 25, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160];
const REVERSE: &[u32] = &[26, 31, 36, 41, 46, 51, 56, 66, 76, 86, 96, 106, 116];
const LOW: &[u32] = &[25, 30, 35, 40, 45, 50, 60];

const THREAD: &str = "thread inside";
const BORE: &str = "hole through it";

const SMALL: Spacer = Spacer {
    name: "WA-SMSI-M1.6",
    code: ["9774", "633"],
    heights: &[5, 10, 15, 20, 25, 30],
    kind: Kind::Plain,
    about: THREAD,
    body: 3.3,
    hole: 2.1,
    pad: [2.1, 4.0],
    paste: [2.2, 3.8, 0.4],
};
const M2: Spacer = Spacer {
    name: "WA-SMSI-M2",
    code: ["9774", "243"],
    heights: &[5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 60, 70, 80],
    body: 4.35,
    hole: 3.0,
    pad: [3.0, 5.3],
    paste: [3.1, 5.2, 0.6],
    ..SMALL
};
const M2_5: Spacer = Spacer {
    name: "WA-SMSI-M2.5",
    code: ["9774", "151"],
    heights: &[5, 10, 15, 20, 25, 27, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100],
    body: 5.1,
    hole: 3.7,
    pad: [3.7, 6.0],
    paste: [3.8, 5.9, 0.65],
    ..SMALL
};
const LARGE: Spacer = Spacer {
    name: "WA-SMSI-M3",
    code: ["9774", "360"],
    heights: &[
        5, 10, 15, 20, 25, 27, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160,
    ],
    body: 6.0,
    hole: 4.4,
    pad: [4.4, 7.4],
    paste: [4.5, 7.3, 0.8],
    ..SMALL
};
const M4: Spacer = Spacer {
    name: "WA-SMSI-M4",
    code: ["9774", "482"],
    heights: WHOLE,
    body: 8.2,
    hole: 5.4,
    pad: [5.4, 9.4],
    paste: [5.5, 9.3, 0.8],
    ..SMALL
};

const SPACERS: &[Spacer] = &[
    SMALL,
    Spacer { code: ["9773", "6334"], heights: &[35, 40, 45, 50, 60], kind: Kind::Deep, ..SMALL },
    Spacer {
        code: ["9773", "6330"],
        heights: LOW,
        kind: Kind::Closed,
        hole: 0.0,
        pad: [0.0, 4.0],
        paste: [0.0, 3.8, 0.3],
        ..SMALL
    },
    Spacer {
        code: ["9773", "6332"],
        heights: LOW,
        kind: Kind::Pin,
        hole: 1.0,
        pad: [1.0, 4.0],
        paste: [0.0, 3.8, 1.1],
        ..SMALL
    },
    M2,
    M2_5,
    LARGE,
    M4,
    Spacer {
        name: "WA-SMST-2.25mm",
        code: ["9774", "943"],
        heights: &[10, 15, 20, 25, 30, 35, 40, 45, 50, 60, 70, 80],
        about: BORE,
        ..M2
    },
    Spacer {
        name: "WA-SMST-2.7mm",
        code: ["9774", "951"],
        heights: &[10, 15, 20, 25, 30, 40, 50, 55, 60, 65, 70, 80, 90, 100],
        about: BORE,
        ..M2_5
    },
    Spacer { name: "WA-SMST-3.3mm", code: ["9774", "960"], heights: M3, about: BORE, ..LARGE },
    Spacer { name: "WA-SMST-4.5mm", code: ["9774", "982"], about: BORE, ..M4 },
    Spacer {
        name: "WA-SMSR-3.2mm",
        code: ["9775", "960"],
        heights: REVERSE,
        kind: Kind::Reverse,
        about: "hole through it, put through the board from the back",
        pad: [4.5, 7.4],
        ..LARGE
    },
    Spacer {
        name: "WA-SMSR-M3",
        code: ["9775", "360"],
        heights: REVERSE,
        kind: Kind::Reverse,
        about: "thread inside, put through the board from the back",
        pad: [4.5, 7.4],
        ..LARGE
    },
    Spacer {
        name: "WA-SMSSR-3.3mm",
        code: ["9776", "960"],
        heights: &[20, 25, 30, 40, 50, 60, 70, 80, 90, 100],
        kind: Kind::Rivet,
        about: "held by a rivet that snaps in",
        ..LARGE
    },
    Spacer {
        name: "WA-SMSE-ExternalM3",
        code: ["9771", "360"],
        heights: &[50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150],
        kind: Kind::Bolt,
        about: "thread M3 outside",
        hole: 1.0,
        pad: [1.0, 7.4],
        paste: [0.0, 7.2, 1.06],
        ..LARGE
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    SPACERS.iter().flat_map(|s| s.heights.iter().map(|&h| s.file(h))).collect()
}

impl Spacer {
    fn file(&self, height: u32) -> (String, String) {
        let tall = mm(height as f64 / 10.0);
        let deep = match height {
            25 => "1.5",
            30 => "1.8",
            _ => "2",
        };
        let more = match self.kind {
            Kind::Plain | Kind::Bolt => String::new(),
            Kind::Deep | Kind::Pin => format!("_ThreadDepth{deep}mm"),
            Kind::Closed => format!("_ThreadDepth{deep}mm_NoNPTH"),
            Kind::Reverse => "_ReverseMount".to_owned(),
            Kind::Rivet => "_SnapRivet".to_owned(),
        };
        let [first, last] = self.code;
        let order = format!("{first}{height:03}{last}");
        let name = format!("Mounting_Wuerth_{}_H{tall}mm{more}_{order}", self.name);
        let about = format!(
            "Steel spacer, {tall} mm high, {}, soldered to the surface, Würth {order}",
            self.about
        );
        let [ring, end] = self.pad;
        let edge = end.max(self.body) / 2.0;
        let room = edge + ROOM;
        let mut page = Page::flat(&name, &about, "spacer standoff mounting", 1.0, [-room, room]);
        page.round(self.body / 2.0, 0.0, "F.Fab", 0.1);
        page.round(edge + 0.18, 0.0, "F.SilkS", 0.12);
        page.round(room, 0.0, "F.CrtYd", 0.05);
        let mut out = String::new();
        if self.hole > 0.0 {
            let hole = mm(self.hole);
            let _ = write!(
                out,
                "(pad \"\" np_thru_hole circle (at 0 0) (size {hole} {hole}) (drill {hole}) \
                 (layers \"*.Cu\" \"*.Mask\"))"
            );
            let (wide, middle) = (mm((end - ring) / 2.0), mm((end + ring) / 4.0));
            let _ = write!(
                out,
                "(pad \"1\" smd custom (at {middle} 0) (size {wide} {wide}) \
                 (layers \"F.Cu\" \"F.Mask\") (options (clearance outline) (anchor circle)) \
                 (primitives (gr_circle (center -{middle} 0) (end 0 0) (width {wide}) (fill no))))"
            );
        } else {
            let wide = mm(end);
            let _ = write!(
                out,
                "(pad \"1\" smd circle (at 0 0) (size {wide} {wide}) (layers \"F.Cu\" \"F.Mask\"))"
            );
        }
        self.paste(&mut out);
        // The one that Würth added later has no 3D body yet.
        if order != "9774027360" {
            let _ = write!(
                out,
                "(model \"${{KICAD10_3DMODEL_DIR}}/Mounting_Wuerth.3dshapes/{name}.step\" \
                 (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
            );
        }
        page.add(&out);
        (name, page.write())
    }

    /// Four parts between the gaps, or two where the spacer has a pin: gas has to get out.
    fn paste(&self, out: &mut String) {
        let [inner, outer, gap] = self.paste.map(|d| d / 2.0);
        let count = if [Kind::Pin, Kind::Bolt].contains(&self.kind) { 2 } else { 4 };
        let whole = 2.0 * PI / count as f64;
        for i in 0..count {
            let turn = i as f64 * whole;
            let at = |r: f64, a: f64| [r * (a + turn).cos(), r * (a + turn).sin()];
            let from = |r: f64| (gap / r).asin();
            let mut corners = Vec::new();
            let steps = if count == 2 { 24 } else { 12 };
            let mut arc = |r: f64, back: bool| {
                for k in 0..=steps {
                    let k = if back { steps - k } else { k } as f64 / steps as f64;
                    corners.push(at(r, from(r) + k * (whole - 2.0 * from(r))));
                }
            };
            arc(outer, false);
            let begin = match (inner > 0.0, count) {
                (true, _) => {
                    arc(inner, true);
                    inner
                }
                // The gaps meet in the middle.
                (false, 4) => {
                    corners.push(at(gap * f64::sqrt(2.0), FRAC_PI_4));
                    gap * f64::sqrt(2.0)
                }
                (false, _) => gap,
            };
            let [x, y] = at((begin + outer) / 2.0, whole / 2.0);
            let wide = mm((outer - begin) / 2.0);
            let _ = write!(
                out,
                "(pad \"\" smd custom (at {} {}) (size {wide} {wide}) (layers \"F.Paste\") \
                 (options (clearance outline) (anchor circle)) (primitives (gr_poly (pts",
                mm(x),
                mm(y)
            );
            for [cx, cy] in corners {
                let _ = write!(out, " (xy {} {})", mm(cx - x), mm(cy - y));
            }
            out.push_str(") (width 0) (fill yes))))");
        }
    }
}

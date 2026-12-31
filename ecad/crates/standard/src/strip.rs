//! Pin headers and sockets that are soldered to the surface, upright. Their legs go to both sides: with one
//! row of pins to the left and to the right in turns, with two rows each to its own side.

use crate::draw::{Page, ROOM, mm};
use std::fmt::Write;

struct Strip {
    pitch: f64,
    is_socket: bool,
    rows: u32,
    /// Length and width of a pad, and how far the pads of both sides are from each other.
    pad: [f64; 2],
    gap: f64,
    /// Of the plastic, across the rows.
    width: f64,
    /// How wide a leg is, and how far it reaches from the middle.
    leg: [f64; 2],
}

const fn header(
    pitch: f64,
    rows: u32,
    pad: [f64; 2],
    gap: f64,
    width: f64,
    leg: [f64; 2],
) -> Strip {
    Strip { pitch, is_socket: false, rows, pad, gap, width, leg }
}

const STRIPS: [Strip; 6] = [
    // GCT BC032: pads of 1.75 x 0.6 mm, legs 2.5 mm from tip to tip.
    header(1.0, 1, [1.75, 0.6], 0.0, 1.3, [0.3, 1.25]),
    // Connfly, type 1: legs 5 mm from tip to tip, pads of 2.5 x 0.76 mm that end 0.5 mm after them. GCT
    // BD021 has the same pads and legs of 5.5 mm, which end on them too.
    header(1.27, 1, [2.5, 0.76], 1.0, 2.1, [0.4, 2.5]),
    // GCT BD095: legs 5.7 mm, pads 6.7 mm from end to end, 1.5 mm between them.
    header(1.27, 2, [2.6, 0.65], 1.5, 3.4, [0.4, 2.85]),
    // Adam Tech 2PH1 and 2PH2: 4.7 and 6.7 mm from end to end.
    header(2.0, 1, [2.35, 0.85], 0.0, 2.0, [0.5, 2.1]),
    header(2.0, 2, [2.6, 0.85], 1.5, 4.0, [0.5, 3.1]),
    // GCT BG050: legs 7.37 mm, pads 1 mm longer, 2 mm between them.
    header(2.54, 2, [3.185, 1.02], 2.0, 5.08, [0.64, 3.685]),
];
const LONGEST: u32 = 40;

pub(crate) fn all(pitch: f64, is_socket: bool) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for strip in STRIPS.iter().filter(|s| s.pitch == pitch && s.is_socket == is_socket) {
        if strip.rows == 2 {
            out.extend((1..=LONGEST).map(|n| strip.file(n, false, "")));
        } else {
            for (first_right, more) in [(false, "_Pin1Left"), (true, "_Pin1Right")] {
                out.extend((2..=LONGEST).map(|n| strip.file(n, first_right, more)));
            }
        }
    }
    out
}

impl Strip {
    /// `count` pins in each row.
    fn file(&self, count: u32, first_right: bool, more: &str) -> (String, String) {
        let &Strip { pitch, is_socket, rows, pad: [long, wide], gap, width, leg } = self;
        let what = if is_socket { "PinSocket" } else { "PinHeader" };
        let name = format!("{what}_{rows}x{count:02}_P{pitch:.2}mm_Vertical_SMD{more}");
        let kind = if is_socket { "Socket for a pin header" } else { "Pin header" };
        let first = match more {
            "_Pin1Left" => ", pin 1 to the left",
            "_Pin1Right" => ", pin 1 to the right",
            _ => "",
        };
        let about =
            format!("{kind}, upright, {rows} x {count}, pitch {pitch} mm, for the surface{first}");
        let tags = if is_socket { "pin socket strip SMD" } else { "pin header strip SMD" };
        let top = -f64::from(count - 1) * pitch / 2.0;
        let (x, y) = (width / 2.0, f64::from(count) * pitch / 2.0);
        let middle = (gap + long) / 2.0;
        let outer = gap / 2.0 + long;
        let end = [outer.max(x) + ROOM, y.max(-top + wide / 2.0) + ROOM];
        let mut page = Page::flat(&name, &about, tags, 1.0, [-end[1], end[1]]);
        let [a, b] = end;
        page.shape(&[(-a, -b), (a, -b), (a, b), (-a, b)], 0.05, "F.CrtYd");

        // Side and place of each pad, in the order of the numbers.
        let mut pads = Vec::new();
        for i in 0..count {
            let down = top + f64::from(i) * pitch;
            if rows == 2 {
                // Seen from above, a socket has its first column at the right, so that it meets a header.
                let side = if is_socket { 1.0 } else { -1.0 };
                pads.extend([(side, down), (-side, down)]);
            } else {
                pads.push((if (i % 2 == 0) == first_right { 1.0 } else { -1.0 }, down));
            }
        }
        let first = pads[0].0;
        // The plastic, with a corner cut off at the first pin.
        let cut = pitch / 4.0;
        page.shape(
            &[
                (first * (x - cut), -y),
                (-first * x, -y),
                (-first * x, y),
                (first * x, y),
                (first * x, cut - y),
            ],
            0.1,
            "F.Fab",
        );
        for (side, down) in &pads {
            let half = leg[0] / 2.0;
            if leg[1] > x {
                page.shape(
                    &[
                        (side * x, down - half),
                        (side * leg[1], down - half),
                        (side * leg[1], down + half),
                        (side * x, down + half),
                    ],
                    0.1,
                    "F.Fab",
                );
            }
        }
        // Printed around the plastic, open where a pad is in the way.
        let (line, edge) = (y + 0.11, x + 0.11);
        let clear = wide / 2.0 + 0.26;
        // The ends of the frame, unless the first or last pads reach so far.
        let above = line.max(-top + clear);
        for sign in [-1.0, 1.0] {
            page.line((-edge, sign * above), (edge, sign * above), 0.12, "F.SilkS");
        }
        for side in [-1.0, 1.0] {
            let mut from = -above;
            for (_, down) in pads.iter().filter(|p| p.0 == side) {
                if down - clear - from > 0.1 {
                    page.line((side * edge, from), (side * edge, down - clear), 0.12, "F.SilkS");
                }
                from = down + clear;
            }
            if above - from > 0.1 {
                page.line((side * edge, from), (side * edge, above), 0.12, "F.SilkS");
            }
        }
        // Beside the first pad, as long as it is.
        page.line((first * edge, top - clear), (first * outer, top - clear), 0.12, "F.SilkS");
        let mut text = String::new();
        for (i, (side, down)) in pads.iter().enumerate() {
            let _ = write!(
                text,
                "(pad \"{}\" smd roundrect (at {} {}) (size {} {}) \
                 (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio 0.25))",
                i + 1,
                mm(side * middle),
                mm(*down),
                mm(long),
                mm(wide)
            );
        }
        let _ = write!(
            text,
            "(model \"${{KICAD10_3DMODEL_DIR}}/Connector_{what}_{pitch:.2}mm.3dshapes/{name}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        );
        page.add(&text);
        (name, page.write())
    }
}

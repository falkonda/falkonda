//! Chips with two rows of leads through the board, by JEDEC MS-001 (0.3 inches from row to row) and
//! MS-011 (0.6 inches). The sizes are those that Renesas prints from these, for lengths also Amkor. And
//! the sockets for them: Preci-Dip and Mill-Max, both series 110. Ceramic ones with leads soldered to their
//! sides, and chips whose leads are bent outwards to lie on the board.

use crate::draw::{Page, ROOM, mm};
use std::fmt::Write;

const PITCH: f64 = 2.54;
/// Leads are at most 0.558 by 0.381 mm, which is 0.68 mm from corner to corner.
const HOLE: f64 = 0.8;
const PAD: f64 = 1.6;
/// Longer ones hold better, and are easier to solder by hand.
const LONG: f64 = 2.4;

struct Family {
    /// From row to row.
    between: f64,
    /// Of the body, across.
    width: [f64; 2],
    /// Pins, and how long the body is.
    lengths: &'static [(u32, [f64; 2])],
}

const FAMILIES: [Family; 2] = [
    Family {
        between: 7.62,
        width: [6.10, 7.11],
        lengths: &[
            (8, [9.01, 10.16]),
            (14, [18.66, 19.68]),
            (16, [18.66, 19.68]),
            (18, [22.35, 23.37]),
            (20, [24.89, 26.90]),
            (24, [31.24, 32.51]),
            (28, [34.20, 35.56]),
        ],
    },
    Family {
        between: 15.24,
        width: [12.32, 14.73],
        lengths: &[(24, [29.30, 32.70]), (28, [35.10, 39.70]), (40, [50.30, 53.20])],
    },
];

/// Rows apart, how wide a socket is, and how many contacts there are. It is 1.27 mm longer than its row
/// at each end, within 0.1 mm. The round tail of 0.51 mm goes through the hole of a lead.
const SOCKETS: [(f64, f64, &[u32]); 5] = [
    (7.62, 10.1, &[4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 28]),
    (10.16, 12.6, &[22, 24]),
    (15.24, 17.7, &[24, 26, 28, 32, 40, 42, 48, 64]),
    (22.86, 25.3, &[64]),
    (25.4, 27.9, &[40, 64]),
];

/// Rows apart, how wide the body is, counts of leads. No standard at hand gives how long these are: `length`.
/// With 10.16 mm those of up to 16 leads are narrow bodies whose leads are spread (optocouplers by Vishay
/// and Broadcom), the others by Renesas PRDP0022AD and JEDEC MS-010.
const MORE: [(f64, f64, &[u32]); 6] = [
    (7.62, 7.11, &[4, 6, 10, 12, 22, 32]),
    (10.16, 7.11, &[4, 6, 8, 10, 12, 14, 16]),
    (10.16, 9.9, &[22, 24]),
    (15.24, 14.73, &[26, 32, 42, 48, 64]),
    (22.86, 22.35, &[64]),
    (25.4, 24.89, &[40, 64]),
];

/// Up to 12 leads the body is as long as its leads need (4: 5.1 mm, 6: 7.8 mm, 8: 10.16 mm at Broadcom),
/// with more leads up to 2.03 mm longer (24 leads by MS-001).
fn length(pins: u32) -> f64 {
    pins as f64 / 2.0 * PITCH + if pins <= 12 { 0.18 } else { 2.03 }
}

/// Ceramic with leads soldered to the sides, 7.62 mm from row to row. As long as its leads need, and up to
/// 0.5 mm more (Renesas D8.3). Its leads are up to 0.66 by 0.38 mm, 0.76 mm from corner to corner, which
/// do not go through the hole of plastic ones.
const BRAZED: [u32; 8] = [8, 14, 16, 18, 20, 22, 24, 28];
const BRAZED_HOLE: f64 = 0.95;

/// Leads bent outwards: middles of the rows apart, how long a pad is, what stands after the name, counts of
/// leads. Vishay option 9 wants 1.52 by 1.78 mm, 9.53 mm apart, and 0.76 mm from pad to pad. Broadcom
/// wants 2.0 mm of length, and for a clearance of 8 mm pads that end 13.56 mm apart (13.48 here).
type Gull = (&'static str, f64, &'static str, &'static [u32]);
const GULLS: [Gull; 3] = [
    ("9.53", 2.0, "", &[4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 32]),
    ("9.53", 1.5, "_Clearance8mm", &[4, 6, 8, 10, 12, 14, 16, 18, 20, 22]),
    ("11.48", 2.0, "", &[4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 32]),
];

/// Legs cut short, so that they stand on the pads: rows apart, how wide the body is, counts of leads.
/// The last one is made by its name, 0.08 mm at each side less than
/// the 25.4 mm of the leads.
const CUT: [(&str, f64, &[u32]); 3] = [
    ("7.62", 7.11, &[4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 32]),
    ("15.24", 14.73, &[24, 28, 32, 40, 42, 48, 64]),
    ("25.24", 24.89, &[40]),
];

/// Those with places without a lead: what stands after "DIP-", which leads of how many there are, and
/// whether KiCad counts the ones that are there, or keeps the number of the place.
type Gaps = (&'static str, u32, &'static [u32], bool);
const FIVE: Gaps = ("5-6", 6, &[1, 2, 3, 4, 6], false);
const WIDE: Gaps = ("8-16", 16, &[1, 2, 7, 8, 9, 10, 15, 16], true);
const NO_6: Gaps = ("8-N6", 8, &[1, 2, 3, 4, 5, 7, 8], false);
const NO_7: Gaps = ("8-N7", 8, &[1, 2, 3, 4, 5, 6, 8], false);

/// How long a plastic body with rows of 7.62 mm is at most.
fn narrow(pins: u32) -> f64 {
    let known = FAMILIES[0].lengths.iter().find(|l| l.0 == pins);
    known.map_or_else(|| length(pins), |l| l.1[1])
}

fn number(text: &str) -> f64 {
    text.parse().expect("a number")
}

fn gull((between, long, more, _): Gull, pins: u32) -> (String, String) {
    lying(between, number(between), (7.11, long), more, pins)
}

/// By the name: rows of pads as far apart as `apart`, below a body of this width.
fn lying(
    between: &str,
    apart: f64,
    (width, long): (f64, f64),
    more: &str,
    pins: u32,
) -> (String, String) {
    let name = format!("SMDIP-{pins}_W{between}mm{more}");
    let clear = if more.is_empty() { "" } else { ", clearance of 8 mm" };
    let about =
        format!("DIP that lies on the board, {pins} leads, rows of pads {between} mm apart{clear}");
    let between = apart;
    let known = FAMILIES[1].lengths.iter().find(|l| l.0 == pins);
    let length = match known {
        Some(l) if width > 7.11 => l.1[1],
        _ => narrow(pins),
    };
    let half = (width / 2.0, length / 2.0);
    let end = (between / 2.0 + long / 2.0 + ROOM, half.1.max(rows_end(pins)) + ROOM);
    let mut page = Page::flat(&name, &about, "SMD DIP", 1.0, [-end.1, end.1]);
    let (x, y) = end;
    page.shape(&[(-x, -y), (x, -y), (x, y), (-x, y)], 0.05, "F.CrtYd");
    let ((x, y), cut) = (half, 1.0);
    page.shape(&[(cut - x, -y), (x, -y), (x, y), (-x, y), (-x, cut - y)], 0.1, "F.Fab");
    let (inner, y) = ((between - long) / 2.0 - 0.26, half.1 + 0.11);
    print(&mut page, (0.0, 0.0), (inner.min(half.0 + 0.11), y));
    let mut text = String::new();
    let rows = pins / 2;
    for i in 0..pins {
        let (x, row) = if i < rows { (-between, i) } else { (between, pins - 1 - i) };
        let _ = write!(
            text,
            "(pad \"{}\" smd roundrect (at {} {}) (size {} 1.78) \
             (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio 0.14))",
            i + 1,
            mm(x / 2.0),
            mm((row as f64 - (rows - 1) as f64 / 2.0) * PITCH),
            mm(long)
        );
    }
    page.add(&text);
    page.add(&model(&name));
    (name, page.write())
}

/// The outer edge of the last pad, from the middle.
fn rows_end(pins: u32) -> f64 {
    (pins / 2 - 1) as f64 * PITCH / 2.0 + 0.89
}

fn model(name: &str) -> String {
    format!(
        "(model \"${{KICAD10_3DMODEL_DIR}}/Package_DIP.3dshapes/{name}.step\" \
         (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
    )
}

/// The outline between the rows, with the notch that these parts have above their first pin.
fn print(page: &mut Page, middle: (f64, f64), (x, y): (f64, f64)) {
    let at = |x: f64, y: f64| (middle.0 + x, middle.1 + y);
    let notch = 1.0;
    let line = [at(-notch, -y), at(-x, -y), at(-x, y), at(x, y), at(x, -y), at(notch, -y)];
    for pair in line.windows(2) {
        page.line(pair[0], pair[1], 0.12, "F.SilkS");
    }
    let (a, b, c) = (at(-notch, -y), at(0.0, notch - y), at(notch, -y));
    page.add(&format!(
        "(fp_arc (start {} {}) (mid {} {}) (end {} {}) (stroke (width 0.12) (type solid)) \
         (layer \"F.SilkS\"))",
        mm(c.0),
        mm(c.1),
        mm(b.0),
        mm(b.1),
        mm(a.0),
        mm(a.1)
    ));
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plastic,
    Socket,
    Brazed,
    BrazedSocket,
}

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut both = |between: f64, body: (f64, f64), pins: u32, kind: Kind| {
        out.extend([false, true].map(|l| file(between, body, pins, l, kind, None)));
    };
    for (between, width, counts) in SOCKETS {
        for &pins in counts {
            both(between, (width, pins as f64 / 2.0 * PITCH), pins, Kind::Socket);
        }
    }
    for family in &FAMILIES {
        for &(pins, length) in family.lengths {
            // The largest one that there is, so that nothing is put too near.
            both(family.between, (family.width[1], length[1]), pins, Kind::Plastic);
        }
    }
    for (between, width, counts) in MORE {
        for &pins in counts {
            both(between, (width, length(pins)), pins, Kind::Plastic);
        }
    }
    for pins in BRAZED {
        let long = pins as f64 / 2.0 * PITCH;
        both(7.62, (7.62, long + 0.5), pins, Kind::Brazed);
        both(7.62, (10.1, long), pins, Kind::BrazedSocket);
    }
    for kind in GULLS {
        out.extend(kind.3.iter().map(|&pins| gull(kind, pins)));
    }
    for (between, width, counts) in CUT {
        let apart = number(between);
        out.extend(counts.iter().map(|&pins| lying(between, apart, (width, 2.0), "", pins)));
    }
    let plastic = |pins: u32| (7.11, if pins == 8 { 10.16 } else { narrow(pins) });
    for (between, gaps, has_socket) in [
        (7.62, FIVE, true),
        (10.16, FIVE, false),
        (7.62, WIDE, true),
        (7.62, NO_6, false),
        (7.62, NO_7, false),
    ] {
        for is_long in [false, true] {
            let pins = gaps.1;
            out.push(file(between, plastic(pins), pins, is_long, Kind::Plastic, Some(gaps)));
            if has_socket {
                let body = (10.1, pins as f64 / 2.0 * PITCH);
                out.push(file(between, body, pins, is_long, Kind::Socket, Some(gaps)));
            }
        }
    }
    out
}

fn file(
    between: f64,
    (width, length): (f64, f64),
    pins: u32,
    is_long: bool,
    kind: Kind,
    gaps: Option<Gaps>,
) -> (String, String) {
    let is_socket = matches!(kind, Kind::Socket | Kind::BrazedSocket);
    let is_brazed = matches!(kind, Kind::Brazed | Kind::BrazedSocket);
    let socket = if is_socket { "_Socket" } else { "" };
    let long = if is_long { "_LongPads" } else { "" };
    let label = gaps.map_or_else(|| pins.to_string(), |g| g.0.to_owned());
    let shape = format!("DIP-{label}_W{between}mm{socket}");
    let name = if is_brazed {
        format!("CERDIP-{pins}_W{between}mm_SideBrazed{long}{socket}")
    } else {
        format!("{shape}{long}")
    };
    let more = if is_long { ", long pads" } else { "" };
    let what = match kind {
        Kind::Plastic => "DIP",
        Kind::Socket => "Socket for a DIP",
        Kind::Brazed => "Ceramic DIP, leads soldered to its sides",
        Kind::BrazedSocket => "Socket for a ceramic DIP",
    };
    let count = gaps.map_or(pins as usize, |g| g.2.len());
    let places = if gaps.is_some() { format!(" on {pins} places") } else { String::new() };
    let about =
        format!("{what}, {count} leads{places} through the board, rows {between} mm apart{more}");
    let hole = if kind == Kind::Brazed { BRAZED_HOLE } else { HOLE };
    let rows = pins / 2;
    let down = (rows - 1) as f64 * PITCH;
    let middle = (between / 2.0, down / 2.0);
    // Half of the body.
    let half = (width / 2.0, length / 2.0);
    let long = if is_long { LONG } else { PAD };
    let end =
        ((middle.0 + long / 2.0).max(half.0) + ROOM, (middle.1 + PAD / 2.0).max(half.1) + ROOM);
    let ends = [middle.1 - end.1, middle.1 + end.1];
    let mut page = Page::part(&name, &about, "DIP", middle.0, ends);
    let at = |x: f64, y: f64| (middle.0 + x, middle.1 + y);
    let (x, y) = end;
    page.shape(&[at(-x, -y), at(x, -y), at(x, y), at(-x, y)], 0.05, "F.CrtYd");
    let ((x, y), cut) = (half, 1.0);
    let body = [at(cut - x, -y), at(x, -y), at(x, y), at(-x, y), at(-x, cut - y)];
    page.shape(&body, 0.1, "F.Fab");
    // Printed between the rows, with the notch that these parts have above their first pin.
    let x = (middle.0 - long / 2.0 - 0.26).min(half.0 + 0.11);
    print(&mut page, middle, (x, half.1 + 0.11));
    let mut text = String::new();
    let mut counted = 0;
    for i in 0..pins {
        if gaps.is_some_and(|g| !g.2.contains(&(i + 1))) {
            continue;
        }
        counted += 1;
        let number = if gaps.is_some_and(|g| g.3) { counted } else { i + 1 };
        // Down at the left, and up again at the right.
        let (x, row) = if i < rows { (0.0, i) } else { (between, pins - 1 - i) };
        let shape = match i {
            0 => "roundrect",
            _ if is_long => "oval",
            _ => "circle",
        };
        let round = if i == 0 { " (roundrect_rratio 0.15)" } else { "" };
        let _ = write!(
            text,
            "(pad \"{}\" thru_hole {shape} (at {} {}) (size {} {}) (drill {}) \
                 (layers \"*.Cu\" \"*.Mask\") (remove_unused_layers no){round})",
            number,
            mm(x),
            mm(row as f64 * PITCH),
            mm(long),
            mm(PAD),
            mm(hole)
        );
    }
    page.add(&text);
    // KiCad has no body for the ceramic ones, nor for some of the plastic ones. The program then makes one
    // from the drawing.
    if !is_brazed && pins != 26 && label != WIDE.0 {
        page.add(&model(&shape));
    }
    (name, page.write())
}

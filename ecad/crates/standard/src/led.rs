//! LEDs with legs, upright or bent to look over the edge of the board.
//!
//! 3 mm: Vishay TLDR4400 (lens 2.9, rim 3.2 mm) and Luckylight 304 (3.05, 3.8, 5.08 mm high). 5 mm: Vishay
//! TLDR5400, Broadcom HLMP-EL (lens 5.0, rim 5.8 mm, its flat 2.35 mm from the middle, 8.7 mm high). 8 mm:
//! Luckylight 804 (rim 9.2 mm, 2 mm thick, 11 mm high). 5 mm with four legs: Luckylight 509RGBM2E and Junsheng
//! JSL-531RGBC, 1.27 mm from leg to leg. Legs are 0.5 mm square, up to 0.6 mm. Bodies that are not round are as
//! large as their names say.

use crate::draw::{Page, ROOM, mm};
use std::fmt::Write;

const HOLE: f64 = 0.9;
const PAD: f64 = 1.8;
const PITCH: f64 = 2.54;

#[derive(Clone, Copy)]
enum Body {
    /// Lens, rim, height, how thick the rim is.
    Round(f64, f64, f64, f64),
    /// Along the legs and across, height.
    Block(f64, f64, f64),
    Oval(f64, f64, f64),
}

/// What the makers' sheets don't say is the rim of 4 and 10 mm: as much wider than the lens as the
/// rims of 3 and 5 mm, and a little more.
const ROUND: [(&str, Body); 6] = [
    ("D3.0mm", Body::Round(3.05, 3.8, 5.3, 1.0)),
    ("D4.0mm", Body::Round(4.0, 4.9, 7.0, 1.0)),
    ("D5.0mm", Body::Round(5.0, 5.8, 8.7, 1.14)),
    ("D8.0mm", Body::Round(8.0, 9.2, 11.0, 2.0)),
    ("D10.0mm", Body::Round(10.0, 11.0, 13.5, 2.0)),
    ("D20.0mm", Body::Round(20.0, 20.0, 27.0, 2.0)),
];

const OTHERS: [(&str, Body); 11] = [
    ("D3.0mm_FlatTop", Body::Round(3.05, 3.8, 5.3, 1.0)),
    ("D5.0mm_FlatTop", Body::Round(5.0, 5.8, 8.7, 1.14)),
    ("D1.8mm_W3.3mm_H2.4mm", Body::Block(3.3, 2.4, 3.0)),
    ("D2.0mm_W4.0mm_H2.8mm_FlatTop", Body::Block(4.0, 2.8, 3.0)),
    ("D2.0mm_W4.8mm_H2.5mm_FlatTop", Body::Block(4.8, 2.5, 3.0)),
    ("Oval_W5.2mm_H3.8mm", Body::Oval(5.2, 3.8, 7.0)),
    ("Rectangular_W3.0mm_H2.0mm", Body::Block(3.0, 2.0, 7.0)),
    ("Rectangular_W3.9mm_H1.8mm", Body::Block(3.9, 1.8, 7.0)),
    ("Rectangular_W3.9mm_H1.9mm", Body::Block(3.9, 1.9, 7.0)),
    ("Rectangular_W5.0mm_H2.0mm", Body::Block(5.0, 2.0, 7.0)),
    ("Rectangular_W5.0mm_H5.0mm", Body::Block(5.0, 5.0, 7.0)),
];

/// Bent: the body, how far it is from the legs, and how high the middle of the lens is above the board.
const LYING: [(&str, Body, [&str; 3]); 4] = [
    ("D1.8mm_W1.8mm_H2.4mm", Body::Block(3.3, 2.4, 3.0), ["1.6", "4.9", "8.2"]),
    ("D3.0mm", Body::Round(3.05, 3.8, 5.3, 1.0), ["2.0", "6.0", "10.0"]),
    ("D5.0mm", Body::Round(5.0, 5.8, 8.7, 1.14), ["3.0", "9.0", "15.0"]),
    ("Rectangular_W5.0mm_H2.0mm", Body::Block(5.0, 2.0, 7.0), ["1.0", "3.0", "5.0"]),
];

const LEGS: &[[f64; 2]] = &[[0.0, 0.0], [PITCH, 0.0]];
const THREE: &[[f64; 2]] = &[[0.0, 0.0], [PITCH, 0.0], [2.0 * PITCH, 0.0]];
const FOUR: &[[f64; 2]] = &[[0.0, 0.0], [1.27, 0.0], [2.54, 0.0], [3.81, 0.0]];
const BENT_WIDE: &[[f64; 2]] = &[[0.0, 0.0], [2.159, 0.0], [4.318, 0.0], [6.477, 0.0]];
/// One before the row, one behind it.
const BENT_IN_TURN: &[[f64; 2]] = &[[0.0, 0.0], [1.778, 1.524], [3.302, 0.0], [4.826, 1.524]];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (name, body) in ROUND.into_iter().chain(OTHERS) {
        out.push(upright(name, name, body, LEGS));
        let more = match name {
            "D3.0mm" => &["_Clear", "_IRBlack", "_IRGrey"][..],
            "D5.0mm" => &["_Clear", "_IRBlack", "_IRGrey"],
            _ => &[],
        };
        out.extend(more.iter().map(|color| upright(name, &format!("{name}{color}"), body, LEGS)));
        match name {
            "D3.0mm" | "D5.0mm" | "D8.0mm" | "D10.0mm" => {
                out.push(upright(name, &format!("{name}-3"), body, THREE));
            }
            "Rectangular_W5.0mm_H2.0mm" => {
                out.push(upright(name, &format!("{name}-3Pins"), body, THREE));
            }
            _ => {}
        }
        if name == "D5.0mm" {
            for (more, legs) in
                [("", FOUR), ("_Staggered_Pins", BENT_IN_TURN), ("_Wide_Pins", BENT_WIDE)]
            {
                out.push(upright(name, &format!("{name}-4_RGB{more}"), body, legs));
            }
        }
    }
    for (name, body, heights) in LYING {
        for off in ["1.27", "3.81", "6.35"] {
            for high in heights {
                let file = format!("{name}_Horizontal_O{off}mm_Z{high}mm");
                out.push(lying(&file, body, off, high, LEGS));
                if off == "1.27" && high == heights[0] && matches!(body, Body::Round(..)) {
                    for color in ["_Clear", "_IRBlack", "_IRGrey"] {
                        out.push(lying(&format!("{file}{color}"), body, off, high, LEGS));
                    }
                }
            }
        }
    }
    let body = Body::Round(5.0, 5.8, 8.7, 1.14);
    out.push(lying("D5.0mm-3_Horizontal_O3.81mm_Z3.0mm", body, "3.81", "3.0", THREE));
    out
}

fn pads(legs: &[[f64; 2]]) -> String {
    let close = legs.windows(2).any(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) < 1.8);
    let wide = if close { 1.07 } else { PAD };
    let mut out = String::new();
    for (i, [x, y]) in legs.iter().enumerate() {
        let shape = match i {
            0 => "rect",
            _ if close => "oval",
            _ => "circle",
        };
        let _ = write!(
            out,
            "(pad \"{}\" thru_hole {shape} (at {} {}) (size {} {}) (drill {}) \
             (layers \"*.Cu\" \"*.Mask\"))",
            i + 1,
            mm(*x),
            mm(*y),
            mm(wide),
            mm(PAD),
            mm(HOLE)
        );
    }
    out
}

fn half_pad(legs: &[[f64; 2]]) -> f64 {
    if legs.len() == 4 && legs[1][1] == 0.0 && legs[1][0] < 1.5 { 0.535 } else { PAD / 2.0 }
}

fn about(size: &str, count: usize, rest: &str) -> String {
    let first = if count == 2 { ", cathode at 1" } else { "" };
    let size = size.replace('_', " ");
    format!("LED, {size}, {count} legs{first}{rest}")
}

fn model(name: &str) -> String {
    format!(
        "(model \"${{KICAD10_3DMODEL_DIR}}/LED_THT.3dshapes/{name}.step\" \
         (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
    )
}

/// Those of KiCad that have a body of their own.
fn has_model(name: &str) -> bool {
    !(name.ends_with("-3Pins") || name.contains("-3_Horizontal"))
}

fn upright(size: &str, name: &str, body: Body, legs: &[[f64; 2]]) -> (String, String) {
    let last = legs[legs.len() - 1];
    let [x, y] = [last[0] / 2.0, last[1] / 2.0];
    let file = format!("LED_{name}");
    // Half of what the body takes.
    let [a, b] = match body {
        Body::Round(_, rim, ..) => [rim / 2.0; 2],
        Body::Block(w, h, _) | Body::Oval(w, h, _) => [w / 2.0, h / 2.0],
    };
    // The outside of the pads, seen from the middle.
    let [far, high] = [x + half_pad(legs), y + PAD / 2.0];
    let [right, bottom] = [a.max(far) + ROOM, b.max(high) + ROOM];
    let is_flat = matches!(body, Body::Round(..));
    let mut page =
        Page::part(&file, &about(size, legs.len(), ""), "LED light", x, [y - bottom, y + bottom]);
    page.shape(
        &[
            (x - right, y - bottom),
            (x + right, y - bottom),
            (x + right, y + bottom),
            (x - right, y + bottom),
        ],
        0.05,
        "F.CrtYd",
    );
    // Silk ends where a pad or its opening begins.
    let clear = |px: f64, py: f64| {
        legs.iter().all(|[lx, ly]| {
            (px - lx).abs() > half_pad(legs) + 0.2 || (py - ly).abs() > PAD / 2.0 + 0.2
        })
    };
    let outline = |more: f64| -> Vec<(f64, f64)> {
        let mut points = Vec::new();
        match body {
            Body::Round(lens, rim, ..) => {
                // The rim is cut at the side of the cathode, as far from the middle as the lens.
                let r = rim / 2.0 + more;
                let flat = if rim > lens { lens / 2.0 + more } else { r };
                let turn = (flat / r).clamp(-1.0, 1.0).acos();
                let from = std::f64::consts::PI + turn;
                let whole = 2.0 * (std::f64::consts::PI - turn);
                for i in 0..=72 {
                    let t = from + whole * f64::from(i) / 72.0;
                    points.push((x + r * t.cos(), y + r * t.sin()));
                }
            }
            Body::Oval(w, h, _) => {
                let [a, b] = [w / 2.0 + more, h / 2.0 + more];
                for i in 0..72 {
                    let t = f64::from(i) * std::f64::consts::TAU / 72.0;
                    points.push((x + a * t.cos(), y + b * t.sin()));
                }
            }
            Body::Block(..) => {
                let [a, b] = [a + more, b + more];
                points.extend([(x - a, y - b), (x + a, y - b), (x + a, y + b), (x - a, y + b)]);
            }
        }
        points
    };
    page.shape(&outline(0.0), 0.1, "F.Fab");
    if let Body::Round(lens, rim, ..) = body
        && rim > lens
    {
        let ring: Vec<_> = (0..48)
            .map(|i| {
                let t = f64::from(i) * std::f64::consts::TAU / 48.0;
                (x + lens / 2.0 * t.cos(), y + lens / 2.0 * t.sin())
            })
            .collect();
        page.shape(&ring, 0.1, "F.Fab");
    }
    let around = outline(0.11);
    for (i, &from) in around.iter().enumerate() {
        let to = around[(i + 1) % around.len()];
        open_line(&mut page, from, to, &clear);
    }
    // Without a flat, a bar at the cathode shows which way round.
    if !is_flat || matches!(body, Body::Round(l, r, ..) if l == r) {
        let bar = x - a.max(far) - 0.2 - 0.11;
        if bar > x - right - 0.5 {
            page.line((bar, y - 0.9), (bar, y + 0.9), 0.12, "F.SilkS");
        }
    }
    page.add(&pads(legs));
    if has_model(name) {
        page.add(&model(&file));
    }
    (file, page.write())
}

/// Draws what is clear of the pads of a line on the silk.
pub(crate) fn open_line(
    page: &mut Page,
    from: (f64, f64),
    to: (f64, f64),
    clear: &dyn Fn(f64, f64) -> bool,
) {
    let long = (to.0 - from.0).hypot(to.1 - from.1);
    let steps = (long / 0.02).ceil().max(1.0) as usize;
    let at = |i: usize| {
        let t = i as f64 / steps as f64;
        (from.0 + t * (to.0 - from.0), from.1 + t * (to.1 - from.1))
    };
    let mut start = None;
    for i in 0..=steps {
        let p = at(i);
        match (clear(p.0, p.1), start) {
            (true, None) => start = Some(p),
            (false, Some(s)) => {
                if s != at(i - 1) {
                    page.line(s, at(i - 1), 0.12, "F.SilkS");
                }
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start
        && s != to
    {
        page.line(s, to, 0.12, "F.SilkS");
    }
}

fn lying(name: &str, body: Body, off: &str, high: &str, legs: &[[f64; 2]]) -> (String, String) {
    let from: f64 = off.parse().expect("it is a number");
    let last = legs[legs.len() - 1][0];
    let x = last / 2.0;
    let file = format!("LED_{name}");
    // Rim, lens, how thick the rim is and how long all is.
    let (rim, lens, thick, long) = match body {
        Body::Round(lens, rim, long, thick) => (rim, lens, thick, long),
        Body::Block(w, _, long) if name.starts_with("D1.8") => (w, 1.8, 1.0, long + 1.5),
        Body::Block(w, _, long) | Body::Oval(w, _, long) => (w, w, 0.0, long),
    };
    let size = name.split("_Horizontal").next().expect("it has a beginning").replace("-3", "");
    let rest = format!(", lying, {off} mm before the legs, middle {high} mm above the board");
    let a = (rim / 2.0).max(x + PAD / 2.0) + ROOM;
    let [top, bottom] = [-PAD / 2.0 - ROOM, from + long + ROOM];
    let text = about(&size, legs.len(), &rest);
    let mut page = Page::part(&file, &text, "LED light bent", x, [top, bottom]);
    page.shape(&[(x - a, top), (x + a, top), (x + a, bottom), (x - a, bottom)], 0.05, "F.CrtYd");
    let outline = |more: f64| {
        let [r, l] = [rim / 2.0 + more, lens / 2.0 + more];
        let [near, rim_end, end] = [from - more, from + thick + more, from + long + more];
        let mut points = vec![(x - r, near), (x + r, near)];
        if thick > 0.0 {
            points.extend([(x + r, rim_end), (x + l, rim_end)]);
        }
        if lens < rim || matches!(body, Body::Round(..)) {
            // The dome.
            for i in 0..=24 {
                let t = f64::from(i) * std::f64::consts::PI / 24.0;
                points.push((x + l * t.cos(), end - l + l * t.sin()));
            }
        } else {
            points.extend([(x + l, end), (x - l, end)]);
        }
        if thick > 0.0 {
            points.extend([(x - l, rim_end), (x - r, rim_end)]);
        }
        points
    };
    page.shape(&outline(0.0), 0.1, "F.Fab");
    let clear = |px: f64, py: f64| {
        legs.iter().all(|[lx, _]| (px - lx).abs() > PAD / 2.0 + 0.2 || py.abs() > PAD / 2.0 + 0.2)
    };
    let around = outline(0.11);
    for (i, &p) in around.iter().enumerate() {
        open_line(&mut page, p, around[(i + 1) % around.len()], &clear);
    }
    for [lx, _] in legs {
        for side in [-0.25, 0.25] {
            page.line((lx + side, 0.0), (lx + side, from), 0.1, "F.Fab");
            open_line(&mut page, (lx + side, 0.0), (lx + side, from - 0.11), &clear);
        }
    }
    page.add(&pads(legs));
    if has_model(name) {
        page.add(&model(&file));
    }
    (file, page.write())
}

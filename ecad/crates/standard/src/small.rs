//! Small transistors with legs, TO-92: upright, or lying on the board with the legs bent.
//!
//! Sizes: Central TO-92 (4.45 to 5.21 mm wide, 3.18 to 4.19 mm deep, 4.32 to 5.33 mm high, legs up to 0.56 mm), MCC
//! TO-92 and TopLine TO-92 (flat side 1.14 to 1.40 mm from the legs, legs up to 0.55 by 0.50 mm). Such a leg is
//! 0.74 mm from corner to corner, so the holes are 0.8 mm; KiCad has 0.75 mm.
//! TO-92S: Diodes, types B and CJ (4.2 mm wide, 1.68 mm thick, the side with the print 2.5 mm wide, legs up to 0.55 by
//! 0.51 mm).

use crate::draw::{Page, ROOM, mm};
use crate::led::open_line;

/// Round part of the body, how far its middle is behind the legs, and the flat side before them.
const ROUND: f64 = 2.6;
const BACK: f64 = -0.2;
const FLAT: f64 = 1.4;
/// Lying: from the legs to the body, and how long it is.
const BEND: f64 = 3.9;
const LONG: f64 = 5.33;
const HOLE: f64 = 0.8;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Up,
    /// TO-92S, a thin block with the edges cut at the side of the print.
    Thin,
    /// Which side of the row the body lies on. The flat side is below where it is +1.
    Lying(f64),
}

pub(crate) fn all() -> Vec<(String, String)> {
    let row = [[0.0, 0.0], [1.27, 0.0], [2.54, 0.0]];
    let zigzag = [[0.0, 0.0], [1.27, -1.27], [2.54, 0.0]];
    let other = [[0.0, 0.0], [1.27, 1.27], [2.54, 0.0]];
    let wide_row = [[0.0, 0.0], [2.54, 0.0], [5.08, 0.0]];
    let wide = [[0.0, 0.0], [2.54, -2.54], [5.08, 0.0]];
    let two = [[0.0, 0.0], [2.54, 0.0]];
    let wide_two = [[0.0, 0.0], [5.08, 0.0]];
    // Pads: along the row and across.
    let (slim, full, large, tall) = ([1.07, 1.5], [1.3, 1.3], [1.5, 1.5], [1.1, 1.8]);
    let legs = ["1", "2", "3"];
    let up = Way::Up;
    let (down, over) = (Way::Lying(1.0), Way::Lying(-1.0));
    vec![
        file("TO-92", &zigzag, &legs, full, up, true),
        file("TO-92_HandSolder", &zigzag, &legs, tall, up, false),
        file("TO-92_Inline", &row, &legs, slim, up, true),
        file("TO-92_Wide", &wide, &legs, large, up, true),
        file("TO-92_Inline_Wide", &wide_row, &legs, large, up, true),
        file("TO-92S", &row, &legs, [1.07, 1.7], Way::Thin, false),
        file("TO-92-2", &two, &legs, slim, up, true),
        file("TO-92-2_Wide", &wide_two, &legs, large, up, true),
        file("TO-92_Horizontal1", &zigzag, &legs, full, down, false),
        file("TO-92_Horizontal2", &other, &legs, full, over, false),
        file("TO-92_W4.0mm_StaggerEven_Horizontal_FlatSideDown", &zigzag, &legs, full, down, true),
        file("TO-92_W4.0mm_StaggerEven_Horizontal_FlatSideUp", &other, &legs, full, over, true),
        file("TO-92_Inline_Horizontal1", &row, &legs, slim, down, true),
        file("TO-92_Inline_Horizontal2", &row, &legs, slim, over, true),
        file("TO-92_Inline_W4.0mm_Horizontal_FlatSideDown", &row, &legs, slim, down, true),
        file("TO-92_Inline_W4.0mm_Horizontal_FlatSideUp", &row, &legs, slim, over, true),
        file("TO-92-2_Horizontal1", &two, &legs, full, down, false),
        file("TO-92-2_Horizontal2", &two, &legs, full, over, false),
        file("TO-92-2_W4.0mm_Horizontal_FlatSideDown", &two, &["1", "3"], slim, down, true),
        file("TO-92-2_W4.0mm_Horizontal_FlatSideUp", &two, &["1", "2"], slim, over, true),
    ]
}

fn file(
    name: &str,
    at: &[[f64; 2]],
    numbers: &[&str],
    pad: [f64; 2],
    way: Way,
    has_model: bool,
) -> (String, String) {
    let last = at[at.len() - 1][0];
    let middle = last / 2.0;
    // Pads for soldering by hand reach outwards from the holes.
    let shift = |y: f64| match pad == [1.1, 1.8] {
        true if y < 0.0 => -0.4,
        true => 0.4,
        false => 0.0,
    };
    let stands = match way {
        Way::Up | Way::Thin => "upright",
        Way::Lying(s) if s > 0.0 => "lying on its flat side",
        Way::Lying(_) => "lying with the flat side up",
    };
    let apart = if at.len() == 2 { last } else { at[1][0] };
    let turn = if at.len() == 3 && at[1][1] != 0.0 { ", the middle one bent out" } else { "" };
    let case = if way == Way::Thin { "TO-92S" } else { "TO-92" };
    let about = format!("{case}, {} legs {} mm apart{turn}, {stands}", at.len(), mm(apart));
    let outline = |more: f64| -> Vec<(f64, f64)> {
        match way {
            Way::Up => {
                let r = ROUND + more;
                let from = ((FLAT + more - BACK) / r).asin();
                let whole = std::f64::consts::PI + 2.0 * from;
                (0..=60)
                    .map(|i| from - whole * f64::from(i) / 60.0)
                    .map(|t| (middle + r * t.cos(), BACK + r * t.sin()))
                    .collect()
            }
            Way::Thin => {
                // The sheets leave open which face they measure the legs from.
                let (a, b, y) = (2.1 + more, 1.25 + 0.41 * more, 1.02 + more);
                vec![
                    (middle - a, -y),
                    (middle + a, -y),
                    (middle + a, y - a + b),
                    (middle + b, y),
                    (middle - b, y),
                    (middle - a, y - a + b),
                ]
            }
            Way::Lying(side) => {
                let (a, near, far) =
                    (ROUND + more, side * (BEND - more), side * (BEND + LONG + more));
                vec![(middle - a, near), (middle + a, near), (middle + a, far), (middle - a, far)]
            }
        }
    };
    // The free room holds the body and the pads.
    let half = [pad[0] / 2.0, pad[1] / 2.0];
    let body = outline(0.0);
    let pads = || at.iter().map(|[x, y]| (*x, *y + shift(*y)));
    let low = |a: f64, b: f64| a.min(b);
    let high = |a: f64, b: f64| a.max(b);
    let left = pads().map(|p| p.0 - half[0]).chain(body.iter().map(|p| p.0)).fold(9.0, low) - ROOM;
    let right =
        pads().map(|p| p.0 + half[0]).chain(body.iter().map(|p| p.0)).fold(-9.0, high) + ROOM;
    let top = pads().map(|p| p.1 - half[1]).chain(body.iter().map(|p| p.1)).fold(9.0, low) - ROOM;
    let bottom =
        pads().map(|p| p.1 + half[1]).chain(body.iter().map(|p| p.1)).fold(-9.0, high) + ROOM;
    let mut page = Page::part(name, &about, "transistor TO-92", middle, [top, bottom]);
    page.shape(&[(left, top), (right, top), (right, bottom), (left, bottom)], 0.05, "F.CrtYd");
    page.shape(&body, 0.1, "F.Fab");
    let clear = |x: f64, y: f64| {
        pads().all(|(px, py)| (x - px).abs() > half[0] + 0.2 || (y - py).abs() > half[1] + 0.2)
    };
    let around = outline(0.11);
    for (i, &from) in around.iter().enumerate() {
        open_line(&mut page, from, around[(i + 1) % around.len()], &clear);
    }
    if let Way::Lying(side) = way {
        for (i, &[x, y]) in at.iter().enumerate() {
            // Legs that are apart come together at the body.
            let to =
                middle + (i as f64 - (at.len() - 1) as f64 / 2.0) * (2.54 / (at.len() - 1) as f64);
            page.line((x, y), (to, side * BEND), 0.1, "F.Fab");
            open_line(&mut page, (x, y), (to, side * (BEND - 0.11)), &clear);
        }
    }
    for (i, &[x, y]) in at.iter().enumerate() {
        let shape = match i {
            0 => "rect",
            _ if pad[0] == pad[1] => "circle",
            _ => "oval",
        };
        let move_by = match shift(y) {
            0.0 => String::new(),
            by => format!(" (offset 0 {})", mm(by)),
        };
        page.add(&format!(
            "(pad \"{}\" thru_hole {shape} (at {} {}) (size {} {}) (drill {}{move_by}) \
             (layers \"*.Cu\" \"*.Mask\"))",
            numbers[i],
            mm(x),
            mm(y),
            mm(pad[0]),
            mm(pad[1]),
            mm(HOLE)
        ));
    }
    if has_model {
        page.add(&format!(
            "(model \"${{KICAD10_3DMODEL_DIR}}/Package_TO_SOT_THT.3dshapes/{name}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        ));
    }
    (name.to_owned(), page.write())
}

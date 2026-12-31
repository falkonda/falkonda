//! Rows of small holes along which a board breaks out of its panel. The name holds all sizes: the width of
//! the slot, how long the bridge across it is, count, diameter and pitch of the holes.

use crate::draw::{Page, Point, mm};
use std::fmt::Write;

const HOLE: f64 = 0.5;
const PITCH: f64 = 0.85;
/// From a hole to other things, 0.1 mm more than usual: the edge gets rough there.
const ROOM: f64 = 0.1;

/// Where the holes are: in the board, so that nothing sticks out after breaking, in the bridge, so that
/// nothing of the board is lost, or half in each.
#[derive(Clone, Copy)]
enum Side {
    Inset,
    Outset,
    Edge,
}

/// Slot and bridge, side, holes in a row that has room for all, and which are left out so that tracks can
/// cross the bridge.
type Bridge = ([f64; 2], &'static str, Side, i32, &'static [i32]);
const BRIDGES: [Bridge; 10] = [
    ([2.0, 2.0], "2.0x2.0", Side::Inset, 5, &[]),
    ([2.0, 2.0], "2.0x2.0", Side::Inset, 5, &[0]),
    ([2.0, 2.0], "2.0x2.0", Side::Outset, 3, &[]),
    ([2.0, 2.0], "2.0x2.0", Side::Outset, 3, &[0]),
    ([2.0, 4.5], "2.0x4.5", Side::Inset, 7, &[]),
    ([2.0, 4.5], "2.0x4.5", Side::Inset, 7, &[-1, 1]),
    ([2.0, 4.5], "2.0x4.5", Side::Outset, 7, &[]),
    ([2.0, 4.5], "2.0x4.5", Side::Outset, 7, &[-1, 1]),
    ([2.54, 2.54], "2.54x2.54", Side::Edge, 5, &[0]),
    ([2.54, 5.08], "2.54x5.08", Side::Edge, 7, &[-1, 1]),
];

/// Holes and pitch of a line without a slot.
const LINES: [(u32, &str); 9] = [
    (1, "0.85"),
    (2, "0.85"),
    (3, "0.85"),
    (5, "0.85"),
    (7, "0.85"),
    (9, "0.85"),
    (11, "0.85"),
    (2, "1.7"),
    (3, "1.7"),
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (count, pitch) in LINES {
        let name = format!("BreakLine_{count}h_D0.5mm_P{pitch}mm");
        let about = format!("Holes to break a board along, {count} of 0.5 mm, {pitch} mm apart");
        let pitch: f64 = pitch.parse().expect("a number");
        let first = -((count - 1) as f64) / 2.0 * pitch;
        let holes = (0..count).map(|i| (first + i as f64 * pitch, 0.0)).collect();
        out.push(file(&name, &about, holes, String::new()));
    }
    for bridge in BRIDGES {
        for is_slot in [true, false] {
            // KiCad has only whole slots of 2.54 mm.
            if is_slot || !matches!(bridge.2, Side::Edge) {
                out.push(cut(bridge, is_slot));
            }
        }
    }
    out
}

/// A whole slot between two boards, or one side of it for the edge of a single board, which is then drawn
/// from both ends by hand.
fn cut(([slot, bridge], size, side, room, without): Bridge, is_slot: bool) -> (String, String) {
    let (way, inward) = match side {
        Side::Inset => ("inset", HOLE / 2.0),
        Side::Outset => ("outset", -HOLE / 2.0),
        Side::Edge => ("on-edge", 0.0),
    };
    let half = room / 2;
    let places: Vec<i32> = (-half..=half).filter(|i| !without.contains(i)).collect();
    let (kind, trace) =
        (if is_slot { "Slot" } else { "Part" }, if without.is_empty() { "" } else { "_Trace" });
    let count = places.len();
    let name = format!("MouseBite-{kind}_{size}mm_{way}_D0.5mm_P0.85mm_{count}h{trace}");
    let row = |y: f64| places.iter().map(move |&i| (i as f64 * PITCH, y));
    // The board is below. The other one is above, beyond the slot.
    let mut holes: Vec<Point> = Vec::new();
    if is_slot {
        holes.extend(row(-slot - inward));
    }
    holes.extend(row(inward));
    let (r, x) = (slot / 2.0, (bridge + slot) / 2.0);
    // The slot ends round on both sides of the bridge.
    let mut edges = String::new();
    for side in [-1.0, 1.0] {
        let (start, mid) = if is_slot {
            ((x, -slot), (x - r, -r))
        } else {
            let near = r * std::f64::consts::FRAC_1_SQRT_2;
            ((x - r, -r), (x - near, near - r))
        };
        let _ = write!(
            edges,
            "(fp_arc (start {} {}) (mid {} {}) (end {} 0) (stroke (width 0.1) (type solid)) \
             (layer \"Edge.Cuts\"))",
            mm(side * start.0),
            mm(start.1),
            mm(side * mid.0),
            mm(mid.1),
            mm(side * x)
        );
    }
    let tracks = if without.is_empty() { "" } else { ", with room for tracks" };
    let about = format!(
        "Bridge of {bridge} mm across a slot of {slot} mm, {count} holes of 0.5 mm {}{tracks}",
        match side {
            Side::Inset => "in the board: nothing sticks out after breaking",
            Side::Outset => "in the bridge: nothing of the board is lost",
            Side::Edge => "on the edge",
        }
    );
    file(&name, &about, holes, edges)
}

fn file(name: &str, about: &str, holes: Vec<Point>, edges: String) -> (String, String) {
    let ends = |of: fn(&Point) -> f64| {
        let all = holes.iter().map(of);
        let far = HOLE / 2.0 + ROOM;
        [all.clone().fold(f64::MAX, f64::min) - far, all.fold(f64::MIN, f64::max) + far]
    };
    let ([left, right], [top, bottom]) = (ends(|p| p.0), ends(|p| p.1));
    let mut page = Page::silent(name, about, "mouse bite panel", [top, bottom]);
    let mut text = edges;
    for (x, y) in &holes {
        let _ = write!(
            text,
            "(pad \"\" np_thru_hole circle (at {} {}) (size {HOLE} {HOLE}) (drill {HOLE}) \
             (layers \"*.Cu\" \"*.Mask\"))",
            mm(*x),
            mm(*y)
        );
    }
    page.add(&text);
    // Around each row, on both sides of the board.
    let mut rows: Vec<f64> = holes.iter().map(|h| h.1).collect();
    rows.dedup();
    let far = HOLE / 2.0 + ROOM;
    for y in rows {
        for layer in ["F.CrtYd", "B.CrtYd"] {
            page.shape(
                &[(left, y - far), (right, y - far), (right, y + far), (left, y + far)],
                0.05,
                layer,
            );
        }
    }
    (name.to_owned(), page.write())
}

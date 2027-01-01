//! Connectors whose pins are counted: single contacts, screw terminals, DIN 41612. The others stand in
//! `connector.txt`.

use super::sign::{BODY, Fill, Leg, STEP, Shape, USUAL};
use super::table::{File, Kind, read, sign};

/// From where wires begin to where the contact begins.
const LEAD: f64 = 1.5 * STEP;

/// The middle one of `n` pins is at 0, or the one above the middle.
fn height(i: usize, n: usize) -> f64 {
    (((n - 1) / 2) as f64 - i as f64) * STEP
}

/// A pin whose inner end is at `to`.
fn leg(number: String, to: (f64, f64), turn: u32) -> Leg {
    let x = if turn == 0 { to.0 - LEAD } else { to.0 + LEAD };
    Leg {
        kind: "passive",
        look: "line",
        at: (x, to.1),
        turn,
        length: LEAD,
        name: format!("Pin_{number}"),
        number,
        size: 1.27,
        is_hidden: false,
        others: Vec::new(),
    }
}

/// Blades or springs without a case, as they stand for a connector on a cable.
fn contacts(n: usize, is_pin: bool) -> File {
    let (mut shape, mut legs) = (Shape::new(), Vec::new());
    let end = STEP / 2.0;
    for i in 0..n {
        let y = height(i, n);
        shape = if is_pin {
            let tip = [(0.254, y + 0.1524), (-0.254, y), (0.254, y - 0.1524)];
            let blade = [
                (0.889, y + 0.1524),
                tip[0],
                tip[1],
                tip[2],
                (0.889, y - 0.1524),
                (0.889, y + 0.1524),
            ];
            shape.line(&[(end, y), (0.889, y)], USUAL).area(&blade, USUAL, Fill::Full)
        } else {
            let spring = [
                (0.254, y + 0.508),
                (-0.508, y + 0.3048),
                (-0.508, y - 0.3048),
                (0.254, y - 0.508),
            ];
            shape.line(&[(-end, y), (-0.508, y)], USUAL).line(&spring, USUAL)
        };
        let (x, turn) = if is_pin { (end, 180) } else { (-end, 0) };
        legs.push(leg((i + 1).to_string(), (x, y), turn));
    }
    let (ending, what) = if is_pin { ("Pin", "pins") } else { ("Socket", "sockets") };
    let about = format!("Connector, one row of {n} {what}");
    let kind = Kind::new("J", about, "connector header plug cable", "Connector*:*_1x??_*");
    sign(format!("Conn_01x{n:02}_{ending}"), kind, shape, legs, Vec::new())
}

fn screws(n: usize) -> File {
    let end = STEP / 2.0;
    let mut shape = Shape::new().rect(
        (-end, height(0, n) + end),
        (end, height(n - 1, n) - end),
        BODY,
        Fill::Part,
    );
    let mut legs = Vec::new();
    for i in 0..n {
        let y = height(i, n);
        // The head of the screw with its slot.
        shape = shape.circle((0.0, y), 0.635, USUAL, Fill::None);
        shape = shape.line(&[(-0.4318, y - 0.4318), (0.4318, y + 0.4318)], 0.254);
        legs.push(leg((i + 1).to_string(), (-end, y), 0));
    }
    let about = format!("Screw terminal with {n} {}", if n == 1 { "place" } else { "places" });
    let kind = Kind::new("J", about, "terminal block clamp wire", "TerminalBlock*:*");
    sign(format!("Screw_Terminal_01x{n:02}"), kind, shape, legs, Vec::new())
}

/// `rows` are the letters, left and right. Of the pins in a row there can be every second one alone.
fn eurocard(rows: &str, n: usize, is_even: bool) -> File {
    let end = STEP / 2.0;
    let right = if rows.len() == 2 { 3.0 * end } else { end };
    let (top, low) = (height(0, n) + end, height(n - 1, n) - end);
    let mut shape = Shape::new().rect((-end, top), (right, low), BODY, Fill::Part);
    let mut legs = Vec::new();
    for (letter, left) in rows.to_lowercase().chars().zip([true, false]) {
        let (edge, inwards, turn) = if left { (-end, 1.0, 0) } else { (right, -1.0, 180) };
        for i in 0..n {
            let y = height(i, n);
            let number = if is_even { 2 * i + 2 } else { i + 1 };
            shape = shape.line(&[(edge, y), (edge + inwards * 0.762, y)], USUAL);
            shape = shape.circle((edge + inwards * 0.889, y), 0.127, USUAL, Fill::Full);
            legs.push(leg(format!("{letter}{number}"), (edge, y), turn));
        }
    }
    let count = rows.len();
    let about = match (count, is_even) {
        (1, _) => format!("DIN 41612, row {} of {n}", rows.to_lowercase()),
        (_, true) => format!("DIN 41612, rows {rows}, {n} even pins each"),
        _ => format!("DIN 41612, rows {rows} of {n}"),
    };
    let filters = if count == 1 { "DIN41612*1x*" } else { "DIN41612*2x*" };
    let kind = Kind::new("J", about, "connector Eurocard backplane VME", filters);
    let even = if is_even { "_EvenPins" } else { "" };
    sign(format!("DIN41612_{count:02}x{n:02}_{rows}{even}"), kind, shape, legs, Vec::new())
}

pub(crate) fn all() -> Vec<File> {
    let mut out = read(include_str!("connector.txt"));
    for n in 1..=60 {
        out.extend([contacts(n, true), contacts(n, false)]);
    }
    out.extend((1..=20).map(screws));
    out.push(eurocard("A", 32, false));
    for rows in ["AB", "AC", "AE", "ZB"] {
        out.extend([5, 8, 16].map(|n| eurocard(rows, n, true)));
        out.extend([10, 16, 32].map(|n| eurocard(rows, n, false)));
    }
    out.sort();
    out
}

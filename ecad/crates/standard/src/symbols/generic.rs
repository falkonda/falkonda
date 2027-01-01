//! Connectors of one and two rows with any number of pins. Nothing but counting: pins one step apart, the
//! first at the top left, and the ways of numbering that connectors have.

use super::sign::{BODY, Fill, Leg, STEP, Shape, Sign, Tell};

/// The body ends this far from the row in which wires are.
const EDGE: f64 = STEP / 2.0;
/// From the middle of the first row to where its wires begin.
const REACH: f64 = 2.0 * STEP;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Extra {
    None,
    /// Nails that hold it on the board.
    Nails,
    Shield,
}

/// How the pins of two rows are numbered.
#[derive(Clone, Copy, PartialEq)]
enum Count {
    OddEven,
    TopBottom,
    Around,
    LetterFirst,
    LetterLast,
}

const COUNTS: [(Count, &str, &str); 5] = [
    (Count::OddEven, "_Odd_Even", "odd numbers left, even ones right"),
    (Count::TopBottom, "_Top_Bottom", "first the left row down, then the right one down"),
    (Count::Around, "_Counter_Clockwise", "down the left row and up the right one, as a DIP"),
    (Count::LetterFirst, "_Row_Letter_First", "a1, a2 and so on left, b1, b2 and so on right"),
    (Count::LetterLast, "_Row_Letter_Last", "1a, 2a and so on left, 1b, 2b and so on right"),
];

const TWICE: &str = "Conn_02x40_Top_Bottom_Shielded";

impl Count {
    /// Of pin `i` in row `row`, of `n` in each.
    fn number(self, row: usize, i: usize, n: usize) -> String {
        let letter = ['a', 'b'][row];
        match self {
            Count::OddEven => (2 * i + row + 1).to_string(),
            Count::TopBottom => (row * n + i + 1).to_string(),
            Count::Around if row == 1 => (2 * n - i).to_string(),
            Count::Around => (i + 1).to_string(),
            Count::LetterFirst => format!("{letter}{}", i + 1),
            Count::LetterLast => format!("{}{letter}", i + 1),
        }
    }
}

/// The pins in each row, by their numbers.
fn draw(
    name: String,
    about: String,
    filters: &'static str,
    rows: &[Vec<String>],
    extra: Extra,
) -> (String, String) {
    let most = rows.iter().map(Vec::len).max().unwrap_or(0);
    // The middle one of the pins is at 0, or the one above the middle.
    let top = ((most - 1) / 2) as f64 * STEP;
    let low = top - (most - 1) as f64 * STEP - EDGE;
    let right = EDGE + (rows.len() - 1) as f64 * STEP;
    let middle = (right - EDGE) / 2.0;
    let gap = if extra == Extra::Shield { 0.254 } else { 0.0 };
    let mut shape = Shape::new();
    if extra == Extra::Shield {
        shape = shape.rect((-EDGE, top + EDGE), (right, low), 0.1524, Fill::None);
    }
    let corners = ((-EDGE + gap, top + EDGE - gap), (right - gap, low + gap));
    shape = shape.rect(corners.0, corners.1, BODY, Fill::Part);
    let mut legs = Vec::new();
    for (row, numbers) in rows.iter().enumerate() {
        // Towards the middle of the body.
        let (edge, inwards, turn) = if row == 0 { (-EDGE, 1.0, 0) } else { (right, -1.0, 180) };
        for (i, number) in numbers.iter().enumerate() {
            let y = top - i as f64 * STEP;
            // A pin that ends in a round contact.
            let from = edge + inwards * gap;
            shape = shape.line(&[(from, y), (from + inwards * 0.762, y)], 0.1524).circle(
                (from + inwards * 0.889, y),
                0.127,
                0.1524,
                Fill::Full,
            );
            legs.push(Leg {
                kind: "passive",
                look: "line",
                at: (edge - inwards * (REACH - EDGE), y),
                turn,
                length: REACH - EDGE + gap,
                name: format!("Pin_{number}"),
                number: number.clone(),
                size: 1.27,
                is_hidden: false,
                others: Vec::new(),
            });
        }
    }
    let at = (middle, low - (REACH - EDGE));
    match extra {
        Extra::None => {}
        Extra::Nails => {
            // The board under it, to which it is nailed.
            let y = low - 0.762;
            shape = shape.line(&[(middle - 1.016, y), (middle + 1.016, y)], BODY);
            shape = shape.line(&[(middle - 0.762, low), (middle - 0.762, y)], 0.1524);
            shape = shape.line(&[(middle + 0.762, low), (middle + 0.762, y)], 0.1524);
            legs.push(leg_below(at, 3.048, "MountPin", "MP"));
        }
        Extra::Shield => legs.push(leg_below(at, REACH - EDGE, "Shield", "SH")),
    }
    let value = match extra {
        Extra::None => ((middle, low - 1.27), ""),
        _ => ((middle + 1.27, low - 1.27), "left"),
    };
    Sign {
        name,
        reference: "J",
        about,
        keywords: "connector header socket plug",
        filters,
        tell: Tell::Numbers,
        is_power: false,
        texts: [Some(((middle, top + EDGE + 1.27), "")), Some(value)],
        is_locked: false,
        is_drawn: false,
        is_apart: false,
        is_dead: false,
        simulated: "",
        footprint: String::new(),
        sheet: "",
        figures: String::new(),
        shape,
        legs,
        others: Vec::new(),
    }
    .file()
}

fn leg_below(at: (f64, f64), length: f64, name: &str, number: &str) -> Leg {
    Leg {
        kind: "passive",
        look: "line",
        at,
        turn: 90,
        length,
        name: name.to_owned(),
        number: number.to_owned(),
        size: 1.27,
        is_hidden: false,
        others: Vec::new(),
    }
}

pub(crate) fn all(extra: Extra) -> Vec<(String, String)> {
    let (ending, what, one, two, odd) = match extra {
        Extra::None => (
            "",
            "Connector",
            "Connector*:*_1x??_*",
            "Connector*:*_2x??_*",
            "Connector*:*2Rows*Pins__* *FCC*2Rows*Pins__*",
        ),
        Extra::Nails => (
            "_MountingPin",
            "Connector with nails that can be connected",
            "Connector*:*_1x??-1MP*",
            "Connector*:*_2x??-1MP*",
            "Connector*:*2Rows*Pins-1MP* *FCC*2Rows*Pins-1MP*",
        ),
        Extra::Shield => (
            "_Shielded",
            "Connector with a shield",
            "Connector*:*_1x??-1SH*",
            "Connector*:*_2x??-1SH*",
            "Connector*:*2Rows*Pins_Shielded* *FCC*2Rows*Pins_Shielded*",
        ),
    };
    let mut out = Vec::new();
    for n in 1..=60 {
        let row = (1..=n).map(|i: usize| i.to_string()).collect();
        let about = format!("{what}, one row, 1 x {n}");
        out.push(draw(format!("Conn_01x{n:02}{ending}"), about, one, &[row], extra));
    }
    // With one pin in each row, all ways but the letters are the same.
    let rows = [vec!["1".to_owned()], vec!["2".to_owned()]];
    out.push(draw(
        format!("Conn_02x01{ending}"),
        format!("{what}, two rows, 2 x 1"),
        two,
        &rows,
        extra,
    ));
    for (count, name, how) in COUNTS {
        let has_letters = matches!(count, Count::LetterFirst | Count::LetterLast);
        for n in if has_letters { 1..=60 } else { 2..=40 } {
            let rows =
                [0, 1].map(|row| (0..n).map(|i| count.number(row, i, n)).collect::<Vec<_>>());
            let about = format!("{what}, two rows, 2 x {n}, {how}");
            out.push(draw(format!("Conn_02x{n:02}{name}{ending}"), about, two, &rows, extra));
        }
    }
    for n in (5..=75_usize).step_by(2) {
        let rows =
            [1, 2].map(|first| (first..=n).step_by(2).map(|i| i.to_string()).collect::<Vec<_>>());
        let about = format!("{what}, two rows, {n} pins, {}", COUNTS[0].2);
        out.push(draw(format!("Conn_2Rows-{n:02}Pins{ending}"), about, odd, &rows, extra));
    }
    if extra == Extra::Shield {
        // KiCad has it twice.
        let (_, text) = out.iter().find(|(n, _)| n == TWICE).expect("drawn above");
        let name = format!("{TWICE}_1");
        out.push((name.clone(), text.replace(TWICE, &name)));
    }
    out
}

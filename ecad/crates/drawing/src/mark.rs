//! Which way round a part goes: the pad that its first pin, its cathode or its plus side belongs to.

use ecad_board::{Board, Footprint, Pad, PadKind};

/// The pad that tells which way round, and what is written on it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Mark {
    /// `K` for a cathode, `+` for a plus side, else the number of the first pin.
    pub sign: String,
    /// The pads, by their place in the footprint. Some pins have several.
    pub pads: Vec<usize>,
    /// The design doesn't say it: it is what KiCad's libraries usually do.
    pub is_usual: bool,
}

/// Parts with two ends that can go either way round, by the letters of their names.
const EITHER_WAY: [&str; 21] = [
    "R", "C", "L", "F", "FB", "FL", "RV", "RT", "TH", "Y", "X", "SW", "S", "JP", "NT", "TP", "ANT", "AE", "E", "H", "SB",
];

/// The letters that a name begins with: `D` of `D12`.
pub fn letters(reference: &str) -> &str {
    let end = reference.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(reference.len());
    &reference[..end]
}

fn function(board: &Board, p: &Pad) -> String {
    let name = board.doc.find(p.node, "pinfunction").and_then(|n| board.doc.arg(n, 0));
    name.map(|a| board.doc.text(a).trim().to_lowercase()).filter(|n| n != "~").unwrap_or_default()
}

/// `K` or `+` if this name says that the pin is that end, and the same with `false` for the other end.
fn end(name: &str) -> Option<(&'static str, bool)> {
    Some(match name {
        "k" | "cathode" | "kathode" | "cat" => ("K", true),
        "a" | "anode" => ("K", false),
        "+" | "pos" | "plus" | "positive" => ("+", true),
        "-" | "neg" | "minus" | "negative" => ("+", false),
        _ => return None,
    })
}

/// `None` if the part can go either way round, or if nothing says which pin is the first.
pub fn mark(board: &Board, f: &Footprint) -> Option<Mark> {
    let mut numbers: Vec<&str> = Vec::new();
    for p in f.pads.iter().filter(|p| p.kind != PadKind::Mechanical && !p.number.is_empty()) {
        if !numbers.contains(&p.number.as_str()) {
            numbers.push(&p.number);
        }
    }
    let at = |number: &str, sign: &str, is_usual: bool| {
        let pads: Vec<usize> = f.pads.iter().enumerate().filter(|(_, p)| p.number == number).map(|(i, _)| i).collect();
        Some(Mark { sign: sign.to_owned(), pads, is_usual })
    };
    let first = numbers.iter().find(|n| matches!(**n, "1" | "A1")).copied();
    let [a, b] = numbers[..] else { return first.and_then(|n| at(n, n, false)) };
    let called = |number: &str| f.pads.iter().filter(|p| p.number == number).map(|p| function(board, p)).find(|n| !n.is_empty()).unwrap_or_default();
    let names = [called(a), called(b)];
    // What the pins are called counts first, then what is on the pads.
    for [x, y] in [[&*names[0], &*names[1]], [&*a.to_lowercase(), &*b.to_lowercase()]] {
        match (end(x), end(y)) {
            (Some((sign, true)), _) | (_, Some((sign, false))) => return at(a, sign, false),
            (Some((sign, false)), _) | (_, Some((sign, true))) => return at(b, sign, false),
            _ => {}
        }
    }
    // Diodes that work both ways call their ends A1 and A2.
    if names.iter().all(|n| matches!(n.as_str(), "a1" | "a2")) {
        return None;
    }
    let name = f.lib_id.rsplit(':').next().unwrap_or("");
    let begins = |all: &[&str]| all.iter().any(|n| name.starts_with(n));
    let kind = letters(f.reference());
    if begins(&["CP_"]) {
        return first.and_then(|n| at(n, "+", true));
    }
    if kind == "D" || kind == "LED" || begins(&["D_", "LED"]) {
        return first.and_then(|n| at(n, "K", true));
    }
    first.filter(|_| !EITHER_WAY.contains(&kind)).and_then(|n| at(n, n, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(name: &str, footprint: &str, pads: [(&str, &str); 2]) -> Option<(String, Vec<usize>, bool)> {
        let pads = pads.map(|(number, function)| {
            format!("(pad \"{number}\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (pinfunction \"{function}\"))")
        });
        let board = format!(
            "(kicad_pcb (version 20241229) (generator \"x\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal))
             (footprint \"{footprint}\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.Fab\")) {}))",
            pads.concat()
        );
        let board = Board::parse(&board).unwrap();
        mark(&board, &board.footprints[0]).map(|m| (m.sign, m.pads, m.is_usual))
    }

    #[test]
    fn the_names_of_pins_count_before_their_numbers() {
        let some = |sign: &str, pad: usize, is_usual: bool| Some((sign.to_owned(), vec![pad], is_usual));
        assert_eq!(of("D1", "D:D_SOD-123", [("1", "K"), ("2", "A")]), some("K", 0, false));
        // Some libraries have it the other way.
        assert_eq!(of("D1", "x:LED0603", [("1", "A"), ("2", "K")]), some("K", 1, false));
        assert_eq!(of("D1", "x:LED0603", [("1", "A"), ("2", "")]), some("K", 1, false));
        assert_eq!(of("D1", "D:D_SOD-123", [("1", ""), ("2", "~")]), some("K", 0, true));
        assert_eq!(of("D1", "D:D_SMA", [("1", "A1"), ("2", "A2")]), None);
        assert_eq!(of("C1", "C:CP_Elec_5x5", [("1", ""), ("2", "")]), some("+", 0, true));
        assert_eq!(of("BT1", "x:Holder", [("-", ""), ("+", "")]), some("+", 1, false));
        assert_eq!(of("C1", "C:C_0603", [("1", ""), ("2", "")]), None);
        assert_eq!(of("J1", "x:JST", [("1", ""), ("2", "")]), some("1", 0, false));
    }
}

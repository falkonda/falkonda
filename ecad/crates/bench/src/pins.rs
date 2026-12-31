//! Names of pins for boards whose files have none: from the schematic, and for the rest from the
//! symbol in the built-in library that is called like the part.

use ecad_board::{Board, Footprint};
use ecad_library::pack::built_in;
use ecad_library::{Libraries, Places};
use ecad_roles::Pins;
use ecad_schematic::{Design, PinKind, read_lib_symbol, stacked_numbers};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

/// The number, name and kind of each pin of a symbol.
type Symbol = Vec<(String, String, PinKind)>;

/// The schematic that lies beside a board, also one of KiCad 5 or older. Only read if the board lacks names
/// of pins, as nothing else is taken from it.
pub fn drawn_beside(board: &Board, path: &Path) -> Option<Design> {
    if !board.footprints.iter().any(|f| Pins::are_missing(board, f)) {
        return None;
    }
    let ends = ["kicad_sch", "sch"].map(|end| path.with_extension(end));
    ends.iter().filter(|p| p.exists()).find_map(|p| Design::load(p).ok())
}

/// All that can be found out about pins that the board says nothing about.
pub fn pins(board: &Board, design: Option<&Design>) -> Pins {
    let mut out = design.map_or_else(Pins::default, |d| Pins::of(board, d));
    let mut known: HashMap<String, Option<Symbol>> = HashMap::new();
    for (i, f) in board.footprints.iter().enumerate() {
        // Some people call the pins like the nets. A symbol of that name tells more then.
        let is_told = out.has(i) && !out.are_nets(board, i);
        let is_missing = Pins::are_missing(board, f) || told_of(f).is_some_and(|names| !has_names(board, f, &names));
        if is_told || !is_missing || f.pads.len() < 3 {
            continue;
        }
        let numbers: HashSet<&str> =
            f.pads.iter().map(|p| p.number.as_str()).filter(|n| !n.is_empty()).collect();
        let key = format!("{} {}", f.value(), numbers.len());
        let found = known.entry(key).or_insert_with(|| told(f, &numbers).or_else(|| look_up(f, &numbers)));
        for (number, name, kind) in found.iter().flatten() {
            out.add(i, number.clone(), name.clone(), *kind);
        }
    }
    out
}

/// Whether the board says itself what each of these pins is called.
fn has_names(board: &Board, f: &Footprint, names: &[&str]) -> bool {
    let has = |number: String| {
        f.pads.iter().filter(|p| p.number == number).any(|p| {
            let name = board.doc.find(p.node, "pinfunction").and_then(|n| board.doc.arg(n, 0));
            name.is_some_and(|a| !matches!(&*board.doc.text(a), "" | "~"))
        })
    };
    names.iter().enumerate().filter(|n| *n.1 != ".").all(|(k, _)| has((k + 1).to_string()))
}

/// The line of `legs.txt` that fits a part, by its name and the number of its pins.
fn told_of(f: &Footprint) -> Option<Vec<&'static str>> {
    let numbers: HashSet<&str> = f.pads.iter().map(|p| p.number.as_str()).filter(|n| !n.is_empty()).collect();
    let value = f.value().to_uppercase();
    let lines = include_str!("legs.txt").lines().filter(|l| !l.starts_with('#'));
    lines.filter_map(|line| {
        let mut words = line.split_whitespace();
        let (name, count) = (words.next()?, words.next()?.parse::<usize>().ok()?);
        let is_it = value.split_whitespace().any(|w| w.starts_with(name)) && count == numbers.len();
        is_it.then(|| (name.len(), words.collect::<Vec<_>>()))
    }).max_by_key(|l| l.0).map(|l| l.1)
}

fn told(f: &Footprint, numbers: &HashSet<&str>) -> Option<Symbol> {
    let names = told_of(f)?;
    if !(1..=names.len()).all(|n| numbers.contains(&*n.to_string())) {
        return None;
    }
    let kind = |name: &str| match name {
        "VOUT" | "OUT" | "+VO" => PinKind::PowerOut,
        "VIN" | "IN" | "GND" | "V+" | "V-" | "VCC" | "VEE" | "+VS" | "-VS" => PinKind::PowerIn,
        _ => PinKind::Unspecified,
    };
    let named = names.into_iter().enumerate().filter(|n| n.1 != ".");
    Some(named.map(|(k, name)| ((k + 1).to_string(), name.to_owned(), kind(name))).collect())
}

/// The symbols of the program by their names in capitals, without the `x` that stands for any
/// letter at their end.
fn names() -> &'static HashMap<String, Vec<(&'static str, &'static str)>> {
    static NAMES: OnceLock<HashMap<String, Vec<(&'static str, &'static str)>>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut out: HashMap<String, Vec<(&str, &str)>> = HashMap::new();
        for library in &built_in().symbols {
            for part in &library.parts {
                let name = part.name.trim_end_matches('x').to_uppercase();
                // Behind such a line stands the package, as in `LM7812_TO220`.
                if let Some((stem, _)) = name.split_once('_').filter(|s| s.0.len() >= 5) {
                    out.entry(stem.to_owned()).or_default().push((&library.name, &part.name));
                }
                // And such letters, as in `ULN2803A`.
                let stem = name.trim_end_matches(|c: char| c.is_ascii_uppercase());
                if (6..name.len()).contains(&stem.len()) && name.len() - stem.len() <= 4 {
                    out.entry(stem.to_owned()).or_default().push((&library.name, &part.name));
                }
                out.entry(name).or_default().push((&library.name, &part.name));
            }
        }
        out
    })
}

/// Whether a word is what a name stands for in which each `x` can be any letter or digit, as in
/// `TPS7A20xxxDQN`.
fn stands_for(name: &str, word: &str) -> bool {
    // The package may be missing at the end, as in `TPS3823-33` for `TPS3823-xxDBV`.
    let rest = name.get(word.len()..).unwrap_or("x");
    let is_package = name[..name.len() - rest.len()].ends_with('x') && rest.len() <= 4;
    (rest.is_empty() || is_package && rest.bytes().all(|b| b.is_ascii_uppercase()))
        && name.bytes().zip(word.bytes()).all(|(n, w)| match n {
            b'x' => w.is_ascii_alphanumeric(),
            _ => n.eq_ignore_ascii_case(&w),
        })
}

/// The symbols of the program with an `x` for any letter inside of their names.
fn patterns() -> &'static [(&'static str, &'static str)] {
    static PATTERNS: OnceLock<Vec<(&'static str, &'static str)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let mut out = Vec::new();
        for library in &built_in().symbols {
            let is_one = |name: &&str| {
                let fixed = name.bytes().take_while(|&b| b != b'x').count();
                fixed >= 5 && name.trim_end_matches('x').contains('x')
            };
            let names = library.parts.iter().map(|part| &*part.name).filter(is_one);
            out.extend(names.map(|name| (&*library.name, name)));
        }
        out
    })
}

/// The pins of the symbol with the longest name that a word of the part's value starts with. Its
/// pins have to have the numbers that the footprint has.
fn look_up(f: &Footprint, numbers: &HashSet<&str>) -> Option<Symbol> {
    let libraries = || {
        static ALL: OnceLock<Libraries> = OnceLock::new();
        ALL.get_or_init(|| Libraries::with(&Places { built_in: true, ..Places::default() }))
    };
    let bare = |text: &str| text.to_uppercase().replace(['-', '_'], "");
    let (value, package) = (f.value().to_uppercase(), bare(&f.lib_id));
    for word in value.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ',')) {
        // Short beginnings mean anything.
        let least = 5.max(word.len() * 6 / 10);
        for end in (least..=word.len()).rev().filter(|&n| word.is_char_boundary(n)) {
            let length = end;
            let like = patterns().iter().filter(|p| stands_for(p.1, &word[..end]));
            let mut others: Vec<Symbol> = Vec::new();
            for (library, name) in names().get(&word[..end]).into_iter().flatten().chain(like) {
                let Ok(symbol) = libraries().symbol(&format!("{library}:{name}")) else { continue };
                let Some((symbol, _)) = read_lib_symbol(&symbol.doc) else { continue };
                let pins: Symbol = symbol
                    .pins
                    .iter()
                    .flat_map(|p| {
                        let own = |number| (number, p.name.clone(), p.kind);
                        stacked_numbers(&p.number).into_iter().map(own)
                    })
                    .collect();
                let fits = numbers.iter().filter(|n| pins.iter().any(|p| p.0 == **n)).count();
                // A pad below can have a number of its own that the symbol lacks.
                let own: HashSet<&str> = pins.iter().map(|p| &*p.0).collect();
                if fits + 1 < numbers.len().max(own.len()) || fits < 2 {
                    continue;
                }
                // Its whole name, or one with the package that is on the board.
                let end = name.split_once('_').filter(|s| s.0.len() == end).map(|s| bare(s.1));
                let is_whole = end.is_some() || name.contains('x') || name.len() == length;
                if is_whole && end.is_none_or(|e| package.contains(&e)) {
                    return Some(pins);
                }
                others.push(pins);
            }
            // In another package the pins may lie in another way, so all have to say the same.
            let all = |s: &Symbol| s.iter().map(|p| (p.0.clone(), p.1.clone())).collect::<HashSet<_>>();
            if let Some(first) = others.first()
                && others.iter().all(|o| all(o) == all(first))
            {
                return others.into_iter().next();
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board_of(value: &str, count: usize) -> Board {
        let pads: String = (1..=count)
            .map(|n| format!("(pad \"{n}\" smd rect (at {n} 0) (size 0.5 0.5) (layers \"F.Cu\"))"))
            .collect();
        let text = format!(
            r#"(kicad_pcb (version 20260206) (generator "test") (layers (0 "F.Cu" signal) (2 "B.Cu" signal))
            (footprint "A" (layer "F.Cu") (at 0 0) (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {pads}))"#
        );
        Board::parse(text).unwrap()
    }

    fn pins_of(value: &str, count: usize) -> Option<Vec<String>> {
        let board = board_of(value, count);
        let f = &board.footprints[0];
        let numbers: HashSet<&str> = f.pads.iter().map(|p| p.number.as_str()).collect();
        let mut pins = look_up(f, &numbers)?;
        pins.sort_by(|a, b| a.0.cmp(&b.0));
        Some(pins.into_iter().map(|p| p.1).collect())
    }

    #[test]
    fn finds_symbols_by_order_numbers() {
        assert_eq!(pins_of("AO3401A", 3).unwrap(), ["G", "S", "D"]);
        assert_eq!(pins_of("AP2112K-1.8TRG1", 5).unwrap(), ["VIN", "GND", "EN", "NC", "VOUT"]);
        assert!(pins_of("AP63203WU-7", 6).unwrap().contains(&"SW".to_owned()));
        assert!(pins_of("STM32G431CBU6", 49).unwrap().contains(&"VDDA".to_owned()));
        let regulator = ["OUT", "GND", "EN", "IN", "Pad"];
        assert_eq!(pins_of("TPS7A2030PDQNR", 5).unwrap(), regulator);
        assert_eq!(pins_of("ULN2803 K1-K8", 18).unwrap()[0], "I1");
        assert_eq!(pins_of("LM7812CT", 3).unwrap(), ["VI", "GND", "VO"]);
        assert_eq!(pins_of("LM358", 3), None);
        let board = |value: &str| told_of(&board_of(value, 3).footprints[0]);
        assert_eq!(board("HT7533-1").unwrap(), ["GND", "VIN", "VOUT"]);
        assert_eq!(pins_of("USB_C", 12), None);
    }
}

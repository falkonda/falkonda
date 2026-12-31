//! Our symbols beside KiCad's of the same name: pins with the same numbers, kinds and names at the same
//! places, or a schematic would change that takes ours.
//!
//! ```sh
//! ECAD_KICAD_SYMBOLS=../kicad-symbols cargo test -p ecad-standard --test symbols_against_kicad -- --ignored --nocapture
//! ```

use ecad_sexpr::{Doc, NodeId};
use std::collections::BTreeSet;
use std::path::Path;

/// Of these, what only KiCad has is still KiCad's.
const PARTLY: [&str; 0] = [];

#[derive(Debug, Clone, PartialEq)]
struct Pin {
    unit: String,
    number: String,
    name: String,
    kind: String,
    /// Where wires go, and the way to the part.
    at: Vec<f64>,
    is_hidden: bool,
}

#[derive(Debug, PartialEq)]
struct Read {
    pins: Vec<Pin>,
    reference: String,
    is_power: bool,
    /// Names, then numbers of pins that aren't written.
    silent: [bool; 2],
    /// Left out of the simulation, of the list of parts, of the board.
    left_out: Vec<String>,
}

fn read(doc: &Doc) -> Read {
    let symbol = doc.find(doc.root(), "symbol").unwrap();
    let word = |n: NodeId, i| doc.arg(n, i).map(|a| doc.text(a).into_owned()).unwrap_or_default();
    let is_hidden = |n: NodeId| {
        doc.find(n, "hide").is_some_and(|h| word(h, 0) == "yes")
            || doc.children(n).any(|c| doc.head(c).is_none() && doc.text(c) == "hide")
    };
    let mut pins = Vec::new();
    for unit in doc.find_all(symbol, "symbol") {
        for pin in doc.find_all(unit, "pin") {
            let at = doc.find(pin, "at").unwrap();
            // The last two words: which part of several, and which way of drawing it.
            let name = word(unit, 0);
            let own = name.rsplitn(3, '_').take(2).collect::<Vec<_>>().join(" ");
            pins.push(Pin {
                // What belongs to all ways of drawing a single part belongs to the first one.
                unit: own.replace('0', "1"),
                number: word(doc.find(pin, "number").unwrap(), 0),
                name: word(doc.find(pin, "name").unwrap(), 0),
                kind: format!("{} {}", word(pin, 0), word(pin, 1)),
                at: (0..3).map(|i| word(at, i).parse().unwrap()).collect(),
                is_hidden: is_hidden(pin),
            });
        }
    }
    pins.sort_by(|a, b| {
        (&a.unit, &a.number, &a.at).partial_cmp(&(&b.unit, &b.number, &b.at)).unwrap()
    });
    let mut properties = doc.find_all(symbol, "property");
    let reference = properties.find(|&p| word(p, 0) == "Reference").map(|p| word(p, 1)).unwrap();
    let silent = ["pin_names", "pin_numbers"].map(|n| doc.find(symbol, n).is_some_and(is_hidden));
    let left_out = ["exclude_from_sim", "in_bom", "on_board"]
        .map(|n| format!("{n} {}", doc.find(symbol, n).map(|n| word(n, 0)).unwrap_or_default()));
    let is_power = doc.find(symbol, "power").is_some();
    Read { pins, reference, is_power, silent, left_out: left_out.to_vec() }
}

#[test]
#[ignore = "needs KiCad's libraries"]
fn pins_are_where_kicad_has_them() {
    let folder = std::env::var("ECAD_KICAD_SYMBOLS").expect("ECAD_KICAD_SYMBOLS names the folder");
    let (mut same, mut more, mut wrong) = (0, 0, Vec::new());
    for library in ecad_standard::symbols() {
        let kicads = Path::new(&folder).join(format!("{}.kicad_symdir", library.name));
        let names = std::fs::read_dir(&kicads).unwrap().map(|f| f.unwrap().path());
        let mut theirs: BTreeSet<String> = names
            .filter(|p| p.extension().is_some_and(|e| e == "kicad_sym"))
            .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
            .collect();
        for (name, text) in &library.symbols {
            if !theirs.remove(name) {
                more += 1;
                continue;
            }
            let file = std::fs::read_to_string(kicads.join(format!("{name}.kicad_sym"))).unwrap();
            let (ours, kicads) =
                (read(&Doc::parse(text.clone()).unwrap()), read(&Doc::parse(file).unwrap()));
            match ours == kicads {
                true => same += 1,
                false => wrong.push(format!("{}:{name}\n  {ours:?}\n  {kicads:?}", library.name)),
            }
        }
        if PARTLY.contains(&library.name) {
            println!("{}: {} are still KiCad's", library.name, theirs.len());
            continue;
        }
        wrong.extend(theirs.iter().map(|n| format!("{}:{n} is missing", library.name)));
    }
    println!("{same} as in KiCad, {more} that KiCad does not have, {} wrong", wrong.len());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

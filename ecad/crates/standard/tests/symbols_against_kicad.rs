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
const PARTLY: [&str; 2] = ["Transistor_BJT", "Transistor_FET"];

/// KiCad's have anode and cathode the wrong way round in the names of their pins, or none for the common one:
/// their own names, and those of the same symbol for usual diodes, say otherwise. Ours are right.
const MISNAMED: [&str; 7] = [
    "D_Dual_Series_AKC_Split",
    "D_Schottky_Dual_Series_",
    "D_Schottky_Dual_CommonCathode_KAA_",
    "D_Zener_Dual_CommonCathode_KAA_",
    // Its sheet has the LED between pins 2 (-) and 3 (+), as its drawing in KiCad.
    "SW_MEC_5",
    // Two cathodes and two outputs, where the sheets have anode, cathode, base and output.
    "6N138",
    "6N139",
];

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
    footprint: String,
    is_power: bool,
    /// Names, then numbers of pins that aren't written.
    silent: [bool; 2],
    /// Left out of the simulation, of the list of parts, of the board; whether its parts are alike.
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
                unit: own
                    .split(' ')
                    .map(|w| if w == "0" { "1" } else { w })
                    .collect::<Vec<_>>()
                    .join(" "),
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
    let [reference, footprint] = ["Reference", "Footprint"].map(|n| property(doc, n));
    let silent = ["pin_names", "pin_numbers"].map(|n| doc.find(symbol, n).is_some_and(is_hidden));
    let mut left_out = ["exclude_from_sim", "in_bom", "on_board"]
        .map(|n| format!("{n} {}", doc.find(symbol, n).map(|n| word(n, 0)).unwrap_or_default()))
        .to_vec();
    let is_single = pins.iter().all(|p: &Pin| p.unit.ends_with(" 1"));
    if !is_single && doc.find_all(symbol, "property").any(|p| word(p, 0) == "ki_locked") {
        left_out.push("parts that are not alike".to_owned());
    }
    let is_power = doc.find(symbol, "power").is_some();
    Read { pins, reference, footprint, is_power, silent, left_out }
}

fn property(doc: &Doc, name: &str) -> String {
    let symbol = doc.find(doc.root(), "symbol").unwrap();
    let word = |n: NodeId, i| doc.text(doc.arg(n, i).unwrap()).into_owned();
    let mut all = doc.find_all(symbol, "property");
    all.find(|&p| word(p, 0) == name).map(|p| word(p, 1)).unwrap_or_default()
}

#[test]
#[ignore = "needs KiCad's libraries"]
fn pins_are_where_kicad_has_them() {
    let folder = std::env::var("ECAD_KICAD_SYMBOLS").expect("ECAD_KICAD_SYMBOLS names the folder");
    let (mut same, mut more, mut renamed, mut wrong) = (0, 0, 0, Vec::new());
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
            let mut theirs = Doc::parse(file).unwrap();
            // Some are another one with another name.
            let own = ["Reference", "Footprint"].map(|n| property(&theirs, n));
            while let Some(parent) = theirs
                .find(theirs.root(), "symbol")
                .and_then(|s| theirs.arg(theirs.find(s, "extends")?, 0))
            {
                let parent = kicads.join(format!("{}.kicad_sym", theirs.text(parent)));
                theirs = Doc::parse(std::fs::read_to_string(parent).unwrap()).unwrap();
            }
            let (ours, mut kicads) = (read(&Doc::parse(text.clone()).unwrap()), read(&theirs));
            [kicads.reference, kicads.footprint] = own;
            // All others of these are Q and D.
            if ["CSD25402Q3A", "SiA462DJ", "SC35VB160S-G", "SC35VB80S-G"].contains(&name.as_str()) {
                kicads.reference.clone_from(&ours.reference);
            }
            // Names over the drawing help nobody.
            if ["LED_Dual_KAK", "LED_Dual_KKA"].contains(&name.as_str()) {
                kicads.silent = [true, false];
            }
            let is_named = library.name.starts_with("Transistor_")
                || ["Diode", "Diode_Bridge", "LED", "Isolator", "Relay"].contains(&library.name);
            let is_misnamed = MISNAMED.iter().any(|m| name.starts_with(m));
            if ours != kicads && (is_named || is_misnamed) {
                // All but the names has to be the same.
                for (theirs, our) in kicads.pins.iter_mut().zip(&ours.pins) {
                    if library.name == "Isolator"
                        && !["", "~"].contains(&&*theirs.name)
                        && !is_misnamed
                    {
                        continue;
                    }
                    if is_named && theirs.name != our.name {
                        println!("{name} {}: {:?} is {}", our.number, theirs.name, our.name);
                    }
                    theirs.name.clone_from(&our.name);
                }
                kicads.silent = ours.silent;
                renamed += usize::from(ours == kicads);
            }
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
    println!(
        "{same} as in KiCad, of these {renamed} with better names, {more} that KiCad does not have, {} wrong",
        wrong.len()
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

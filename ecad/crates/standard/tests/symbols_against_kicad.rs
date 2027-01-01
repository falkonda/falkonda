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
const PARTLY: [&str; 3] = ["Transistor_BJT", "Transistor_FET", "74xx_IEEE"];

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

/// The start of names, and what ours have instead of KiCad's footprint, which lacks pads for their pins.
const OTHER_FOOTPRINT: [(&str, &str); 19] = [
    // Sixteen pins on fourteen.
    ("MC3486N", "Package_DIP:DIP-16_W7.62mm"),
    // The seventh pin is called 8.
    ("BC2213A", "Package_SO:SSO-7-8_6.4x9.78mm_P2.54mm"),
    // 28 pins.
    ("PIC18F2450-ISO", "Package_SO:SOIC-28W_7.5x17.9mm_P1.27mm"),
    ("PIC18LF2450-ISO", "Package_SO:SOIC-28W_7.5x17.9mm_P1.27mm"),
    ("AUIPS6044G", "Package_SO:SOIC-28W_7.5x17.9mm_P1.27mm"),
    (
        "DRV8461SPWP",
        "Package_SO:Texas_PWP0028V_TSSOP-28-1EP_4.4x9.7mm_P0.65mm_EP3.4x9.7mm_Mask2.94x5.62mm",
    ),
    // Its balls are in four rows of three.
    ("TSC2007xYZG", "Package_BGA:Texas_DSBGA-12_1.61x2.11mm_Layout3x4_P0.5mm"),
    // 10 pins.
    ("MCP3427x-xMF", "Package_DFN_QFN:DFN-10-1EP_3x3mm_P0.5mm_EP1.58x2.35mm"),
    ("LT3430", "Package_SO:TSSOP-16-1EP_4.4x5mm_P0.65mm"),
    // Pin 3 is left out, not pin 6.
    ("LNK30", "Package_SO:PowerIntegrations_SO-8C"),
    // Pin 6 is left out, not pin 7.
    ("NCP107", "Package_DIP:DIP-8-N6_W7.62mm"),
    // The tab is pin 4.
    ("BCP53", "Package_TO_SOT_SMD:SOT-223"),
    ("BCP56", "Package_TO_SOT_SMD:SOT-223"),
    ("PBSS301PZ", "Package_TO_SOT_SMD:SOT-223"),
    ("PZT3904", "Package_TO_SOT_SMD:SOT-223"),
    ("PZT3906", "Package_TO_SOT_SMD:SOT-223"),
    // Two transistors on a footprint for one. There is none for them yet.
    ("IRF6802SD", ""),
    ("IRL6297SD", ""),
    // Nothing but a name for a case that has no third pin.
    ("STTH2002D", "Package_TO_SOT_THT:TO-220-2_Vertical"),
];

/// Pins of logic drawn by IEC 60617 that KiCad has otherwise than its own usual symbol of the same chip, or than
/// what the chip does: numbers, names, or outputs that are not open collectors. Ours are right.
const RIGHT_PINS: [(&str, &str); 56] = [
    ("7401", "2 3 1 5 6 4 10 8 9 13 11 12"),
    ("7404", "2 4 6 8 10 12"),
    ("7408", "6 8 11"),
    ("74165", "9"),
    ("74166", "9 13"),
    ("74173", "3 4 5 6"),
    ("74246", "4"),
    ("74247", "4"),
    ("74248", "4"),
    ("74249", "4"),
    ("7446", "4"),
    ("7447", "4"),
    ("7448", "4"),
    ("7451", "1"),
    ("74LS15", "12 6 8"),
    ("74LS194", "7 9"),
    ("74LS195", "4 5 6 7 11"),
    ("74LS245", "1"),
    ("74LS266", "3 4 10 11"),
    ("74LS290", "7 14"),
    ("74LS298", "12 13 14 15"),
    ("74LS347", "4"),
    ("74LS348", "6 7 9"),
    ("74LS395", "11 12 13 14 15"),
    ("74LS398", "2 9 12 19"),
    ("74LS399", "2 7 10 15"),
    ("74LS447", "4"),
    ("74LS49", "3"),
    ("74LS590", "1 2 3 4 5 6 7 15"),
    ("74LS591", "1 2 3 4 5 6 7 15"),
    ("74LS594", "1 2 3 4 5 6 7 15"),
    ("74LS596", "1 2 3 4 5 6 7 15"),
    ("74LS599", "1 2 3 4 5 6 7 15"),
    ("74LS621", "2 3 4 5 6 7 8 9 11 12 13 14 15 16 17 18"),
    ("74LS622", "2 3 4 5 6 7 8 9 11 12 13 14 15 16 17 18"),
    ("74LS638", "1 2 3 4 5 6 7 8 9"),
    ("74LS639", "1 2 3 4 5 6 7 8 9 11 12 13 14 15 16 17 18"),
    ("74LS640", "1 19"),
    ("74LS641", "1 2 3 4 5 6 7 8 9 11 12 13 14 15 16 17 18 19"),
    ("74LS642", "1 2 3 4 5 6 7 8 9 11 12 13 14 15 16 17 18 19"),
    ("74LS645", "1 19"),
    ("74LS683", "1 19"),
    ("74LS685", "1 19"),
    ("74LS686", "1"),
    ("74LS687", "1 22"),
    ("74LS688", "1"),
    ("74LS689", "1 19"),
    ("4002", "5"),
    ("4006", "11"),
    ("4012", "5"),
    ("4013", "12 13"),
    ("4021", "9 10 11"),
    ("4022", "14"),
    ("4041", "3 6 10 13"),
    ("4053", "3"),
    ("4072", "5"),
];

/// What a pin has for a number that KiCad gave one of another case, with 48, 16 or 20 pins, or of none.
fn renumbered(name: &str, number: &str) -> Option<String> {
    let n: Option<u32> = number.parse().ok();
    let down = |from: u32, by: u32| Some((n.filter(|n| *n >= from)? - by).to_string());
    if name.starts_with("MC9S08A") && name.ends_with("xFGE") {
        down(41, 4)
    } else if ["DNE", "FQE", "PAE"]
        .iter()
        .any(|c| name.strip_suffix(c).is_some_and(|n| ["MC9S08QG4x", "MC9S08QG8x"].contains(&n)))
    {
        down(13, 8)
    } else if name == "MSP430G2210ID" {
        let place = [1, 4, 7, 14, 15, 16, 17, 20].iter().position(|p| Some(*p) == n)?;
        Some((place + 1).to_string())
    } else if ["CH236D", "CH246D"].contains(&name) {
        // The pad under the chip.
        (number == "0").then(|| "21".to_owned())
    } else if ["P0544NL", "PA0297NL", "PA0510NL", "PA2002NL", "PA2008NL", "PA2009NL"]
        .contains(&name)
    {
        // KiCad's footprint numbers its pads through.
        let place = [1, 3, 4, 5, 6, 8].iter().position(|p| Some(*p) == n)?;
        Some((place + 1).to_string())
    } else if name == "STABI" {
        Some(if number == "3" { "1" } else { "2" }.to_owned())
    } else {
        let is_one = ["17", "19", "27", "29"].iter().any(|n| name == format!("MSP430F52{n}IYFF"));
        (is_one && number == "J7").then(|| "E6".to_owned())
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Pin {
    unit: String,
    number: String,
    name: String,
    kind: String,
    /// Where wires go, and the way to the part.
    at: Vec<f64>,
    is_hidden: bool,
    /// What else it can be.
    others: BTreeSet<String>,
}

impl Pin {
    fn order(&self) -> (&str, &str, &[f64]) {
        (&self.unit, &self.number, &self.at)
    }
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
                others: (doc.find_all(pin, "alternate"))
                    .map(|a| [0, 1, 2].map(|i| word(a, i)).join(" "))
                    .collect(),
            });
        }
    }
    pins.sort_by(|a, b| a.order().partial_cmp(&b.order()).unwrap());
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
    let (mut same, mut more, mut renamed, mut shown, mut moved) = (0, 0, 0, 0, 0);
    let mut wrong = Vec::new();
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
            let mut said = property(&theirs, "Description");
            while let Some(parent) = theirs
                .find(theirs.root(), "symbol")
                .and_then(|s| theirs.arg(theirs.find(s, "extends")?, 0))
            {
                // The name of the other one says what is drawn: `Q_NPN_ECB`.
                said = format!("{said} {}", theirs.text(parent));
                let parent = kicads.join(format!("{}.kicad_sym", theirs.text(parent)));
                theirs = Doc::parse(std::fs::read_to_string(parent).unwrap()).unwrap();
            }
            let our = Doc::parse(text.clone()).unwrap();
            if library.name.starts_with("Transistor_") {
                let ways = |text: &str| ["NPN", "PNP"].map(|way| text.contains(way));
                let (ours, kicads) = (ways(&property(&our, "Description")), ways(&said));
                if kicads[0] != kicads[1] && ours != kicads {
                    wrong
                        .push(format!("{}:{name} is NPN, PNP: {ours:?}, {kicads:?}", library.name));
                }
            }
            let (ours, mut kicads) = (read(&our), read(&theirs));
            [kicads.reference, kicads.footprint] = own;
            // Some kept the number they had on a sheet.
            let bare = kicads.reference.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            kicads.reference.truncate(bare);
            let other = OTHER_FOOTPRINT
                .iter()
                .find(|(n, f)| name.starts_with(n) && (*f == ours.footprint || f.is_empty()));
            if let Some((_, footprint)) = other {
                moved += usize::from(kicads.footprint != *footprint);
                kicads.footprint = (*footprint).to_owned();
            }
            // The one with a voltage that is set has no ground: its first pin is the one that sets it.
            if name == "LD1117V" {
                kicads.pins[0].name = "ADJ".to_owned();
                kicads.pins[0].kind = "input line".to_owned();
            }
            if name == "STTH2002D" {
                kicads.pins.retain(|p| p.number != "3");
            }
            let mut is_counted = false;
            for pin in &mut kicads.pins {
                if let Some(number) = renumbered(name, &pin.number) {
                    pin.number = number;
                    is_counted = true;
                }
            }
            if is_counted {
                moved += 1;
                kicads.pins.sort_by(|a, b| a.order().partial_cmp(&b.order()).unwrap());
            }
            // All others of these are Q and D.
            if ["CSD25402Q3A", "SiA462DJ", "SC35VB160S-G", "SC35VB80S-G"].contains(&name.as_str()) {
                kicads.reference.clone_from(&ours.reference);
            }
            // Names over the drawing help nobody.
            if ["LED_Dual_KAK", "LED_Dual_KKA"].contains(&name.as_str()) {
                kicads.silent = [true, false];
            }
            if library.name == "Simulation_SPICE" && ours.reference == "Q" {
                kicads.silent[0] = true;
            }
            if library.name.ends_with("_IEEE") {
                let wrong = RIGHT_PINS.iter().find(|(n, _)| n == name).map_or("", |(_, pins)| pins);
                for our in ours.pins.iter().filter(|p| wrong.split(' ').any(|w| w == p.number)) {
                    let place = |p: &&mut Pin| p.unit == our.unit && p.at == our.at;
                    if let Some(theirs) = kicads.pins.iter_mut().find(place) {
                        *theirs = our.clone();
                    }
                }
                kicads.pins.sort_by(|a, b| a.order().partial_cmp(&b.order()).unwrap());
            }
            // Nobody sees whether something is shown that isn't there.
            if kicads.pins.iter().all(|p| ["", "~"].contains(&&*p.name)) {
                kicads.silent[0] = ours.silent[0];
            }
            if kicads.pins.is_empty() {
                kicads.silent[1] = ours.silent[1];
            }
            // Names that KiCad has, but shows nobody.
            if kicads.silent[0] && !ours.silent[0] {
                kicads.silent[0] = false;
                shown += 1;
            }
            // Pins that KiCad gives no name at all.
            for (theirs, our) in kicads.pins.iter_mut().zip(&ours.pins) {
                if theirs.name.is_empty() && our.number == theirs.number && !our.name.is_empty() {
                    println!("{name} {}: is {}", our.number, our.name);
                    theirs.name.clone_from(&our.name);
                }
            }
            let is_named = library.name.starts_with("Transistor_")
                || [
                    "Diode",
                    "Diode_Bridge",
                    "LED",
                    "Isolator",
                    "Relay",
                    "Relay_SolidState",
                    "Triac_Thyristor",
                    "Transformer",
                    "Filter",
                    "RF_Filter",
                    "Valve",
                    "Motor",
                    "Connector_Audio",
                ]
                .contains(&library.name);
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
        "{same} as in KiCad, of these {renamed} with better names, {shown} that show their names and {moved} that had the wrong pads, {more} that KiCad does not have, {} wrong",
        wrong.len()
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

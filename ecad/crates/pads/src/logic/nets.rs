//! Compares the nets of the result with those that the file has: it lists every wire with the pins
//! at its ends, so what the drawing says can be checked.

use ecad_say::{say, word};
use super::design::*;
use super::symbol::number;
use ecad_import::{Import, Level};
use std::collections::{BTreeMap, BTreeSet};

/// `keys` are those of the parts of each sheet here, in their order.
pub fn check(out: &mut Import, design: &Design, keys: &[Vec<Option<String>>]) {
    let circuit = match out.circuit() {
        Ok(circuit) => circuit,
        Err(e) => {
            let text = word!("The nets could not be compared with those in the file");
            return out.report.item(Level::Changed, text, e);
        }
    };
    let Some(schematic) = &out.schematic else { return };
    let mut ours: BTreeMap<&str, BTreeMap<String, Vec<String>>> = BTreeMap::new();
    let mut theirs: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    let mut lost: BTreeSet<String> = BTreeSet::new();
    let mut open: Vec<(String, String)> = Vec::new();
    let mut pins = 0;
    for (at, sheet) in design.sheets.iter().enumerate() {
        let mut nets: BTreeMap<(usize, &str), &str> = BTreeMap::new();
        for net in &sheet.nets {
            for end in net.ways.iter().flat_map(|w| &w.ends).filter(|e| !e.starts_with("@@@")) {
                match design.find_part(sheet, end) {
                    Some((part, pin)) => {
                        nets.insert((part, pin), &net.name);
                    }
                    None => {
                        lost.insert(format!("{end} on {}", net.name));
                    }
                }
            }
        }
        let page = &schematic.pages[at];
        for (i, part) in sheet.parts.iter().enumerate() {
            let Some(key) = keys[at].get(i).and_then(Option::as_ref) else { continue };
            let Some(own) = page.parts.iter().find(|p| p.key == *key) else { continue };
            let Some((kind, gate)) = design.gate(part) else { continue };
            let path = format!("/{}/{}", page.id(), page.part_id(own));
            for p in part.pins(kind, gate) {
                let Some(net) = circuit.net(&path, &number(kind, &p.number)) else { continue };
                let name = format!("{}.{}", part.reference(kind), p.number);
                match nets.get(&(i, p.number.as_str())) {
                    Some(known) => {
                        pins += 1;
                        ours.entry(known).or_default().entry(net.to_owned()).or_default().push(name);
                        theirs.entry(net.to_owned()).or_default().insert(known);
                    }
                    None => open.push((name, net.to_owned())),
                }
            }
        }
    }
    let list = |pins: &[String]| {
        let more = if pins.len() > 4 { " …" } else { "" };
        format!("{}{more}", pins[..pins.len().min(4)].join(" "))
    };
    let mut notes: Vec<(&str, String)> = Vec::new();
    for (name, nets) in ours.iter().filter(|(_, n)| n.len() > 1) {
        let parts: Vec<String> = nets.values().map(|pins| list(pins)).collect();
        let text = word!("Nets that are in pieces here, but whole in the original");
        notes.push((text, format!("{name}: {}", parts.join(" and "))));
    }
    for (net, names) in theirs.iter().filter(|(_, n)| n.len() > 1) {
        let parts: Vec<String> =
            names.iter().map(|n| format!("{n} ({})", list(&ours[n][net]))).collect();
        notes.push((word!("Nets that are one here, but several in the original"), parts.join(", ")));
    }
    for (pin, net) in open.into_iter().filter(|(_, net)| theirs.contains_key(net)) {
        let text = word!("Pins that are open in the original, but connected here");
        notes.push((text, format!("{pin} to {net}")));
    }
    for end in lost {
        notes.push((word!("Wires that lead to pins that are not in the file"), end));
    }
    let count = ours.len();
    if notes.is_empty() && pins > 0 {
        let text = say!(
            "Checked: all {count} nets with their {pins} pins are the same as in the original"
        );
        out.report.add(Level::Info, text);
    }
    for (text, item) in notes {
        out.report.item(Level::Lost, text, item);
    }
}

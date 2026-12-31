//! Compares the nets of the result with those that the file lists with their pins.

use super::shelf;
use crate::binary::schematic::Schematic as File;
use ecad_import::{Import, Level};
use std::collections::{BTreeMap, BTreeSet};

/// `keys` holds the page of each part and its key there.
pub fn check(out: &mut Import, file: &File, names: &[String], keys: &[Option<(usize, String)>]) {
    let circuit = match out.circuit() {
        Ok(circuit) => circuit,
        Err(e) => {
            let text = "The nets could not be compared with those in the file";
            return out.report.item(Level::Changed, text, e);
        }
    };
    let Some(schematic) = &out.schematic else { return };
    let mut nets = BTreeMap::new();
    for (i, net) in file.nets.iter().enumerate() {
        nets.extend(net.pins.iter().map(|p| ((p.int(0), p.int(1)), i)));
    }
    let mut ours: BTreeMap<usize, BTreeMap<&str, Vec<String>>> = BTreeMap::new();
    let mut theirs: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    let mut open: Vec<(String, &str)> = Vec::new();
    let mut notes: Vec<(&str, String)> = Vec::new();
    let mut pins = 0;
    for (i, p) in file.parts.iter().enumerate() {
        let known = keys[i].as_ref().and_then(|(page, key)| {
            let page = &schematic.pages[*page];
            Some((page, page.parts.iter().find(|p| p.key == *key)?))
        });
        let Some((page, own)) = known else {
            notes.push(("Parts that are on no sheet", p.row.text(14).to_owned()));
            continue;
        };
        if shelf::is_sign(p) {
            continue;
        }
        let path = format!("/{}/{}", page.id(), page.part_id(own));
        let numbers = shelf::numbers(&schematic.symbols[own.symbol], own.unit);
        for (q, number) in numbers.enumerate() {
            let net = circuit.net(&path, number);
            let name = format!("{}.{number}", p.row.text(14));
            match (nets.get(&(i as i64, q as i64)), net) {
                (Some(known), Some(net)) => {
                    pins += 1;
                    ours.entry(*known).or_default().entry(net).or_default().push(name);
                    theirs.entry(net).or_default().insert(*known);
                }
                (None, Some(net)) => open.push((name, net)),
                (Some(known), None) => {
                    notes.push(("Pins that are open here", format!("{name} of {}", names[*known])));
                }
                (None, None) => {}
            }
        }
    }
    let list = |pins: &[String]| {
        let more = if pins.len() > 4 { " …" } else { "" };
        format!("{}{more}", pins[..pins.len().min(4)].join(" "))
    };
    for (net, own) in ours.iter().filter(|(_, n)| n.len() > 1) {
        let parts: Vec<String> = own.values().map(|pins| list(pins)).collect();
        let text = "Nets that are in pieces here, but whole in the original";
        notes.push((text, format!("{}: {}", names[*net], parts.join(" and "))));
    }
    for (net, own) in theirs.iter().filter(|(_, n)| n.len() > 1) {
        let parts: Vec<String> =
            own.iter().map(|n| format!("{} ({})", names[*n], list(&ours[n][net]))).collect();
        notes.push(("Nets that are one here, but several in the original", parts.join(", ")));
    }
    for (pin, net) in open.into_iter().filter(|(_, net)| theirs.contains_key(net)) {
        notes.push((
            "Pins that are open in the original, but connected here",
            format!("{pin} to {net}"),
        ));
    }
    let count = ours.len();
    if notes.is_empty() && pins > 0 {
        let text = format!(
            "Checked: all {count} nets with their {pins} pins are the same as in the original"
        );
        out.report.add(Level::Info, text);
    }
    for (text, item) in notes {
        out.report.item(Level::Lost, text, item);
    }
}

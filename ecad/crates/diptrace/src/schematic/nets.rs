//! Compares the nets of the result with those that the file lists with their pins.

use super::{BUS, TEXT, marks, shelf};
use crate::binary::schematic::Schematic as File;
use crate::design::{barred, net_names};
use ecad_import::{Import, Level, Report, letters};
use std::collections::{BTreeMap, BTreeSet, HashMap};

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
    let nets: BTreeMap<i64, usize> =
        file.nets.iter().enumerate().map(|(i, n)| (n.row.int(6), i)).collect();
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
        if p.row.int(22) >= shelf::PORT {
            continue;
        }
        let path = format!("/{}/{}", page.id(), page.part_id(own));
        let numbers = shelf::numbers(&schematic.symbols[own.symbol], own.unit);
        for (q, number) in p.pins.iter().zip(numbers) {
            let net = circuit.net(&path, number);
            let name = format!("{}.{number}", p.row.text(14));
            match (nets.get(&q.int(4)), net) {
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

/// The names of all nets. A sign that shows another name than that of its net is what people read
/// on the sheet, so the net gets that name, if nothing on the sheets shows the other one.
pub fn names(file: &File, report: &mut Report) -> Vec<String> {
    let mut names = net_names(file.nets.iter().map(|n| n.row.text(8)));
    let mut signs: HashMap<i64, BTreeSet<String>> = HashMap::new();
    let mut nets_of: HashMap<String, BTreeSet<i64>> = HashMap::new();
    for p in file.parts.iter().filter(|p| shelf::is_sign(p)) {
        let [mark, _] = marks::marks(&file.settings, p);
        let shown = letters::net(&barred(p.row.text(13).trim()));
        let net = p.pins[0].int(4);
        if mark.shown == marks::Shown::Name && !shown.is_empty() && net >= 0 {
            nets_of.entry(shown.clone()).or_default().insert(net);
            signs.entry(net).or_default().insert(shown);
        }
    }
    let is_label = |net: i64| file.shapes.iter().any(|s| s.0.int(3) == TEXT && s.2.int(0) == net);
    for (i, net) in file.nets.iter().enumerate() {
        let id = net.row.int(6);
        let Some(shown) = signs.get(&id).filter(|s| s.len() == 1).and_then(BTreeSet::first) else { continue };
        let has_name = net.wires.iter().any(|(w, _)| w.int(6) < 0 || [w.int(7), w.int(8)].contains(&BUS));
        if names.contains(shown) || nets_of[shown].len() > 1 || has_name || is_label(id) {
            continue;
        }
        let text = "Nets whose signs all show another name have that name now";
        report.item(Level::Changed, text, format!("{}: {shown}", names[i]));
        names[i].clone_from(shown);
    }
    names
}

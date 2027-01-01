//! Compares the nets of the result with those that the file lists with their pins.

use ecad_say::word;
use super::{BUS, TEXT, marks, shelf};
use crate::binary::schematic::Schematic as File;
use crate::design::{barred, net_names};
use ecad_import::{Import, KnownPin, Level, Report, compare_nets, letters};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// `keys` holds the page of each part and its key there.
pub fn check(out: &mut Import, file: &File, names: &[String], keys: &[Option<(usize, String)>]) {
    let nets: BTreeMap<i64, usize> =
        file.nets.iter().enumerate().map(|(i, n)| (n.row.int(6), i)).collect();
    let Some(schematic) = &out.schematic else { return };
    let mut all = Vec::new();
    let mut lost = Vec::new();
    for (i, p) in file.parts.iter().enumerate() {
        let known = keys[i].as_ref().and_then(|(page, key)| {
            Some((*page, schematic.pages[*page].parts.iter().find(|p| p.key == *key)?))
        });
        let Some((page, own)) = known else {
            lost.push(p.row.text(14).to_owned());
            continue;
        };
        if p.row.int(22) >= shelf::PORT {
            continue;
        }
        let numbers = shelf::numbers(&schematic.symbols[own.symbol], own.unit);
        all.extend(p.pins.iter().zip(numbers).map(|(q, number)| KnownPin {
            net: nets.get(&q.int(4)).copied(),
            page,
            key: own.key.clone(),
            number: number.to_owned(),
            part: p.row.text(14).to_owned(),
        }));
    }
    for name in lost {
        out.report.item(Level::Lost, word!("Parts that are on no sheet"), name);
    }
    compare_nets(out, names, &all);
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
        let text = word!("Nets whose signs all show another name have that name now");
        report.item(Level::Changed, text, format!("{}: {shown}", names[i]));
        names[i].clone_from(shown);
    }
    names
}

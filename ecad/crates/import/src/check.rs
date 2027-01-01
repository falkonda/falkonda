//! Compares the nets of a schematic with those that its file lists with their pins.

use ecad_say::{say, word};
use crate::{Import, Level};
use std::collections::{BTreeMap, BTreeSet};

/// A pin as the file has it.
#[derive(Clone, Debug)]
pub struct KnownPin {
    /// Its net in the list of names. `None` if it is open.
    pub net: Option<usize>,
    /// The page of its part and the key there.
    pub page: usize,
    pub key: String,
    pub number: String,
    /// What the part is called.
    pub part: String,
}

/// Tells what is connected in another way than in the file, or that nothing is.
pub fn compare_nets(out: &mut Import, names: &[String], pins: &[KnownPin]) {
    // Parts that are not on the board have no nets there.
    let parts = |out: &mut Import, change: &mut dyn FnMut(&mut bool)| {
        let pages = out.schematic.iter_mut().flat_map(|s| &mut s.pages);
        pages.flat_map(|p| &mut p.parts).for_each(|p| change(&mut p.not_on_board));
    };
    let mut before = Vec::new();
    parts(out, &mut |p| before.push(std::mem::take(p)));
    let circuit = out.circuit();
    let mut before = before.into_iter();
    parts(out, &mut |p| *p = before.next().unwrap_or_default());
    let circuit = match circuit {
        Ok(circuit) => circuit,
        Err(e) => {
            let text = word!("The nets could not be compared with those in the file");
            return out.report.item(Level::Changed, text, e);
        }
    };
    let Some(schematic) = &out.schematic else { return };
    let mut ours: BTreeMap<usize, BTreeMap<&str, Vec<String>>> = BTreeMap::new();
    let mut theirs: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    let mut open: Vec<(String, &str)> = Vec::new();
    let mut notes: Vec<(&str, String)> = Vec::new();
    let mut count = 0;
    let mut paths: BTreeMap<(usize, &str), Vec<String>> = BTreeMap::new();
    for u in schematic.uses() {
        let page = &schematic.pages[u.page];
        for p in &page.parts {
            paths.entry((u.page, &p.key)).or_default().push(format!("{}/{}", u.path, page.part_id(p)));
        }
    }
    for p in pins {
        let name = format!("{}.{}", p.part, p.number);
        let net = paths.get(&(p.page, p.key.as_str())).and_then(|all| circuit.net(all.first()?, &p.number));
        let net = net.or_else(|| circuit.net_of(&p.part, &p.number));
        match (p.net, net) {
            (Some(known), Some(net)) => {
                count += 1;
                ours.entry(known).or_default().entry(net).or_default().push(name);
                theirs.entry(net).or_default().insert(known);
            }
            (None, Some(net)) => open.push((name, net)),
            (Some(known), None) => {
                notes.push((word!("Pins that are open here"), format!("{name} of {}", names[known])));
            }
            (None, None) => {}
        }
    }
    let list = |pins: &[String]| {
        let more = if pins.len() > 4 { " …" } else { "" };
        format!("{}{more}", pins[..pins.len().min(4)].join(" "))
    };
    for (net, own) in ours.iter().filter(|(_, n)| n.len() > 1) {
        let parts: Vec<String> = own.values().map(|pins| list(pins)).collect();
        let text = word!("Nets that are in pieces here, but whole in the original");
        notes.push((text, format!("{}: {}", names[*net], parts.join(" and "))));
    }
    for (net, own) in theirs.iter().filter(|(_, n)| n.len() > 1) {
        let parts: Vec<String> =
            own.iter().map(|n| format!("{} ({})", names[*n], list(&ours[n][net]))).collect();
        notes.push((word!("Nets that are one here, but several in the original"), parts.join(", ")));
    }
    for (pin, net) in open.into_iter().filter(|(_, net)| theirs.contains_key(net)) {
        let text = word!("Pins that are open in the original, but connected here");
        notes.push((text, format!("{pin} to {net}")));
    }
    if notes.is_empty() && count > 0 {
        let text = say!(
            "Checked: all {} nets with their {count} pins are the same as in the original",
            ours.len()
        );
        out.report.add(Level::Info, text);
    }
    for (text, item) in notes {
        out.report.item(Level::Lost, text, item);
    }
}

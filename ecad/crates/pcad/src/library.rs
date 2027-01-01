//! Libraries (`.lia`): symbols, footprints, and the components that tie them.

use ecad_say::word;
use crate::board::{self, parts};
use crate::names::original;
use crate::schematic::shelf::{self, Shop};
use crate::tree::Node;
use crate::{FileKind, PROGRAM, kind_of, read};
use ecad_import::board::{Field, Layer, Text};
use ecad_import::{Level, Library, Report, Symbols, file_name};
use std::collections::{HashMap, HashSet};

/// `None` if it is a design or something else.
pub fn import(data: &[u8]) -> Option<Library> {
    let root = read(data)?;
    if kind_of(&root)? != FileKind::Library {
        return None;
    }
    let mut report = Report::default();
    let symbols = symbols(&root, &mut report);
    let mut out = Library { source: PROGRAM.to_owned(), report, symbols, ..Library::default() };
    footprints(&root, &mut out);
    Some(out)
}

fn inside<'a>(root: &'a Node, name: &'static str) -> impl Iterator<Item = &'a Node> {
    root.all("library").flat_map(move |l| l.all(name))
}

fn symbols(root: &Node, report: &mut Report) -> Vec<ecad_import::schematic::Symbol> {
    let shop = Shop::new(root);
    let mut out = Symbols::default();
    let mut used: HashSet<*const Node> = HashSet::new();
    let mut aliases: HashMap<String, Vec<String>> = HashMap::new();
    for (alias, name) in inside(root, "compalias").map(Node::pair) {
        aliases.entry(name).or_default().push(alias);
    }
    for c in inside(root, "compdef") {
        let mut whole = true;
        for a in c.all("attachedsymbol") {
            match shop.drawing(a.word("symbolname")) {
                Some(d) => _ = used.insert(d),
                None => whole = false,
            }
        }
        if !whole {
            let text = word!("Parts whose symbol is in another library");
            report.item(Level::Lost, text, original(c));
        }
        let made = shelf::library_symbol(&shop, c);
        for alias in aliases.get(c.text(0)).into_iter().flatten() {
            let mut other = made.clone();
            other.name = file_name(alias);
            if let Some(f) = other.fields.iter_mut().find(|f| f.name == "Value") {
                f.value = ecad_import::letters::plain(alias);
            }
            out.add(other);
        }
        out.add(made);
    }
    for d in inside(root, "symboldef").filter(|d| !used.contains(&(*d as *const Node))) {
        out.add(shelf::alone(&shop, d));
    }
    out.all
}

fn footprints(root: &Node, out: &mut Library) {
    let mut c = board::Converter::new(root);
    // Pads are called like the pins of the first component that uses the pattern.
    let mut owners: HashMap<&str, &Node> = HashMap::new();
    for d in inside(root, "compdef") {
        d.all("attachedpattern").for_each(|p| _ = owners.entry(p.word("patternname")).or_insert(d));
    }
    let mut all = Vec::new();
    for p in inside(root, "patterndefextended").chain(inside(root, "patterndef")) {
        let Some(drawn) = parts::graphics(p, "") else {
            c.report.item(Level::Lost, word!("Footprints without a drawing"), original(p));
            continue;
        };
        let name = original(p);
        let pins = parts::pins(owners.get(name).or_else(|| owners.get(p.text(0))).copied(), name);
        let mut f = c.footprint(p, drawn, &pins, &HashMap::new());
        f.key = format!("footprint {}", all.len());
        f.fields[0].text.text = "REF**".to_owned();
        f.fields[1].text.text.clone_from(&f.name);
        f.fields.retain(|f| f.name != "Type");
        for t in f.fields.iter_mut().map(|f: &mut Field| &mut f.text).filter(|t: &&mut Text| t.layer == Layer::CMTS) {
            (t.layer, t.visible) = (Layer::F_FAB, false);
        }
        if let Some(about) = p.attribute("Description") {
            about.clone_into(&mut f.description);
        }
        all.push(f);
    }
    let (mut made, report) = c.finish();
    made.footprints = all;
    out.report.append(report);
    out.add_footprints(made, Default::default());
}

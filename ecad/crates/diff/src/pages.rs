//! Two states of a schematic with all its sheets.

use crate::gist::{Pairs, gist, id};
use crate::links::{Pin, compare, words};
use crate::{Change, Did, Kind, Place, as_name, sorted, turned};
use ecad_say::{Said, say, word};
use ecad_schematic::{Design, Nets, unescape};
use ecad_sexpr::NodeId;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// What is different in the schematic `new`, seen from `old`.
pub fn designs(old: &Design, new: &Design) -> Vec<Change> {
    let mut out = Vec::new();
    let sheets = sheets(old, new, &mut out);
    let pairs = parts(old, new, &mut out);
    connections(old, new, &pairs, &mut out);
    drawings(old, new, &sheets, &mut out);
    sorted(out)
}

/// The sheets that are the same one, in `old` and in `new`.
pub fn same_sheets(old: &Design, new: &Design) -> Vec<(usize, usize)> {
    sheet_pairs(old, new).both
}

fn sheet_pairs(old: &Design, new: &Design) -> Pairs {
    let (a, b) = (&old.sheets, &new.sheets);
    let mut pairs = Pairs::new(a.len(), b.len());
    // The top page can have another id, but it is the top page.
    pairs.by(|i| a[i].parent.is_none().then_some(i), |j| b[j].parent.is_none().then_some(j));
    pairs.by(|i| Some(a[i].path.clone()), |j| Some(b[j].path.clone()));
    pairs.by(|i| Some(a[i].name.clone()), |j| Some(b[j].name.clone()));
    pairs
}

fn sheets(old: &Design, new: &Design, out: &mut Vec<Change>) -> Vec<(usize, usize)> {
    let (a, b) = (&old.sheets, &new.sheets);
    let pairs = sheet_pairs(old, new);
    let title = |d: &Design, i: usize| if d.sheets[i].own_name.is_empty() { say!("First sheet") } else { as_name(&d.sheets[i].own_name) };
    let symbol = |d: &Design, i: usize| {
        let (sheet, n) = d.sheets[i].parent?;
        Some(Place { sheet, node: d.page(sheet).sheets.get(n)?.node })
    };
    for &(i, j) in &pairs.both {
        if a[i].own_name != b[j].own_name && a[i].parent.is_some() {
            let change = Change::new(Kind::Sheets, Did::Changed, title(new, j), say!("Was called {was}", was = title(old, i)));
            out.push(change.at(symbol(old, i).into_iter().collect(), symbol(new, j).into_iter().collect()));
        }
    }
    let count = |d: &Design, i: usize| match d.sheets[i].parts.len() {
        1 => say!("With 1 part"),
        n => say!("With {n} parts"),
    };
    for &i in &pairs.gone {
        out.push(Change::new(Kind::Sheets, Did::Removed, title(old, i), count(old, i)).at(symbol(old, i).into_iter().collect(), vec![]));
    }
    for &j in &pairs.new {
        out.push(Change::new(Kind::Sheets, Did::Added, title(new, j), count(new, j)).at(vec![], symbol(new, j).into_iter().collect()));
    }
    pairs.both
}

fn parts(old: &Design, new: &Design, out: &mut Vec<Change>) -> HashMap<String, String> {
    let (a, b) = (old.real_parts(), new.real_parts());
    let key = |d: &Design, p: usize| {
        let part = &d.parts[p];
        // Without the top page, as its id changes when a project is copied.
        let path = &d.sheets[part.sheet].path;
        let below = path.trim_start_matches('/').split_once('/').map_or("", |p| p.1);
        Some((below.to_owned(), d.symbol(part).uuid.clone())).filter(|k| !k.1.is_empty())
    };
    let named = |d: &Design, p: usize| {
        let part = &d.parts[p];
        Some((part.reference.clone(), part.unit)).filter(|n| !n.0.ends_with('?'))
    };
    let mut pairs = Pairs::new(a.len(), b.len());
    pairs.by(|i| key(old, a[i]), |j| key(new, b[j]));
    pairs.by(|i| named(old, a[i]), |j| named(new, b[j]));
    let place = |d: &Design, p: usize| Place { sheet: d.parts[p].sheet, node: d.symbol(&d.parts[p]).node };
    let mut called = HashMap::new();
    // Units of one part say the same, which is told once.
    let mut told: BTreeMap<(String, Did, Said, bool), (Vec<Place>, Vec<Place>)> = BTreeMap::new();
    for &(i, j) in &pairs.both {
        let (x, y) = (a[i], b[j]);
        called.insert(old.parts[x].reference.clone(), new.parts[y].reference.clone());
        let (words, only_looks) = part(old, x, new, y);
        if !words.is_empty() {
            let at = told.entry((new.parts[y].reference.clone(), Did::Changed, Said::join(words, ". "), only_looks)).or_default();
            at.0.push(place(old, x));
            at.1.push(place(new, y));
        }
    }
    let about = |d: &Design, p: usize| as_name(&d.parts[p].value);
    for &i in &pairs.gone {
        let at = told.entry((old.parts[a[i]].reference.clone(), Did::Removed, about(old, a[i]), false)).or_default();
        at.0.push(place(old, a[i]));
    }
    for &j in &pairs.new {
        let at = told.entry((new.parts[b[j]].reference.clone(), Did::Added, about(new, b[j]), false)).or_default();
        at.1.push(place(new, b[j]));
    }
    for ((name, did, words, only_looks), (x, y)) in told {
        let change = Change::new(Kind::Parts, did, Said::name(name), words).at(x, y);
        out.push(if only_looks { change.looks() } else { change });
    }
    called
}

/// The words, and whether it only looks different.
fn part(old: &Design, x: usize, new: &Design, y: usize) -> (Vec<Said>, bool) {
    let (p, q) = (&old.parts[x], &new.parts[y]);
    let (a, b) = (old.symbol(p), new.symbol(q));
    let mut words: Vec<Said> = Vec::new();
    if p.reference != q.reference {
        words.push(say!("Was called {was}", was = as_name(&p.reference)));
    }
    if p.value != q.value {
        words.push(turned(say!("Value"), &unescape(&p.value), &unescape(&q.value)));
    }
    let names: BTreeSet<&String> = a.fields.iter().chain(&b.fields).map(|f| &f.name).collect();
    for n in names {
        if matches!(n.as_str(), "Reference" | "Value") || n.starts_with("ki_") {
            continue;
        }
        let of = |s: &ecad_schematic::Symbol| s.field(n).filter(|v| *v != "~").map_or(String::new(), unescape);
        let (v, w) = (of(a), of(b));
        if v != w {
            words.push(turned(as_name(n), &v, &w));
        }
    }
    let marks = [
        (a.dnp, b.dnp, word!("Is not fitted any more"), word!("Is fitted now")),
        (!a.on_board, !b.on_board, word!("Is not on the board any more"), word!("Is on the board now")),
        (!a.in_bom, !b.in_bom, word!("Is not in the parts list any more"), word!("Is in the parts list now")),
        (!a.in_simulation, !b.in_simulation, word!("Is left out of the simulation"), word!("Is in the simulation now")),
    ];
    for (was, is, on, off) in marks {
        if was != is {
            words.push(Said::known(if is { on } else { off }));
        }
    }
    if p.unit != q.unit {
        words.push(say!("Another unit of the part: {had} → {has}", had = p.unit, has = q.unit));
    }
    if a.alternates != b.alternates {
        words.push(say!("Pins with other functions"));
    }
    if a.lib_id != b.lib_id {
        words.push(turned(say!("Symbol"), &a.lib_id, &b.lib_id));
    } else {
        let symbol = |d: &Design, s: usize, lib: Option<usize>| {
            let page = d.page(s);
            lib.map(|l| gist(&page.doc, page.library[l].node, &["property"]))
        };
        if symbol(old, p.sheet, a.lib) != symbol(new, q.sheet, b.lib) {
            words.push(say!("Its symbol is drawn or numbered otherwise"));
        }
    }
    if !words.is_empty() {
        return (words, false);
    }
    let to = old.sheets[p.sheet].name != new.sheets[q.sheet].name;
    if to {
        words.push(say!("On the sheet {sheet} now", sheet = as_name(&new.sheets[q.sheet].own_name)));
    } else if a.at != b.at {
        words.push(say!("At another place"));
    } else if (a.turn.x, a.turn.y) != (b.turn.x, b.turn.y) {
        words.push(say!("Turned"));
    }
    (words, true)
}

fn connections(old: &Design, new: &Design, called: &HashMap<String, String>, out: &mut Vec<Change>) {
    let names: HashSet<&String> = called.values().collect();
    let nets = |d: &Design, name: &dyn Fn(&str) -> Option<String>| -> BTreeMap<Pin, String> {
        let nets = Nets::new(d);
        let all = nets.all.iter().flat_map(|n| n.nodes.iter().map(|p| (p, n.name.clone())));
        all.filter_map(|(p, net)| Some(((name(&p.reference)?, p.pin.clone()), net))).collect()
    };
    let then = nets(old, &|r| called.get(r).cloned());
    let now = nets(new, &|r| names.contains(&r.to_owned()).then(|| r.to_owned()));
    let links = compare(&then, &now);
    let place = |d: &Design, part: &str| -> Vec<Place> {
        let all = d.parts.iter().filter(|p| p.reference == part);
        all.map(|p| Place { sheet: p.sheet, node: d.symbol(p).node }).collect()
    };
    let was: HashMap<&String, &String> = called.iter().map(|(a, b)| (b, a)).collect();
    // The labels say where a name is.
    let labels = |d: &Design, net: &str| -> Vec<Place> {
        let own = net.rsplit('/').next().unwrap_or(net);
        let of = |s: usize| d.page(s).labels.iter().filter(move |l| l.text == own).map(move |l| Place { sheet: s, node: l.node });
        (0..d.sheets.len()).flat_map(of).collect()
    };
    for (a, b) in &links.renamed {
        let change = Change::new(Kind::Connections, Did::Changed, Said::name(unescape(b)), say!("Was called {was}", was = Said::name(unescape(a))));
        out.push(change.at(labels(old, a), labels(new, b)));
    }
    for ((part, pin), a, b) in &links.moved {
        let change = Change::new(Kind::Connections, Did::Changed, Said::name(format!("{part}.{pin}")), words(a.as_deref(), b.as_deref()));
        out.push(change.at(place(old, was.get(part).map_or(part, |p| p)), place(new, part)));
    }
}

/// What is on the pages beside parts and sheets. It only looks different, as connections are told by themselves.
fn drawings(old: &Design, new: &Design, sheets: &[(usize, usize)], out: &mut Vec<Change>) {
    let mut seen = HashSet::new();
    for &(i, j) in sheets {
        // A page that is used twice is told once.
        if !seen.insert((old.sheets[i].page, new.sheets[j].page)) {
            continue;
        }
        let (a, b) = (old.page(i), new.page(j));
        let own = &new.sheets[j].own_name;
        let title = if own.is_empty() { say!("First sheet") } else { as_name(own) };
        let words = |p: &ecad_schematic::Page| -> Vec<(String, NodeId)> {
            let kinds = ["text", "text_box"];
            let doc = &p.doc;
            let all = doc.children(doc.root()).filter(|&n| doc.head(n).is_some_and(|h| kinds.contains(&h)));
            all.filter_map(|n| Some((doc.text(doc.arg(n, 0)?).into_owned(), n))).collect()
        };
        let (x, y) = (words(a), words(b));
        let mut pairs = Pairs::new(x.len(), y.len());
        pairs.by(|i| id(&a.doc, x[i].1).map(str::to_owned), |j| id(&b.doc, y[j].1).map(str::to_owned));
        pairs.by(|i| Some(x[i].0.clone()), |j| Some(y[j].0.clone()));
        let short = |t: &str| Said::name(format!("“{}”", t.lines().next().unwrap_or_default()));
        let at = |sheet: usize, node: NodeId| vec![Place { sheet, node }];
        for &(k, l) in &pairs.both {
            if x[k].0 != y[l].0 {
                let change = Change::new(Kind::Drawings, Did::Changed, short(&y[l].0), say!("Was {was}", was = short(&x[k].0)));
                out.push(change.at(at(i, x[k].1), at(j, y[l].1)));
            }
        }
        for &k in &pairs.gone {
            out.push(Change::new(Kind::Drawings, Did::Removed, short(&x[k].0), Said::default()).at(at(i, x[k].1), vec![]));
        }
        for &l in &pairs.new {
            out.push(Change::new(Kind::Drawings, Did::Added, short(&y[l].0), Said::default()).at(vec![], at(j, y[l].1)));
        }
        let lines = |p: &ecad_schematic::Page| -> HashMap<String, NodeId> {
            let kinds = [
                "wire", "bus", "bus_entry", "junction", "no_connect", "label", "global_label", "hierarchical_label", "polyline",
                "rectangle", "circle", "arc", "bezier", "ellipse", "image", "table",
            ];
            let doc = &p.doc;
            let all = doc.children(doc.root()).filter(|&n| doc.head(n).is_some_and(|h| kinds.contains(&h)));
            all.map(|n| (gist(doc, n, &[]), n)).collect()
        };
        let (then, now) = (lines(a), lines(b));
        let gone: Vec<Place> = then.iter().filter(|(k, _)| !now.contains_key(*k)).map(|(_, n)| Place { sheet: i, node: *n }).collect();
        let fresh: Vec<Place> = now.iter().filter(|(k, _)| !then.contains_key(*k)).map(|(_, n)| Place { sheet: j, node: *n }).collect();
        if !gone.is_empty() || !fresh.is_empty() {
            let words = say!("{new} new and {gone} gone of the wires, labels and lines", new = fresh.len(), gone = gone.len());
            let mut change = Change::new(Kind::Drawings, Did::Changed, title, words).at(gone, fresh).looks();
            change.old.sort_by_key(|p| p.node.index());
            change.new.sort_by_key(|p| p.node.index());
            out.push(change);
        }
    }
}

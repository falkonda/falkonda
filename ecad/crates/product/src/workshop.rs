//! All files for whoever makes the cables: drawings, tables, the list to order from, the board to lay them on, and the
//! list to test them by. And the other way: cables out of a file, or a table that goes back into a product.

use crate::cables::{Foot, Harness, orders_csv, wires_csv};
use crate::color::Color;
use crate::file::{By, Cable, End, Link, Product, Shield};
use crate::member::Member;
use crate::whole::Whole;
use crate::{lay, plan, table, trial, wireviz};
use ecad_drawing::PAPERS;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

/// The papers that the board is made for without asking: what most printers have.
const USUAL: [usize; 2] = [0, 1];

/// The files with their names, and what somebody should know of them.
#[derive(Clone, Debug, Default)]
pub struct Files {
    pub all: Vec<(String, Vec<u8>)>,
    pub doubts: Vec<String>,
}

/// Everything for these cables. `name` is that of the product, `date` stands on the drawings.
pub fn files(name: &str, made: &[Harness], date: &str) -> Files {
    let mut out = Files::default();
    if made.is_empty() {
        return out;
    }
    let mut add = |name: &str, bytes: Vec<u8>| out.all.push((name.to_owned(), bytes));
    let sheets: Vec<_> = made.iter().flat_map(|h| plan::sheets(name, h, date)).collect();
    add("cables.pdf", ecad_drawing::as_pdf(&sheets));
    add("cables.csv", wires_csv(made).into_bytes());
    add("cable-parts.csv", orders_csv(made).into_bytes());
    add("cable-tests.csv", trial::csv(made).into_bytes());
    add("cables.yml", wireviz::write(made).into_bytes());
    let mut doubts: Vec<String> = Vec::new();
    for paper in USUAL.map(|i| PAPERS[i]) {
        let (pages, why) = board(name, made, paper, lay::WIDE, date);
        if !pages.is_empty() {
            add(&format!("cable-board-{}.pdf", paper.0), ecad_drawing::as_pdf(&pages));
        }
        doubts.extend(why);
    }
    doubts.extend(made.iter().flat_map(|h| &h.doubts).cloned());
    let mut seen = BTreeSet::new();
    doubts.retain(|d| seen.insert(d.clone()));
    out.doubts = doubts;
    out
}

/// The boards of all these cables on this paper, and why some have none.
pub fn board(name: &str, made: &[Harness], paper: (&'static str, [f64; 2]), wide: f64, date: &str) -> (Vec<ecad_drawing::Drawing>, Vec<String>) {
    let (mut pages, mut doubts) = (Vec::new(), Vec::new());
    for h in made {
        match lay::pages(name, h, paper, wide, date) {
            Ok(all) => pages.extend(all),
            Err(why) => doubts.push(why),
        }
    }
    (pages, doubts)
}

/// Whether a file is one that [`open`] reads, by its name.
pub fn is_cables(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["yml", "yaml", "csv", "tsv"].iter().any(|o| e.eq_ignore_ascii_case(o)))
}

/// The cables of a table, or of a file of WireViz.
pub fn open(path: &Path) -> Result<Vec<Harness>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = String::from_utf8(bytes).unwrap_or_else(|e| e.into_bytes().iter().map(|b| *b as char).collect());
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let is_yaml = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("yml") || e.eq_ignore_ascii_case("yaml"));
    let read = if is_yaml { wireviz::read(&text, &name) } else { table::read(&text, &name) };
    read.map_err(|e| format!("{}: {e}", path.display()))
}

/// What one wire of a table says about a link.
struct Lead {
    pins: [String; 2],
    color: Color,
    mm2: Option<f64>,
    number: usize,
    twisted: Option<usize>,
}

impl Product {
    /// Takes cables from a table or a file into the product, in the place of what was at their plugs. Nothing is changed if a
    /// plug is not there. Gives the places of the links, and what could not be taken as it was.
    pub fn take(&mut self, boards: &[Option<Arc<Member>>], made: &[Harness]) -> Result<(Vec<usize>, Vec<String>), String> {
        let whole = Whole::new(self, boards.to_vec());
        let mut doubts: Vec<String> = made.iter().flat_map(|h| h.doubts.clone()).collect();
        // Each plug of the table is one of a board.
        let mut ends: BTreeMap<End, End> = BTreeMap::new();
        for p in made.iter().flat_map(|h| &h.plugs) {
            ends.insert(p.end.clone(), find(&whole, &p.end)?);
        }
        for (e, own) in &ends {
            let Some(part) = whole.plug(own).ok().and_then(|p| whole.part(p)) else { continue };
            let feet = made.iter().flat_map(|h| h.runs.iter().flat_map(|r| &r.feet));
            for f in feet {
                if let Foot::Pin(end, pin) = f
                    && end == e
                    && part.pin(pin).is_none()
                {
                    return Err(format!("{own} has no pin {pin}"));
                }
            }
        }
        let mut next = self.clone();
        // A plug sits in one place only, so what was there goes.
        let mut before: Vec<Link> = Vec::new();
        next.links.retain(|l| {
            let is_kept = !l.ends.iter().any(|e| ends.values().any(|o| o == e));
            if !is_kept {
                before.push(l.clone());
            }
            is_kept
        });
        next.settle();
        let mut out = Vec::new();
        for h in made {
            let first = next.links.len();
            for (pair, leads) in leads(h) {
                let own = pair.clone().map(|e| ends[&e].clone());
                let long = h.tree.length(&crate::Node::Plug(pair[0].clone()), &crate::Node::Plug(pair[1].clone()));
                let long = long.filter(|l| *l >= crate::SHORTEST).unwrap_or_else(|| {
                    doubts.push(format!("Nobody has said how long {} – {} is. It gets {} mm.", own[0], own[1], crate::USUAL_LENGTH));
                    crate::USUAL_LENGTH
                });
                let numbers: BTreeSet<usize> = leads.iter().map(|l| l.number).collect();
                let jacket = h.jackets.iter().find(|j| j.shield.is_some() && j.runs.iter().all(|r| numbers.contains(r)));
                let at = |k: usize| jacket.is_some_and(|j| j.shield.iter().flatten().any(|f| matches!(f, Foot::Pin(e, _) if *e == pair[k])));
                let shield = match (jacket.is_some(), at(0), at(1)) {
                    (false, ..) => Shield::None,
                    (_, true, true) => Shield::Both,
                    (_, false, true) => Shield::Second,
                    (_, true, false) => Shield::First,
                    _ => {
                        doubts.push(format!("The shield between {} and {} goes to nothing in the table. Here it goes to the ground of {}.", own[0], own[1], own[0]));
                        Shield::First
                    }
                };
                // One link has wires of one size: the thickest, as it is right for all.
                let sizes: BTreeSet<u64> = leads.iter().filter_map(|l| l.mm2).map(|w| (w * 1e6) as u64).collect();
                let wire_mm2 = leads.iter().filter_map(|l| l.mm2).reduce(f64::max);
                if let (true, Some(w)) = (sizes.len() > 1, wire_mm2) {
                    doubts.push(format!("The wires between {} and {} have several sizes. All of them get {w} mm².", own[0], own[1]));
                }
                let mut link = Link::new(own[0].clone(), own[1].clone(), By::Cable(Cable { length_mm: long, wire_mm2, shield }));
                link.pins = Some(leads.iter().map(|l| l.pins.clone()).collect());
                link.colors = leads.iter().filter(|l| l.color != Color::ANY).map(|l| (l.pins[0].clone(), l.color)).collect();
                let pin = |n: usize| leads.iter().find(|l| l.number == n).map(|l| l.pins[0].clone());
                link.twists = Some(leads.iter().filter(|l| l.twisted > Some(l.number)).filter_map(|l| Some([l.pins[0].clone(), pin(l.twisted?)?])).collect());
                if let Some(old) = before.iter().find(|o| o.ends == link.ends) {
                    link.keep(old);
                }
                out.push(next.links.len());
                next.links.push(link);
            }
            let own: Vec<usize> = (first..next.links.len()).collect();
            for p in h.plugs.iter() {
                let m = next.plugs.entry(ends[&p.end].clone()).or_default();
                let take = |to: &mut String, from: &str| if !from.is_empty() { from.clone_into(to) };
                take(&mut m.seal, &p.seal);
                take(&mut m.blank, &p.blank);
                if let Some([housing, contact]) = &p.order {
                    take(&mut m.housing, housing);
                    take(&mut m.contact, contact);
                }
            }
            next.plugs.retain(|_, m| !m.is_empty());
            if own.len() < 2 {
                continue;
            }
            let name = next.tie(&own)?;
            let Some(b) = next.bundles.iter().position(|b| b.name == name) else { continue };
            let mut ways = h.tree.ways.clone();
            for n in ways.iter_mut().flat_map(|w| &mut w.ends) {
                if let crate::Node::Plug(e) = n {
                    *e = ends[e].clone();
                }
            }
            if let Err(why) = next.set_ways(b, ways) {
                doubts.push(format!("{}: its branches are not where the table has them, as {why}.", h.name));
            }
            if !h.name.contains('.') && !h.name.trim().is_empty() && next.bundles.iter().all(|o| !o.name.eq_ignore_ascii_case(&h.name)) {
                h.name.clone_into(&mut next.bundles[b].name);
            }
        }
        *self = next;
        Ok((out, doubts))
    }
}

/// The plug of a board that a table means. `J3` alone will do if only one board has it.
fn find(whole: &Whole, end: &End) -> Result<End, String> {
    if !end.board.is_empty() {
        let own = whole.product.boards.iter().find(|b| b.name.eq_ignore_ascii_case(&end.board)).map_or(end.clone(), |b| End::new(b.name.clone(), end.plug.clone()));
        return whole.plug(&own).map(|_| own);
    }
    let all: Vec<End> = whole.product.boards.iter().map(|b| End::new(b.name.clone(), end.plug.clone())).filter(|e| whole.plug(e).is_ok()).collect();
    match &all[..] {
        [one] => Ok(one.clone()),
        [] => Err(format!("no board has a plug {end}. In the table a plug stands with its board, such as {}", whole.product.boards.first().map_or("Main.J3".to_owned(), |b| format!("{}.J3", b.name)))),
        _ => Err(format!("several boards have a plug {end}: write {}", all.iter().map(End::to_string).collect::<Vec<_>>().join(" or "))),
    }
}

/// What goes from plug to plug, also over places where wires are joined: there all go to the first of its contacts.
fn leads(h: &Harness) -> Vec<([End; 2], Vec<Lead>)> {
    let mut out: Vec<([End; 2], Vec<Lead>)> = Vec::new();
    let place = |e: &End| h.plugs.iter().position(|p| p.end == *e).unwrap_or(usize::MAX);
    let mut add = |a: (&End, &str), b: (&End, &str), lead: Lead| {
        if a.0 == b.0 {
            return;
        }
        let pair = [a.0.clone(), b.0.clone()];
        if let Some(l) = out.iter_mut().find(|l| l.0 == pair) {
            l.1.push(lead);
        } else if let Some(l) = out.iter_mut().find(|l| l.0[0] == pair[1] && l.0[1] == pair[0]) {
            let [x, y] = lead.pins;
            l.1.push(Lead { pins: [y, x], ..lead });
        } else {
            out.push((pair, vec![lead]));
        }
    };
    for r in &h.runs {
        if let [Foot::Pin(a, p), Foot::Pin(b, q)] = &r.feet {
            add((a, p), (b, q), Lead { pins: [p.clone(), q.clone()], color: r.color, mm2: r.wire_mm2, number: r.number, twisted: r.twisted });
        }
    }
    // Splices that wires join with each other are one.
    let mut group: Vec<usize> = (0..h.splices.len()).collect();
    for r in &h.runs {
        if let [Foot::Splice(a), Foot::Splice(b)] = r.feet {
            let (a, b) = (group[a], group[b]);
            group.iter_mut().filter(|g| **g == b).for_each(|g| *g = a);
        }
    }
    for s in 0..h.splices.len() {
        let mut feet: Vec<(&End, &String, &crate::cables::Run)> = Vec::new();
        for r in &h.runs {
            if let [Foot::Pin(e, p), Foot::Splice(i)] | [Foot::Splice(i), Foot::Pin(e, p)] = &r.feet
                && group[*i] == s
            {
                feet.push((e, p, r));
            }
        }
        feet.sort_by_key(|f| place(f.0));
        let Some(first) = feet.first().copied() else { continue };
        for f in &feet[1..] {
            add((first.0, first.1), (f.0, f.1), Lead { pins: [first.1.clone(), f.1.clone()], color: f.2.color, mm2: f.2.wire_mm2, number: f.2.number, twisted: f.2.twisted });
        }
    }
    out
}

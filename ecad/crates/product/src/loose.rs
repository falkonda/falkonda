//! A cable that was read from somewhere, without boards: only plugs, wires and how long they are. From that comes a
//! [`Harness`] as one of a product, so that it can be drawn, laid, ordered and tested just the same.

use crate::bundle::{Bundle, Node, SHORTEST, Way};
use crate::cables::{Foot, Harness, Jacket, Plug, Run, Splice, trunks};
use crate::color::Color;
use crate::face::in_order;
use crate::file::End;
use std::collections::BTreeMap;

/// A plug as somebody described it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct LoosePlug {
    pub kind: String,
    /// All its pins in their order, with what each is called. Pins with a wire come in by themselves.
    pub pins: Vec<(String, String)>,
    pub housing: String,
    pub contact: String,
    pub seal: String,
    pub blank: String,
}

/// Where a wire ends. A splice goes by its name.
#[derive(Clone, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Tip {
    Pin(End, String),
    Splice(String),
}

#[derive(Clone, PartialEq, Debug)]
pub struct LooseWire {
    pub tips: [Tip; 2],
    pub nets: [String; 2],
    pub color: Color,
    pub wire_mm2: Option<f64>,
    pub length_mm: f64,
    pub cut_mm: Option<f64>,
    /// Any number that only it has, and that of the one it is twisted with.
    pub number: Option<usize>,
    pub twisted: Option<usize>,
    /// The cable with a skin that it is in.
    pub inside: Option<String>,
}

/// The braid of a cable with a skin.
#[derive(Clone, PartialEq, Debug)]
pub struct LooseShield {
    pub inside: String,
    pub tips: Vec<Tip>,
    pub length_mm: f64,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Loose {
    pub name: String,
    pub plugs: BTreeMap<End, LoosePlug>,
    pub wires: Vec<LooseWire>,
    pub shields: Vec<LooseShield>,
    pub doubts: Vec<String>,
}

/// Which splices sit beside each other, by the one that gives the place its name.
type Beside = BTreeMap<String, String>;

impl Tip {
    fn node(&self, beside: &Beside) -> Node {
        match self {
            Tip::Pin(end, _) => Node::Plug(end.clone()),
            Tip::Splice(name) => Node::Knot(beside.get(name).unwrap_or(name).clone()),
        }
    }
}

/// From a plug to where its wires part, if nobody said it.
fn tail(shortest: f64) -> f64 {
    (shortest / 4.0).clamp(SHORTEST.min(shortest / 2.0), 50.0).round().max(1.0).min(shortest / 2.0)
}

impl Loose {
    /// A supply and its ground part at the same place, though each has a splice of its own: two splices that have wires as
    /// long as each other to at least two same places are beside each other.
    fn beside(&self) -> Beside {
        let mut out: Beside = self.wires.iter().flat_map(|w| &w.tips).filter_map(|t| if let Tip::Splice(n) = t { Some((n.clone(), n.clone())) } else { None }).collect();
        loop {
            let mut near: BTreeMap<String, BTreeMap<Node, f64>> = BTreeMap::new();
            for w in &self.wires {
                let nodes = [0, 1].map(|k| w.tips[k].node(&out));
                for k in 0..2 {
                    if let (Node::Knot(n), true) = (&nodes[k], nodes[0] != nodes[1]) {
                        near.entry(n.clone()).or_default().insert(nodes[1 - k].clone(), w.length_mm);
                    }
                }
            }
            let is_like = |a: &BTreeMap<Node, f64>, b: &BTreeMap<Node, f64>| {
                let same = a.iter().filter_map(|(n, x)| Some((x - b.get(n)?).abs() < 0.5));
                let (fit, other): (Vec<bool>, Vec<bool>) = same.partition(|s| *s);
                fit.len() > 1 && other.is_empty()
            };
            let all: Vec<(&String, &BTreeMap<Node, f64>)> = near.iter().collect();
            let pair = (0..all.len()).flat_map(|i| (0..i).map(move |j| (j, i))).find(|(j, i)| is_like(all[*j].1, all[*i].1));
            let Some((j, i)) = pair else { return out };
            let (kept, gone) = (all[j].0.clone(), all[i].0.clone());
            out.values_mut().filter(|n| **n == gone).for_each(|n| n.clone_from(&kept));
        }
    }

    /// What hangs together is one harness. Those after the first get a number behind their name.
    pub fn harnesses(&self) -> Vec<Harness> {
        let beside = &self.beside();
        // The pieces by where they go. Of several beside each other the longest counts, as the others lie along it.
        let mut pieces: BTreeMap<[Node; 2], f64> = BTreeMap::new();
        for w in &self.wires {
            let mut ends = [w.tips[0].node(beside), w.tips[1].node(beside)];
            ends.sort();
            if ends[0] != ends[1] {
                let long = pieces.entry(ends).or_insert(0.0);
                *long = long.max(w.length_mm);
            }
        }
        let mut group: BTreeMap<Node, usize> = BTreeMap::new();
        for n in self.wires.iter().flat_map(|w| &w.tips).map(|t| t.node(beside)) {
            let next = group.len();
            group.entry(n).or_insert(next);
        }
        // In the order of the wires, and not that of the names, so that what was said first also comes first.
        let mut ways: Vec<Way> = Vec::new();
        for w in &self.wires {
            let mut ends = [w.tips[0].node(beside), w.tips[1].node(beside)];
            ends.sort();
            let Some(length) = pieces.remove(&ends) else { continue };
            let [a, b] = [&ends[0], &ends[1]].map(|n| group[n]);
            // One that would close a ring lies along the others.
            if a != b {
                group.values_mut().filter(|g| **g == b).for_each(|g| *g = a);
                ways.push(Way::new(w.tips[0].node(beside), w.tips[1].node(beside), length));
            }
        }
        let mut order: Vec<usize> = Vec::new();
        for n in self.wires.iter().map(|w| group[&w.tips[0].node(beside)]) {
            if !order.contains(&n) {
                order.push(n);
            }
        }
        let many = order.len() > 1;
        let one = |(i, g): (usize, &usize)| {
            let name = if many { format!("{} {}", self.name, i + 1) } else { self.name.clone() };
            let own: Vec<&LooseWire> = self.wires.iter().filter(|w| group[&w.tips[0].node(beside)] == *g).collect();
            let ways = ways.iter().filter(|w| group[&w.ends[0]] == *g).cloned().collect();
            self.harness(name, &own, ways, beside)
        };
        order.iter().enumerate().map(one).collect()
    }

    fn harness(&self, name: String, wires: &[&LooseWire], ways: Vec<Way>, beside: &Beside) -> Harness {
        let mut doubts = self.doubts.clone();
        let mut tree = Bundle { name: name.clone(), ways, is_bare: true, ..Bundle::default() };
        part(&mut tree);
        let mut splices: Vec<Splice> = Vec::new();
        for t in wires.iter().flat_map(|w| &w.tips) {
            if let Tip::Splice(n) = t
                && !splices.iter().any(|s| s.name == *n)
            {
                splices.push(Splice { name: n.clone(), at: t.node(beside) });
            }
        }
        let foot = |t: &Tip| match t {
            Tip::Pin(end, pin) => Foot::Pin(end.clone(), pin.clone()),
            Tip::Splice(n) => Foot::Splice(splices.iter().position(|s| s.name == *n).unwrap_or(0)),
        };
        // Their own numbers, if each has one and no two the same.
        let mut numbers: Vec<usize> = wires.iter().filter_map(|w| w.number).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let has_own = numbers.len() == wires.len();
        let number = |i: usize| wires[i].number.filter(|_| has_own).unwrap_or(i + 1);
        let mut runs: Vec<Run> = Vec::new();
        for (i, w) in wires.iter().enumerate() {
            let ways = tree.path(&w.tips[0].node(beside), &w.tips[1].node(beside)).unwrap_or_default();
            let along: f64 = ways.iter().map(|w| tree.ways[*w].length_mm).sum();
            if (along - w.length_mm).abs() > 0.5 && w.length_mm > 0.0 {
                let words = format!("The wire from {} to {} is {} mm long, and its way in the drawing {along} mm.", said(&w.tips[0]), said(&w.tips[1]), w.length_mm);
                if !doubts.contains(&words) {
                    doubts.push(words);
                }
            }
            let twisted = w.twisted.and_then(|t| wires.iter().position(|o| o.number == Some(t))).map(number);
            runs.push(Run {
                number: number(i),
                links: Vec::new(),
                feet: [foot(&w.tips[0]), foot(&w.tips[1])],
                nets: w.nets.clone(),
                color: w.color,
                wire_mm2: w.wire_mm2,
                length_mm: w.length_mm,
                cut_mm: w.cut_mm.unwrap_or(w.length_mm),
                ways,
                twisted,
                amps: 0.0,
                why: String::new(),
            });
        }
        let mut names: Vec<&String> = Vec::new();
        for n in wires.iter().filter_map(|w| w.inside.as_ref()) {
            if !names.contains(&n) {
                names.push(n);
            }
        }
        let jacket = |n: &String| {
            let own: Vec<usize> = (0..wires.len()).filter(|i| wires[*i].inside.as_ref() == Some(n)).collect();
            let mut shield: Option<Vec<Foot>> = None;
            for s in self.shields.iter().filter(|s| s.inside == *n) {
                // A splice that no wire has is none.
                let is_there = |t: &&Tip| matches!(t, Tip::Pin(..)) || matches!(t, Tip::Splice(n) if splices.iter().any(|s| s.name == *n));
                shield.get_or_insert_default().extend(s.tips.iter().filter(is_there).map(foot));
            }
            Jacket {
                name: n.clone(),
                length_mm: own.iter().map(|i| wires[*i].length_mm).fold(0.0, f64::max),
                runs: own.into_iter().map(number).collect(),
                shield,
            }
        };
        let jackets: Vec<Jacket> = names.into_iter().map(jacket).collect();
        let mut plugs: Vec<Plug> = Vec::new();
        let braids = jackets.iter().flat_map(|j| j.shield.iter().flatten());
        let feet: Vec<(&End, &String)> = runs.iter().flat_map(|r| &r.feet).chain(braids).filter_map(|f| if let Foot::Pin(e, p) = f { Some((e, p)) } else { None }).collect();
        for (end, _) in &feet {
            if plugs.iter().any(|p| p.end == **end) {
                continue;
            }
            let known = self.plugs.get(*end).cloned().unwrap_or_default();
            let mut pins: Vec<String> = known.pins.iter().map(|p| p.0.clone()).collect();
            let mut used: Vec<&String> = feet.iter().filter(|f| f.0 == *end).map(|f| f.1).collect();
            used.sort_by(|a, b| ecad_schematic::natural_order(a, b));
            used.dedup();
            if known.pins.is_empty() {
                // Only numbers: those between them are there as well.
                let most = used.iter().filter_map(|p| p.parse::<usize>().ok()).max().filter(|m| *m <= 200).unwrap_or(0);
                if used.iter().all(|p| p.parse::<usize>().is_ok()) {
                    pins = (1..=most).map(|p| p.to_string()).collect();
                }
            }
            pins.extend(used.iter().filter(|u| !known.pins.iter().any(|k| k.0 == ***u)).map(|u| (*u).clone()).collect::<Vec<_>>());
            let mut once: Vec<String> = Vec::new();
            pins.retain(|p| {
                let is_new = !once.contains(p);
                once.push(p.clone());
                is_new
            });
            let is_known = !known.housing.is_empty() || !known.contact.is_empty();
            plugs.push(Plug {
                end: (*end).clone(),
                face: in_order(&known.kind, pins),
                kind: known.kind,
                order: is_known.then_some([known.housing, known.contact]),
                contacts: used.len(),
                seal: known.seal,
                blank: known.blank,
            });
        }
        let trunks = trunks(&tree, &runs, &jackets);
        Harness { name, links: Vec::new(), tree, runs, splices, plugs, trunks, jackets, doubts }
    }
}

fn said(t: &Tip) -> String {
    match t {
        Tip::Pin(end, pin) => format!("{end} pin {pin}"),
        Tip::Splice(n) => n.clone(),
    }
}

/// Where several ways end at one plug, they part a little before it. All lengths stay.
fn part(tree: &mut Bundle) {
    let plugs: Vec<Node> = tree.nodes().into_iter().filter(|n| n.plug().is_some()).cloned().collect();
    let mut count = 0;
    for plug in plugs {
        let at = tree.at(&plug);
        if at.len() < 2 {
            continue;
        }
        let knot = loop {
            let knot = Node::Knot(crate::bundle::letters(count));
            count += 1;
            if !tree.has(&knot) {
                break knot;
            }
        };
        let short = tail(at.iter().map(|w| tree.ways[*w].length_mm).fold(f64::MAX, f64::min));
        for w in at {
            let way = &mut tree.ways[w];
            let k = usize::from(way.ends[1] == plug);
            way.ends[k] = knot.clone();
            way.length_mm = ((way.length_mm - short) * 10.0).round() / 10.0;
        }
        tree.ways.push(Way::new(plug, knot, short));
    }
}

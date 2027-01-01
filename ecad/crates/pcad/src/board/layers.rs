//! Which of our layers one of theirs is. Theirs have numbers, of which 1 to 11 always mean the same.

use ecad_say::word;
use crate::tree::Node;
use ecad_import::board::*;
use ecad_import::{Level, Report};
use std::collections::{BTreeSet, HashMap, HashSet};

/// What a layer is there for, which kinds of pads speak of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Signal,
    /// One that is all copper but for what is drawn on it.
    Plane,
    Other,
}

impl Kind {
    pub fn of(word: &str) -> Kind {
        match word.to_ascii_lowercase().as_str() {
            "signal" => Kind::Signal,
            "plane" => Kind::Plane,
            _ => Kind::Other,
        }
    }
}

/// A copper layer.
#[derive(Clone, Debug)]
pub struct Copper {
    pub layer: Layer,
    pub number: i64,
    pub kind: Kind,
    /// The net of a plane.
    pub net: String,
}

#[derive(Clone, Debug, Default)]
pub struct Layers {
    map: HashMap<i64, Layer>,
    /// From front to back.
    pub copper: Vec<Copper>,
    pub defs: Vec<LayerDef>,
}

const FIXED: [(i64, Layer); 9] = [
    (3, Layer::EDGE),
    (4, Layer::F_MASK),
    (5, Layer::B_MASK),
    (6, Layer::F_SILK),
    (7, Layer::B_SILK),
    (8, Layer::F_PASTE),
    (9, Layer::B_PASTE),
    (10, Layer::F_FAB),
    (11, Layer::B_FAB),
];

pub fn number(n: &Node) -> i64 {
    n.get("layernumref").or(n.get("layernum")).map_or(0, |l| l.int(0))
}

/// The layers that something is drawn on.
fn used(n: &Node, out: &mut HashSet<i64>) {
    if n.name == "layercontents" && n.nodes.len() > 1 {
        out.insert(number(n));
    }
    n.nodes.iter().for_each(|n| used(n, out));
}

impl Layers {
    pub fn read(root: &Node, report: &mut Report) -> Layers {
        let mut out = Layers { map: FIXED.into_iter().collect(), ..Layers::default() };
        let defs: Vec<&Node> = root.all("pcbdesign").flat_map(|d| d.all("layerdef")).collect();
        let kind = |l: &Node| Kind::of(l.word("layertype"));
        // They stand in the order in which they lie, but for the one at the bottom in some files.
        let mut copper: Vec<&Node> = defs.iter().copied().filter(|l| kind(l) != Kind::Other).collect();
        copper.sort_by_key(|l| match number(l) {
            1 => 0,
            2 => 2,
            _ => 1,
        });
        let count = copper.len();
        for (i, l) in copper.iter().enumerate() {
            let layer = match i {
                0 => Layer::F_CU,
                _ if i + 1 == count => Layer::B_CU,
                _ => match Layer::inner(i as u32) {
                    Some(l) => l,
                    None => continue,
                },
            };
            let net = l.word("netnameref").to_owned();
            out.copper.push(Copper { layer, number: number(l), kind: kind(l), net });
        }
        if count < 2 {
            // A library, or a board with one layer: ours always have two.
            let own = |layer, number| Copper { layer, number, kind: Kind::Signal, net: String::new() };
            out.copper = vec![own(Layer::F_CU, 1), own(Layer::B_CU, 2)];
        }
        let mut names = BTreeSet::new();
        for c in &out.copper {
            out.map.insert(c.number, c.layer);
            let name = defs.iter().find(|l| number(l) == c.number).map_or("", |l| l.text(0)).trim().to_owned();
            out.defs.push(LayerDef {
                layer: c.layer,
                name: Some(name).filter(|n| !n.is_empty() && *n != c.layer.name() && names.insert(n.clone())),
                kind: if c.kind == Kind::Plane { LayerKind::Power } else { LayerKind::Signal },
            });
        }
        let mut all = HashSet::new();
        used(root, &mut all);
        let mut free = (1..=45).filter_map(|i| Layer::from_name(&format!("User.{i}")));
        for l in defs {
            let id = number(l);
            if out.map.contains_key(&id) || !all.contains(&id) {
                continue;
            }
            let name = l.text(0).trim().to_owned();
            let Some(layer) = free.next() else {
                let text = word!("KiCad has 45 layers for other drawings, so these are with the comments");
                report.item(Level::Changed, text, name);
                out.map.insert(id, Layer::CMTS);
                continue;
            };
            let name = if names.insert(name.clone()) { name } else { format!("{name} {id}") };
            out.defs.push(LayerDef { layer, name: Some(name), kind: LayerKind::User });
            out.map.insert(id, layer);
        }
        out
    }

    pub fn of(&self, number: i64) -> Layer {
        self.map.get(&number).copied().unwrap_or(Layer::CMTS)
    }

    pub fn all_copper(&self) -> LayerSet {
        self.copper.iter().map(|c| c.layer).collect()
    }

    pub fn has_planes(&self) -> bool {
        self.copper.iter().any(|c| c.kind == Kind::Plane)
    }

    pub fn is_plane(&self, layer: Layer) -> bool {
        self.copper.iter().any(|c| c.layer == layer && c.kind == Kind::Plane)
    }
}

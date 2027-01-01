//! Which layer of ours is which of theirs.

use ecad_say::word;
use crate::path::nm;
use crate::tree::Node;
use ecad_geom::Nm;
use ecad_import::board::{Layer, LayerDef, LayerKind, LayerSet, StackKind, StackLayer};
use ecad_import::{Level, Report};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Debug, Default)]
pub struct Layers {
    map: HashMap<String, Layer>,
    /// The other side of each, for parts on the back.
    pairs: HashMap<String, String>,
    pub copper: Vec<Layer>,
    /// Ours with the names of layers that are all copper but for what is drawn on them.
    pub planes: Vec<(Layer, String)>,
    pub defs: Vec<LayerDef>,
    pub stackup: Vec<StackLayer>,
    pub thickness: Nm,
    /// Solder mask and paste on the front and on the back.
    pub mask: [Option<String>; 2],
    pub paste: [Option<String>; 2],
}

/// What a layer without copper is for.
fn purpose(l: &Node) -> Option<[Layer; 2]> {
    let word = l.get("LASUBTYP").map_or("", |s| s.text(0));
    let name = l.text(1).to_lowercase();
    let is = |words: &[&str]| words.iter().any(|w| name.contains(w));
    Some(match word {
        "LAYERSUBTYPE_SILKSCREEN" => [Layer::F_SILK, Layer::B_SILK],
        "LAYERSUBTYPE_PLACEMENT" => [Layer::F_COURTYARD, Layer::B_COURTYARD],
        "LAYERSUBTYPE_ASSEMBLY" => [Layer::F_FAB, Layer::B_FAB],
        "LAYERSUBTYPE_SOLDERRESIST" => [Layer::F_MASK, Layer::B_MASK],
        "LAYERSUBTYPE_PASTE" => [Layer::F_PASTE, Layer::B_PASTE],
        _ if is(&["silk"]) => [Layer::F_SILK, Layer::B_SILK],
        _ if is(&["placement"]) => [Layer::F_COURTYARD, Layer::B_COURTYARD],
        _ if is(&["assembly"]) => [Layer::F_FAB, Layer::B_FAB],
        _ if is(&["solder resist", "soldermask", "solder mask", "resist"]) => [Layer::F_MASK, Layer::B_MASK],
        _ if is(&["paste"]) => [Layer::F_PASTE, Layer::B_PASTE],
        _ if is(&["glue", "adhesive"]) => [Layer::F_ADHES, Layer::B_ADHES],
        _ => return None,
    })
}

/// All names of layers that something is drawn on.
fn used(n: &Node, all: &mut HashSet<String>) {
    all.extend(n.atoms.iter().filter(|a| a.text.starts_with("LAY")).map(|a| a.text.clone()));
    n.nodes.iter().filter(|n| !matches!(n.name.as_str(), "ERRORMARK" | "PADREASSIGN")).for_each(|n| used(n, all));
}

impl Layers {
    pub fn read(root: &Node, report: &mut Report) -> Layers {
        let mut out = Layers::default();
        let Some(defs) = root.at(&["ASSIGNMENTS", "LAYERDEFS"]) else { return out };
        for p in defs.all("SWAPPAIR") {
            out.pairs.insert(p.text(0).to_owned(), p.text(1).to_owned());
        }
        let level = |l: &Node| ["ELEC", "POWER"].iter().find_map(|k| l.get(k)).map(|n| n.int(0));
        let mut copper: Vec<(i64, &Node)> = defs.all("LAYER").filter_map(|l| Some((level(l)?, l))).collect();
        copper.sort_by_key(|c| c.0);
        let count = copper.len();
        if count == 0 {
            // A library of footprints need not have any.
            out.copper = vec![Layer::F_CU, Layer::B_CU];
        }
        let mut names = BTreeSet::new();
        for (i, (_, l)) in copper.iter().enumerate() {
            let layer = match i {
                0 => Layer::F_CU,
                _ if i + 1 == count => Layer::B_CU,
                _ => match Layer::inner(i as u32) {
                    Some(l) => l,
                    None => continue,
                },
            };
            let is_plane = l.has("POWER");
            if is_plane {
                out.planes.push((layer, l.text(1).to_owned()));
            }
            out.map.insert(l.text(0).to_owned(), layer);
            out.copper.push(layer);
            let name = l.text(1).trim().to_owned();
            out.defs.push(LayerDef {
                layer,
                name: Some(name).filter(|n| !n.is_empty() && *n != layer.name() && names.insert(n.clone())),
                kind: if is_plane { LayerKind::Power } else { LayerKind::Signal },
            });
        }
        let (first, last) = (copper.first().map_or(1, |c| c.0), copper.last().map_or(2, |c| c.0));
        let is_back = |n: i64| count > 1 && 2 * n > first + last;
        let mut all = HashSet::new();
        root.nodes.iter().filter(|n| matches!(n.name.as_str(), "LIBRARY" | "LAYOUT")).for_each(|n| used(n, &mut all));
        let by_id: HashMap<&str, &Node> = defs.all("LAYER").map(|l| (l.text(0), l)).collect();
        let mut taken = HashSet::new();
        let mut free = (1..=45).filter_map(|i| Layer::from_name(&format!("User.{i}")));
        for l in defs.all("LAYER") {
            let id = l.text(0).to_owned();
            if out.map.contains_key(&id) {
                continue;
            }
            let ours = l.get("NONELEC").and_then(|n| {
                let side = usize::from(is_back(n.int(0)));
                // The one on the back may not say what it is for, but its partner does.
                let partner = || purpose(by_id.get(out.pairs.get(&id)?.as_str())?);
                let layer = purpose(l).or_else(partner)?[side];
                for (known, wanted) in [(&mut out.mask, Layer::F_MASK), (&mut out.paste, Layer::F_PASTE)] {
                    let other = if wanted == Layer::F_MASK { Layer::B_MASK } else { Layer::B_PASTE };
                    if layer == [wanted, other][side] && known[side].is_none() {
                        known[side] = Some(id.clone());
                    }
                }
                Some(layer)
            });
            // Two for the same purpose stay apart, but for the drawings of an assembly.
            if let Some(layer) = ours.filter(|l| taken.insert(*l)) {
                out.map.insert(id, layer);
                continue;
            }
            if !(l.has("DOC") || l.has("NONELEC")) || !all.contains(&id) {
                continue;
            }
            // Those of the two sides have to follow each other to be known as such.
            let twin = out.pairs.get(&id).filter(|t| **t != id && !out.map.contains_key(*t));
            let twin = twin.and_then(|t| by_id.get(t.as_str())).filter(|t| t.has("NONELEC") && l.has("NONELEC"));
            let on_back = |l: &Node| l.get("NONELEC").is_some_and(|n| is_back(n.int(0)));
            let mut both = vec![l];
            both.extend(twin.filter(|t| on_back(t) != on_back(l)));
            both.sort_by_key(|l| on_back(l));
            let is_pair = both.len() == 2;
            for l in both {
                let (id, name) = (l.text(0).to_owned(), l.text(1).trim().to_owned());
                let Some(layer) = free.next() else {
                    let text = word!("KiCad has 45 layers for other drawings, so these are with the comments");
                    report.item(Level::Changed, text, name);
                    out.map.insert(id, Layer::CMTS);
                    continue;
                };
                let name = if names.insert(name.clone()) { name } else { format!("{name} {id}") };
                let kind = match (is_pair, on_back(l)) {
                    (false, _) => LayerKind::User,
                    (true, false) => LayerKind::Front,
                    (true, true) => LayerKind::Back,
                };
                out.defs.push(LayerDef { layer, name: Some(name), kind });
                out.map.insert(id, layer);
            }
        }
        out.stack(defs, &by_id);
        out
    }

    /// Ours for one of theirs. Those that mean several at once are the comments.
    pub fn of(&self, id: &str) -> Layer {
        self.map.get(id).copied().unwrap_or(Layer::CMTS)
    }

    pub fn is_all_copper(id: &str) -> bool {
        matches!(id, "LAY0" | "LAY1")
    }

    /// All copper that a name stands for.
    pub fn copper(&self, id: &str) -> LayerSet {
        if Layers::is_all_copper(id) {
            return self.copper.iter().copied().collect();
        }
        let layer = self.of(id);
        if layer.is_copper() { LayerSet::of(&[layer]) } else { LayerSet::EMPTY }
    }

    /// The copper layers with the names of theirs.
    pub fn copper_ids(&self) -> Vec<(Layer, &str)> {
        let id = |l: &Layer| self.map.iter().find(|m| m.1 == l).map_or("", |m| m.0.as_str());
        self.copper.iter().map(|l| (*l, id(l))).collect()
    }

    fn stack(&mut self, defs: &Node, by_id: &HashMap<&str, &Node>) {
        let materials: HashMap<&str, &Node> = defs.all("MATERIAL").map(|m| (m.text(0), m)).collect();
        let order = defs.get("LAYERSTACK").map(|s| &s.atoms[..]).unwrap_or_default();
        let mut stack = Vec::new();
        for l in order.iter().filter_map(|a| by_id.get(a.text.as_str())) {
            let is_between = l.has("CONSTRUCTION");
            let own = if is_between { l.get("CONSTRUCTION") } else { l.get("ELEC").or(l.get("POWER")) };
            let Some(own) = own else { continue };
            let made = own.get("MAKE");
            let material = made.and_then(|m| materials.get(m.text(0)));
            let name = material.map_or("", |m| m.text(1)).to_owned();
            let copper = self.map.get(l.text(0)).copied();
            let kind = match copper.filter(|_| !is_between) {
                Some(l) => StackKind::Copper(l),
                None if name.to_lowercase().contains("preg") || l.text(1).to_lowercase().contains("preg") => StackKind::Prepreg,
                None => StackKind::Core,
            };
            let value = |k: &str| material.and_then(|m| m.at(&[k, "E"])).map(|e| e.int(0) as f64 * 10f64.powi(e.int(1) as i32));
            stack.push(StackLayer {
                kind,
                thickness: made.map_or(0, |m| nm(m.int(1))).max(0),
                material: if is_between { name } else { String::new() },
                epsilon: value("RELPERMIT").filter(|e| is_between && *e >= 1.0),
                loss: value("LOSSTANGENT").filter(|e| is_between && *e > 0.0),
                color: String::new(),
            });
        }
        // What lies outside of the copper is a coating.
        let is_copper = |s: &StackLayer| matches!(s.kind, StackKind::Copper(_));
        let Some(first) = stack.iter().position(is_copper) else { return };
        let last = stack.iter().rposition(is_copper).unwrap_or(first);
        let coat = |s: &StackLayer, l: Layer| StackLayer { kind: StackKind::Outer(l), ..s.clone() };
        let above = first.checked_sub(1).map(|i| coat(&stack[i], Layer::F_MASK));
        let below = stack.get(last + 1).map(|s| coat(s, Layer::B_MASK));
        stack = stack[first..=last].to_vec();
        let layers: Vec<Layer> = stack.iter().filter_map(|s| if let StackKind::Copper(l) = s.kind { Some(l) } else { None }).collect();
        // Without all distances and in another order it says nothing.
        let is_whole = stack.windows(2).all(|w| !(is_copper(&w[0]) && is_copper(&w[1])));
        if layers != self.copper || !is_whole || stack.iter().any(|s| s.thickness == 0) {
            return;
        }
        stack.splice(0..0, above);
        stack.extend(below);
        self.thickness = stack.iter().map(|s| s.thickness).sum();
        self.stackup = stack;
    }
}

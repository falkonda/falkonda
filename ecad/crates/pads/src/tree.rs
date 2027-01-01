//! The part of a board that is a tree of words: layers, rules, attributes and films.

use ecad_say::{Said, say, word};
use crate::design::*;
use crate::text::lines::number;
use crate::text::{BASIC, unit};
use std::collections::BTreeMap;

#[derive(Default, Debug)]
pub struct Node {
    pub key: String,
    pub value: String,
    pub children: Vec<Node>,
}

impl Node {
    fn get(&self, key: &str) -> Option<&str> {
        self.children.iter().find(|c| c.key == key).map(|c| c.value.as_str())
    }

    fn number(&self, key: &str) -> Option<f64> {
        self.get(key)?.split_whitespace().next().and_then(number)
    }

    fn all<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |c| c.key == key)
    }
}

/// Puts what the tree says into the design.
pub struct Tree<'a> {
    pub design: &'a mut Design,
    /// The length of one unit where a section does not say its own.
    pub unit: f64,
}

impl Tree<'_> {
    pub fn read(&mut self, nodes: &[Node]) {
        for node in nodes {
            match node.key.as_str() {
                "LAYER" => self.layers(node),
                "RULES_SECTION" => self.rules(node),
                "ATTRIBUTE" if node.value == "VALUES" => self.attributes(node),
                "CAM_SECTION" => {
                    let films = node.all("CAM_DOC_LIST").chain([node]);
                    for film in films.flat_map(|n| n.all("CAM_DOC_NAME")) {
                        let film = self.film(film);
                        self.design.films.push(film);
                    }
                }
                _ => {}
            }
        }
    }

    fn skip(&mut self, what: impl Into<Said>) {
        crate::skip(&mut self.design.skipped, what.into());
    }

    /// The length of one unit in a section, whose head can name one.
    fn unit_of(&self, node: &Node) -> f64 {
        unit(&node.value).map_or(self.unit, |u| u.1)
    }

    fn layers(&mut self, node: &Node) {
        let unit = self.unit_of(node);
        for layer in node.all("LAYER") {
            let Some(index) = number(&layer.value).map(|n| n as i32) else { continue };
            let mut info = LayerInfo {
                name: layer.get("LAYER_NAME").unwrap_or_default().to_owned(),
                part_side: layer.get("COMPONENT") == Some("Y"),
                thickness: layer.number("LAYER_THICKNESS").map(|t| t * unit),
                copper: layer.number("COPPER_THICKNESS").map(|t| t * unit),
                epsilon: layer.number("DIELECTRIC"),
                ..LayerInfo::default()
            };
            info.kind = match layer.get("LAYER_TYPE").unwrap_or_default() {
                "ROUTING" | "PLANE" | "MIXED" => LayerKind::Copper,
                "SOLDER_MASK" => LayerKind::Mask,
                "PASTE_MASK" => LayerKind::Paste,
                "SILK_SCREEN" => LayerKind::Silk,
                "ASSEMBLY" => LayerKind::Assembly,
                "DOCUMENTATION" => LayerKind::Document,
                "DRILL" => LayerKind::Drill,
                _ => LayerKind::Unknown,
            };
            info.plane = match layer.get("PLANE") {
                Some("CAM") => Plane::Negative,
                Some("MIXED" | "SPLIT") => Plane::Split,
                _ => Plane::No,
            };
            info.nets = layer.all("NET").map(|n| n.value.clone()).collect();
            for (key, kind) in [
                ("ASSOCIATED_SILK_SCREEN", LayerKind::Silk),
                ("ASSOCIATED_PASTE_MASK", LayerKind::Paste),
                ("ASSOCIATED_SOLDER_MASK", LayerKind::Mask),
                ("ASSOCIATED_ASSEMBLY", LayerKind::Assembly),
            ] {
                info.others.extend(layer.all(key).map(|n| (kind, n.value.clone())));
            }
            self.design.layers.insert(index, info);
        }
    }

    fn rules(&mut self, node: &Node) {
        let unit = self.unit_of(node);
        let named = |head: &str, item: &str| -> Vec<(String, Vec<String>)> {
            let all = node.all(head).flat_map(|n| n.all(item));
            all.map(|n| (n.value.clone(), n.children.iter().map(|c| c.value.clone()).collect()))
                .collect()
        };
        self.design.classes = named("NET_CLASS", "NET_CLASS");
        self.design.groups = named("GROUP", "GROUP");
        for design in node.all("DESIGN") {
            for set in design.all("RULE_SET") {
                self.rule_set(set, unit);
            }
            for pair in design.all("DIF_PAIR") {
                let mut nets = pair.all("NET").map(|n| n.value.clone());
                let (Some(one), Some(two)) = (nets.next(), nets.next()) else {
                    self.skip(word!("differential pairs of pins"));
                    continue;
                };
                let mut layers = Vec::new();
                let whole = [(0, pair)];
                let each = pair.all("LAYER").chain(pair.all("LAYER_RULE"));
                let each = each.map(|l| (number(&l.value).map_or(0, |n| n as i32), l));
                for (layer, node) in whole.into_iter().chain(each) {
                    if let (Some(width), Some(gap)) = (node.number("WIDTH"), node.number("GAP")) {
                        layers.push((layer, width * unit, gap * unit));
                    }
                }
                self.design.twins.push(Twins { nets: (one, two), layers });
            }
        }
    }

    fn rule_set(&mut self, node: &Node, unit: f64) {
        let scopes = |key: &str| -> Vec<Scope> {
            let all = node.all(key).flat_map(|n| &n.children);
            all.map(|n| {
                let value = n.value.trim_start_matches(':').trim().to_owned();
                match n.key.trim_end_matches(':') {
                    "DEFAULT" => Scope::All,
                    "NET_CLASS" => Scope::Class(value),
                    "NET" => Scope::Net(value),
                    "GROUP" => Scope::Group(value),
                    "COMPONENT" | "PART" => Scope::Part(value),
                    "DECAL" => Scope::Decal(value),
                    "CONNECTION" => match value.split_once([',', ' ']) {
                        Some((a, b)) => Scope::Pair(a.trim().to_owned(), b.trim().to_owned()),
                        None => Scope::Other(value),
                    },
                    other => Scope::Other(format!("{other} {value}").trim().to_owned()),
                }
            })
            .collect()
        };
        let some = |all: Vec<Scope>| if all.is_empty() { vec![Scope::All] } else { all };
        let of = some(scopes("FOR"));
        let against = some(scopes("AGAINST"));
        let layer = node.number("LAYER").map_or(0, |n| n as i32);
        for child in &node.children {
            let kind = match child.key.as_str() {
                "CLEARANCE_RULE" => RuleKind::Clearance,
                "HIGH_SPEED_RULE" => RuleKind::HighSpeed,
                "ROUTE_RULE" => RuleKind::Route,
                "FOR" | "AGAINST" | "LAYER" => continue,
                other => {
                    self.skip(say!("rules of the kind {other}"));
                    continue;
                }
            };
            let values = child.children.iter().map(|c| {
                let value = match number(c.value.split_whitespace().next().unwrap_or_default()) {
                    Some(n) => Value::Number(n, n * unit),
                    None => Value::Word(c.value.clone()),
                };
                (c.key.clone(), value)
            });
            let values: Vec<_> = values.collect();
            // One for several things is the same as one for each of them.
            for of in &of {
                for against in &against {
                    let (of, against) = (vec![of.clone()], vec![against.clone()]);
                    let values = Vec::clone(&values);
                    self.design.rules.push(RuleSet { of, against, layer, kind, values });
                }
            }
        }
    }

    fn attributes(&mut self, node: &Node) {
        for thing in &node.children {
            let name = thing.value.clone();
            let owner = match thing.key.as_str() {
                "PCB" => Owner::Board,
                "PART" => Owner::Part(name),
                "PARTTYPE" => Owner::PartType(name),
                "DECAL" => Owner::Decal(name),
                "NET" => Owner::Net(name),
                "NET_CLASS" => Owner::Class(name),
                "PIN" => Owner::Pin(name),
                other => Owner::Other(format!("{other} {name}")),
            };
            for v in &thing.children {
                self.design.values.push((owner.clone(), v.key.clone(), v.value.clone()));
            }
        }
    }

    fn film(&self, node: &Node) -> Film {
        let kind = match node.get("DOC_PLOT_TYPE").unwrap_or_default() {
            "Routing" => FilmKind::Routing,
            "CAM_Plane" => FilmKind::Plane,
            "Silkscreen" => FilmKind::Silk,
            "Paste_Mask" => FilmKind::Paste,
            "Solder_Mask" => FilmKind::Mask,
            "Assembly" => FilmKind::Assembly,
            "Drill_Drawing" | "NC_Drill" => FilmKind::Drill,
            _ => FilmKind::Other,
        };
        let words = |key: &str| -> Vec<&str> {
            node.get(key).unwrap_or_default().split_whitespace().collect()
        };
        // A color for each place in the list of layers.
        let mut drawn: BTreeMap<&str, Vec<bool>> = BTreeMap::new();
        for key in [
            "DOC_PADS",
            "DOC_VIAS",
            "DOC_ROUTES",
            "DOC_COPPER",
            "DOC_LINES",
            "DOC_TEXT",
            "DOC_REFDES",
            "DOC_PARTTYPES",
            "DOC_ATTRIBUTES",
            "DOC_TESTPOINTS",
        ] {
            drawn.insert(key, words(key).iter().map(|w| *w != "None").collect());
        }
        let layers = words("DOC_LAYER_NUMBERS").into_iter().enumerate().filter_map(|(i, n)| {
            let layer = number(n).map(|n| n as i32).filter(|n| *n > 0)?;
            let has = |key| drawn[key].get(i).copied().unwrap_or_default();
            Some(FilmLayer {
                layer,
                pads: has("DOC_PADS"),
                vias: has("DOC_VIAS"),
                tracks: has("DOC_ROUTES"),
                copper: has("DOC_COPPER"),
                lines: has("DOC_LINES"),
                texts: has("DOC_TEXT"),
                names: has("DOC_REFDES"),
                types: has("DOC_PARTTYPES"),
                values: has("DOC_ATTRIBUTES"),
                tests: has("DOC_TESTPOINTS"),
            })
        });
        let outlines = words("DOC_OUTLINES");
        let outline = |i: usize| outlines.get(i).is_some_and(|w| *w != "None");
        Film {
            name: node.value.clone(),
            kind,
            layer: node.number("DOC_FABRICATION_LAYER_NUMBER").map_or(0, |n| n as i32),
            // Always in units of BASIC, also where the rest of the file is in others.
            oversize: node.number("DOC_PAD_OVERSIZE").unwrap_or_default() * BASIC,
            layers: layers.collect(),
            outlines: (outline(0), outline(1)),
        }
    }
}

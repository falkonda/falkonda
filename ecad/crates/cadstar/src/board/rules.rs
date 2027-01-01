//! Distances and widths.

use ecad_say::word;
use super::Converter;
use crate::path::nm;
use crate::tree::Node;
use ecad_geom::Nm;
use ecad_import::board::Layer;
use ecad_import::rules::{Constraint, Minimum, RuleLayer};
use ecad_import::{Level, NetClass, Rule, Rules};
use std::collections::BTreeMap;

/// The letters for things in the names of distances, and how our rules say them.
const THINGS: [(&str, &str, &str); 4] = [
    ("T", "tracks", "Type == 'Track'"),
    ("P", "pads", "Type == 'Pad'"),
    ("V", "vias", "Type == 'Via'"),
    ("C", "copper", "Type == 'Zone'"),
];

fn thing(letter: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    THINGS.iter().find(|t| t.0 == letter)
}

fn mm(v: Nm) -> String {
    ecad_geom::format_mm(v)
}

impl<'a> Converter<'a> {
    pub fn rules(&mut self) -> Rules {
        let Some(codes) = self.root.at(&["ASSIGNMENTS", "CODEDEFS"]) else { return Rules::default() };
        let distances: Vec<(&str, &'a Node)> = codes.all("SPACINGCODE").map(|s| (s.text(0), s)).collect();
        let pair = |name: &str| {
            let (a, b) = name.split_once('_')?;
            Some((thing(a)?, thing(b)?))
        };
        let between: Vec<Nm> = distances.iter().filter(|d| pair(d.0).is_some()).map(|d| nm(d.1.int(1))).filter(|v| *v > 0).collect();
        let least = between.iter().min().copied();
        let edge: Vec<Nm> = distances.iter().filter(|d| matches!(d.0, "T_B" | "P_B" | "V_B" | "C_B")).map(|d| nm(d.1.int(1))).filter(|v| *v > 0).collect();
        let technology = self.root.at(&["ASSIGNMENTS", "TECHNOLOGY"]);
        let width = technology.and_then(|t| t.get("MINROUTEWIDTH")).map(|w| nm(w.int(0))).filter(|w| *w > 0);
        let hole = distances.iter().find(|d| d.0 == "H_H").map(|d| nm(d.1.int(1))).filter(|v| *v > 0);
        let minimum = Minimum {
            clearance: least,
            track_width: width,
            hole_to_hole: hole,
            edge_clearance: edge.iter().min().copied(),
            // It has none.
            hole_clearance: Some(0),
            ..Minimum::default()
        };
        let mut out = Rules { minimum, classes: self.classes(codes, least), ..Rules::default() };
        // Larger distances than the least one, those for the same value in one rule.
        let mut by_value: BTreeMap<(Option<Layer>, Nm), Vec<&str>> = BTreeMap::new();
        for (name, d) in &distances {
            let is_edge = name.ends_with("_B") && edge.len() > 1;
            if pair(name).is_none() && !is_edge {
                continue;
            }
            let usual = if is_edge { edge.iter().min().copied() } else { least };
            let own = d.all("SPACEREASSIGN").map(|r| (Some(self.layers.of(r.text(0))), nm(r.int(1))));
            for (layer, v) in own.chain([(None, nm(d.int(1)))]) {
                if Some(v) > usual || (layer.is_some() && v > 0 && v != nm(d.int(1))) {
                    by_value.entry((layer, v)).or_default().push(name);
                }
            }
        }
        for ((layer, v), names) in by_value {
            for is_edge in [false, true] {
                let names: Vec<&&str> = names.iter().filter(|n| n.ends_with("_B") == is_edge).collect();
                if names.is_empty() {
                    continue;
                }
                let one = |n: &&&str| {
                    let (a, b) = n.split_once('_')?;
                    let a = thing(a)?;
                    Some(match thing(b) {
                        Some(b) => (format!("(A.{} && B.{})", a.2, b.2), format!("{} to {}", a.1, b.1)),
                        None => (format!("A.{}", a.2), format!("{} to the edge of the board", a.1)),
                    })
                };
                let (conditions, comments): (Vec<String>, Vec<String>) = names.iter().filter_map(one).unzip();
                let place = layer.map_or(String::new(), |l| format!(" on {}", l.name()));
                out.custom.push(Rule {
                    name: format!("{} {} mm{place}", if is_edge { "Edge" } else { "Distance" }, mm(v)),
                    condition: conditions.join(" || "),
                    layer: layer.map_or(RuleLayer::All, RuleLayer::One),
                    constraints: vec![Constraint::min(if is_edge { "edge_clearance" } else { "clearance" }, v)],
                    comments,
                });
            }
        }
        self.widths(codes, &mut out.custom);
        self.spacing_classes(codes, &mut out);
        for r in codes.all("RULESET") {
            let text = word!("Sets of rules that hold in areas or for some nets. They have to be made anew in KiCad");
            self.report.item(Level::Lost, text, r.text(1));
        }
        out
    }

    /// A class for each width that nets have.
    fn classes(&mut self, codes: &'a Node, least: Option<Nm>) -> Vec<NetClass> {
        let widths: Vec<&Node> = codes.all("ROUTECODE").collect();
        let mut nets: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for n in self.every("NET") {
            let Some(code) = n.get("NETCODE") else { continue };
            if let Some(i) = widths.iter().position(|w| w.text(0) == code.text(0)) {
                nets.entry(i).or_default().push(self.board.nets[self.net(n.text(0))].clone());
            }
        }
        // The one most nets have is the usual one.
        let usual = nets.iter().max_by_key(|(i, n)| (n.len(), std::cmp::Reverse(**i))).map(|n| *n.0);
        let via = self.root.at(&["DEFAULTS", "ROUTEDFLTS", "VIACODEREF"]).and_then(|v| self.vias.get(v.text(0)));
        let via_size = via.and_then(|v| v.usual.as_ref()).map(|f| f.copper.size.x);
        let class = |i: Option<usize>, name: &str, nets: Vec<String>| NetClass {
            name: name.to_owned(),
            clearance: least,
            track_width: i.map(|i| nm(widths[i].int(2))).filter(|w| *w > 0),
            via_diameter: via_size,
            via_hole: via.and_then(|v| v.hole).map(|h| h.0.y),
            nets,
            ..NetClass::default()
        };
        let mut out = vec![class(usual, "Default", Vec::new())];
        for (i, nets) in nets {
            if Some(i) != usual {
                out.push(class(Some(i), &format!("Width {}", widths[i].text(1).trim()), nets));
            }
        }
        out
    }

    /// How narrow and how wide the tracks of a class may be.
    fn widths(&self, codes: &Node, out: &mut Vec<Rule>) {
        let used: Vec<&str> = self.every("NET").filter_map(|n| Some(n.get("NETCODE")?.text(0))).collect();
        let count = |w: &str| used.iter().filter(|u| **u == w).count();
        let all: Vec<&Node> = codes.all("ROUTECODE").filter(|w| count(w.text(0)) > 0).collect();
        let usual = all.iter().rev().max_by_key(|w| count(w.text(0))).map(|w| w.text(0));
        for w in &all {
            let class = if Some(w.text(0)) == usual { "Default".to_owned() } else { format!("Width {}", w.text(1).trim()) };
            for (layer, w) in w.all("ROUTEREASSIGN").map(|r| (Some(self.layers.of(r.text(0))), r)).chain([(None, *w)]) {
                let get = |k: &str| w.get(k).map(|v| nm(v.int(0))).filter(|v| *v > 0);
                // The narrow one is for places without room, and still allowed.
                let low = [get("MINWIDTH"), get("NECKWIDTH")].into_iter().flatten().min();
                let best = layer.map(|_| nm(w.int(1)));
                let limits = Constraint::range("track_width", low, best, get("MAXWIDTH"));
                if low.is_none() && best.is_none() && get("MAXWIDTH").is_none() {
                    continue;
                }
                let place = layer.map_or(String::new(), |l| format!(" on {}", l.name()));
                out.push(Rule {
                    name: format!("Widths of {class}{place}"),
                    condition: format!("A.NetClass == '{}'", class.replace('\'', "\\'")),
                    layer: layer.map_or(RuleLayer::All, RuleLayer::One),
                    constraints: vec![limits],
                    comments: Vec::new(),
                });
            }
        }
    }

    /// Classes of nets that keep a distance of their own from each other.
    fn spacing_classes(&self, codes: &Node, out: &mut Rules) {
        let names: BTreeMap<&str, &str> = codes.all("SPCCLASSNAME").map(|c| (c.text(0), c.text(1).trim())).collect();
        let mut nets: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for n in self.every("NET") {
            if let Some(name) = n.get("SPACINGCLASS").and_then(|c| names.get(c.text(0))) {
                nets.entry(name).or_default().push(self.board.nets[self.net(n.text(0))].clone());
            }
        }
        let condition = |side: &str, class: &str| {
            let of = nets.get(class).map(|n| n.as_slice()).unwrap_or_default();
            let all: Vec<String> = of.iter().map(|n| format!("{side}.NetName == '{}'", n.replace('\'', "\\'"))).collect();
            (!all.is_empty()).then(|| format!("({})", all.join(" || ")))
        };
        for s in codes.all("SPCCLASSSPACE") {
            let classes: Vec<&str> = s.atoms.iter().filter_map(|a| names.get(a.text.as_str()).copied()).collect();
            let v = s.atoms.iter().rev().find_map(|a| a.text.parse::<i64>().ok()).map_or(0, nm);
            let layer = s.atoms.iter().find(|a| a.text.starts_with("LAY")).map(|a| self.layers.of(&a.text)).filter(|l| l.is_copper());
            let condition = match classes[..] {
                [a] => condition("A", a),
                [a, b] => condition("A", a).zip(condition("B", b)).map(|(a, b)| format!("{a} && {b}")),
                _ => None,
            };
            let Some(condition) = condition.filter(|_| v > 0) else { continue };
            out.custom.push(Rule {
                name: format!("{} {} mm", classes.join(" to "), mm(v)),
                condition,
                layer: layer.map_or(RuleLayer::All, RuleLayer::One),
                constraints: vec![Constraint::min("clearance", v)],
                comments: Vec::new(),
            });
        }
    }
}

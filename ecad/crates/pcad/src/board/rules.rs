//! Distances and widths.

use ecad_say::word;
use super::Converter;
use super::layers::number;
use crate::tree::{Node, length};
use ecad_geom::Nm;
use ecad_import::board::{Layer, Net};
use ecad_import::rules::{Constraint, Minimum, RuleLayer};
use ecad_import::{Level, NetClass, Rule, Rules};
use std::collections::BTreeMap;

/// Names of distances, and how our rules say them.
const PAIRS: [(&str, &str, &str); 6] = [
    ("PadToPadClearance", "A.Type == 'Pad' && B.Type == 'Pad'", "pads to pads"),
    ("PadToLineClearance", "A.Type == 'Pad' && B.Type == 'Track'", "pads to tracks"),
    ("LineToLineClearance", "A.Type == 'Track' && B.Type == 'Track'", "tracks to tracks"),
    ("ViaToPadClearance", "A.Type == 'Via' && B.Type == 'Pad'", "vias to pads"),
    ("ViaToLineClearance", "A.Type == 'Via' && B.Type == 'Track'", "vias to tracks"),
    ("ViaToViaClearance", "A.Type == 'Via' && B.Type == 'Via'", "vias to vias"),
];

const USED: [&str; 8] = ["Clearance", "Width", "HoleToHoleClearance", "BoardEdgeClearance", "SilkscreenClearance", "IsDifferentialPair", "DiffPairGap", "ViaStyle"];

/// A length that an attribute says. Without a unit it is in that of its file.
fn value(n: &Node, name: &str) -> Option<Nm> {
    let a = n.all("attr").find(|a| a.text(0).eq_ignore_ascii_case(name))?;
    let own = a.word("constraintunits");
    let text = a.text(1).trim();
    let v = if text.ends_with(|c: char| c.is_ascii_digit()) && !own.is_empty() { length(&format!("{text}{own}"), 1.0) } else { n.length_in(text) };
    v.filter(|v| *v > 0)
}

fn mm(v: Nm) -> String {
    ecad_geom::format_mm(v)
}

fn quoted(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

/// The distances of a set of rules that differ from its least one, those of the same size together.
fn larger(n: &Node, least: Option<Nm>, name: &str, condition: &str, layer: RuleLayer, out: &mut Vec<Rule>) {
    let mut by_value: BTreeMap<Nm, Vec<&(&str, &str, &str)>> = BTreeMap::new();
    for p in &PAIRS {
        if let Some(v) = value(n, p.0).filter(|v| Some(*v) != least) {
            by_value.entry(v).or_default().push(p);
        }
    }
    if by_value.len() == 1 && by_value.values().all(|p| p.len() == PAIRS.len()) {
        // The same for everything needs no kinds.
        let v = *by_value.keys().next().unwrap_or(&0);
        out.push(Rule { name: format!("{name}, {} mm", mm(v)), condition: condition.to_owned(), layer, constraints: vec![Constraint::min("clearance", v)], comments: Vec::new() });
        return;
    }
    for (v, pairs) in by_value {
        let kinds: Vec<String> = pairs.iter().map(|p| format!("({})", p.1)).collect();
        let kinds = kinds.join(" || ");
        out.push(Rule {
            name: format!("{name}, {} mm", mm(v)),
            condition: if condition.is_empty() { kinds } else { format!("{condition} && ({kinds})") },
            layer,
            constraints: vec![Constraint::min("clearance", v)],
            comments: pairs.iter().map(|p| p.2.to_owned()).collect(),
        });
    }
}

/// The least of the distances between things.
fn least(n: &Node) -> Option<Nm> {
    PAIRS.iter().map(|p| p.0).chain(["Clearance"]).filter_map(|p| value(n, p)).min()
}

impl<'a> Converter<'a> {
    /// The least distance that anything may have, found before the copper is read.
    pub fn nearest(root: &Node) -> Nm {
        let layers = root.all("pcbdesign").flat_map(|d| d.all("layerdef"));
        let board = root.all("netlist").filter_map(|l| least(l.get("globalattrs")?)).min();
        layers.filter_map(least).chain(board).min().unwrap_or(200_000)
    }

    pub fn rules(&mut self) -> Rules {
        let lists: Vec<&'a Node> = self.root.all("netlist").collect();
        let global = |name: &str| lists.iter().find_map(|l| value(l.get("globalattrs")?, name));
        let all_classes = || lists.iter().flat_map(|l| l.all("netclass"));
        let layers: Vec<&'a Node> = self.root.all("pcbdesign").flat_map(|d| d.all("layerdef")).filter(|l| self.layers.of(number(l)).is_copper()).collect();
        let usual = self.near;
        let lowest = all_classes().filter_map(least).chain([usual]).min();
        let minimum = Minimum {
            clearance: lowest,
            hole_to_hole: global("HoleToHoleClearance"),
            edge_clearance: global("BoardEdgeClearance").or(Some(0)),
            silk_clearance: global("SilkscreenClearance"),
            // It has none.
            hole_clearance: Some(0),
            ..Minimum::default()
        };
        let mut out = Rules { minimum, ..Rules::default() };
        // Rules of single layers, or of all if these are alike.
        let mut custom = Vec::new();
        let own: Vec<(Layer, Vec<Option<Nm>>)> = layers.iter().map(|l| (self.layers.of(number(l)), PAIRS.iter().map(|p| value(l, p.0)).collect())).collect();
        let is_same = own.windows(2).all(|w| w[0].1 == w[1].1);
        for (l, (layer, _)) in layers.iter().zip(&own) {
            let (name, on) = if is_same { ("Distance".to_owned(), RuleLayer::All) } else { (format!("Distance on {}", layer.name()), RuleLayer::One(*layer)) };
            larger(l, Some(usual), &name, "", on, &mut custom);
            if is_same {
                break;
            }
        }
        out.classes.push(NetClass { name: "Default".to_owned(), clearance: Some(usual), ..NetClass::default() });
        for c in all_classes() {
            let name = c.text(0).trim();
            let nets: Vec<Net> = c.all("netnameref").map(|n| self.net(n.text(0))).filter(|n| *n != 0).collect();
            let nets: Vec<String> = nets.into_iter().map(|n| self.board.nets[n].clone()).collect();
            let near = least(c);
            let width = value(c, "Width");
            let gap = value(c, "DiffPairGap");
            let via = c.attribute("ViaStyle").and_then(|v| self.vias.get(v));
            for (a, _) in c.attributes().filter(|a| !USED.iter().chain(PAIRS.iter().map(|p| &p.0)).any(|u| u.eq_ignore_ascii_case(a.0))) {
                let text = word!("Rules of classes of nets that have to be made anew in KiCad");
                self.report.item(Level::Lost, text, format!("{name}: {a} {}", c.attribute(a).unwrap_or_default()));
            }
            if near.is_none() && width.is_none() && gap.is_none() && via.is_none() && (nets.is_empty() || name.eq_ignore_ascii_case("DEFAULT")) {
                continue;
            }
            out.classes.push(NetClass {
                name: if name.eq_ignore_ascii_case("default") { "Default nets".to_owned() } else { name.to_owned() },
                clearance: near,
                track_width: width,
                via_diameter: via.and_then(|v| v.stack(&self.layers).first().and_then(|c| c.1.map(|c| c.size.x))),
                via_hole: via.map(|v| v.hole),
                pair_width: width.filter(|_| gap.is_some()),
                pair_gap: gap,
                nets,
                ..NetClass::default()
            });
            let class = out.classes.last().map_or("", |c| &c.name).to_owned();
            larger(c, near, &format!("Distance of {class}"), &format!("A.NetClass == '{}'", quoted(&class)), RuleLayer::All, &mut custom);
        }
        for l in &lists {
            for n in l.all("net") {
                self.of_net(n, &mut custom);
            }
            for c in l.all("classtoclass") {
                let names: Vec<&str> = c.all("netclassref").map(|n| n.text(0)).chain(c.atoms.iter().map(|a| a.text.as_str())).collect();
                let near = least(c);
                if let ([a, b, ..], Some(near)) = (&names[..], near) {
                    let condition = format!("A.NetClass == '{}' && B.NetClass == '{}'", quoted(a), quoted(b));
                    custom.push(Rule { name: format!("{a} to {b}"), condition, constraints: vec![Constraint::min("clearance", near)], ..Rule::default() });
                }
            }
        }
        out.custom = custom;
        out.take_sizes_of_vias(&self.board);
        out
    }

    /// Rules that one net has for itself.
    fn of_net(&mut self, n: &Node, out: &mut Vec<Rule>) {
        let net = self.net(n.text(0));
        let name = self.board.nets[net].clone();
        let condition = format!("A.NetName == '{}'", quoted(&name));
        let (near, width) = (least(n), value(n, "Width"));
        if let Some(near) = near {
            out.push(Rule { name: format!("Distance of {name}, {} mm", mm(near)), condition: condition.clone(), constraints: vec![Constraint::min("clearance", near)], ..Rule::default() });
            larger(n, Some(near), &format!("Distance of {name}"), &condition, RuleLayer::All, out);
        }
        if let Some(width) = width {
            // The width for new tracks, not one that all of them have to have.
            out.push(Rule { name: format!("Width of {name}"), condition, constraints: vec![Constraint::range("track_width", None, Some(width), None)], ..Rule::default() });
        }
        for (a, v) in n.attributes() {
            let is_known = ["TieNet", "Clearance", "Width"].iter().chain(PAIRS.iter().map(|p| &p.0)).any(|k| k.eq_ignore_ascii_case(a));
            if !is_known && !v.trim().is_empty() && !a.starts_with("$$") {
                self.report.item(Level::Lost, word!("Rules of single nets that have to be made anew in KiCad"), format!("{name}: {a} {v}"));
            }
        }
    }
}

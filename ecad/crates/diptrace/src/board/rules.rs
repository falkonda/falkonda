//! Net classes and distances.

use ecad_say::word;
use super::Converter;
use crate::binary::board::Class;
use crate::binary::bytes::Row;
use crate::design::{given, nm};
use ecad_geom::Nm;
use ecad_import::rules::{Constraint, Minimum, RuleLayer};
use ecad_import::{Level, NetClass, Rule, Rules};
use std::collections::BTreeMap;

/// The things between which there are distances, in their order, and how to say them.
const THINGS: [(&str, &str); 7] = [
    ("tracks", "Type == 'Track'"),
    ("vias", "Type == 'Via'"),
    ("pads with holes", "Pad_Type == 'Through-hole'"),
    ("pads without holes", "Pad_Type == 'SMD'"),
    ("copper areas", "Type == 'Zone'"),
    ("holes", ""),
    ("board edge", ""),
];

/// A distance that is given.
fn length(r: &Row, i: usize) -> Option<Nm> {
    given(r.int(i)).filter(|v| *v > 0).map(nm)
}

impl Converter<'_> {
    pub fn rules(&mut self) -> Rules {
        let mut out = Rules { minimum: self.minimum(), ..Rules::default() };
        for (i, c) in self.file.classes.iter().enumerate() {
            let own = c.layers.first();
            let get = |n: usize| own.and_then(|r| length(r, n));
            let via = c.vias.first().map_or(0, |v| v.int(0)).max(0) as usize;
            let via = self.file.vias.get(via).or(self.file.vias.first());
            let name = c.row.text(0).trim();
            let checked = out.minimum.clearance;
            let mut clearance = get(3).or(checked);
            if i == 0 && checked.is_some_and(|c| clearance > Some(c)) {
                let text = word!("DipTrace routes with a larger distance than it checks for. The one that it checks is the rule here");
                let mm = |v: Option<Nm>| ecad_geom::format_mm(v.unwrap_or(0));
                self.report.item(Level::Changed, text, format!("{} mm, {} mm", mm(clearance), mm(checked)));
                clearance = checked;
            }
            let nets = self.file.nets.iter().enumerate().filter(|(_, n)| i > 0 && n.row.int(6) == i as i64);
            let nets: Vec<String> = nets.map(|(n, _)| self.board.nets[self.nets[n]].clone()).collect();
            out.classes.push(NetClass {
                name: if i == 0 { "Default".to_owned() } else { name.to_owned() },
                clearance,
                track_width: get(0).or_else(|| self.usual_width(i)),
                via_diameter: via.and_then(|v| length(v, 2)),
                via_hole: via.and_then(|v| length(v, 3)),
                nets,
                ..NetClass::default()
            });
        }
        out.custom = self.distances(out.minimum.clearance);
        for (c, own) in self.file.classes.iter().zip(&out.classes) {
            let rules = self.of_layers(c, &own.name);
            out.custom.extend(rules);
        }
        out
    }

    /// What a class says about single layers.
    fn of_layers(&self, c: &Class, name: &str) -> Vec<Rule> {
        let rule = |i: usize, what: &str, constraints: Vec<Constraint>| {
            let layer = self.layer(i as i64).filter(|_| !constraints.is_empty())?;
            Some(Rule {
                name: format!("{name} {what} {}", layer.name()),
                condition: format!("A.NetClass == '{name}'"),
                layer: RuleLayer::One(layer),
                constraints,
                comments: Vec::new(),
            })
        };
        let mut out = Vec::new();
        if !c.row.flag(2) {
            for (i, l) in c.layers.iter().enumerate().skip(1) {
                let other = |n: usize| length(l, n).filter(|v| length(&c.layers[0], n) != Some(*v));
                let width = other(0).map(|w| Constraint::range("track_width", None, Some(w), None));
                let clearance = other(3).map(|v| Constraint::min("clearance", v));
                out.extend(rule(i, "on", width.into_iter().chain(clearance).collect()));
            }
        }
        let closed = c.allowed.iter().enumerate().filter(|(_, may)| !may.flag(0));
        out.extend(closed.filter_map(|(i, _)| rule(i, "not on", vec![Constraint::words("disallow", &["track"])])));
        out
    }

    /// How wide most tracks of a class are.
    fn usual_width(&self, class: usize) -> Option<Nm> {
        let mut lengths: BTreeMap<Nm, f64> = BTreeMap::new();
        let class_of: BTreeMap<usize, i64> =
            self.file.nets.iter().enumerate().map(|(i, n)| (self.nets[i], n.row.int(6))).collect();
        for t in &self.board.tracks {
            if class_of.get(&t.net) == Some(&(class as i64)) {
                *lengths.entry(t.width).or_default() += (t.end - t.start).vec().length();
            }
        }
        lengths.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|(w, _)| w)
    }

    fn table(&self) -> Option<[[Nm; 7]; 7]> {
        let r = self.details.clearances.first()?;
        let mut all = [[0; 7]; 7];
        for a in 0..6 {
            for b in a..7 {
                let v = nm(r.int(a * 7 + b)).max(0);
                all[a][b] = v;
                all[b][a] = v;
            }
        }
        Some(all)
    }

    fn minimum(&self) -> Minimum {
        let sizes = self.details.sizes.first();
        let size = |n: usize| sizes.and_then(|r| length(r, n));
        let table = self.table();
        // The least one of all. Those that are more have rules of their own.
        let least = table.map(|t| (0..5).flat_map(|a| (a..5).map(move |b| (a, b))).map(|(a, b)| t[a][b]).min().unwrap_or(0));
        Minimum {
            clearance: least,
            track_width: size(0),
            hole: size(1),
            annular_ring: size(2),
            hole_clearance: table.map(|t| t[5][0]).filter(|v| *v > 0),
            hole_to_hole: table.map(|t| t[5][5]).filter(|v| *v > 0),
            edge_clearance: table.map(|t| t[0][6]).filter(|v| *v > 0),
            ..Minimum::default()
        }
    }

    fn distances(&self, least: Option<Nm>) -> Vec<Rule> {
        let (Some(t), Some(least)) = (self.table(), least) else { return Vec::new() };
        let mut by_value: BTreeMap<Nm, Vec<(usize, usize)>> = BTreeMap::new();
        for a in 0..5 {
            for b in a..5 {
                if t[a][b] > least {
                    by_value.entry(t[a][b]).or_default().push((a, b));
                }
            }
        }
        let rule = |(v, pairs): (Nm, Vec<(usize, usize)>)| {
            let one = |(a, b): &(usize, usize)| format!("(A.{} && B.{})", THINGS[*a].1, THINGS[*b].1);
            let names = pairs.iter().map(|(a, b)| format!("{} to {}", THINGS[*a].0, THINGS[*b].0));
            Rule {
                name: format!("Distance {} mm", ecad_geom::format_mm(v)),
                condition: pairs.iter().map(one).collect::<Vec<_>>().join(" || "),
                constraints: vec![Constraint::min("clearance", v)],
                comments: names.collect(),
                ..Rule::default()
            }
        };
        by_value.into_iter().map(rule).collect()
    }
}

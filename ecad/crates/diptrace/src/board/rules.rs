//! Net classes and distances.

use super::Converter;
use crate::binary::bytes::Row;
use crate::design::{given, nm};
use ecad_geom::Nm;
use ecad_import::rules::{Constraint, Minimum};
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
                let text = "DipTrace routes with a larger distance than it checks for. The one that it checks is the rule here";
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
            if !c.row.flag(2) && c.layers.iter().any(|l| (0..25).any(|n| l.int(n) != c.layers[0].int(n))) {
                let text = "Net classes with other widths and distances on each layer. The first ones are used";
                self.report.item(Level::Lost, text, name);
            }
        }
        out.custom = self.distances(out.minimum.clearance);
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

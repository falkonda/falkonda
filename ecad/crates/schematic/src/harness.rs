//! Harnesses: lines, buses and other harnesses under one name, which a single bus line or sheet pin then carries.
//! They are the bus aliases of KiCad. `{MOTOR}` on a bus stands for all in it, `LEFT{MOTOR}` for a second one
//! whose nets begin with `LEFT.`.

use crate::connection::{ConnId, Connections};
use crate::design::Design;
use ecad_project::BusAlias;
use std::io;

impl Design {
    /// All that there are, wherever the files keep them.
    pub fn harnesses(&self) -> Vec<BusAlias> {
        if let Some(all) = &self.project.bus_aliases {
            return all.clone();
        }
        let mut out: Vec<BusAlias> = Vec::new();
        for a in self.pages.iter().flat_map(|(_, p)| &p.bus_aliases) {
            if out.iter().all(|o| o.name != a.name) {
                out.push(a.clone());
            }
        }
        out
    }

    pub fn set_harnesses(&mut self, mut all: Vec<BusAlias>) {
        all.sort_by(|a, b| a.name.cmp(&b.name));
        self.project.bus_aliases = Some(all);
    }

    /// Writes them to the project file, where KiCad has them since version 10.
    pub fn save_harnesses(&self) -> io::Result<()> {
        let Some((page, _)) = self.pages.first() else { return Ok(()) };
        self.project.save_aliases(page, &self.harnesses())
    }

    /// What a person typed, such as `SCL SDA D[7..0] USB`. Another harness in it is known by its name.
    pub fn read_harness(&self, name: &str, members: &str, others: &[BusAlias]) -> Result<BusAlias, String> {
        let name = name.trim();
        if name.is_empty() || name.contains([' ', '[', ']', '{', '}', '/', '"', ',']) {
            return Err("A harness needs a name of one word, such as MOTOR".to_owned());
        }
        let mut all: Vec<String> = Vec::new();
        for word in members.split([' ', ',', ';', '\n']).filter(|w| !w.is_empty()) {
            let own = match others.iter().any(|o| o.name == word) {
                true => format!("{{{word}}}"),
                false => word.to_owned(),
            };
            if word.trim_matches(['{', '}']) == name {
                return Err(format!("{name} can't have itself in it"));
            }
            if !all.contains(&own) {
                all.push(own);
            }
        }
        if all.is_empty() {
            return Err(format!("Say what goes along {name}, such as SCL SDA D[7..0]"));
        }
        let new = BusAlias { name: name.to_owned(), members: all };
        let mut with: Vec<BusAlias> = others.iter().filter(|o| o.name != name).cloned().collect();
        with.push(new.clone());
        if goes_round(name, &with, &mut Vec::new()) {
            return Err(format!("{name} would be inside itself by way of another harness"));
        }
        Ok(new)
    }

    /// The names of all single lines in one of them.
    pub fn lines_of_harness(&self, name: &str, all: &[BusAlias]) -> Vec<String> {
        let mut c = Connections::new(vec![""], all.iter().collect());
        let id = c.named(&format!("{{{name}}}"), 0, false);
        let mut out = Vec::new();
        lines(&c, id, &mut out);
        out
    }
}

/// As people read it: `SCL SDA USB`.
pub fn members_shown(a: &BusAlias) -> String {
    let plain = |m: &String| match m.strip_prefix('{').and_then(|m| m.strip_suffix('}')) {
        Some(inner) if !inner.contains([' ', '{']) => inner.to_owned(),
        _ => m.clone(),
    };
    a.members.iter().map(plain).collect::<Vec<_>>().join(" ")
}

fn lines(all: &Connections, bus: ConnId, out: &mut Vec<String>) {
    for &m in &all[bus].members {
        match all[m].is_bus() {
            true => lines(all, m, out),
            false => out.push(all[m].full_local_name()),
        }
    }
}

fn goes_round(name: &str, all: &[BusAlias], above: &mut Vec<String>) -> bool {
    if above.iter().any(|a| a == name) {
        return true;
    }
    let Some(own) = all.iter().find(|a| a.name == name) else { return false };
    above.push(name.to_owned());
    let inside = own.members.iter().filter_map(|m| Some(&m[m.find('{')? + 1..m.rfind('}')?]));
    let found = inside.flat_map(|m| m.split(' ')).any(|m| goes_round(m, all, above));
    above.pop();
    found
}

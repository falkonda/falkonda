//! Simulates some sheets of a design alone.

use crate::node_name;
use ecad_schematic::{Design, Item, Nets};
use std::collections::{BTreeSet, HashSet};

/// The sheets that are simulated, by their place in [`Design::sheets`].
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Only(pub HashSet<usize>);

/// Lines that only tell what something is. They count wherever they stand.
const TELLS: [&str; 8] = [".model", ".subckt", ".ends", ".lib", ".inc", ".include", ".param", ".func"];

impl Only {
    /// These sheets with all that are inside of them.
    pub fn new(design: &Design, sheets: impl IntoIterator<Item = usize>) -> Only {
        let mut all: HashSet<usize> = sheets.into_iter().collect();
        // A sheet stands after the one that it is on.
        for (i, s) in design.sheets.iter().enumerate() {
            if s.parent.is_some_and(|(above, _)| all.contains(&above)) {
                all.insert(i);
            }
        }
        Only(all)
    }

    /// The sheet with this path of identifiers, its name such as `/Power/` or `Power`, or its page number.
    pub fn find(design: &Design, name: &str) -> Option<usize> {
        let bare = |n: &str| n.trim_matches('/').to_lowercase();
        let by = |is_it: &dyn Fn(&ecad_schematic::Sheet) -> bool| design.sheets.iter().position(is_it);
        by(&|s| s.path == name)
            .or_else(|| by(&|s| bare(&s.name) == bare(name)))
            .or_else(|| by(&|s| bare(&s.own_name) == bare(name)))
            .or_else(|| by(&|s| s.number == name))
    }

    /// Whether a text for SPICE counts that stands on this sheet.
    pub(crate) fn has_text(&self, sheet: usize, text: &str) -> bool {
        let mut inside = false;
        self.0.contains(&sheet)
            || text.lines().map(|l| l.trim().to_lowercase()).all(|line| {
                let word = line.split_whitespace().next().unwrap_or("").to_owned();
                let was_inside = inside;
                inside = (inside || word == ".subckt") && word != ".ends";
                was_inside || word.is_empty() || word.starts_with(['*', '+']) || TELLS.contains(&&*word)
            })
    }

    /// The nets that join a part on these sheets with one elsewhere, as SPICE calls them, without ground.
    pub(crate) fn open_ends(&self, design: &Design, nets: &Nets) -> Vec<String> {
        // A part with units here and there is simulated whole.
        let real = |p: &u32| !design.parts[*p as usize].reference.starts_with('#');
        let here: HashSet<&str> = design.parts.iter().filter(|p| self.0.contains(&p.sheet)).map(|p| &*p.reference).collect();
        let mut all = BTreeSet::new();
        for net in &nets.all {
            let parts = net.items.iter().filter_map(|(_, item)| match item {
                Item::Pin { part, .. } => Some(*part),
                _ => None,
            });
            let [mut is_in, mut is_out] = [false; 2];
            for p in parts.filter(real) {
                let is_here = here.contains(&*design.parts[p as usize].reference);
                is_in |= is_here;
                is_out |= !is_here;
            }
            let node = node_name(&net.name);
            if is_in && is_out && node != "0" && !node.eq_ignore_ascii_case("gnd") {
                all.insert(node);
            }
        }
        all.into_iter().collect()
    }
}

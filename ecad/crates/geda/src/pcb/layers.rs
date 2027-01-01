//! Which layer is which. Copper layers in one group are one and the same copper.

use super::tree::Item;
use ecad_import::board::{Layer, LayerDef, LayerKind};

#[derive(Clone, Debug)]
pub struct Own {
    pub layer: Layer,
    /// Its number, counted from 0, as the spokes of pins say it.
    pub index: usize,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct Layers {
    /// By number, counted from 0.
    pub all: Vec<Own>,
    pub defs: Vec<LayerDef>,
}

/// What people draw on layers of copper that are not meant to be copper.
fn meant(name: &str) -> Option<Layer> {
    let name = name.trim().to_ascii_lowercase();
    let has = |all: &[&str]| all.iter().any(|w| name.contains(w));
    if ["outline", "route", "contour", "board edge", "edge"].contains(&name.as_str()) || name.starts_with("outline") {
        Some(Layer::EDGE)
    } else if has(&["comment", "note", "fab", "dimension", "mechanic", "drill", "invisible", "assembly", "document"]) {
        Some(Layer::CMTS)
    } else {
        None
    }
}

pub fn read(root: &[Item]) -> Layers {
    let items: Vec<&Item> = root.iter().filter(|i| i.is("Layer")).collect();
    let text = root.iter().find(|i| i.is("Groups")).map_or("", |g| g.text(0));
    let mut groups: Vec<(Vec<usize>, bool, bool)> = Vec::new();
    for g in text.split(':') {
        let parts = || g.split(',').map(str::trim);
        let own = parts().filter_map(|p| p.parse::<usize>().ok()?.checked_sub(1)).filter(|n| *n < 64).collect();
        groups.push((own, parts().any(|p| p.eq_ignore_ascii_case("c")), parts().any(|p| p.eq_ignore_ascii_case("s"))));
    }
    // Two more come after the copper: what is printed below, and on top.
    let numbered = |i: &Item| (i.number(0) as usize).saturating_sub(1).min(63);
    let last = items.iter().map(|i| numbered(i) + 1).max().unwrap_or(0);
    let is_print = |n: usize| items.iter().any(|i| numbered(i) == n && i.text(1).to_ascii_lowercase().contains("silk"));
    let in_groups = groups.iter().flat_map(|g| &g.0).max().map_or(0, |m| m + 1);
    let copper = if last >= 2 && (is_print(last - 1) || in_groups + 2 <= last) { last - 2 } else { last.max(in_groups) };
    let name = |n: usize| items.iter().find(|i| numbered(i) == n).map_or("", |i| i.text(1));
    let is_used = |n: usize| items.iter().any(|i| numbered(i) == n && i.items.iter().any(|t| !t.is("Attribute")));
    // Without groups the first is on top and the second below.
    if !groups.iter().any(|g| g.1) && !groups.iter().any(|g| g.2) {
        groups = (0..copper).map(|n| (vec![n], n == 0, n == 1)).collect();
    }
    let mut of: Vec<Option<Layer>> = (0..copper).map(|n| meant(name(n))).collect();
    let mut inside = 0;
    let mut defs = vec![(Layer::F_CU, String::new())];
    let mut below = String::new();
    for (own, is_top, is_bottom) in &groups {
        let free: Vec<usize> = own.iter().copied().filter(|n| *n < copper && of[*n].is_none()).collect();
        let first = free.iter().copied().find(|n| is_used(*n)).or(free.first().copied());
        let layer = if *is_top {
            Some(Layer::F_CU)
        } else if *is_bottom {
            Some(Layer::B_CU)
        } else if free.iter().any(|n| is_used(*n)) {
            inside += 1;
            Layer::inner(inside)
        } else {
            None
        };
        let Some(layer) = layer else { continue };
        let title = first.map_or("", name).trim().to_owned();
        match layer {
            Layer::F_CU => defs[0].1 = title,
            Layer::B_CU => below = title,
            _ => defs.push((layer, title)),
        }
        free.iter().for_each(|n| of[*n] = Some(layer));
    }
    // An even number of layers is what can be made.
    if inside % 2 == 1
        && let Some(l) = Layer::inner(inside + 1)
    {
        defs.push((l, String::new()));
    }
    defs.push((Layer::B_CU, below));
    let mut all: Vec<Own> = of.into_iter().enumerate().map(|(index, l)| Own { layer: l.unwrap_or(Layer::CMTS), index, name: name(index).to_owned() }).collect();
    if last >= 2 && copper == last - 2 {
        all.push(Own { layer: Layer::B_SILK, index: copper, name: name(copper).to_owned() });
        all.push(Own { layer: Layer::F_SILK, index: copper + 1, name: name(copper + 1).to_owned() });
    }
    let defs = defs.into_iter().map(|(layer, name)| LayerDef { layer, name: Some(name).filter(|n| !n.is_empty()), kind: LayerKind::Signal }).collect();
    Layers { all, defs }
}

impl Layers {
    /// Those of the copper of a layer, by their number.
    pub fn of(&self, layer: Layer) -> impl Iterator<Item = usize> + '_ {
        self.all.iter().filter(move |o| o.layer == layer).map(|o| o.index)
    }
}

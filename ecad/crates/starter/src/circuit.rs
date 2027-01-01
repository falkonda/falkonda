//! A schematic as the program sees it from a pin of its processor: what hangs there, also behind resistors.

use ecad_helper::view::{Chip, Kind, Support, View};
use ecad_roles::NetKind;
use ecad_schematic::{Design, Item, Nets, Node, PinKind, Power};
use std::collections::BTreeMap;

pub struct Circuit<'a> {
    pub design: &'a Design,
    pub nets: &'a Nets,
    pub view: View,
    /// The nets of each part, with its pin there.
    pins: BTreeMap<&'a str, Vec<(usize, &'a Node)>>,
}

/// Something that hangs at a net.
#[derive(Clone, Copy, Debug)]
pub struct Hangs<'a> {
    pub node: &'a Node,
    /// The net where its pin is.
    pub net: usize,
}

/// The letters that a reference begins with.
pub fn letters(reference: &str) -> &str {
    reference.trim_end_matches(|c: char| !c.is_ascii_alphabetic())
}

/// Whether a part only leads out of the board.
pub fn is_plug(reference: &str) -> bool {
    matches!(letters(reference), "J" | "P" | "CN" | "CON" | "X" | "TP" | "H" | "JP")
}

impl<'a> Circuit<'a> {
    pub fn new(design: &'a Design, nets: &'a Nets) -> Circuit<'a> {
        let mut pins: BTreeMap<&str, Vec<(usize, &Node)>> = BTreeMap::new();
        for (n, net) in nets.all.iter().enumerate() {
            for node in &net.nodes {
                pins.entry(node.reference.as_str()).or_default().push((n, node));
            }
        }
        let mut view = View::of(design, nets);
        // A net that is called like a battery but only comes from resistors is measured, and feeds nobody.
        for (n, net) in nets.all.iter().enumerate() {
            let is_power = |(_, item): &(_, Item)| match *item {
                Item::Pin { part, pin } => {
                    let p = &design.parts[part as usize];
                    let lib = design.page(p.sheet).lib(design.symbol(p));
                    let kind = design.pin(p, pin as usize).map(|q| q.kind);
                    lib.is_some_and(|l| l.power != Power::No) || matches!(kind, Some(PinKind::PowerIn | PinKind::PowerOut))
                }
                _ => false,
            };
            if view.kinds[n] == NetKind::Supply && !net.items.iter().any(is_power) {
                view.kinds[n] = NetKind::Signal;
            }
        }
        Circuit { design, nets, view, pins }
    }

    /// The nets of a part with its pins there.
    pub fn of(&self, reference: &str) -> &[(usize, &'a Node)] {
        self.pins.get(reference).map_or(&[], Vec::as_slice)
    }

    pub fn references(&self) -> impl Iterator<Item = &'a str> {
        self.pins.keys().copied()
    }

    pub fn chip(&self, reference: &str) -> Option<&Chip> {
        self.view.chips.iter().find(|c| c.reference == reference)
    }

    pub fn kind(&self, net: usize) -> NetKind {
        self.view.kinds[net]
    }

    /// Value and symbol of a part in capitals.
    pub fn names(&self, reference: &str) -> String {
        let Some(part) = self.design.parts.iter().find(|p| p.reference == reference) else { return String::new() };
        let symbol = self.design.symbol(part);
        let mut out = part.value.clone();
        for field in ["MPN", "Manufacturer Part Number", "Part Number"] {
            if let Some(text) = symbol.field(field) {
                out = format!("{out} {text}");
            }
        }
        format!("{out} {}", symbol.lib_id.rsplit(':').next().unwrap_or("")).to_uppercase()
    }

    pub fn value(&self, reference: &str) -> &'a str {
        self.design.parts.iter().find(|p| p.reference == reference).map_or("", |p| &p.value)
    }

    fn at(&self, net: usize, kind: Kind) -> impl Iterator<Item = (&Support, usize)> {
        let all = self.view.supports.iter().filter(move |s| s.kind == kind && s.nets.contains(&net));
        all.map(move |s| (s, if s.nets[0] == net { s.nets[1] } else { s.nets[0] }))
    }

    /// Resistors at a net, with the net on their other side.
    pub fn resistors(&self, net: usize) -> impl Iterator<Item = (&Support, usize)> {
        self.at(net, Kind::Resistor)
    }

    pub fn lamps(&self, net: usize) -> impl Iterator<Item = (&Support, usize)> {
        self.at(net, Kind::Led)
    }

    pub fn has_crystal(&self, net: usize) -> bool {
        self.at(net, Kind::Crystal).next().is_some() || self.nets.all[net].nodes.iter().any(|n| letters(&n.reference) == "Y")
    }

    /// The signal nets that can be reached over resistors in a row, two at most, with their ohms.
    pub fn around(&self, net: usize) -> Vec<(usize, f64)> {
        let mut out = vec![(net, 0.0)];
        let mut from = 0;
        for _ in 0..2 {
            let to = out.len();
            for k in from..to {
                let (at, ohms) = out[k];
                let next = self.resistors(at).filter(|(_, n)| self.kind(*n) == NetKind::Signal);
                let next: Vec<_> = next.map(|(r, n)| (n, ohms + r.value.unwrap_or(0.0))).collect();
                for (n, ohms) in next {
                    if out.iter().all(|o| o.0 != n) {
                        out.push((n, ohms));
                    }
                }
            }
            from = to;
        }
        out
    }

    /// All pins of other parts at a net and behind its resistors.
    pub fn hangs(&self, net: usize, own: &str) -> Vec<Hangs<'a>> {
        let nodes = |n: usize| self.nets.all[n].nodes.iter().filter(|x| x.reference != own);
        self.around(net).into_iter().flat_map(|(n, _)| nodes(n).map(move |node| Hangs { node, net: n })).collect()
    }

    /// The level at which resistors hold a net while nobody drives it, or that of a supply.
    pub fn level(&self, net: usize) -> Option<bool> {
        match self.kind(net) {
            NetKind::Ground => return Some(false),
            NetKind::Supply => return Some(true),
            NetKind::Signal | NetKind::None => {}
        }
        let to = |kind| {
            let all = self.resistors(net).filter(move |(_, n)| self.kind(*n) == kind);
            all.filter_map(|(r, _)| r.value).reduce(f64::min)
        };
        match (to(NetKind::Supply), to(NetKind::Ground)) {
            (Some(up), Some(down)) => Some(up <= down),
            (Some(_), None) => Some(true),
            (None, Some(_)) => Some(false),
            (None, None) => None,
        }
    }

    /// The factor from the voltage at a net to that before its two resistors, and the net that it is from.
    pub fn divider(&self, net: usize) -> Option<(f64, usize)> {
        let down = self.resistors(net).find(|(_, n)| self.kind(*n) == NetKind::Ground)?.0.value?;
        let (up, from) = self.resistors(net).find(|(_, n)| self.kind(*n) != NetKind::Ground)?;
        // Between a supply and ground it may as well hold a pin, with one of them much larger.
        let up = up.value?;
        (up > 0.0 && down > 0.0).then(|| ((up + down) / down, from))
    }

    /// The name that somebody gave a net, without its page.
    pub fn name(&self, net: usize) -> &str {
        if self.view.names[net].is_empty() { "" } else { self.nets.all[net].name.rsplit('/').next().unwrap_or("") }
    }
}

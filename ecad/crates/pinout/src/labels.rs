//! What stands at each pin.

use ecad_board::{Board, Footprint, NetId, Pad, PadKind};
use ecad_geom::Pt;
use ecad_roles::{NetKind, own_name};
use ecad_sexpr::markup::{level, unescape};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Ground,
    Supply,
    Signal,
    Nothing,
}

impl Kind {
    pub fn color(self) -> [u8; 3] {
        match self {
            Kind::Ground => [0x3a, 0x3f, 0x46],
            Kind::Supply => [0xb9, 0x2b, 0x27],
            Kind::Signal => [0x1f, 0x62, 0xa6],
            Kind::Nothing => [0x74, 0x7b, 0x84],
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Label {
    /// Which footprint of the board.
    pub part: usize,
    /// The plug, with what it is for if its value says so.
    pub title: String,
    pub number: String,
    pub name: String,
    /// The pin of the chip at the other end of the net.
    pub also: Option<String>,
    pub kind: Kind,
    pub pin: Pt,
}

impl Label {
    pub fn in_words(&self) -> String {
        let also = self.also.as_ref().map(|a| format!(", {a}")).unwrap_or_default();
        format!("{}: {}{also}", self.number, self.name)
    }
}

/// The parts that somebody joins wires to: plugs, by their letters or by the library that they are from.
pub fn plugs(board: &Board) -> Vec<String> {
    let is_plug = |f: &&Footprint| {
        let letters = f.reference().trim_end_matches(|c: char| !c.is_ascii_alphabetic()).to_uppercase();
        let library = f.lib_id.to_lowercase();
        let has_nets = f.pads.iter().any(|p| p.net != NetId::NONE);
        has_nets && !letters.is_empty() && (matches!(letters.as_str(), "J" | "P" | "CN" | "CON" | "JP" | "X" | "K") && !library.contains("crystal") && !library.contains("relay") || library.contains("connector") || library.contains("terminalblock"))
    };
    let mut all: Vec<String> = board.footprints.iter().filter(is_plug).map(|f| f.reference().to_owned()).collect();
    all.sort_by_key(|n| (n.trim_end_matches(|c: char| c.is_ascii_digit()).to_owned(), n.len(), n.clone()));
    all.dedup();
    all
}

/// So many pins without a use are only counted.
const MANY_FREE: usize = 10;

/// The labels of these parts, part by part. The error is the name of one that is not on the board.
pub fn labels(board: &Board, parts: &[String]) -> Result<Vec<Label>, String> {
    let mut out = Vec::new();
    for name in parts {
        let part = board.footprints.iter().position(|f| f.reference().eq_ignore_ascii_case(name)).ok_or_else(|| name.clone())?;
        let mut own = of_part(board, part);
        let free = own.iter().filter(|l| l.kind == Kind::Nothing).count();
        // A socket with forty pins of which five are used is easier to read without the rest.
        if free > MANY_FREE && free < own.len() {
            own.retain(|l| l.kind != Kind::Nothing);
            own.iter_mut().for_each(|l| l.title = format!("{}, {free} pins free", l.title));
        }
        out.extend(own);
    }
    Ok(out)
}

/// What the schematic calls the pin. KiCad puts the number of the pad behind it if several share a name.
fn function(board: &Board, pad: &Pad) -> Option<String> {
    let text = board.doc.text(board.doc.arg(board.doc.find(pad.node, "pinfunction")?, 0)?).into_owned();
    let bare = text.strip_suffix(pad.number.as_str()).and_then(|t| t.strip_suffix('_')).unwrap_or(&text);
    // Those that say nothing: no name, the number again, or `Pin_3` as the library calls the pins of plugs.
    (!matches!(bare, "" | "~" | "Pin") && bare != pad.number && !bare.starts_with("Pin_")).then(|| bare.to_owned())
}

fn of_part(board: &Board, part: usize) -> Vec<Label> {
    let f = &board.footprints[part];
    let mut known = HashSet::new();
    let pads = f.pads.iter().filter(|p| p.kind != PadKind::Mechanical && !p.number.is_empty() && p.layers.iter().any(|l| l.is_copper()));
    pads.filter(|p| known.insert(p.number.as_str()))
        .map(|p| {
            let (name, kind) = named(board, part, p.net, function(board, p));
            let also = if kind == Kind::Signal { far_end(board, part, p.net, &name) } else { None };
            Label { part, title: title(f), number: p.number.clone(), name, also, kind, pin: p.position }
        })
        .collect()
}

/// `J3 Programming`. A value that only says what kind of plug it is helps nobody.
fn title(f: &Footprint) -> String {
    let value = f.value().trim();
    let is_kind = value.is_empty() || value == "~" || value.to_lowercase().starts_with("conn") || value.to_lowercase().starts_with("screw_terminal") || value.len() > 24;
    if is_kind { f.reference().to_owned() } else { format!("{} {value}", f.reference()) }
}

fn named(board: &Board, part: usize, net: NetId, function: Option<String>) -> (String, Kind) {
    let full = board.nets.get(net.0 as usize).map_or("", |n| n.as_str());
    let is_alone = || !board.footprints.iter().enumerate().any(|(i, f)| i != part && f.pads.iter().any(|p| p.net == net));
    let clean = unescape(&level(full));
    if net == NetId::NONE || full.is_empty() || clean.starts_with("unconnected-(") {
        return (function.unwrap_or_else(|| "not connected".to_owned()), Kind::Nothing);
    }
    let kind = match NetKind::of_name(&own_name(full).unwrap_or_default()) {
        Some(NetKind::Ground) => Kind::Ground,
        Some(NetKind::Supply) => Kind::Supply,
        _ if is_alone() => Kind::Nothing,
        _ => Kind::Signal,
    };
    if own_name(full).is_some() {
        return (clean.rsplit('/').next().unwrap_or(&clean).to_owned(), kind);
    }
    // `Net-(U1-FB)` is named after a pin of another part, or of this one.
    let inner = clean.split_once('(').and_then(|(_, r)| r.strip_suffix(')')).unwrap_or(&clean);
    let own = board.footprints[part].reference();
    let name = match (function, inner.split_once('-')) {
        (Some(f), _) => f,
        (None, Some((of, pin))) if of != own => format!("{of} {}", pin.trim_start_matches("Pad")),
        // Named after this very pin, so the next part on it says more.
        _ => {
            let others = board.footprints.iter().enumerate().filter(|(i, f)| *i != part && f.pads.iter().any(|p| p.net == net));
            others.map(|(_, f)| f.reference()).min_by_key(|r| (r.len(), *r)).map_or_else(|| "signal".to_owned(), |r| format!("to {r}"))
        }
    };
    (name, kind)
}

/// The pin of the largest chip on the same net, if the name of the net does not say it already.
fn far_end(board: &Board, part: usize, net: NetId, name: &str) -> Option<String> {
    let chips = board.footprints.iter().enumerate().filter(|(i, f)| *i != part && f.pads.len() >= 8 && f.reference().to_uppercase().starts_with(['U', 'I', 'M']));
    let (f, pad) = chips.filter_map(|(_, f)| Some((f, f.pads.iter().find(|p| p.net == net)?))).max_by_key(|(f, _)| f.pads.len())?;
    let function = function(board, pad);
    // `GPIO21/SDA/…`: the first is what it is called, the rest what it can do.
    let function = function.as_deref().and_then(|t| t.split('/').next()).filter(|t| !t.is_empty());
    // Some chips call half of their pins `P`.
    let is_shared = |t: &str| f.pads.iter().any(|p| p.net != net && self::function(board, p).is_some_and(|o| o.split('/').next() == Some(t)));
    let function = function.filter(|t| !is_shared(t));
    let pin = function.map_or_else(|| format!("{} pin {}", f.reference(), pad.number), str::to_owned);
    (!name.to_lowercase().ends_with(&pin.to_lowercase())).then_some(pin)
}

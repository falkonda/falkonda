//! Finds the way from a converter back to what it measures, and makes a small circuit of it.
//!
//! It starts at the pins of the converter and at what it measures against, and goes over resistors, capacitors,
//! coils and beads, through amplifiers from their output to their inputs, and through chips of `gains.txt`. It ends
//! at ground, at voltages that something holds, at sensors, and where wires leave the board.

use super::formula::{Law, Place};
use super::mesh::{Item, Mesh, OPEN};
use crate::element::{Does, End};
use crate::live::{Bit, fit};
use crate::view::View;
use crate::{Bench, State, known, triangle};
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind, PadRef};
use std::collections::HashMap;

/// So many nodes are looked at most. More belong to something else.
const MOST: usize = 160;
/// Above so many pads a supply that nobody seems to make is taken as held all the same.
const WIDE: usize = 12;
/// What the output of a processor resists, in ohms.
const DRIVES: f64 = 30.0;
/// What amplifiers are taken as if nothing tells how fast they are, in hertz.
const SPEED: f64 = 1e6;
/// Resistors up to this many ohms in a path of current are there to measure it.
const SHUNT: f64 = 1.0;
/// So many watts are the most that one of them bears.
pub(crate) const BURNS: f64 = 10.0;

/// What stands for an item of the mesh on the board.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Stands {
    Resistor(u32),
    Capacitor,
    Coil,
    /// An amplifier of a part.
    Amplifier(u32),
    /// A chip by a formula, with the gain that its slopes are.
    Chip(u32),
    /// What holds a net: the element that does so, if it is known.
    Held(NetId, Option<usize>),
    /// A pin of a processor that holds a part of the circuit at a supply.
    Driven(u32),
    /// Resistors inside of chips.
    Inside(u32),
    Outside,
}

/// An input of an amplifier or chip in the path: a small current flows into it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Gate {
    pub part: u32,
    pub node: usize,
    /// Whether it is the plus input.
    pub is_plus: bool,
    /// The item that it belongs to.
    pub item: usize,
}

/// Something that the circuit may be there to measure.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Start {
    /// A chip that feels something, with the item that stands for it.
    Feels(u32, usize),
    /// A resistor that changes with warmth or light, by its item.
    Changes(u32, usize),
    /// A small resistor whose current counts.
    Shunt(u32, usize),
    /// A pad where wires leave the board.
    Pad(PadRef),
}

/// The circuit around a converter.
#[derive(Clone, Default, Debug)]
pub(crate) struct Path {
    pub mesh: Mesh,
    /// For each item.
    pub stands: Vec<Stands>,
    pub gates: Vec<Gate>,
    pub starts: Vec<Start>,
    nodes: HashMap<String, usize>,
    /// The net of each node, if it has one.
    pub nets: Vec<Option<NetId>>,
    /// Outputs with the supplies that they stay between, as nodes or volts: item, output, low, high.
    pub limits: Vec<(usize, usize, f64, f64)>,
    /// The supplies that amplifiers and chips by formulas run from, by their items.
    pub feeds: Vec<(usize, NetId)>,
    /// Parts on the way whose work isn't followed.
    pub unread: Vec<u32>,
    /// The supply that is measured itself.
    pub measured: Option<NetId>,
    /// Diodes that hang on the way.
    pub diodes: Vec<(u32, usize)>,
}

struct Finder<'a, 'b> {
    bench: &'a Bench<'b>,
    view: View<'a>,
    state: &'a State,
    /// Elements that currents go through, by their nodes.
    at: HashMap<String, Vec<usize>>,
    used: Vec<bool>,
    waiting: Vec<String>,
    pads: HashMap<String, NetId>,
    /// Chips that are in the mesh already, by part and place.
    done: Vec<(u32, usize)>,
    path: Path,
    /// The converter itself.
    own: u32,
    /// Its pins, whose nets are never held by themselves.
    never: Vec<NetId>,
}

/// What holds a net at its voltage, if anything does.
fn holder(bench: &Bench, view: &View, net: NetId) -> Option<usize> {
    let is_it = |end: &End| end.net(view) == Some(net);
    bench.elements.iter().position(|e| match e.does {
        Does::Linear { .. } | Does::Switching { .. } => is_it(&e.ends[1]),
        Does::Source { .. } | Does::Shunt { .. } => is_it(&e.ends[0]) && view.kind_of(e.ends[0]) != Some(NetKind::Ground),
        Does::Charger { .. } => is_it(&e.ends[1]),
        _ => false,
    })
}

impl View<'_> {
    fn kind_of(&self, end: End) -> Option<NetKind> {
        end.net(self).map(|n| self.roles.kind(n))
    }
}

pub(crate) fn is_changing(view: &View, part: u32) -> Option<Changes> {
    if part as usize >= view.roles.parts.len() || view.part_kind(part) != Kind::Resistor {
        return None;
    }
    let about = view.about(part);
    let reference = view.part(part).reference.to_uppercase();
    let has = |all: &[&str]| all.iter().any(|w| about.contains(w));
    if has(&["PT1000", "PT100", "RTD"]) {
        return Some(Changes::Platinum(if about.contains("PT1000") { 1000.0 } else { 100.0 }));
    }
    if has(&["LDR", "PHOTORES", "GL55", "VT90"]) {
        return Some(Changes::Light);
    }
    let is_ntc = has(&["NTC", "THERMIST", "NCP15", "NCP18", "NCU15", "NCU18", "B57", "B5783", "NTCG", "ERTJ", "MF52", "MF58", "CMFB", "SDNT"]) || reference.starts_with("TH") || reference.starts_with("RT") && reference[2..].starts_with(|c: char| c.is_ascii_digit());
    is_ntc.then_some(Changes::Warmth)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Changes {
    /// By its B value.
    Warmth,
    /// With so many ohms at 0 °C.
    Platinum(f64),
    Light,
}

impl Path {
    /// The circuit around these pads.
    pub fn find(bench: &Bench, state: &State, own: u32, pads: &[PadRef]) -> Path {
        let view = bench.view();
        let none = HashMap::new();
        let mut at: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, e) in bench.elements.iter().enumerate() {
            if matches!(e.does, Does::Resistor { .. } | Does::Switch { .. } | Does::Capacitor { .. } | Does::Coil { .. } | Does::Diode(_) | Does::Bipolar { .. } | Does::Field { .. }) {
                let mut all: Vec<String> = e.ends.iter().map(|end| end.node(&view, &none)).collect();
                all.sort();
                all.dedup();
                all.into_iter().filter(|n| n != "0").for_each(|n| at.entry(n).or_default().push(i));
            }
        }
        let path = Path { mesh: Mesh { nodes: 1, items: Vec::new() }, nets: vec![None], ..Path::default() };
        let used = vec![false; bench.elements.len()];
        let mut f = Finder { bench, view, state, at, used, waiting: Vec::new(), pads: HashMap::new(), done: Vec::new(), path, own, never: pads.iter().map(|r| view.net(*r)).collect() };
        pads.iter().for_each(|r| _ = f.node(End::Pad(*r)));
        while let Some(next) = f.waiting.pop() {
            if f.path.mesh.nodes > MOST {
                break;
            }
            f.follow(&next);
        }
        f.path
    }

    /// The node of a pad, if the path gets there.
    pub fn at(&self, view: &View, r: PadRef) -> Option<usize> {
        if view.kind(r) == NetKind::Ground {
            return Some(0);
        }
        self.nodes.get(&End::Pad(r).node(view, &HashMap::new())).copied()
    }

    pub fn add(&mut self, item: Item, stands: Stands) -> usize {
        self.stands.push(stands);
        self.mesh.add(item)
    }

    /// A node that is on no net.
    pub fn inside(&mut self) -> usize {
        self.nets.push(None);
        self.mesh.node()
    }
}

impl Finder<'_, '_> {
    /// The node where an end is, which is looked at later if it is new.
    fn node(&mut self, end: End) -> usize {
        let name = end.node(&self.view, &HashMap::new());
        if name == "0" {
            return 0;
        }
        if let Some(n) = self.path.nodes.get(&name) {
            return *n;
        }
        let n = self.path.mesh.node();
        let net = end.net(&self.view);
        self.path.nets.push(net);
        self.path.nodes.insert(name.clone(), n);
        if let Some(net) = net {
            self.pads.insert(name.clone(), net);
        }
        self.waiting.push(name);
        n
    }

    fn volts(&self, net: NetId) -> f64 {
        let seen = self.state.volts[net.0 as usize];
        let told = self.bench.rails.volts(net);
        if seen.abs() > 0.05 { seen } else { told.unwrap_or(seen) }
    }

    /// Whether the way ends at a net because something holds it.
    fn held(&self, name: &str, net: NetId) -> Option<Option<usize>> {
        let holder = holder(self.bench, &self.view, net);
        // What comes in from outside is only a supply if other parts live from it, or else it is measured.
        let is_source = |i: usize| matches!(self.bench.elements[i].does, Does::Source { .. });
        if let Some(i) = holder.filter(|&i| !is_source(i) || !self.never.contains(&net)) {
            return Some(Some(i));
        }
        if self.view.roles.kind(net) != NetKind::Supply {
            return None;
        }
        // One behind a resistor or bead gets its voltage from there.
        let none = HashMap::new();
        let leads = |i: &usize| {
            let e = &self.bench.elements[*i];
            let is_way = match e.does {
                Does::Resistor { ohms } => ohms < 1e4,
                Does::Coil { .. } | Does::Switch { .. } => true,
                _ => false,
            };
            is_way && e.ends.iter().any(|end| end.node(&self.view, &none) != name && end.net(&self.view).is_some_and(|n| self.view.roles.kind(n) == NetKind::Supply))
        };
        let is_led = self.at.get(name).is_some_and(|all| all.iter().any(leads));
        (!is_led || self.view.on(net).len() > WIDE && !self.never.contains(&net)).then_some(None)
    }

    fn follow(&mut self, name: &str) {
        let own = self.path.nodes[name];
        let net = self.pads.get(name).copied();
        if let Some((net, held)) = net.and_then(|n| Some((n, self.held(name, n)?))) {
            let volts = self.volts(net);
            self.path.add(Item::Volts { ends: [own, 0], volts }, Stands::Held(net, held));
            return;
        }
        for i in self.at.get(name).cloned().unwrap_or_default() {
            self.element(i);
        }
        for r in net.map_or(&[][..], |n| self.view.on(n)).to_vec() {
            self.pad(r, own);
        }
    }

    fn element(&mut self, i: usize) {
        if std::mem::replace(&mut self.used[i], true) {
            return;
        }
        let e = &self.bench.elements[i];
        let part = e.part;
        match e.does {
            Does::Resistor { ohms } | Does::Switch { ohms } => {
                let ends = [self.node(e.ends[0]), self.node(e.ends[1])];
                if ends[0] == ends[1] {
                    return;
                }
                let item = self.path.add(Item::Ohms { ends, ohms: ohms.max(1e-6) }, Stands::Resistor(part));
                if is_changing(&self.view, part).is_some() {
                    self.path.starts.push(Start::Changes(part, item));
                } else if ohms <= SHUNT && ohms > 2e-5 && (part as usize) < self.view.roles.parts.len() && self.view.part_kind(part) == Kind::Resistor {
                    self.path.starts.push(Start::Shunt(part, item));
                }
            }
            Does::Capacitor { farads } => {
                // Nothing at rest goes through it, so what is behind one only counts if something else leads there.
                let none = HashMap::new();
                let known = |end: End| {
                    let name = end.node(&self.view, &none);
                    if name == "0" { Some(0) } else { self.path.nodes.get(&name).copied() }
                };
                let held = |end: End| end.net(&self.view).is_some_and(|n| self.view.roles.kind(n) == NetKind::Supply);
                match [known(e.ends[0]), known(e.ends[1])] {
                    [Some(a), Some(b)] if a != b => _ = self.path.add(Item::Farads { ends: [a, b], farads }, Stands::Capacitor),
                    [Some(a), None] if held(e.ends[1]) => _ = self.path.add(Item::Farads { ends: [a, 0], farads }, Stands::Capacitor),
                    [None, Some(b)] if held(e.ends[0]) => _ = self.path.add(Item::Farads { ends: [b, 0], farads }, Stands::Capacitor),
                    // Looked at again once the other side is there.
                    _ => self.used[i] = false,
                }
            }
            Does::Coil { henries, ohms } => {
                let ends = [self.node(e.ends[0]), self.node(e.ends[1])];
                if ends[0] != ends[1] {
                    self.path.add(Item::Henries { ends, henries, ohms: ohms.max(1e-6) }, Stands::Coil);
                }
            }
            Does::Diode(_) => {
                let none = HashMap::new();
                let node = e.ends.iter().find_map(|end| self.path.nodes.get(&end.node(&self.view, &none)).copied());
                self.path.diodes.extend(node.map(|n| (part, n)));
            }
            _ => self.miss(part),
        }
    }

    fn miss(&mut self, part: u32) {
        if part != self.own && !self.path.unread.contains(&part) {
            self.path.unread.push(part);
        }
    }

    /// Something may come in here whose own work isn't followed.
    fn begins(&mut self, r: PadRef) {
        let is_known = self.path.starts.iter().any(|s| matches!(s, Start::Pad(o) if o.part == r.part && self.view.net(*o) == self.view.net(r)));
        if !is_known {
            self.path.starts.push(Start::Pad(r));
        }
    }

    fn pad(&mut self, r: PadRef, own: usize) {
        let part = r.part;
        if part == self.own || self.view.is_absent(part) && !self.view.is_entry(part) {
            return;
        }
        let kind = self.view.part_kind(part);
        if self.view.processor(part).is_some() {
            // It holds the far end of a divider that is only on while it measures.
            let has_way = self.at.get(&End::Pad(r).node(&self.view, &HashMap::new())).is_some_and(|all| !all.is_empty());
            if has_way && !self.never.contains(&self.view.net(r)) {
                self.driven(part, own);
            }
            return;
        }
        match kind {
            Kind::Chip | Kind::Regulator => self.chip(part, r, own),
            Kind::Connector | Kind::TestPoint | Kind::Battery => {
                self.begins(r);
            }
            Kind::Transistor | Kind::Relay | Kind::Transformer => {
                self.miss(part);
                let pin = self.view.pin(r);
                if !pin.starts_with(['G', 'B']) {
                    self.begins(r);
                }
            }
            _ => {}
        }
    }

    fn driven(&mut self, part: u32, own: usize) {
        if self.done.contains(&(part, own)) {
            return;
        }
        self.done.push((part, own));
        let supply = self.view.pads(part).find(|r| self.view.kind(*r) == NetKind::Supply);
        let Some(supply) = supply else { return };
        let volts = self.node(End::Pad(supply));
        self.path.add(Item::Ohms { ends: [volts, own], ohms: DRIVES }, Stands::Driven(part));
    }

    fn chip(&mut self, part: u32, r: PadRef, own: usize) {
        let pads = self.view.by_number(part);
        let Some(place) = pads.iter().position(|p| self.view.net(*p) == self.view.net(r)) else { return };
        let net = self.view.net(r);
        let view = self.view;
        let on = |k: usize| view.net(pads[k]) == net;
        if let Some(own) = triangle::of(&self.view, part) {
            let high = self.volts(self.view.net(pads[own.high]));
            let low = self.volts(self.view.net(pads[own.low]));
            for (k, [plus, minus, out]) in own.places.iter().copied().enumerate() {
                if own.is_comparator || !on(out) || self.done.contains(&(part, k)) {
                    continue;
                }
                self.done.push((part, k));
                let ends = [plus, minus, out].map(|p| self.node(End::Pad(pads[p])));
                let figures = super::figures::Figures::of(&self.view, part);
                let speed = figures.number("gbw").or_else(|| ecad_roles::amps::find(&self.view.names(part)).map(|a| a.speed)).unwrap_or(SPEED);
                if let Some(farads) = figures.number("cin") {
                    for end in &ends[..2] {
                        self.path.add(Item::Farads { ends: [*end, 0], farads }, Stands::Capacitor);
                    }
                }
                let item = self.path.add(Item::Amplifier { ends, gain: OPEN, speed, offset: 0.0 }, Stands::Amplifier(part));
                let (above, below) = ecad_roles::amps::find(&self.view.names(part)).map_or((0.0, 0.0), |a| (a.above, a.below));
                self.path.limits.push((item, ends[2], low + below, high - above));
                self.path.feeds.push((item, self.view.net(pads[own.high])));
                self.path.gates.push(Gate { part, node: ends[0], is_plus: true, item });
                self.path.gates.push(Gate { part, node: ends[1], is_plus: false, item });
            }
            return;
        }
        if let Some(fit) = fit(&self.view, part) {
            return self.formulas(part, &fit, &pads, place);
        }
        let is_quiet = crate::view::is_supply_pin(&self.view.pin(r)) || known::reference(&self.view.names(part)).is_some();
        if !is_quiet && own != 0 {
            self.miss(part);
            self.begins(r);
        }
    }

    fn formulas(&mut self, part: u32, fit: &crate::live::Fit, pads: &[PadRef], place: usize) {
        let view = self.view;
        let net = view.net(pads[place]);
        let on = |view: &View, k: usize| view.net(pads[k]) == net;
        let low_of = |view: &View, k: Option<usize>| k.filter(|k| view.kind(pads[*k]) != NetKind::Ground);
        // Meters are resistors whose voltage is looked at.
        let plain = |view: &View, all: &[Bit], low: Option<usize>| -> Vec<Bit> {
            let text = |t: &str| Bit::Text(t.to_owned());
            let low = low_of(view, low);
            let one = |b: &Bit| match b {
                Bit::Meter(k) => {
                    let ([a, b], ohms) = fit.meters[*k];
                    vec![text("(("), Bit::Pin(a), text("-"), Bit::Pin(b), Bit::Text(format!(")/{ohms:e})"))]
                }
                Bit::Pin(p) => match low {
                    Some(low) => vec![text("("), Bit::Pin(*p), text("-"), Bit::Pin(low), text(")")],
                    None => vec![b.clone()],
                },
                _ => vec![b.clone()],
            };
            all.iter().flat_map(one).collect()
        };
        for give in fit.gives.iter().filter(|g| on(&view, g.pin)) {
            if self.done.contains(&(part, give.pin)) {
                continue;
            }
            // Two outputs may hang on each other, as those around a resistor for the gain.
            let all = self.linked(fit, give.pin, pads);
            for &k in &all {
                self.done.push((part, fit.gives[k].pin));
            }
            let base = self.path.mesh.items.len();
            let number = |pin: usize| all.iter().position(|k| fit.gives[*k].pin == pin).map(|p| base + p);
            for &k in &all {
                let give = &fit.gives[k];
                let bits = plain(&self.view, &give.formula, give.span.low);
                let used: Vec<usize> = bits.iter().filter_map(|b| if let Bit::Pin(p) = b { Some(*p) } else { None }).chain(give.span.high).collect();
                let nodes: HashMap<usize, usize> = used.into_iter().map(|p| (p, self.node(End::Pad(pads[p])))).collect();
                let feel = fit.feel.map(|f| f.value);
                let see = |b: &Bit| match b {
                    Bit::Pin(p) => Some(Ok(Place::Node(*nodes.get(p)?))),
                    Bit::High => Some(Ok(Place::Node(*nodes.get(&give.span.high?)?))),
                    Bit::Amps(p) => Some(number(*p).map(Place::Amps).ok_or(0.0)),
                    Bit::Feel => Some(Err(feel?)),
                    _ => None,
                };
                let out = self.node(End::Pad(pads[give.pin]));
                let low = low_of(&self.view, give.span.low).map_or(0, |k| self.node(End::Pad(pads[k])));
                let Some(law) = Law::new(&bits, see) else {
                    self.miss(part);
                    // Its place is kept, as the others count on it.
                    self.path.add(Item::Ohms { ends: [out, 0], ohms: 1e12 }, Stands::Inside(part));
                    continue;
                };
                let feels = law.feels();
                let item = self.path.add(Item::Law { out, low, law, late: give.stage.late, offset: 0.0 }, Stands::Chip(part));
                if feels {
                    self.path.starts.push(Start::Feels(part, item));
                }
                let volts = |k: Option<usize>| k.map_or(0.0, |k| self.volts(self.view.net(pads[k])));
                let (low, high) = (volts(give.span.low), volts(give.span.high));
                self.path.limits.push((item, out, low, high));
                if let Some(high) = give.span.high {
                    self.path.feeds.push((item, self.view.net(pads[high])));
                }
                let inputs: Vec<(usize, bool)> = give.formula.iter().filter_map(|b| if let Bit::Pin(p) = b { Some(*p) } else { None })
                    .filter_map(|p| match self.view.pin(pads[p]) {
                        n if n.contains('+') || n.contains("INP") => Some((p, true)),
                        n if n.contains('-') || n.contains("INN") || n.contains("INM") => Some((p, false)),
                        _ => None,
                    }).collect();
                for (p, is_plus) in inputs {
                    let node = self.node(End::Pad(pads[p]));
                    if !self.path.gates.iter().any(|g| g.part == part && g.node == node) {
                        self.path.gates.push(Gate { part, node, is_plus, item });
                    }
                }
            }
        }
        let is_first = !self.done.contains(&(part, usize::MAX));
        for (ends, formula) in fit.flows.iter().filter(|f| is_first && f.0.iter().any(|p| on(&view, *p))) {
            let bits = plain(&self.view, formula, fit.on.and_then(|o| o.0.low));
            let used: Vec<usize> = bits.iter().filter_map(|b| if let Bit::Pin(p) = b { Some(*p) } else { None }).collect();
            let nodes: HashMap<usize, usize> = used.into_iter().map(|p| (p, self.node(End::Pad(pads[p])))).collect();
            let feel = fit.feel.map(|f| f.value);
            let see = |b: &Bit| match b {
                Bit::Pin(p) => Some(Ok(Place::Node(*nodes.get(p)?))),
                Bit::Feel => Some(Err(feel?)),
                _ => None,
            };
            let ends = ends.map(|p| self.node(End::Pad(pads[p])));
            let Some(law) = Law::new(&bits, see) else {
                self.miss(part);
                continue;
            };
            let feels = law.feels();
            let item = self.path.add(Item::Flow { ends, law, offset: 0.0 }, Stands::Chip(part));
            if feels {
                self.path.starts.push(Start::Feels(part, item));
            }
            self.done.push((part, usize::MAX));
        }
        for &(from, to, ohms) in fit.ties.iter().filter(|t| on(&view, t.0) || t.1.is_some_and(|t| on(&view, t))) {
            let key = (part, 1000 + from * 100 + to.unwrap_or(99));
            if self.done.contains(&key) {
                continue;
            }
            self.done.push(key);
            let ends = [self.node(End::Pad(pads[from])), to.map_or(0, |t| self.node(End::Pad(pads[t])))];
            if ends[0] != ends[1] {
                self.path.add(Item::Ohms { ends, ohms }, Stands::Inside(part));
            }
        }
        if let Some((_, [times, _, ohms])) = fit.makes.iter().find(|m| on(&view, m.0)).copied()
            && !self.done.contains(&(part, 900 + place))
            && let Some(high) = fit.on.and_then(|o| o.0.high)
        {
            self.done.push((part, 900 + place));
            let high = self.node(End::Pad(pads[high]));
            let out = self.node(End::Pad(pads[place]));
            let inside = self.path.inside();
            let see = |_: &Bit| Some(Ok(Place::Node(high)));
            if let Some(law) = Law::new(&[Bit::Text(format!("{times:e}*")), Bit::High], see) {
                self.path.add(Item::Law { out: inside, low: 0, law, late: 0.0, offset: 0.0 }, Stands::Chip(part));
                self.path.add(Item::Ohms { ends: [inside, out], ohms: ohms.max(1e-3) }, Stands::Inside(part));
            }
        }
    }

    /// The outputs of a chip whose currents count for one of them, itself first.
    fn linked(&self, fit: &crate::live::Fit, pin: usize, pads: &[PadRef]) -> Vec<usize> {
        let same = |a: usize, b: usize| a == b || self.view.net(pads[a]) == self.view.net(pads[b]) && self.view.net(pads[a]) != NetId::NONE;
        let of = |pin: usize| fit.gives.iter().position(|g| same(g.pin, pin));
        let mut all: Vec<usize> = of(pin).into_iter().collect();
        let mut k = 0;
        while k < all.len() {
            for bit in &fit.gives[all[k]].formula {
                if let Bit::Amps(p) = bit
                    && let Some(next) = fit.gives.iter().position(|g| g.pin == *p)
                {
                    // The one on the other side of its resistor as well.
                    let both = fit.gives.iter().enumerate().filter(|(i, g)| *i == next || g.formula.iter().all(|b| !matches!(b, Bit::Amps(_))));
                    for (i, _) in both {
                        if !all.contains(&i) {
                            all.push(i);
                        }
                    }
                }
            }
            k += 1;
        }
        all
    }
}

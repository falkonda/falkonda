//! The circuit that a spark sees: what is joined to the place where it goes in, a few parts deep, with the
//! copper between them.

use super::circuit::{Bend, Joined, NEVER, Piece, joined};
use super::clamp::{self, Bears};
use crate::capacitor::{make, told};
use crate::element::{Curve, Does, End};
use crate::noise::bead;
use crate::stand::RESISTORS;
use crate::view::View;
use crate::{Bench, State};
use ecad_board::NetId;
use ecad_copper::{Grounds, Picture};
use ecad_geom::MM;
use ecad_roles::names::{has, is_schottky, zener_volts};
use ecad_roles::{Kind, NetKind, PadRef};
use std::collections::{HashMap, HashSet, VecDeque};

/// So many nets are followed from the place where a spark goes in.
const NETS: usize = 12;
const DEEP: u8 = 4;
/// So many parts of a net are looked at, the nearest first.
const PARTS: usize = 14;
/// At least so many of them are chips, if there are any.
const CHIPS: usize = 3;
/// Behind more ohms than this, nothing gets hurt.
const FAR: f64 = 1e5;
/// Coils that are larger than this carry nothing that counts, if there is another way.
const LARGE: f64 = 300e-9;
/// Copper that isn't laid yet, for each millimetre as the bird flies.
const UNLAID: f64 = 0.8e-9;
/// Where a spark jumps over a small resistor, in volts, and what it then resists.
const JUMPS: Bend = (2000.0, 5.0);
/// What is left of a bead while amperes go through it.
const BEAD: f64 = 0.1;

/// The copper between the parts of a net.
#[derive(Clone, Debug, Default)]
pub(crate) struct Wires {
    pub parts: Vec<u32>,
    /// Between two of them, by their places: henries and ohms.
    pub coils: Vec<(usize, usize, f64, f64)>,
    /// Whether some of it isn't laid.
    pub is_open: bool,
}

/// A chip or transistor that a spark may reach.
#[derive(Clone, Debug)]
pub(crate) struct Victim {
    pub pad: PadRef,
    pub node: String,
    pub bears: Bears,
}

/// A protection that is there.
#[derive(Clone, Debug)]
pub(crate) struct Guarding {
    pub part: u32,
    pub net: NetId,
    /// Its place among the pieces.
    pub piece: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Zone {
    pub pieces: Vec<Joined>,
    pub victims: Vec<Victim>,
    pub guards: Vec<Guarding>,
    /// Where the spark goes in.
    pub start: String,
}

/// What all sparks of a board need to know.
pub(crate) struct Ground<'b, 'a> {
    pub bench: &'b Bench<'a>,
    pub view: View<'b>,
    pub rest: &'b State,
    picture: Picture<'a>,
    pub grounds: Grounds,
    /// The elements at each net.
    at: HashMap<NetId, Vec<usize>>,
}

/// Whether a net is the case of the board or of a plug, which a spark leaves through.
pub(crate) fn is_case(view: &View, net: NetId) -> bool {
    let name = view.net_name(net).rsplit('/').next().unwrap_or("").to_uppercase();
    view.roles.kind(net) == NetKind::Ground
        || view.is_low(net)
        || ["SHIELD", "CHASSIS", "EARTH", "SHLD"].iter().any(|w| name.contains(w))
}

/// Whether a part that looks like a chip is one. Tubes don't mind sparks.
fn is_chip(view: &View, part: u32) -> bool {
    let lib = view.footprint(part).lib_id.to_uppercase();
    !has(&view.about(part), &RESISTORS) && !view.is_plug(part) && !["VALVE", "TUBE"].iter().any(|w| lib.starts_with(w))
}

pub(crate) fn node(net: NetId, part: u32) -> String {
    format!("n{}p{part}", net.0)
}

/// The middle of the pads of a part on a net, in millimetres.
pub(crate) fn middle(view: &View, net: NetId, part: u32) -> (f64, f64) {
    let f = view.footprint(part);
    let own: Vec<_> = view.on(net).iter().filter(|r| r.part == part).filter_map(|r| f.pads.get(r.pad as usize)).collect();
    let mm = |v: f64| v / own.len().max(1) as f64 / f64::from(MM);
    (mm(own.iter().map(|p| f64::from(p.position.x)).sum()), mm(own.iter().map(|p| f64::from(p.position.y)).sum()))
}

/// How far two parts are apart on a net, in millimetres.
pub(crate) fn apart(view: &View, net: NetId, a: u32, b: u32) -> f64 {
    let (a, b) = (middle(view, net, a), middle(view, net, b));
    (a.0 - b.0).hypot(a.1 - b.1)
}

impl<'b, 'a> Ground<'b, 'a> {
    pub fn new(bench: &'b Bench<'a>, rest: &'b State) -> Ground<'b, 'a> {
        let view = bench.view();
        let picture = Picture::new(bench.board);
        let nets: Vec<NetId> =
            (0..view.board.nets.len() as u32).map(NetId).filter(|&n| view.roles.kind(n) == NetKind::Ground).collect();
        let grounds = picture.grounds(&nets);
        let mut at: HashMap<NetId, Vec<usize>> = HashMap::new();
        for (i, e) in bench.elements.iter().enumerate() {
            let mut own: Vec<NetId> = e.ends.iter().filter_map(|end| end.net(&view)).collect();
            own.sort_unstable();
            own.dedup();
            for net in own {
                at.entry(net).or_default().push(i);
            }
        }
        Ground { bench, view, rest, picture, grounds, at }
    }

    pub fn volts(&self, net: NetId) -> f64 {
        self.rest.volts.get(net.0 as usize).copied().unwrap_or(0.0)
    }

    pub fn elements(&self, net: NetId) -> impl Iterator<Item = usize> + '_ {
        self.at.get(&net).into_iter().flatten().copied()
    }

    /// The parts of a net that count, from the place where a spark comes in on.
    fn parts(&self, net: NetId, from: u32) -> Vec<u32> {
        let view = &self.view;
        let mut all: Vec<u32> = view.on(net).iter().map(|r| r.part).collect();
        all.sort_unstable();
        all.dedup();
        all.retain(|&p| {
            let kind = view.part_kind(p);
            p == from || !view.is_absent(p) && !matches!(kind, Kind::TestPoint | Kind::MountingHole | Kind::Fiducial | Kind::Graphic)
        });
        let is_chip = |p: u32| matches!(view.part_kind(p), Kind::Chip | Kind::Regulator | Kind::Transistor);
        all.sort_by_key(|&p| (p != from, (apart(view, net, from, p) * 1000.0) as i64));
        // On a supply, the nearest chips would get lost among all its capacitors.
        let first: Vec<u32> = all.iter().copied().filter(|&p| is_chip(p)).take(CHIPS).collect();
        let is_first = |p: u32| p == from || view.part_kind(p) == Kind::Protection || first.contains(&p);
        all.sort_by_key(|&p| (p != from, !is_first(p)));
        all.truncate(PARTS);
        all
    }

    /// The copper of a net as coils between its parts. The first of them is the one that a spark comes from.
    pub fn wires(&self, net: NetId, from: u32) -> Wires {
        let view = &self.view;
        let parts = self.parts(net, from);
        let own = |part: u32| -> Vec<PadRef> { view.on(net).iter().filter(|r| r.part == part).copied().collect() };
        let low = |part: u32| -> Vec<PadRef> {
            // The gun and the plug have their own way back.
            let has_low = part != from && !view.is_entry(part);
            view.pads(part).filter(|&r| has_low && view.kind(r) == NetKind::Ground).collect()
        };
        let places: Vec<_> = parts.iter().map(|&p| (own(p), low(p))).collect();
        let loops = self.picture.loops(&self.grounds, net, &places);
        let mut coils = Vec::new();
        let count = parts.len();
        let mut reached = vec![false; count];
        reached[0] = true;
        if let Some(loops) = &loops {
            let growth = |i: usize, j: usize| loops.growth[i * loops.count + j].abs();
            // What is reached from the first one.
            for i in 1..count {
                reached[i] = (0..count).any(|j| j != i && growth(i, j) > 0.0) && growth(0, 0) > 0.0;
            }
            for i in 0..count {
                let best = (0..count).filter(|j| *j != i).map(|j| growth(i, j)).fold(0.0, f64::max);
                for j in i + 1..count {
                    let one = growth(i, j);
                    if one > 1.0 / LARGE || one > 0.0 && one >= 0.5 * best {
                        coils.push((i, j, 1.0 / one, loops.ratio / one));
                    }
                }
            }
        }
        for i in (1..count).filter(|i| !reached[*i]) {
            let henries = UNLAID * apart(view, net, from, parts[i]).max(0.5);
            coils.push((0, i, henries, 0.02));
        }
        Wires { is_open: reached.contains(&false), parts, coils }
    }

    /// A supply that a spark only gets to through something else: all its capacitors, and what holds it.
    fn supply(&self, net: NetId, pieces: &mut Vec<Joined>) -> String {
        let name = format!("s{}", net.0);
        let volts = self.volts(net);
        let mut farads = 0.0;
        let mut count = 0.0;
        for i in self.elements(net) {
            let e = &self.bench.elements[i];
            let Does::Capacitor { farads: own } = e.does else { continue };
            let is_low = e.ends.iter().any(|end| end.net(&self.view).is_some_and(|n| is_case(&self.view, n)));
            if is_low {
                farads += own * make(&self.view, e.part, own).left(volts);
                count += 1.0;
            }
        }
        if farads > 0.0 {
            let piece = Piece::Capacitor(farads, crate::capacitor::Make::Steady, 0.03 / count, 1.5e-9 / count);
            pieces.push(joined(piece, &name, "0"));
        }
        pieces.push(joined(Piece::Hold(volts, 10.0), &name, "0"));
        name
    }

    /// The circuit around a place where a spark goes in.
    pub fn zone(&self, part: u32, entry: NetId) -> Zone {
        let view = &self.view;
        let mut zone = Zone { pieces: Vec::new(), victims: Vec::new(), guards: Vec::new(), start: node(entry, part) };
        let is_supply = |net: NetId| view.roles.kind(net) == NetKind::Supply;
        // Which nets are followed, from which part on, and how deep they are.
        let mut nets: Vec<(NetId, u32)> = vec![(entry, part)];
        let mut waits = VecDeque::from([(entry, 0)]);
        while let Some((net, deep)) = waits.pop_front() {
            for i in self.elements(net) {
                let e = &self.bench.elements[i];
                if deep == DEEP || nets.len() >= NETS || !self.is_way(i) {
                    continue;
                }
                // From a supply on, only what lets much through.
                let is_wide = match e.does {
                    Does::Resistor { ohms } => ohms <= if is_supply(net) { 1.0 } else { FAR },
                    Does::Capacitor { .. } => !is_supply(net),
                    _ => true,
                };
                for other in e.ends.iter().filter_map(|end| end.net(view)) {
                    let is_new = !is_case(view, other) && nets.iter().all(|n| n.0 != other);
                    if is_wide && is_new && (!is_supply(other) || is_supply(net)) {
                        nets.push((other, e.part));
                        waits.push_back((other, deep + 1));
                    }
                }
            }
        }
        let wires: HashMap<NetId, Wires> = nets.iter().map(|&(net, from)| (net, self.wires(net, from))).collect();
        for (net, own) in &nets.iter().map(|n| (n.0, &wires[&n.0])).collect::<Vec<_>>() {
            for &(a, b, henries, ohms) in &own.coils {
                let at = |i: usize| node(*net, own.parts[i]);
                zone.pieces.push(joined(Piece::Coil(henries.max(1e-11), ohms.max(1e-3)), at(a), at(b)));
            }
            zone.pieces.push(joined(Piece::Hold(self.volts(*net), 1e5), node(*net, own.parts[0]), "0"));
        }
        // Everything else ends at supplies or ground.
        let mut supplies: HashMap<NetId, String> = HashMap::new();
        let mut done: HashSet<usize> = HashSet::new();
        let place = |net: NetId, part: u32| wires.get(&net).filter(|w| w.parts.contains(&part)).map(|_| node(net, part));
        let mut pieces = Vec::new();
        let mut at = |net: NetId, part: u32, pieces: &mut Vec<Joined>| -> Option<String> {
            if is_case(view, net) {
                return Some("0".to_owned());
            }
            if wires.contains_key(&net) {
                return place(net, part);
            }
            is_supply(net).then(|| supplies.entry(net).or_insert_with(|| self.supply(net, pieces)).clone())
        };
        for &(net, _) in &nets {
            for i in self.elements(net).filter(|&i| self.is_way(i)) {
                if !done.insert(i) {
                    continue;
                }
                let e = &self.bench.elements[i];
                let mut end = |k: usize| match e.ends[k] {
                    End::Ground => Some("0".to_owned()),
                    other => at(other.net(view)?, e.part, &mut pieces),
                };
                let (Some(a), Some(b)) = (end(0), end(1)) else { continue };
                if a != b {
                    zone.pieces.push(joined(self.piece(i), a, b));
                    if matches!(e.does, Does::Resistor { ohms } if ohms > 10.0) {
                        let Joined { from, to, .. } = zone.pieces[zone.pieces.len() - 1].clone();
                        zone.pieces.push(joined(Piece::Clamp { up: JUMPS, down: JUMPS }, from, to));
                    }
                }
            }
            for &other in &wires[&net].parts {
                let own = node(net, other);
                match view.part_kind(other) {
                    Kind::Protection => {
                        let has_low = view.pads(other).any(|r| is_case(view, view.net(r)) && view.net(r) != NetId::NONE);
                        if has_low {
                            let (up, down) = clamp::protection(view, other);
                            zone.guards.push(Guarding { part: other, net, piece: zone.pieces.len() });
                            zone.pieces.push(joined(Piece::Clamp { up, down }, own, "0"));
                        }
                    }
                    Kind::Transistor => self.transistor(net, other, own, &mut at, &mut pieces, &mut zone),
                    // A module with a processor hangs on plugs of its own.
                    Kind::Connector if other != part && crate::is_module(view, other) => {
                        self.pin(net, other, own, &mut at, &mut pieces, &mut zone);
                    }
                    Kind::Chip | Kind::Regulator if is_chip(view, other) => {
                        self.pin(net, other, own, &mut at, &mut pieces, &mut zone);
                    }
                    _ => {}
                }
            }
        }
        // Where the parts of protections are is known by their places, so what was found last comes last.
        zone.pieces.append(&mut pieces);
        zone
    }

    /// Whether a spark can go through an element in this circuit.
    fn is_way(&self, i: usize) -> bool {
        let e = &self.bench.elements[i];
        if e.part as usize >= self.view.roles.parts.len() || e.ends.len() < 2 {
            return false;
        }
        let kind = self.view.part_kind(e.part);
        match e.does {
            Does::Resistor { .. } => {
                !matches!(kind, Kind::Chip | Kind::Regulator | Kind::Relay | Kind::Connector)
                    || has(&self.view.about(e.part), &RESISTORS)
            }
            Does::Capacitor { .. } | Does::Coil { .. } | Does::Diode(_) => {
                !matches!(kind, Kind::Chip | Kind::Regulator)
            }
            _ => false,
        }
    }

    /// What an element is for something so quick.
    fn piece(&self, i: usize) -> Piece {
        let e = &self.bench.elements[i];
        let view = &self.view;
        match e.does {
            Does::Resistor { .. } if view.part_kind(e.part) == Kind::Ferrite => {
                Piece::Coil(BEAD * bead(view, e.part) / (std::f64::consts::TAU * 1e8), 0.05)
            }
            Does::Resistor { ohms } => Piece::Resistor(ohms),
            Does::Capacitor { farads } => {
                let own = make(view, e.part, farads);
                let (ohms, henries) = told(view, e.part);
                let body = self.bench.body(&self.grounds, e) * 1e-9;
                Piece::Capacitor(farads, own, ohms.unwrap_or(own.ohms(farads)).max(1e-3), henries.unwrap_or(body).max(1e-10))
            }
            Does::Coil { henries, ohms } => Piece::Coil(henries, ohms),
            Does::Diode(curve) => {
                let names = view.names(e.part);
                let made = view.made(e.part).and_then(|m| m.0.volts);
                let breaks = match curve {
                    Curve::Zener(volts) => (volts, 0.7),
                    Curve::Light(_) => (30.0, 5.0),
                    _ => match zener_volts(&names).filter(|_| has(&names, &ecad_roles::names::ZENER)) {
                        Some(volts) => (volts, 0.7),
                        None => (1.2 * made.unwrap_or(if is_schottky(&names) { 40.0 } else { 100.0 }), 1.0),
                    },
                };
                let starts = match curve {
                    Curve::Light(volts) => (volts, 5.0),
                    Curve::Schottky => (0.4, 0.3),
                    _ => (0.8, 0.4),
                };
                Piece::Clamp { up: starts, down: breaks }
            }
            _ => Piece::Resistor(1e9),
        }
    }

    /// The pin of a chip.
    fn pin(
        &self,
        net: NetId,
        part: u32,
        own: String,
        at: &mut impl FnMut(NetId, u32, &mut Vec<Joined>) -> Option<String>,
        pieces: &mut Vec<Joined>,
        zone: &mut Zone,
    ) {
        let view = &self.view;
        let Some(pad) = view.pads(part).find(|&r| view.net(r) == net) else { return };
        let volts = self.volts(net);
        let amps = clamp::bears(view, part);
        let is_supply = view.roles.kind(net) == NetKind::Supply;
        // The supply that its pin leads to: the highest one, as what is below would be open at rest.
        let fed = view.pads(part).filter(|&r| view.kind(r) == NetKind::Supply && view.net(r) != net);
        let fed = fed.map(|r| (self.volts(view.net(r)), view.net(r))).max_by(|a, b| a.0.total_cmp(&b.0));
        let fed = fed.filter(|f| !is_supply && f.0 >= 1.0 && f.0 + 0.3 >= volts);
        let to = fed.and_then(|(at_rest, net)| Some((at(net, part, pieces)?, at_rest)));
        let (up, to, supply) = match to {
            Some((to, at_rest)) => ((clamp::BODY, clamp::PIN), to, at_rest),
            None => {
                let most = view.supply_volts(part).unwrap_or(5.5).max(1.2 * volts);
                let ohms = if is_supply { clamp::PIN / 3.0 } else { clamp::PIN };
                ((1.6 * most, ohms), "0".to_owned(), 0.0)
            }
        };
        let down = (clamp::BODY, up.1);
        if to == "0" {
            zone.pieces.push(joined(Piece::Clamp { up, down }, &own, "0"));
        } else {
            zone.pieces.push(joined(Piece::Clamp { up, down: NEVER }, &own, &to));
            zone.pieces.push(joined(Piece::Clamp { up: NEVER, down }, &own, "0"));
        }
        let farads = Piece::Capacitor(clamp::HOLDS, crate::capacitor::Make::Steady, 1.0, 5e-10);
        zone.pieces.push(joined(farads, &own, "0"));
        zone.victims.push(Victim { pad, node: own, bears: Bears::Current { up, to, supply, down, amps: amps.0, is_told: amps.1 } });
    }

    fn transistor(
        &self,
        net: NetId,
        part: u32,
        own: String,
        at: &mut impl FnMut(NetId, u32, &mut Vec<Joined>) -> Option<String>,
        pieces: &mut Vec<Joined>,
        zone: &mut Zone,
    ) {
        let view = &self.view;
        let made = view.made(part).map(|m| m.0).unwrap_or_default();
        let rated = made.amps.unwrap_or(0.3);
        for e in self.elements(net).map(|i| &self.bench.elements[i]).filter(|e| e.part == part) {
            let is_at = |k: usize| e.ends.get(k).and_then(|end| end.net(view)) == Some(net);
            let (low, sign) = match e.does {
                Does::Field { is_n, .. } => (2, if is_n { 1.0 } else { -1.0 }),
                Does::Bipolar { is_npn } => (2, if is_npn { 1.0 } else { -1.0 }),
                _ => continue,
            };
            if is_at(low) {
                continue;
            }
            let to = match e.ends[low] {
                End::Ground => "0".to_owned(),
                end => match end.net(view).and_then(|n| at(n, part, pieces)) {
                    Some(to) => to,
                    None => continue,
                },
            };
            let Some(End::Pad(pad)) = e.ends.iter().copied().find(|end| end.net(view) == Some(net)) else { continue };
            let is_first = is_at(1);
            let steady = |farads: f64| Piece::Capacitor(farads, crate::capacitor::Make::Steady, 1.0, 1e-9);
            // How much its gate holds grows with what it carries.
            let farads = (2e-10 * rated).clamp(3e-11, 5e-9);
            let supply = e.ends[low].net(view).map_or(0.0, |n| self.volts(n));
            if is_first && matches!(e.does, Does::Field { .. }) {
                let (volts, is_told) = view.gate_volts(part);
                let breaks = (clamp::GATE_BREAKS * volts, 5.0);
                zone.pieces.push(joined(steady(farads), &own, &to));
                zone.pieces.push(joined(Piece::Clamp { up: breaks, down: breaks }, &own, &to));
                zone.victims.push(Victim { pad, node: own, bears: Bears::Voltage { to, volts: clamp::GATE * volts, is_told } });
                return;
            }
            let (open, breaks) = match is_first {
                // The base.
                true => ((0.7, 3.0), (7.0, 3.0)),
                // Only field transistors have a diode backwards in them.
                false => {
                    let back = if matches!(e.does, Does::Field { .. }) { (0.8, 0.3) } else { (7.0, 1.0) };
                    (back, (clamp::BREAKS * made.volts.unwrap_or(clamp::RATED), 1.0))
                }
            };
            // A drain goes up until it breaks through, a base is a diode to its emitter.
            let (up, down) = if is_first == (sign > 0.0) { (open, breaks) } else { (breaks, open) };
            zone.pieces.push(joined(Piece::Clamp { up, down }, &own, &to));
            zone.pieces.push(joined(steady(farads / 2.0), &own, &to));
            let amps = (clamp::TIMES * rated).max(clamp::AMPS);
            zone.victims.push(Victim { pad, node: own, bears: Bears::Current { up, to, supply, down, amps, is_told: false } });
            return;
        }
    }
}

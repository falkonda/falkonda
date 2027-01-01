//! The circuit as it is once it is on its board: each net is copper that resists, is a coil, and is a
//! small capacitor to the ground below it and to what runs beside it.
//!
//! Of the pads of a net only what lies between them counts. What a current into one of them does to the
//! voltage at each other one is worked out from all of the copper: as resistance for a steady current, as
//! a coil for a quick one. Both in a row are exact at both ends and near to it between them.

use crate::circuit::Circuit;
use crate::nodes::node_name;
use crate::run::Record;
use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_channel::Held;
use ecad_copper::Picture;
use ecad_geom::Pt;
use ecad_roles::{Kind, NetKind, PadRef};
use ecad_schematic::PinKind;
use ecad_sim::Samples;
use rayon::prelude::*;
use ecad_winding::Electric;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

/// How warm the copper is, in degrees.
const WARM: f64 = 25.0;
/// Capacitors from here on, in farads.
const HOLDS: f64 = 1e-15;
/// Above this, in hertz, a coil only resists: all of this holds for boards that are small beside a wave.
const QUICKEST: f64 = 2e9;
/// Between places that no copper joins yet, in ohms and henries.
const JOINED: [f64; 2] = [1e-3, 1e-12];
/// Of more places than this on a net, only so many know all of each other.
const MANY: usize = 60;

/// A pin of a part on a net.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Foot {
    /// The net, as the netlist calls it.
    pub node: String,
    pub reference: String,
    pub number: String,
}

/// The copper between some places of a net: what an ampere from one of them to the first one does to the
/// voltage of each other one. Row by row, without the first.
#[derive(Clone, PartialEq, Debug)]
struct Block {
    places: Vec<usize>,
    ohms: Vec<f64>,
    /// Nothing for grounds, which only resist.
    henries: Vec<f64>,
}

/// A net as it is on the board.
#[derive(Clone, PartialEq, Debug)]
struct Wire {
    node: String,
    /// The first is where a source from outside is joined.
    places: Vec<Place>,
    /// The first one holds the first place.
    blocks: Vec<Block>,
    /// The places that no copper joins to the first one.
    open: Vec<usize>,
    farads: Vec<f64>,
}

#[derive(Clone, PartialEq, Debug)]
struct Place {
    reference: String,
    number: String,
    pads: Vec<PadRef>,
    at: Vec<Pt>,
}

/// The copper of a board, ready to be put into its circuit.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Laid {
    /// What it was worked out for.
    pins: Vec<Foot>,
    wires: Vec<Wire>,
    /// Between places of two nets.
    between: Vec<([usize; 2], [usize; 2], f64)>,
    /// Coils that are made of tracks, by their names.
    coils: Vec<(String, Electric)>,
    /// What is not as in the schematic, or could not be taken in.
    pub problems: Vec<String>,
}

/// What the copper of a net is from where its source is joined to one of its pins.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Way {
    pub ohms: f64,
    pub henries: f64,
    /// Of the whole net.
    pub farads: f64,
    /// No copper leads there, so it counts as joined.
    pub is_open: bool,
}

fn is_ground(node: &str) -> bool {
    node == "0" || node.eq_ignore_ascii_case("gnd")
}

fn key(node: &str) -> String {
    if is_ground(node) { "0".to_owned() } else { node.to_lowercase() }
}

impl Circuit {
    /// The pins of all parts that are simulated.
    pub fn pins(&self) -> Vec<Foot> {
        let of = |i: &crate::Item| {
            let pin = |(number, node): &(String, String)| Foot {
                node: node.clone(),
                reference: i.reference.clone(),
                number: number.clone(),
            };
            i.nodes.iter().filter(|n| !n.1.starts_with("NC-")).map(pin).collect::<Vec<_>>()
        };
        self.items.iter().flat_map(of).collect()
    }

    /// Puts the copper of the board between the pins. A net keeps its name where its source is joined, and
    /// has one more node for each pin elsewhere, as told by [`Laid::nodes`].
    pub fn lay(&mut self, laid: &Laid, has_coils: bool) {
        let mut names: HashMap<(&str, &str), String> = HashMap::new();
        for w in &laid.wires {
            for (i, p) in w.places.iter().enumerate().skip(1) {
                names.insert((&p.reference, &p.number), w.name(i));
            }
        }
        for item in &mut self.items {
            for (number, node) in &mut item.nodes {
                if let Some(new) = names.get(&(&*item.reference, &**number)) {
                    node.clone_from(new);
                }
            }
        }
        for (name, coil) in &laid.coils {
            let Some(item) = self.items.iter_mut().find(|i| i.reference == *name && i.nodes.len() == 2) else { continue };
            if item.model.set_named("l", &format!("{:e}", coil.henries)).is_err() {
                continue;
            }
            // Its wire comes after it, and what lies between its turns beside both.
            let inner = format!("{}", node_name(name));
            let [from, to] = [item.nodes[0].1.clone(), std::mem::replace(&mut item.nodes[1].1, inner.clone())];
            self.directives.push(format!("Rfalkonda_{0} {inner} {to} {1:e}\nCfalkonda_{0} {from} {to} {2:e}", node_name(name), coil.ohms, coil.farads));
        }
        // Five volts at a milliohm can't be told more exactly than to a picoampere, which is what is asked for
        // else, so the search would go on and on.
        if !self.directives.iter().any(|d| d.to_lowercase().contains("abstol")) {
            self.directives.push(".options abstol=1e-10".to_owned());
        }
        self.directives.push(laid.parts(has_coils));
    }
}

impl Wire {
    fn name(&self, place: usize) -> String {
        match (place, &self.places[place]) {
            (0, _) => self.node.clone(),
            (_, p) => format!("{}@{}.{}", self.node, node_name(&p.reference), node_name(&p.number)),
        }
    }
}

impl Laid {
    /// Works out the copper between some pins. `advisor` has to know the board as it is.
    pub fn of(board: &Board, advisor: &Advisor, pins: Vec<Foot>) -> Laid {
        let roles = &advisor.roles;
        let mut out = Laid::default();
        let by_name: HashMap<&str, u32> = roles.parts.iter().zip(0..).map(|(p, i)| (&*p.reference, i)).collect();
        let mut nets: BTreeMap<String, Vec<&Foot>> = BTreeMap::new();
        pins.iter().for_each(|p| nets.entry(key(&p.node)).or_default().push(p));

        out.coils = board.footprints.iter().filter_map(|f| Some((f.reference().to_owned(), ecad_winding::electric(board, f)?))).collect();
        let mut wires: Vec<(NetId, Wire)> = Vec::new();
        let mut absent: Vec<&str> = Vec::new();
        let mut taken: HashMap<NetId, String> = HashMap::new();
        let position = |r: PadRef| board.footprints[r.part as usize].pads[r.pad as usize].position;
        for own in nets.values() {
            let mut on: Vec<NetId> = Vec::new();
            let mut places: Vec<Place> = Vec::new();
            for pin in own {
                let Some(&part) = by_name.get(&*pin.reference) else {
                    absent.push(&pin.reference);
                    continue;
                };
                let all = roles.parts[part as usize].pads.iter().zip(0..);
                let pads: Vec<PadRef> =
                    all.filter(|(p, _)| p.number == pin.number).map(|(_, pad)| PadRef { part, pad }).collect();
                if pads.is_empty() {
                    out.problems.push(format!("{} has no pad {} on the board", pin.reference, pin.number));
                    continue;
                }
                on.extend(pads.iter().map(|r| board.footprints[part as usize].pads[r.pad as usize].net));
                let at = pads.iter().map(|&r| position(r)).collect();
                places.push(Place { reference: pin.reference.clone(), number: pin.number.clone(), pads, at });
            }
            on.sort_unstable();
            on.dedup();
            let name = own[0].node.trim_start_matches('/').to_owned();
            let net = match on[..] {
                [] | [NetId::NONE] => continue,
                [net] => net,
                _ => {
                    out.problems.push(format!("{name} is more than one net on the board, so its copper is left out. Update the board from the schematic"));
                    continue;
                }
            };
            if let Some(other) = taken.insert(net, name.clone()) {
                out.problems.push(format!("{other} and {name} are one net on the board. Update the board from the schematic"));
                continue;
            }
            // Where a source from outside is joined: at a plug, else where a chip gives the supply.
            let rank = |r: PadRef| match (roles.part(r).kind, roles.pad(r).pin) {
                (Kind::Connector | Kind::Battery, _) => 0,
                (_, Some(PinKind::PowerOut)) => 1,
                _ => 2,
            };
            let all = roles.nets.get(net.0 as usize).map(|n| &n.pads[..]).unwrap_or_default();
            let Some(&first) = all.iter().min_by_key(|&&r| (rank(r), r.part, r.pad)) else { continue };
            let has = |p: &Place| p.pads.contains(&first);
            match places.iter().position(has) {
                Some(i) => places.swap(0, i),
                None => {
                    let (part, pad) = (roles.part(first), roles.pad(first));
                    let (reference, number) = (part.reference.clone(), pad.number.clone());
                    places.insert(0, Place { reference, number, pads: vec![first], at: vec![position(first)] });
                }
            }
            let farads = vec![0.0; places.len()];
            wires.push((net, Wire { node: own[0].node.clone(), places, blocks: Vec::new(), open: Vec::new(), farads }));
        }
        absent.sort_unstable();
        absent.dedup();
        let is_source = |r: &&str| r.starts_with(['V', 'I', 'B', 'E', 'F', 'G', 'H']) && !by_name.contains_key(*r);
        absent.retain(|r| !is_source(r));
        if !absent.is_empty() {
            out.problems.push(format!("{} {} not on the board", listed(&absent), is(&absent)));
        }

        let picture = Picture::new(board);
        let is_ground = |n: NetId| roles.kind(n) == NetKind::Ground;
        let lows: Vec<NetId> = (0..roles.nets.len() as u32).map(NetId).filter(|&n| is_ground(n)).collect();
        let grounds = picture.grounds(&lows);
        let found: Vec<(Vec<String>, bool)> = wires
            .par_iter_mut()
            .map(|(net, wire)| {
                if picture.is_unfilled(*net) {
                    return (Vec::new(), false);
                }
                (wire.work_out(&picture, (!is_ground(*net)).then_some(&grounds), *net), true)
            })
            .collect();
        let mut unfilled: Vec<&str> = Vec::new();
        let torn = wires.iter().zip(&found).filter(|(_, f)| !f.0.is_empty());
        let torn: Vec<&str> = torn.map(|((_, w), _)| w.node.trim_start_matches('/')).collect();
        if torn.len() > 4 {
            let all = listed(&torn);
            out.problems.push(format!("{all} are not joined by copper all the way yet. They count as joined here"));
        }
        for ((_, wire), (open, is_filled)) in wires.iter().zip(&found) {
            let name = wire.node.trim_start_matches('/');
            if !open.is_empty() && torn.len() <= 4 {
                let open: Vec<&str> = open.iter().map(String::as_str).collect();
                out.problems.push(format!("No copper joins {name} to {} yet. It counts as joined here", listed(&open)));
            }
            unfilled.extend((!is_filled).then_some(name));
        }
        if !unfilled.is_empty() {
            let (all, is) = (listed(&unfilled), is(&unfilled));
            out.problems.push(format!("{all} {is} not filled with copper yet, so nothing is lost there"));
        }
        let mut wires: Vec<(NetId, Wire)> =
            wires.into_iter().zip(&found).filter(|(_, f)| f.1).map(|(w, _)| w).collect();
        out.hold(board, advisor, &mut wires, is_ground);
        out.wires = wires.into_iter().map(|w| w.1).collect();
        out.pins = pins;
        out
    }

    /// Whether it was worked out for these pins.
    pub fn is_for(&self, pins: &[Foot]) -> bool {
        self.pins == pins
    }

    /// The small capacitors of tracks, holes and pads, each at the nearest pin.
    fn hold(&mut self, board: &Board, advisor: &Advisor, wires: &mut [(NetId, Wire)], is_ground: impl Fn(NetId) -> bool) {
        let nets: Vec<NetId> = wires.iter().map(|w| w.0).filter(|&n| !is_ground(n)).collect();
        let place_of: HashMap<NetId, usize> = wires.iter().enumerate().map(|(i, w)| (w.0, i)).collect();
        let wiring = advisor.wiring(board, &nets);
        let held = Held::of(advisor, &wiring);
        let near: Vec<Option<[usize; 2]>> = wiring
            .spots
            .iter()
            .map(|s| {
                let wire = *place_of.get(&s.net)?;
                let far = |p: &Place| p.at.iter().map(|a| a.distance(s.at)).fold(f64::MAX, f64::min);
                let places = &wires[wire].1.places;
                let nearest = (0..places.len()).min_by(|&a, &b| far(&places[a]).total_cmp(&far(&places[b])))?;
                Some([wire, nearest])
            })
            .collect();
        for (at, farads) in near.iter().zip(&held.spots) {
            if let Some([wire, place]) = *at {
                wires[wire].1.farads[place] += farads;
            }
        }
        let mut between: BTreeMap<([usize; 2], [usize; 2]), f64> = BTreeMap::new();
        for &(a, b, farads) in &held.between {
            if let (Some(a), Some(b)) = (near[a], near[b])
                && a != b
            {
                *between.entry((a.min(b), a.max(b))).or_default() += farads;
            }
        }
        self.between = between.into_iter().filter(|c| c.1 >= HOLDS).map(|((a, b), c)| (a, b, c)).collect();
    }

    /// The copper as parts of a netlist.
    fn parts(&self, has_coils: bool) -> String {
        let mut out = String::new();
        let mut other = 0;
        for w in &self.wires {
            for b in &w.blocks {
                other += 1;
                _ = write!(out, "Yfalkonda_copper{other}");
                b.places.iter().for_each(|&p| _ = write!(out, " {}", w.name(p)));
                let size = b.places.len() - 1;
                let mut half = |name: &str, all: &[f64]| {
                    out.push_str(name);
                    (0..size).for_each(|i| all[i * size..=i * size + i].iter().for_each(|v| _ = write!(out, " {v:e}")));
                };
                half(" ohms:", &b.ohms);
                if has_coils && !b.henries.is_empty() {
                    half(&format!(" quickest: {QUICKEST:e} henries:"), &b.henries);
                }
                out.push('\n');
            }
            for (i, farads) in w.farads.iter().enumerate().filter(|f| *f.1 >= HOLDS) {
                other += 1;
                _ = writeln!(out, "Cfalkonda_copper{other} {} 0 {farads:e}", w.name(i));
            }
        }
        for (a, b, farads) in &self.between {
            other += 1;
            let [a, b] = [a, b].map(|&[wire, place]| self.wires[wire].name(place));
            _ = writeln!(out, "Cfalkonda_copper{other} {a} {b} {farads:e}");
        }
        out
    }

    /// Where the search for the voltages at rest begins: at those that were found without the copper.
    pub(crate) fn starts(&self, rest: &Record) -> String {
        let mut out = String::new();
        for w in &self.wires {
            let volts = rest.curve(&format!("V({})", w.node)).map(|c| &c.samples);
            if let Some(Samples::Real(v)) = volts
                && let Some(volts) = v.first()
            {
                (0..w.places.len()).for_each(|i| _ = writeln!(out, ".nodeset V({})={volts:e}", w.name(i)));
            }
        }
        out
    }

    /// The nodes of a net, each with the part and the pin that it is at.
    pub fn nodes(&self, net: &str) -> Vec<(String, [&str; 2])> {
        let net = key(net);
        let Some(w) = self.wires.iter().find(|w| key(&w.node) == net) else { return Vec::new() };
        w.places.iter().enumerate().map(|(i, p)| (w.name(i), [&*p.reference, &*p.number])).collect()
    }

    /// What the copper is from the first node of a net to another one.
    pub fn way(&self, net: &str, node: usize) -> Way {
        let net = key(net);
        let Some(w) = self.wires.iter().find(|w| key(&w.node) == net) else { return Way::default() };
        let [ohms, henries] = w.between(node);
        Way { ohms, henries, farads: w.farads.iter().sum(), is_open: w.open.contains(&node) }
    }

    /// How many nets have copper.
    pub fn count(&self) -> usize {
        self.wires.iter().filter(|w| w.places.len() > 1).count()
    }
}

fn is(names: &[&str]) -> &'static str {
    if names.len() == 1 { "is" } else { "are" }
}

/// `R1`, `R1 and R2`, `R1, R2, R3 and 5 more`.
fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [all @ .., last] if names.len() <= 4 => format!("{} and {last}", all.join(", ")),
        [a, b, c, rest @ ..] => format!("{a}, {b}, {c} and {} more", rest.len()),
        _ => unreachable!(),
    }
}

impl Wire {
    /// Finds its links and coils. Tells which places no copper joins to the first one.
    fn work_out(&mut self, picture: &Picture, grounds: Option<&ecad_copper::Grounds>, net: NetId) -> Vec<String> {
        let count = self.places.len();
        if count < 2 {
            return Vec::new();
        }
        let pads: Vec<Vec<PadRef>> = self.places.iter().map(|p| p.pads.clone()).collect();
        let mut leads = vec![0.0; count * count];
        for (a, b, value) in picture.ways(net, WARM, &pads).unwrap_or_default() {
            leads[a as usize * count + b as usize] = value;
            leads[b as usize * count + a as usize] = value;
        }
        let (joined, ohms) = across(leads, count, JOINED[0]);
        let coils = grounds.and_then(|g| {
            let places: Vec<_> = pads.into_iter().map(|own| (own, Vec::new())).collect();
            // Areas are wide, so all pins feel all of them.
            let farads = picture.farads(g, net);
            self.farads.iter_mut().for_each(|f| *f += farads / count as f64);
            picture.loops(g, net, &places)
        });
        let henries = coils.map(|l| {
            let row = |i: usize| l.growth[i * l.count..i * l.count + count].iter().map(|g| (-g).max(0.0));
            across((0..count).flat_map(row).collect(), count, JOINED[1]).1
        });
        let (core, hangs) = self.core();
        // How the voltage at `a` against `c` follows the current from `b` to `c`.
        let from = |all: &[f64], [a, b, c]: [usize; 3]| {
            let at = |a: usize, b: usize| all[a * count + b];
            at(a, b) - at(a, c) - at(b, c) + at(c, c)
        };
        let part = |all: &[f64], places: &[usize]| -> Vec<f64> {
            let first = places[0];
            let pairs = places[1..].iter().flat_map(|&a| places[1..].iter().map(move |&b| [a, b, first]));
            pairs.map(|p| from(all, p)).collect()
        };
        let block = |places: Vec<usize>| Block {
            ohms: part(&ohms, &places),
            henries: henries.as_ref().map(|h| part(h, &places)).unwrap_or_default(),
            places,
        };
        self.blocks = std::iter::once(core).chain(hangs).map(block).collect();
        self.open = (1..count).filter(|&i| joined[i] != joined[0]).collect();
        self.open.iter().map(|&i| format!("{} pin {}", self.places[i].reference, self.places[i].number)).collect()
    }

    /// The places that know all of each other, and the others in pairs, each with the nearest one of those.
    fn core(&self) -> (Vec<usize>, Vec<Vec<usize>>) {
        let at: Vec<Pt> = self.places.iter().map(|p| p.at[0]).collect();
        let count = at.len();
        if count <= MANY {
            return ((0..count).collect(), Vec::new());
        }
        // Spread all over the board: always the one that is furthest from all so far.
        let mut core = vec![0];
        let mut near: Vec<(f64, usize)> = at.iter().map(|p| (p.distance(at[0]), 0)).collect();
        while core.len() < MANY {
            let furthest = (0..count).filter(|i| !core.contains(i)).max_by(|&a, &b| near[a].0.total_cmp(&near[b].0));
            let Some(next) = furthest else { break };
            core.push(next);
            for (n, p) in near.iter_mut().zip(&at) {
                let far = p.distance(at[next]);
                if far < n.0 {
                    *n = (far, next);
                }
            }
        }
        let hangs = (0..count).filter(|i| !core.contains(i)).map(|i| vec![near[i].1, i]).collect();
        (core, hangs)
    }

    /// The resistance and the coil from the first place to another one.
    fn between(&self, place: usize) -> [f64; 2] {
        let mut out = [0.0; 2];
        let mut at = place;
        // Those that hang on another one come after it.
        for b in self.blocks.iter().rev() {
            let Some(i) = b.places[1..].iter().position(|&p| p == at) else { continue };
            let own = i * b.places.len();
            out[0] += b.ohms[own];
            out[1] += b.henries.get(own).unwrap_or(&0.0);
            at = b.places[0];
        }
        out
    }
}

/// How voltages follow currents, from how currents follow voltages: `leads` is how much each two places are
/// joined. The first place has no voltage, so its row and column are nothing. Those that nothing joins to it
/// are joined by `gap`. Also tells which belong together.
fn across(mut leads: Vec<f64>, count: usize, gap: f64) -> (Vec<usize>, Vec<f64>) {
    let mut joined: Vec<usize> = (0..count).collect();
    for a in 0..count {
        for b in 0..a {
            if leads[a * count + b] > 0.0 && joined[a] != joined[b] {
                let (old, new) = (joined[a].max(joined[b]), joined[a].min(joined[b]));
                joined.iter_mut().filter(|g| **g == old).for_each(|g| *g = new);
            }
        }
    }
    for i in (1..count).filter(|&i| joined[i] == i) {
        leads[i] = 1.0 / gap;
        leads[i * count] = 1.0 / gap;
    }
    // The equations of all but the first, and their inverse, one place after the other.
    let mut all = vec![0.0; count * count];
    for a in 1..count {
        for b in (0..count).filter(|&b| b != a) {
            all[a * count + a] += leads[a * count + b];
            if b > 0 {
                all[a * count + b] = -leads[a * count + b];
            }
        }
    }
    for k in 1..count {
        let pivot = 1.0 / all[k * count + k];
        let row: Vec<f64> = all[k * count..(k + 1) * count].to_vec();
        for i in (1..count).filter(|&i| i != k) {
            let own = &mut all[i * count..(i + 1) * count];
            let times = own[k] * pivot;
            if times != 0.0 {
                own.iter_mut().zip(&row).for_each(|(v, r)| *v -= times * r);
            }
            own[k] = -times;
        }
        all[k * count..(k + 1) * count].iter_mut().for_each(|v| *v *= pivot);
        all[k * count + k] = pivot;
    }
    (joined, all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_rules::Rules;
    use ecad_shape::Places;

    /// A plug at 0, resistors at 50 and 100 mm on one track of 1 mm, and a fourth part that nothing joins yet.
    fn board() -> Board {
        let part = |name: &str, x: i32| {
            format!(
                r#"(footprint "Pad" (layer "F.Cu") (at {x} 0) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
                (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "+5V")))"#
            )
        };
        let parts: String = [("J1", 0), ("R1", 50), ("R2", 100), ("R3", 150)].map(|(n, x)| part(n, x)).concat();
        let track = r#"(segment (start 0 0) (end 100 0) (width 1) (layer "F.Cu") (net "+5V"))"#;
        let layers = r#"(layers (0 "F.Cu" signal) (2 "B.Cu" signal))"#;
        Board::parse(format!(r#"(kicad_pcb (version 20260206) (generator "test") {layers} {parts}{track})"#)).unwrap()
    }

    fn laid(board: &Board, parts: &[&str]) -> Laid {
        let rules = Rules::load(board, &Places::new(board));
        let foot = |r: &&str| Foot { node: "/+5V".to_owned(), reference: (*r).to_owned(), number: "1".to_owned() };
        Laid::of(board, &Advisor::new(board, &rules), parts.iter().map(foot).collect())
    }

    /// Copper at 25 °C, 35 µm thick and 1 mm wide.
    fn track(length: f64) -> f64 {
        1.724e-5 * (1.0 + 0.00393 * 5.0) * length / 0.035
    }

    fn near(a: f64, b: f64, part: f64) {
        assert!((a - b).abs() <= part * b.abs(), "{a} is not {b}");
    }

    #[test]
    fn a_track_resists_as_calculated() {
        let laid = laid(&board(), &["R1", "R2"]);
        // The plug is not simulated, but the supply comes in there.
        let names: Vec<String> = laid.nodes("+5v").into_iter().map(|n| n.0).collect();
        assert_eq!(names, Vec::<String>::new());
        let names: Vec<String> = laid.nodes("/+5V").into_iter().map(|n| n.0).collect();
        assert_eq!(names, ["/+5V", "/+5V@R1.1", "/+5V@R2.1"]);
        near(laid.way("/+5V", 1).ohms, track(50.0), 0.02);
        near(laid.way("/+5V", 2).ohms, track(100.0), 0.02);
        assert!(laid.problems.is_empty(), "{:?}", laid.problems);
        // Both share the way to the first: an ampere to the second one is felt there.
        let block = &laid.wires[0].blocks[0];
        near(block.ohms[1], track(50.0), 0.02);
        assert_eq!(block.ohms[1], block.ohms[2]);
    }

    #[test]
    fn what_is_open_counts_as_joined_and_is_named() {
        let laid = laid(&board(), &["R1", "R3"]);
        let way = laid.way("/+5V", 2);
        assert!(way.is_open && !laid.way("/+5V", 1).is_open);
        near(way.ohms, JOINED[0], 1e-6);
        assert_eq!(laid.problems, ["No copper joins +5V to R3 pin 1 yet. It counts as joined here"]);
    }

    #[test]
    fn currents_follow_from_how_places_are_joined() {
        // 1 ohm from the first to the second, 2 from there to the third, the fourth alone.
        let mut leads = vec![0.0; 16];
        for (a, b, ohms) in [(0, 1, 1.0), (1, 2, 2.0)] {
            leads[a * 4 + b] = 1.0 / ohms;
            leads[b * 4 + a] = 1.0 / ohms;
        }
        let (joined, all) = across(leads, 4, 0.5);
        assert_eq!(joined, [0, 0, 0, 3]);
        let wanted = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.5];
        all.iter().zip(wanted).for_each(|(a, b)| assert!((a - b).abs() < 1e-12, "{all:?}"));
    }

    #[test]
    fn of_very_many_places_some_stand_for_those_near_them() {
        let place = |i: usize| Place {
            reference: format!("R{i}"),
            number: "1".to_owned(),
            pads: Vec::new(),
            at: vec![Pt { x: i as i32 * 1_000_000, y: 0 }],
        };
        let mut wire = Wire {
            node: "A".to_owned(),
            places: (0..2 * MANY).map(place).collect(),
            blocks: Vec::new(),
            open: Vec::new(),
            farads: Vec::new(),
        };
        let (core, hangs) = wire.core();
        assert_eq!((core.len(), hangs.len()), (MANY, MANY));
        assert!(core[..2] == [0, 2 * MANY - 1] && hangs.iter().all(|h| h[0].abs_diff(h[1]) <= 2 && core.contains(&h[0])));
        // One that hangs on another has the way of both.
        let one = hangs.iter().find(|h| h[0] != 0).unwrap().clone();
        let other = core[1..].iter().position(|&c| c == one[0]).unwrap();
        let mut ohms = vec![0.0; (MANY - 1) * (MANY - 1)];
        ohms[other * MANY] = 3.0;
        wire.blocks = vec![
            Block { places: core, ohms, henries: Vec::new() },
            Block { places: one.clone(), ohms: vec![0.5], henries: vec![1e-9] },
        ];
        assert_eq!(wire.between(one[1]), [3.5, 1e-9]);
        assert_eq!(wire.between(0), [0.0, 0.0]);
    }
}

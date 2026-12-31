//! The circuit as it is once it is on its board: each net is copper that resists, is a coil, and is a
//! small capacitor to the ground below it and to what runs beside it.
//!
//! Of the pads of a net only what lies between them counts. At a steady current that is a web of resistors,
//! at a quick one a web of coils, and both are worked out from all of the copper. Each link has its resistor
//! and its coil in a row, which is exact at both ends and near to it between them.

use crate::circuit::Circuit;
use crate::nodes::node_name;
use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_channel::Held;
use ecad_copper::Picture;
use ecad_geom::Pt;
use ecad_roles::{Kind, NetKind, PadRef};
use ecad_schematic::PinKind;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

/// How warm the copper is, in degrees.
const WARM: f64 = 25.0;
/// Nets with more places than this have one coil at each place instead of one between each two.
const PAIRS: usize = 8;
/// A link that leads so much less than all others at one of its ends is as good as none.
const LEAST: f64 = 1e-6;
/// Coils and capacitors from here on, in henries and farads.
const COIL: f64 = 1e-11;
const HOLDS: f64 = 1e-15;
/// Above this, in hertz, a coil only resists: all of this holds for boards that are small beside a wave.
const QUICKEST: f64 = 2e9;
/// Between places that no copper joins, in ohms, so that nothing hangs in the air.
const OPEN: f64 = 1e12;
/// Of more places than this on a net, only so many are linked with each other.
const MANY: usize = 120;

/// A pin of a part on a net.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Foot {
    /// The net, as the netlist calls it.
    pub node: String,
    pub reference: String,
    pub number: String,
}

/// What the copper between two places is
#[derive(Clone, Copy, PartialEq, Debug)]
struct Link {
    ends: [usize; 2],
    ohms: f64,
    henries: f64,
}

/// A net as it is on the board.
#[derive(Clone, PartialEq, Debug)]
struct Wire {
    node: String,
    /// The first is where a source from outside is joined.
    places: Vec<Place>,
    links: Vec<Link>,
    /// The coil at each place, for nets with many of them.
    coils: Vec<f64>,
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
            wires.push((net, Wire { node: own[0].node.clone(), places, links: Vec::new(), coils: Vec::new(), farads }));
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
        for ((_, wire), (open, is_filled)) in wires.iter().zip(&found) {
            let name = wire.node.trim_start_matches('/');
            if !open.is_empty() {
                let open: Vec<&str> = open.iter().map(String::as_str).collect();
                out.problems.push(format!("No copper joins {name} to {}", listed(&open)));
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
        let mut count = 0;
        // A coil that stops being one where waves get as short as the board.
        let mut coil = |out: &mut String, a: &str, b: &str, henries: f64| {
            count += 1;
            _ = writeln!(out, "Lfalkonda_copper{count} {a} {b} {henries:e}");
            _ = writeln!(out, "Rfalkonda_quick{count} {a} {b} {:e}", std::f64::consts::TAU * QUICKEST * henries);
        };
        let mut other = 0;
        for w in &self.wires {
            let mut inner: Vec<String> = (0..w.places.len()).map(|i| w.name(i)).collect();
            for (i, &henries) in w.coils.iter().enumerate().filter(|c| has_coils && *c.1 >= COIL) {
                let new = format!("{}#", w.name(i));
                coil(&mut out, &inner[i], &new, henries);
                inner[i] = new;
            }
            for l in &w.links {
                other += 1;
                let [a, b] = l.ends.map(|e| &inner[e]);
                if has_coils && l.henries >= COIL {
                    let middle = format!("{}#{other}", w.node);
                    _ = writeln!(out, "Rfalkonda_copper{other} {a} {middle} {:e}", l.ohms);
                    coil(&mut out, &middle, b, l.henries);
                } else {
                    _ = writeln!(out, "Rfalkonda_copper{other} {a} {b} {:e}", l.ohms);
                }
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
        Way { ohms, henries, farads: w.farads.iter().sum() }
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
        let mut joined: Vec<usize> = (0..count).collect();
        let pads: Vec<Vec<PadRef>> = self.places.iter().map(|p| p.pads.clone()).collect();
        let Some(ways) = picture.ways(net, WARM, &pads) else { return self.open(&joined) };
        let ways: Vec<([usize; 2], f64)> = ways.into_iter().map(|(a, b, v)| ([a as usize, b as usize], v)).collect();
        let mut sums = vec![0.0; count];
        for ([a, b], value) in &ways {
            sums[*a] += value;
            sums[*b] += value;
            let (a, b) = (joined[*a], joined[*b]);
            joined.iter_mut().filter(|g| **g == b).for_each(|g| *g = a);
        }
        let mut ways: Vec<_> =
            ways.into_iter().filter(|([a, b], value)| *value > LEAST * sums[*a].min(sums[*b])).collect();
        let loops = grounds.and_then(|g| {
            let places: Vec<_> = pads.into_iter().map(|own| (own, Vec::new())).collect();
            // Areas are wide, so all pins feel all of them.
            let farads = picture.farads(g, net);
            self.farads.iter_mut().for_each(|f| *f += farads / count as f64);
            picture.loops(g, net, &places)
        });
        let growth = |i: usize, j: usize| loops.as_ref().map_or(0.0, |l| l.growth[i * l.count + j]);
        let one_over = |v: f64| if v > 0.0 { 1.0 / v } else { 0.0 };
        // With many places, each has one coil instead.
        let coil = |a: usize, b: usize| if count > PAIRS { 0.0 } else { one_over(-growth(a, b)) };
        if count > PAIRS {
            self.coils = (0..count).map(|i| one_over(growth(i, i))).collect();
            if count > MANY {
                ways = self.few(&ways, &sums);
            }
        }
        self.links = ways
            .into_iter()
            .map(|([a, b], value)| Link { ends: [a, b], ohms: 1.0 / value, henries: coil(a, b) })
            .collect();
        self.open(&joined)
    }

    /// Links for a net with very many places: some that are spread all over the board stand for those near
    /// them, each of which hangs on the nearest one by all that leads away from it.
    fn few(&self, ways: &[([usize; 2], f64)], sums: &[f64]) -> Vec<([usize; 2], f64)> {
        let at: Vec<Pt> = self.places.iter().map(|p| p.at[0]).collect();
        let count = at.len();
        let mut chosen = vec![0];
        let mut far: Vec<f64> = at.iter().map(|p| p.distance(at[0])).collect();
        while chosen.len() < MANY {
            let furthest = (0..count).max_by(|&a, &b| far[a].total_cmp(&far[b]));
            let Some(next) = furthest.filter(|&n| far[n] > 0.0) else { break };
            chosen.push(next);
            far.iter_mut().zip(&at).for_each(|(f, p)| *f = f.min(p.distance(at[next])));
        }
        let mut table = vec![0.0; count * count];
        for &([a, b], value) in ways {
            table[a * count + b] = value;
            table[b * count + a] = value;
        }
        // The others are taken out: what they led goes between those that stay.
        let mut is_there = vec![true; count];
        for out in (0..count).filter(|p| !chosen.contains(p)) {
            is_there[out] = false;
            let row: Vec<(usize, f64)> =
                (0..count).filter(|&k| is_there[k]).map(|k| (k, table[out * count + k])).filter(|r| r.1 > 0.0).collect();
            let sum: f64 = row.iter().map(|r| r.1).sum();
            for &(a, one) in &row {
                row.iter().filter(|r| r.0 != a).for_each(|&(b, other)| table[a * count + b] += one * other / sum);
            }
        }
        let mut links = Vec::new();
        for (k, &a) in chosen.iter().enumerate() {
            let own = |b: &usize| table[a * count + b];
            let sum: f64 = chosen.iter().map(own).sum();
            let strong = chosen[k + 1..].iter().filter(|b| own(b) > LEAST * sum);
            links.extend(strong.map(|&b| ([a, b], own(&b))));
        }
        for p in (0..count).filter(|&p| !is_there[p] && sums[p] > 0.0) {
            let nearest = chosen.iter().min_by(|a, b| at[**a].distance(at[p]).total_cmp(&at[**b].distance(at[p])));
            links.extend(nearest.map(|&c| ([p, c], sums[p])));
        }
        links
    }

    /// Holds places that no copper joins to the first one, and names them.
    fn open(&mut self, joined: &[usize]) -> Vec<String> {
        let mut open = Vec::new();
        for i in 1..self.places.len() {
            if joined[i] != joined[0] {
                let p = &self.places[i];
                open.push(format!("{} pin {}", p.reference, p.number));
                self.links.push(Link { ends: [0, i], ohms: OPEN, henries: 0.0 });
            }
        }
        open
    }

    /// The resistance and the coil from the first place to another one.
    fn between(&self, place: usize) -> [f64; 2] {
        if place == 0 {
            return [0.0; 2];
        }
        let coil = match self.coils.is_empty() {
            true => self.across(place, |l| l.henries),
            false => self.coils[0] + self.coils[place],
        };
        [self.across(place, |l| l.ohms), coil]
    }

    /// What lies between the first place and another one, with links of some values.
    fn across(&self, place: usize, value: impl Fn(&Link) -> f64) -> f64 {
        let links: Vec<([usize; 2], f64)> =
            self.links.iter().map(|l| (l.ends, value(l))).filter(|l| l.1 > 0.0).map(|(e, v)| (e, 1.0 / v)).collect();
        let size = links.iter().flat_map(|l| l.0).max().map_or(0, |m| m + 1);
        if place >= size {
            return 0.0;
        }
        let mut sums = vec![0.0; size];
        for ([a, b], v) in &links {
            sums[*a] += v;
            sums[*b] += v;
        }
        // One ampere goes in at the place and out at the first one, which stays at no voltage. Conjugate
        // gradients, each node by its own sum.
        let flow = |volts: &[f64]| {
            let mut out = vec![0.0; size];
            for ([a, b], v) in &links {
                let own = v * (volts[*a] - volts[*b]);
                out[*a] += own;
                out[*b] -= own;
            }
            out[0] = 0.0;
            out
        };
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let even = |r: &[f64]| -> Vec<f64> { r.iter().zip(&sums).map(|(r, s)| if *s > 0.0 { r / s } else { 0.0 }).collect() };
        let mut volts = vec![0.0; size];
        let mut rest = vec![0.0; size];
        rest[place] = 1.0;
        let mut step = even(&rest);
        let mut way = step.clone();
        let mut size_now = dot(&rest, &step);
        let first = size_now;
        for _ in 0..4 * size + 50 {
            let through = flow(&way);
            let power = dot(&way, &through);
            if power <= 0.0 {
                break;
            }
            let far = size_now / power;
            volts.iter_mut().zip(&way).for_each(|(v, w)| *v += far * w);
            rest.iter_mut().zip(&through).for_each(|(r, t)| *r -= far * t);
            step = even(&rest);
            let next = dot(&rest, &step);
            if next <= 1e-16 * first {
                break;
            }
            let more = next / size_now;
            way.iter_mut().zip(&step).for_each(|(w, s)| *w = s + more * *w);
            size_now = next;
        }
        volts[place]
    }
}

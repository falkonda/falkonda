//! Everything that can be wrong with a board that came out of the oven or from under the iron, and what each of it
//! changes in the circuit.

use super::cold::{Bend, Cold, SOLDER};
use super::{Spot, Wrong};
use crate::element::{Does, Element, End};
use crate::fault::{Fault, NOTHING};
use crate::input::NOBODY;
use crate::spread::{STEPS, Set};
use crate::trial::{Ask, Change, How};
use crate::view::is_called;
use crate::Bench;
use ecad_board::{Layer, NetId, PadKind};
use ecad_roles::{Kind, NetKind, PadRef};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What solder between two pads resists, in ohms, and what a part does that is shorted inside.
const SHORT: f64 = 0.05;
/// Solder rarely reaches further than this from one part to the next, in millimetres, and between two pins of one.
const REACHES: f64 = 0.35;
const PINS: f64 = 0.9;

/// What the pin of a chip resists that drives a net, in ohms.
pub(super) const DRIVES: f64 = 60.0;

/// How much of all that goes wrong is of each kind. In counts of boards from ovens, joints that are open come first,
/// then solder where there should be none.
const OPENS: f64 = 0.35;
const JOINED: f64 = 0.2;
const TURNED: f64 = 0.13;
const VALUES: f64 = 0.15;
const DEAD: f64 = 0.15;
const SWAPPED: f64 = 0.02;

/// One way in which something may be wrong, as it changes the circuit.
pub(super) struct Way {
    /// By its place among all that can be wrong.
    pub entry: usize,
    pub weight: f64,
    /// What is changed with power on. With several, it is somewhere between them.
    pub hot: Vec<Change>,
    /// The same without power.
    pub cold: Vec<Vec<Bend>>,
    /// How likely it does something else than these say, with power on.
    pub vague: f64,
    /// A diode that is turned or gone.
    pub diode: Option<u32>,
    /// A leg that isn't joined to its pad.
    pub joint: Option<PadRef>,
}

/// Something that can be wrong, with the ways in which it can be.
pub(super) struct Found {
    pub wrong: Wrong,
    pub weight: f64,
    pub spots: Vec<Spot>,
    pub ways: Vec<Way>,
}

impl Bench<'_> {
    /// The volts of a regulator whose resistor has so many times its value.
    fn graded(set: &Set, part: u32, times: f64) -> Option<f64> {
        let own: Vec<(f64, f64)> = set.graded.iter().filter(|g| g.0 == part).map(|g| (g.1.ln(), g.2)).collect();
        let x = times.ln();
        let i = own.iter().position(|g| g.0 >= x).unwrap_or(own.len().checked_sub(1)?).max(1);
        let (a, b) = (own.get(i - 1)?, own.get(i)?);
        let part = ((x - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
        Some(a.1 + (b.1 - a.1) * part)
    }

    /// A regulator that makes another voltage.
    fn makes(&self, element: usize, volts: f64) -> (usize, Does) {
        (element, match self.elements[element].does {
            Does::Linear { drop, ohms, .. } => Does::Linear { volts, drop, ohms },
            Does::Switching { loss, is_up, .. } => Does::Switching { volts, loss, is_up },
            does => does,
        })
    }

    /// What a resistor does that has so many times its value.
    pub(super) fn with_value(&self, part: u32, times: f64) -> Change {
        let own = self.elements.iter().enumerate().filter(|(_, e)| e.part == part);
        let mut does: Vec<(usize, Does)> = own.filter_map(|(i, e)| match e.does {
            Does::Resistor { ohms } => Some((i, Does::Resistor { ohms: ohms * times })),
            _ => None,
        }).collect();
        does.extend(self.sets.iter().filter_map(|s| Some(self.makes(s.element, Bench::graded(s, part, times)?))));
        Change { does, ..Change::default() }
    }

    pub(super) fn value_bends(&self, cold: &Cold, part: u32, times: f64) -> Vec<Bend> {
        let own = self.elements.iter().enumerate().filter(|(_, e)| e.part == part && matches!(e.does, Does::Resistor { .. }));
        let mut out = cold.without(self, own.map(|e| e.0), None);
        out.iter_mut().for_each(|b| b.by = b.by.map(|g| -g / times + g));
        out
    }

    /// Two nets that are joined. What sets a regulator counts too.
    pub(super) fn with_joined(&self, a: NetId, b: NetId) -> (Change, f64) {
        let view = self.view();
        let end = |n: NetId| if view.roles.kind(n) == NetKind::Ground { End::Ground } else { End::Net(n) };
        let more = vec![Element { part: NOBODY, does: Does::Resistor { ohms: SHORT }, ends: vec![end(a), end(b)] }];
        let is_same = |x: NetId, y: NetId| x == y || view.roles.kind(x) == NetKind::Ground && view.roles.kind(y) == NetKind::Ground;
        let mut change = Change { more, ..Change::default() };
        let mut vague = 0.0;
        for set in &self.sets {
            let joins = |part: u32| {
                let nets: Vec<NetId> = view.by_net(part, |_| true).iter().map(|p| view.net(p[0])).collect();
                matches!(nets[..], [x, y] if is_same(x, a) && is_same(y, b) || is_same(x, b) && is_same(y, a))
            };
            let own = set.broken.iter().find(|o| matches!(o.0, Fault::Shorted(p) if joins(p)));
            if let Some(&(_, volts)) = own {
                change.does.push(self.makes(set.element, volts));
            } else if self.looks_at(set).is_some_and(|n| is_same(n, a) || is_same(n, b)) {
                // Nobody knows what it makes of that.
                vague = 0.6;
            }
        }
        (change, vague)
    }

    /// The net at which a regulator looks, between the resistors that set it.
    fn looks_at(&self, set: &Set) -> Option<NetId> {
        let view = self.view();
        let part = self.elements[set.element].part;
        let by = |n: NetId| view.on(n).iter().filter(|r| set.by.iter().any(|b| b.0 == r.part)).count();
        let own = view.pads(part).map(|r| view.net(r)).filter(|n| view.roles.kind(*n) == NetKind::Signal);
        own.max_by_key(|n| by(*n)).filter(|n| by(*n) > 0)
    }

    /// The pins of a part with their nets, where only one pad is on the net. Two pads on one net are joined inside.
    fn single_pins(&self, part: u32) -> Vec<PadRef> {
        let view = self.view();
        let is_real = |r: PadRef| view.footprint(part).pads.get(r.pad as usize).is_some_and(|p| p.kind != PadKind::Mechanical);
        view.by_net(part, is_real).into_iter().filter(|pads| pads.len() == 1).map(|pads| pads[0]).collect()
    }

    /// A leg that isn't joined to its pad: each way that its chip may take it.
    fn unjoined(&self, cold: &Cold, r: PadRef) -> Vec<Way> {
        /// Numbers of places inside of a part that nothing else uses.
        const INSIDE: u8 = 200;
        let view = self.view();
        let own: Vec<(usize, &Element)> = self.elements.iter().enumerate().filter(|(_, e)| e.part == r.part).collect();
        let here: Vec<usize> = own.iter().filter(|(_, e)| e.ends.contains(&End::Pad(r))).map(|o| o.0).collect();
        let bends = cold.without(self, here.iter().copied(), Some(r));
        let way = |hot: Vec<Change>, weight: f64, vague: f64| Way { entry: 0, weight, hot, cold: vec![bends.clone()], vague, diode: None, joint: Some(r) };
        let is_maker = |e: &Element| matches!(e.does, Does::Linear { .. } | Does::Switching { .. });
        let off = || Change { does: own.iter().filter(|o| is_maker(o.1)).map(|o| (o.0, NOTHING)).collect(), ..Change::default() };
        if let Some(set) = self.sets.iter().find(|s| self.elements[s.element].part == r.part && self.looks_at(s) == Some(view.net(r))) {
            // Without what it looks at, it gives all it can, or protects itself.
            let most = set.broken.iter().map(|b| b.1).max_by(|a, b| a.abs().total_cmp(&b.abs()));
            if let Some(most) = most {
                let full = Change { does: vec![self.makes(set.element, most)], ..Change::default() };
                return vec![way(vec![full.clone()], 0.5, 0.0), way(vec![off()], 0.3, 0.0), way(vec![off(), full], 0.2, 0.0)];
            }
        }
        if own.iter().any(|(_, e)| is_maker(e) && self.enables(e).contains(&view.net(r))) {
            return vec![way(vec![off()], 1.0, 0.0)];
        }
        if here.is_empty() {
            return vec![way(Vec::new(), 1.0, 0.0)];
        }
        // Without its ground a regulator gives nothing, or lets everything through.
        if own.iter().any(|(_, e)| is_maker(e) && e.ends.get(2) == Some(&End::Pad(r))) {
            let passes = own.iter().filter(|(_, e)| is_maker(e)).map(|(_, e)| Element {
                part: r.part, does: Does::Resistor { ohms: 1.0 }, ends: vec![e.ends[0], e.ends[1]],
            });
            let through = Change { more: passes.collect(), ..off() };
            return vec![way(vec![off()], 0.6, 0.0), way(vec![off(), through], 0.4, 0.0)];
        }
        let ends = here.iter().map(|&i| {
            let ends = &self.elements[i].ends;
            let to = |end: &End| if *end == End::Pad(r) { End::Inside(r.part, INSIDE + (r.pad % 50) as u8) } else { *end };
            (i, ends.iter().map(to).collect())
        });
        // A gate that nothing holds does what it likes.
        let is_gate = own.iter().any(|(_, e)| matches!(e.does, Does::Field { .. }) && e.ends[1] == End::Pad(r));
        vec![way(vec![Change { ends: ends.collect(), ..Change::default() }], 1.0, if is_gate { 0.5 } else { 0.0 })]
    }

    /// Everything that can be wrong. What hangs on the mains is left out.
    pub(super) fn all_faults(&self, cold: &Cold) -> Vec<Found> {
        let view = self.view();
        let mains = self.mains();
        let on_mains = |p: u32| view.pads(p).any(|r| mains.contains(&view.net(r)));
        let mut out: Vec<Found> = Vec::new();
        let of = |part: u32| self.elements.iter().enumerate().filter(move |(_, e)| e.part == part).map(|(i, _)| i);
        let way = |hot: Vec<Change>, cold: Vec<Vec<Bend>>| Way { entry: 0, weight: 1.0, hot, cold, vague: 0.0, diode: None, joint: None };

        // Parts that are missing, dead or turned round.
        let (jobs, _) = self.jobs(&Ask::default(), &BTreeMap::new());
        for job in jobs.into_iter().filter(|j| j.how != How::Shorted) {
            let kind = view.part_kind(job.part);
            let is_dead = job.how == How::Open && matches!(kind, Kind::Chip | Kind::Regulator | Kind::Transistor);
            let is_diode = matches!(kind, Kind::Diode | Kind::Led);
            let (wrong, weight) = match job.how {
                How::Turned => (Wrong::Turned(job.part), 1.0),
                // Regulators die more often than others.
                _ if is_dead => (Wrong::Dead(job.part), if kind == Kind::Regulator { 2.0 } else { 1.0 }),
                _ => (Wrong::Open(job.part), 1.0),
            };
            let bends = if job.how == How::Open && !is_dead { cold.without(self, of(job.part), None) } else { Vec::new() };
            let does_something = |i: &usize| !matches!(self.elements[*i].does, Does::Capacitor { .. });
            let hot = if job.how == How::Turned || of(job.part).any(|i| does_something(&i)) { vec![job.change] } else { Vec::new() };
            let way = Way { diode: is_diode.then_some(job.part), ..way(hot, vec![bends]) };
            out.push(Found { wrong, weight, spots: Vec::new(), ways: vec![way] });
        }

        // Legs that aren't soldered.
        for part in (0..self.parts.len() as u32).filter(|p| !view.is_absent(*p) && !on_mains(*p)) {
            let kind = view.part_kind(part);
            if matches!(kind, Kind::Graphic | Kind::Fiducial | Kind::MountingHole | Kind::TestPoint | Kind::NetTie | Kind::Shield | Kind::Capacitor) {
                continue;
            }
            let is_feed = self.inputs.iter().any(|i| i.part == Some(part));
            if view.by_net(part, |_| true).len() < 3 && !is_feed {
                continue;
            }
            for r in self.single_pins(part) {
                out.push(Found { wrong: Wrong::Joint(r), weight: 1.0, spots: Vec::new(), ways: self.unjoined(cold, r) });
            }
        }

        // Resistors of another value.
        for part in (0..self.parts.len() as u32).filter(|p| view.part_kind(*p) == Kind::Resistor && !on_mains(*p)) {
            // One of less than an ohm is a wire.
            if !of(part).any(|i| matches!(self.elements[i].does, Does::Resistor { ohms } if ohms >= 1.0)) || view.is_absent(part) {
                continue;
            }
            let pairs = STEPS.windows(2).filter(|s| !(s[0] < 1.0 && s[1] > 1.0));
            let ways = pairs.map(|s| way(s.iter().map(|t| self.with_value(part, *t)).collect(), s.iter().map(|t| self.value_bends(cold, part, *t)).collect()));
            out.push(Found { wrong: Wrong::Value(part), weight: 1.0, spots: Vec::new(), ways: ways.collect() });
        }
        for set in &self.sets {
            for &(fault, volts) in &set.broken {
                let Fault::Swapped(a, b) = fault else { continue };
                let ohms = |p: u32| of(p).find_map(|i| if let Does::Resistor { ohms } = self.elements[i].does { Some(ohms) } else { None });
                let (Some(x), Some(y)) = (ohms(a), ohms(b)) else { continue };
                let mut change = self.with_value(a, y / x);
                change.does.extend(self.with_value(b, x / y).does);
                change.does.retain(|d| matches!(d.1, Does::Resistor { .. }));
                change.does.push(self.makes(set.element, volts));
                let bends = [self.value_bends(cold, a, y / x), self.value_bends(cold, b, x / y)].concat();
                out.push(Found { wrong: Wrong::Swapped(a, b), weight: 1.0, spots: Vec::new(), ways: vec![way(vec![change], vec![bends])] });
            }
        }

        // Solder between pads, and parts that are shorted inside.
        let none = cold.bent(&[]);
        for ((a, b), spots) in self.spots() {
            // What is joined anyway takes no harm.
            if mains.contains(&a) || mains.contains(&b) || cold.ohms(cold.net(a), cold.net(b), &none).1 < 0.5 {
                continue;
            }
            let (change, vague) = self.with_joined(a, b);
            let bends = vec![Bend { a: cold.net(a), b: cold.net(b), by: [SOLDER; 2] }];
            let weight = spots.iter().map(Spot::weight).sum::<f64>().min(2.5);
            out.push(Found { wrong: Wrong::Joined(a, b), weight, spots, ways: vec![Way { vague, ..way(vec![change], vec![bends]) }] });
        }
        out
    }

    /// Nets that solder may join, and where: the nearest pads first. Ground stands first in its pairs.
    pub(super) fn spots(&self) -> Vec<((NetId, NetId), Vec<Spot>)> {
        let view = self.view();
        let ground = self.main_ground();
        let of = |n: NetId| if view.roles.kind(n) == NetKind::Ground { ground } else { n };
        let mut all: HashMap<(NetId, NetId), Vec<Spot>> = HashMap::new();
        let mut add = |a: NetId, b: NetId, spot: Spot| {
            let (a, b) = (of(a), of(b));
            if a != b && a != NetId::NONE && b != NetId::NONE {
                let key = if a == ground || b != ground && a < b { (a, b) } else { (b, a) };
                all.entry(key).or_default().push(spot);
            }
        };
        // Each pad as a box.
        struct Lies { r: PadRef, net: NetId, at: [f64; 2], half: [f64; 2], sides: [bool; 2] }
        let mut pads: Vec<Lies> = Vec::new();
        for part in (0..self.parts.len() as u32).filter(|p| !view.is_absent(*p)) {
            let f = view.footprint(part);
            if matches!(view.part_kind(part), Kind::Graphic | Kind::Fiducial | Kind::MountingHole | Kind::NetTie) {
                continue;
            }
            for r in view.pads(part).filter(|r| view.net(*r) != NetId::NONE) {
                let Some(p) = f.pads.get(r.pad as usize).filter(|p| p.kind != PadKind::Mechanical) else { continue };
                let size = p.stack.on(f.side).size;
                let (sin, cos) = p.angle.sin_cos();
                let (x, y) = (f64::from(size.x) * 0.5e-6, f64::from(size.y) * 0.5e-6);
                let half = [(x * cos).abs() + (y * sin).abs(), (x * sin).abs() + (y * cos).abs()];
                let is_through = p.drill.is_some();
                let is_back = f.side == Layer::B_CU;
                pads.push(Lies { r, net: view.net(r), at: [f64::from(p.position.x) * 1e-6, f64::from(p.position.y) * 1e-6], half, sides: [is_through || !is_back, is_through || is_back] });
            }
        }
        let gap = |a: &Lies, b: &Lies| {
            let own = [0, 1].map(|k| ((a.at[k] - b.at[k]).abs() - a.half[k] - b.half[k]).max(0.0));
            own[0].hypot(own[1])
        };
        pads.sort_by(|a, b| a.at[0].total_cmp(&b.at[0]));
        let widest = pads.iter().map(|p| p.half[0]).fold(0.0, f64::max);
        let mut near: Vec<(usize, usize, f64)> = Vec::new();
        let mut least: HashMap<u32, f64> = HashMap::new();
        for (i, a) in pads.iter().enumerate() {
            for (j, b) in pads.iter().enumerate().skip(i + 1) {
                if b.at[0] - a.at[0] > a.half[0] + widest + PINS {
                    break;
                }
                if a.net == b.net || !(a.sides[0] && b.sides[0] || a.sides[1] && b.sides[1]) {
                    continue;
                }
                let mm = gap(a, b);
                let is_same = a.r.part == b.r.part;
                if mm < if is_same { PINS } else { REACHES } {
                    if is_same {
                        let own = least.entry(a.r.part).or_insert(mm);
                        *own = own.min(mm);
                    }
                    near.push((i, j, mm));
                }
            }
        }
        for (i, j, mm) in near {
            let (a, b) = (&pads[i], &pads[j]);
            // Not over the head of a pin between them.
            if a.r.part == b.r.part && mm > 1.5 * least[&a.r.part] + 0.05 {
                continue;
            }
            add(a.net, b.net, Spot::Pads { a: a.r, b: b.r, mm });
        }
        // Parts that conduct where they shouldn't.
        for part in (0..self.parts.len() as u32).filter(|p| !view.is_absent(*p)) {
            let kind = view.part_kind(part);
            let nets: Vec<NetId> = view.by_net(part, |_| true).iter().map(|p| view.net(p[0])).collect();
            match (kind, &nets[..]) {
                (Kind::Capacitor | Kind::Diode | Kind::Led | Kind::Protection | Kind::Resistor, [a, b]) => add(*a, *b, Spot::Inside(part)),
                _ => {}
            }
            let own = self.elements.iter().filter(|e| e.part == part);
            let mut done: BTreeSet<(NetId, NetId)> = BTreeSet::new();
            for e in own.filter(|_| matches!(kind, Kind::Transistor | Kind::Regulator | Kind::Chip)) {
                let ends = match e.does {
                    Does::Field { .. } | Does::Bipolar { .. } => [0, 2],
                    Does::Linear { .. } | Does::Switching { .. } | Does::Load { .. } => [0, 1],
                    _ => continue,
                };
                let ground = Some(ground);
                let net = |k: usize| e.ends.get(k).and_then(|end| if *end == End::Ground { ground } else { end.net(&view) });
                if let (Some(a), Some(b)) = (net(ends[0]), net(ends[1])) {
                    if done.insert((of(a), of(b))) {
                        add(a, b, Spot::Inside(part));
                    }
                }
            }
        }
        let mut out: Vec<_> = all.into_iter().collect();
        for (_, spots) in &mut out {
            spots.sort_by(|a, b| b.weight().total_cmp(&a.weight()));
        }
        out.sort_by_key(|o| o.0);
        out
    }

    /// The ground with the most pads.
    pub(super) fn main_ground(&self) -> NetId {
        let view = self.view();
        let own = (0..self.board.nets.len() as u32).map(NetId).filter(|n| view.roles.kind(*n) == NetKind::Ground);
        own.max_by_key(|n| (view.on(*n).len(), std::cmp::Reverse(n.0))).unwrap_or(NetId::NONE)
    }

    /// The supply of a chip on this net, which pulls it up where the chip does. Ground if there is none.
    pub(super) fn high_of(&self, net: NetId, volts: &[f64]) -> Option<End> {
        let view = self.view();
        let chip = view.on(net).iter().map(|r| r.part).find(|p| view.part_kind(*p).is_chip() && !view.is_absent(*p))?;
        let own = view.pads(chip).filter(|r| view.kind(*r) == NetKind::Supply).map(|r| view.net(r));
        let high = own.filter(|n| volts[n.0 as usize] > 1.0).min_by(|a, b| volts[a.0 as usize].total_cmp(&volts[b.0 as usize]));
        Some(high.map_or(End::Ground, End::Net))
    }

    /// Nets whose volts a program has in its hands: those that it drives, and what hangs on them.
    pub(super) fn in_hands(&self, goods: &super::Goods) -> BTreeSet<NetId> {
        let volts = &goods.right[0].volts;
        let mut out = self.driven();
        let hangs = |net: NetId, to: End| Element { part: NOBODY, does: Does::Resistor { ohms: DRIVES }, ends: vec![End::Net(net), to] };
        for is_high in [false, true] {
            let to = |n: NetId| if is_high { self.high_of(n, volts).unwrap_or(End::Ground) } else { End::Ground };
            let more = out.iter().map(|n| hangs(*n, to(*n))).filter(|e| e.ends[0] != e.ends[1]).collect();
            let Some((now, _)) = self.volts_with(goods, &Change { more, ..Change::default() }, 0) else { continue };
            out.extend((1..now.len()).filter(|n| (now[*n] - volts[*n]).abs() > 0.1).map(|n| NetId(n as u32)));
        }
        out
    }

    /// Nets that a program or a chip drives in a way that isn't simulated.
    pub(super) fn driven(&self) -> BTreeSet<NetId> {
        use ecad_schematic::PinKind::*;
        let view = self.view();
        let told: BTreeSet<End> = self.elements.iter().flat_map(|e| e.ends.iter().copied()).collect();
        let mut out = BTreeSet::new();
        for part in (0..self.parts.len() as u32).filter(|p| !view.is_absent(*p) && matches!(view.part_kind(*p), Kind::Chip | Kind::Regulator)) {
            for r in view.pads(part).filter(|r| view.kind(*r) == NetKind::Signal && !told.contains(&End::Pad(*r))) {
                let is_held = is_called(&view.pin(r), &["EN", "FB", "ADJ", "VFB", "NRST", "RESET", "RST"]);
                match view.roles.pad(r).pin {
                    Some(Output | Bidirectional | TriState | OpenCollector | OpenEmitter) if !is_held => {}
                    None | Some(Unspecified) if !is_held => {}
                    _ => continue,
                }
                out.insert(view.net(r));
            }
        }
        out
    }
}

/// How much of all that goes wrong is of this kind.
pub(super) fn share(wrong: &Wrong) -> (usize, f64) {
    match wrong {
        Wrong::Open(_) | Wrong::Joint(_) => (0, OPENS),
        Wrong::Joined(..) => (1, JOINED),
        Wrong::Turned(_) => (2, TURNED),
        Wrong::Value(_) => (3, VALUES),
        Wrong::Dead(_) => (4, DEAD),
        Wrong::Swapped(..) => (5, SWAPPED),
        Wrong::Nothing => (6, 0.0),
    }
}

//! "Why doesn't my board work?": a board that does nothing, and a person with a multimeter.
//!
//! Each thing that can be wrong is built into the simulated board once: joints that are open, pads that solder joins,
//! parts that are turned round, dead, or of another value. So it is known what a meter would show at each place then.
//! After each reading, the faults that fit it gain and the others lose (Bayes), and the next place is the one
//! whose reading is expected to tell the most. No reading rules anything out for good, as people slip and meters lie.
//!
//! `cold.rs` is the board without power, `faults.rs` what can be wrong, `judge.rs` what readings tell, `words.rs` what
//! is said, and `practice.rs` hides a fault for somebody to find, which also measures how good this is.

mod clamps;
mod cold;
mod faults;
mod judge;
mod practice;
mod told;
mod words;

pub use judge::{Line, Outcome, Suspect};
pub use practice::{Hidden, Slip};
pub use told::Seen;
pub use words::{ohms, reading};

use crate::element::{Curve, Does, Element, End};
use crate::fault::NOTHING;
use crate::first::{Reach, Tips};
use crate::input::NOBODY;
use crate::report::{all_pins, filled};
use crate::trial::{Change, Job, Still};
use crate::{Bench, GoesOn, Settings, State, Work};
use clamps::{Clamps, cap};
use cold::{Bend, Bent, Cold, Node};
use ecad_board::{Board, NetId};
use ecad_intent::Intent;
use ecad_roles::{Drawn, Kind, NetKind, PadRef, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_schematic::Design;
use faults::Way;
use judge::{Axis, Expect};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use told::Stops;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Something that is wrong with a board.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Wrong {
    /// A part with two ends that is missing, broken, or not soldered at one of them.
    Open(u32),
    /// A leg of a part that isn't joined to its pad.
    Joint(PadRef),
    /// Two nets that are joined, by solder or through a broken part. Ground comes first.
    Joined(NetId, NetId),
    /// The wrong way round.
    Turned(u32),
    /// A resistor of another value.
    Value(u32),
    /// Two resistors, each in the place of the other.
    Swapped(u32, u32),
    /// A chip or a transistor that does nothing.
    Dead(u32),
    /// Nothing that a meter could find while the board is at rest.
    Nothing,
}

impl Wrong {
    /// The part that is wrong itself: one looks at it and puts in a new one, whatever it is.
    fn itself(self) -> Option<u32> {
        match self {
            Wrong::Open(p) | Wrong::Turned(p) | Wrong::Value(p) | Wrong::Dead(p) => Some(p),
            _ => None,
        }
    }

    /// The part to look at.
    pub fn part(self) -> Option<u32> {
        match self {
            Wrong::Open(p) | Wrong::Turned(p) | Wrong::Value(p) | Wrong::Swapped(p, _) | Wrong::Dead(p) => Some(p),
            Wrong::Joint(r) => Some(r.part),
            Wrong::Joined(..) | Wrong::Nothing => None,
        }
    }
}

/// Where two nets may be joined.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    /// Between two pads, this far from each other.
    Pads { a: PadRef, b: PadRef, mm: f64 },
    /// Inside or under a part.
    Inside(u32),
}

impl Spot {
    /// How likely it is there. Solder likes small gaps.
    fn weight(&self) -> f64 {
        match self {
            Spot::Pads { mm, .. } => 1.0 / (1.0 + (mm / 0.25).powi(2)),
            Spot::Inside(_) => 0.3,
        }
    }

    /// The parts to look at.
    pub fn parts(&self) -> Vec<u32> {
        match self {
            Spot::Pads { a, b, .. } if a.part == b.part => vec![a.part],
            Spot::Pads { a, b, .. } => vec![a.part, b.part],
            Spot::Inside(p) => vec![*p],
        }
    }
}

/// What to measure.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Take {
    /// Volts from ground to a net, with power.
    Volts(NetId),
    /// Ohms between two nets, without power. Ground comes first.
    Ohms(NetId, NetId),
    /// The range for diodes, without power, with the red tip at the anode of this part.
    Diode(u32),
    /// The range for diodes from ground to a signal, without power, with the red tip on ground.
    Clamp(NetId),
    /// Ohms from the leg of a part to another leg or pad of its net, without power.
    Joint(PadRef),
}

impl Take {
    pub fn has_power(self) -> bool {
        matches!(self, Take::Volts(_))
    }
}

/// One place to measure.
#[derive(Clone, PartialEq, Debug)]
pub struct Place {
    pub take: Take,
    /// What to do, in a few words.
    pub title: String,
    pub tips: Tips,
    /// The leg at the black tip, if it may be loose too.
    also: Option<PadRef>,
    good: Expect,
    axis: Axis,
}

/// Something that may be wrong, in words.
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub wrong: Wrong,
    /// What is wrong, as a sentence without its full stop.
    pub says: String,
    /// What to do about it, in sentences.
    pub cure: String,
    /// Where to look, the likeliest first.
    pub parts: Vec<u32>,
    /// What a meter shows at no other place than at the joint itself.
    pub is_unseen: bool,
}

/// One way in which an entry changes the board.
#[derive(Clone, PartialEq, Debug)]
struct Guess {
    entry: u32,
    weight: f64,
    stops: Stops,
}

/// What can be wrong with a board and what a meter shows then, kept without the board.
#[derive(Clone, PartialEq, Debug)]
pub struct Hunt {
    /// What can hurt people or things. To be read first.
    pub cautions: Vec<String>,
    /// How to give it power.
    pub feeds: Vec<String>,
    /// Whether nothing is measured with power, as the board is made for the mains.
    pub is_cold: bool,
    pub places: Vec<Place>,
    pub entries: Vec<Entry>,
    /// Parts of which one can see whether they do their job.
    pub can_fail: Vec<u32>,
    /// Faults that were not simulated, to save time.
    pub left_out: usize,
    /// The sources that it is not fed from, by their elements.
    unplugged: Vec<usize>,
    /// By entry: what is looked at together, such as all that can be wrong with one part itself.
    lines: Vec<u32>,
    guesses: Vec<Guess>,
    /// For each place, the guesses with which it shows something else than on a good board.
    changed: Vec<Vec<(u32, Expect)>>,
}

/// So many times a circuit is solved at most.
const MOST: usize = 6000;
/// More elements than this make a large board, and then it is so many.
const LARGE: usize = 700;
const FEWER: usize = 1200;
/// What a meter resists on volts, in ohms.
const METER: f64 = 10e6;
/// What may pull a net up that nothing holds, such as a pin of a chip.
const PULLS: f64 = 3.3e6;
/// A chip without its program takes this part of what it is taken to need.
const IDLE: f64 = 0.05;
/// A meter on volts is off by this part of what it reads and by so many volts.
const OFF: (f64, f64) = (0.01, 0.015);
/// What a broken board does is known this much worse, as a part of what changes.
const ROUGHLY: f64 = 0.05;

/// The boards that all others are compared with: with a meter of the usual kind, and with other loads and leaks.
struct Goods {
    right: [State; 2],
    most: State,
    meters: [Vec<Element>; 2],
    loads: Vec<(usize, Does)>,
    gives: Vec<Option<f64>>,
    /// Inputs that have no power yet.
    unplugged: Vec<(usize, Does)>,
}

impl Goods {
    fn still(&self, k: usize) -> Still<'_> {
        Still { right: &self.right[k], most: &self.most, meters: &self.meters[k], gives: &self.gives }
    }

    /// The change with what is always so. `k`: with which of the two boards it is compared.
    fn with(&self, change: &Change, k: usize) -> Change {
        let mut out = change.clone();
        let loads = self.loads.iter().filter(|_| k == 1);
        let own: BTreeSet<usize> = change.does.iter().map(|d| d.0).collect();
        // What is broken stays so.
        out.does.extend(loads.chain(&self.unplugged).filter(|l| !own.contains(&l.0)));
        out
    }
}

impl Bench<'_> {
    fn goods(&self, unplugged: &[usize], most: State) -> Result<Goods, String> {
        let view = self.view();
        let normal = self.run_without(unplugged)?;
        let high = self.supplies(&normal).into_iter().filter(|s| s.volts > 0.3).max_by(|a, b| a.volts.total_cmp(&b.volts)).map(|s| s.net);
        let is_chip = |n: NetId| view.on(n).iter().any(|r| matches!(view.part_kind(r.part), Kind::Chip | Kind::Regulator | Kind::Transistor));
        let own: Vec<NetId> = (1..self.board.nets.len() as u32).map(NetId).filter(|n| view.roles.kind(*n) != NetKind::Ground && !view.on(*n).is_empty()).collect();
        let hangs = |n: NetId, ohms: f64, to: End| Element { part: NOBODY, does: Does::Resistor { ohms }, ends: vec![End::Net(n), to] };
        let usual: Vec<Element> = own.iter().map(|n| hangs(*n, METER, End::Ground)).collect();
        let other = own.iter().map(|&n| match high {
            Some(high) if is_chip(n) && view.roles.kind(n) == NetKind::Signal => hangs(n, PULLS, End::Net(high)),
            _ => hangs(n, PULLS, End::Ground),
        });
        let other: Vec<Element> = other.filter(|e| e.ends[0] != e.ends[1]).collect();
        let loads = self.elements.iter().enumerate().filter_map(|(i, e)| match e.does {
            Does::Load { normal, most, volts } => Some((i, Does::Load { normal: normal * IDLE, most, volts })),
            _ => None,
        });
        let mut goods = Goods {
            right: [normal.clone(), normal],
            gives: (0..self.inputs.len()).map(|i| self.gives(i, &most, None)).collect(),
            most,
            meters: [usual, other],
            loads: loads.collect(),
            unplugged: unplugged.iter().map(|i| (*i, NOTHING)).collect(),
        };
        for k in 0..2 {
            let job = Job::of(NOBODY, goods.with(&Change::default(), k));
            let state = self.settle(&job, Work::Normal, &BTreeMap::new(), &goods.still(k))?.state;
            goods.right[k] = state;
        }
        Ok(goods)
    }

    /// The volts of all nets with something changed, compared with one of the two good boards, and the elements that are blown then.
    fn volts_with(&self, goods: &Goods, change: &Change, k: usize) -> Option<(Vec<f64>, BTreeSet<usize>)> {
        let job = Job::of(NOBODY, goods.with(change, k));
        let now = self.settle(&job, Work::Normal, &BTreeMap::new(), &goods.still(k)).ok()?;
        now.state.volts.iter().all(|v| v.is_finite()).then_some((now.state.volts, now.gone))
    }

    /// What can be wrong with this board, and what a meter would show. `goes_on` hears how many of how many circuits
    /// are solved, and ends it early if it gives `false`.
    pub fn hunt(&self, goes_on: &GoesOn) -> Result<Hunt, String> {
        if self.inputs.is_empty() {
            return Err("no supply was found on this board, so there is nothing to power up".into());
        }
        let view = self.view();
        let is_cold = self.has_mains();
        let most = self.run_changed(Work::Most, &|_| None, None)?;
        let fed = self.starts_with(&most);
        let goods = self.goods(&fed.unplugged, most)?;
        let cold = Cold::of(self);
        let mut found = self.all_faults(&cold);
        // What is wrong with one part stands together.
        found.sort_by_key(|f| f.wrong.itself().unwrap_or(NOBODY));
        for (i, f) in found.iter_mut().enumerate() {
            f.ways.iter_mut().for_each(|w| w.entry = i);
        }

        // Every circuit that is asked for, the likeliest first. A change that can't be seen needs none.
        let is_silent = |c: &Change| {
            let at = |s: &State, end: End| end.net(&view).map_or(0.0, |n| s.volts[n.0 as usize]);
            let same = |a: End, b: End| goods.right.iter().all(|s| (at(s, a) - at(s, b)).abs() < 2e-3);
            let values = c.does.iter().all(|(i, does)| {
                let e = &self.elements[*i];
                matches!((does, e.does), (Does::Resistor { ohms }, Does::Resistor { .. }) if *ohms < 1e8) && same(e.ends[0], e.ends[1])
            });
            values && c.ends.is_empty() && c.more.iter().all(|e| same(e.ends[0], e.ends[1]))
        };
        let mut asked: Vec<(usize, usize, usize, f64)> = Vec::new();
        for (i, f) in found.iter().enumerate() {
            for (j, w) in f.ways.iter().enumerate() {
                let own = w.hot.iter().enumerate().filter(|(_, c)| !is_cold && !is_silent(c));
                asked.extend(own.map(|(k, _)| (i, j, k, f.weight)));
            }
        }
        asked.sort_by(|a, b| b.3.total_cmp(&a.3));
        let limit = if self.elements.len() > LARGE { FEWER } else { MOST };
        let left_out = asked.len().saturating_sub(limit);
        let late: BTreeSet<(usize, usize, usize)> = asked.split_off(asked.len().min(limit)).into_iter().map(|a| (a.0, a.1, a.2)).collect();
        let done = AtomicUsize::new(0);
        type Solved = [Option<(Vec<f64>, BTreeSet<usize>)>; 2];
        let solved: Option<HashMap<(usize, usize, usize), Solved>> = asked.par_iter().map(|&(i, j, k, _)| {
            if !goes_on(done.fetch_add(1, Ordering::Relaxed), asked.len()) {
                return None;
            }
            let change = &found[i].ways[j].hot[k];
            Some(((i, j, k), [0, 1].map(|b| self.volts_with(&goods, change, b))))
        }).collect();
        let solved = solved.ok_or("it was stopped")?;

        // Where to measure.
        let reach = Reach::new(view);
        let ground = self.main_ground();
        let mut places: Vec<Place> = Vec::new();
        let driven = if is_cold { BTreeSet::new() } else { self.in_hands(&goods) };
        let spreads = if is_cold { None } else { self.spreads(&goods.right[0], 120).ok() };
        let high = goods.right[0].volts.iter().copied().fold(0.0, f64::max).max(1.0);
        let low = goods.right[0].volts.iter().copied().fold(-high, f64::min);
        let hot_axis = Axis::volts(1.3 * low - 0.3, 1.3 * high + 0.3);
        let usual = |net: NetId, lows: f64, highs: f64, change: f64, vague: f64| {
            let middle = (lows + highs) / 2.0;
            let spread = spreads.as_ref().and_then(|s| s.nets.iter().find(|s| s.net == net)).map_or(0.02 * middle.abs(), |s| s.likely / 2.0);
            let own = OFF.0 * middle.abs() + OFF.1;
            let sigma = (own * own + spread * spread + (ROUGHLY * change).powi(2)).sqrt();
            let vague = if driven.contains(&net) { vague.max(0.5) } else { vague };
            Expect::between(lows, highs, sigma, vague)
        };

        let volts_at = |net: NetId, all: &[&Vec<f64>], vague: f64| {
            let own = || all.iter().map(|v| v[net.0 as usize]);
            let (a, b) = (own().fold(f64::MAX, f64::min), own().fold(f64::MIN, f64::max));
            let right = goods.right[0].volts[net.0 as usize];
            // A net that nothing holds is mostly where the meter pulls it.
            usual(net, a, b, ((a + b) / 2.0 - right).abs(), vague).mostly(all[0][net.0 as usize])
        };
        let goods_volts = [&goods.right[0].volts, &goods.right[1].volts];
        let nets: Vec<NetId> = (1..self.board.nets.len() as u32).map(NetId).filter(|n| view.roles.kind(*n) != NetKind::Ground && view.on(*n).len() > 1).collect();
        let mains = self.mains();
        let nets: Vec<NetId> = nets.into_iter().filter(|n| !mains.contains(n)).collect();
        for &net in nets.iter().filter(|_| !is_cold) {
            if let Some(tips) = reach.tips(net) {
                places.push(Place { take: Take::Volts(net), title: self.asks(Take::Volts(net), None), tips, also: None, good: volts_at(net, &goods_volts, 0.0), axis: hot_axis });
            }
        }
        // Across each part with two ends, from each net to ground, and where solder may join two nets.
        let none = cold.bent(&[]);
        let mut pairs: BTreeMap<(NetId, NetId), Option<u32>> = BTreeMap::new();
        let of = |n: NetId| if view.roles.kind(n) == NetKind::Ground { ground } else { n };
        let pair = |a: NetId, b: NetId| if of(a) == ground || of(b) != ground && of(a) < of(b) { (of(a), of(b)) } else { (of(b), of(a)) };
        for &net in &nets {
            pairs.insert((ground, net), None);
        }
        for part in (0..self.parts.len() as u32).filter(|p| !view.is_absent(*p)) {
            let own = view.by_net(part, |_| true);
            if let [a, b] = &own[..] {
                let key = pair(view.net(a[0]), view.net(b[0]));
                let is_good = reach.of(a[0]).is_some() && reach.of(b[0]).is_some();
                if key.0 != key.1 && is_good && !mains.contains(&key.0) && !mains.contains(&key.1) {
                    pairs.entry(key).or_insert(Some(part));
                }
            }
        }
        for f in &found {
            if let Wrong::Joined(a, b) = f.wrong {
                pairs.entry((a, b)).or_insert(None);
            }
        }
        for (&(a, b), across) in &pairs {
            let Some(tips) = self.tips_between(&reach, ground, a, b, *across) else { continue };
            let good = Expect::ohms(cold.ohms(cold.net(a), cold.net(b), &none));
            places.push(Place { take: Take::Ohms(a, b), title: self.asks(Take::Ohms(a, b), None), tips, also: None, good, axis: Axis::OHMS });
        }
        let mut diodes: HashMap<u32, Lit> = HashMap::new();
        for part in 0..self.parts.len() as u32 {
            let Some(lit) = self.lit(&cold, part).filter(|l| reach.of(l.anode).is_some() && reach.of(l.cathode).is_some()) else { continue };
            let tips = Tips { red: lit.anode, black: lit.cathode };
            places.push(Place { take: Take::Diode(part), title: self.asks(Take::Diode(part), None), tips, also: None, good: lit.shows(&cold, &[], true), axis: Axis::DIODE });
            diodes.insert(part, lit);
        }
        let clamps = Clamps::of(self);
        for net in clamps.nets().into_iter().filter(|n| !mains.contains(n)) {
            let Some(tips) = reach.tips(net).map(|t| Tips { red: t.black, black: t.red }) else { continue };
            let take = Take::Clamp(net);
            places.push(Place { take, title: self.asks(take, None), tips, also: None, good: clamps.shows(&cold, net, Wrong::Nothing, &[]), axis: Axis::DIODE });
        }
        let joints: BTreeSet<PadRef> = found.iter().filter_map(|f| if let Wrong::Joint(r) = f.wrong { Some(r) } else { None }).collect();
        let mut covered: BTreeSet<PadRef> = BTreeSet::new();
        for &r in &joints {
            if covered.contains(&r) {
                continue;
            }
            if let Some(tips) = self.tips_joint(&reach, r, &joints, &covered) {
                let also = Some(tips.black).filter(|b| joints.contains(b));
                covered.extend(also);
                places.push(Place { take: Take::Joint(r), title: self.asks(Take::Joint(r), also), tips, also, good: Expect::ohms((0.0, 0.3)), axis: Axis::OHMS });
            }
        }

        // What each of them shows with each fault.
        let mut ways: Vec<(&Way, [f64; 2], Vec<Vec<f64>>)> = Vec::new();
        for (i, f) in found.iter().enumerate() {
            let sum: f64 = f.ways.iter().map(|w| w.weight).sum();
            for (j, w) in f.ways.iter().enumerate() {
                let mut vague = w.vague;
                let mut all: Vec<Vec<f64>> = Vec::new();
                for k in 0..w.hot.len() {
                    match solved.get(&(i, j, k)) {
                        Some(own) => for (b, one) in own.iter().enumerate() {
                            // The second board only says how far it may be off.
                            match one {
                                Some(one) => all.push(one.0.clone()),
                                None if b == 0 => vague = 1.0,
                                None => vague = f64::max(vague, 0.3),
                            }
                        },
                        None if late.contains(&(i, j, k)) => vague = 1.0,
                        None => all.extend(goods.right.iter().map(|s| s.volts.clone())),
                    }
                }
                ways.push((w, [f.weight * w.weight / sum, vague], all));
            }
        }
        let bents: Vec<Vec<(Bent, &Vec<Bend>)>> = ways.par_iter().map(|w| w.0.cold.iter().map(|b| (cold.bent(b), b)).collect()).collect();
        let nodes = |take: Take| -> Option<(Node, Node)> {
            let Take::Ohms(a, b) = take else { return None };
            Some((cold.net(a), cold.net(b)))
        };
        let changed: Vec<Vec<(u32, Expect)>> = places.par_iter().map(|place| {
            let mut own = Vec::new();
            for (g, (w, [_, vague], volts)) in ways.iter().enumerate() {
                let now = match place.take {
                    Take::Volts(net) => {
                        if volts.is_empty() && *vague == 0.0 {
                            continue;
                        }
                        let all: Vec<&Vec<f64>> = if volts.is_empty() { goods_volts.to_vec() } else { volts.iter().collect() };
                        volts_at(net, &all, *vague)
                    }
                    Take::Ohms(..) => {
                        let (a, b) = nodes(place.take).unwrap_or_default();
                        if !bents[g].iter().any(|(_, bends)| cold.is_near(a, bends) || cold.is_near(b, bends)) {
                            continue;
                        }
                        let all = bents[g].iter().map(|(bent, _)| cold.ohms(a, b, bent));
                        Expect::ohms(all.reduce(|x, y| (x.0.min(y.0), x.1.max(y.1))).unwrap_or_default())
                    }
                    Take::Diode(part) => {
                        let lit = &diodes[&part];
                        let bends = w.cold.first().map_or(&[][..], |b| &b[..]);
                        if w.diode != Some(part) && !lit.is_near(&cold, bends) {
                            continue;
                        }
                        lit.shows(&cold, bends, w.diode != Some(part))
                    }
                    Take::Clamp(net) => {
                        let bends = w.cold.first().map_or(&[][..], |b| &b[..]);
                        let wrong = found[w.entry].wrong;
                        if !clamps.is_near(&cold, net, wrong, bends) {
                            continue;
                        }
                        clamps.shows(&cold, net, wrong, bends)
                    }
                    // Through the rest of the board some ohms may be left.
                    Take::Joint(r) if w.joint.is_some() && (w.joint == Some(r) || w.joint == place.also) => Expect::ohms((30.0, f64::INFINITY)),
                    Take::Joint(_) => continue,
                };
                if now.differs(&place.good) {
                    own.push((g as u32, now));
                }
            }
            own
        }).collect();

        // What nothing shows but the joint itself is one thing: the board is right as far as a meter can tell.
        let mut is_seen = vec![false; found.len()];
        for (place, own) in places.iter().zip(&changed) {
            if !matches!(place.take, Take::Joint(_)) {
                own.iter().for_each(|(g, _)| is_seen[ways[*g as usize].0.entry] = true);
            }
        }
        // What neither a meter nor anybody else could see is left out, such as one of ten capacitors that is missing.
        let can_fail = self.can_fail();
        let stops: Vec<Stops> = ways.iter().map(|(w, _, volts)| self.stops(found[w.entry].wrong, &goods.right[0], volts.first().map(|v| &v[..]), &can_fail)).collect();
        let mut counts = is_seen.clone();
        for ((w, ..), stops) in ways.iter().zip(&stops) {
            counts[w.entry] |= !stops.parts.is_empty() || stops.all > 0.0;
        }
        let mut sums = [0.0; 7];
        let mut shares = [0.0; 7];
        for (f, _) in found.iter().zip(&counts).filter(|f| *f.1) {
            let (kind, share) = faults::share(&f.wrong);
            sums[kind] += f.weight;
            shares[kind] = share;
        }
        let total: f64 = shares.iter().sum();
        let mut guesses: Vec<Guess> = ways.iter().zip(stops).map(|((w, [weight, _], _), stops)| {
            let (kind, share) = faults::share(&found[w.entry].wrong);
            let weight = if counts[w.entry] { weight / sums[kind].max(1e-9) * share / total.max(1e-9) } else { 0.0 };
            Guess { entry: w.entry as u32, weight, stops }
        }).collect();
        /// A board at which all of this is right, though it does nothing.
        const NOTHING_SEEN: f64 = 0.02;
        let mut entries: Vec<Entry> = found.iter().zip(&is_seen).map(|(f, seen)| self.worded(f.wrong, &f.spots, !seen)).collect();
        entries.push(self.worded(Wrong::Nothing, &[], false));
        guesses.push(Guess { entry: entries.len() as u32 - 1, weight: NOTHING_SEEN, stops: Stops::default() });
        let (cautions, feeds) = (self.cautions(is_cold), self.feeds(&goods.right[0], &fed));
        let mut lines: Vec<u32> = Vec::new();
        for (i, e) in entries.iter().enumerate() {
            let is_same = i > 0 && e.wrong.itself().is_some() && e.wrong.itself() == entries[i - 1].wrong.itself();
            lines.push(lines.last().map_or(0, |l| if is_same { *l } else { l + 1 }));
        }
        // Places that never show anything else than on a good board tell nothing.
        let (places, changed) = places.into_iter().zip(changed).filter(|p| !p.1.is_empty()).unzip();
        Ok(Hunt { cautions, feeds, is_cold, places, entries, can_fail, left_out, unplugged: fed.unplugged, lines, guesses, changed })
    }

    /// Where the tips go for ohms between two nets: at parts other than the one between them if they can be reached as well, since
    /// a tip that presses on a bad joint closes it.
    fn tips_between(&self, reach: &Reach, ground: NetId, a: NetId, b: NetId, across: Option<u32>) -> Option<Tips> {
        let view = self.view();
        if a == ground {
            return reach.tips(b);
        }
        let best = |net: NetId| {
            let all = view.on(net).iter().filter_map(|r| Some((reach.of(*r)? - if across == Some(r.part) { 1.0 } else { 0.0 }, *r)));
            all.max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1))).map(|r| r.1)
        };
        Some(Tips { red: best(a)?, black: best(b)? })
    }

    /// From a leg to another one on its net that may be loose too, so that one reading tells of both, or to any pad.
    /// None where no tip gets at the leg, as under a flat package.
    fn tips_joint(&self, reach: &Reach, r: PadRef, joints: &BTreeSet<PadRef>, covered: &BTreeSet<PadRef>) -> Option<Tips> {
        let view = self.view();
        let hides = ["BGA", "QFN", "DFN", "SON", "LGA", "WLCSP", "CSP", "LCC", "MLF", "MODULE", "RF_", "FLIPCHIP"];
        let is_hidden = |part: u32| {
            let name = view.footprint(part).lib_id.to_uppercase();
            hides.iter().any(|w| name.contains(w))
        };
        if is_hidden(r.part) {
            return None;
        }
        let legs = view.on(view.net(r)).iter().filter(|o| o.part != r.part && joints.contains(o) && !covered.contains(o) && !is_hidden(o.part));
        if let Some(black) = legs.copied().min() {
            return Some(Tips { red: r, black });
        }
        let far = view.on(view.net(r)).iter().filter(|o| o.part != r.part).filter_map(|o| Some((reach.of(*o)?, *o)));
        let black = far.max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))?.1;
        Some(Tips { red: r, black })
    }

    /// What the range for diodes shows at a part, if it is one diode with two ends.
    fn lit(&self, cold: &Cold, part: u32) -> Option<Lit> {
        let view = self.view();
        if !matches!(view.part_kind(part), Kind::Diode | Kind::Led) || view.is_absent(part) || view.by_net(part, |_| true).len() != 2 {
            return None;
        }
        let mut own = self.elements.iter().enumerate().filter(|(_, e)| e.part == part);
        let (i, e) = own.next().filter(|_| own.next().is_none())?;
        let Does::Diode(curve) = e.does else { return None };
        let (&End::Pad(anode), &End::Pad(cathode)) = (&e.ends[0], &e.ends[1]) else { return None };
        let volts = match curve {
            Curve::Silicon | Curve::Zener(_) => (0.45, 0.8),
            Curve::Schottky => (0.12, 0.42),
            Curve::Light(v) => (v - 0.4, v + 0.2),
            Curve::Ideal(_) => return None,
        };
        Some(Lit { anode, cathode, nodes: (cold.node(&view, e.ends[0]), cold.node(&view, e.ends[1])), volts, own: cold.without(self, [i].into_iter(), None) })
    }
}

/// A diode on the range for diodes.
struct Lit {
    anode: PadRef,
    cathode: PadRef,
    nodes: (Node, Node),
    /// What it shows by itself, at least and at most.
    volts: (f64, f64),
    /// The diode itself, taken out.
    own: Vec<Bend>,
}

/// What a meter sends through a diode, in amperes, and from so many volts on it shows that nothing conducts.
const SENDS: f64 = 1e-3;
const SHOWS: f64 = 2.6;

impl Lit {
    fn is_near(&self, cold: &Cold, bends: &[Bend]) -> bool {
        cold.is_near(self.nodes.0, bends) || cold.is_near(self.nodes.1, bends)
    }

    fn shows(&self, cold: &Cold, bends: &[Bend], is_good: bool) -> Expect {
        let mut all = self.own.clone();
        // Where the diode itself is what is gone, it is in there already.
        all.extend(bends.iter().filter(|b| !self.own.contains(b)));
        let (low, high) = cold.ohms(self.nodes.0, self.nodes.1, &cold.bent(&all));
        let (least, most) = if is_good { self.volts } else { (3.0, 3.0) };
        Expect::between(cap(least.min(SENDS * low)), cap(most.min(SENDS * high)), 0.03, 0.0)
    }
}

impl Hunt {
    /// Works all out for a board. `design` is its schematic, if there is one.
    pub fn of(board: Board, design: Option<&Design>, know: &Settings, goes_on: &GoesOn) -> Result<Hunt, String> {
        Hunt::with(board, design, know, |bench| bench.hunt(goes_on))
    }

    /// Does something with the bench that a hunt is made from.
    fn with<T>(board: Board, design: Option<&Design>, know: &Settings, work: impl FnOnce(&Bench) -> Result<T, String>) -> Result<T, String> {
        let board = filled(board)?;
        let roles = Roles::with_pins(&board, &Drawn::default(), &all_pins(&board, design));
        let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
        work(&Bench::new(&board, &roles, &intent, know))
    }
}

//! A fault hidden in a board, for somebody to find: to practise before the real board comes, and to measure how good
//! [`Hunt`] is.
//!
//! The board it is hidden in is not the one that the hunt knows. Its parts lie anywhere within their tolerance, its
//! chips take and conduct what they like, pins that a program drives are high or low, and the meter is off by a
//! percent. Only the way in which a fault changes a circuit is the same, as there is no other to be had.

use super::cold::{Bend, Cold};
use super::faults::Found;
use super::clamps::Clamps;
use super::{Hunt, Lit, OFF, Outcome, Seen, Spot, Take, Wrong};
use crate::element::{Curve, Does, Element, End};
use crate::input::NOBODY;
use crate::trial::Change;
use crate::{Bench, Settings, Work};
use ecad_board::{Board, NetId};
use ecad_intent::Intent;
use ecad_roles::{Kind, NetKind, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_schematic::Design;
use rayon::prelude::*;

/// Random numbers that are the same each time (splitmix64).
#[derive(Clone, Debug)]
struct Dice(u64);

impl Dice {
    fn new(seed: u64, more: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ more.wrapping_mul(0xd6e8_feb8_6659_fd93))
    }

    fn part(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn below(&mut self, count: usize) -> usize {
        ((self.part() * count as f64) as usize).min(count.saturating_sub(1))
    }

    fn around(&mut self, by: f64) -> f64 {
        1.0 + (2.0 * self.part() - 1.0) * by
    }

    /// One of some with these weights.
    fn one_of(&mut self, weights: &[f64]) -> usize {
        let mut left = self.part() * weights.iter().sum::<f64>();
        for (i, w) in weights.iter().enumerate() {
            left -= w;
            if left < 0.0 {
                return i;
            }
        }
        weights.len().saturating_sub(1)
    }
}

/// A reading that goes wrong, for tests.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slip {
    /// The so-manyth reading is this part too high.
    Off(usize, f64),
    /// The so-manyth reading has nothing to do with the board.
    Wrong(usize),
}

/// A fault that is hidden in a board.
#[derive(Clone, PartialEq, Debug)]
pub struct Hidden {
    /// What it is, by its place in [`Hunt::entries`].
    pub entry: usize,
    /// More about it, such as the value that a resistor has.
    pub more: String,
    /// What somebody sees without a meter.
    pub seen: Option<Seen>,
    /// What is there at each place of the hunt.
    there: Vec<f64>,
    seed: u64,
}

/// How much of what is hidden is of each kind: a joint, solder between pads, turned round, another value, dead.
const KINDS: usize = 5;

fn kind(wrong: &Wrong) -> Option<usize> {
    match wrong {
        Wrong::Open(_) | Wrong::Joint(_) => Some(0),
        Wrong::Joined(..) => Some(1),
        Wrong::Turned(_) => Some(2),
        Wrong::Value(_) | Wrong::Swapped(..) => Some(3),
        Wrong::Dead(_) => Some(4),
        Wrong::Nothing => None,
    }
}

impl Bench<'_> {
    /// Moves everything to somewhere within its tolerance.
    fn shake(&mut self, dice: &mut Dice) {
        let kinds: Vec<Option<Kind>> = self.elements.iter().map(|e| self.view().part_kind_of(e.part)).collect();
        for (e, kind) in self.elements.iter_mut().zip(kinds) {
            e.does = match e.does {
                Does::Resistor { ohms } if kind == Some(Kind::Resistor) => Does::Resistor { ohms: ohms * dice.around(0.01) },
                Does::Resistor { ohms } => Does::Resistor { ohms: ohms * dice.around(0.2) },
                Does::Coil { henries, ohms } => Does::Coil { henries, ohms: ohms * dice.around(0.3) },
                Does::Diode(Curve::Light(v)) => Does::Diode(Curve::Light(v * dice.around(0.05))),
                // From asleep to what it is taken to need.
                Does::Load { normal, most, volts } => Does::Load { normal: normal * (0.03 + 0.97 * dice.part().powi(2)), most, volts },
                Does::Linear { volts, drop, ohms } => Does::Linear { volts: volts * dice.around(0.02), drop: drop * dice.around(0.3), ohms },
                Does::Switching { volts, loss, is_up } => Does::Switching { volts: volts * dice.around(0.02), loss, is_up },
                Does::Source { volts, ohms } => Does::Source { volts: volts * dice.around(0.03), ohms },
                does => does,
            };
        }
    }

    /// What pins do that a program drives, and what leaks.
    fn lively(&self, volts: &[f64], dice: &mut Dice) -> Vec<Element> {
        let view = self.view();
        let mut out = Vec::new();
        let hangs = |net: NetId, ohms: f64, to: End| Element { part: NOBODY, does: Does::Resistor { ohms }, ends: vec![End::Net(net), to] };
        let driven = self.driven();
        for net in (1..self.board.nets.len() as u32).map(NetId).filter(|n| view.roles.kind(*n) == NetKind::Signal) {
            let Some(chip) = view.on(net).iter().map(|r| r.part).find(|p| view.part_kind(*p).is_chip() && !view.is_absent(*p)) else { continue };
            let own = view.pads(chip).filter(|r| view.kind(*r) == NetKind::Supply).map(|r| view.net(r));
            let high = own.filter(|n| volts[n.0 as usize] > 1.0).min_by(|a, b| volts[a.0 as usize].total_cmp(&volts[b.0 as usize]));
            let high = high.map_or(End::Ground, End::Net);
            let leaks = 3e6 / dice.part().max(0.01);
            out.push(hangs(net, leaks, if dice.part() < 0.5 { high } else { End::Ground }));
            if driven.contains(&net) {
                match dice.below(3) {
                    0 => out.push(hangs(net, 60.0, End::Ground)),
                    1 => out.push(hangs(net, 60.0, high)),
                    _ => {}
                }
            }
        }
        out.retain(|e| e.ends[0] != e.ends[1]);
        out
    }

    /// How many times its value a wrong resistor has: one from another reel of this board, or any.
    fn other_value(&self, part: u32, dice: &mut Dice) -> Option<(f64, f64)> {
        let of = |p: u32| self.elements.iter().find_map(|e| match e.does {
            Does::Resistor { ohms } if e.part == p => Some(ohms),
            _ => None,
        });
        let own = of(part)?.max(0.01);
        let view = self.view();
        let reels = (0..self.parts.len() as u32).filter(|p| view.part_kind(*p) == Kind::Resistor).filter_map(of);
        // Within a fifth it does its work on most boards.
        let mut reels: Vec<f64> = reels.map(|o| o.max(0.01) / own).filter(|t| !(0.8..=1.25).contains(t) && (0.001..1000.0).contains(t)).collect();
        reels.sort_by(f64::total_cmp);
        reels.dedup_by(|a, b| (*a / *b - 1.0).abs() < 0.05);
        let times = if !reels.is_empty() && dice.part() < 0.7 {
            reels[dice.below(reels.len())]
        } else {
            [0.01, 0.1, 0.1, 0.22, 0.47, 2.2, 4.7, 10.0, 10.0, 100.0][dice.below(10)]
        };
        Some((times, times * own))
    }
}

impl Hunt {
    /// Hides so many faults in a board, one in each. `seed` tells them from others.
    pub fn hide(&self, board: &Board, design: Option<&Design>, know: &Settings, count: usize, seed: u64) -> Result<Vec<Hidden>, String> {
        let board = crate::report::filled(board.clone())?;
        let roles = Roles::with_pins(&board, &ecad_roles::Drawn::default(), &crate::report::all_pins(&board, design));
        let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
        (0..count as u64).into_par_iter().map(|i| {
            let mut dice = Dice::new(seed, i + 1);
            let mut bench = Bench::new(&board, &roles, &intent, know);
            bench.shake(&mut dice);
            self.hide_one(&bench, &mut dice).ok_or_else(|| "no fault could be hidden in this board".to_owned())
        }).collect()
    }

    fn hide_one(&self, bench: &Bench, dice: &mut Dice) -> Option<Hidden> {
        let cold = Cold::of(bench);
        let most = bench.run_changed(Work::Most, &|_| None, None).ok()?;
        let fed = bench.starts_with(&most);
        let mut goods = bench.goods(&fed.unplugged, most).ok()?;
        if !self.is_cold {
            goods.meters[0].extend(bench.lively(&goods.right[0].volts, dice));
        }
        let all = bench.all_faults(&cold);
        for _ in 0..50 {
            let kinds: Vec<f64> = (0..KINDS).map(|k| if all.iter().any(|f| kind(&f.wrong) == Some(k)) { 1.0 } else { 0.0 }).collect();
            let wanted = dice.one_of(&kinds);
            let own: Vec<&Found> = all.iter().filter(|f| kind(&f.wrong) == Some(wanted)).collect();
            // Solder likes small gaps. All else is as likely as its neighbour.
            let weights: Vec<f64> = own.iter().map(|f| if wanted == 1 { f.spots.iter().map(Spot::weight).sum() } else { 1.0 }).collect();
            let Some(found) = own.get(dice.one_of(&weights)) else { continue };
            // What nobody notices, nobody looks for, such as one of ten capacitors that is missing.
            if let Some(hidden) = self.hide_this(bench, &cold, &goods, found, dice).filter(|h| h.seen.is_some()) {
                return Some(hidden);
            }
        }
        None
    }

    fn hide_this(&self, bench: &Bench, cold: &Cold, goods: &super::Goods, found: &Found, dice: &mut Dice) -> Option<Hidden> {
        let entry = self.entry_of(found.wrong)?;
        let mut more = String::new();
        let way = &found.ways[dice.one_of(&found.ways.iter().map(|w| w.weight).collect::<Vec<_>>())];
        let (hot, bends): (Change, Vec<Bend>) = if let Wrong::Value(part) = found.wrong {
            let (times, now) = bench.other_value(part, dice)?;
            more = format!("it has {} here", super::ohms(now));
            (bench.with_value(part, times), bench.value_bends(cold, part, times))
        } else {
            let hot = if way.hot.is_empty() { Change::default() } else { way.hot[dice.below(way.hot.len())].clone() };
            (hot, way.cold.first().cloned().unwrap_or_default())
        };
        let volts = if self.is_cold { Vec::new() } else { bench.volts_with(goods, &hot, 0)?.0 };
        let seed = (dice.part() * 2f64.powi(53)) as u64;
        let between = |low: f64, high: f64, part: f64| {
            let (low, high) = (low.max(0.01), high.max(0.01));
            (low.ln() + (high.ln() - low.ln()) * part).exp()
        };
        let stops = bench.stops(found.wrong, &goods.right[0], Some(&volts[..]).filter(|v| !v.is_empty()), &self.can_fail);
        let seen = if f64::from(stops.all) > 0.5 && dice.part() < f64::from(stops.all) {
            Some(Seen::Nothing)
        } else if stops.parts.is_empty() {
            None
        } else if dice.part() < 0.05 {
            Some(Seen::Fails(self.can_fail[dice.below(self.can_fail.len())]))
        } else {
            Some(Seen::Fails(stops.parts[dice.one_of(&stops.parts.iter().map(|p| f64::from(p.1)).collect::<Vec<_>>())].0))
        };
        let clamps = Clamps::of(bench);
        let bent = cold.bent(&bends);
        let there = self.places.iter().enumerate().map(|(i, place)| {
            let mut own = Dice::new(seed, i as u64 + 1);
            let part = own.part();
            match place.take {
                Take::Volts(net) => volts[net.0 as usize],
                Take::Ohms(a, b) => {
                    let (low, high) = cold.ohms(cold.net(a), cold.net(b), &bent);
                    between(low, high, part) + 0.1 + 0.3 * own.part()
                }
                Take::Diode(p) => bench.lit(cold, p).map_or(3.0, |lit| lit.there(cold, &bends, way.diode != Some(p), part)),
                Take::Clamp(net) => clamps.there(cold, net, found.wrong, &bends, part, own.part() < 0.03),
                Take::Joint(r) if way.joint.is_some() && (way.joint == Some(r) || way.joint == place.also) => between(100.0, 1e8, part),
                Take::Joint(_) => 0.1 + 0.4 * part,
            }
        }).collect();
        Some(Hidden { entry, more, seen, there, seed })
    }

    /// Lets the hunt look for a hidden fault by itself, with so many measurements at most. Gives what it says after each.
    pub fn seek(&self, hidden: &Hidden, seen: &[Seen], most: usize, slip: Option<Slip>) -> Vec<Outcome> {
        let mut read = Vec::new();
        let mut out = vec![self.judge(seen, &read, &[])];
        while let Some(next) = out.last().and_then(|o| o.next).filter(|_| read.len() < most) {
            read.push((next, hidden.read(self, next, read.len(), slip)));
            out.push(self.judge(seen, &read, &[]));
        }
        out
    }
}

impl Hidden {
    /// What a meter shows at a place of the hunt. `count`: how many readings came before.
    pub fn read(&self, hunt: &Hunt, place: usize, count: usize, slip: Option<Slip>) -> f64 {
        let mut dice = Dice::new(self.seed, (place as u64) << 20 | count as u64);
        let take = hunt.places[place].take;
        let there = self.there[place];
        let shown = match take {
            Take::Volts(_) => there * dice.around(OFF.0) + 0.005 * dice.around(1.0) - 0.005,
            Take::Diode(_) | Take::Clamp(_) => if there > 2.9 { 3.0 } else { there * dice.around(0.01) },
            _ => if there > 2e6 { f64::INFINITY } else { there * dice.around(0.01) },
        };
        match slip {
            Some(Slip::Off(at, by)) if at == count => shown * (1.0 + by),
            Some(Slip::Wrong(at)) if at == count => match take {
                // Another place, or no contact.
                Take::Volts(_) => {
                    let all: Vec<f64> = hunt.places.iter().zip(&self.there).filter(|p| p.0.take.has_power()).map(|p| *p.1).collect();
                    if dice.part() < 0.3 { 0.0 } else { all[dice.below(all.len())] }
                }
                Take::Diode(_) | Take::Clamp(_) => 3.0 * dice.part(),
                _ => if dice.part() < 0.4 { f64::INFINITY } else { 10f64.powf(7.0 * dice.part() - 0.5) },
            },
            _ => shown,
        }
    }
}

impl Lit {
    /// What the range for diodes shows at one on a real board: `part` of the way from the least to the most.
    fn there(&self, cold: &Cold, bends: &[Bend], is_good: bool, part: f64) -> f64 {
        let mut all = self.own.clone();
        all.extend(bends.iter().filter(|b| !self.own.contains(b)));
        let (low, high) = cold.ohms(self.nodes.0, self.nodes.1, &cold.bent(&all));
        let ohms = low.max(0.1) * (high.max(0.1) / low.max(0.1)).powf(part);
        let own = if is_good { self.volts.0 + (self.volts.1 - self.volts.0) * part } else { 3.0 };
        let shown = own.min(super::SENDS * ohms);
        if shown > super::SHOWS { 3.0 } else { shown }
    }
}


//! What somebody sees without a meter: nothing works, or one part doesn't do its job. Each fault says what it stops, so
//! this rules out more than any reading.

use super::{Entry, Hunt, Wrong};
use crate::element::{Curve, Does, End};
use crate::{Bench, State};
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind};
use std::collections::BTreeMap;

/// What somebody sees.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Seen {
    /// Nothing at all works.
    Nothing,
    /// This part doesn't do its job.
    Fails(u32),
    /// This one does.
    Works(u32),
}

/// People name the wrong part this often.
const ERRS: f64 = 0.05;
/// A net with more parts says nothing about any of them.
const MANY: usize = 12;

/// What a fault stops.
#[derive(Clone, PartialEq, Default, Debug)]
pub(super) struct Stops {
    /// The part of all that runs on the supplies which gets none.
    pub all: f32,
    /// Parts that don't do their job, and how likely somebody names each.
    pub parts: Vec<(u32, f32)>,
}

impl Stops {
    /// How likely somebody sees this. `count`: how many parts could be named.
    pub fn fits(&self, seen: Seen, count: usize) -> f64 {
        let all = f64::from(self.all);
        let any = 1.0 / count.max(1) as f64;
        match seen {
            Seen::Nothing => ERRS + (1.0 - ERRS) * if all > 0.5 { all } else { 0.0 },
            Seen::Fails(part) => {
                let own = self.parts.iter().find(|p| p.0 == part).map_or(0.0, |p| f64::from(p.1));
                let rest = if all > 0.5 { 1.0 - all } else { 1.0 };
                ERRS * any + (1.0 - ERRS) * own * rest
            }
            // It is named less often if others are stopped too, but then it still doesn't work.
            Seen::Works(part) if self.parts.iter().any(|p| p.0 == part) => 0.2,
            Seen::Works(_) => 1.0,
        }
    }
}

impl Bench<'_> {
    /// Parts of which somebody can say that they don't do their job.
    pub(super) fn can_fail(&self) -> Vec<u32> {
        let view = self.view();
        let is_one = |p: &u32| {
            !view.is_absent(*p) && view.pads(*p).any(|r| view.net(r) != NetId::NONE)
                && matches!(view.part_kind(*p), Kind::Chip | Kind::Led | Kind::Connector | Kind::Switch | Kind::Relay)
        };
        (0..self.parts.len() as u32).filter(is_one).collect()
    }

    /// Whether what runs on a supply still gets it, and lights are as they should be, for each part that tells it.
    fn runs(&self, good: &State, now: &[f64]) -> BTreeMap<u32, bool> {
        let view = self.view();
        let at = |volts: &[f64], end: End| end.net(&view).map_or(0.0, |n| volts[n.0 as usize]);
        let mut out: BTreeMap<u32, bool> = BTreeMap::new();
        for e in self.elements.iter().filter(|e| (e.part as usize) < self.parts.len() && e.ends.len() > 1) {
            let (right, is) = (at(&good.volts, e.ends[0]) - at(&good.volts, e.ends[1]), at(now, e.ends[0]) - at(now, e.ends[1]));
            let runs = match e.does {
                Does::Load { .. } if right > 0.5 => (0.88..1.2).contains(&(is / right)),
                Does::Diode(Curve::Light(v)) => (right > v - 0.25) == (is > v - 0.25),
                _ => continue,
            };
            let own = out.entry(e.part).or_insert(true);
            *own &= runs;
        }
        out
    }

    /// What a fault stops. `now`: the volts with it, if they are known.
    pub(super) fn stops(&self, wrong: Wrong, good: &State, now: Option<&[f64]>, can: &[u32]) -> Stops {
        let view = self.view();
        let runs = now.map(|n| self.runs(good, n)).unwrap_or_default();
        let is_light = |p: u32| view.part_kind(p) == Kind::Led;
        let loads = runs.iter().filter(|r| !is_light(*r.0));
        let (count, off) = loads.fold((0, 0), |(a, b), r| (a + 1, b + usize::from(!r.1)));
        let mut parts: BTreeMap<u32, f64> = runs.iter().filter(|r| !r.1 && can.contains(r.0)).map(|r| (*r.0, 1.0)).collect();
        // What is plugged in where a supply is gone.
        if let Some(now) = now {
            for &p in can.iter().filter(|p| view.part_kind(**p) == Kind::Connector) {
                let is_off = |n: NetId| good.volts[n.0 as usize].abs() > 0.5 && !(0.88..1.2).contains(&(now[n.0 as usize] / good.volts[n.0 as usize]));
                if view.pads(p).any(|r| view.kind(r) == NetKind::Supply && is_off(view.net(r))) {
                    parts.insert(p, 0.5);
                }
            }
        }
        // Who hangs on the signals that have to do with it.
        let mut nets: Vec<NetId> = match wrong {
            Wrong::Joint(r) => vec![view.net(r)],
            Wrong::Joined(a, b) => vec![a, b],
            Wrong::Dead(_) | Wrong::Nothing => Vec::new(),
            Wrong::Open(p) | Wrong::Turned(p) | Wrong::Value(p) => view.pads(p).map(|r| view.net(r)).collect(),
            Wrong::Swapped(a, b) => [a, b].into_iter().flat_map(|p| view.pads(p)).map(|r| view.net(r)).collect(),
        };
        nets.sort_unstable();
        nets.dedup();
        for net in nets.into_iter().filter(|n| view.roles.kind(*n) == NetKind::Signal && view.on(*n).len() <= MANY) {
            for p in view.on(net).iter().map(|r| r.part).filter(|p| can.contains(p)) {
                // People name what stands at the end of a wire, not the chip that all wires go to.
                let pins = view.pads(p).filter(|r| view.kind(*r) == NetKind::Signal).count();
                let own = parts.entry(p).or_insert(0.0);
                *own = own.max(1.0 / pins.max(1) as f64);
            }
        }
        let itself = match wrong {
            Wrong::Dead(p) | Wrong::Turned(p) | Wrong::Open(p) => Some(p),
            Wrong::Joint(r) if view.kind(r) != NetKind::Signal => Some(r.part),
            _ => None,
        };
        if let Some(p) = itself.filter(|p| can.contains(p)) {
            parts.insert(p, 1.0);
        }
        let sum: f64 = parts.values().sum();
        Stops {
            all: if count > 0 { off as f32 / count as f32 } else { 0.0 },
            parts: parts.into_iter().map(|(p, w)| (p, (w / sum) as f32)).collect(),
        }
    }
}

impl Hunt {
    /// The entries that stop a part, for somebody who wants to see them.
    pub fn stopping(&self, part: u32) -> impl Iterator<Item = &Entry> {
        let own = self.guesses.iter().filter(move |g| g.stops.parts.iter().any(|p| p.0 == part)).map(|g| g.entry);
        let own: std::collections::BTreeSet<u32> = own.collect();
        own.into_iter().map(|e| &self.entries[e as usize])
    }
}

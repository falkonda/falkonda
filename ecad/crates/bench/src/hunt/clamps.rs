//! The range for diodes from ground to a signal: nearly each pin of a chip has a diode to ground inside, which
//! conducts backwards. So it shows whether the pin is joined to its pad, also under a flat package.

use super::cold::{Bend, Cold};
use super::judge::Expect;
use super::{SENDS, SHOWS, Wrong};
use crate::Bench;
use crate::element::Does;
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind, PadRef};
use std::collections::HashMap;

/// What such a diode shows, in volts.
const LOW: f64 = 0.35;
const HIGH: f64 = 0.85;
/// Some pins have none.
const NONE: f64 = 0.06;

pub(super) struct Clamps {
    /// The pins of chips on each signal.
    pins: HashMap<NetId, Vec<PadRef>>,
    /// The least ohms from a net to another one that may have such diodes.
    beside: HashMap<NetId, f64>,
}

impl Clamps {
    pub fn of(bench: &Bench) -> Clamps {
        let view = bench.view();
        let mut pins: HashMap<NetId, Vec<PadRef>> = HashMap::new();
        for part in (0..bench.parts.len() as u32).filter(|p| view.part_kind(*p) == Kind::Chip && !view.is_absent(*p) && !view.is_plug(*p)) {
            for r in view.pads(part).filter(|r| view.kind(*r) == NetKind::Signal) {
                pins.entry(view.net(r)).or_default().push(r);
            }
        }
        let mut beside: HashMap<NetId, f64> = HashMap::new();
        for e in &bench.elements {
            let (Does::Resistor { ohms } | Does::Switch { ohms } | Does::Coil { ohms, .. }) = e.does else { continue };
            let (Some(a), Some(b)) = (e.ends[0].net(&view), e.ends[1].net(&view)) else { continue };
            for (x, y) in [(a, b), (b, a)] {
                if view.roles.kind(y) != NetKind::Ground {
                    let own = beside.entry(x).or_insert(f64::INFINITY);
                    *own = own.min(ohms);
                }
            }
        }
        Clamps { pins, beside }
    }

    /// Signals with one pin of one chip. With two, one that is open wouldn't show.
    pub fn nets(&self) -> Vec<NetId> {
        let mut out: Vec<NetId> = self.pins.iter().filter(|p| p.1.len() == 1).map(|p| *p.0).collect();
        out.sort_unstable();
        out
    }

    /// The least and the most that may be there, in volts, and whether a pin is what shows it.
    fn bounds(&self, cold: &Cold, net: NetId, wrong: Wrong, bends: &[Bend]) -> (f64, f64, bool) {
        let mut pins: Vec<PadRef> = self.pins.get(&net).cloned().unwrap_or_default();
        if let Wrong::Joined(a, b) = wrong {
            let other = if a == net { Some(b) } else if b == net { Some(a) } else { None };
            pins.extend(other.and_then(|o| self.pins.get(&o)).into_iter().flatten());
        }
        pins.retain(|r| wrong != Wrong::Joint(*r));
        let (low, high) = cold.ohms(cold.net(net), 0, &cold.bent(bends));
        let (low, high) = (SENDS * low, SENDS * high);
        if !pins.is_empty() {
            return (LOW.min(low), HIGH.min(high), true);
        }
        let through = SENDS * self.beside.get(&net).copied().unwrap_or(f64::INFINITY);
        ((LOW - 0.1 + through).min(low), (HIGH + through).min(high), false)
    }

    pub fn is_near(&self, cold: &Cold, net: NetId, wrong: Wrong, bends: &[Bend]) -> bool {
        let is_own = |r: &PadRef| match wrong {
            Wrong::Joint(j) => j == *r,
            Wrong::Turned(p) => p == r.part,
            _ => false,
        };
        self.pins.get(&net).is_some_and(|p| p.iter().any(is_own)) || cold.is_near(cold.net(net), bends)
    }

    pub fn shows(&self, cold: &Cold, net: NetId, wrong: Wrong, bends: &[Bend]) -> Expect {
        let (low, high, _) = self.bounds(cold, net, wrong, bends);
        // Turned round, another pin is there.
        let is_turned = matches!(wrong, Wrong::Turned(p) if self.pins[&net].iter().any(|r| r.part == p));
        Expect::between(cap(low), cap(high), 0.03, if is_turned { 0.7 } else { NONE })
    }

    /// The same on a real board. `part`: how far from the least to the most, and `is_bare` a pin without such a diode.
    pub fn there(&self, cold: &Cold, net: NetId, wrong: Wrong, bends: &[Bend], part: f64, is_bare: bool) -> f64 {
        let (low, high, is_pin) = self.bounds(cold, net, wrong, bends);
        if is_pin && is_bare {
            let (low, high) = cold.ohms(cold.net(net), 0, &cold.bent(bends));
            return cap(SENDS * low.max(0.1) * (high.max(0.1) / low.max(0.1)).powf(part));
        }
        cap(if is_pin { low + (high - low) * (0.2 + 0.6 * part) } else { low.max(1e-4) * (high.max(1e-4) / low.max(1e-4)).powf(part) })
    }
}

/// From some volts on a meter shows that nothing conducts.
pub(super) fn cap(volts: f64) -> f64 {
    if volts > SHOWS { 3.0 } else { volts }
}

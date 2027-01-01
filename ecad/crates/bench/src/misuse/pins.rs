//! What the pins of chips at a plug bear, and the circuit that stands for them.

use crate::element::{Curve, Does, Element, End};
use crate::view::{View, is_called};
use crate::{Bench, State};
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind, PadRef};
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// What the diodes inside of a usual chip bear, in amperes.
const USUAL: f64 = 0.02;
/// What a pin of a processor resists that is held high, in ohms. Those for 5 V have about this, those for 3.3 V a bit more.
pub(crate) const HELD: f64 = 25.0;
/// Signals go on through up to so many ohms.
const PASSES: f64 = 1e5;
/// And through so many parts.
const HOPS: usize = 3;
/// More pins than this on one net belong to something else than a line of a plug.
const MANY: usize = 60;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Bears {
    /// From so many volts to so many, whatever flows.
    Volts(f64, f64),
    /// Diodes lead to its supply and to ground, and bear so many amperes.
    Clamps(f64),
    /// The same as usual ones, and nobody told whether it has them.
    Nobody,
}

/// A pin of a chip that something from outside gets to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Pin {
    pub pad: PadRef,
    pub bears: Bears,
    /// The supply of its chip, and its ground.
    pub supply: End,
    pub ground: End,
}

struct Known {
    name: &'static str,
    pins: Vec<&'static str>,
    bears: Bears,
}

static KNOWN: LazyLock<Vec<Known>> = LazyLock::new(|| {
    let lines = include_str!("bears.txt").lines().filter(|l| !l.starts_with('#'));
    let read = |line: &'static str| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let &[name, pins, low, high] = &words[..] else { return None };
        let bears = match low {
            "c" => Bears::Clamps(high.parse::<f64>().ok()? / 1e3),
            _ => Bears::Volts(low.parse().ok()?, high.parse().ok()?),
        };
        Some(Known { name, pins: pins.split(',').collect(), bears })
    };
    lines.filter_map(read).collect()
});

/// The most that one pin of a chip may give, in amperes: the highest ratings, from memory of the data sheets.
pub(crate) fn gives(view: &View, part: u32) -> f64 {
    let names = view.names(part);
    let is = |all: &[&str]| all.iter().any(|n| names.contains(n));
    if is(&["ATMEGA", "ATTINY", "ESP32", "ESP-WROOM", "ARDUINO"]) { 0.04 } else { 0.025 }
}

/// What a pin bears, as far as its chip is known.
pub(crate) fn bears(view: &View, r: PadRef) -> Bears {
    let names = view.names(r.part);
    let pin = view.pin(r);
    let of = |k: &&Known| names.contains(k.name) && (k.pins[0] == "*" || is_called(&pin, &k.pins) || k.pins.contains(&&*pin));
    KNOWN.iter().filter(of).max_by_key(|k| k.name.len()).map_or(Bears::Nobody, |k| k.bears)
}

impl Bench<'_> {
    /// The nets that something at one of these gets to.
    pub(crate) fn nets_behind(&self, from: &[NetId]) -> BTreeSet<NetId> {
        let view = self.view();
        let is_line = |n: NetId| view.roles.kind(n) == NetKind::Signal && view.on(n).len() <= MANY;
        let mut out: BTreeSet<NetId> = from.iter().copied().filter(|n| is_line(*n)).collect();
        for _ in 0..HOPS {
            let before = out.len();
            for e in &self.elements {
                let (a, b) = match e.does {
                    Does::Resistor { ohms } | Does::Coil { ohms, .. } | Does::Switch { ohms } if ohms <= PASSES => (0, 1),
                    Does::Field { .. } | Does::Bipolar { .. } => (0, 2),
                    Does::Diode(_) => (0, 1),
                    _ => continue,
                };
                let (Some(a), Some(b)) = (e.ends[a].net(&view), e.ends[b].net(&view)) else { continue };
                for (a, b) in [(a, b), (b, a)] {
                    if out.contains(&a) && is_line(b) {
                        out.insert(b);
                    }
                }
            }
            if out.len() == before {
                break;
            }
        }
        out
    }

    /// The pins of chips on these nets.
    pub(crate) fn pins_on(&self, nets: &BTreeSet<NetId>) -> Vec<Pin> {
        let view = self.view();
        let mut out: Vec<Pin> = Vec::new();
        for r in nets.iter().flat_map(|n| view.on(*n)).copied() {
            if view.part_kind(r.part) != Kind::Chip || view.is_absent(r.part) || view.is_plug(r.part) {
                continue;
            }
            // What has a model of its own there, such as the light in an optocoupler, tells by itself.
            let is_own = |e: &&Element| e.part == r.part && matches!(e.does, Does::Diode(_)) && e.ends.contains(&End::Pad(r));
            if self.elements.iter().any(|e| is_own(&e)) || out.iter().any(|p| p.pad.part == r.part && view.net(p.pad) == view.net(r)) {
                continue;
            }
            let load = self.elements.iter().find(|e| e.part == r.part && matches!(e.does, Does::Load { .. }));
            let Some(load) = load else { continue };
            out.push(Pin { pad: r, bears: bears(&view, r), supply: load.ends[0], ground: load.ends[1] });
        }
        out
    }
}

impl Pin {
    /// What stands for it in the circuit: its two diodes, to the supply and from ground.
    pub fn elements(&self) -> Vec<Element> {
        let one = |from: End, to: End| Element { part: self.pad.part, does: Does::Diode(Curve::Silicon), ends: vec![from, to] };
        match self.bears {
            Bears::Volts(..) => Vec::new(),
            _ => vec![one(End::Pad(self.pad), self.supply), one(self.ground, End::Pad(self.pad))],
        }
    }

    /// What happens to it. `flows`: the currents through its two diodes. In words, and whether it is sure.
    pub fn harm(&self, bench: &Bench, states: &[&State], flows: Option<[f64; 2]>) -> Option<(String, bool)> {
        let view = bench.view();
        let name = format!("pin {} of {}", view.roles.pad(self.pad).number, view.name(self.pad.part));
        let volts = |s: &&State| s.volts[view.net(self.pad).0 as usize];
        let three = crate::three;
        if let Bears::Volts(low, high) = self.bears {
            let all = states.iter().map(volts);
            let (least, most) = (all.clone().fold(f64::MAX, f64::min), all.fold(f64::MIN, f64::max));
            let gets = if most > high + 0.05 { most } else if least < low - 0.05 { least } else { return None };
            return Some((format!("{name} gets {} V, and bears {} to {} V", three(gets), three(low), three(high)), true));
        }
        let Some([up, down]) = flows else {
            // Many chips for 3.3 V take 5 V at their pins.
            let supply = states.iter().map(|s| bench.volts_of(s, self.supply)).fold(f64::MAX, f64::min);
            let gets = states.iter().map(volts).fold(0.0, f64::max);
            return (self.bears == Bears::Nobody && gets > supply + 0.6).then(|| (format!("{name} gets {} V, and nobody told whether it takes that", three(gets)), false));
        };
        let most = up.max(down);
        let limit = if let Bears::Clamps(amps) = self.bears { amps } else { USUAL };
        if most <= limit {
            return None;
        }
        let gets = states.iter().map(volts).fold(0.0, |m: f64, v| if v.abs() > m.abs() { v } else { m });
        let flows = crate::amps(most);
        if self.bears != Bears::Nobody {
            return Some((format!("{name} gets {} V, which drives {flows} through it, and it bears about {}", three(gets), crate::amps(limit)), true));
        }
        Some((format!("{name} gets {} V, which drives {flows} through it, and usual pins bear about {}", three(gets), crate::amps(limit)), true))
    }

    /// Whether it gets so much that no usual chip would take it, so that its diodes count.
    pub fn is_far(&self, bench: &Bench, state: &State) -> bool {
        let volts = state.volts[bench.view().net(self.pad).0 as usize];
        self.bears == Bears::Nobody && !(-0.5..=5.6).contains(&volts) && volts > bench.volts_of(state, self.supply) + 0.6 || self.bears == Bears::Nobody && volts < -0.5
    }
}

/// A chip or regulator in the way of the power: the lowest and highest voltage that it bears, and from which one on it cuts off.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Holds {
    pub low: f64,
    pub high: f64,
    /// None: it never does. Infinite: resistors set it.
    pub cuts: Option<f64>,
}

static HOLDS: LazyLock<Vec<(&'static str, Holds)>> = LazyLock::new(|| {
    let lines = include_str!("holds.txt").lines().filter(|l| !l.starts_with('#'));
    let read = |line: &'static str| {
        let &[name, low, high, cuts] = &line.split_whitespace().collect::<Vec<_>>()[..] else { return None };
        let cuts = if cuts == "set" { Some(f64::INFINITY) } else { cuts.parse().ok() };
        Some((name, Holds { low: low.parse().ok()?, high: high.parse().ok()?, cuts }))
    };
    lines.filter_map(read).collect()
});

pub(crate) fn holds(view: &View, part: u32) -> Option<Holds> {
    let names = view.names(part);
    HOLDS.iter().filter(|h| names.contains(h.0)).max_by_key(|h| h.0.len()).map(|h| h.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_are_whole() {
        let lines = |text: &'static str| text.lines().filter(|l| !l.starts_with('#')).count();
        assert_eq!(KNOWN.len(), lines(include_str!("bears.txt")));
        assert_eq!(HOLDS.len(), lines(include_str!("holds.txt")));
        assert!(HOLDS.iter().all(|h| h.1.low <= 0.0 && h.1.high > 3.0));
    }
}

//! Chips without a supply that others feed through a pin.
//!
//! Inside of nearly every chip a diode leads from each pin to its supply. If the chip has no supply while
//! something holds the pin high, current flows through this diode: it can kill the pin, or run the chip with too
//! little, so that it doesn't start anew once its supply comes back. That happens if a part of the board has another
//! supply than the rest, and if something with a supply of its own stays plugged in.

use super::{About, Find, Scene, Weight};
use crate::element::{Curve, Does, Element, End};
use crate::state::Other;
use crate::input::looks;
use crate::view::is_called;
use crate::{Bench, State, Work, amps, three};
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind, PadRef};
use ecad_schematic::PinKind;
use std::collections::{BTreeMap, HashMap};

/// Who holds a pin high.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum By {
    /// A chip, with an output that is high while nothing happens.
    Chip(u32),
    /// A resistor to a supply that is there.
    Resistor(u32),
    /// Something with a supply of its own at a connector.
    Outside(u32),
}

/// A pin through which a chip without supply is fed.
#[derive(Clone, PartialEq, Debug)]
struct Fed {
    part: u32,
    pad: PadRef,
    by: By,
    /// The voltage of what holds it.
    high: f64,
    amps: f64,
}

/// Which supplies are there.
struct Case {
    /// In words, to be put behind "With": `only USB1 plugged in`.
    says: String,
    /// Elements that are cut out.
    cut: Vec<usize>,
    is_unplugged: bool,
}

/// An output of a chip resists about this, in ohms.
const OUTPUT: f64 = 40.0;
/// A chip has no supply below this part of it.
const GONE: f64 = 0.3;
/// More than this through the diode of a pin, in amperes, is more than most sheets allow.
const MUCH: f64 = 5e-3;
/// So little does nothing if the supply stays low: most sheets allow it for ever.
const HARMLESS: f64 = 1e-3;
/// Less than this is nothing.
const LITTLE: f64 = 2e-4;
/// A chip that is fed up to this part of its supply may run, or not start anew.
const RUNS: f64 = 0.3;
/// Resistors up to this many ohms are looked through.
const THROUGH: f64 = 1e4;

/// Families whose pins bear a voltage without a supply.
const BEARS: [&str; 27] = [
    "74LVC", "74AHC", "74VHC", "74LV1T", "74AUP", "74AUC", "74AXP", "74AXC", "TXU0", "NL27W", "74LCX", "NC7S", "NC7W", "TXS0", "TXB0", "LSF0", "PCA9306", "TCA9", "PCA95", "MAX3232", "SP3232",
    "ULN20", "TLP", "PC817", "MAX31865", "FXMA", "NLSX",
];

/// Connectors with more contacts than this, one of them a supply, join a board with another one that is fed by it.
const BOARDS: usize = 12;

/// A pin that takes in what a serial port sends. In a long list of all that a pin can do, this one says nothing.
fn is_receiver(text: &str) -> bool {
    let list: Vec<&str> = text.split('/').collect();
    // Not one of a pair, as `RXN` and `RX1+`, and no clock.
    let is_one = |w: &str| matches!(w.trim_end_matches(|c: char| c.is_ascii_digit()), "RX" | "RXD" | "RXI");
    let is_line = |w: &&str| !w.contains("CLK") && (w.split('_').next().is_some_and(is_one) || w.rsplit('_').next().is_some_and(is_one));
    list.len() <= 4 && list.iter().any(is_line)
}

/// Nets that are high while nothing is sent.
fn is_idle_high(text: &str) -> bool {
    is_called(text, &["TX", "TXD", "RX", "RXD", "UART", "TXO", "RXI", "CS", "NCS", "NSS", "CSN", "RST", "RESET", "NRST"])
}

impl Bench<'_> {
    /// The supplies that can be there or not, each alone.
    fn cases(&self, rest: &State) -> Vec<Case> {
        let view = self.view();
        let mut groups: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        // Where these come from nobody knows, so not when they are there either.
        let mut unknown = Vec::new();
        for input in self.inputs.iter().filter(|i| i.volts != 0.0) {
            // Headers that only happen to have this supply don't bring it alone.
            let has_ground = |p: u32| view.pads(p).any(|r| view.kind(r) == NetKind::Ground);
            let part = input.part.filter(|p| has_ground(*p) && (looks(&view, *p) >= 3 || input.cells > 0 || view.part(*p).kind == Kind::Battery || view.ready(*p).is_some()) && !self.is_made_here(input.element));
            part.map_or(&mut unknown, |p| groups.entry(p).or_default()).push(input.element);
        }
        let mut out = Vec::new();
        if groups.len() > 1 {
            for part in groups.keys() {
                let cut = groups.iter().filter(|g| g.0 != part).flat_map(|g| g.1.iter().copied()).collect();
                out.push(Case { says: format!("only {}", view.name(*part)), cut, is_unplugged: false });
            }
        }
        // What a chip switches on may be off.
        for s in self.switched.iter().filter(|s| rest.volts[s.net.0 as usize].abs() > 0.5) {
            let is_it = |e: &Element| e.part == s.part && matches!(e.does, Does::Field { .. } | Does::Bipolar { .. } | Does::Switch { .. });
            let cut: Vec<usize> = self.elements.iter().enumerate().filter(|(_, e)| is_it(e)).map(|(i, _)| i).collect();
            if !cut.is_empty() {
                out.push(Case { says: format!("{} switched off by {}", view.net_name(s.net), view.name(s.by)), cut, is_unplugged: false });
            }
        }
        let all = groups.values().flatten().chain(&unknown).copied().collect();
        out.push(Case { says: "nothing".into(), cut: all, is_unplugged: true });
        out
    }

    /// The supplies that hang on something of which nobody knows where it comes from.
    fn unsure(&self, rest: &State) -> Vec<NetId> {
        let cut: Vec<usize> = self.inputs.iter().filter(|i| (i.part.is_none() || self.is_made_here(i.element)) && i.volts != 0.0).map(|i| i.element).collect();
        if cut.is_empty() {
            return Vec::new();
        }
        let list = self.cut(&cut);
        let other = Other { list: Some(&list), keeps: false, near: None, ..Other::of(&|_| None) };
        let Ok(now) = self.run_with(Work::Normal, false, &other, &HashMap::new()) else { return Vec::new() };
        let is_lost = |n: &NetId| now.volts[n.0 as usize].abs() < 0.8 * rest.volts[n.0 as usize].abs();
        (0..rest.volts.len() as u32).map(NetId).filter(is_lost).collect()
    }

    /// The circuit with some elements cut out.
    fn cut(&self, cut: &[usize]) -> Vec<Element> {
        let of = |(i, e): (usize, &Element)| match cut.contains(&i) {
            true => {
                // Between its two ends where the current goes.
                let last = if matches!(e.does, Does::Field { .. } | Does::Bipolar { .. }) { 2 } else { 1 };
                Element { part: e.part, does: Does::Resistor { ohms: 1e9 }, ends: vec![e.ends[0], e.ends[last]] }
            }
            false => e.clone(),
        };
        self.elements.iter().enumerate().map(of).collect()
    }

    /// An element as it is while its input is gone.
    fn at_rest(&self, e: &Element, now: &State, rest: &State) -> Element {
        let (Does::Linear { .. } | Does::Switching { .. }) = e.does else { return e.clone() };
        let (had, has) = (self.volts_of(rest, e.ends[0]), self.volts_of(now, e.ends[0]));
        if had.abs() < 0.5 || has.abs() > GONE * had.abs() {
            return e.clone();
        }
        let steps_up = matches!(e.does, Does::Switching { is_up: true, .. });
        let does = if had < 0.0 || steps_up { Does::Resistor { ohms: 1e9 } } else { Does::Diode(Curve::Silicon) };
        Element { part: e.part, does, ends: vec![e.ends[3], e.ends[0]] }
    }

    /// Whether the pins of a part have such a diode, as far as its name tells.
    fn has_diodes(&self, part: u32) -> bool {
        let view = self.view();
        let names = view.names(part);
        view.part_kind(part) == Kind::Chip
            && !view.is_absent(part)
            && !BEARS.iter().any(|b| names.contains(b))
            // Lights with a chip, and boards on which the same is asked again.
            && view.by_number(part).len() > 4
    }

    /// Whether a pin can be fed: an input, or one that can be both.
    fn takes_in(&self, r: PadRef) -> bool {
        let view = self.view();
        let pin = view.roles.pad(r).pin;
        let name = view.pin(r);
        let is_in = matches!(pin, Some(PinKind::Input | PinKind::Bidirectional | PinKind::TriState)) || pin.is_none_or(|p| p == PinKind::Unspecified) && is_called(&name, &["RX", "RXD", "RXI"]);
        // Those of USB and of the radio have another way in, and a bus by I2C is made for it.
        let is_other = is_called(&name, &["DP", "DM", "D+", "D-", "USB_DP", "USB_DM", "UDP", "UDM", "VBUS", "ANT", "EN", "CC"]);
        let is_bus = is_called(&name, &["SDA", "SCL"]) && view.processor(r.part).is_none() && view.known(r.part).is_none_or(|k| k.kind != crate::known::ChipKind::Program);
        is_in && !is_other && !is_bus && view.kind(r) == NetKind::Signal
    }

    /// Whether a connector carries a supply among many other lines, as between two boards of one product.
    fn joins_boards(&self, part: u32) -> bool {
        let view = self.view();
        view.by_number(part).len() > BOARDS && view.pads(part).any(|r| view.kind(r) == NetKind::Supply)
    }

    /// The pins that are on a net, and behind resistors on the way, with what those resist.
    fn seen_through(&self, net: NetId) -> Vec<(PadRef, f64)> {
        let view = self.view();
        let mut out: Vec<(PadRef, f64)> = view.on(net).iter().map(|r| (*r, 0.0)).collect();
        for e in &self.elements {
            let Does::Resistor { ohms } = e.does else { continue };
            if ohms > THROUGH {
                continue;
            }
            let (a, b) = (e.ends[0].net(&view), e.ends[1].net(&view));
            let other = match (a == Some(net), b == Some(net)) {
                (true, false) => b,
                (false, true) => a,
                _ => continue,
            };
            if let Some(other) = other.filter(|n| view.roles.kind(*n) == NetKind::Signal) {
                out.extend(view.on(other).iter().map(|r| (*r, ohms)));
            }
        }
        out
    }

    /// Everything that feeds chips without a supply.
    pub(super) fn fed_finds(&self, rest: &State, fine: &mut Vec<String>) -> Vec<Find> {
        let view = self.view();
        let mut out: Vec<Find> = Vec::new();
        let count = view.roles.parts.len() as u32;
        let supply: HashMap<u32, NetId> = (0..count)
            .filter(|p| self.has_diodes(*p))
            .filter_map(|p| {
                let at = |n: &NetId| rest.volts[n.0 as usize];
                let fed = self.fed_by(p).into_iter().filter(|n| at(n) > 1.0);
                Some((p, fed.max_by(|a, b| at(a).total_cmp(&at(b)))?))
            })
            .collect();
        let unsure = self.unsure(rest);
        let mut looked = 0;
        for case in self.cases(rest) {
            let list = self.cut(&case.cut);
            let run = |list: &[Element]| {
                let other = Other { list: Some(list), keeps: false, near: None, ..Other::of(&|_| None) };
                self.run_with(Work::Normal, false, &other, &HashMap::new())
            };
            let Ok(now) = run(&list) else { continue };
            let at = |n: NetId| now.volts[n.0 as usize];
            // One that still has another supply, such as that for its port of USB, is not without.
            let is_off = |p: u32| supply.contains_key(&p) && self.fed_by(p).iter().filter(|n| rest.volts[n.0 as usize] > 1.0).all(|n| at(*n) < GONE * rest.volts[n.0 as usize]);
            // Of one with several supplies, such as an isolator, nobody here knows which one a pin belongs to.
            let is_on = |p: u32| self.fed_by(p).iter().filter(|n| rest.volts[n.0 as usize] > 1.0).all(|n| at(*n) > 0.8 * rest.volts[n.0 as usize]) && supply.contains_key(&p);
            // A regulator without an input holds nothing down. What is at its output goes back through the diode of
            // its transistor.
            let mut more: Vec<Element> = list.iter().map(|e| self.at_rest(e, &now, rest)).collect();
            let mut pins: Vec<(PadRef, By, f64, usize)> = Vec::new();
            let mut lines = 0;
            let mut off: Vec<u32> = supply.iter().filter(|(p, n)| is_off(**p) && (case.is_unplugged || !unsure.contains(n))).map(|(p, _)| *p).collect();
            off.sort_unstable();
            for &part in &off {
                let mut seen: Vec<NetId> = Vec::new();
                for r in view.pads(part).filter(|r| self.takes_in(*r)) {
                    let net = view.net(r);
                    if seen.contains(&net) {
                        continue;
                    }
                    seen.push(net);
                    let drives = |q: &PadRef| {
                        let kind = view.roles.pad(*q).pin;
                        matches!(kind, Some(PinKind::Output | PinKind::Bidirectional | PinKind::TriState)) && !is_called(&view.pin(*q), &["RX", "RXD", "RXI", "MISO", "SDA", "SCL"])
                    };
                    // A pin that only takes in gets it from the other one. Of one that does both, only the names
                    // of the nets tell.
                    let is_line = |q: PadRef| is_idle_high(&view.pin(r)) || is_idle_high(&view.pin(q)) || is_idle_high(&view.net_name(net).to_uppercase());
                    let is_sender = |q: PadRef| is_called(&view.pin(r), &["TX", "TXD", "TXO"]) && !is_called(&view.pin(q), &["TX", "TXD", "TXO"]);
                    let reached = self.seen_through(net);
                    let is_named = |n: NetId| is_called(&view.net_name(n).to_uppercase(), &["RX", "RXD", "RXI"]);
                    // Chips between a bus and a processor call the pin by what the processor does with it.
                    let is_sent = |r: PadRef| view.pads(r.part).any(|q| is_called(&view.pin(q), &["CANH", "CANL", "LIN"]));
                    // PA2 and PA9 of an STM32 send. What is called RX there is that of the adapter.
                    let sends = |r: PadRef| view.names(r.part).contains("STM32") && is_called(&view.pin(r), &["PA2", "PA9"]);
                    let found = if case.is_unplugged {
                        // Something with a supply of its own at a connector, such as an adapter for a serial port.
                        let to = reached.iter().find(|(q, _)| view.part(q.part).kind == Kind::Connector && !self.inputs.iter().any(|i| i.part == Some(q.part)));
                        to.filter(|(q, _)| !is_sent(r) && !sends(r) && (is_receiver(&view.pin(r)) || is_named(net) || is_named(view.net(*q))) && !self.joins_boards(q.part))
                            .map(|(q, _)| (By::Outside(q.part), *q, *supply.get(&part).expect("it is a key"), rest.volts[supply[&part].0 as usize]))
                    } else {
                        let on = reached.iter().find(|(q, _)| q.part != part && is_on(q.part) && drives(q) && !is_sender(*q));
                        lines += usize::from(on.is_some());
                        on.filter(|(q, _)| is_line(*q)).map(|(q, _)| (By::Chip(q.part), *q, supply[&q.part], at(supply[&q.part])))
                    };
                    let holder = if case.is_unplugged { None } else { self.held_up(net, &now, rest) };
                    let own = supply[&part];
                    let (by, high) = match (found, holder) {
                        (Some((by, q, _, volts)), _) => {
                            // The output of the other one, as a supply behind a resistor.
                            let source = End::Inside(part, 100 + (pins.len() % 100) as u8);
                            more.push(Element { part: crate::input::NOBODY, does: Does::Source { volts, ohms: 0.1 }, ends: vec![source, End::Ground] });
                            more.push(Element { part: crate::input::NOBODY, does: Does::Resistor { ohms: OUTPUT }, ends: vec![source, End::Net(view.net(q))] });
                            (by, volts)
                        }
                        (None, Some(p)) => (By::Resistor(p), rest.volts[own.0 as usize]),
                        (None, None) => continue,
                    };
                    more.push(Element { part: crate::input::NOBODY, does: Does::Diode(Curve::Silicon), ends: vec![End::Net(net), End::Net(own)] });
                    pins.push((r, by, high, more.len() - 1));
                }
            }
            looked += off.len();
            if pins.is_empty() {
                continue;
            }
            let Ok(mut state) = run(&more) else { continue };
            // Chips that get less than half of their supply take next to nothing of it.
            let is_low = |s: &State, n: NetId| s.volts[n.0 as usize] < 0.5 * rest.volts[n.0 as usize];
            let mut lower = more.clone();
            for e in &mut lower {
                if let Does::Load { normal, most, .. } = &mut e.does
                    && e.ends[0].net(&view).is_some_and(|n| is_low(&state, n))
                {
                    (*normal, *most) = (0.02 * *normal, 0.02 * *most);
                }
            }
            if let Ok(s) = run(&lower) {
                state = s;
            }
            for &part in &off {
                let own: Vec<Fed> = pins
                    .iter()
                    .filter(|p| p.0.part == part)
                    .map(|(pad, by, high, k)| Fed { part, pad: *pad, by: *by, high: *high, amps: state.amps[*k][0] })
                    .filter(|f| f.amps > LITTLE)
                    .collect();
                let Some(worst) = own.iter().max_by(|a, b| a.amps.total_cmp(&b.amps)) else { continue };
                let net = supply[&part];
                // Above half of it, it would take its usual current again.
                let volts = state.volts[net.0 as usize].min(if is_low(&state, net) { f64::INFINITY } else { rest.volts[net.0 as usize] });
                let is_lifted = volts > RUNS * rest.volts[net.0 as usize];
                if !is_lifted && worst.amps < HARMLESS {
                    continue;
                }
                out.push(self.fed_find(&case, worst, own.len(), lines, net, volts, is_lifted));
            }
        }
        // The same pin is often found in several cases. The first one tells it.
        let mut seen: Vec<(Option<u32>, Option<NetId>)> = Vec::new();
        out.sort_by_key(|f| f.weight);
        out.retain(|f| {
            let key = (f.part, f.net);
            let is_new = !seen.contains(&key);
            seen.push(key);
            is_new
        });
        if out.is_empty() && looked > 0 {
            fine.push("No chip without a supply is fed through a pin, as far as the names of pins and nets tell.".into());
        }
        out
    }

    /// The resistor that holds a net up to a supply that is there.
    fn held_up(&self, net: NetId, now: &State, rest: &State) -> Option<u32> {
        let view = self.view();
        let found = self.elements.iter().find(|e| {
            let Does::Resistor { ohms } = e.does else { return false };
            let (a, b) = (e.ends[0].net(&view), e.ends[1].net(&view));
            let other = if a == Some(net) { b } else if b == Some(net) { a } else { None };
            let is_there = |n: &NetId| view.roles.kind(*n) == NetKind::Supply && now.volts[n.0 as usize] > 0.8 * rest.volts[n.0 as usize].max(1.0);
            ohms <= 2.0 * THROUGH && other.filter(is_there).is_some()
        });
        found.map(|e| e.part)
    }

    #[allow(clippy::too_many_arguments)]
    fn fed_find(&self, case: &Case, worst: &Fed, count: usize, lines: usize, supply: NetId, volts: f64, is_lifted: bool) -> Find {
        let view = self.view();
        let who = view.name(worst.part);
        let pin = view.pin(worst.pad);
        let net = view.net_name(view.net(worst.pad));
        // What holds the pin has about the supply of the chip, or less.
        let high = worst.high;
        let by = match worst.by {
            By::Chip(p) => view.name(p),
            By::Resistor(p) => format!("the resistor {}", view.name(p)),
            By::Outside(p) => format!("what is plugged into {}", view.name(p)),
        };
        let when = match (case.is_unplugged, worst.by) {
            (true, _) => "Unplugged, while something with its own supply stays at the board".to_owned(),
            (_, _) if case.says.contains("switched off") => format!("With {}", case.says),
            _ => format!("With {} plugged in", case.says),
        };
        let others = if count > 1 { format!(", and {} more pins do the same", count - 1) } else { String::new() };
        let more = if lines > count && !case.is_unplugged { format!(" {} more lines can add to it once the program sets them high.", lines - count) } else { String::new() };
        let text = format!(
            "{when}, {who} has no supply, but {by} feeds it through pin {pin} ({net}): {}{others}. {} gets to {} V that way{}.{more}",
            amps(worst.amps),
            view.net_name(supply),
            three(volts),
            if is_lifted { ", so it may run without a supply, or not start anew" } else { "" }
        );
        let cure = match worst.by {
            By::Resistor(p) => format!("Join {} to {}, the supply of {who}, in place of the one that stays.", view.name(p), view.net_name(supply)),
            _ => format!("1 kΩ in series in {net} leaves less than {}. To cut it off: a gate of 74LVC with the supply of {who}, which lets nothing in while it is off.", amps((high - 0.6) / (1e3 + OUTPUT))),
        };
        Find {
            weight: if worst.amps > MUCH && !case.is_unplugged { Weight::Bad } else { Weight::Look },
            about: About::Fed,
            scenes: if case.is_unplugged { vec![Scene::Off] } else { Vec::new() },
            part: Some(worst.part),
            net: Some(view.net(worst.pad)),
            beside: None,
            text,
            cure,
            source: "",
        }
    }
}

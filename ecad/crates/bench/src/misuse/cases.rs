//! The mistakes that people make at a plug, as circuits.

use super::pins::{Bears, HELD, Pin};
use super::{Tries, Wrong};
use crate::cell::{FULL, USUAL};
use crate::element::{Does, Element, End};
use crate::fault::{NOTHING, shown};
use crate::plug::{Contact, Plug, Role, Sort, Who};
use crate::trial::Ground;
use crate::{Bench, three};
use ecad_board::NetId;
use std::collections::BTreeSet;

/// Something outside of the board, in place of an element that stands for the right thing there, or new.
#[derive(Clone, Debug)]
pub(super) struct Outer {
    pub element: Option<usize>,
    pub does: Does,
    pub ends: [End; 2],
}

/// A mistake.
#[derive(Clone, Debug)]
pub(super) struct Case {
    pub wrong: Wrong,
    pub what: String,
    pub outer: Vec<Outer>,
    /// The nets of contacts for signals that get something, and all that is behind them.
    pub touched: BTreeSet<NetId>,
    pub hit: BTreeSet<NetId>,
    /// Whether a supply may come the wrong way round.
    pub is_back: bool,
    /// The highest voltage from outside.
    pub most: f64,
    /// A pin of a chip that its program holds at so many volts meanwhile.
    pub drives: Option<(Pin, f64)>,
}

/// What a cable brings: supplies by the contacts that carry them, and the contacts with its ground.
struct Cable {
    supplies: Vec<(Option<usize>, f64, f64, Vec<usize>)>,
    grounds: Vec<usize>,
}

/// A piece of copper where none belongs, in ohms, and a finger that is wet with sweat.
const SHORT: f64 = 0.05;
const FINGER: f64 = 1e3;
/// The most that a charger gives whose voltage is taken from nothing but the kind of its plug, in amperes.
const CHARGER: f64 = 3.0;
/// So many cases of one kind at a plug. More of them say the same.
const FEW: usize = 3;

/// What the contact is for, in a few words.
fn named(bench: &Bench, c: &Contact) -> String {
    format!("pin {} ({})", c.number, shown(&bench.view(), c.net))
}

impl Bench<'_> {
    /// The highest voltage that is right at a plug.
    pub(super) fn right_volts(&self, plug: &Plug) -> f64 {
        let own = self.inputs.iter().filter(|i| i.part == Some(plug.part));
        let own = own.map(|i| if i.cells > 0 { FULL / USUAL * i.volts } else { i.volts });
        let usb = if matches!(plug.sort, Sort::Usb | Sort::UsbC) { 1.05 } else { 1.0 };
        usb * own.chain(plug.feeds().map(|f| f.1)).fold(0.0, f64::max)
    }

    fn plug_cable(&self, plug: &Plug) -> Cable {
        let view = self.view();
        let mut supplies: Vec<(Option<usize>, f64, f64, Vec<usize>)> = Vec::new();
        let mut nets: Vec<NetId> = Vec::new();
        for (k, c) in plug.contacts.iter().enumerate() {
            let Role::Brings(volts) = c.role else { continue };
            if let Some(at) = nets.iter().position(|n| *n == c.net) {
                supplies[at].3.push(k);
                continue;
            }
            let own = self.inputs.iter().filter(|i| i.part == Some(plug.part)).find(|i| self.elements[i.element].ends[0].net(&view) == Some(c.net));
            let (volts, ohms) = match own.map(|i| self.elements[i.element].does) {
                Some(Does::Source { volts, ohms }) => (volts, ohms),
                _ => (volts, volts / CHARGER),
            };
            nets.push(c.net);
            supplies.push((own.map(|i| i.element), volts, ohms, vec![k]));
        }
        let grounds = plug.contacts.iter().enumerate().filter(|(_, c)| c.role == Role::Ground).map(|(k, _)| k).collect();
        Cable { supplies, grounds }
    }

    /// A cable in a plug, each of its contacts at the one that `to` tells. None if no circuit closes.
    fn plugged(&self, cable: &Cable, plug: &Plug, to: &dyn Fn(usize) -> Option<usize>) -> Option<Vec<Outer>> {
        let pad = |k: usize| to(k).and_then(|k| plug.contacts.get(k)).filter(|c| !matches!(c.role, Role::Free | Role::Shell)).map(|c| (End::Pad(c.pad), c.net));
        let mut low: Vec<(End, NetId)> = Vec::new();
        for own in cable.grounds.iter().filter_map(|k| pad(*k)) {
            if !low.iter().any(|l| l.1 == own.1) {
                low.push(own);
            }
        }
        let &(minus, under) = low.first()?;
        let mut out: Vec<Outer> = low[1..].iter().map(|l| Outer { element: None, does: Does::Resistor { ohms: SHORT }, ends: [l.0, minus] }).collect();
        let mut is_closed = false;
        for (element, volts, ohms, places) in &cable.supplies {
            let mut element = *element;
            let mut done: Vec<NetId> = vec![under];
            for (plus, net) in places.iter().filter_map(|k| pad(*k)) {
                // What only shorts the cable does nothing to the board.
                if done.contains(&net) || low.iter().any(|l| l.1 == net) {
                    continue;
                }
                done.push(net);
                is_closed = true;
                out.push(Outer { element: element.take(), does: Does::Source { volts: *volts, ohms: *ohms }, ends: [plus, minus] });
            }
            out.extend(element.map(|i| self.gone(i)));
        }
        is_closed.then_some(out)
    }

    /// Something outside that isn't there any more.
    fn gone(&self, i: usize) -> Outer {
        let ends = &self.elements[i].ends;
        Outer { element: Some(i), does: NOTHING, ends: [ends[0], ends[1]] }
    }

    /// All that is plugged in at a plug on a good day.
    pub(super) fn as_usual(&self, plug: &Plug) -> Case {
        let own = self.inputs.iter().filter(|i| i.part == Some(plug.part)).map(|i| {
            let e: &Element = &self.elements[i.element];
            Outer { element: Some(i.element), does: e.does, ends: [e.ends[0], e.ends[1]] }
        });
        Case {
            wrong: Wrong::High(self.right_volts(plug)), what: String::new(), outer: own.collect(), touched: BTreeSet::new(), hit: BTreeSet::new(), is_back: false,
            most: self.right_volts(plug), drives: None,
        }
    }

    /// A supply with so many volts at the contact that brings the most.
    pub(super) fn high(&self, plug: &Plug, volts: f64) -> Case {
        let cable = self.plug_cable(plug);
        let most = cable.supplies.iter().map(|s| s.1).fold(f64::MIN, f64::max);
        let mut is_done = false;
        let supplies = cable.supplies.into_iter().map(|(i, own, ohms, places)| {
            let is_it = !is_done && own >= most;
            is_done |= is_it;
            (i, if is_it { volts } else { own }, if is_it && i.is_none() { volts / CHARGER } else { ohms }, places)
        }).collect();
        let cable = Cable { supplies, grounds: cable.grounds };
        // A plug without a ground of its own has one somewhere else.
        let outer = self.plugged(&cable, plug, &|k| Some(k)).unwrap_or_else(|| {
            let of = |s: &(Option<usize>, f64, f64, Vec<usize>)| Outer { element: s.0, does: Does::Source { volts: s.1, ohms: s.2 }, ends: [End::Pad(plug.contacts[s.3[0]].pad), End::Ground] };
            cable.supplies.iter().map(of).collect()
        });
        Case { wrong: Wrong::High(volts), what: format!("{} V instead of {} V", three(volts), three(most)), outer, most: volts, ..self.as_usual(plug) }
    }

    /// The voltage that somebody is likely to plug in by mistake, and how that comes.
    fn mistaken(&self, plug: &Plug) -> Option<(f64, String)> {
        let volts = plug.feeds().map(|f| f.1).fold(0.0, f64::max);
        let about = self.view().about(plug.part);
        let input = self.inputs.iter().filter(|i| i.part == Some(plug.part)).max_by(|a, b| a.volts.total_cmp(&b.volts));
        let cells = input.map_or(0, |i| i.cells);
        let instead = |high: f64| Some((high, format!("{} V instead of {} V", three(high), three(volts))));
        match plug.sort {
            Sort::UsbC if volts < 15.0 => Some((20.0, "a charger or cable that gives 20 V without being asked".to_owned())),
            Sort::UsbC => None,
            Sort::Usb => Some((12.0, "a charger that gives 12 V instead of 5 V".to_owned())),
            Sort::Holder | Sort::Cell => {
                let count = if volts > 0.0 { (volts / 1.5).round().max(1.0) } else { return None };
                let is = |words: &[&str]| words.iter().any(|w| about.contains(w));
                if cells > 0 || is(&["9V", "PP3"]) {
                    return None;
                }
                if (volts - 3.0).abs() < 0.1 && is(&["20", "CR", "COIN"]) && !is(&["AA"]) {
                    return Some((FULL, format!("a coin cell that can be charged, with {} V", three(FULL))));
                }
                is(&["AA"]).then(|| (FULL * count, format!("lithium cells of the same size, {} V together", three(FULL * count))))
            }
            _ if cells > 0 => {
                let count = f64::from(cells + 1);
                Some((FULL * count, format!("a battery with {} cells, {} V when full", cells + 1, three(FULL * count))))
            }
            // Inside of a case people mix up neighbours: 3.3 and 5 V, 5 and 12 V.
            _ if plug.who == Who::Builder && volts < 4.0 => instead(5.0),
            _ if plug.who == Who::Builder && volts < 9.0 => instead(12.0),
            _ if volts < 20.0 => instead(24.0),
            _ if volts < 40.0 => instead(48.0),
            _ => None,
        }
    }

    /// The contacts that lie right beside each other.
    fn neighbours<'a>(&self, plug: &'a Plug) -> Vec<(&'a Contact, &'a Contact)> {
        /// How much farther than the nearest two may be.
        const MORE: f64 = 1.15;
        let pads = &self.view().footprint(plug.part).pads;
        let at = |c: &Contact| pads.get(c.pad.pad as usize).map(|p| (f64::from(p.position.x), f64::from(p.position.y)));
        let used: Vec<&Contact> = plug.contacts.iter().filter(|c| c.role != Role::Shell).collect();
        let pairs: Vec<(&Contact, &Contact, f64)> = used.iter().enumerate().flat_map(|(i, a)| used[i + 1..].iter().map(move |b| (*a, *b))).filter_map(|(a, b)| {
            let (p, q) = (at(a)?, at(b)?);
            Some((a, b, (p.0 - q.0).hypot(p.1 - q.1)))
        }).filter(|p| p.2 > 1e4).collect();
        let least = pairs.iter().map(|p| p.2).fold(f64::MAX, f64::min);
        pairs.into_iter().filter(|p| p.2 <= MORE * least && p.0.net != p.1.net).map(|p| (p.0, p.1)).collect()
    }

    /// Contacts for signals that one end of something outside touches.
    fn touched(&self, plug: &Plug, outer: &[Outer]) -> BTreeSet<NetId> {
        let is_at = |c: &&Contact| outer.iter().any(|o| o.does != NOTHING && o.ends.contains(&End::Pad(c.pad)));
        plug.contacts.iter().filter(|c| c.role == Role::Signal).filter(is_at).map(|c| c.net).collect()
    }

    /// The contacts that a program can hold high, each with the pin of its chip and the ohms in between, those with the
    /// least first.
    fn held_high<'a>(&self, plug: &'a Plug, g: &Ground) -> Vec<(&'a Contact, Pin, f64)> {
        use ecad_schematic::PinKind::{Bidirectional, Output, TriState};
        if !matches!(plug.sort, Sort::Pins | Sort::Terminal | Sort::Keyed | Sort::Pads | Sort::Other | Sort::Machine) {
            return Vec::new();
        }
        let view = self.view();
        let volts = |end: End| self.volts_of(&g.most, end);
        let pin_on = |net: NetId| self.pins_on(&BTreeSet::from([net])).into_iter().find(|p| {
            matches!(view.roles.pad(p.pad).pin, Some(Bidirectional | Output | TriState)) && !matches!(p.bears, Bears::Volts(low, _) if low < -1.0) && volts(p.supply) - volts(p.ground) > 1.5
        });
        let mut out: Vec<(&Contact, Pin, f64)> = plug.contacts.iter().filter(|c| c.role == Role::Signal && !view.is_bus(c.net)).filter_map(|c| {
            let through = self.elements.iter().filter_map(|e| {
                let Does::Resistor { ohms } = e.does else { return None };
                let (a, b) = (e.ends[0].net(&view)?, e.ends[1].net(&view)?);
                let other = if a == c.net { b } else if b == c.net { a } else { return None };
                Some((c, pin_on(other)?, ohms))
            });
            pin_on(c.net).map(|p| (c, p, 0.0)).or_else(|| through.min_by(|a, b| a.2.total_cmp(&b.2)))
        }).filter(|h| h.2 < 1e4).collect();
        out.sort_by(|a, b| a.2.total_cmp(&b.2));
        out
    }

    /// All mistakes that are usual at a plug.
    pub(super) fn cases_of(&self, plug: &Plug, all: &[Plug], ask: &Tries, g: &Ground) -> Vec<Case> {
        let view = self.view();
        let right = self.right_volts(plug);
        let mut out: Vec<Case> = Vec::new();
        let mut add = |wrong: Wrong, what: String, outer: Vec<Outer>, is_back: bool, most: f64| {
            let touched = self.touched(plug, &outer);
            let hit = self.nets_behind(&touched.iter().copied().collect::<Vec<_>>());
            out.push(Case { wrong, what, outer, touched, hit, is_back, most, drives: None });
        };
        let is_fed = plug.feeds().next().is_some();
        let cable = self.plug_cable(plug);
        let count = plug.contacts.len();
        if is_fed && plug.turns() && ask.volts.is_none() {
            if plug.sort == Sort::Pins && count > 2 {
                let turned = |k: usize| Some(count - 1 - k);
                if let Some(outer) = self.plugged(&cable, plug, &turned) {
                    add(Wrong::Turned, "the cable turned round".to_owned(), outer, true, right);
                }
                // In two rows the next pin of the same row is two numbers on.
                let lib = view.footprint(plug.part).lib_id.to_uppercase();
                let step = if lib.contains("2X") { 2 } else { 1 };
                for (on, back) in [(step, 0), (0, step)] {
                    if let Some(outer) = self.plugged(&cable, plug, &|k: usize| (k + on).checked_sub(back)) {
                        add(Wrong::Shifted, format!("the cable one pin too far {}", if on > 0 { "up" } else { "down" }), outer, true, right);
                    }
                }
            } else {
                let swap = |o: Outer| match o.does {
                    Does::Source { .. } => Outer { ends: [o.ends[1], o.ends[0]], ..o },
                    _ => o,
                };
                let what = match plug.sort {
                    Sort::Holder | Sort::Cell => "the battery put in the wrong way round",
                    Sort::Barrel => "a power supply with plus outside",
                    _ => "plus and minus swapped",
                };
                let outer = self.plugged(&cable, plug, &|k| Some(k));
                let outer = outer.unwrap_or_else(|| self.as_usual(plug).outer);
                add(Wrong::Turned, what.to_owned(), outer.into_iter().map(swap).collect(), true, right);
            }
        }
        if is_fed {
            let high = ask.volts.map(|v| (v, String::new())).or_else(|| self.mistaken(plug));
            if let Some((volts, what)) = high.filter(|h| h.0 > right) {
                let case = self.high(plug, volts);
                add(case.wrong, if what.is_empty() { case.what } else { what }, case.outer, false, volts);
            }
        }
        if ask.volts.is_some() {
            return out;
        }
        // Cables of other connectors that fit in here.
        let bare = |p: &Plug| p.contacts.iter().map(|c| (std::mem::discriminant(&c.role), if let Role::Brings(v) | Role::Gives(Some(v)) = c.role { (v * 10.0) as i64 } else { 0 })).collect::<Vec<_>>();
        let mut seen = vec![bare(plug)];
        for other in all.iter().filter(|o| plug.takes(o)) {
            if seen.len() > FEW || seen.contains(&bare(other)) || other.feeds().next().is_none() {
                continue;
            }
            seen.push(bare(other));
            let cable = self.plug_cable(other);
            let Some(mut outer) = self.plugged(&cable, plug, &|k| Some(k)) else { continue };
            let used: Vec<usize> = outer.iter().filter_map(|o| o.element).collect();
            outer.extend(self.inputs.iter().filter(|i| i.part == Some(plug.part) && !used.contains(&i.element)).map(|i| self.gone(i.element)));
            let most = cable.supplies.iter().map(|s| s.1).fold(right, f64::max);
            add(Wrong::Socket(other.part), format!("the cable of {} in here", view.part(other.part).reference), outer, true, most);
        }
        // Something that bridges two contacts, such as a wire that hangs out or the tip of a meter.
        let is_supply = |c: &Contact| matches!(c.role, Role::Brings(_) | Role::Gives(_));
        let is_open = matches!(plug.sort, Sort::Pins | Sort::Terminal | Sort::Pads | Sort::Other | Sort::Machine);
        let near = if is_open { self.neighbours(plug) } else { Vec::new() };
        let volts = |c: &Contact| g.most.volts[c.net.0 as usize];
        let mut slips: Vec<(&Contact, &Contact)> = near.iter().filter_map(|&(a, b)| match (is_supply(a), is_supply(b)) {
            (true, _) if b.role == Role::Signal => Some((a, b)),
            (_, true) if a.role == Role::Signal => Some((b, a)),
            // Two different supplies.
            (true, true) if (volts(a) - volts(b)).abs() > 0.5 => Some((a, b)),
            _ => None,
        }).collect();
        // The highest voltage at each signal does the most.
        slips.sort_by(|a, b| volts(b.0).total_cmp(&volts(a.0)));
        slips.truncate(FEW);
        for (a, b) in slips {
            let outer = self.as_usual(plug).outer.into_iter().chain([Outer { element: None, does: Does::Resistor { ohms: SHORT }, ends: [End::Pad(a.pad), End::Pad(b.pad)] }]).collect();
            add(Wrong::Slips, format!("{} touches {}", named(self, a), named(self, b)), outer, false, volts(a).abs().max(right));
        }
        // Outputs on ground.
        let low = plug.contacts.iter().find(|c| c.role == Role::Ground).map_or(End::Ground, |c| End::Pad(c.pad));
        let drives = |c: &Contact| volts(c).abs() > 1.0 && self.elements.iter().any(|e| {
            let place = match e.does {
                Does::Field { .. } | Does::Bipolar { .. } => [0, 2],
                Does::Switch { .. } | Does::Coil { .. } => [0, 1],
                _ => return false,
            };
            place.iter().any(|k| e.ends[*k].net(&view) == Some(c.net))
        });
        let mut done: Vec<u32> = Vec::new();
        for c in &plug.contacts {
            let is_out = matches!(c.role, Role::Gives(_)) && volts(c).abs() > 0.5 || c.role == Role::Signal && drives(c);
            let rail = self.rails.of(c.net);
            if !is_out || done.contains(&rail) || done.len() >= FEW {
                continue;
            }
            done.push(rail);
            let outer = vec![Outer { element: None, does: Does::Resistor { ohms: SHORT }, ends: [End::Pad(c.pad), low] }];
            let outer = outer.into_iter().chain(self.as_usual(plug).outer).collect();
            add(Wrong::Shorted, format!("{} on ground", named(self, c)), outer, false, volts(c).abs());
        }
        // A finger.
        let is_reached = plug.who == Who::Anybody && matches!(plug.sort, Sort::Terminal | Sort::Machine | Sort::Audio | Sort::Holder | Sort::Pins | Sort::Other);
        let near = if is_reached { self.neighbours(plug) } else { Vec::new() };
        if near.iter().any(|(a, b)| a.role == Role::Signal || b.role == Role::Signal) {
            let used = |c: &Contact| c.role != Role::Free;
            let bridges = near.iter().filter(|(a, b)| used(a) && used(b)).map(|(a, b)| Outer { element: None, does: Does::Resistor { ohms: FINGER }, ends: [End::Pad(a.pad), End::Pad(b.pad)] });
            let outer = self.as_usual(plug).outer.into_iter().chain(bridges).collect();
            add(Wrong::Finger, "a wet finger over all contacts".to_owned(), outer, false, right);
        }
        // A pin of a processor on ground, while the program holds it high.
        let held = self.held_high(plug, g);
        if let Some((c, pin)) = held.first().map(|(c, pin, _)| (*c, *pin)) {
            let at = |end: End| self.volts_of(&g.most, end);
            let volts = at(pin.supply) - at(pin.ground);
            let short = Outer { element: None, does: Does::Resistor { ohms: SHORT }, ends: [End::Pad(c.pad), low] };
            let source = Outer { element: None, does: Does::Source { volts, ohms: HELD }, ends: [End::Pad(pin.pad), pin.ground] };
            out.push(Case {
                wrong: Wrong::Shorted,
                what: format!("{} on ground, while the program holds it high", named(self, c)),
                outer: self.as_usual(plug).outer.into_iter().chain([short, source]).collect(),
                touched: held.iter().filter(|h| h.2 < 1.0).map(|h| h.0.net).collect(),
                hit: BTreeSet::new(),
                is_back: false,
                most: right,
                drives: Some((pin, volts)),
            });
        }
        out
    }
}

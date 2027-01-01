//! What people do to a board at its plugs: a battery the wrong way round, 24 V into the plug for 5 V, a cable in the wrong
//! socket, an output on ground, a wet finger. What survives, what dies, and which small circuit would have saved it.
//!
//! The board is simulated at rest with each mishap, as when a part of it breaks. The circuits that could help are put
//! into the same simulation, and only what worked there is told.

mod cases;
mod fix;
mod pins;

pub use fix::{Bought, Fix, Kind as FixKind, Spot as FixSpot};

use crate::element::{Curve, Does, Element, End};
use crate::fault::{NOTHING, shown};
use crate::input::NOBODY;
use crate::plug::{Plug, Role};
use crate::report::{all_pins, filled};
use crate::trial::{GUARDS, BACKWARDS, Change, Event, GoesOn, Ground, How, Job, Level, change, sentences};
use crate::view::View;
use crate::{Bench, Settings, State, Work, amps, three};
use cases::Case;
use ecad_board::{Board, NetId};
use ecad_heat::Body;
use ecad_intent::Intent;
use ecad_roles::{Drawn, Kind, NetKind, PadRef, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_schematic::Design;
use fix::{LINES, NEW, Needs};
use pins::{Pin, holds};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};

/// What somebody does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wrong {
    /// Plus and minus swapped, or a cable turned round.
    Turned,
    /// One pin beside where it belongs.
    Shifted,
    /// A supply with so many volts instead of the right one.
    High(f64),
    /// The cable of another connector, by its part.
    Socket(u32),
    /// A contact that brings or gives a supply touches the one beside it.
    Slips,
    /// An output on ground.
    Shorted,
    Finger,
}

/// How it ends, the worst first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Ending {
    /// Something burns or bursts.
    Burns,
    /// Parts of the board are dead.
    Dies,
    /// Nobody told what a part bears that gets too much.
    Unsure,
    /// A fuse has to be replaced.
    Fuse,
    /// All is well again once the mistake is undone.
    Lives,
    /// The simulation found no answer.
    Unknown,
}

impl Ending {
    pub const ALL: [Ending; 6] = [Ending::Burns, Ending::Dies, Ending::Unsure, Ending::Fuse, Ending::Lives, Ending::Unknown];

    /// A few words for a list.
    pub fn says(self) -> &'static str {
        match self {
            Ending::Burns => "can burn or burst",
            Ending::Dies => "kills parts",
            Ending::Unsure => "may kill parts",
            Ending::Fuse => "needs a new fuse",
            Ending::Lives => "survives",
            Ending::Unknown => "not worked out",
        }
    }

    pub fn is_well(self) -> bool {
        matches!(self, Ending::Fuse | Ending::Lives)
    }
}

/// One mistake at one plug.
#[derive(Clone, PartialEq, Debug)]
pub struct Mishap {
    /// By its place in [`Misuses::plugs`].
    pub plug: usize,
    pub wrong: Wrong,
    /// What is done: `24 V instead of 5 V`.
    pub what: String,
    pub fate: Ending,
    /// What happens then, in sentences.
    pub happens: String,
    pub harmed: Vec<u32>,
    /// The circuits that save the board, by their places in [`Misuses::fixes`], the cheapest first.
    pub saves: Vec<usize>,
}

/// A circuit at a plug, and what it is good for.
#[derive(Clone, PartialEq, Debug)]
pub struct Offer {
    pub plug: usize,
    pub fix: Fix,
    /// The mishaps that it takes the harm from, by their places.
    pub saves: Vec<usize>,
    /// The best for its plug: nothing that costs less saves as much.
    pub is_best: bool,
}

/// All that can go wrong at the plugs of a board, kept without the board.
#[derive(Clone, PartialEq, Debug)]
pub struct Misuses {
    /// To be read first.
    pub cautions: Vec<String>,
    /// Those that anybody reaches first.
    pub plugs: Vec<Plug>,
    /// Up to how many volts each plug bears at its supply, of those that were tried. None if it brings none.
    pub bears: Vec<Option<f64>>,
    /// By plug, the worst first.
    pub all: Vec<Mishap>,
    pub offers: Vec<Offer>,
    /// Plugs that weren't tried, and why.
    pub skipped: Vec<(u32, &'static str)>,
    pub assumes: Vec<String>,
}

/// What to try.
#[derive(Clone, Default, Debug)]
pub struct Tries {
    /// Only these connectors. All if empty.
    pub parts: Vec<u32>,
    /// So many volts, in place of those that are usual mistakes.
    pub volts: Option<f64>,
    /// The most that the supply outside gives, in amperes.
    pub gives: Option<f64>,
}

/// What came out of one mishap.
struct Judged {
    fate: Ending,
    happens: String,
    harmed: Vec<u32>,
}

/// Less than this the wrong way round, in volts, is what a diode leaves over that holds the rest.
const LEFT: f64 = 1.3;
/// Steps of voltage that are tried to find out how much a plug bears.
const STEPS: [f64; 12] = [5.0, 6.0, 9.0, 12.0, 15.0, 20.0, 24.0, 28.0, 36.0, 48.0, 54.0, 60.0];
/// From this on a person should not touch it, and no more than that is tried (the limit for extra-low voltage).
const TOUCH: f64 = 60.0;

/// What gets so hot on a good day already, in °C, is something that the simulation doesn't understand or a fault of the
/// board. Neither comes from the mistake.
const HOT_ANYWAY: f64 = 200.0;

/// Whether a fuse comes back by itself.
fn comes_back(view: &View, part: u32) -> bool {
    let about = view.about(part);
    let lib = view.footprint(part).lib_id.to_uppercase();
    ["PTC", "POLYFUSE", "POLYSWITCH", "RESETTABLE", "RESETABLE", "MF-", "NANOSMD", "MICROSMD", "MINISMD", "MULTIFUSE", "0ZC", "0ZR", "1812L", "1206L", "0805L", "1210L", "PPTC", "SMD050", "SMD100", "SMD110"]
        .iter().any(|w| about.contains(w) || lib.contains(w))
}

impl Bench<'_> {
    /// The circuit with a mishap and maybe a circuit that should help, and where the pins and what makes its fuse trip
    /// stand in it.
    fn misused(&self, plug: &Plug, case: &Case, pins: &[Pin], fixes: &[&Fix], off: &[usize]) -> (Job, Vec<(usize, Pin)>, Vec<usize>) {
        let view = self.view();
        let mut change = Change::default();
        change.does.extend(off.iter().map(|i| (*i, NOTHING)));
        // Each net that goes through a circuit gets a node of its own at the plug.
        let mut nodes: Vec<(NetId, u8)> = Vec::new();
        let mut trips = Vec::new();
        for fix in fixes {
            for &net in &fix.nets {
                let k = nodes.len() as u8;
                let (own, fuses, trip) = fix.elements(k, net);
                let at = change.more.len();
                change.fuses.extend(fuses.into_iter().map(|(i, most)| (at + i, most)));
                trips.extend(trip.map(|i| at + i));
                change.more.extend(own);
                nodes.push((net, k));
            }
        }
        let outside = |end: End| match end {
            End::Pad(r) if r.part == plug.part => nodes.iter().find(|n| n.0 == view.net(r)).map_or(end, |n| End::Inside(NEW, 4 * n.1)),
            _ => end,
        };
        for o in &case.outer {
            let ends = vec![outside(o.ends[0]), outside(o.ends[1])];
            match o.element {
                Some(i) => {
                    change.does.push((i, o.does));
                    change.ends.push((i, ends));
                }
                None => change.more.push(Element { part: NOBODY, does: o.does, ends }),
            }
        }
        if case.is_back {
            // Chips take something that way round too, or a diode in the way would only leak and hold nothing back.
            let rails: BTreeSet<NetId> = self.elements.iter().filter(|e| !matches!(e.does, Does::Source { .. })).flat_map(|e| &e.ends)
                .filter_map(|end| end.net(&view)).filter(|n| view.roles.kind(*n) == NetKind::Supply).collect();
            change.more.extend(rails.into_iter().map(|n| Element { part: NOBODY, does: Does::Resistor { ohms: BACKWARDS }, ends: vec![End::Net(n), End::Ground] }));
        }
        // Small diodes at the lines, which the simulation leaves out else.
        for (net, r) in self.guards_at(&case.hit) {
            let (volts, _) = crate::guard::read(&view.names(r.part));
            change.more.push(Element { part: r.part, does: Does::Diode(Curve::Zener(volts)), ends: vec![view.ground(r.part), End::Net(net)] });
        }
        let clamps = pins.iter().map(|p| {
            let at = change.more.len();
            change.more.extend(p.elements());
            (at, *p)
        }).collect();
        let job = Job { part: plug.part, how: How::Turned, what: String::new(), change, least: Level::Hidden, quiet: String::new() };
        (job, clamps, trips)
    }

    /// Where a chip that protects gets its voltage.
    fn input_of(&self, part: u32) -> Option<NetId> {
        const NAMES: [&str; 7] = ["VIN", "IN", "ANODE", "VCC", "VS", "VDD", "A"];
        let view = self.view();
        let called = |name: &str| view.pads(part).find(|r| view.pin(*r).trim_end_matches(|c: char| c.is_ascii_digit() || c == '_') == name);
        NAMES.iter().find_map(|n| called(n)).map(|r| view.net(r)).filter(|n| *n != NetId::NONE)
    }

    /// The transistors that a chip beside them switches off, by their elements: at this state of the board, or all that could
    /// be if there is none.
    fn gates(&self, state: Option<&State>, g: &Ground) -> Vec<usize> {
        let view = self.view();
        let mut out = Vec::new();
        for part in (0..self.parts.len() as u32).filter(|p| !view.is_absent(*p)) {
            let Some(held) = holds(&view, part) else { continue };
            let Some(input) = self.input_of(part) else { continue };
            let usual = g.most.volts[input.0 as usize];
            let most = held.cuts.map(|c| if c.is_finite() { c } else { 1.3 * usual.abs() });
            let is_off = state.is_none_or(|s| {
                let volts = s.volts[input.0 as usize];
                volts < -0.3 && usual > 0.3 || most.is_some_and(|m| usual > 0.3 && volts > m)
            });
            if !is_off {
                continue;
            }
            let own: BTreeSet<NetId> = view.pads(part).map(|r| view.net(r)).filter(|n| !matches!(view.roles.kind(*n), NetKind::Ground | NetKind::None)).collect();
            out.extend(self.elements.iter().enumerate().filter(|(_, e)| {
                matches!(e.does, Does::Field { .. }) && e.part != part && e.ends[1].net(&view).is_some_and(|n| own.contains(&n))
            }).map(|(i, _)| i));
        }
        out
    }

    /// Protection parts on the nets behind these contacts.
    fn guards_at(&self, hit: &BTreeSet<NetId>) -> Vec<(NetId, PadRef)> {
        let view = self.view();
        let is_one = |r: &&PadRef| view.part_kind(r.part) == Kind::Protection && !view.is_absent(r.part) && view.ground(r.part) != End::Ground;
        hit.iter().flat_map(|n| view.on(*n).iter().filter(is_one).map(|r| (*n, *r))).collect()
    }

    fn judge(&self, plug: &Plug, case: &Case, fixes: &[&Fix], g: &Ground) -> Judged {
        let view = self.view();
        let mut sure: Vec<Pin> = Vec::new();
        let mut open: Vec<Pin> = Vec::new();
        for p in self.pins_on(&case.hit) {
            if p.elements().is_empty() || p.bears == pins::Bears::Nobody { open.push(p) } else { sure.push(p) }
        }
        let mut off: Vec<usize> = Vec::new();
        /// So often a chip may cut off, or more pins may turn out to get too much.
        const ROUNDS: usize = 4;
        let mut round = 0;
        let (warm, job, clamps, trips) = loop {
            let (job, clamps, trips) = self.misused(plug, case, &sure, fixes, &off);
            let warm = match self.warmed(&job, g) {
                Ok(warm) => warm,
                // A chip that moves its transistors needn't come to rest. They are off at such a voltage.
                Err(_) if round == 0 && !self.gates(None, g).is_empty() => {
                    off.extend(self.gates(None, g));
                    round += 1;
                    continue;
                }
                Err(why) => return Judged { fate: Ending::Unknown, happens: format!("The simulation found no answer: {why}."), harmed: Vec::new() },
            };
            round += 1;
            // Chips in the way that cut off.
            let cuts = |(i, e): &(usize, &Element)| {
                let is_one = matches!(e.does, Does::Switch { .. } | Does::Linear { .. } | Does::Switching { .. } | Does::Charger { .. });
                if !is_one || e.part == NOBODY || off.contains(i) || warm.now.gone.contains(i) {
                    return false;
                }
                // A switch in a chip has a guard against heat, as all of them in common use do.
                let is_hot = warm.now.state.celsius.get(e.part as usize).is_some_and(|c| *c > GUARDS) && warm.heat_of.celsius.get(e.part as usize).is_none_or(|c| *c < GUARDS);
                if matches!(e.does, Does::Switch { .. }) && matches!(view.part_kind(e.part), Kind::Chip | Kind::Regulator) && is_hot {
                    return true;
                }
                let volts = self.volts_of(&warm.now.state, e.ends[0]);
                let usual = self.volts_of(&g.most, e.ends[0]);
                let cuts = holds(&view, e.part).and_then(|h| h.cuts).map(|c| if c.is_finite() { c } else { 1.3 * usual.abs() });
                volts < -0.3 && usual > 0.3 || cuts.is_some_and(|c| volts > c)
            };
            let mut more: Vec<usize> = self.elements.iter().enumerate().filter(cuts).map(|(i, _)| i).collect();
            more.extend(self.gates(Some(&warm.now.state), g).into_iter().filter(|i| !off.contains(i)));
            let (far, near): (Vec<Pin>, Vec<Pin>) = open.iter().partition(|p| p.is_far(self, &warm.now.state) && p.bears == pins::Bears::Nobody);
            if round >= ROUNDS || more.is_empty() && far.is_empty() {
                break (warm, job, clamps, trips);
            }
            off.extend(more);
            sure.extend(far);
            open = near;
        };
        let now = &warm.now;
        let blew = now.events.iter().any(|e| matches!(e, Event::Blows(_) | Event::BlowsNew(_)));
        let mut harms = self.harms(&job, now, g, warm.heat_of, &warm.cooled);
        let first = self.elements.len();
        // A diode leaves a little the wrong way round, which nothing minds for the moment until the fuse opens.
        let has_guard = blew || !trips.is_empty() || !self.guards().is_empty();
        harms.retain(|h| {
            if h.is_flow {
                return false;
            }
            let Some(volts) = h.volts else {
                if h.text.contains(" hot") && warm.heat_of.celsius.get(h.part as usize).is_some_and(|c| *c > HOT_ANYWAY) {
                    return false;
                }
                // What is nearly too hot on a good day isn't the fault of who made the mistake.
                let at = h.part as usize;
                let is_same = now.state.watts[at] < 1.1 * g.most.watts[at] + 0.01 && now.state.celsius.get(at).zip(warm.heat_of.celsius.get(at)).is_some_and(|(is, was)| *is < was + 30.0);
                if is_same && h.text.contains(" hot") {
                    return false;
                }
                // A chip that is there to hold off what comes takes next to nothing.
                return !(h.text.contains(" hot") && holds(&view, h.part).is_some_and(|k| self.input_of(h.part).is_some_and(|n| (k.low..=k.high).contains(&now.state.volts[n.0 as usize]))));
            };
            let is_borne = holds(&view, h.part).is_some_and(|k| (k.low..=k.high).contains(&volts));
            !is_borne && !(has_guard && (-LEFT..0.0).contains(&volts))
        });
        let mut says: Vec<String> = Vec::new();
        let mut fate = Ending::Lives;
        let mut worse = |to: Ending| fate = fate.min(to);
        for event in &now.events {
            match *event {
                Event::Blows(part) if comes_back(&view, part) => says.push(format!("{} trips, and comes back once it has cooled", view.name(part))),
                Event::Blows(part) => {
                    says.push(format!("{} blows", view.name(part)));
                    worse(Ending::Fuse);
                }
                Event::BlowsNew(_) => says.push("The fuse trips, and comes back once it has cooled".to_owned()),
                _ => {}
            }
        }
        for input in self.inputs.iter().filter(|i| i.cells > 0 && i.part == Some(plug.part)) {
            /// From so many amperes on, a cell without a fuse in the way is a fire.
            const FIRE: f64 = 5.0;
            let taken = now.state.amps[input.element][0].abs();
            if taken > FIRE && taken > 3.0 * g.most.amps[input.element][0].abs() {
                says.push(format!("The cell gives {} and nothing stops it: a lithium cell can burn", amps(taken)));
                worse(Ending::Burns);
            }
        }
        // A diode that has to hold it for ever burns.
        for &k in &trips {
            if now.state.amps[first + k][0].abs() > 0.05 {
                says.push("The diode gets hot, as the supply outside doesn't give enough to trip the fuse".to_owned());
                worse(Ending::Burns);
            }
        }
        let mut told: Vec<(bool, bool, u32, String)> = harms.into_iter().map(|h| (!h.is_fire, h.is_doubt, h.part, h.text)).collect();
        // What a chip turns into heat with far too many volts is a guess. The volts aren't.
        for (is_cold, is_doubt, part, text) in told.iter_mut().filter(|t| t.3.contains(" hot")) {
            let across = |s: &State| self.elements.iter().filter(|e| e.part == *part && matches!(e.does, Does::Load { .. })).map(|e| self.volts_of(s, e.ends[0]) - self.volts_of(s, e.ends[1])).fold(0.0, |m: f64, v| if v.abs() > m.abs() { v } else { m });
            let (volts, was) = (across(&now.state), across(&g.most));
            let limit = view.supply_volts(*part);
            let gets = match limit {
                Some(limit) if volts > 1.02 * limit => format!("{} V, and is made for {} V", three(volts), three(limit)),
                _ if volts < -0.5 && was > 0.3 => format!("{} V the wrong way round", three(-volts)),
                None if volts > 1.15 * was + 0.2 => format!("{} V instead of {} V, and nobody told what it bears", three(volts), three(was)),
                _ => continue,
            };
            (*is_cold, *is_doubt) = (true, limit.is_none() && volts > 0.0);
            *text = format!("{} gets {gets}", view.name(*part));
        }
        // Below 12 V many a chip for 5 V still lives. None for 3 to 5 V does above.
        for (is_cold, is_doubt, part, _) in &mut told {
            let high = self.elements.iter().filter(|e| e.part == *part && matches!(e.does, Does::Load { .. })).map(|e| self.volts_of(&now.state, e.ends[0])).fold(0.0, f64::max);
            *is_doubt &= *is_cold && high < 12.0;
        }
        let states: Vec<&State> = now.before.iter().chain([&now.state]).collect();
        for (at, pin) in clamps.iter().map(|(at, p)| (Some(*at), *p)).chain(open.iter().map(|p| (None, *p))) {
            let flows = at.filter(|_| !pin.elements().is_empty()).map(|at| [now.state.amps[first + at][0], now.state.amps[first + at + 1][0]]);
            if let Some((text, is_sure)) = pin.harm(self, &states, flows) {
                match told.iter_mut().find(|t| t.2 == pin.pad.part) {
                    Some(t) => {
                        if is_sure && (t.1 || t.3.contains(" hot")) {
                            *t = (true, false, pin.pad.part, text);
                        }
                    }
                    None => told.push((true, !is_sure, pin.pad.part, text)),
                }
            }
        }
        let fed = self.fed_by(plug, case);
        if let Some((pin, volts)) = case.drives {
            let gives = (volts - self.volts_of(&now.state, End::Pad(pin.pad)) + self.volts_of(&now.state, pin.ground)) / pins::HELD;
            let most = pins::gives(&view, pin.pad.part);
            if gives > 1.02 * most {
                told.push((true, true, pin.pad.part, format!("Pin {} of {} gives {}, and is made for {} at most", view.roles.pad(pin.pad).number, view.name(pin.pad.part), amps(gives), amps(most))));
            }
        }
        for (part, text, is_sure) in self.strangers(plug, &fed, &states, g) {
            if !told.iter().any(|t| t.2 == part) {
                told.push((true, !is_sure, part, text));
            }
        }
        told.sort_by_key(|t| (t.0, t.1));
        for (is_cold, is_doubt, ..) in &told {
            worse(if !is_cold { Ending::Burns } else if *is_doubt { Ending::Unsure } else { Ending::Dies });
        }
        /// So many are named, the rest is counted.
        const FEW: usize = 3;
        says.extend(told.iter().take(FEW).map(|t| t.3.clone()));
        if told.len() > FEW {
            says.push(format!("{} more {}", told.len() - FEW, if told.len() == FEW + 1 { "part takes harm" } else { "parts take harm" }));
        }
        let harmed: Vec<u32> = told.iter().map(|t| t.2).collect();
        if harmed.is_empty() {
            let is_fed = matches!(case.wrong, Wrong::High(_) | Wrong::Turned) && case.touched.is_empty();
            match is_fed && says.is_empty() && !self.is_felt(&now.state, g) {
                true => {
                    let others = self.others_at(plug, &fed, &now.state, g);
                    if !others.is_empty() {
                        worse(Ending::Unsure);
                        says.push(format!("What is plugged in at {} gets it too, and nobody told what that bears", others.join(" and ")));
                    } else {
                        says.push(self.goes_on(plug, &now.state, g));
                    }
                }
                false => says.push(self.goes_on(plug, &now.state, g)),
            }
        }
        Judged { fate, happens: sentences(&says), harmed }
    }

    /// Whether anything that takes power gets another voltage than on a good day.
    fn is_felt(&self, state: &State, g: &Ground) -> bool {
        self.elements.iter().any(|e| {
            let is_one = matches!(e.does, Does::Load { .. } | Does::Linear { .. } | Does::Switching { .. } | Does::Charger { .. } | Does::Switch { .. } | Does::Amplifier | Does::Comparator { .. } | Does::Diode(Curve::Light(_)));
            is_one && e.ends.iter().any(|end| {
                let (now, was) = (self.volts_of(state, *end), self.volts_of(&g.most, *end));
                (now - was).abs() > 0.05 * was.abs() + 0.05
            })
        })
    }

    /// The nets that the power of a plug gets to by itself, without a regulator in between.
    fn fed_by(&self, plug: &Plug, case: &Case) -> BTreeSet<NetId> {
        let view = self.view();
        let is_one = |n: &NetId| !matches!(view.roles.kind(*n), NetKind::Ground | NetKind::None);
        let outside = case.outer.iter().filter(|o| matches!(o.does, Does::Source { .. })).flat_map(|o| o.ends).filter_map(|e| e.net(&view));
        let mut out: BTreeSet<NetId> = plug.feeds().map(|f| f.0.net).chain(outside).filter(is_one).collect();
        loop {
            let before = out.len();
            for e in &self.elements {
                let (a, b) = match e.does {
                    Does::Resistor { ohms } if ohms <= 10.0 => (0, 1),
                    Does::Coil { .. } | Does::Switch { .. } | Does::Diode(_) => (0, 1),
                    Does::Field { .. } => (0, 2),
                    _ => continue,
                };
                let (Some(a), Some(b)) = (e.ends[a].net(&view), e.ends[b].net(&view)) else { continue };
                if out.contains(&a) != out.contains(&b) {
                    out.extend([a, b].into_iter().filter(|n| is_one(n)));
                }
            }
            if out.len() == before {
                return out;
            }
        }
    }

    /// Chips at the nets of a plug that get too much or the wrong way round, and of which the simulation knows nothing
    /// there. Nobody may think that they bear it.
    fn strangers(&self, plug: &Plug, fed: &BTreeSet<NetId>, states: &[&State], g: &Ground) -> Vec<(u32, String, bool)> {
        let view = self.view();
        let mut out: Vec<(u32, String, bool)> = Vec::new();
        for &net in fed {
            let was = g.most.volts[net.0 as usize];
            let all = states.iter().map(|s| s.volts[net.0 as usize]);
            let (least, most) = (all.clone().fold(f64::MAX, f64::min), all.fold(f64::MIN, f64::max));
            let (is_more, is_back) = (most > 1.15 * was.max(0.0) + 0.3, least < -0.5 && was > -0.3);
            if was < 0.3 && most < 6.0 && !is_back || !is_more && !is_back {
                continue;
            }
            for &r in view.on(net) {
                let is_one = matches!(view.part_kind(r.part), Kind::Chip | Kind::Regulator) && !view.is_absent(r.part) && !view.is_plug(r.part) && r.part != plug.part;
                let is_known = self.elements.iter().any(|e| e.part == r.part && e.ends.iter().any(|end| end.net(&view) == Some(net)));
                if !is_one || is_known || out.iter().any(|o| o.0 == r.part) {
                    continue;
                }
                let held = holds(&view, r.part).map(|k| (k.low, k.high));
                let pin = match pins::bears(&view, r) {
                    pins::Bears::Volts(low, high) => Some((low, high)),
                    _ => None,
                };
                let limits = held.or(pin).or(view.supply_volts(r.part).map(|v| (-0.3, v)));
                if limits.is_some_and(|(low, high)| least >= low - 0.05 && most <= 1.02 * high) {
                    continue;
                }
                let name = match self.elements.iter().any(|e| e.part == r.part) {
                    true => format!("pin {} of {}", view.roles.pad(r).number, view.name(r.part)),
                    false => view.name(r.part),
                };
                let gets = if is_back { format!("{} V the wrong way round", three(-least)) } else { format!("{} V instead of {} V", three(most), three(was)) };
                out.push(match limits {
                    Some((low, high)) => (r.part, format!("{name} gets {gets}, and bears {} V", three(if is_back { low } else { high })), true),
                    None => (r.part, format!("{name} gets {gets}, and nobody told what it bears"), false),
                });
            }
        }
        /// The least that transistors in common use bear between their ends, in volts.
        const LEAST: f64 = 20.0;
        for e in self.elements.iter().filter(|e| e.part != NOBODY && matches!(e.does, Does::Field { .. } | Does::Bipolar { .. })) {
            let across = |s: &State| (self.volts_of(s, e.ends[0]) - self.volts_of(s, e.ends[2])).abs();
            let most = states.iter().map(|s| across(s)).fold(0.0, f64::max);
            let is_known = view.made(e.part).is_some_and(|m| m.0.volts.is_some());
            if most > LEAST + 0.5 && most > 1.15 * across(&g.most) && !is_known && !out.iter().any(|o| o.0 == e.part) {
                out.push((e.part, format!("{} has {} V across it, and nobody told what it bears", view.name(e.part), three(most)), false));
            }
        }
        out
    }

    /// Other plugs on the nets that get another voltage than usual.
    fn others_at(&self, plug: &Plug, fed: &BTreeSet<NetId>, state: &State, g: &Ground) -> Vec<String> {
        let view = self.view();
        let is_changed = |n: &&NetId| (state.volts[n.0 as usize] - g.most.volts[n.0 as usize]).abs() > 0.15 * g.most.volts[n.0 as usize].abs() + 0.3;
        let mut out: Vec<u32> = fed.iter().filter(is_changed).flat_map(|n| view.on(*n)).map(|r| r.part).filter(|p| *p != plug.part && view.is_plug(*p)).collect();
        out.sort();
        out.dedup();
        /// More than these say nothing.
        const FEW: usize = 3;
        out.into_iter().take(FEW).map(|p| view.part(p).reference.to_string()).collect()
    }

    /// What the board does meanwhile, if nothing takes harm.
    fn goes_on(&self, plug: &Plug, state: &State, g: &Ground) -> String {
        let view = self.view();
        let own: Vec<u32> = plug.contacts.iter().map(|c| self.rails.of(c.net)).collect();
        let supplies = self.supplies(&g.most);
        let low: Vec<_> = supplies.iter().filter(|s| s.volts.abs() > 0.3 && state.volts[s.net.0 as usize] / s.volts < 0.9).collect();
        let inner = low.iter().find(|s| !own.contains(&self.rails.of(s.net))).or_else(|| low.first());
        match inner {
            None => "Everything goes on".to_owned(),
            Some(_) if low.len() == supplies.len() => "The board stays off and takes no harm".to_owned(),
            Some(s) => format!("Meanwhile {}", change(&shown(&view, s.net), s.volts, state.volts[s.net.0 as usize])),
        }
    }

    /// Whether the board still works as it should with a circuit at a plug.
    fn works_with(&self, plug: &Plug, fix: &Fix, g: &Ground) -> bool {
        let case = self.as_usual(plug);
        let (job, ..) = self.misused(plug, &case, &[], &[fix], &[]);
        let Ok(now) = self.settle(&job, Work::Most, &BTreeMap::new(), g) else { return false };
        let own: Vec<u32> = plug.contacts.iter().map(|c| self.rails.of(c.net)).collect();
        now.events.iter().all(|e| !matches!(e, Event::Blows(_) | Event::BlowsNew(_))) && self.supplies(&g.most).iter().filter(|s| s.volts.abs() > 0.3).all(|s| {
            let least = if own.contains(&self.rails.of(s.net)) { 0.88 } else { 0.95 };
            now.state.volts[s.net.0 as usize] / s.volts >= least
        })
    }

    /// The circuits worth trying at a plug, for its supplies and for the outputs and lines that were hit.
    fn fixes_for(&self, plug: &Plug, cases: &[(usize, &Case)], g: &Ground) -> Vec<Fix> {
        let view = self.view();
        let nets = |fits: &dyn Fn(&Role) -> bool| {
            let mut out: Vec<NetId> = plug.contacts.iter().filter(|c| fits(&c.role)).map(|c| c.net).collect();
            out.sort();
            out.dedup();
            out
        };
        let mut out: Vec<Fix> = Vec::new();
        let feeds = nets(&|r| matches!(r, Role::Brings(_)));
        let is_fed = cases.iter().any(|(_, c)| matches!(c.wrong, Wrong::Turned | Wrong::High(_) | Wrong::Shifted | Wrong::Socket(_)));
        if !feeds.is_empty() && is_fed {
            let right = self.right_volts(plug);
            let most = cases.iter().map(|(_, c)| c.most).fold(right, f64::max);
            let taken = self.inputs.iter().filter(|i| i.part == Some(plug.part)).map(|i| g.full.amps[i.element][0].abs()).fold(0.0, f64::max);
            let all = Fix::all(&feeds, Needs { volts: right, most, amps: taken });
            out.extend(all.into_iter().filter(|f| self.works_with(plug, f, g)));
        }
        for &(_, case) in cases.iter().filter(|(_, c)| c.wrong == Wrong::Shorted && c.drives.is_none()) {
            let Some(net) = case.outer.iter().find_map(|o| o.ends[0].net(&view)) else { continue };
            // What goes out at this plug on a good day isn't known. Half an ampere is a lot for a sensor.
            let volts = g.most.volts[net.0 as usize].abs();
            out.extend(Fix::limit(net, volts, 0.38));
        }
        let hit = |c: &&crate::plug::Contact| c.role == Role::Signal && cases.iter().any(|(_, case)| case.touched.contains(&c.net));
        /// More lines than these are more than one circuit can be tried with.
        const MOST: usize = 60;
        let lines: BTreeSet<NetId> = plug.contacts.iter().filter(hit).map(|c| c.net).filter(|n| self.bears_resistor(*n, g)).take(MOST).collect();
        if !lines.is_empty() {
            let lines: Vec<NetId> = lines.into_iter().collect();
            out.extend(LINES.iter().map(|ohms| Fix::line(&lines, *ohms)));
        }
        out
    }

    /// Whether a line bears a resistor in its way: no pair, no fast bus, no bus where somebody pulls down, and no power.
    fn bears_resistor(&self, net: NetId, g: &Ground) -> bool {
        let view = self.view();
        let own = view.intent.net(net);
        let is_power = self.elements.iter().enumerate().any(|(i, e)| {
            let does = matches!(e.does, Does::Field { .. } | Does::Switch { .. } | Does::Coil { .. } | Does::Diode(_)) || matches!(e.does, Does::Bipolar { .. });
            does && e.ends.iter().zip(&g.most.amps[i]).any(|(end, a)| end.net(&view) == Some(net) && a.abs() > 2e-3)
        });
        own.partner.is_none() && own.bus == ecad_intent::Bus::Slow && !view.is_bus(net) && !is_power
    }

    /// Tries all that people do at the plugs, and all that could help. `goes_on` hears how many of how many are done, and
    /// ends it early if it gives `false`.
    pub fn misuses(&self, body: &Body, ask: &Tries, goes_on: &GoesOn) -> Result<Misuses, String> {
        let view = self.view();
        if self.inputs.is_empty() {
            return Err("no supply was found on this board, so there is nothing to power up".into());
        }
        let right = [self.run(Work::Normal)?, self.run(Work::Most)?];
        let rough = self.in_case(Body::rough(self.board).ok_or("this board has no outline yet")?);
        let g = self.good_board([&right[0], &right[1]], [&rough, body], None, Vec::new(), ask.gives, &[])?;
        let mains = self.mains();
        let mut skipped = Vec::new();
        let plugs: Vec<Plug> = self.plugs().into_iter().filter(|p| {
            let is_wanted = ask.parts.is_empty() || ask.parts.contains(&p.part);
            let is_mains = p.contacts.iter().any(|c| mains.contains(&c.net)) || self.inputs.iter().any(|i| i.part == Some(p.part) && i.is_mains);
            let is_high = p.feeds().any(|f| f.1 > TOUCH);
            if is_wanted && (is_mains || is_high) {
                skipped.push((p.part, if is_mains { "hangs on the mains, which only somebody who is trained may try" } else { "has more than 60 V, which only somebody who is trained may try" }));
            }
            is_wanted && !is_mains && !is_high
        }).collect();
        let cases: Vec<(usize, Case)> = plugs.iter().enumerate().flat_map(|(i, p)| self.cases_of(p, &plugs, ask, &g).into_iter().map(move |c| (i, c))).collect();
        let done = AtomicUsize::new(0);
        let count = cases.len() + plugs.len();
        let step = || goes_on(done.fetch_add(1, Ordering::Relaxed), count);
        let judged: Option<Vec<Judged>> = cases.par_iter().map(|(i, case)| step().then(|| self.judge(&plugs[*i], case, &[], &g))).collect();
        let judged = judged.ok_or("it was stopped")?;
        let mut all: Vec<Mishap> = cases.iter().zip(&judged).map(|((plug, c), j)| Mishap {
            plug: *plug, wrong: c.wrong, what: c.what.clone(), fate: j.fate, happens: j.happens.clone(), harmed: j.harmed.clone(), saves: Vec::new(),
        }).collect();

        let tried: Option<Vec<(Vec<Offer>, Option<f64>)>> = plugs.par_iter().enumerate().map(|(i, plug)| {
            step().then(|| {
                let bad: Vec<(usize, &Case)> = cases.iter().enumerate().filter(|(k, c)| c.0 == i && !all[*k].fate.is_well() && all[*k].fate != Ending::Unknown).map(|(k, c)| (k, &c.1)).collect();
                (self.offers(i, plug, &bad, &g), self.bears_up_to(plug, &g))
            })
        }).collect();
        let (mut offers, mut bears) = (Vec::new(), Vec::new());
        for (own, most) in tried.ok_or("it was stopped")? {
            offers.extend(own);
            bears.push(most);
        }
        for (k, offer) in offers.iter().enumerate() {
            offer.saves.iter().for_each(|m| all[*m].saves.push(k));
        }
        // The worst first, and what offers point to goes along.
        let mut order: Vec<usize> = (0..all.len()).collect();
        order.sort_by_key(|k| (all[*k].plug, all[*k].fate));
        let to: BTreeMap<usize, usize> = order.iter().enumerate().map(|(new, old)| (*old, new)).collect();
        offers.iter_mut().for_each(|o| o.saves.iter_mut().for_each(|m| *m = to[m]));
        let mut sorted: Vec<Mishap> = order.into_iter().map(|k| all[k].clone()).collect();
        sorted.iter_mut().for_each(|m| m.saves.sort_by(|a, b| offers[*a].fix.cents().total_cmp(&offers[*b].fix.cents())));

        let mut cautions = vec!["This doesn't make a board safe, and replaces no test. It shows what to look at.".to_owned()];
        if !skipped.is_empty() {
            cautions.push("What hangs on the mains or has more than 60 V was not tried: that has to be done by somebody who is trained.".to_owned());
        }
        let hot: Vec<String> = (0..self.parts.len() as u32).filter(|p| g.heats.iter().any(|h| h.celsius.get(*p as usize).is_some_and(|c| *c > HOT_ANYWAY))).map(|p| view.name(p)).collect();
        if !hot.is_empty() {
            let (few, more) = (hot.iter().take(4).cloned().collect::<Vec<_>>().join(", "), hot.len().saturating_sub(4));
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            cautions.push(format!("The simulation finds too much heat on a good day already, at {few}{more}. Look into that first: heat there isn't counted here."));
        }
        let mut assumes = vec![
            "One mistake at a time, for as long as nobody notices it. The board is looked at once it is at rest: sparks when something is plugged in are under \"Static sparks\".".to_owned(),
            "What is behind a part that dies isn't followed.".to_owned(),
            format!("A wet finger has {} between two contacts that lie beside each other, as sweat has. A short has 50 mΩ.", "1 kΩ"),
            "Pins of chips that nobody knows are taken as usual ones, with diodes to their supply that bear 20 mA. What is known of chips is from memory of their data sheets: look it up before you rely on it.".to_owned(),
            "Lines of USB have to bear their own 5 V, as its standard asks for that, so this is not tried.".to_owned(),
        ];
        assumes.extend(self.fuses_untold());
        for (k, input) in self.inputs.iter().enumerate().filter(|(_, i)| !i.is_mains) {
            let at = input.part.map_or_else(|| shown(&view, input.net), |p| view.name(p));
            let says = g.gives[k].map_or(String::new(), |most| format!(", and no more than {}", amps(most)));
            assumes.push(format!("{at} gives {} V on a good day{says}.", three(input.volts)));
        }
        Ok(Misuses { cautions, plugs, bears, all: sorted, offers, skipped, assumes })
    }

    /// What helps at a plug, each with what it saves. Only what worked.
    fn offers(&self, i: usize, plug: &Plug, bad: &[(usize, &Case)], g: &Ground) -> Vec<Offer> {
        if bad.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<Offer> = self.fixes_for(plug, bad, g).into_iter().map(|fix| {
            let saves = bad.iter().filter(|(_, case)| self.judge(plug, case, &[&fix], g).fate.is_well()).map(|b| b.0).collect();
            Offer { plug: i, fix, saves, is_best: false }
        }).collect();
        out.retain(|o| !o.saves.is_empty());
        // One that costs more and saves nothing else is no offer.
        let right = self.right_volts(plug);
        out.sort_by(|a, b| a.fix.cents().total_cmp(&b.fix.cents()));
        let mut kept: Vec<Offer> = Vec::new();
        for o in out {
            if !kept.iter().any(|k| k.fix.worth(right) <= o.fix.worth(right) && o.saves.iter().all(|m| k.saves.contains(m))) {
                kept.push(o);
            }
        }
        // The most for the supply, and then whatever is still missing.
        let mut missing: BTreeSet<usize> = kept.iter().flat_map(|o| &o.saves).copied().collect();
        while !missing.is_empty() {
            let count = |o: &Offer| o.saves.iter().filter(|m| missing.contains(m)).count();
            let Some(best) = (0..kept.len()).filter(|k| !kept[*k].is_best).max_by(|a, b| {
                count(&kept[*a]).cmp(&count(&kept[*b])).then(kept[*b].fix.worth(right).total_cmp(&kept[*a].fix.worth(right)))
            }) else { break };
            kept[best].is_best = true;
            let own = kept[best].saves.clone();
            missing.retain(|m| !own.contains(m));
        }
        kept
    }

    /// The highest voltage at a plug that does no harm, of those that are tried.
    fn bears_up_to(&self, plug: &Plug, g: &Ground) -> Option<f64> {
        let right = self.right_volts(plug);
        if plug.feeds().next().is_none() {
            return None;
        }
        let mut out = right;
        for volts in STEPS.into_iter().filter(|v| *v > 1.05 * right) {
            let case = self.high(plug, volts);
            if !self.judge(plug, &case, &[], g).fate.is_well() {
                break;
            }
            out = volts;
        }
        Some(out)
    }
}

impl Misuses {
    /// Works all out for a board. `design` is its schematic, if there is one.
    pub fn of(board: Board, design: Option<&Design>, know: &Settings, ask: &Tries, goes_on: &GoesOn) -> Result<Misuses, String> {
        let board = filled(board)?;
        let roles = Roles::with_pins(&board, &Drawn::default(), &all_pins(&board, design));
        let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
        let bench = Bench::new(&board, &roles, &intent, know);
        let body = bench.warm_body().ok_or("this board has no outline yet")?;
        bench.misuses(&body, ask, goes_on)
    }

    /// The mishaps of a plug, the worst first, with their places.
    pub fn at(&self, plug: usize) -> impl Iterator<Item = (usize, &Mishap)> {
        self.all.iter().enumerate().filter(move |(_, m)| m.plug == plug)
    }

    /// The worst that happens at a plug.
    pub fn worst(&self, plug: usize) -> Option<Ending> {
        self.at(plug).map(|(_, m)| m.fate).filter(|f| *f != Ending::Unknown).min()
    }

    pub fn count(&self, fate: Ending) -> usize {
        self.all.iter().filter(|m| m.fate == fate).count()
    }

    /// The whole list for a spreadsheet.
    pub fn csv(&self, board: &Board) -> String {
        let name = |p: u32| board.footprints[p as usize].reference().to_owned();
        let head = ["Connector", "Value", "What it is", "What people do", "How it ends", "What happens", "Parts that take harm", "What saves it", "About, in cents", "Checked by"];
        let mut rows: Vec<Vec<String>> = vec![head.iter().map(|h| (*h).to_owned()).collect()];
        rows.extend(self.all.iter().map(|m| {
            let plug = &self.plugs[m.plug];
            let best = m.saves.first().map(|o| &self.offers[*o].fix);
            vec![
                name(plug.part), board.footprints[plug.part as usize].value().to_owned(), plug.sort.says().to_owned(), m.what.clone(), m.fate.says().to_owned(), m.happens.clone(),
                m.harmed.iter().map(|p| name(*p)).collect::<Vec<_>>().join(" "), best.map(Fix::says).unwrap_or_default(), best.map(|f| format!("{:.0}", f.cents().max(1.0))).unwrap_or_default(), String::new(),
            ]
        }));
        let cell = |text: &String| format!("\"{}\"", text.replace('"', "\"\""));
        let mut out: String = rows.iter().map(|r| r.iter().map(cell).collect::<Vec<_>>().join(",") + "\r\n").collect();
        out.extend(self.cautions.iter().chain(&self.assumes).map(|text| cell(text) + "\r\n"));
        out
    }
}

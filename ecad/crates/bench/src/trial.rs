//! Every part broken once in the simulation: open, shorted, turned round. What dies then, how hot it gets, and
//! whether the test of the board finds it. Reviews for safety ask for this list, and people write it by hand.
//!
//! One part is broken at a time, and the board is looked at when it has come to rest again. A short is not left
//! alone: regulators and supplies go to their limit, and fuses blow. What a dying part does to others isn't
//! followed, as nobody knows whether it ends open or shorted.

use crate::cure::Missed;
use crate::element::{Curve, Does, Element, End};
use crate::fault::{Cases, Fault, NOTHING, shown};
use crate::figures::Loss;
use crate::first::First;
use crate::input::NOBODY;
use crate::note::watts;
use crate::report::{Runs, all_pins, filled};
use crate::stand::{PIN, RESISTORS, has};
use crate::state::Other;
use crate::strain::{Strain, What};
use crate::view::is_called;
use crate::{Act, Bench, Settings, State, Work, amps, degrees, three};
use ecad_board::{Board, NetId};
use ecad_heat::{Body, Warmth};
use ecad_intent::Intent;
use ecad_roles::{Drawn, Kind, NetKind, PadRef, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_schematic::Design;
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Hears how many faults of how many are done, and says whether the rest is still wanted.
pub type GoesOn<'a> = dyn Fn(usize, usize) -> bool + Sync + 'a;

/// How a part is broken.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum How {
    Open,
    Shorted,
    /// Put in the wrong way round, or fed with plus and minus swapped.
    Turned,
}

/// How bad it is, the worst first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Level {
    /// Something gets hotter than anything bears, or bursts.
    Burns,
    /// Other parts get more than they are made for, or may.
    Dies,
    /// A supply or a chip is gone, and nothing else takes harm.
    Stops,
    /// It goes on, with something wrong.
    Wrong,
    /// Nothing that can be measured at rest changes.
    Hidden,
    /// The simulation found no answer.
    Unknown,
}

impl Level {
    pub const ALL: [Level; 6] = [Level::Burns, Level::Dies, Level::Stops, Level::Wrong, Level::Hidden, Level::Unknown];

    /// A few words for a list.
    pub fn says(self) -> &'static str {
        match self {
            Level::Burns => "can burn or burst",
            Level::Dies => "can kill other parts",
            Level::Stops => "stops the board or a part of it",
            Level::Wrong => "goes on, but wrong",
            Level::Hidden => "nothing to see",
            Level::Unknown => "not worked out",
        }
    }
}

/// What finds a fault.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Found {
    /// The test, by a voltage: where, what it reads, and what it should.
    Volts { net: NetId, reads: f64, should: (f64, f64) },
    /// The test, by the current of its supply: what it reads, and what is usual.
    Amps { reads: f64, usual: f64 },
    /// Not the test, but somebody who measures here.
    Elsewhere { net: NetId, reads: f64, should: (f64, f64) },
    /// No voltage at rest tells it.
    Nowhere,
}

impl Found {
    /// Whether the test of the board finds it.
    pub fn is_by_test(&self) -> bool {
        matches!(self, Found::Volts { .. } | Found::Amps { .. })
    }
}

/// A net on which a voltmeter shows that something is wrong.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tell {
    pub net: NetId,
    pub reads: f64,
    pub should: (f64, f64),
    /// How many times as far off as a good board may be.
    pub off: f64,
}

/// One part broken in one way.
#[derive(Clone, PartialEq, Debug)]
pub struct Trial {
    pub part: u32,
    pub how: How,
    /// What is done to it: `shorted from input to output`.
    pub what: String,
    pub level: Level,
    /// What happens then, in sentences.
    pub happens: String,
    /// Other parts that take harm.
    pub harmed: Vec<u32>,
    /// The warmest part that gets warmer by it, in °C, and what it turns into heat, in watts. None for a
    /// regulator that switches itself off again and again.
    pub hottest: Option<(u32, f64, f64)>,
    pub found: Found,
    /// All nets that tell it, the clearest first, whether the test measures there or not.
    pub tells: Vec<Tell>,
    /// What the supplies of the board give together, and what is usual, if that tells it.
    pub takes: Option<(f64, f64)>,
    /// The pin at which a processor of the board could notice it by itself, if its program looks.
    pub noticed: Option<(u32, String)>,
    /// Nets that change the most: what they have on a good board, and now.
    pub nets: Vec<(NetId, f64, f64)>,
    /// What each of [`Trials::places`] has then.
    pub reads: Vec<f64>,
}

/// Several parts with which the same happens.
#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    /// By their places in [`Trials::all`].
    pub trials: Vec<usize>,
    /// The same happens word for word. Else it does in other places, such as in other equal channels.
    pub is_same: bool,
}

/// Where the test comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tested {
    /// The person told where it measures.
    Told,
    /// The test points of the board.
    Points,
    /// It has none, so the voltages of the first switch-on count.
    SwitchOn,
}

/// What to try, and against which test.
#[derive(Clone, Default, Debug)]
pub struct Ask {
    /// Only these parts. All if empty.
    pub parts: Vec<u32>,
    /// Where the test measures. Else at the test points.
    pub test: Vec<NetId>,
    /// The most that the supply of the board gives, in amperes.
    pub gives: Option<f64>,
    /// What the test itself hangs at nets for good, as resistors to ground in ohms.
    pub loads: Vec<(NetId, f64)>,
}

/// A board with each part broken once, kept without the board.
#[derive(Clone, PartialEq, Debug)]
pub struct Trials {
    /// To be read first.
    pub cautions: Vec<String>,
    /// The worst first.
    pub all: Vec<Trial>,
    pub rows: Vec<Row>,
    pub test: Vec<NetId>,
    pub tested: Tested,
    /// Where one can measure.
    pub places: Vec<NetId>,
    /// What each of these has on a good board: its voltage, and the least and the most.
    pub good: Vec<(f64, (f64, f64))>,
    /// Those of them that nothing holds, so that a program or a finger moves them.
    pub loose: BTreeSet<NetId>,
    /// Those at a pin of a chip that runs a program, which may do anything with them.
    pub programmed: BTreeSet<NetId>,
    /// Where else the test should measure, and how many more it finds with each, one after the other.
    pub more: Vec<(NetId, usize)>,
    /// Parts that were not tried, and why.
    pub skipped: Vec<(u32, &'static str)>,
    /// What was assumed.
    pub assumes: Vec<String>,
    /// What people call the nets, by their numbers.
    pub names: Vec<String>,
    /// And as they are written in the board.
    pub nets: Vec<String>,
    /// What the parts of the board are called.
    pub parts: Vec<String>,
    /// The test that counts if nobody says another.
    usual: (Vec<NetId>, Tested),
    /// What each part is, so that equal ones come into one row.
    kinds: Vec<(Kind, String)>,
}

/// What a part resists that is shorted, in ohms.
pub(crate) const SHORT: f64 = 0.01;
/// A fuse blows soon from so many times its current on.
pub(crate) const BLOWS: f64 = 2.0;
/// What a fuse is made for if nobody tells, in amperes.
pub(crate) const USUAL_FUSE: f64 = 2.0;
/// So often something may go to its limit or blow, until the board is at rest.
const ROUNDS: usize = 24;
/// And so often the limit of a regulator is set, until it gives what it should.
const TUNES: usize = 5;
/// The most that a power supply of the usual kind gives before it goes to its limit, in amperes, and one with USB.
pub(crate) const GIVES: f64 = 5.0;
pub(crate) const USB: f64 = 3.0;
/// That of a coin cell, of a cell that can be charged, and of others.
const COIN: f64 = 0.2;
const LITHIUM: f64 = 30.0;
const CELL: f64 = 10.0;
/// From so many amperes on, a battery without a fuse in the way is a fire.
const FIRE: f64 = 5.0;
/// Regulators switch themselves off at about this, in °C.
pub(crate) const GUARDS: f64 = 150.0;
/// Something burns above this, in °C.
pub(crate) const BURNS: f64 = 300.0;
/// What gets hotter than this is worked out with care, in °C.
const HOT: f64 = 70.0;
/// From so much more heat on it is worked out how warm the board gets, in watts.
pub(crate) const WARMS: f64 = 0.03;
/// What a supply resists at least that is the wrong way round, in ohms.
pub(crate) const BACKWARDS: f64 = 1e3;
/// A supply that is off by this part of its voltage doesn't do its work.
pub(crate) const OFF: f64 = 0.1;
/// More than this is a lot for a small light, in amperes.
const LIGHT: f64 = 0.03;
/// A test takes a current as wrong that is so many times the usual one, or only this part of it. That of chips
/// without a program is not known well. And from so many amperes on.
const MORE: f64 = 1.5;
const LESS: f64 = 0.5;
const LEAST: f64 = 0.005;
/// What a usual meter resists, in ohms. Without it, nets that nothing holds would have the voltage of the leaks.
const METER: f64 = 10e6;
/// And one for nets that nothing holds, so that only what is firm counts.
const FIRM: f64 = 100e3;
/// So many times it is worked out again how much a hot regulator still gives.
const COOLS: usize = 6;
/// So many more places to measure are proposed.
const PLACES: usize = 5;

/// What is done to the circuit.
#[derive(Clone, Default, Debug)]
pub(crate) struct Change {
    pub does: Vec<(usize, Does)>,
    pub ends: Vec<(usize, Vec<End>)>,
    pub more: Vec<Element>,
    /// Fuses among `more`, by their places there, with their amperes.
    pub fuses: Vec<(usize, f64)>,
}

pub(crate) struct Job {
    pub part: u32,
    pub how: How,
    pub what: String,
    pub change: Change,
    /// It is at least this bad, whatever the voltages say.
    pub least: Level,
    /// What to say if no voltage changes.
    pub quiet: String,
}

/// Something that ends a short, or tries to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Event {
    Blows(u32),
    /// One that isn't on the board, by its place in [`Change::fuses`].
    BlowsNew(usize),
    /// A regulator gives no more than this.
    Limits(u32, f64),
    /// So does what feeds the board, by its place in [`Bench::inputs`].
    GivesUp(usize, f64),
    /// A regulator that its enable pin turns off.
    Off(u32),
}

/// The board at rest again.
pub(crate) struct Settled {
    pub state: State,
    pub events: Vec<Event>,
    /// What it was before a fuse blew.
    pub before: Vec<State>,
    /// Elements that are off or blown.
    pub gone: BTreeSet<usize>,
}

/// Something that another part gets.
pub(crate) struct Harm {
    pub part: u32,
    pub text: String,
    pub is_fire: bool,
    /// The voltage that does it, if it is one. Below zero if it is the wrong way round.
    pub volts: Option<f64>,
    /// Nobody told what it bears.
    pub is_doubt: bool,
    /// Whether it only carries more than it is made for, which takes a while to do harm.
    pub is_flow: bool,
}

/// How warm the good board gets.
pub(crate) struct Heat<'a> {
    body: &'a Body<'a>,
    warmth: Warmth,
    /// By part, in °C.
    pub(crate) celsius: Vec<f64>,
}

/// The board at rest with a fault.
pub(crate) struct Warm<'g, 'b> {
    pub now: Settled,
    pub normal: Settled,
    pub heat_of: &'g Heat<'b>,
    /// Regulators that switch themselves off, with the heat that makes them do so.
    pub cooled: BTreeMap<u32, f64>,
}

/// What stays the same for all trials.
pub(crate) struct Ground<'a> {
    /// With most work and with what the copper loses, if that was looked at.
    pub full: &'a State,
    pub cases: Option<&'a Cases>,
    /// The state of a good board with normal and with most work, without what the copper loses.
    pub normal: State,
    pub most: State,
    /// The good board in few cells, which is quick, and in many, for what gets hot.
    pub heats: [Heat<'a>; 2],
    /// Where one can measure.
    pub probes: Vec<NetId>,
    /// What parts have to bear on a good board, as a part of what they are made for.
    pub strains: BTreeMap<(u32, What), f64>,
    /// By input: the most that it gives, if more than that is not to be had.
    pub gives: Vec<Option<f64>>,
    pub programs: Vec<u32>,
    /// A meter at each net that bears it, and the nets that nothing else holds.
    pub meters: Vec<Element>,
    pub loose: BTreeSet<NetId>,
}

impl Ground<'_> {
    /// What a net has on a good board.
    fn range(&self, net: NetId) -> (f64, f64) {
        /// Leaks may move a net that nothing holds by so much, in volts.
        const LEAKS: f64 = 0.3;
        if self.loose.contains(&net) {
            let volts = self.normal.volts[net.0 as usize];
            return (volts - LEAKS, volts + LEAKS);
        }
        let volts = self.normal.volts[net.0 as usize];
        let (low, high) = self.cases.map_or((volts, volts), |c| c.range(net));
        if (low..=high).contains(&volts) {
            return (low, high);
        }
        // Held by so little that a meter alone moves it.
        let half = ((high - low) / 2.0).max(0.03 * volts.abs());
        (volts - half, volts + half)
    }
}

impl Bench<'_> {
    /// The most that an input gives.
    pub(crate) fn gives(&self, place: usize, most: &State, told: Option<f64>) -> Option<f64> {
        let view = self.view();
        let input = &self.inputs[place];
        if told.is_some() {
            return told;
        }
        let about = input.part.map(|p| view.about(p)).unwrap_or_default();
        let own = most.amps[input.element][0].abs();
        let usual = if input.cells > 0 {
            LITHIUM
        } else if input.part.is_some_and(|p| view.part_kind(p) == Kind::Battery) {
            let is_coin = has(&about, &["CR20", "CR16", "CR12", "CR24", "BR20", "1X20", "1X16", "1X12", "COIN"]);
            if is_coin { COIN } else { CELL }
        } else if has(&about, &["USB", "TYPE-C", "TYPEC"]) {
            USB
        } else {
            GIVES
        };
        Some(usual.max(2.0 * own))
    }

    /// Where each pad of a part comes to lie if the part is turned by half a turn, by its pads. None if it
    /// doesn't fit then.
    fn turned_pads(&self, part: u32) -> Option<Vec<u32>> {
        /// Pads that are so near to each other are at the same place, in nanometres.
        const NEAR: f64 = 50_000.0;
        let view = self.view();
        let pads = &view.footprint(part).pads;
        let own: Vec<u32> = view.pads(part).map(|r| r.pad).filter(|&p| (p as usize) < pads.len()).collect();
        let at = |p: u32| (f64::from(pads[p as usize].position.x), f64::from(pads[p as usize].position.y));
        let all = own.iter().map(|&p| at(p));
        let (low, high) = all.fold(((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)), |(l, h), p| {
            ((l.0.min(p.0), l.1.min(p.1)), (h.0.max(p.0), h.1.max(p.1)))
        });
        let (x, y) = (low.0 + high.0, low.1 + high.1);
        let mut out = vec![0; pads.len()];
        for &p in &own {
            let (px, py) = at(p);
            let to = own.iter().find(|&&o| {
                let (ox, oy) = at(o);
                (x - px - ox).abs() < NEAR && (y - py - oy).abs() < NEAR
            })?;
            out[p as usize] = *to;
        }
        Some(out)
    }

    /// The pins at the ends of an element: `pin 1 to pin 3`, or their names.
    fn between(&self, e: &Element, a: usize, b: usize) -> String {
        let view = self.view();
        let name = |end: End| match end {
            End::Pad(r) => format!("pin {}", view.roles.pad(r).number),
            _ => "ground".to_owned(),
        };
        format!("from {} to {}", name(e.ends[a]), name(e.ends[b]))
    }

    /// All ways to break the parts, and the parts that are left as they are.
    fn jobs(&self, ask: &Ask, missed: &BTreeMap<u32, Missed>) -> (Vec<Job>, Vec<(u32, &'static str)>) {
        let view = self.view();
        let mains = self.mains();
        let (mut jobs, mut skipped) = (Vec::new(), Vec::new());
        for part in 0..self.parts.len() as u32 {
            if !ask.parts.is_empty() && !ask.parts.contains(&part) {
                continue;
            }
            let kind = view.part_kind(part);
            if matches!(kind, Kind::Graphic | Kind::Fiducial | Kind::MountingHole | Kind::TestPoint | Kind::NetTie | Kind::Shield)
                || view.is_absent(part)
            {
                continue;
            }
            if view.pads(part).any(|r| mains.contains(&view.net(r))) {
                skipped.push((part, "hangs on the mains"));
                continue;
            }
            if view.ready(part).is_some() {
                skipped.push((part, "a ready module, which its maker answers for"));
                continue;
            }
            let before = jobs.len();
            self.jobs_of(part, kind, missed, &mut jobs);
            if jobs.len() == before {
                skipped.push((part, match kind {
                    Kind::Connector | Kind::Battery => "brings no power, and what is plugged in isn't known",
                    _ if self.parts[part as usize].grade == crate::Grade::Out => "has no model",
                    _ => "takes no part in what is simulated",
                }));
            }
        }
        (jobs, skipped)
    }

    fn jobs_of(&self, part: u32, kind: Kind, missed: &BTreeMap<u32, Missed>, jobs: &mut Vec<Job>) {
        let view = self.view();
        let own: Vec<(usize, &Element)> = self.elements.iter().enumerate().filter(|(_, e)| e.part == part).collect();
        let sources = own.iter().filter(|(_, e)| matches!(e.does, Does::Source { .. }));
        let sources: Vec<(usize, &Element)> = sources.copied().collect();
        let set = |fault: Fault| -> Vec<(usize, Does)> {
            let volts = self.sets.iter().filter_map(|s| Some((s.element, s.broken.iter().find(|b| b.0 == fault)?.1)));
            volts.map(|(i, volts)| {
                let does = match self.elements[i].does {
                    Does::Linear { drop, ohms, .. } => Does::Linear { volts, drop, ohms },
                    Does::Switching { loss, is_up, .. } => Does::Switching { volts, loss, is_up },
                    does => does,
                };
                (i, does)
            }).collect()
        };
        let join = |a: End, b: End| Element { part, does: Does::Resistor { ohms: SHORT }, ends: vec![a, b] };
        let mut add = |how: How, what: String, change: Change, least: Level, quiet: String| {
            jobs.push(Job { part, how, what, change, least, quiet });
        };
        let gone = || own.iter().map(|(i, _)| (*i, NOTHING)).collect::<Vec<_>>();
        let words = |text: &str| text.to_owned();
        // Both sides of a part with two of them.
        let nets = view.by_net(part, |_| true);
        let sides = match &nets[..] {
            [a, b] => Some([End::Pad(a[0]), End::Pad(b[0])]),
            _ => None,
        };

        if !sources.is_empty() && matches!(kind, Kind::Connector | Kind::Battery | Kind::Chip) {
            // A plug for USB fits only one way.
            if has(&view.about(part), &["USB", "TYPE-C", "TYPEC", "RJ45", "PCIE", "M.2"]) {
                return;
            }
            let ends = sources.iter().map(|(i, e)| (*i, vec![e.ends[1], e.ends[0]])).collect();
            let what = if kind == Kind::Battery { "put in the wrong way round" } else { "fed with plus and minus swapped" };
            // Chips take something that way round too, or a diode in the way would only leak and hold nothing back.
            let rails: BTreeSet<NetId> = self.elements.iter().filter(|e| !matches!(e.does, Does::Source { .. })).flat_map(|e| &e.ends)
                .filter_map(|end| end.net(&view)).filter(|n| view.roles.kind(*n) == NetKind::Supply).collect();
            let back = |n: NetId| Element { part: NOBODY, does: Does::Resistor { ohms: BACKWARDS }, ends: vec![End::Net(n), End::Ground] };
            let more = rails.into_iter().map(back).collect();
            return add(How::Turned, words(what), Change { ends, more, ..Change::default() }, Level::Hidden, words("Nothing: something holds it back"));
        }
        match kind {
            Kind::Capacitor => {
                let Some([a, b]) = sides else { return };
                let farads = own.iter().find_map(|(_, e)| if let Does::Capacitor { farads } = e.does { Some(farads) } else { None });
                let is_supply = [a, b].iter().any(|end| end.net(&view).is_some_and(|n| view.roles.kind(n) == NetKind::Supply));
                let is_clock = [a, b].iter().filter_map(|end| end.net(&view)).any(|n| {
                    view.roles.kind(n) == NetKind::Signal && view.on(n).iter().any(|r| view.part_kind(r.part) == Kind::Crystal)
                });
                if is_clock {
                    let off = words("The clock runs a little too fast, or doesn't start, and no voltage at rest tells it");
                    add(How::Open, words("open"), Change { does: gone(), ..Change::default() }, Level::Wrong, off);
                    let stops = words("The clock stops, and no voltage at rest tells it");
                    return add(How::Shorted, words("shorted"), Change { more: vec![join(a, b)], ..Change::default() }, Level::Stops, stops);
                }
                let (least, quiet) = match missed.get(&part) {
                    Some(m) => (Level::Wrong, format!(
                        "The supply of {} gets less quiet than it should be: {} times what is allowed",
                        view.name(m.chip), three(m.times)
                    )),
                    None if is_supply => (Level::Hidden, words("Nothing: the other capacitors on this supply are enough")),
                    None => (Level::Hidden, words("Nothing at rest. What it does for signals isn't simulated")),
                };
                add(How::Open, words("open"), Change { does: gone(), ..Change::default() }, least, quiet);
                add(How::Shorted, words("shorted"), Change { more: vec![join(a, b)], ..Change::default() }, Level::Hidden, words("Nothing at rest: both sides have the same voltage"));
                let make = farads.map(|f| crate::capacitor::make(&view, part, f));
                use crate::capacitor::Make;
                if matches!(make, Some(Make::Aluminium | Make::Tantalum | Make::Polymer)) {
                    add(How::Turned, words("turned round"), Change::default(), Level::Hidden, words("Nothing: it has no voltage"));
                }
            }
            Kind::Resistor | Kind::Ferrite | Kind::Inductor | Kind::Fuse | Kind::Jumper | Kind::Switch | Kind::Relay | Kind::Transformer
            | Kind::Diode | Kind::Led | Kind::Transistor => {
                self.plain_jobs(part, kind, &own, sides, &set, &mut add);
            }
            Kind::Chip if has(&view.about(part), &RESISTORS) => self.plain_jobs(part, Kind::Resistor, &own, sides, &set, &mut add),
            Kind::Protection => {
                let is_low = |pads: &&Vec<PadRef>| view.kind(pads[0]) == NetKind::Ground;
                let Some(ground) = nets.iter().find(is_low) else { return };
                let hot = nets.iter().filter(|n| !is_low(n)).max_by_key(|n| view.kind(n[0]) == NetKind::Supply);
                let Some(hot) = hot else { return };
                add(How::Open, words("open"), Change::default(), Level::Hidden, words("Nothing, until the next surge or spark: then nothing holds it back"));
                let what = format!("shorted from {} to ground", shown(&view, view.net(hot[0])));
                add(How::Shorted, what, Change { more: vec![join(End::Pad(hot[0]), End::Pad(ground[0]))], ..Change::default() }, Level::Hidden, words("Nothing at rest"));
                if nets.len() == 2 && !view.names(part).split(' ').any(|w| w.ends_with("CA")) && view.kind(hot[0]) == NetKind::Supply {
                    // Then it is a plain diode across the supply.
                    let does = Does::Diode(Curve::Silicon);
                    let turned = Element { part, does, ends: vec![End::Pad(hot[0]), End::Pad(ground[0])] };
                    add(How::Turned, words("turned round"), Change { more: vec![turned], ..Change::default() }, Level::Hidden, words("Nothing at rest"));
                }
            }
            Kind::Crystal => {
                let is_chip = |r: &&PadRef| r.part != part && matches!(view.part_kind(r.part), Kind::Chip);
                let chip = nets.iter().filter(|n| view.kind(n[0]) == NetKind::Signal).find_map(|n| view.on(view.net(n[0])).iter().find(is_chip));
                let Some(chip) = chip else { return };
                let quiet = format!("The clock of {} stops, and no voltage at rest tells it", view.name(chip.part));
                add(How::Open, words("open"), Change { does: gone(), ..Change::default() }, Level::Stops, quiet.clone());
                add(How::Shorted, words("shorted"), Change { does: gone(), ..Change::default() }, Level::Stops, quiet);
            }
            Kind::Chip | Kind::Regulator => self.chip_jobs(part, &own, &mut add),
            _ => {}
        }
    }

    /// Those of parts with elements that conduct from one end to the other.
    fn plain_jobs(
        &self,
        part: u32,
        kind: Kind,
        own: &[(usize, &Element)],
        sides: Option<[End; 2]>,
        set: &dyn Fn(Fault) -> Vec<(usize, Does)>,
        add: &mut dyn FnMut(How, String, Change, Level, String),
    ) {
        /// So many shorts of one part are tried, such as of the resistors in an array.
        const MOST: usize = 8;
        let words = |text: &str| text.to_owned();
        let view = self.view();
        let signals = "Nothing at rest. What it does for signals isn't simulated";
        let (open, closed) = match kind {
            Kind::Fuse => (signals, "Nothing, until the next short: then this fuse doesn't stop it"),
            Kind::Diode => ("Nothing at rest. If it catches the kick of a coil or a motor, what switches that dies soon", "Nothing at rest, but it no longer holds back what comes the other way"),
            Kind::Transistor => ("Nothing at rest. What it switches stays off", "Nothing at rest. What it switches stays on for good"),
            Kind::Switch => ("Nothing at rest, but it does nothing any more", "Nothing at rest. It stays as if it were pressed"),
            Kind::Led => ("It stays dark", "It stays dark"),
            Kind::Relay => ("Nothing at rest, but it never switches", "Nothing at rest. It stays switched"),
            _ => (signals, signals),
        };
        let least = if kind == Kind::Led { Level::Wrong } else { Level::Hidden };
        // Without the resistor that pulls it up, a bus is dead, whatever its voltage says.
        let ends = sides.iter().flatten().filter_map(|end| end.net(&view));
        let is_bus = |n: &NetId| view.is_bus(*n) && view.on(*n).iter().any(|r| r.part != part && view.part_kind(r.part) == Kind::Chip);
        let is_fed = ends.clone().any(|n| view.roles.kind(n) == NetKind::Supply);
        let bus = ends.filter(|n| view.roles.kind(*n) == NetKind::Signal).find(is_bus).filter(|_| is_fed && kind == Kind::Resistor);
        let mut does: Vec<(usize, Does)> = own.iter().map(|(i, _)| (*i, NOTHING)).collect();
        does.extend(set(Fault::Open(part)));
        let what = if kind == Kind::Switch { "never closes" } else { "open" };
        if !own.is_empty() || matches!(kind, Kind::Switch | Kind::Relay) {
            let (least, open) = match bus {
                Some(net) => (Level::Stops, format!("Nothing pulls {} up any more, so nobody can talk on this bus", shown(&view, net))),
                None => (least, words(open)),
            };
            add(How::Open, words(what), Change { does, ..Change::default() }, least, open);
        }
        let join = |a: End, b: End| Element { part, does: Does::Resistor { ohms: SHORT }, ends: vec![a, b] };
        let mut done: Vec<[End; 2]> = Vec::new();
        for (_, e) in own {
            let mut pairs = Vec::new();
            match e.does {
                Does::Field { .. } => pairs.extend([(0, 2, "shorted from drain to source"), (1, 2, "shorted from gate to source")]),
                Does::Bipolar { .. } => pairs.extend([(0, 2, "shorted from collector to emitter"), (1, 2, "shorted from base to emitter")]),
                // What only feels a voltage is a piece of copper.
                Does::Resistor { ohms } if ohms <= PIN => {}
                _ if e.ends.len() >= 2 => pairs.push((0, 1, "shorted")),
                _ => {}
            }
            for (a, b, what) in pairs {
                let ends = [e.ends[a], e.ends[b]];
                let nets = ends.map(|end| end.net(&view));
                if done.len() >= MOST || done.contains(&ends) || nets[0].is_some() && nets[0] == nets[1] {
                    continue;
                }
                done.push(ends);
                let is_two = matches!(e.does, Does::Field { .. } | Does::Bipolar { .. });
                let what = if sides.is_some() && !is_two || own.len() == 1 { words(what) } else { format!("{what}, {}", self.between(e, a, b)) };
                let quiet = if b == 2 && a == 1 { "Nothing at rest. What it switches stays off" } else { closed };
                let change = Change { does: set(Fault::Shorted(part)), more: vec![join(ends[0], ends[1])], ..Change::default() };
                add(How::Shorted, what, change, least, words(quiet));
            }
        }
        if let (Kind::Switch, true, Some([a, b])) = (kind, own.is_empty(), sides) {
            add(How::Shorted, words("stuck closed"), Change { more: vec![join(a, b)], ..Change::default() }, Level::Hidden, words(closed));
        }
        if let Some(relay) = (kind == Kind::Relay).then(|| crate::relay::of(&view, part)).flatten() {
            for contact in relay.contacts.iter().take(1) {
                if let [Some(a), _, Some(b)] = contact {
                    let more = vec![join(End::Pad(*a), End::Pad(*b))];
                    add(How::Shorted, words("contacts stuck together"), Change { more, ..Change::default() }, Level::Hidden, words(closed));
                }
            }
        }
        if !matches!(kind, Kind::Diode | Kind::Led | Kind::Transistor) {
            return;
        }
        if own.len() == 1 && own[0].1.ends.len() == 2 && sides.is_some() {
            let ends = vec![(own[0].0, vec![own[0].1.ends[1], own[0].1.ends[0]])];
            add(How::Turned, words("turned round"), Change { ends, ..Change::default() }, least, words(if kind == Kind::Led { open } else { signals }));
        } else if let Some(to) = self.turned_pads(part).filter(|_| !own.is_empty()) {
            let ends = own.iter().map(|(i, e)| (*i, e.ends.iter().map(|end| turned(*end, &to)).collect())).collect();
            add(How::Turned, words("turned round"), Change { ends, ..Change::default() }, Level::Hidden, words(signals));
        }
    }

    fn chip_jobs(&self, part: u32, own: &[(usize, &Element)], add: &mut dyn FnMut(How, String, Change, Level, String)) {
        let view = self.view();
        let words = |text: &str| text.to_owned();
        if own.is_empty() {
            return;
        }
        let gone: Vec<(usize, Does)> = own.iter().map(|(i, _)| (*i, NOTHING)).collect();
        let is_maker = |e: &Element| matches!(e.does, Does::Linear { .. } | Does::Switching { .. });
        let is_load = |e: &Element| matches!(e.does, Does::Load { .. });
        let makes = own.iter().any(|(_, e)| is_maker(e));
        let does = "Nothing else at rest: only what it does itself is gone";
        add(How::Open, words(if makes { "dead: makes nothing" } else { "dead or not soldered" }), Change { does: gone.clone(), ..Change::default() }, Level::Stops, words(does));
        let join = |a: End, b: End| Element { part, does: Does::Resistor { ohms: SHORT }, ends: vec![a, b] };
        let mut done: Vec<[Option<NetId>; 2]> = Vec::new();
        for (i, e) in own {
            let (ends, what) = match e.does {
                Does::Load { .. } if makes && own.iter().any(|(_, o)| is_maker(o) && o.ends[0].net(&view) == e.ends[0].net(&view)) => continue,
                Does::Load { .. } => {
                    let net = e.ends[0].net(&view).map_or(String::new(), |n| format!(" of {}", shown(&view, n)));
                    ([e.ends[0], e.ends[1]], format!("shorted from its supply{net} to ground"))
                }
                // The switch of one that steps up goes to ground, and one that isolates has it before its transformer.
                Does::Switching { is_up: true, .. } => ([e.ends[0], e.ends[2]], words("its switch shorted to ground")),
                Does::Switching { .. } if e.ends.len() > 4 => ([e.ends[0], e.ends[4]], words("its switch shorted")),
                Does::Linear { .. } | Does::Switching { .. } | Does::Switch { .. } | Does::Diode(_) => {
                    ([e.ends[0], e.ends[1]], words("shorted from input to output"))
                }
                Does::Charger { .. } => ([e.ends[0], e.ends[1]], words("shorted from input to battery")),
                Does::Shunt { .. } => ([e.ends[0], e.ends[1]], words("shorted")),
                _ => continue,
            };
            let nets = ends.map(|end| end.net(&view));
            if done.contains(&nets) || nets[0] == nets[1] {
                continue;
            }
            done.push(nets);
            // What is broken doesn't regulate any more.
            let does = if is_load(e) { Vec::new() } else { vec![(*i, NOTHING)] };
            add(How::Shorted, what, Change { does, more: vec![join(ends[0], ends[1])], ..Change::default() }, Level::Stops, words("Nothing else at rest: only what it does itself is gone"));
        }
        // Turned round, its pins come to other nets, and its own diodes conduct: from its ground to all its pins, and
        // from these to its supply.
        let grounds: Vec<PadRef> = view.pads(part).filter(|&r| view.kind(r) == NetKind::Ground || is_called(&view.pin(r), &["GND", "VSS"])).collect();
        let feeds = own.iter().filter(|(_, e)| is_load(e) || is_maker(e)).filter_map(|(_, e)| if let End::Pad(r) = e.ends[0] { Some(r) } else { None });
        let feeds: Vec<PadRef> = feeds.collect();
        let (Some(to), Some(&ground), Some(&feed)) = (self.turned_pads(part), grounds.first(), feeds.first()) else { return };
        let at = |r: PadRef| PadRef { part, pad: to[r.pad as usize] };
        let (low, high) = (at(ground), at(feed));
        if view.net(low) == view.net(ground) && view.net(high) == view.net(feed) {
            return;
        }
        let mut more = Vec::new();
        let mut seen: BTreeSet<NetId> = BTreeSet::new();
        let diode = |a: PadRef, b: PadRef| Element { part, does: Does::Diode(Curve::Silicon), ends: vec![End::Pad(a), End::Pad(b)] };
        for r in view.pads(part).map(at) {
            let net = view.net(r);
            if net == NetId::NONE || !seen.insert(net) {
                continue;
            }
            if net != view.net(low) {
                more.push(diode(low, r));
            }
            if net != view.net(high) && net != view.net(low) {
                more.push(diode(r, high));
            }
        }
        add(How::Turned, words("turned round"), Change { does: gone, more, ..Change::default() }, Level::Stops, words("Nothing else at rest: only what it does itself is gone"));
    }

    /// The current of a fuse of the board, by its element. If nobody told, one that is usual, and that bears a good day.
    fn fuse_blows(&self, i: usize, g: &Ground) -> f64 {
        let told = ecad_intent::fuse_amps(self.view().footprint(self.elements[i].part));
        // What the board takes on a good day is a guess of its own, and no reason to let a fuse go.
        told.unwrap_or(USUAL_FUSE).max(g.most.amps[i][0].abs())
    }

    /// A sentence about the fuses of which nobody told the current, if there are any.
    pub(crate) fn fuses_untold(&self) -> Option<String> {
        let view = self.view();
        let is_one = |p: &u32| view.part_kind(*p) == Kind::Fuse && !view.is_absent(*p) && ecad_intent::fuse_amps(view.footprint(*p)).is_none();
        let all: Vec<String> = (0..self.parts.len() as u32).filter(is_one).map(|p| view.name(p)).collect();
        (!all.is_empty()).then(|| format!("Nobody told the current of {}: taken as {}. Write it into the value.", all.join(", "), crate::amps(USUAL_FUSE)))
    }

    /// Lets the board come to rest with a change: regulators and supplies go to their limits, and fuses blow.
    /// `caps`: what regulators give that are too hot, by their places.
    pub(crate) fn settle(&self, job: &Job, work: Work, caps: &BTreeMap<usize, f64>, g: &Ground) -> Result<Settled, String> {
        let view = self.view();
        let right = if work == Work::Most { &g.most } else { &g.normal };
        let mut list = self.elements.clone();
        job.change.does.iter().for_each(|(i, does)| list[*i].does = *does);
        for (i, ends) in &job.change.ends {
            list[*i].ends.clone_from(ends);
        }
        list.extend(job.change.more.iter().cloned());
        list.extend(g.meters.iter().cloned());
        let own = 0..self.elements.len();
        let is_maker = |e: &Element| matches!(e.does, Does::Linear { .. } | Does::Switching { .. });
        let limits: Vec<(usize, f64)> = own.clone().filter(|&i| is_maker(&list[i])).map(|i| (i, caps.get(&i).copied().unwrap_or_else(|| self.limit(i, g.full)))).collect();
        let fuses: Vec<(usize, f64)> = own
            .filter(|&i| view.part_kind_of(self.elements[i].part) == Some(Kind::Fuse) && self.elements[i].part != job.part)
            .map(|i| (i, self.fuse_blows(i, g)))
            .collect();
        let new = self.elements.len()..self.elements.len() + job.change.more.len();
        let fuses: Vec<(usize, f64)> = fuses.into_iter().chain(job.change.fuses.iter().map(|(k, most)| (new.start + k, *most))).collect();
        let mut soft: BTreeMap<usize, Does> = BTreeMap::new();
        let mut gone: BTreeSet<usize> = BTreeSet::new();
        let mut tuned: BTreeMap<usize, usize> = BTreeMap::new();
        let (mut events, mut before): (Vec<Event>, Vec<State>) = (Vec::new(), Vec::new());
        let mut clamps: Vec<End> = Vec::new();
        let mut last: Option<State> = None;
        for _ in 0..ROUNDS {
            let does = |i: usize| soft.get(&i).copied();
            // Most of the board stays as it is, so it is found from there many times faster.
            let run = |near| self.run_with(work, false, &Other { list: Some(&list), near, keeps: false, ..Other::of(&does) }, &HashMap::new());
            let state = run(Some(last.as_ref().unwrap_or(right))).or_else(|_| run(None))?;
            let at = |end: End| end.net(&view).map_or(0.0, |n| state.volts[n.0 as usize]);
            last = Some(state.clone());
            // Those furthest from the plug first: a supply that is short takes all before it down.
            let over: Vec<&(usize, f64)> = limits.iter().filter(|(i, most)| {
                !soft.contains_key(i) && !gone.contains(i) && state.amps[*i][1].abs() > *most
            }).collect();
            if !over.is_empty() {
                for &&(i, most) in &over {
                    let taken = self.volts_of(right, self.elements[i].ends[0]).abs();
                    let does = match list[i].does {
                        Does::Linear { volts, drop, ohms } => Does::Linear { volts, drop, ohms: ohms.max((taken - drop).max(0.1) / most) },
                        Does::Switching { volts, mut loss, is_up } => {
                            loss.holds = loss.holds.max(volts.abs() / most);
                            Does::Switching { volts, loss, is_up }
                        }
                        does => does,
                    };
                    soft.insert(i, does);
                    events.push(Event::Limits(self.elements[i].part, most));
                }
                continue;
            }
            let is_over = |(k, input): &(usize, &crate::Input)| {
                let taken = state.amps[input.element][0].abs();
                g.gives[*k].filter(|most| taken > *most && !soft.contains_key(&input.element)).map(|most| (*k, input.element, most))
            };
            let over: Vec<_> = self.inputs.iter().enumerate().filter_map(|i| is_over(&i)).collect();
            if !over.is_empty() {
                for (k, i, most) in over {
                    if let Does::Source { volts, ohms } = list[i].does {
                        soft.insert(i, Does::Source { volts, ohms: ohms.max(volts.abs() / most) });
                    }
                    events.push(Event::GivesUp(k, most));
                }
                continue;
            }
            let load = |i: usize| state.amps[i][0].abs();
            let worst = fuses.iter().filter(|f| !gone.contains(&f.0)).max_by(|a, b| (load(a.0) / a.1).total_cmp(&(load(b.0) / b.1)));
            if let Some(&(i, _)) = worst.filter(|f| load(f.0) >= BLOWS * f.1) {
                let own = self.elements.get(i).map(|e| e.part);
                // Several elements may be one fuse.
                for (k, _) in fuses.iter().filter(|f| f.0 == i || own.is_some() && self.elements.get(f.0).map(|e| e.part) == own) {
                    list[*k].does = NOTHING;
                    gone.insert(*k);
                }
                soft.clear();
                tuned.clear();
                events.retain(|e| !matches!(e, Event::Limits(..) | Event::GivesUp(..)));
                events.push(own.map_or(Event::BlowsNew(i - new.start), Event::Blows));
                before.push(state);
                continue;
            }
            // At its limit a regulator gives always the same, whatever is behind it.
            let mut is_off = false;
            for &(i, most) in &limits {
                let Some(does) = soft.get_mut(&i).filter(|_| tuned.get(&i).is_none_or(|n| *n < TUNES)) else { continue };
                let ratio = (state.amps[i][1].abs() / most).max(0.05);
                let least = match self.elements[i].does {
                    Does::Linear { ohms, .. } => ohms,
                    Does::Switching { loss, .. } => loss.holds,
                    _ => continue,
                };
                let (Does::Linear { ohms, .. } | Does::Switching { loss: Loss { holds: ohms, .. }, .. }) = does else { continue };
                let next = (*ohms * ratio).max(least);
                if (next / ohms.max(1e-9) - 1.0).abs() > 0.07 {
                    *ohms = next;
                    *tuned.entry(i).or_default() += 1;
                    is_off = true;
                }
            }
            if is_off {
                continue;
            }
            // What holds a supply that comes too high, or the wrong way round.
            let guards = self.guards();
            let held = guards.iter().find(|guard| {
                let End::Pad(r) = guard.from else { return false };
                let volts = at(guard.from) - at(guard.to);
                let is_both = view.names(r.part).split(' ').any(|w| w.ends_with("CA"));
                r.part != job.part
                    && !clamps.contains(&guard.from)
                    && (volts > guard.volts + 0.1 || volts < -1.0 && !is_both)
                    && self.volts_of(right, guard.from).abs() < guard.volts
            });
            if let Some(guard) = held {
                let End::Pad(r) = guard.from else { continue };
                clamps.push(guard.from);
                list.push(Element { part: r.part, does: Does::Diode(Curve::Zener(guard.volts)), ends: vec![guard.to, guard.from] });
                continue;
            }
            let off = limits.iter().find(|(i, _)| {
                let e = &self.elements[*i];
                let &[net] = &self.enables(e)[..] else { return false };
                e.part != job.part
                    && !gone.contains(i)
                    && at(e.ends[0]).abs() > 1.0
                    && right.volts[net.0 as usize] > 1.2
                    && state.volts[net.0 as usize].abs() < 0.4
            });
            if let Some(&(i, _)) = off {
                list[i].does = NOTHING;
                soft.remove(&i);
                gone.insert(i);
                events.push(Event::Off(self.elements[i].part));
                continue;
            }
            return Ok(Settled { state, events, before, gone });
        }
        Err("it doesn't come to rest".into())
    }

    /// The most that a regulator gives, by its place among the elements.
    fn limit(&self, i: usize, most: &State) -> f64 {
        /// If nothing tells: with a coil, and without.
        const USUAL: [f64; 2] = [3.0, 1.0];
        let view = self.view();
        let e = &self.elements[i];
        let works = view.works(e.part);
        let usual = USUAL[usize::from(matches!(e.does, Does::Linear { .. }))];
        let rated = view.rating(e.part).map(|a| 1.3 * a);
        let (taken, made) = (self.volts_of(most, e.ends[0]).abs(), self.volts_of(most, e.ends[3]).abs());
        let through = works.through.map(|a| match e.does {
            // More goes through its switch than comes out.
            Does::Switching { is_up: true, .. } if made > 0.1 => a * (taken / made).min(1.0),
            _ => a,
        });
        through.or(works.most).or(rated).unwrap_or(1.3 * usual).max(1.2 * most.amps[i][1].abs())
    }

    /// What other parts get that they aren't made for.
    pub(crate) fn harms(&self, job: &Job, now: &Settled, g: &Ground, heat_of: &Heat, cooled: &BTreeMap<u32, f64>) -> Vec<Harm> {
        let view = self.view();
        let mut out: Vec<Harm> = Vec::new();
        let state = &now.state;
        let right = &g.most;
        let (mut volts_at, mut doubts, mut flows): (BTreeMap<u32, f64>, BTreeSet<u32>, BTreeSet<u32>) = Default::default();
        let mut add = |part: u32, text: String, is_fire: bool| match out.iter_mut().find(|h| h.part == part) {
            Some(h) if is_fire && !h.is_fire => *h = Harm { part, text, is_fire, volts: None, is_doubt: false, is_flow: false },
            Some(_) => {}
            None => out.push(Harm { part, text, is_fire, volts: None, is_doubt: false, is_flow: false }),
        };
        // The heat first, as it tells the most.
        for (part, &celsius) in state.celsius.iter().enumerate() {
            let part = part as u32;
            let heat = state.watts[part as usize];
            let own = heat_of.celsius.get(part as usize).copied().unwrap_or(celsius);
            if heat < 0.02 || celsius < own + 10.0 {
                continue;
            }
            let bears = match view.part_kind(part) {
                Kind::Resistor => 155.0,
                Kind::Chip | Kind::Regulator | Kind::Transistor | Kind::Diode | Kind::Led => GUARDS,
                _ => 130.0,
            };
            if celsius <= bears {
                continue;
            }
            let name = if part == job.part { "The broken part itself".to_owned() } else { view.name(part) };
            if !cooled.contains_key(&part) {
                let from = if heat < 0.1 { " beside what burns".to_owned() } else { format!(", from {}", watts(heat)) };
                add(part, format!("{name} gets {} hot{from}", degrees(celsius)), celsius > BURNS);
            }
        }
        let is_new = |s: &Strain| {
            let was = g.strains.get(&(s.part, s.what)).copied().unwrap_or(0.0);
            s.part != job.part && s.share() > 1.0 && (was <= 1.0 || s.share() > 1.2 * was)
        };
        // Before a fuse blows, voltages do harm at once, heat doesn't.
        let mut strains = self.strains(&[state]);
        let is_volts = |s: &Strain| !matches!(s.what, What::Watts | What::Amps | What::Contact);
        strains.extend(self.strains(&now.before.iter().collect::<Vec<_>>()).into_iter().filter(is_volts));
        // A capacitor the wrong way round is only in danger if more than a leak holds it there.
        let across = |s: &State, part: u32| {
            let own = self.elements.iter().find(|e| e.part == part && matches!(e.does, Does::Capacitor { .. }));
            own.map_or(0.0, |e| self.volts_of(s, e.ends[0]) - self.volts_of(s, e.ends[1]))
        };
        let turned: Vec<u32> = strains.iter().filter(|s| s.what == What::Turned && is_new(s)).map(|s| s.part).collect();
        let leaks = self.elements.iter().filter(|e| turned.contains(&e.part) && matches!(e.does, Does::Capacitor { .. }));
        let mut change = job.change.clone();
        change.more.extend(leaks.map(|e| Element { does: Does::Resistor { ohms: FIRM }, ..e.clone() }));
        let firm = if turned.is_empty() { None } else { self.settle(&Job { change, what: String::new(), quiet: String::new(), ..*job }, Work::Most, &BTreeMap::new(), g).ok() };
        let is_loose = |s: &Strain| {
            s.what == What::Turned && firm.as_ref().is_some_and(|f| across(&f.state, s.part).abs() < 0.5 * across(state, s.part).abs())
        };
        for s in strains.iter().filter(|s| is_new(s) && !is_loose(s)) {
            let name = view.name(s.part);
            let (is, limit) = (s.amount(s.is), s.amount(s.limit));
            let (text, is_fire) = match s.what {
                What::Turned => (format!("{name} has {is} the wrong way round and can burst"), true),
                What::Volts if view.part_kind(s.part) == Kind::Capacitor => (format!("{name} has {is} across it, and is made for {limit}"), s.share() > 1.5),
                What::Gate => (format!("{name} gets {is} at its gate, and bears {limit}"), false),
                What::Pin(r) => (format!("{name} gets {is} at pin {}, and bears about {limit}", view.roles.pad(r).number), false),
                What::Contact => (format!("a contact of {name} carries {is}, and is made for {limit}"), false),
                What::Amps => (format!("{name} carries {is}, and is made for {limit}"), false),
                What::Watts => (format!("{name} turns {is} into heat, and is made for {limit}"), false),
                _ => (format!("{name} gets {is}, and is made for {limit}"), false),
            };
            add(s.part, text, is_fire);
            match s.what {
                What::Turned => _ = volts_at.entry(s.part).or_insert(-s.is),
                What::Supply => _ = volts_at.entry(s.part).or_insert(s.is),
                What::Contact | What::Amps if s.share() < 3.0 => _ = flows.insert(s.part),
                _ => {}
            }
        }
        for state in now.before.iter().chain([state]) {
            for (i, e) in self.elements.iter().enumerate() {
                if e.part == NOBODY || e.part == job.part {
                    continue;
                }
                let name = || view.name(e.part);
                match e.does {
                    Does::Load { .. } | Does::Linear { .. } | Does::Switching { .. } | Does::Charger { .. } => {
                        let low = if matches!(e.does, Does::Load { .. }) { 1 } else { 2 };
                        let across = |s: &State| self.volts_of(s, e.ends[0]) - self.volts_of(s, e.ends[low]);
                        let (volts, was) = (across(state), across(right));
                        if was > 0.3 && volts < -0.5 {
                            add(e.part, format!("{} gets {} V the wrong way round", name(), three(-volts)), false);
                            volts_at.entry(e.part).or_insert(volts);
                        }
                        let limit = view.supply_volts(e.part);
                        let is_more = was > 0.3 && volts > 1.15 * was + 0.2;
                        match limit {
                            Some(limit) if is_more && volts > 1.02 * limit => {
                                add(e.part, format!("{} gets {} V, and is made for {} V", name(), three(volts), three(limit)), false);
                                volts_at.entry(e.part).or_insert(volts);
                            }
                            None if is_more => {
                                add(e.part, format!("{} gets {} V instead of {} V, and nobody told what it bears", name(), three(volts), three(was)), false);
                                volts_at.entry(e.part).or_insert(volts);
                                doubts.insert(e.part);
                            }
                            _ => {}
                        }
                    }
                    Does::Diode(Curve::Light(_)) => {
                        let (now, was) = (state.amps[i][0], right.amps[i][0].max(0.0));
                        let is_strong = has(&view.about(e.part), &["1W", "3W", "5W", "10W", "HIGH POWER", "HIGH-POWER", "XLAMP", "LUXEON"]);
                        if now > LIGHT && now > 1.5 * was && !is_strong {
                            add(e.part, format!("{} gets {}, and small lights are made for 20 to 30 mA", name(), amps(now)), false);
                        }
                    }
                    _ => {}
                }
            }
        }
        for h in &mut out {
            h.volts = volts_at.get(&h.part).copied();
            h.is_doubt = doubts.contains(&h.part) && h.text.contains("nobody told");
            h.is_flow = flows.contains(&h.part) && h.text.contains(" carries ");
        }
        out
    }

    /// The board at rest with a fault, with all chips at their most and as usual, and as warm as it gets.
    pub(crate) fn warmed<'g, 'b>(&self, job: &Job, g: &'g Ground<'b>) -> Result<Warm<'g, 'b>, String> {
        let mut caps: BTreeMap<usize, f64> = BTreeMap::new();
        let mut cooled: BTreeMap<u32, f64> = BTreeMap::new();
        let mut now = self.settle(job, Work::Most, &caps, g)?;
        let mut heat_of = &g.heats[0];
        let mut warmth: Option<Warmth> = None;
        let mut round = 0;
        // How warm it gets, if anything gets warmer at all.
        while now.state.watts.iter().zip(&g.most.watts).any(|(a, b)| a - b > WARMS) {
            warmth = Some(self.warm_about(heat_of.body, &mut now.state, Some(warmth.as_ref().unwrap_or(&heat_of.warmth))));
            let hot: Vec<(usize, f64)> = self.elements.iter().enumerate().filter_map(|(i, e)| {
                let celsius = *now.state.celsius.get(e.part as usize)?;
                let own = heat_of.celsius.get(e.part as usize).copied().unwrap_or(self.around);
                let is_maker = matches!(e.does, Does::Linear { .. } | Does::Switching { .. });
                if !is_maker || e.part == job.part || now.gone.contains(&i) {
                    return None;
                }
                let heat = now.state.watts[e.part as usize];
                let gives = now.state.amps[i][1].abs() * ((GUARDS - self.around) / (celsius - self.around).max(1.0)).clamp(0.05, 3.0);
                let gives = gives.max(1e-3);
                let is_hot = celsius > (GUARDS + 5.0).max(own + 10.0) && heat > 1.2 * g.most.watts[e.part as usize] + 0.02;
                // Too much was taken off before.
                let is_cold = caps.get(&i).is_some_and(|cap| celsius < GUARDS - 5.0 && gives > *cap) && now.events.iter().any(|e| matches!(e, Event::Limits(p, _) if *p == self.elements[i].part));
                if is_hot {
                    cooled.entry(e.part).or_insert(heat);
                }
                (is_hot || is_cold).then(|| (i, gives.min(self.limit(i, g.full))))
            }).collect();
            round += 1;
            if !hot.is_empty() && round < COOLS {
                caps.extend(hot);
                now = self.settle(job, Work::Most, &caps, g)?;
                continue;
            }
            // Many cells only where it matters: a regulator that looks after itself is as hot as it is.
            let is_hot = |(p, c): (usize, &f64)| {
                let own = heat_of.celsius.get(p).copied().unwrap_or(self.around);
                *c > HOT.max(own + 10.0) && now.state.watts[p] > 0.02 && !cooled.contains_key(&(p as u32))
            };
            if std::ptr::eq(heat_of, &g.heats[1]) || !now.state.celsius.iter().enumerate().any(is_hot) {
                break;
            }
            (heat_of, warmth, round) = (&g.heats[1], None, 0);
        }
        cooled.retain(|p, _| caps.iter().any(|(i, cap)| self.elements[*i].part == *p && *cap < 0.99 * self.limit(*i, g.full)));
        let normal = self.settle(job, Work::Normal, &caps, g)?;
        Ok(Warm { now, normal, heat_of, cooled })
    }

    fn try_one(&self, job: &Job, g: &Ground) -> Trial {
        let view = self.view();
        let mut trial = Trial {
            part: job.part, how: job.how, what: job.what.clone(), level: Level::Unknown, happens: String::new(), harmed: Vec::new(),
            hottest: None, found: Found::Nowhere, tells: Vec::new(), takes: None, noticed: None, nets: Vec::new(), reads: Vec::new(),
        };
        let Warm { now, normal, heat_of, cooled } = match self.warmed(job, g) {
            Ok(both) => both,
            Err(why) => {
                trial.happens = format!("The simulation found no answer: {why}.");
                return trial;
            }
        };
        let mut says: Vec<String> = Vec::new();
        for event in &now.events {
            says.push(match *event {
                Event::Limits(part, _) if cooled.contains_key(&part) => continue,
                Event::BlowsNew(_) => continue,
                Event::Blows(part) => format!("{} blows", view.name(part)),
                Event::Limits(part, most) => format!("{} goes to its limit of about {}", view.name(part), amps(most)),
                Event::GivesUp(k, most) => {
                    let input = &self.inputs[k];
                    let at = input.part.map_or_else(|| format!("on {}", shown(&view, input.net)), |p| format!("at {}", view.name(p)));
                    let what = if input.cells > 0 || input.part.is_some_and(|p| view.part_kind(p) == Kind::Battery) { "battery" } else { "power supply" };
                    format!("The {what} {at} gives all it can, taken as {}", amps(most))
                }
                Event::Off(part) => format!("{} stays off, as its enable pin has no voltage", view.name(part)),
            });
        }
        for (part, heat) in &cooled {
            says.push(format!("{} gets too hot from {} and switches itself off, again and again", view.name(*part), watts(*heat)));
        }
        let mut level = job.least;
        let mut worse = |to: Level| level = level.min(to);
        // A battery without a fuse in the way.
        for input in self.inputs.iter().filter(|i| i.cells > 0) {
            let taken = |s: &State| s.amps[input.element][0].abs();
            if taken(&now.state) > FIRE && taken(&now.state) > 3.0 * taken(&g.most) {
                let name = input.part.map_or_else(|| shown(&view, input.net), |p| view.name(p));
                says.push(format!("{name} gives {} and nothing stops it: a lithium cell can burn", amps(taken(&now.state))));
                worse(Level::Burns);
            }
        }
        if job.how == How::Turned && view.part_kind(job.part) == Kind::Capacitor {
            let own = self.elements.iter().find(|e| e.part == job.part);
            let volts = own.map_or(0.0, |e| (self.volts_of(&now.state, e.ends[0]) - self.volts_of(&now.state, e.ends[1])).abs());
            if volts > 0.5 {
                says.push(format!("The capacitor has {} V the wrong way round, gets hot and can burst", three(volts)));
                worse(Level::Burns);
            }
        }
        let harms = self.harms(job, &now, g, heat_of, &cooled);
        /// So many of a kind are named, the rest is counted.
        const FEW: usize = 3;
        let counted = |all: Vec<String>, one: &str, more: &str| {
            let count = all.len();
            let mut out: Vec<String> = all.into_iter().take(FEW).collect();
            if count > FEW {
                out.push(if count == FEW + 1 { format!("1 more {one}") } else { format!("{} more {more}", count - FEW) });
            }
            out
        };
        let mut told: Vec<&Harm> = harms.iter().collect();
        told.sort_by_key(|h| (!h.is_fire, h.part == job.part));
        for h in &told {
            worse(if h.is_fire { Level::Burns } else if h.part == job.part { Level::Stops } else { Level::Dies });
        }
        says.extend(counted(told.iter().map(|h| h.text.clone()).collect(), "part takes harm", "parts take harm"));
        trial.harmed = harms.iter().map(|h| h.part).filter(|p| *p != job.part).collect();

        // Supplies, then signals that a chip or a plug sees, then lights.
        let is_feed = |net: NetId| self.inputs.iter().any(|i| i.net == net && i.part == Some(job.part));
        let mut moved = Vec::new();
        for s in self.supplies(&g.most).iter().filter(|s| s.volts.abs() > 0.3) {
            let volts = now.state.volts[s.net.0 as usize];
            if (volts - s.volts).abs() > OFF * s.volts.abs() {
                worse(if volts / s.volts < 1.0 && s.amps > 1e-6 { Level::Stops } else { Level::Wrong });
                trial.nets.push((s.net, s.volts, volts));
                if !is_feed(s.net) || moved.is_empty() {
                    moved.push(change(&shown(&view, s.net), s.volts, volts));
                }
            }
        }
        let count = moved.len();
        says.extend(counted(moved, "supply changes", "supplies change"));
        let is_seen = |net: NetId| {
            view.on(net).iter().any(|r| r.part != job.part && !view.is_absent(r.part) && matches!(view.part_kind(r.part), Kind::Chip | Kind::Regulator | Kind::Connector | Kind::Transistor))
        };
        let supplies: Vec<u32> = self.supplies(&g.most).iter().map(|s| self.rails.of(s.net)).collect();
        let mut signals: Vec<(NetId, f64, f64)> = (1..self.board.nets.len() as u32).map(NetId)
            .filter(|n| view.roles.kind(*n) != NetKind::Ground && !supplies.contains(&self.rails.of(*n)) && is_seen(*n))
            .map(|n| (n, g.most.volts[n.0 as usize], now.state.volts[n.0 as usize]))
            .filter(|(_, was, volts)| (volts - was).abs() > (OFF * was.abs()).max(0.1))
            .collect();
        signals.sort_by(|a, b| (b.2 - b.1).abs().total_cmp(&(a.2 - a.1).abs()));
        if !signals.is_empty() {
            worse(Level::Wrong);
        }
        // With a supply gone they all change, which says nothing more.
        if count == 0 {
            says.extend(counted(signals.iter().map(|s| change(&shown(&view, s.0), s.1, s.2)).collect(), "net changes", "nets change"));
        }
        trial.nets.extend(signals.into_iter().take(FEW));
        let dark = self.elements.iter().enumerate().filter(|(i, e)| {
            matches!(e.does, Does::Diode(Curve::Light(_))) && g.most.amps[*i][0] > 1e-4 && now.state.amps[*i][0] < 0.1 * g.most.amps[*i][0]
        });
        let dark: BTreeSet<u32> = dark.map(|(_, e)| e.part).collect();
        if !dark.is_empty() {
            worse(Level::Wrong);
            if count == 0 {
                let names: Vec<String> = dark.iter().take(FEW).map(|p| view.name(*p)).collect();
                says.push(format!("{} {} dark", names.join(", "), if dark.len() == 1 { "stays" } else { "stay" }));
            }
        }
        // Heat of its own, or of one that isn't too hot yet.
        let warmest = now.state.celsius.iter().zip(&now.state.watts).enumerate().filter(|(p, (c, w))| {
            **w > WARMS && **c > heat_of.celsius.get(*p).copied().unwrap_or(self.around) + 5.0
        });
        trial.hottest = warmest.map(|(p, (c, w))| {
            let is_maker = self.elements.iter().enumerate().any(|(i, e)| {
                e.part as usize == p && !now.gone.contains(&i) && p as u32 != job.part && matches!(e.does, Does::Linear { .. } | Does::Switching { .. })
            });
            (p as u32, if is_maker && cooled.contains_key(&(p as u32)) { c.min(GUARDS) } else { *c }, if cooled.contains_key(&(p as u32)) { 0.0 } else { *w })
        }).max_by(|a, b| a.1.total_cmp(&b.1));
        if says.is_empty() || matches!(job.least, Level::Wrong | Level::Stops) && level == job.least && !job.quiet.starts_with("Nothing else") && !says.contains(&format!("{} stays dark", view.name(job.part))) {
            says.push(job.quiet.clone());
        }
        trial.level = level;
        trial.happens = sentences(&says);

        // What finds it. Measured with chips in normal use.
        let volts = |n: NetId| normal.state.volts[n.0 as usize];
        let misses = |n: NetId| {
            let (low, high) = g.range(n);
            let (middle, half) = ((low + high) / 2.0, ((high - low) / 2.0).max(1e-3));
            // A meter that should show nothing shows a leak now and then.
            let is_leak = middle.abs() < 0.1 && volts(n).abs() < 0.15;
            if is_leak { 0.0 } else { (volts(n) - middle).abs() / half }
        };
        let taken = |s: &State| -> f64 { self.inputs.iter().filter(|i| !i.is_mains).map(|i| -s.amps[i.element][0]).sum() };
        let (reads, usual) = (taken(&normal.state), taken(&g.normal));
        let is_blown = normal.events.iter().any(|e| matches!(e, Event::GivesUp(..)));
        let is_odd = reads.abs() > MORE * usual.abs() + LEAST || usual.abs() > 2.0 * LEAST && reads.abs() < LESS * usual.abs() || is_blown;
        trial.takes = is_odd.then_some((reads, usual));
        let tells = g.probes.iter().map(|&net| Tell { net, reads: volts(net), should: g.range(net), off: misses(net) });
        trial.reads = g.probes.iter().map(|n| volts(*n)).collect();
        trial.tells = tells.filter(|t| t.off > 1.0).collect();
        trial.tells.sort_by(|a, b| b.off.total_cmp(&a.off).then(a.net.cmp(&b.net)));
        if let Some(&Tell { net, reads, .. }) = trial.tells.first() {
            let was = g.normal.volts[net.0 as usize];
            if trial.level == Level::Hidden {
                trial.level = Level::Wrong;
                trial.happens = sentences(&[change(&shown(&view, net), was, reads)]);
            }
            if !trial.nets.iter().any(|n| n.0 == net) {
                trial.nets.push((net, was, reads));
            }
        }
        // A processor that still has its supply sees more than any test, if its program looks.
        let sees = |&part: &u32| {
            let is_fed = self.elements.iter().filter(|e| e.part == part && matches!(e.does, Does::Load { .. })).all(|e| {
                let was = self.volts_of(&g.normal, e.ends[0]);
                (self.volts_of(&normal.state, e.ends[0]) - was).abs() <= OFF * was.abs()
            });
            let far = |r: &PadRef| (volts(view.net(*r)) - g.normal.volts[view.net(*r).0 as usize]).abs();
            let pads = view.pads(part).filter(|&r| view.kind(r) == NetKind::Signal && part != job.part);
            let pads = pads.filter(|r| far(r) > (OFF * g.normal.volts[view.net(*r).0 as usize].abs()).max(0.1));
            pads.max_by(|a, b| far(a).total_cmp(&far(b))).filter(|_| is_fed)
        };
        let pin = |r: PadRef| (r.part, self.board.footprints[r.part as usize].pads[r.pad as usize].number.to_string());
        trial.noticed = g.programs.iter().find_map(sees).map(pin);
        trial
    }

    /// A meter at each net that is hardly moved by it, and at those that nothing holds, which are told too.
    fn meters(&self, good: &State) -> Result<(Vec<Element>, BTreeSet<NetId>), String> {
        /// It moves a net that is held by less than this part of its voltage, and one that is loose by more than that.
        const HELD: f64 = 0.01;
        const LOOSE: f64 = 0.3;
        let view = self.view();
        let supplies: BTreeSet<u32> = self.supplies(good).iter().map(|s| self.rails.of(s.net)).collect();
        let own = (1..self.board.nets.len() as u32).map(NetId).filter(|n| {
            view.roles.kind(*n) != NetKind::Ground && !supplies.contains(&self.rails.of(*n)) && !view.on(*n).is_empty()
        });
        let own: Vec<NetId> = own.collect();
        let with = |n: &NetId, ohms: f64| Element { part: NOBODY, does: Does::Resistor { ohms }, ends: vec![End::Net(*n), End::Ground] };
        let meter = |n: &NetId| with(n, METER);
        let list: Vec<Element> = self.elements.iter().cloned().chain(own.iter().map(meter)).collect();
        let now = self.run_with(Work::Normal, false, &Other { list: Some(&list), keeps: false, ..Other::of(&|_| None) }, &HashMap::new())?;
        let moves = |n: &NetId| {
            let (was, is) = (good.volts[n.0 as usize], now.volts[n.0 as usize]);
            if (is - was).abs() < 1e-3 { 0.0 } else { (is - was).abs() / was.abs().max(1e-3) }
        };
        let loose: BTreeSet<NetId> = own.iter().copied().filter(|n| moves(n) > LOOSE).collect();
        let meters = own.iter().filter(|n| moves(n) < HELD).map(meter).chain(loose.iter().map(|n| with(n, FIRM)));
        Ok((meters.collect(), loose))
    }

    /// The good board, which every fault is compared with. `right`: its state in normal use and with most work. `bodies`:
    /// in few cells and in many.
    pub(crate) fn good_board<'b>(
        &self,
        right: [&'b State; 2],
        bodies: [&'b Body<'b>; 2],
        cases: Option<&'b Cases>,
        probes: Vec<NetId>,
        gives: Option<f64>,
        loads: &[(NetId, f64)],
    ) -> Result<Ground<'b>, String> {
        let (mut meters, loose) = self.meters(right[0])?;
        for &(net, ohms) in loads {
            meters.retain(|m| m.ends[0] != End::Net(net));
            meters.push(Element { part: NOBODY, does: Does::Resistor { ohms }, ends: vec![End::Net(net), End::Ground] });
        }
        let list: Vec<Element> = self.elements.iter().chain(&meters).cloned().collect();
        let good = |work| self.run_with(work, false, &Other { list: Some(&list), keeps: false, ..Other::of(&|_| None) }, &HashMap::new());
        let [normal, mut most] = [good(Work::Normal)?, good(Work::Most)?];
        let heats = bodies.map(|body| {
            let warmth = self.warm_about(body, &mut most, None);
            Heat { body, warmth, celsius: most.celsius.clone() }
        });
        Ok(Ground {
            strains: self.strains(&[&normal, &most]).into_iter().map(|s| ((s.part, s.what), s.share())).collect(),
            normal, most, heats, full: right[1], cases, probes,
            gives: (0..self.inputs.len()).map(|i| self.gives(i, right[1], gives)).collect(),
            programs: self.programs(),
            meters,
            loose,
        })
    }

    /// Breaks each part once, in each way that it can be. `first` is the first switch-on of this board. `goes_on` hears how
    /// many of how many are done, and ends it early if it gives `false`.
    pub fn trials(&self, runs: &Runs, body: &Body, first: &First, ask: &Ask, goes_on: &GoesOn) -> Result<Trials, String> {
        let view = self.view();
        let missed: BTreeMap<u32, Missed> = self.missed(&runs.most).into_iter().map(|m| (m.part, m)).collect();
        let (jobs, skipped) = self.jobs(ask, &missed);
        let own = (0..self.parts.len() as u32).filter(|p| view.part_kind(*p) == Kind::TestPoint && !view.is_absent(*p));
        let points = own.flat_map(|p| view.pads(p)).map(|r| view.net(r));
        let points: BTreeSet<NetId> = points.filter(|n| *n != NetId::NONE && view.roles.kind(*n) != NetKind::Ground && view.on(*n).len() > 1).collect();
        let usual = if points.is_empty() {
            let own: Vec<NetId> = first.steps.iter().filter(|s| s.act == Act::Volts).filter_map(|s| s.net).collect();
            // On a board for the mains that ends early.
            let supplies = || self.supplies(&runs.most).iter().filter(|s| s.volts.abs() > 0.3 && !self.mains().contains(&s.net)).map(|s| s.net).collect();
            (if own.is_empty() { supplies() } else { own }, Tested::SwitchOn)
        } else {
            (points.into_iter().collect(), Tested::Points)
        };
        let probes: BTreeSet<NetId> = first.tips.keys().chain(&usual.0).chain(&ask.test).copied().collect();
        let rough = self.in_case(Body::rough(self.board).ok_or("this board has no outline yet")?);
        let ground = self.good_board([&runs.normal, &runs.most], [&rough, body], Some(&first.cases), probes.into_iter().collect(), ask.gives, &ask.loads)?;
        let done = AtomicUsize::new(0);
        let all: Option<Vec<Trial>> = jobs.par_iter().map(|job| {
            let is_wanted = goes_on(done.load(Ordering::Relaxed), jobs.len());
            let trial = is_wanted.then(|| self.try_one(job, &ground));
            done.fetch_add(1, Ordering::Relaxed);
            trial
        }).collect();
        let all = all.ok_or("it was stopped")?;
        let mut cautions = vec![
            "This list doesn't make a board safe. It is a start for somebody who knows the rules for this product, and who checks it.".to_owned(),
        ];
        if first.is_stopped {
            cautions.push("This board is made for the mains. What hangs on them was not tried, nor what breaks through from there: that has to be done by somebody who is trained.".to_owned());
        }
        let mut assumes = vec![
            format!("One part breaks at a time. A short has {} mΩ, and what a dying part does to others isn't followed.", three(SHORT * 1e3)),
        ];
        for (k, input) in self.inputs.iter().enumerate().filter(|(_, i)| !i.is_mains) {
            let at = input.part.map_or_else(|| shown(&view, input.net), |p| view.name(p));
            let says = ground.gives[k].map_or(String::new(), |most| format!(", and no more than {}", amps(most)));
            assumes.push(format!("{at} gives {} V{says}.", three(input.volts)));
        }
        assumes.push(format!("Fuses blow from {} times their current on. Regulators limit their current, and switch themselves off at {}.", three(BLOWS), degrees(GUARDS)));
        assumes.extend(self.fuses_untold());
        assumes.push("Seen at rest, with all chips at their most: what programs do, tracks that burn, and what happens while something is switched isn't in it.".to_owned());
        let names = (0..self.board.nets.len() as u32).map(|n| shown(&view, NetId(n))).collect();
        let kinds = (0..self.board.footprints.len() as u32).map(|p| (view.part_kind(p), self.board.footprints[p as usize].value().to_owned())).collect();
        let good = ground.probes.iter().map(|n| (ground.normal.volts[n.0 as usize], ground.range(*n))).collect();
        let programmed = ground.programs.iter().flat_map(|p| view.pads(*p)).filter(|r| view.kind(*r) == NetKind::Signal).map(|r| view.net(r)).collect();
        let mut trials = Trials {
            nets: self.board.nets.clone(),
            parts: self.board.footprints.iter().map(|f| f.reference().to_owned()).collect(),
            cautions, all, skipped, assumes, names, kinds, rows: Vec::new(), more: Vec::new(), good, programmed, loose: ground.loose, places: ground.probes,
            test: Vec::new(), tested: usual.1, usual,
        };
        trials.measure_at(Some(&ask.test[..]).filter(|nets| !nets.is_empty()));
        Ok(trials)
    }
}

/// The end of a part that is turned round.
fn turned(end: End, to: &[u32]) -> End {
    match end {
        End::Pad(r) => End::Pad(PadRef { part: r.part, pad: to[r.pad as usize] }),
        end => end,
    }
}

/// `+3V3 falls from 3.3 to 0 V`.
pub(crate) fn change(name: &str, was: f64, now: f64) -> String {
    let word = if now * was < 0.0 && now.abs() > 0.1 {
        "turns"
    } else if now.abs() < was.abs() {
        "falls"
    } else {
        "rises"
    };
    format!("{name} {word} from {} to {} V", three(was), three(now))
}

pub(crate) fn sentences(all: &[String]) -> String {
    let mut out: Vec<String> = Vec::new();
    for text in all {
        let mut letters = text.chars();
        // Names of nets and parts begin as they are written.
        let first = letters.next().map(|c| if text.starts_with("a contact") || text.starts_with("pin ") { c.to_ascii_uppercase() } else { c });
        let whole: String = first.into_iter().chain(letters).collect();
        if !out.contains(&whole) {
            out.push(whole);
        }
    }
    out.join(". ") + "."
}

/// Whether two faults are found in the same place.
fn is_alike(a: &Found, b: &Found) -> bool {
    match (a, b) {
        (Found::Volts { net: a, .. }, Found::Volts { net: b, .. }) | (Found::Elsewhere { net: a, .. }, Found::Elsewhere { net: b, .. }) => a == b,
        (Found::Amps { .. }, Found::Amps { .. }) | (Found::Nowhere, Found::Nowhere) => true,
        _ => false,
    }
}

impl Trials {
    /// Works all out for a board. `design` is its schematic, if there is one.
    pub fn of(board: Board, design: Option<&Design>, know: &Settings, ask: &Ask, goes_on: &GoesOn) -> Result<Trials, String> {
        let board = filled(board)?;
        let roles = Roles::with_pins(&board, &Drawn::default(), &all_pins(&board, design));
        let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
        let bench = Bench::new(&board, &roles, &intent, know);
        let body = bench.warm_body().ok_or("this board has no outline yet")?;
        let runs = bench.run_all(&body)?;
        bench.trials(&runs, &body, &bench.first(&runs)?, ask, goes_on)
    }

    /// Where the test measures if nobody says something else.
    pub fn usual(&self) -> &[NetId] {
        &self.usual.0
    }

    /// Judges all again with a test that measures at these nets, or with the usual one.
    pub fn measure_at(&mut self, nets: Option<&[NetId]>) {
        (self.test, self.tested) = nets.map_or_else(|| self.usual.clone(), |nets| (nets.to_vec(), Tested::Told));
        for t in &mut self.all {
            t.found = if let Some(tell) = t.tells.iter().find(|tell| self.test.contains(&tell.net)) {
                Found::Volts { net: tell.net, reads: tell.reads, should: tell.should }
            } else if let Some((reads, usual)) = t.takes {
                Found::Amps { reads, usual }
            } else {
                t.tells.first().map_or(Found::Nowhere, |tell| Found::Elsewhere { net: tell.net, reads: tell.reads, should: tell.should })
            };
        }
        self.all.sort_by(|a, b| {
            let heat = |t: &Trial| t.hottest.map_or(0.0, |h| h.1.min(BURNS));
            a.level.cmp(&b.level)
                .then(a.found.is_by_test().cmp(&b.found.is_by_test()))
                .then(heat(b).total_cmp(&heat(a)))
                .then(a.part.cmp(&b.part)).then(a.how.cmp(&b.how)).then(a.what.cmp(&b.what))
        });
        // Where one more place to measure finds the most of what is left.
        let mut left: Vec<&Vec<Tell>> = self.all.iter().filter(|t| t.level < Level::Hidden && !t.found.is_by_test()).map(|t| &t.tells).collect();
        self.more.clear();
        while self.more.len() < PLACES {
            let mut counts: BTreeMap<NetId, usize> = BTreeMap::new();
            left.iter().flat_map(|tells| tells.iter()).for_each(|t| *counts.entry(t.net).or_default() += 1);
            let Some((net, count)) = counts.into_iter().max_by_key(|c| (c.1, std::cmp::Reverse(c.0))) else { break };
            left.retain(|tells| tells.iter().all(|t| t.net != net));
            self.more.push((net, count));
        }
        self.rows = self.alike();
    }

    /// The same faults of equal parts, in one row each.
    fn alike(&self) -> Vec<Row> {
        let bare = |text: &str| text.chars().filter(|c| !c.is_ascii_digit() && *c != '.').collect::<String>();
        let begins = |t: &Trial| t.happens.split(". ").next().map(bare);
        let found = |t: &Trial| match t.found {
            Found::Volts { net, .. } => (1, bare(self.name(net))),
            Found::Elsewhere { net, .. } => (2, bare(self.name(net))),
            Found::Amps { .. } => (3, String::new()),
            Found::Nowhere => (4, String::new()),
        };
        let mut rows: Vec<Row> = Vec::new();
        for (i, t) in self.all.iter().enumerate() {
            let (kind, value) = &self.kinds[t.part as usize];
            let same = |row: &&mut Row| {
                let o = &self.all[row.trials[0]];
                let own = &self.kinds[o.part as usize];
                let is_like = o.happens == t.happens || own.1 == *value && begins(o) == begins(t);
                own.0 == *kind && o.level == t.level && bare(&o.what) == bare(&t.what) && is_like && found(o) == found(t)
            };
            match rows.iter_mut().find(same) {
                Some(row) => {
                    let first = &self.all[row.trials[0]];
                    row.is_same &= first.happens == t.happens && is_alike(&first.found, &t.found);
                    row.trials.push(i);
                }
                None => rows.push(Row { trials: vec![i], is_same: true }),
            }
        }
        rows
    }

    pub fn count(&self, level: Level) -> usize {
        self.all.iter().filter(|t| t.level == level).count()
    }

    /// Of the faults that do something: how many the test finds, and how many there are. `is_bad`: only of
    /// those that burn or kill something.
    pub fn found(&self, is_bad: bool) -> (usize, usize) {
        let last = if is_bad { Level::Dies } else { Level::Wrong };
        let own = self.all.iter().filter(|t| t.level <= last);
        (own.clone().filter(|t| t.found.is_by_test()).count(), own.count())
    }

    pub fn name(&self, net: NetId) -> &str {
        &self.names[net.0 as usize]
    }

    /// What finds a fault, as a sentence without its full stop.
    pub fn finds(&self, t: &Trial) -> String {
        let should = |(low, high): (f64, f64)| format!("{} to {} V", three(low), three(high));
        match t.found {
            Found::Volts { net, reads, should: s } => format!("Yes: {} reads {} V, not {}", self.name(net), three(reads), should(s)),
            Found::Amps { reads, usual } => format!("Yes, by the current of its supply: {} instead of {}", amps(reads), amps(usual)),
            Found::Elsewhere { net, reads, should: s } => format!("No. {} would tell: {} V, not {}", self.name(net), three(reads), should(s)),
            Found::Nowhere if t.level == Level::Unknown => "Not known".to_owned(),
            Found::Nowhere => "No, and no voltage at rest tells it".to_owned(),
        }
    }

    /// Where the test measures, in words.
    pub fn tests(&self) -> String {
        let nets: Vec<&str> = self.test.iter().map(|n| self.name(*n)).collect();
        let nets = if nets.is_empty() { "no voltage".to_owned() } else { nets.join(", ") };
        let from = match self.tested {
            Tested::Told => "as told",
            Tested::Points => "the test points of the board",
            Tested::SwitchOn => "the board has no test points, so these are its supplies, as at the first switch-on",
        };
        format!("The test measures {nets} and the current of the supply ({from})")
    }

    /// The whole list for a spreadsheet, with an empty column for the name of who has looked at each line.
    pub fn csv(&self, board: &Board) -> String {
        let name = |p: u32| board.footprints[p as usize].reference().to_owned();
        let names = |all: &[u32]| all.iter().map(|p| name(*p)).collect::<Vec<_>>().join(" ");
        let head = [
            "Part", "Value", "Fault", "How bad", "What happens", "Parts that take harm", "Warmest part", "Its temperature in °C",
            "Found by the test", "By what", "A processor could notice it at", "Checked by",
        ];
        let mut rows: Vec<Vec<String>> = vec![head.iter().map(|h| (*h).to_owned()).collect()];
        rows.extend(self.all.iter().map(|t| {
            let pin = t.noticed.as_ref().map(|(p, pin)| format!("{} pin {pin}", name(*p)));
            vec![
                name(t.part), board.footprints[t.part as usize].value().to_owned(), t.what.clone(), t.level.says().to_owned(), t.happens.clone(),
                names(&t.harmed), t.hottest.map(|h| name(h.0)).unwrap_or_default(), t.hottest.map(|h| if h.1 > BURNS { "over 300".to_owned() } else { format!("{:.0}", h.1) }).unwrap_or_default(),
                if t.found.is_by_test() { "yes" } else { "no" }.to_owned(), self.finds(t), pin.unwrap_or_default(), String::new(),
            ]
        }));
        rows.extend(self.skipped.iter().map(|(p, why)| {
            let mut row = vec![name(*p), board.footprints[*p as usize].value().to_owned(), "not tried".to_owned(), String::new(), format!("Not tried: {why}")];
            row.resize(head.len(), String::new());
            row
        }));
        let cell = |text: &String| format!("\"{}\"", text.replace('"', "\"\""));
        let mut out: String = rows.iter().map(|r| r.iter().map(cell).collect::<Vec<_>>().join(",") + "\r\n").collect();
        out.extend(self.cautions.iter().chain(&self.assumes).map(|text| cell(text) + "\r\n"));
        out
    }
}

//! Puts a whole board on the bench: connects power, lets everything take its current, and tells
//! which voltages, currents, losses and temperatures come out. Nothing has to be set up.
//!
//! Boards rarely say how their parts behave. So every part gets a model from its value, one that is
//! common for its family, or a guess, and [`Bench::parts`] says which. What can't be simulated is
//! named rather than guessed: the program of a processor, for one, so that it is only a load.
//!
//! ```no_run
//! use ecad_bench::{Bench, Settings, Work};
//! use ecad_board::Board;
//! use ecad_intent::Intent;
//! use ecad_roles::Roles;
//! use ecad_rules::{NoShapes, Rules};
//!
//! let board = Board::open("board.kicad_pcb".as_ref())?;
//! let roles = Roles::of(&board);
//! let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
//! let bench = Bench::new(&board, &roles, &intent, &Settings::default());
//! for supply in bench.supplies(&bench.run(Work::Normal)?) {
//!     println!("{} {:.2} V {:.3} A", board.nets[supply.net.0 as usize], supply.volts, supply.amps);
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod ages;
mod asleep;
mod capacitor;
mod cell;
mod checked;
mod cure;
mod cycle;
pub mod conducted;
mod copper;
mod drain;
pub mod cracks;
mod drive;
mod element;
mod exact;
mod fault;
mod feed;
mod figures;
mod first;
mod guard;
mod heat;
mod input;
pub mod known;
mod life;
mod live;
/// What logic chips do.
pub use asleep::{Asleep, Sleeper, Why};
pub use live::logic;
mod lost;
pub mod measured;
mod made;
mod misuse;
pub mod module;
mod noise;
mod web;
mod note;
mod pins;
mod plug;
mod ready;
mod relay;
mod shock;
mod sounder;
mod spread;
mod report;
mod stand;
mod state;
mod strain;
mod time;
mod told;
pub mod trust;
pub use told::reads_load;
mod trial;
mod triangle;
mod view;
mod warm;

pub use ages::{Age, Ages, Fate, Habits, Known, Load as Switches, Often, Store, Until, Wears, count, often, rate};
pub use cell::Fades;
pub use copper::{Copper, Losses, Mostly, Reached, Way};
pub use cycle::{About, Cycles, DIP, Find, Played, Programs, Scene, Supplied, Watched, Weight};
pub use drain::{Asks as Drains, FIELD as BATTERY, Told as Drained, Battery, Cells, Drain, Eater, Help, Looks, Rhythm, Seen, Taker, Stage as Times, Way as Rests};
pub use drive::Switched;
pub use element::{Curve, Does, Element, End};
pub use fault::{Case, Cases, Fault, Suspect, Verdict};
pub use first::{Act, First, Step, Tips};
pub use input::Input;
pub use life::{Aging, Endures, LONGEST, Lasts, Life, hours, years};
pub use lost::{Along, Lost, color as color_of_loss, marks};
pub use ecad_mcu::{Core, Family, Firmware, Halt, Probe, Register, open as open_firmware, read as read_firmware};
pub use live::{
    Heard, RATE, together,
    Doing, Drive, Edge, Feel, Hand, Knob, Light, Likeness, Live, Loose, Mark, Processor, STEPS, Screen, Sort, Told, Touch, Trace, Turning, Worn,
    work_of, Burden, Shaft, Joins, Own, Ran, Stopped, When, Address, Adjust, Beside, BlueKind, Nearby, Phone, Service, Stage, Tap, Value, typed, Visit, Wifi, Wireless,
    is_program, programs_near, Lack, Program, Python, Script, is_python, program_changed,
};
pub use cure::{Change, Cure};
pub use noise::{ABOVE, Held, Hum, Noise, Quiet, Ripple};
pub use shock::{Bare, Catcher, Fails, Flash, Hit, Jump, Kick, KickFault, Kicks, Load, MOST, NO_LAB, Near, Pins, Reach, Says, Shield, Spark, Sparks, USUAL, standard};
pub use web::Cause;
pub use note::{During, HOT, HOT_BOARD, Note, degrees, watts};
pub use misuse::{Bought, Ending, Fix, FixKind, FixSpot, Mishap, Misuses, Offer, Tries, Wrong};
pub use plug::{Contact, Plug, Role, Sort as PlugSort, Who};
pub use pins::{drawn_beside, pins};
pub use ready::Made;
pub use report::{Fed, Hot, Rail, Report, Runs, all_pins, filled};
pub use made::By;
pub use state::{State, Supply};
pub use spread::{Spread, Spreads};
pub use exact::{Ask as Asked, Better, Cause as OffBy, Ends, Exact, Exacts, Hiss, Lacks, Reading, Sensor, Unit, When as Moment, Why as Reason};
pub use strain::{Choice, Strain, What};
pub use trial::{Ask, Found, GoesOn, How, Level, Row, Tell, Tested, Trial, Trials};
pub use time::{Course, Plugged, Story};
pub use view::is_called;

pub use ecad_copper::memory::Memory;

use ecad_board::{Board, NetId};
use ecad_intent::Intent;
use ecad_roles::{Kind, Roles};
use stand::Builder;
use rayon::prelude::*;
use std::sync::Arc;
use view::{Rails, View};

/// How sure the model of a part is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Grade {
    /// Follows from its value, or it has nothing to do here.
    Value,
    /// Stands in for the part, with what is common for its family.
    Known,
    /// Stands in for the part, and may be far off.
    Guess,
    /// Left out.
    Out,
}

/// The model of a part.
#[derive(Clone, PartialEq, Debug)]
pub struct Stand {
    pub grade: Grade,
    /// What was assumed, or why it is left out. Empty if there is nothing to say.
    pub says: String,
}

/// The parts and the name of a net want different voltages.
#[derive(Clone, PartialEq, Debug)]
pub struct Conflict {
    pub part: u32,
    pub net: NetId,
    /// What the regulator makes.
    pub made: f64,
    /// What the net is called.
    pub named: f64,
    /// Whether resistors set the voltage, rather than the kind of regulator.
    pub by_resistors: bool,
}

/// What the person knows better.
#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    /// Voltages of supplies.
    pub volts: Vec<(NetId, f64)>,
    /// Currents that something outside of the board takes from a net.
    pub loads: Vec<(NetId, f64)>,
    /// Currents that parts take altogether.
    pub parts: Vec<(u32, f64)>,
    /// Heat that parts make, in watts, in place of what is worked out. Such as that of transistors that
    /// switch, which isn't seen at rest.
    pub heat: Vec<(u32, f64)>,
    /// The temperature around the board, in °C.
    pub around: f64,
    /// Wind along the board, in metres a second.
    pub wind: f64,
    /// How much currents of chips change at once, in amperes, in place of a guess.
    pub steps: Vec<(u32, f64)>,
    /// The part of its voltage by which a supply may shake.
    pub allowed: f64,
    /// The case that the board is in. Without one it lies in the open air.
    pub case: Option<std::sync::Arc<dyn ecad_heat::Enclose>>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            volts: Vec::new(),
            loads: Vec::new(),
            parts: Vec::new(),
            heat: Vec::new(),
            around: 25.0,
            wind: 0.0,
            steps: Vec::new(),
            allowed: ALLOWED,
            case: None,
        }
    }
}

/// The part of its voltage by which a supply may shake, as most chips and most makers of processors
/// ask for.
const ALLOWED: f64 = 0.05;

/// How hard the chips work.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Work {
    Normal,
    /// All at their most at the same time.
    Most,
}

/// A board that is ready to be powered up.
#[derive(Debug)]
pub struct Bench<'a> {
    board: &'a Board,
    roles: &'a Roles,
    intent: &'a Intent,
    around: f64,
    wind: f64,
    steps: Vec<(u32, f64)>,
    allowed: f64,
    case: Option<std::sync::Arc<dyn ecad_heat::Enclose>>,
    pub elements: Vec<Element>,
    /// In the order of [`Roles::parts`].
    pub parts: Vec<Stand>,
    pub inputs: Vec<Input>,
    pub conflicts: Vec<Conflict>,
    /// Regulators that are turned off, and what they would make.
    pub off: Vec<(u32, NetId)>,
    /// Supplies that chips turn on, which are taken as on.
    pub switched: Vec<Switched>,
    /// Motors whose shafts move something outside of the board, which [`Live::burden`] tells of.
    pub joined: Vec<u32>,
    /// Parts whose heat is told, with their watts normally and at most.
    pub heat: Vec<(u32, f64, f64)>,
    /// Nets of resistors at digital pins are worked out in the circuit too when the board runs, for whoever wants to
    /// know each current.
    is_exact: bool,
    sets: Vec<spread::Set>,
    gated: Vec<drive::Gated>,
    rails: Rails,
    /// What each part is. It is asked for all the time, and takes a while to tell from its names.
    kinds: Vec<Kind>,
    /// Which nets are the way back into a module.
    returns: Vec<bool>,
    /// What was worked out before, maybe for the board as it was before a change.
    memory: Arc<Memory>,
}

impl<'a> Bench<'a> {
    pub fn new(
        board: &'a Board,
        roles: &'a Roles,
        intent: &'a Intent,
        settings: &Settings,
    ) -> Bench<'a> {
        let first = View { board, roles, intent, kinds: &[], returns: &[] };
        let kinds: Vec<Kind> = (0..roles.parts.len() as u32).into_par_iter().map(|p| first.part_kind(p)).collect();
        let first = View { kinds: &kinds, ..first };
        let nets = (0..board.nets.len() as u32).into_par_iter();
        let returns: Vec<bool> = nets.map(|n| first.is_return(NetId(n))).collect();
        let view = View { returns: &returns, ..first };
        let plain = Stand { grade: Grade::Value, says: String::new() };
        let parts = vec![plain; roles.parts.len()];
        let mut b = Builder { view, elements: Vec::new(), parts, off: Vec::new(), heat: Vec::new(), sets: Vec::new(), gated: Vec::new(), leads: Vec::new(), is_loose: false };
        let count = roles.parts.len() as u32;
        // Modules with a processor are plugged into connectors.
        let is_chip = |part: u32| match view.part_kind(part) {
            Kind::Chip => !stand::RESISTORS.iter().any(|w| view.about(part).contains(w)),
            Kind::Connector => is_module(&view, part),
            _ => false,
        };
        for part in 0..count {
            if let Some(own) = view.ready(part).filter(|_| !view.is_absent(part)) {
                b.ready(part, own);
            } else if view.is_absent(part) && !view.is_entry(part) {
                b.plain(part);
            } else if let Some(own) = sounder::of(&view, part) {
                b.add(part, own.does, own.ends.map(End::Pad));
                b.say(part, Grade::Guess, own.says);
            } else if is_chip(part) && !view.is_absent(part) {
                b.chip(part);
            } else {
                b.plain(part);
            }
        }
        b.join_batteries();
        b.lead_as_diodes();
        b.lead_as_switches();
        for &(net, amps) in &settings.loads {
            let does = Does::Load { normal: amps, most: amps, volts: 1.0 };
            b.add(input::NOBODY, does, [End::Net(net), End::Ground]);
        }
        let mut rails = Rails::new(&view, &b.elements, &settings.volts);
        let mut waiting = Vec::new();
        for part in 0..count {
            let is_regulator = view.part_kind(part) == Kind::Regulator;
            if !is_regulator && !is_chip(part) || view.is_absent(part) || view.ready(part).is_some() {
                continue;
            }
            if b.leads.contains(&part) {
                continue;
            }
            let found = feed::outputs(&view, &rails, part);
            if found.is_empty() && is_regulator {
                match view.regulator(part).map(|k| k.way) {
                    Some(known::Way::Charger) => b.charger(part),
                    Some(known::Way::Lights) => {
                        b.say(part, Grade::Out, "sends a set current through lights")
                    }
                    _ => b.say(part, Grade::Out, "what it makes from what isn't known"),
                }
            }
            waiting.extend(found);
        }
        // Where a regulator makes a supply already, a row of pads or a chip that is only called so doesn't.
        let is_sure = |o: &feed::Output| o.has_coil || view.regulator(o.part).is_some();
        let sure: Vec<(u32, u32)> = waiting.iter().filter(|o| is_sure(o)).map(|o| (o.part, rails.of(o.sense))).collect();
        waiting.retain(|o| {
            is_sure(o) || view.module(o.part).is_some() || !sure.iter().any(|s| s.0 != o.part && s.1 == rails.of(o.sense))
        });
        let mut conflicts = Vec::new();
        let mut inputs = Vec::new();
        let outs: Vec<NetId> = waiting.iter().map(|w: &feed::Output| w.sense).collect();
        b.ready_power(&mut rails, &mut inputs, &outs);
        for (guess, connects) in [(false, false), (false, true), (true, true)] {
            if connects {
                // What a regulator makes comes from no connector, also as long as nobody knows how many volts it is.
                let made: Vec<NetId> = waiting.iter().filter(|o| is_sure(o)).map(|o| o.sense).collect();
                b.inputs(&mut rails, &mut inputs, &made, false);
            }
            loop {
                let before = waiting.len();
                b.learn_gated(&mut rails);
                waiting = b.regulators(&mut rails, waiting, &mut conflicts, guess);
                if waiting.len() == before {
                    break;
                }
            }
        }
        b.spare_makers();
        b.inputs(&mut rails, &mut inputs, &[], true);
        let (wanted, _) = input::wanted(&b, &rails);
        let switched = b.turn_on(&mut rails, &wanted);
        told::take(&mut b, &rails);
        for &(part, amps) in &settings.parts {
            set_load(&mut b, part, amps);
        }
        for &(part, watts) in &settings.heat {
            b.heat.retain(|h| h.0 != part);
            b.heat.push((part, watts, watts));
            b.say(part, Grade::Value, format!("makes {} of heat, as told", note::watts(watts)));
        }
        // Loads take less than their current only where the voltage is far too low.
        for e in &mut b.elements {
            if let Does::Load { volts, .. } = &mut e.does {
                let at = |end: End| end.net(&view).and_then(|n| rails.volts(n));
                let above = at(e.ends[0]).unwrap_or(3.3);
                *volts = (above - at(e.ends[1]).unwrap_or(0.0)).abs().max(0.5);
            }
        }
        // Last, as what hangs on them is no supply that somebody has to bring.
        b.sinks();
        let Builder { elements, parts, off, heat, sets, gated, .. } = b;
        Bench {
            board,
            roles,
            intent,
            around: settings.around,
            wind: settings.wind,
            steps: settings.steps.clone(),
            allowed: settings.allowed,
            case: settings.case.clone(),
            elements,
            parts,
            inputs,
            is_exact: false,
            conflicts,
            off,
            switched,
            joined: Vec::new(),
            heat,
            sets,
            gated,
            kinds,
            returns,
            rails,
            memory: Arc::default(),
        }
    }

    /// Takes everything that is still the same from a memory. What comes out is the same, only sooner.
    pub fn with_memory(self, memory: Arc<Memory>) -> Bench<'a> {
        Bench { memory, ..self }
    }

    /// Parts that do what their program says, which is not simulated.
    pub fn programs(&self) -> Vec<u32> {
        let view = self.view();
        let is_one = |part: &u32| {
            let known = known::chip(&view.names(*part));
            self.elements.iter().any(|e| e.part == *part)
                && known.is_some_and(|k| k.kind == known::ChipKind::Program)
        };
        (0..self.parts.len() as u32).filter(is_one).collect()
    }

    /// Chips with figures that are usual for their family, which nobody has compared with their data
    /// sheets.
    pub fn typical(&self) -> Vec<u32> {
        let view = self.view();
        let is_one = |part: &u32| {
            self.parts[*part as usize].grade == Grade::Known
                && matches!(view.part_kind(*part), Kind::Chip | Kind::Regulator)
                && checked::checked(&view.names(*part)).is_none_or(|c| c.open.is_some())
                && view.facts(*part).is_none()
        };
        (0..self.parts.len() as u32).filter(is_one).collect()
    }

    pub(crate) fn view(&self) -> View<'_> {
        View { board: self.board, roles: self.roles, intent: self.intent, kinds: &self.kinds, returns: &self.returns }
    }
}

/// Whether a connector holds a module whose current is known, such as a Compute Module.
fn is_module(view: &View, part: u32) -> bool {
    let known = known::chip(&view.names(part));
    known.is_some_and(|k| k.kind == known::ChipKind::Program)
        && view.pads(part).any(|r| view.is_out(r))
}

/// Shares a current among the supply pins of a part, as it was shared before.
fn set_load(b: &mut Builder, part: u32, amps: f64) {
    if !b.elements.iter().any(|e| e.part == part && matches!(e.does, Does::Load { .. })) {
        return b.say(part, Grade::Out, "takes nothing from a supply by itself, so only heat can be told for it");
    }
    let own = |e: &&mut Element| e.part == part && matches!(e.does, Does::Load { .. });
    let shares = b.elements.iter_mut().filter(own).filter_map(|e| match &mut e.does {
        Does::Load { normal, most, .. } => Some((normal, most)),
        _ => None,
    });
    let shares: Vec<_> = shares.collect();
    let sum: f64 = shares.iter().map(|s| *s.0).sum();
    let count = shares.len() as f64;
    for (normal, most) in shares {
        *normal = if sum > 0.0 { *normal / sum * amps } else { amps / count };
        *most = *normal;
    }
    b.say(part, Grade::Value, format!("a load of {}, as told", crate::amps(amps)));
}

/// `35 mA`, `1.2 A`.
pub fn amps(amps: f64) -> String {
    match amps.abs() {
        a if a >= 0.9995 => format!("{} A", three(amps)),
        a if a >= 0.9995e-3 => format!("{} mA", three(amps * 1e3)),
        a if a >= 0.9995e-6 => format!("{} µA", three(amps * 1e6)),
        a if a >= 1e-8 => format!("{} nA", three(amps * 1e9)),
        _ => "0 mA".to_owned(),
    }
}

/// Up to three digits that count.
pub fn three(value: f64) -> String {
    let places = match value.abs() {
        v if v >= 99.95 => 0,
        v if v >= 9.995 => 1,
        _ => 2,
    };
    let text = format!("{value:.places$}");
    // Nothing has no sign.
    let text = if value.abs() < 0.005 { text.trim_start_matches('-') } else { text.as_str() };
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text.to_owned()
    }
}

/// The sides of a part between which nothing conducts.
#[derive(Clone, PartialEq, Debug)]
pub struct Sides {
    /// The pads of each side. Those that are joined to neither are in none.
    pub pads: Vec<Vec<ecad_roles::PadRef>>,
    /// Which of them hangs on the mains, if the part is made for that.
    pub mains: Option<usize>,
}

/// The sides of a power module or a relay: its input before its output, its coil before its contacts.
/// `None` for all others, also if they isolate something.
pub fn sides(board: &Board, roles: &Roles, intent: &Intent, part: u32) -> Option<Sides> {
    let view = View { board, roles, intent, kinds: &[], returns: &[] };
    if let Some(own) = view.module(part) {
        let mains = (own.told.takes == module::Takes::Mains).then_some(0);
        return Some(Sides { pads: view.module_sides(part).to_vec(), mains });
    }
    if view.part_kind(part) != Kind::Relay {
        return None;
    }
    let own = relay::of(&view, part)?;
    let coil = own.coils.iter().flatten().copied().collect();
    let contacts = own.contacts.iter().flatten().flatten().copied().collect();
    Some(Sides { pads: vec![coil, contacts], mains: None })
}

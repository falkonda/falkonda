//! The kick of coils that are switched off. The current in a coil goes on, and if nothing leads it in a
//! circle, the voltage at the switch climbs until something breaks through.
//!
//! Each coil that is known gets its switch opened in a small circuit with everything that is at its nets
//! ([`super::zone`]). What a coil of a plug or a relay has in it is rarely told, so its size is the usual one.
//! Relays of Omron have between 2 and 11 ms of coil for their resistance. With nothing at all, TE Connectivity
//! measured 1000 to 1500 V at relays for 12 V in cars; one of those with 100 Ω comes to 1300 V here.

use ecad_say::{Said, say};
use super::circuit::{Piece, joined, solve, write};
use super::clamp::{BREAKS, RATED};
use super::zone::{Ground, apart, is_case, node};
use crate::element::{Does, End};
use crate::live::fit;
use crate::live::motor::{self, COILS, STEP_COILS, Sort, Stepper};
use crate::live::wired::{Catch, Fit, Output};
use crate::sounder::{self, Sort as Sound};
use crate::view::View;
use crate::{Bench, State, relay};
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind, PadRef};
use rayon::prelude::*;
use std::collections::HashMap;
use std::fmt::Write;

/// Henries for each ohm, in seconds: relays, and valves and other magnets.
const RELAYS: f64 = 5e-3;
const MAGNETS: f64 = 10e-3;
const BUZZERS: f64 = 1e-4;
/// What a winding holds against itself, in farads. With it, a relay comes as high as measured.
const RELAY_HOLDS: f64 = 3e-9;
const HOLDS: f64 = 1e-9;
/// Valves and other magnets take so much if their name says nothing, in amperes.
const MAGNET: f64 = 0.5;
/// When the switch opens, and how long it takes.
const OPENS: f64 = 1e-6;
const TAKES: f64 = 5e-8;
/// A relay lets go when so much of its current is left.
const LETS_GO: f64 = 0.2;
/// A diode as cure: its voltage and what it resists.
const DIODE: (f64, f64) = (0.8, 0.2);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Load {
    Relay,
    Motor,
    /// A valve, a lock or something else that a magnet moves.
    Magnet,
    Buzzer,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KickFault {
    /// Nothing leads the current on.
    Missing,
    /// Something does, but the switch still gets more than it is made for.
    TooHigh,
    /// The diode conducts while the coil is on.
    Backwards,
}

/// A diode that has to be added, as it was tried.
#[derive(Clone, PartialEq, Debug)]
pub struct Catcher {
    pub name: Said,
    /// Its cathode is the end with the line.
    pub anode: NetId,
    pub cathode: NetId,
    /// What the switch gets with it, in volts.
    pub peak: f64,
}

/// A coil that is switched off.
#[derive(Clone, PartialEq, Debug)]
pub struct Kick {
    pub part: u32,
    pub load: Load,
    /// The pad that is switched, and the part that does it.
    pub pad: PadRef,
    pub switch: u32,
    /// Its supply, its current and its coil.
    pub volts: f64,
    pub amps: f64,
    pub henries: f64,
    /// Whether current and coil are only usual ones.
    pub is_guess: bool,
    /// Where the voltage would go with nothing there, not even the switch.
    pub alone: f64,
    /// The highest voltage across the switch, and what that is made for. None where the chip that
    /// switches leads the current on by itself.
    pub peak: Option<f64>,
    pub rated: f64,
    pub is_told: bool,
    /// What the switch turns into heat each time as it breaks through, in joules.
    pub joules: f64,
    /// How long most of the current goes on, in seconds.
    pub goes_on: f64,
    /// What catches it, the nearest first, with the distance in millimetres.
    pub by: Vec<(u32, f64)>,
    pub fault: Option<KickFault>,
    pub cure: Option<Catcher>,
}

/// A pin of a plug that a transistor switches, with nothing there for the kick of a coil.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bare {
    pub pad: PadRef,
    pub switch: u32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Kicks {
    /// Those with a fault first.
    pub all: Vec<Kick>,
    pub bare: Vec<Bare>,
    /// Coils that weren't looked at, and why.
    pub left_out: Vec<(u32, Said)>,
}

/// A kick over time.
#[derive(Clone, PartialEq, Debug)]
pub struct Jump {
    /// From the moment on when the switch opens, in seconds.
    pub times: Vec<f64>,
    /// Across the switch, and through the coil.
    pub volts: Vec<f64>,
    pub amps: Vec<f64>,
}

/// A coil as it is on the board.
#[derive(Clone, Debug)]
struct Coil {
    part: u32,
    load: Load,
    ends: [PadRef; 2],
    /// The resistance, if it is known.
    ohms: Option<f64>,
    /// Its driver, or itself, keeps the current below this.
    most: f64,
    /// Henries for each ohm.
    time: f64,
    is_guess: bool,
}

/// What switches an end of a coil.
#[derive(Clone, Copy, Debug)]
struct Switch {
    part: u32,
    /// Whether it leads to ground, and not to a supply.
    is_low: bool,
    way: By,
}

#[derive(Clone, Copy, Debug)]
enum By {
    /// The end of it that the net isn't at.
    Transistor(End),
    Chip(Catch),
}

fn coils(ground: &Ground, wired: &HashMap<u32, Fit>, steppers: &[Stepper]) -> Vec<Coil> {
    let view = &ground.view;
    let mut all = Vec::new();
    let (motors, _) = motor::find(view, &ground.bench.elements, wired, steppers, ground.rest);
    for m in &motors {
        let time = match m.sort {
            // Fans and servos have their own electronics.
            Sort::Fan | Sort::Servo => continue,
            Sort::Stepper => STEP_COILS,
            _ => COILS,
        };
        for coil in &m.coils {
            let to = coil.to.or_else(|| m.coils.iter().map(|c| c.from).find(|f| *f != coil.from));
            let Some(to) = to else { continue };
            let (ohms, most) = (Some(m.made.volts / m.made.amps), m.made.amps);
            all.push(Coil { part: m.part, load: Load::Motor, ends: [coil.from, to], ohms, most, time, is_guess: true });
        }
    }
    for part in (0..view.roles.parts.len() as u32).filter(|p| !view.is_absent(*p)) {
        if view.part_kind(part) == Kind::Relay {
            let Some(own) = relay::of(view, part) else { continue };
            for &ends in &own.coils {
                let is_guess = !own.is_told || !own.is_known;
                all.push(Coil { part, load: Load::Relay, ends, ohms: Some(own.ohms()), most: f64::MAX, time: RELAYS, is_guess });
            }
            continue;
        }
        if all.iter().any(|c| c.part == part) {
            continue;
        }
        if let Some(own) = sounder::of(view, part) {
            if let (Sound::Buzzer { .. }, Does::Resistor { ohms }) = (own.sort, own.does) {
                all.push(Coil { part, load: Load::Buzzer, ends: own.ends, ohms: Some(ohms), most: f64::MAX, time: BUZZERS, is_guess: true });
            }
            continue;
        }
        if !matches!(view.part_kind(part), Kind::Connector | Kind::Chip | Kind::Inductor) {
            continue;
        }
        let nets = view.by_net(part, |r| view.net(r) != NetId::NONE);
        let [a, b] = &nets[..] else { continue };
        let words = format!("{} {} {} {}", view.part(part).reference, view.names(part), view.net_name(view.net(a[0])), view.net_name(view.net(b[0])));
        let words = words.to_uppercase();
        if ["SOLENOID", "VALVE", "MAGNET", "RELAY", "DOOR_LOCK", "DOORLOCK"].iter().any(|w| words.contains(w)) {
            all.push(Coil { part, load: Load::Magnet, ends: [a[0], b[0]], ohms: None, most: MAGNET, time: MAGNETS, is_guess: true });
        }
    }
    all
}

/// The switches at a net.
fn switches(ground: &Ground, wired: &HashMap<u32, Fit>, steppers: &[Stepper], net: NetId) -> Vec<Switch> {
    let view = &ground.view;
    let mut out = Vec::new();
    for e in ground.elements(net).map(|i| &ground.bench.elements[i]) {
        if !matches!(e.does, Does::Field { .. } | Does::Bipolar { .. }) {
            continue;
        }
        // Which way around it is drawn doesn't matter.
        for (near, far) in [(0, 2), (2, 0)] {
            if e.ends[near].net(view) != Some(net) {
                continue;
            }
            let other = e.ends[far].net(view);
            let is_high = other.is_some_and(|n| view.roles.kind(n) == NetKind::Supply);
            let is_low = other.is_none_or(|n| is_case(view, n)) || !is_high && near == 0;
            if (is_low || is_high) && out.iter().all(|s: &Switch| s.part != e.part) {
                out.push(Switch { part: e.part, is_low, way: By::Transistor(e.ends[far]) });
            }
        }
    }
    for r in view.on(net) {
        if let Some(fit) = wired.get(&r.part)
            && let Some(catch) = fit.coils
        {
            let pads = view.by_number(r.part);
            let outputs = fit.pieces.iter().flat_map(|p| &p.outputs);
            let is_it = outputs.into_iter().any(|o| matches!(o, Output::Pin { pin, .. } if view.net(pads[*pin]) == net));
            if is_it && out.iter().all(|s| s.part != r.part) {
                out.push(Switch { part: r.part, is_low: true, way: By::Chip(catch) });
            }
        }
        if steppers.iter().any(|s| s.part == r.part && s.outputs.iter().any(|o| view.net(*o) == net)) {
            out.push(Switch { part: r.part, is_low: true, way: By::Chip(Catch::Inside) });
        }
    }
    out
}

/// A diode that is sold everywhere, for a current that comes for an instant again and again.
fn diode(amps: f64, volts: f64) -> Said {
    match (amps, volts) {
        (a, v) if a <= 0.15 && v <= 60.0 => Said::same("1N4148W"),
        (a, v) if a <= 1.0 && v <= 30.0 => Said::same("SS14"),
        (a, _) if a <= 1.0 => Said::same("M7 (1N4007)"),
        (a, v) if a <= 3.0 && v <= 30.0 => Said::same("SS34"),
        _ => say!("diode for {} and more than {} V", crate::amps(amps), crate::three(1.3 * volts)),
    }
}

/// A coil with its switch, as it is solved.
struct Case {
    text: String,
    seconds: f64,
    /// The nodes at both sides of the switch, the higher one first.
    across: [String; 2],
}

impl Case {
    fn run(&self) -> Result<Jump, Said> {
        let run = solve(&self.text, self.seconds, &[&self.across[0], &self.across[1]], &["lk"])?;
        let volts = run.volts[0].iter().zip(&run.volts[1]).map(|(a, b)| a - b).collect();
        let amps = run.amps[0].iter().map(|a| a.abs()).collect();
        Ok(Jump { times: run.times.iter().map(|t| t - OPENS - TAKES).collect(), volts, amps })
    }
}

impl Ground<'_, '_> {
    /// The circuit of a coil at a transistor. `catcher`: with a diode more, across the coil.
    fn case(&self, coil: &Coil, k: usize, [amps, henries]: [f64; 2], volts: f64, q: u32, far: End, is_low: bool, catcher: bool) -> Case {
        let view = &self.view;
        let net = view.net(coil.ends[k]);
        let mut zone = self.zone(coil.part, net);
        let other = view.net(coil.ends[1 - k]);
        // The other end of the coil is held by its supply, or by ground.
        let held = zone.pieces.iter().any(|p| [&p.from, &p.to].contains(&&format!("s{}", other.0)));
        let own = node(other, coil.part);
        let far_node = if is_case(view, other) {
            "0".to_owned()
        } else if held {
            format!("s{}", other.0)
        } else if zone.pieces.iter().any(|p| p.from == own || p.to == own) {
            own
        } else {
            zone.pieces.push(joined(Piece::Hold(self.volts(other), 0.1), "other", "0"));
            "other".to_owned()
        };
        zone.pieces.push(joined(Piece::Hold(self.volts(other), 0.2), &far_node, "0"));
        if far_node == "0" {
            zone.pieces.pop();
        }
        let to = match far.net(view) {
            None => "0".to_owned(),
            Some(n) if is_case(view, n) => "0".to_owned(),
            Some(n) if zone.pieces.iter().any(|p| [&p.from, &p.to].contains(&&format!("s{}", n.0))) => format!("s{}", n.0),
            Some(n) => {
                let own = node(n, q);
                if zone.pieces.iter().any(|p| p.from == own || p.to == own) { own } else {
                    zone.pieces.push(joined(Piece::Hold(self.volts(n), 0.01), "far", "0"));
                    "far".to_owned()
                }
            }
        };
        let at = node(net, q);
        let at = if zone.pieces.iter().any(|p| p.from == at || p.to == at) { at } else { zone.start.clone() };
        if catcher {
            let bends = Piece::Clamp { up: DIODE, down: (100.0, 1.0) };
            let (a, b) = if is_low { (&zone.start, &far_node) } else { (&far_node, &zone.start) };
            zone.pieces.push(joined(bends, a, b));
        }
        let holds = if coil.load == Load::Relay { RELAY_HOLDS } else { HOLDS };
        let mut text = "* A coil that is switched off\n".to_owned();
        write(&zone.pieces, &mut text);
        let _ = writeln!(
            text,
            "Lk {far_node} k {:e}\nRk k {start} {:e}\nCk {far_node} k2 {holds:e}\nRk2 k2 {start} 10\n\
             Vk open 0 PWL(0 -3 {OPENS:e} -3 {:e} 21)\nBk {at} {to} I=v({at},{to})*exp(-v(open))",
            henries,
            volts / amps,
            OPENS + TAKES,
            start = zone.start,
            to = if to == "0" { "0".to_owned() } else { to.clone() },
        );
        let text = if to == "0" { text.replace(&format!("v({at},0)"), &format!("v({at})")) } else { text };
        let across = if is_low { [at, to] } else { [to, at] };
        Case { text, seconds: OPENS + (4.0 * henries * amps / volts).clamp(2e-5, 0.1), across }
    }

    /// Diodes and the like at the switched net, and whether one of them is the wrong way round.
    fn catchers(&self, coil: &Coil, k: usize, is_low: bool) -> (Vec<(u32, f64)>, bool) {
        let view = &self.view;
        let [net, other] = [k, 1 - k].map(|k| view.net(coil.ends[k]));
        let mut by = Vec::new();
        let mut is_turned = false;
        for e in self.elements(net).map(|i| &self.bench.elements[i]) {
            if !matches!(e.does, Does::Diode(_)) || !matches!(view.part_kind(e.part), Kind::Diode | Kind::Protection) {
                continue;
            }
            by.push(e.part);
            // The anode comes first.
            let ends = [e.ends[0].net(view), e.ends[1].net(view)];
            let wrong = if is_low { [Some(other), Some(net)] } else { [Some(net), Some(other)] };
            is_turned |= ends == wrong && !matches!(e.does, Does::Diode(crate::Curve::Zener(_)));
        }
        by.extend(view.on(net).iter().map(|r| r.part).filter(|p| view.part_kind(*p) == Kind::Protection && !view.is_absent(*p)));
        by.sort_unstable();
        by.dedup();
        let mut by: Vec<(u32, f64)> = by.into_iter().map(|p| (p, apart(view, net, coil.part, p))).collect();
        by.sort_by(|a, b| a.1.total_cmp(&b.1));
        (by, is_turned)
    }

    fn kick(&self, coil: &Coil, found: &[Vec<Switch>; 2]) -> Result<Kick, Said> {
        let view = &self.view;
        // The end that is pulled down is the one that jumps up.
        let pick = |low: bool| (0..2).find_map(|k| Some((k, *found[k].iter().find(|s| s.is_low == low)?)));
        let Some((k, switch)) = pick(true).or_else(|| pick(false)) else {
            return Err(say!("what switches it isn't known, so look at its data sheet for the diode that it wants"));
        };
        let volts = {
            let own = coil.ends.map(|r| self.volts(view.net(r)));
            let rails = found.iter().flatten().filter_map(|s| match s.way {
                By::Transistor(end) => end.net(view).map(|n| self.volts(n)),
                By::Chip(_) => None,
            });
            // With a bridge both ends are signals, and its supply is what counts.
            let chip = view.pads(switch.part).filter(|&r| view.kind(r) == NetKind::Supply).map(|r| self.volts(view.net(r)));
            let best = own.into_iter().map(f64::abs).chain(rails.map(f64::abs)).fold(0.0, f64::max);
            if best > 0.5 { best } else { chip.fold(0.0, f64::max) }
        };
        if volts < 0.5 {
            return Err(say!("the voltage of its supply isn't known"));
        }
        let ohms = coil.ohms.unwrap_or(volts / MAGNET);
        let (amps, henries) = ((volts / ohms).min(coil.most), coil.time * ohms);
        let holds = if coil.load == Load::Relay { RELAY_HOLDS } else { HOLDS };
        let alone = volts + amps * (henries / holds).sqrt();
        let (by, is_turned) = self.catchers(coil, k, switch.is_low);
        let [net, other] = [k, 1 - k].map(|k| view.net(coil.ends[k]));
        let mut kick = Kick {
            part: coil.part, load: coil.load, pad: coil.ends[k], switch: switch.part, volts, amps, henries,
            is_guess: coil.is_guess, alone, peak: None, rated: 0.0, is_told: false, joules: 0.0,
            goes_on: henries * amps / volts * (1.0 / LETS_GO).ln(), by, fault: None, cure: None,
        };
        let (anode, cathode) = if switch.is_low { (net, other) } else { (other, net) };
        let catcher = |peak| Catcher { name: diode(amps, volts), anode, cathode, peak };
        let far = match switch.way {
            By::Chip(catch) => {
                let is_joined = |pin: usize| {
                    let to = view.net(view.by_number(switch.part)[pin]);
                    to != NetId::NONE && view.on(to).iter().any(|r| r.part != switch.part) && (to == other || self.volts(to) + 0.5 >= volts)
                };
                let is_caught = match catch {
                    Catch::Inside => true,
                    Catch::To(pin) => is_joined(pin) || !kick.by.is_empty(),
                    Catch::Outside => !kick.by.is_empty(),
                };
                if is_turned {
                    kick.fault = Some(KickFault::Backwards);
                } else if !is_caught {
                    kick.fault = Some(KickFault::Missing);
                    kick.peak = Some(alone);
                    kick.cure = Some(catcher(volts + 1.0));
                }
                return Ok(kick);
            }
            By::Transistor(far) => far,
        };
        let rated = view.made(switch.part).and_then(|m| m.0.volts);
        (kick.rated, kick.is_told) = (rated.unwrap_or(RATED), rated.is_some());
        if is_turned {
            kick.fault = Some(KickFault::Backwards);
            return Ok(kick);
        }
        let look = |catcher: bool| -> Result<(f64, f64, f64), Said> {
            let case = self.case(coil, k, [amps, henries], volts, switch.part, far, switch.is_low, catcher);
            let jump = case.run()?;
            let after = jump.times.iter().position(|t| *t > -TAKES).unwrap_or(0);
            let peak = jump.volts[after..].iter().copied().fold(0.0, f64::max);
            let start = jump.amps[after.saturating_sub(1)].max(1e-9);
            let end = (after..jump.times.len()).find(|&i| jump.amps[i] < LETS_GO * start).map_or(case.seconds, |i| jump.times[i]);
            // What goes through the switch from where it breaks through on.
            let mut joules = 0.0;
            let breaks = BREAKS * kick.rated;
            for i in after.max(1)..jump.times.len() {
                let through = super::circuit::through((breaks, 1.0), jump.volts[i]);
                if jump.volts[i] > breaks - 0.5 {
                    joules += through * jump.volts[i] * (jump.times[i] - jump.times[i - 1]);
                }
            }
            Ok((peak, joules, end))
        };
        let (peak, joules, goes_on) = look(false)?;
        (kick.peak, kick.joules, kick.goes_on) = (Some(peak), joules, goes_on);
        if peak > kick.rated {
            kick.fault = Some(if kick.by.is_empty() { KickFault::Missing } else { KickFault::TooHigh });
            let (better, ..) = look(true)?;
            kick.cure = (better < kick.rated).then(|| catcher(better));
        }
        Ok(kick)
    }

    fn found(&self) -> (Vec<Coil>, HashMap<u32, Fit>, Vec<Stepper>) {
        let view = &self.view;
        let parts: Vec<u32> = (0..view.roles.parts.len() as u32).filter(|p| !view.is_absent(*p)).collect();
        let wired: HashMap<u32, Fit> = parts.iter().filter_map(|&p| Some((p, fit(view, p)?))).collect();
        let steppers: Vec<Stepper> = parts.iter().filter_map(|&p| Stepper::find(view, &self.bench.elements, p)).collect();
        (coils(self, &wired, &steppers), wired, steppers)
    }
}

/// Pins of plugs that a transistor switches, where a coil may come, with nothing for its kick.
fn bare(ground: &Ground, coils: &[Coil]) -> Vec<Bare> {
    let view: &View = &ground.view;
    let mut out = Vec::new();
    for part in 0..view.roles.parts.len() as u32 {
        let is_known = coils.iter().any(|c| c.part == part);
        if view.part_kind(part) != Kind::Connector || is_known || !view.pads(part).any(|r| view.kind(r) == NetKind::Supply) {
            continue;
        }
        for pads in view.by_net(part, |r| view.kind(r) == NetKind::Signal) {
            let net = view.net(pads[0]);
            let found = switches(ground, &HashMap::new(), &[], net);
            // Only something that is switched to ground: a pair of transistors catches it by itself.
            let [Switch { part: switch, is_low: true, way: By::Transistor(_) }] = found[..] else { continue };
            let is_drain = ground.elements(net).map(|i| &ground.bench.elements[i]).any(|e| e.part == switch && e.ends[0].net(view) == Some(net));
            let others = view.on(net).iter().map(|r| view.part_kind(r.part));
            let is_caught = others.into_iter().any(|k| matches!(k, Kind::Diode | Kind::Protection | Kind::Led | Kind::Relay | Kind::Chip));
            if is_drain && !is_caught {
                out.push(Bare { pad: pads[0], switch });
            }
        }
    }
    out
}

impl Bench<'_> {
    /// Switches every coil off that is known. `rest`: the board at rest.
    pub fn kicks(&self, rest: &State) -> Kicks {
        let ground = Ground::new(self, rest);
        let (coils, wired, steppers) = ground.found();
        let view = &ground.view;
        let one = |coil: &Coil| {
            let found = coil.ends.map(|r| match view.kind(r) {
                NetKind::Signal => switches(&ground, &wired, &steppers, view.net(r)),
                _ => Vec::new(),
            });
            ground.kick(coil, &found)
        };
        let done: Vec<_> = coils.par_iter().map(|c| (c.part, one(c))).collect();
        let (mut all, mut left_out) = (Vec::new(), Vec::new());
        for (part, kick) in done {
            match kick {
                Ok(kick) => all.push(kick),
                Err(why) => left_out.push((part, why)),
            }
        }
        all.sort_by_key(|k: &Kick| (k.fault.is_none(), k.part));
        left_out.dedup();
        Kicks { all, bare: bare(&ground, &coils), left_out }
    }

    /// One of the kicks over time. None where the chip that switches leads the current on by itself.
    pub fn jump(&self, rest: &State, kick: &Kick) -> Result<Option<Jump>, Said> {
        self.case_of(rest, kick).map(|case| case.run()).transpose()
    }

    /// All kicks over time, at the same time, in the order of `all`.
    pub fn jumps(&self, rest: &State, kicks: &Kicks) -> Vec<Option<Jump>> {
        kicks.all.par_iter().map(|k| self.jump(rest, k).ok().flatten()).collect()
    }

    /// Its circuit as text that any SPICE simulator reads.
    pub fn kick_as_spice(&self, rest: &State, kick: &Kick) -> Option<String> {
        let case = self.case_of(rest, kick)?;
        let step = case.seconds / 500.0;
        Some(format!("{}.options rshunt=1e9 method=gear\n.tran {step:e} {:e} 0 {step:e}\n.end\n", case.text, case.seconds))
    }

    fn case_of(&self, rest: &State, kick: &Kick) -> Option<Case> {
        kick.peak?;
        let ground = Ground::new(self, rest);
        let (coils, wired, steppers) = ground.found();
        let coil = coils.iter().find(|c| c.ends.contains(&kick.pad) && c.part == kick.part)?;
        let k = coil.ends.iter().position(|r| *r == kick.pad)?;
        let found = switches(&ground, &wired, &steppers, ground.view.net(kick.pad));
        let own = found.iter().find(|s| s.part == kick.switch)?;
        let By::Transistor(far) = own.way else { return None };
        Some(ground.case(coil, k, [kick.amps, kick.henries], kick.volts, own.part, far, own.is_low, false))
    }
}

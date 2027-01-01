//! Sparks at plugs and buttons: what gets to the chips behind them, and which protection is missing, too
//! weak or too far away.
//!
//! Every pin that a hand or a cable can reach gets the gun of the standard ([`super::gun`]), with both signs.
//! What is joined to it becomes a small circuit ([`super::zone`]), and the pins of chips in it are compared
//! with what they bear ([`super::clamp`]). A cure is only told after it was tried in the same circuit.

use ecad_say::{Said, say};
use super::circuit::{Joined, Piece, joined, solve, write};
use super::clamp::{BACK, Bears, Gets, protection, usual_for};
use super::gun;
use super::zone::{Ground, Zone, apart, is_case, node};
use crate::view::View;
use crate::{Bench, State};
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind, PadRef};
use rayon::prelude::*;

/// How long is looked at, in seconds.
const LOOKS: f64 = 250e-9;
/// More than this nobody asks for, in kilovolts, and less isn't told apart.
pub const MOST: f64 = 30.0;
const LEAST: f64 = 0.25;
/// Devices for homes and offices are tested with this at metal, in kilovolts (EN 55035).
pub const USUAL: f64 = 4.0;
/// From this voltage on it is mains or the like, and other rules hold.
const HIGH: f64 = 60.0;
/// So many pins of a plug are looked at, at the edge and inside.
const PINS: [usize; 2] = [120, 40];
/// The way from the plug to a protection right beside it, and from there to ground, in henries.
const BESIDE: f64 = 1e-9;
/// Resistors that are tried in the line to a chip.
const IN_LINE: [f64; 5] = [10.0, 22.0, 47.0, 100.0, 330.0];
/// A protection that is moved has to help so much for being too far away.
const HELPS: f64 = 1.3;

/// Who gets to a pin.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Reach {
    /// A plug at the edge of the device, for cables and hands.
    Outside,
    /// A button or a switch. Mostly there is plastic between it and the finger.
    Finger,
    /// A plug that is usually inside of the device.
    Inside,
}

/// What is wrong at a pin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fails {
    /// Nothing leads the spark away.
    Missing,
    /// Something does, but the way to it is too long. It would hold right beside the plug.
    TooFar,
    /// What is there lets too much through.
    TooWeak,
}

/// What helps, as it was tried.
#[derive(Clone, PartialEq, Debug)]
pub struct Shield {
    /// The protection that belongs right beside the plug.
    pub moves: Option<u32>,
    /// One that has to be added there.
    pub is_new: bool,
    /// A resistor in the line, between the protection and the chip, in ohms.
    pub ohms: Option<f64>,
    /// What the pin then bears, in kilovolts.
    pub bears: f64,
}

/// A chip that a spark gets to.
#[derive(Clone, PartialEq, Debug)]
pub struct Hit {
    pub pad: PadRef,
    /// The highest voltage at it, and the strongest current into it.
    pub volts: f64,
    pub amps: f64,
    /// The highest voltage that it bears, if that is what hurts it. Else the current, for 100 ns.
    pub limit_volts: Option<f64>,
    pub limit_amps: Option<f64>,
    /// Whether somebody told that limit.
    pub is_told: bool,
    /// What gets to it, compared with what it bears. From 1 on it breaks.
    pub share: f64,
}

/// A protection on the way.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Near {
    pub part: u32,
    /// As the bird flies, in millimetres, and the coil of the copper to it and to ground, in henries.
    pub mm: f64,
    pub henries: f64,
}

/// A spark into one pin.
#[derive(Clone, PartialEq, Debug)]
pub struct Spark {
    pub pad: PadRef,
    pub net: NetId,
    pub reach: Reach,
    /// The strongest first. Those that get nearly nothing are left out.
    pub hits: Vec<Hit>,
    /// Protections at this net, the nearest first.
    pub guards: Vec<Near>,
    /// So many kilovolts it bears, at most [`MOST`].
    pub bears: f64,
    pub fails: Option<Fails>,
    pub shield: Option<Shield>,
    /// Whether some of the copper isn't laid yet.
    pub is_open: bool,
    /// Whether a spark from below ground is the worse one.
    pub is_minus: bool,
}

/// A spark over time, for a picture of it.
#[derive(Clone, PartialEq, Debug)]
pub struct Flash {
    pub times: Vec<f64>,
    /// The current out of the gun, and the one that the standard draws.
    pub gun: Vec<f64>,
    pub standard: Vec<f64>,
    /// The voltages where it goes in and at the chip that gets the most, and the current into that.
    pub entry: Vec<f64>,
    pub chip: Vec<f64>,
    pub amps: Vec<f64>,
}

/// All sparks of a board.
#[derive(Clone, PartialEq, Debug)]
pub struct Sparks {
    pub kilovolts: f64,
    /// Plugs at the edge first, and there the weakest first.
    pub all: Vec<Spark>,
    /// Pins at which nothing was looked at, and why.
    pub left_out: Vec<(PadRef, Said)>,
}

const OUTSIDE: [&str; 40] = [
    "USB", "HDMI", "RJ45", "RJ11", "RJ12", "RJ9", "8P8C", "6P6C", "ETHERNET", "JACK", "BARREL", "AUDIO", "DSUB", "D-SUB",
    "DB9", "DB25", "DE9", "BNC", "SMA_", "SMA-", "MICROSD", "MICRO_SD", "SD_", "SDCARD", "SIM", "CARD", "TERMINAL", "SCREW",
    "PHOENIX", "M8", "M12", "XLR", "RCA", "DIN_", "MINI-DIN", "DISPLAYPORT", "BANANA", "OBD", "VGA", "SPEAKON",
];

/// Who reaches a part, if anybody does.
fn reach(view: &View, part: u32) -> Option<Reach> {
    match view.part_kind(part) {
        Kind::Switch => Some(Reach::Finger),
        Kind::Connector => {
            let f = view.footprint(part);
            let text = format!("{} {}", f.lib_id, view.about(part)).to_uppercase();
            let is_outside = OUTSIDE.iter().any(|w| text.contains(w));
            Some(if is_outside { Reach::Outside } else { Reach::Inside })
        }
        _ => None,
    }
}

/// What came out at one voltage.
struct Shot {
    gets: Vec<Gets>,
    is_minus: bool,
}

impl Shot {
    fn worst(&self) -> f64 {
        self.gets.iter().map(|g| g.share).fold(0.0, f64::max)
    }
}

impl Zone {
    pub(crate) fn text(&self, volts: f64) -> String {
        let mut text = "* A spark into a pin, as in the test of IEC 61000-4-2\n".to_owned();
        write(&self.pieces, &mut text);
        gun::write(&self.start, volts, &mut text);
        text
    }

    fn shoot(&self, volts: f64) -> Result<Shot, Said> {
        let mut nodes: Vec<&str> = Vec::new();
        for v in &self.victims {
            nodes.extend([v.node.as_str(), v.bears.to()]);
        }
        let run = solve(&self.text(volts), LOOKS, &nodes, &[])?;
        let gets = self.victims.iter().zip(run.volts.chunks(2));
        let gets = gets.map(|(v, own)| v.bears.gets(&run, &own[0], &own[1])).collect();
        Ok(Shot { gets, is_minus: volts < 0.0 })
    }

    /// The worse of both signs.
    fn both(&self, kilovolts: f64) -> Result<Shot, Said> {
        let (a, b) = (self.shoot(kilovolts * 1e3)?, self.shoot(-kilovolts * 1e3)?);
        Ok(if a.worst() >= b.worst() { a } else { b })
    }

    /// The kilovolts at which the first chip breaks. `from`: what came out at a voltage.
    fn bears(&self, kilovolts: f64, from: &Shot) -> Result<f64, Said> {
        if self.victims.is_empty() || from.worst() <= 0.0 {
            return Ok(MOST);
        }
        let sign = if from.is_minus { -1e3 } else { 1e3 };
        let (mut low, mut high) = (LEAST, MOST);
        let (mut at, mut share) = (kilovolts, from.worst());
        for _ in 0..7 {
            if share < 1.0 { low = low.max(at) } else { high = high.min(at) }
            if high / low < 1.04 || at >= MOST && share < 1.0 || at <= LEAST && share >= 1.0 {
                break;
            }
            // What a chip gets grows faster than the voltage behind a protection, and as fast without one.
            let next = (at * share.max(1e-3).powf(-0.75)).clamp(LEAST, MOST);
            at = if next > low * 1.01 && next < high / 1.01 { next } else if next >= MOST && high >= MOST { MOST } else { (low * high).sqrt() };
            share = self.shoot(at * sign)?.worst();
        }
        Ok(if share < 1.0 { at.max(low) } else { low })
    }

    /// With a protection somewhere else: right beside the place where the spark goes in.
    fn moved(&self, piece: usize) -> Zone {
        let mut out = self.clone();
        out.pieces[piece].from = "near".to_owned();
        out.pieces.push(joined(Piece::Coil(BESIDE, 1e-3), &self.start, "near"));
        out
    }

    /// With a protection more, for a line of so many volts.
    fn guarded(&self, volts: f64) -> Zone {
        let mut out = self.clone();
        out.pieces.push(joined(Piece::Clamp { up: usual_for(volts), down: BACK }, "near", "0"));
        out.pieces.push(joined(Piece::Coil(BESIDE, 1e-3), &self.start, "near"));
        out
    }

    /// With a resistor in front of a chip.
    fn behind(&self, victim: usize, ohms: f64) -> Zone {
        let mut out = self.clone();
        let own = &self.victims[victim];
        // Everything of the chip hangs on its node together with the copper, which comes first.
        for p in out.pieces.iter_mut() {
            if matches!(p.piece, Piece::Coil(..)) {
                for end in [&mut p.from, &mut p.to] {
                    if *end == own.node {
                        *end = format!("{}r", own.node);
                    }
                }
            }
        }
        out.pieces.push(joined(Piece::Resistor(ohms), format!("{}r", own.node), &own.node));
        // Where a chip is all that is on the net, the spark goes in at its own node.
        if out.start == own.node {
            out.start = format!("{}r", own.node);
        }
        out
    }
}

impl Ground<'_, '_> {
    /// The coil from the place where a spark goes in to another part of the net, over everything between.
    fn henries(&self, pieces: &[Joined], from: &str, to: &str) -> f64 {
        // The current that one volt lets grow in each coil, by the usual elimination.
        let mut names: Vec<&str> = Vec::new();
        let mut links = Vec::new();
        let same_net = |name: &str| name.split('p').next() == from.split('p').next();
        for p in pieces {
            let Piece::Coil(henries, _) = p.piece else { continue };
            if !same_net(&p.from) || !same_net(&p.to) {
                continue;
            }
            let mut at = |name| names.iter().position(|n| *n == name).unwrap_or_else(|| {
                names.push(name);
                names.len() - 1
            });
            links.push((at(&*p.from), at(&*p.to), 1.0 / henries));
        }
        let find = |name| names.iter().position(|n| *n == name);
        let (Some(a), Some(b)) = (find(from), find(to)) else { return 0.0 };
        let n = names.len();
        let mut m = vec![vec![0.0; n + 1]; n];
        for (i, j, g) in links {
            m[i][i] += g;
            m[j][j] += g;
            m[i][j] -= g;
            m[j][i] -= g;
        }
        // The far end is ground.
        m[b] = vec![0.0; n + 1];
        m[b][b] = 1.0;
        m[a][n] = 1.0;
        for k in 0..n {
            let Some(best) = (k..n).max_by(|x, y| m[*x][k].abs().total_cmp(&m[*y][k].abs())) else { return 0.0 };
            m.swap(k, best);
            if m[k][k].abs() < 1e-9 {
                return 0.0;
            }
            let row = m[k].clone();
            for (i, other) in m.iter_mut().enumerate().filter(|(i, _)| *i != k) {
                let part = other[k] / row[k];
                if part != 0.0 && i != k {
                    other.iter_mut().zip(&row).for_each(|(x, y)| *x -= part * y);
                }
            }
        }
        m[a][n] / m[a][a]
    }

    fn spark(&self, pad: PadRef, reach: Reach, kilovolts: f64) -> Result<Spark, Said> {
        let view = &self.view;
        let net = view.net(pad);
        let zone = self.zone(pad.part, net);
        let shot = zone.both(kilovolts)?;
        let bears = zone.bears(kilovolts, &shot)?;
        let mut hits: Vec<Hit> = zone
            .victims
            .iter()
            .zip(&shot.gets)
            .map(|(v, g)| {
                let (limit_volts, limit_amps) = match &v.bears {
                    Bears::Current { amps, .. } => (None, Some(*amps)),
                    Bears::Voltage { volts, .. } => (Some(*volts), None),
                };
                Hit { pad: v.pad, volts: g.volts, amps: g.amps, limit_volts, limit_amps, is_told: v.bears.is_told(), share: g.share }
            })
            .collect();
        hits.sort_by(|a, b| b.share.total_cmp(&a.share));
        // What gets nearly nothing isn't worth a line, but the first one says that a chip is there.
        let least = hits.first().map_or(0.0, |h| h.share).min(0.01);
        hits.retain(|h| h.share >= least);
        let mut guards: Vec<Near> = zone
            .guards
            .iter()
            .filter(|g| g.net == net)
            .map(|g| Near {
                part: g.part,
                mm: apart(view, net, pad.part, g.part),
                henries: self.henries(&zone.pieces, &zone.start, &node(net, g.part)),
            })
            .collect();
        guards.sort_by(|a, b| a.henries.total_cmp(&b.henries));
        let worst = (0..zone.victims.len()).max_by(|a, b| shot.gets[*a].share.total_cmp(&shot.gets[*b].share));
        let (mut fails, mut shield) = (None, None);
        if let Some(worst) = worst.filter(|_| bears < kilovolts) {
            let try_out = |zone: &Zone| -> Result<f64, Said> { zone.bears(kilovolts, &zone.both(kilovolts)?) };
            let is_signal = view.roles.kind(net) != NetKind::Supply;
            let own = zone.guards.iter().find(|g| guards.first().is_some_and(|n| n.part == g.part) && g.net == net);
            let base = match own {
                Some(g) => (zone.moved(g.piece), Some(g.part), false),
                None => (zone.guarded(self.volts(net).abs()), None, true),
            };
            let better = try_out(&base.0)?;
            fails = Some(match own {
                None => Fails::Missing,
                Some(_) if better > HELPS * bears => Fails::TooFar,
                Some(_) => Fails::TooWeak,
            });
            // A resistor helps the chip, and only where little current flows.
            let mut tried = vec![(base.0.clone(), base.1, base.2, None)];
            if is_signal {
                let is_far = fails == Some(Fails::TooFar) || own.is_none();
                let start = if is_far { &base.0 } else { &zone };
                let (moves, is_new) = if is_far { (base.1, base.2) } else { (None, false) };
                for ohms in IN_LINE {
                    tried.push((start.behind(worst, ohms), moves, is_new, Some(ohms)));
                }
            }
            let mut best: Option<Shield> = None;
            for (i, (zone, moves, is_new, ohms)) in tried.into_iter().enumerate() {
                let bears = if i == 0 { better } else { try_out(&zone)? };
                if best.as_ref().is_none_or(|b| bears > 1.1 * b.bears) {
                    best = Some(Shield { moves, is_new, ohms, bears });
                }
                if bears >= kilovolts {
                    break;
                }
            }
            shield = best.filter(|b| b.bears > 1.1 * bears);
        }
        let is_open = self.wires(net, pad.part).is_open;
        Ok(Spark { pad, net, reach, hits, guards, bears, fails, shield, is_open, is_minus: shot.is_minus })
    }
}

impl<'a> Bench<'a> {
    /// Sends a spark into every pin that a hand or a cable reaches. `rest`: the board at rest.
    pub fn sparks(&self, rest: &State, kilovolts: f64) -> Sparks {
        let kilovolts = kilovolts.clamp(LEAST, MOST);
        let ground = Ground::new(self, rest);
        let view = &ground.view;
        let (mut entries, mut left_out) = (Vec::new(), Vec::new());
        for part in 0..view.roles.parts.len() as u32 {
            let Some(reach) = reach(view, part).filter(|_| !crate::is_module(view, part)).filter(|_| !view.is_absent(part) || view.is_entry(part)) else { continue };
            let nets = view.by_net(part, |r| !is_case(view, view.net(r)));
            let most = PINS[usize::from(reach == Reach::Inside)];
            for (i, pads) in nets.iter().enumerate() {
                let (pad, net) = (pads[0], view.net(pads[0]));
                if view.on(net).iter().all(|r| r.part == part) {
                    continue;
                }
                if ground.volts(net).abs() > HIGH {
                    left_out.push((pad, say!("has a high voltage, for which other tests hold")));
                } else if i >= most {
                    left_out.push((pad, say!("only the first {most} pins of a plug inside of a device are looked at")));
                } else {
                    entries.push((pad, reach));
                }
            }
        }
        // One pin of a net stands for all of the same part, but not for those of other plugs.
        let done: Vec<_> = entries.par_iter().map(|&(pad, reach)| (pad, ground.spark(pad, reach, kilovolts))).collect();
        let mut all = Vec::new();
        for (pad, one) in done {
            match one {
                Ok(spark) => all.push(spark),
                Err(why) => left_out.push((pad, say!("couldn't be worked out: {why}"))),
            }
        }
        all.sort_by(|a: &Spark, b| (a.reach, a.bears).partial_cmp(&(b.reach, b.bears)).unwrap_or(std::cmp::Ordering::Equal));
        Sparks { kilovolts, all, left_out }
    }

    /// One of the sparks over time.
    pub fn flash(&self, rest: &State, spark: &Spark, kilovolts: f64) -> Result<Flash, Said> {
        let zone = Ground::new(self, rest).zone(spark.pad.part, spark.net);
        let sign = if spark.is_minus { -1.0 } else { 1.0 };
        let victim = spark.hits.first().and_then(|h| zone.victims.iter().find(|v| v.pad == h.pad));
        let mut nodes = vec![zone.start.as_str()];
        nodes.extend(victim.iter().flat_map(|v| [v.node.as_str(), v.bears.to()]));
        let run = solve(&zone.text(sign * kilovolts * 1e3), LOOKS, &nodes, &["vgun"])?;
        let chip = run.volts.get(1).cloned().unwrap_or_default();
        let amps = victim.map(|v| chip.iter().zip(&run.volts[2]).map(|(a, b)| v.bears.amps(*a, *b)).collect());
        // The formula starts a little earlier than the switch of the gun is closed.
        let standard = run.times.iter().map(|t| sign * kilovolts * gun::standard(t - gun::STARTS)).collect();
        Ok(Flash { gun: run.amps[0].clone(), standard, entry: run.volts[0].clone(), chip, amps: amps.unwrap_or_default(), times: run.times })
    }

    /// Several sparks over time, at the same time. None where one can't be worked out.
    pub fn flashes(&self, rest: &State, sparks: &[&Spark], kilovolts: f64) -> Vec<Option<Flash>> {
        sparks.par_iter().map(|s| self.flash(rest, s, kilovolts).ok()).collect()
    }

    /// The circuit of a spark as text that any SPICE simulator reads.
    pub fn spark_as_spice(&self, rest: &State, spark: &Spark, kilovolts: f64) -> String {
        let zone = Ground::new(self, rest).zone(spark.pad.part, spark.net);
        let sign = if spark.is_minus { -1e3 } else { 1e3 };
        format!("{}.options rshunt=1e9 method=gear\n.tran 0.5n {LOOKS:e} 0 0.5n\n.end\n", zone.text(sign * kilovolts))
    }

    /// The voltage from which on a protection holds, and what it resists then.
    pub fn holds_from(&self, part: u32) -> (f64, f64) {
        protection(&self.view(), part).0
    }
}

//! A measurement of the real board beside the running one: what all nets do is remembered while it runs, then both are
//! laid over each other.

use ecad_say::{Name, Said, say};
use crate::live::Live;
use ecad_board::{Board, NetId};
use ecad_measured::beside::Compared;
use ecad_measured::line_up::{Simulated, moves, same_name};
use ecad_measured::why::Around;
use ecad_measured::shape::Shape;
use ecad_measured::{Curve, Measured, Unit};
use ecad_roles::{Kind, NetKind, Roles};
use std::time::{Duration, Instant};

/// So long the board runs at once, in seconds.
const PIECE: f64 = 2e-3;
/// A change is kept if it is more than this, in volts, or more than this part of all changes.
const LEAST: f64 = 5e-4;
const FINE: f64 = 1e-3;
/// So many points are kept in all.
const ROOM: usize = 30_000_000;
/// The board goes on for so much longer than was measured.
const SPARE: f64 = 1.15;

/// If nothing fits, it goes on by so much, and up to so much in all.
const MORE: f64 = 0.1;
const LATER: f64 = 3.0;
/// What is as alike as this lies right.
const FITS: f64 = 0.9;

/// How alike what moves is on average, from 0 to 1. A channel that fits nothing counts as nothing.
fn worth(laid: &Result<Laid, Said>, measured: &Measured) -> f64 {
    let Ok(laid) = laid else { return -1.0 };
    let all: Vec<f64> = laid.compared.rows.iter().filter_map(|r| r.alike).collect();
    // A steady voltage could be anywhere, so waiting longer finds it no better.
    let left = laid.compared.fit.left.iter().filter(|c| moves(&measured.channels[**c].curve)).count();
    match all.len() + left {
        0 => 1.0,
        n => all.iter().sum::<f64>() / n as f64,
    }
}

/// What one net did, without what says nothing.
#[derive(Default)]
struct Track {
    times: Vec<f64>,
    volts: Vec<f64>,
    held: Option<(f64, f64)>,
    range: Option<(f64, f64)>,
}

impl Track {
    fn add(&mut self, t: f64, v: f64) {
        let (low, high) = self.range.map_or((v, v), |r| (r.0.min(v), r.1.max(v)));
        self.range = Some((low, high));
        if self.volts.last().is_some_and(|last| (last - v).abs() < LEAST.max(FINE * (high - low))) {
            self.held = Some((t, v));
            return;
        }
        for (t, v) in self.held.take().into_iter().chain([(t, v)]) {
            self.times.push(t);
            self.volts.push(v);
        }
    }
}

/// Remembers what nets do.
pub struct Recorder {
    nets: Vec<NetId>,
    tracks: Vec<Track>,
}

/// A measurement on the board.
pub struct Laid {
    /// The net of each signal.
    pub nets: Vec<NetId>,
    pub signals: Vec<Simulated>,
    pub compared: Compared,
    /// The seconds of the board that were simulated, if that was less than wanted.
    pub short: Option<f64>,
}

impl Recorder {
    /// From now on. `told` are nets that somebody named, as nothing else counts if every channel has one.
    pub fn new(live: &mut Live, roles: &Roles, told: &[NetId], is_all_told: bool) -> Recorder {
        // What only one pad has leads nowhere, and ground says nothing.
        let leads = |n: &NetId| roles.nets[n.0 as usize].pads.len() > 1 && roles.kind(*n) != NetKind::Ground;
        let all = (0..roles.nets.len() as u32).map(NetId);
        let nets: Vec<NetId> = match is_all_told {
            true => told.to_vec(),
            false => all.filter(|n| told.contains(n) || leads(n) && live.volts(*n).is_some()).collect(),
        };
        live.watch(&nets);
        let tracks = nets.iter().map(|_| Track::default()).collect();
        Recorder { nets, tracks }
    }

    /// Takes over what was seen.
    pub fn take(&mut self, live: &mut Live) {
        let seen = live.seen();
        for (track, volts) in self.tracks.iter_mut().zip(&seen.volts) {
            seen.times.iter().zip(volts).filter(|(_, v)| v.is_finite()).for_each(|(t, v)| track.add(*t, *v));
        }
    }

    /// Runs the board for so many seconds. Gives false if it took too long, or got too much.
    pub fn run(&mut self, live: &mut Live, seconds: f64, until: Instant, progress: &mut dyn FnMut(f64) -> bool) -> Result<bool, Said> {
        let (from, end) = (live.time(), live.time() + seconds);
        while live.time() < end - 1e-9 {
            live.run(PIECE.min(end - live.time()))?;
            self.take(live);
            let room: usize = self.tracks.iter().map(|t| t.times.len()).sum();
            if Instant::now() > until || room > ROOM || !progress((live.time() - from) / seconds) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Goes on for as long as was measured, and lays the measurement over it. An instrument may have waited for something
    /// that the board does only later, so as long as nothing fits well the board goes on.
    #[allow(clippy::too_many_arguments)]
    pub fn compare(
        mut self, live: &mut Live, board: &Board, roles: &Roles, measured: &Measured, told: &[(usize, NetId)], patience: Duration,
        progress: &mut dyn FnMut(f64) -> bool,
    ) -> Result<Laid, Said> {
        let begun = Instant::now();
        let (from, to) = measured.span();
        let is_whole = self.run(live, SPARE * (to - from), begun + patience, &mut |part| progress(0.6 * part))?;
        let mut best = self.lay(board, roles, measured, told, (!is_whole).then(|| live.time()));
        let end = live.time() + LATER.max(3.0 * (to - from));
        let mut more = MORE.max(0.5 * (to - from));
        while is_whole && worth(&best, measured) < FITS && live.time() < end && begun.elapsed() < patience / 2 {
            if !self.run(live, more, begun + patience, &mut |part| progress(0.6 + 0.3 * part))? {
                break;
            }
            more *= 2.0;
            let new = self.lay(board, roles, measured, told, None);
            if worth(&new, measured) > worth(&best, measured) + 0.01 {
                best = new;
            }
        }
        best
    }

    /// Lays the measurement over what was remembered. `told` are channels with their nets.
    fn lay(&self, board: &Board, roles: &Roles, measured: &Measured, told: &[(usize, NetId)], short: Option<f64>) -> Result<Laid, Said> {
        let mut nets = Vec::new();
        let mut signals = Vec::new();
        for (net, track) in self.nets.iter().zip(&self.tracks) {
            let (mut times, mut volts) = (track.times.clone(), track.volts.clone());
            track.held.iter().for_each(|(t, v)| {
                times.push(*t);
                volts.push(*v);
            });
            if times.len() > 1 {
                nets.push(*net);
                signals.push(Simulated { name: board.nets[net.0 as usize].clone(), curve: Curve::of(times, &volts) });
            }
        }
        let place = |n: NetId| nets.iter().position(|own| *own == n);
        let told = told.iter().map(|(c, n)| {
            let none = || say!("Nothing is known about {} in the simulation.", Name(&board.nets[n.0 as usize]));
            Ok((*c, place(*n).ok_or_else(none)?))
        });
        let told = told.collect::<Result<Vec<_>, Said>>()?;
        let around = |i: usize| Around { pull: pull(roles, nets[i]) };
        let compared = Compared::of(measured, &signals, &told, &around)?;
        Ok(Laid { nets, signals, compared, short })
    }
}

/// The nets that the channels are called like, or that somebody named for them.
pub fn named(board: &Board, measured: &Measured, told: &[(String, String)]) -> Result<Vec<(usize, NetId)>, Said> {
    let net = |name: &str| {
        let is_it = |n: &String| !n.is_empty() && (n == name || n.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case(name)));
        board.nets.iter().position(is_it).map(|i| NetId(i as u32))
    };
    let mut out = Vec::new();
    for (channel, name) in told {
        let c = measured.channel(channel).ok_or_else(|| {
            let all: Vec<&str> = measured.channels.iter().map(|c| c.name.as_str()).collect();
            say!("The file has no channel {}, but {}.", Name(channel), Said::names(all, ", "))
        })?;
        out.push((c, net(name).ok_or_else(|| say!("There is no net {}.", Name(name)))?));
    }
    for (i, c) in measured.channels.iter().enumerate() {
        if out.iter().any(|o| o.0 == i) {
            continue;
        }
        let own = net(&c.name).or_else(|| board.nets.iter().position(|n| !n.is_empty() && same_name(&c.name, n)).map(|n| NetId(n as u32)));
        out.extend(own.map(|n| (i, n)));
    }
    Ok(out)
}

/// The voltages at the end of a measurement, for channels that stand still there.
pub fn steady(measured: &Measured, named: &[(usize, NetId)]) -> Result<Vec<(NetId, f64)>, Said> {
    named.iter().map(|&(c, net)| {
        let channel = &measured.channels[c];
        if channel.unit == Unit::Logic {
            return Err(say!("{} is only high or low, so its voltage is not known.", Name(&channel.name)));
        }
        // The last tenth, as a supply may just have come up before.
        let (from, to) = channel.curve.span();
        let shape = Shape::of(&channel.curve, to - 0.1 * (to - from), to);
        Ok((net, shape.mean))
    }).collect()
}

/// The resistor that pulls a net up to a supply, if it is the only one.
fn pull(roles: &Roles, net: NetId) -> Option<(String, f64)> {
    let mut all = roles.nets[net.0 as usize].pads.iter().filter_map(|p| {
        let part = &roles.parts[p.part as usize];
        let is_one = part.kind == Kind::Resistor && part.pads.len() == 2;
        let other = part.pads.iter().find(|o| o.net != net).filter(|_| is_one)?;
        (roles.kind(other.net) == NetKind::Supply).then_some((part.reference.clone(), part.value?))
    });
    all.next().filter(|_| all.next().is_none())
}

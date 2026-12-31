//! What blinks and swings by itself: the board runs for a few seconds, without programs in its processors.

use ecad_bench::{Bench, Live, Settings, Story, Work, all_pins};
use ecad_board::{Board, NetId};
use ecad_intent::Intent;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_schematic::Design;
use std::sync::atomic::{AtomicBool, Ordering};

/// A net that goes up and down all the time.
#[derive(Clone, PartialEq, Debug)]
pub struct Beat {
    pub net: NetId,
    pub hertz: f64,
    pub low: f64,
    pub high: f64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Shine {
    pub part: u32,
    /// While it is on.
    pub amps: f64,
    /// How often a second it goes on, if an eye can follow.
    pub blinks: Option<f64>,
}

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Pace {
    pub beats: Vec<Beat>,
    pub shines: Vec<Shine>,
}

/// Until nothing starts any more, then to see what moves, and then to count, in seconds on the board.
const SETTLES: f64 = 1.0;
const LOOKS: f64 = 1.0;
const COUNTS: f64 = 4.0;
/// A light is looked at so often, and from this rate on it only looks dimmed.
const PIECE: f64 = 0.004;
pub(crate) const STEADY: f64 = 25.0;
/// So many steps of the simulator are enough. It goes by steps and not by time, so that each run ends at the same one.
const ROUNDS: usize = 60_000;
/// As many as it should be at once. A board that swings a million times a second takes many in a short time.
const AT_ONCE: usize = 1_000;
/// The first piece, in seconds.
const FIRST: f64 = 1e-5;
/// A net that moves by less than this stands still, in volts, and a light with less is dark, in amperes.
const MOVES: f64 = 0.05;
const DARK: f64 = 2e-6;

/// Counts how often something goes up, between two levels so that a ripple isn't counted.
#[derive(Clone)]
struct Count {
    low: f64,
    high: f64,
    is_up: bool,
    first: f64,
    last: f64,
    rises: usize,
    before: Option<(f64, f64)>,
}

impl Count {
    fn new(low: f64, high: f64) -> Count {
        // What is up at the start has not risen.
        Count { low, high, is_up: true, first: 0.0, last: 0.0, rises: 0, before: None }
    }

    fn see(&mut self, t: f64, v: f64) {
        let level = self.low + 0.6 * (self.high - self.low);
        if self.is_up {
            self.is_up = v > self.low + 0.4 * (self.high - self.low);
        } else if v > level {
            self.is_up = true;
            // Between two steps, as those are of any length.
            let at = match self.before {
                Some((s, w)) if v > w => s + (t - s) * ((level - w) / (v - w)).clamp(0.0, 1.0),
                _ => t,
            };
            if self.rises == 0 {
                self.first = at;
            }
            (self.last, self.rises) = (at, self.rises + 1);
        }
        self.before = Some((t, v));
    }

    fn hertz(&self) -> Option<f64> {
        (self.rises > 1).then(|| (self.rises - 1) as f64 / (self.last - self.first))
    }
}

/// Lets the board run for so many seconds or steps, and looks at it after each piece. `false` if it was stopped.
fn stretch(live: &mut Live, seconds: f64, stop: &AtomicBool, mut each: impl FnMut(&mut Live)) -> Result<bool, String> {
    let (end, last) = (live.time() + seconds, live.rounds() + ROUNDS);
    let mut piece = FIRST;
    while live.time() < end && live.rounds() < last {
        if stop.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let before = live.rounds();
        live.run(piece.min(end - live.time()).max(1e-9))?;
        let taken = live.rounds() - before;
        each(live);
        piece = if taken > AT_ONCE { 0.5 * piece } else { (2.0 * piece).min(PIECE) };
    }
    Ok(true)
}

impl Pace {
    /// `None` if somebody sets `stop` meanwhile.
    pub(crate) fn of(
        board: &Board,
        design: Option<&Design>,
        settings: &Settings,
        story: Option<&Story>,
        stop: &AtomicBool,
    ) -> Option<Result<Pace, String>> {
        let roles = Roles::with_pins(board, &Drawn::default(), &all_pins(board, design));
        let intent = Intent::of(board, &roles, &Rules::load(board, &NoShapes));
        let bench = Bench::new(board, &roles, &intent, settings);
        let begin = || {
            let (rest, most) = (bench.run(Work::Normal)?, bench.run(Work::Most)?);
            bench.live(&rest, &most, story)
        };
        let mut live: Live = match begin() {
            Ok(live) => live,
            Err(why) => return Some(Err(why)),
        };
        let nets = (0..board.nets.len() as u32).map(NetId);
        // What only one pad has leads nowhere.
        let nets = nets.filter(|n| roles.nets[n.0 as usize].pads.len() > 1 && live.volts(*n).is_some()).collect();
        Pace::watch(&mut live, nets, stop).transpose()
    }

    fn watch(live: &mut Live, nets: Vec<NetId>, stop: &AtomicBool) -> Result<Option<Pace>, String> {
        if !stretch(live, SETTLES, stop, |_| {})? {
            return Ok(None);
        }
        let mut ranges = vec![(f64::INFINITY, f64::NEG_INFINITY); nets.len()];
        let mut bright = vec![0.0f64; live.lights().len()];
        live.watch(&nets);
        let mut look = |live: &mut Live| {
            for ((low, high), volts) in ranges.iter_mut().zip(live.seen().volts) {
                (*low, *high) = volts.iter().fold((*low, *high), |(l, h), &v| (l.min(v), h.max(v)));
            }
        };
        if !stretch(live, LOOKS, stop, &mut look)? {
            return Ok(None);
        }
        // What is slower than that moves later, and is seen by where it was.
        let moving: Vec<usize> = (0..nets.len()).filter(|&i| ranges[i].1 - ranges[i].0 > MOVES).collect();
        let watched: Vec<NetId> = moving.iter().map(|&i| nets[i]).collect();
        let mut counts: Vec<Count> = moving.iter().map(|&i| Count::new(ranges[i].0, ranges[i].1)).collect();
        live.watch(&watched);
        let mut lit: Vec<Vec<(f64, f64)>> = vec![Vec::new(); live.lights().len()];
        let count = |live: &mut Live| {
            let seen = live.seen();
            for (count, volts) in counts.iter_mut().zip(&seen.volts) {
                seen.times.iter().zip(volts).for_each(|(&t, &v)| count.see(t, v));
            }
            for ((own, most), light) in lit.iter_mut().zip(&mut bright).zip(live.lights()) {
                own.push((live.time(), light.amps));
                *most = most.max(light.peak);
            }
        };
        if !stretch(live, COUNTS, stop, count)? {
            return Ok(None);
        }
        let beat = |(&net, c): (&NetId, &Count)| Some(Beat { net, hertz: c.hertz()?, low: c.low, high: c.high });
        let beats = watched.iter().zip(&counts).filter_map(beat).collect();
        let shine = |((own, &most), light): ((&Vec<(f64, f64)>, &f64), &ecad_bench::Light)| {
            let mut count = Count::new(0.0, own.iter().map(|o| o.1).fold(0.0, f64::max));
            own.iter().for_each(|&(t, a)| count.see(t, a));
            let blinks = count.hertz().filter(|h| *h < STEADY);
            Shine { part: light.part, amps: most, blinks }
        };
        let shines = lit.iter().zip(&bright).zip(live.lights()).map(shine).filter(|s| s.amps > DARK).collect();
        Ok(Some(Pace { beats, shines }))
    }
}

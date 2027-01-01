//! Watching a running board until it is clear what it takes all day.

use super::tally::Count;
use super::{Doing, Host, Live};
use ecad_say::{Said, code, say};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const DAY: f64 = 86400.0;

/// How a board is watched.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Looks {
    /// Its program runs at least so long, by its own clock.
    pub seconds: f64,
    /// And no longer than this by the clock of whoever waits.
    pub patience: Duration,
}

impl Default for Looks {
    fn default() -> Looks {
        Looks { seconds: 10.0, patience: Duration::from_secs(20) }
    }
}

/// How the program sleeps.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rhythm {
    /// It wakes by itself, one round after the other: how many were seen, and how long one takes.
    Rounds(usize, f64),
    /// Nothing wakes it within a day, but maybe a person or something outside.
    Forever,
    /// It never sleeps.
    Never,
    /// No processor runs a program.
    Plain,
}

/// What was seen.
#[derive(Clone, Debug)]
pub struct Seen {
    /// What is wrong with programs, or isn't simulated of them.
    pub(crate) lacks: Vec<(u32, Said)>,
    pub rhythm: Rhythm,
    pub(crate) count: Count,
    /// Everything until it slept for the first time.
    pub(crate) start: Option<Count>,
    pub(crate) ends: Vec<Vec<usize>>,
    pub(crate) names: Vec<String>,
    pub(crate) places: Vec<usize>,
    pub(crate) rails: HashSet<usize>,
    pub(crate) pins: HashMap<usize, u32>,
}

impl Live {
    /// Runs the board until it is clear what it does all day. `tell` hears how many seconds of the board have passed and
    /// can stop it.
    pub fn watch_drain(&mut self, looks: Looks, tell: &mut dyn FnMut(f64) -> bool) -> Result<Seen, Said> {
        /// The pieces in which it runs.
        const PIECE: f64 = 0.05;
        /// So many rounds are enough.
        const ENOUGH: usize = 3;
        /// Whoever hasn't slept until then doesn't seem to.
        const AWAKE: f64 = 10.0;
        self.host.count();
        let clock = Instant::now();
        let has_program = self.processors().iter().any(|p| p.does != Doing::Nothing);
        let rhythm = loop {
            self.run(PIECE)?;
            let is_forever = self.host.leap(DAY).is_infinite();
            let Host { circuit, world, tally } = &mut self.host;
            let Some(tally) = tally.as_mut() else { return Err(say!("it isn't counted")) };
            let seconds = tally.count.all_seconds();
            if !tell(seconds) {
                return Err(code("stopped").into());
            }
            if is_forever {
                break Rhythm::Forever;
            }
            if tally.early.is_none() && seconds >= 1.0 {
                let all = tally.all(circuit, &mut world.brains);
                tally.early = Some(all);
            }
            let is_late = clock.elapsed() >= looks.patience;
            // One that hangs on another supply never starts here.
            let is_dark = seconds >= 3.0 && world.brains.iter().filter(|b| b.run.is_some()).all(|b| b.is_held());
            if !has_program && seconds >= 2.0 || is_dark {
                break Rhythm::Plain;
            }
            let rounds = tally.falls.saturating_sub(1);
            if let (Some(first), Some(last)) = (&tally.first, &tally.last) {
                let window = last.all_seconds() - first.all_seconds();
                if rounds >= 1 && (is_late || rounds >= ENOUGH && window >= looks.seconds) {
                    break Rhythm::Rounds(rounds, window / rounds as f64);
                }
            }
            let is_awake = tally.falls == 0 && seconds >= AWAKE.max(looks.seconds);
            if is_awake || seconds > 1.5 && tally.falls == 0 && clock.elapsed() >= looks.patience {
                break Rhythm::Never;
            }
            // Something keeps it from being leapt over, and it sleeps for long.
            if tally.falls > 0 && clock.elapsed() >= 3 * looks.patience {
                break Rhythm::Forever;
            }
        };
        self.all_seen(rhythm)
    }

    fn all_seen(&mut self, rhythm: Rhythm) -> Result<Seen, Said> {
        let Host { circuit, world, tally } = &mut self.host;
        let tally = tally.as_mut().ok_or_else(|| say!("it isn't counted"))?;
        let all = tally.all(circuit, &mut world.brains);
        let count = match rhythm {
            Rhythm::Rounds(..) => tally.last.as_ref().zip(tally.first.as_ref()).map(|(last, first)| last.since(first)),
            Rhythm::Forever => tally.last.as_ref().map(|last| all.since(last)),
            _ => tally.early.as_ref().map(|early| all.since(early)),
        };
        let mut pins: HashMap<usize, u32> = HashMap::new();
        for brain in &world.brains {
            for joint in &brain.joints {
                pins.extend([joint.output, joint.pull].into_iter().chain(joint.pull_down).map(|o| (o, brain.part)));
            }
        }
        for device in &world.devices {
            pins.extend(device.outputs.iter().chain(&device.pulls).flatten().map(|o| (*o, device.part)));
        }
        pins.extend(self.free.iter().map(|f| (f.output, f.pad.part)));
        let rails = self.nets.iter().zip(&self.supplies).filter(|n| *n.1).filter_map(|n| *n.0).collect();
        // What a program uses that isn't there takes nothing here, and one that went wrong tells nothing of its days.
        let mut lacks: Vec<(u32, Said)> = Vec::new();
        for brain in world.brains.iter().filter(|b| b.run.is_some()) {
            let says = match brain.trouble() {
                Some(why) => say!("its program went wrong: {why}"),
                None if brain.is_held() => say!("it gets nothing or too little from this battery, or is held in reset, so its program never ran"),
                None if brain.is_other() => say!("it runs what its maker put in, as its pin BOOT0 is high, and not the program"),
                None if brain.waits() => say!("it waits for a new program, as {} was low when it started", brain.chip.button()),
                None => {
                    let all = brain.misses();
                    if all.is_empty() {
                        continue;
                    }
                    say!("its program uses {}, which isn't simulated. What that takes is missing here", Said::join(all.into_iter().map(Said::known), ", "))
                }
            };
            lacks.push((brain.part, says));
        }
        Ok(Seen {
            lacks,
            rhythm,
            count: count.unwrap_or(all),
            start: tally.first.clone(),
            ends: (0..circuit.count()).map(|e| circuit.ends(e).to_vec()).collect(),
            names: (0..circuit.count()).map(|e| circuit.name(e).to_owned()).collect(),
            places: tally.places.clone(),
            rails,
            pins,
        })
    }
}


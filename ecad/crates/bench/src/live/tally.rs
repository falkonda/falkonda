//! Counts the charge that goes through every element of the circuit while a board runs, apart for the time
//! in which its processors are awake and for that in which all of them sleep. It is where
//! [`crate::drain`] gets its numbers from.

use super::brain::Brain;
use ecad_mcu::{Phase, Spent};
use ecad_sim::Live as Circuit;

/// The place in all counts for what a processor is at.
pub(crate) fn way(phase: Phase) -> usize {
    match phase {
        Phase::Naps => 1,
        Phase::Sleeps => 2,
        _ => 0,
    }
}

/// So many of them there are.
pub(crate) const WAYS: usize = 3;

/// All that was counted up to a moment.
#[derive(Clone, PartialEq, Default, Debug)]
pub(crate) struct Count {
    /// Seconds awake, in light sleep and in deep sleep.
    pub seconds: [f64; WAYS],
    /// Ampere seconds into every terminal of every element, one after the other, apart for the same three.
    pub charge: [Vec<f64>; WAYS],
    /// Volt seconds of every node.
    pub volts: [Vec<f64>; WAYS],
    /// What each processor took by what it was at, in amperes as its supply gave them.
    pub brains: Vec<(u32, Spent)>,
}

impl Count {
    /// What came since an earlier moment.
    pub fn since(&self, before: &Count) -> Count {
        let less = |a: &[Vec<f64>; WAYS], b: &[Vec<f64>; WAYS]| {
            std::array::from_fn(|k| a[k].iter().zip(&b[k]).map(|(a, b)| a - b).collect())
        };
        let brain = |(part, spent): &(u32, Spent)| {
            let old = before.brains.iter().find(|b| b.0 == *part).map_or_else(Spent::default, |b| b.1);
            (*part, spent.since(&old))
        };
        Count {
            seconds: std::array::from_fn(|k| self.seconds[k] - before.seconds[k]),
            charge: less(&self.charge, &before.charge),
            volts: less(&self.volts, &before.volts),
            brains: self.brains.iter().map(brain).collect(),
        }
    }

    pub fn all_seconds(&self) -> f64 {
        self.seconds.iter().sum()
    }
}

/// Counts while the board runs.
#[derive(Clone, Debug)]
pub(crate) struct Tally {
    pub count: Count,
    /// How it stood when all processors fell asleep for the first and for the last time, and how often they did.
    pub first: Option<Count>,
    pub last: Option<Count>,
    pub falls: usize,
    /// What the processors fell into then. Another kind of sleep belongs to the same round.
    kind: Vec<Phase>,
    /// How it stood a while after the start, for those that never sleep.
    pub early: Option<Count>,
    /// Whether all of them sleep now, and since when by the clock of the circuit.
    pub is_quiet: bool,
    way: usize,
    since: f64,
    at: f64,
    /// The currents and voltages of the last step.
    now: Vec<f64>,
    then: Vec<f64>,
    /// Where the terminals of each element begin.
    pub places: Vec<usize>,
}

impl Tally {
    pub fn new(circuit: &Circuit, brains: &mut [Brain]) -> Tally {
        let mut places = vec![0];
        for e in 0..circuit.count() {
            places.push(places[e] + circuit.ends(e).len());
        }
        let ends = *places.last().unwrap_or(&0);
        let nodes = circuit.all_volts().len();
        let mut count = Count { charge: std::array::from_fn(|_| vec![0.0; ends]), volts: std::array::from_fn(|_| vec![0.0; nodes]), ..Count::default() };
        count.brains = spent(circuit, brains);
        let time = circuit.time();
        Tally { count, first: None, last: None, falls: 0, kind: Vec::new(), early: None, is_quiet: false, way: 0, since: time, at: time, now: vec![0.0; ends], then: Vec::new(), places }
    }

    /// After a step of the circuit.
    pub fn follow(&mut self, circuit: &Circuit) {
        let seconds = circuit.time() - self.at;
        self.at = circuit.time();
        for e in 0..self.places.len() - 1 {
            for (k, amps) in self.now[self.places[e]..self.places[e + 1]].iter_mut().enumerate() {
                *amps = circuit.amps(e, k);
            }
        }
        self.add(circuit, seconds);
    }

    /// So many seconds more, all of them like the last step.
    fn add(&mut self, circuit: &Circuit, seconds: f64) {
        let k = self.way;
        self.count.seconds[k] += seconds;
        self.count.charge[k].iter_mut().zip(&self.now).for_each(|(sum, amps)| *sum += amps * seconds);
        self.count.volts[k].iter_mut().zip(circuit.all_volts()).for_each(|(sum, volts)| *sum += volts * seconds);
    }

    /// Whether the board has come to rest since its processors sleep: nothing has changed since this was asked last.
    pub fn is_steady(&mut self) -> bool {
        let sum = |all: &[f64]| all.iter().map(|a| a.abs()).sum::<f64>();
        let is_same = self.then.len() == self.now.len() && {
            let off: f64 = self.then.iter().zip(&self.now).map(|(a, b)| (a - b).abs()).sum();
            off <= 0.01 * sum(&self.now) + 1e-7
        };
        self.then.clone_from(&self.now);
        is_same && self.is_quiet && self.at - self.since > 0.05
    }

    /// Time that nobody has worked out passes like the last step.
    pub fn leap(&mut self, circuit: &Circuit, seconds: f64) {
        self.add(circuit, seconds);
    }

    /// Both sides of the board are at the same moment.
    pub fn meet(&mut self, circuit: &Circuit, brains: &mut [Brain]) {
        let mut runs = brains.iter_mut().filter(|b| b.run.is_some()).peekable();
        let is_quiet = runs.peek().is_some() && runs.all(Brain::is_quiet);
        if is_quiet == self.is_quiet {
            return;
        }
        self.is_quiet = is_quiet;
        self.way = 0;
        self.since = circuit.time();
        if is_quiet {
            self.count.brains = spent(circuit, brains);
            let kind: Vec<Phase> = brains.iter_mut().filter_map(|b| Some(b.core.as_mut()?.phase())).collect();
            // The one that sleeps the lightest tells.
            self.way = kind.iter().map(|p| way(*p)).filter(|w| *w > 0).min().unwrap_or(1);
            if self.first.is_none() {
                self.first = Some(self.count.clone());
                self.kind.clone_from(&kind);
            }
            if kind == self.kind {
                self.falls += 1;
                self.last = Some(self.count.clone());
            }
        }
    }

    /// All up to now.
    pub fn all(&mut self, circuit: &Circuit, brains: &mut [Brain]) -> Count {
        self.count.brains = spent(circuit, brains);
        self.count.clone()
    }
}

fn spent(circuit: &Circuit, brains: &mut [Brain]) -> Vec<(u32, Spent)> {
    let volts = |b: &Brain| b.load.as_ref().map_or(0.0, |l| circuit.volts(l.supply) - circuit.volts(l.ground));
    brains.iter_mut().filter_map(|b| Some((b.part, b.spent(volts(b))?))).collect()
}

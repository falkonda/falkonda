//! Pins of chips that send to each other over a network of lines.
//!
//! The network is linear and known by its frequencies, the pins are not linear and know only time. So the network
//! becomes what it answers to a short push at each pin, and time is followed step by step: the pins push, and all
//! that they pushed before comes back. What the silicon holds is worked out exactly, as it is the quickest of all.

use ecad_say::word;
use crate::buffer::Buffer;
use ecad_wave::{Branch, Complex, GROUND, Network, Node, Port};
use std::f64::consts::{PI, TAU};

/// A resistor at each pin while the network is measured, so that nothing goes to and fro for ever. It is taken off again.
const HELD: f64 = 50.0;
/// Of a usual line, which the silicon sees beside that.
const LINE: f64 = 50.0;
/// A pin that holds nothing would have no first moment.
const LEAST: f64 = 0.05e-12;
/// From this part of the highest frequency on it is faded out.
const FADES: f64 = 0.6;
const ROUNDS: usize = 60;

/// A pin in the network, with what its silicon holds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Seat {
    pub at: Node,
    pub farads: f64,
    /// Whether the network has these farads already.
    pub is_in: bool,
}

/// What a pin does. One that sends no edges stays as it starts, and one that listens has nothing to say.
#[derive(Clone, Debug)]
pub struct Play<'a> {
    pub buffer: &'a Buffer,
    pub starts_high: bool,
    /// Seconds, and whether it goes up.
    pub changes: Vec<(f64, bool)>,
}

impl<'a> Play<'a> {
    pub fn quiet(buffer: &'a Buffer) -> Play<'a> {
        Play { buffer, starts_high: false, changes: Vec::new() }
    }

    fn on(&self, seconds: f64) -> [f64; 2] {
        // A pin that lets go of its line has neither half on.
        if !self.buffer.sends() {
            return [0.0; 2];
        }
        self.buffer.on(self.starts_high, &self.changes, seconds)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// The network can't be solved.
    Network,
    /// The pins find no voltage that suits all.
    NoRest,
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Fault::Network => word!("the network can't be worked out"),
            Fault::NoRest => word!("the pins find no voltage that suits all of them"),
        })
    }
}

impl std::error::Error for Fault {}

/// A network with pins at it, ready to be played on.
#[derive(Clone, Debug)]
pub struct Meeting {
    /// Seconds from step to step.
    pub every: f64,
    pub steps: usize,
    seats: usize,
    /// What the silicon of each seat does by itself: how much is left after a step, and what the push at the start
    /// and at the end of a step add.
    own: Vec<[f64; 3]>,
    /// The rest: volts at one seat for the amperes at another one, so many steps ago. By seat, seat and step.
    rest: Vec<Vec<f64>>,
    /// After a long time, as long as nothing on the way holds direct current back, and what really is.
    settled: Vec<f64>,
    direct: Vec<f64>,
    /// Volts at each seat from the currents that are fed in.
    lifted: Vec<f64>,
}

impl Meeting {
    /// `steps` is how many are followed, `highest` the frequency up to which the network is looked at.
    pub fn new(network: &Network, seats: &[Seat], every: f64, steps: usize, highest: f64) -> Result<Meeting, Fault> {
        Meeting::fed(network, seats, &[], every, steps, highest)
    }

    /// The same with direct current that flows into the network at some points, in amperes: a resistor to a supply is
    /// one to ground and such a current.
    pub fn fed(network: &Network, seats: &[Seat], feeds: &[(Node, f64)], every: f64, steps: usize, highest: f64) -> Result<Meeting, Fault> {
        let steps = steps.next_power_of_two();
        let n = seats.len();
        let mut network = network.clone();
        let farads: Vec<f64> = seats.iter().map(|s| s.farads.max(LEAST)).collect();
        for (s, &c) in seats.iter().zip(&farads) {
            let more = if s.is_in { c - s.farads } else { c };
            if more > 0.0 {
                network.branch(Branch::capacitor(more), s.at, GROUND);
            }
        }
        let ports: Vec<Port> = seats.iter().map(|s| Port::new(s.at, HELD)).collect();
        let step = 1.0 / (every * steps as f64);
        let count = ((highest / step).ceil() as usize).clamp(2, steps / 2 - 1);
        let hertz: Vec<f64> = (0..=count).map(|i| i as f64 * step).collect();
        let one = |s: &mut ecad_wave::Solved| -> Vec<Complex> {
            let mut out = Vec::with_capacity(n * n + n);
            for from in seats {
                let volts = s.fed(&[(from.at, 1.0)]);
                out.extend(seats.iter().map(|to| volts[to.at]));
            }
            if !feeds.is_empty() {
                let volts = s.fed(feeds);
                out.extend(seats.iter().map(|to| volts[to.at]));
            }
            out
        };
        // By frequency, then from, then to.
        let mut all = network.with(&ports).each(&hertz, one).map_err(|_| Fault::Network)?;
        let direct: Vec<f64> = (0..n * n).map(|k| all[0][k % n * n + k / n].re).collect();
        let lifted = (0..n).map(|k| all[0].get(n * n + k).map_or(0.0, |v| v.re)).collect();
        for k in 0..n * n {
            // Something holds direct current back: codes see to it that it does not matter.
            let (now, next) = (all[0][k], all[1][k]);
            if (now - next).magnitude() > 0.3 * now.magnitude().max(next.magnitude()) {
                all[0][k] = Complex::from(next.magnitude().copysign(next.re));
            }
        }
        let settled = (0..n * n).map(|k| all[0][k % n * n + k / n].re).collect();
        let beside = 1.0 / (1.0 / HELD + 1.0 / LINE);
        let fade = |f: f64| {
            let place = (f / highest - FADES) / (1.0 - FADES);
            if place <= 0.0 { 1.0 } else { 0.5 + 0.5 * (PI * place.min(1.0)).cos() }
        };
        let mut rest = Vec::with_capacity(n * n);
        for to in 0..n {
            for from in 0..n {
                let mut values = vec![Complex::from(0.0); steps];
                for (i, &f) in hertz.iter().enumerate() {
                    let mut value = all[i][from * n + to];
                    if from == to {
                        let turn = Complex::new(1.0, TAU * f * beside * farads[to]);
                        value = value - Complex::from(beside) / turn;
                    }
                    value = value * Complex::from(fade(f) / steps as f64);
                    values[i] = value;
                    if i > 0 {
                        values[steps - i] = Complex::new(value.re, -value.im);
                    }
                }
                ecad_wave::time::transform(&mut values);
                let mut own: Vec<f64> = values.into_iter().map(|v| v.re).collect();
                // What the end of the frequencies spreads to before the push belongs to its moment.
                let spread = ((2.0 / (highest * every)).ceil() as usize).min(steps / 8);
                let before: f64 = own[steps - spread..].iter().sum();
                own[steps - spread..].fill(0.0);
                own[0] += before;
                rest.push(own);
            }
        }
        let own = farads.iter().map(|&c| {
            let time = beside * c;
            let (x, left) = (every / time, (-every / time).exp());
            // Exact for a push that goes in a straight line from step to step.
            let whole = beside * (1.0 - left);
            let end = beside * (1.0 - (1.0 - left) / x);
            [left, whole - end, end]
        });
        Ok(Meeting { every, steps, seats: n, own: own.collect(), rest, settled, direct, lifted })
    }

    /// The volts at each seat, step by step. All were at rest for long before the start.
    pub fn play(&self, plays: &[Play]) -> Result<Vec<Vec<f64>>, Fault> {
        let n = self.seats;
        assert!(plays.len() == n, "a pin for each seat");
        // Where direct current is held back, the line hangs around the middle of what is sent.
        let is_held = self.direct != self.settled;
        let rest_on: Vec<[f64; 2]> = plays.iter().map(|p| p.on(f64::NEG_INFINITY)).collect();
        let middle: Vec<[f64; 2]> = plays
            .iter()
            .zip(&rest_on)
            .map(|(p, on)| if is_held && p.buffer.sends() && !p.changes.is_empty() { [0.5; 2] } else { *on })
            .collect();
        let anchor = self.at_rest(plays, &middle, &self.direct, &self.lifted)?;
        let push = |k: usize, volts: f64, on: [f64; 2]| {
            let (amps, siemens) = plays[k].buffer.amps(volts, on);
            (volts / HELD - amps, 1.0 / HELD - siemens)
        };
        // The line that all steps move along: volts for pushes, through the anchor.
        let pushed: Vec<f64> = (0..n).map(|k| push(k, anchor[k], middle[k]).0).collect();
        let base: Vec<f64> =
            (0..n).map(|k| anchor[k] - (0..n).map(|j| self.settled[k * n + j] * pushed[j]).sum::<f64>()).collect();
        let first = self.at_rest(plays, &rest_on, &self.settled, &base)?;
        let before: Vec<f64> = (0..n).map(|k| push(k, first[k], rest_on[k]).0).collect();
        // From here on all counts from the rest before.
        let mut pushes = vec![vec![0.0; self.steps]; n];
        let mut out: Vec<Vec<f64>> = first.iter().map(|&v| { let mut o = Vec::with_capacity(self.steps); o.push(v); o }).collect();
        let mut held = vec![0.0; n];
        let quick: Vec<f64> =
            (0..n * n).map(|k| self.rest[k][0] + if k / n == k % n { self.own[k / n][2] } else { 0.0 }).collect();
        // What is too small to matter is left out, as most of a line is silent most of the time.
        let echoes: Vec<Vec<(usize, f64)>> = self
            .rest
            .iter()
            .map(|r| {
                let least = 1e-7 * r.iter().fold(1.0f64, |m, v| m.max(v.abs()));
                r.iter().copied().enumerate().skip(1).filter(|e| e.1.abs() > least).collect()
            })
            .collect();
        let mut volts = first.clone();
        for i in 1..self.steps {
            let t = i as f64 * self.every;
            let known: Vec<f64> = (0..n)
                .map(|k| {
                    let own = self.own[k];
                    let mut sum = first[k] + own[0] * held[k] + own[1] * pushes[k][i - 1];
                    for j in 0..n {
                        let past = &pushes[j][..i];
                        let near = echoes[k * n + j].iter().take_while(|e| e.0 <= i);
                        sum += near.map(|&(ago, by)| if ago < i { by * past[i - ago] } else { by * past[0] }).sum::<f64>();
                    }
                    sum
                })
                .collect();
            let on: Vec<[f64; 2]> = plays.iter().map(|p| p.on(t)).collect();
            // Where the last two steps lead to is a good guess.
            let guess: Vec<f64> = (0..n).map(|k| if i > 1 { 2.0 * out[k][i - 1] - out[k][i - 2] } else { volts[k] }).collect();
            volts = solve(n, guess, &quick, &known, &before, |k, v| push(k, v, on[k])).ok_or(Fault::NoRest)?;
            for k in 0..n {
                pushes[k][i] = push(k, volts[k], on[k]).0 - before[k];
                let own = self.own[k];
                held[k] = own[0] * held[k] + own[1] * pushes[k][i - 1] + own[2] * pushes[k][i];
                out[k].push(volts[k]);
            }
        }
        Ok(out)
    }

    /// Voltages where nothing moves any more.
    fn at_rest(&self, plays: &[Play], on: &[[f64; 2]], by: &[f64], base: &[f64]) -> Result<Vec<f64>, Fault> {
        let n = self.seats;
        let push = |k: usize, v: f64| {
            let (amps, siemens) = plays[k].buffer.amps(v, on[k]);
            (v / HELD - amps, 1.0 / HELD - siemens)
        };
        // Each start may run into a bend of a table that throws it back, so there are several.
        let ends = plays.iter().fold([0.0f64, 0.0f64], |e, p| [e[0].min(p.buffer.range()[0]), e[1].max(p.buffer.range()[1])]);
        let zero = vec![0.0; n];
        let starts = [0.5, 0.3, 0.7, 0.4, 0.6].map(|p| ends[0] + p * (ends[1] - ends[0]));
        starts.into_iter().find_map(|s| solve(n, vec![s; n], by, base, &zero, push)).ok_or(Fault::NoRest)
    }
}

/// Newton's way to `volts = known + by · (push(volts) - before)`.
fn solve(
    n: usize,
    mut volts: Vec<f64>,
    by: &[f64],
    known: &[f64],
    before: &[f64],
    push: impl Fn(usize, f64) -> (f64, f64),
) -> Option<Vec<f64>> {
    let off = |volts: &[f64]| -> (Vec<f64>, Vec<f64>, f64) {
        let pushes: Vec<(f64, f64)> = (0..n).map(|k| push(k, volts[k])).collect();
        let off: Vec<f64> = (0..n)
            .map(|k| known[k] + (0..n).map(|j| by[k * n + j] * (pushes[j].0 - before[j])).sum::<f64>() - volts[k])
            .collect();
        let size = off.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        (off, pushes.into_iter().map(|p| p.1).collect(), size)
    };
    let (mut now, mut slopes, mut size) = off(&volts);
    for _ in 0..ROUNDS {
        if size < 1e-7 {
            return Some(volts);
        }
        // (1 - by · slopes) · step = off
        let mut m: Vec<Vec<f64>> = (0..n)
            .map(|k| {
                let mut row: Vec<f64> = (0..n).map(|j| f64::from(u8::from(j == k)) - by[k * n + j] * slopes[j]).collect();
                row.push(now[k]);
                row
            })
            .collect();
        for c in 0..n {
            let best = (c..n).max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs()))?;
            m.swap(c, best);
            if m[c][c].abs() < 1e-15 {
                return None;
            }
            for r in 0..n {
                if r != c {
                    let f = m[r][c] / m[c][c];
                    for k in c..=n {
                        let v = m[c][k];
                        m[r][k] -= f * v;
                    }
                }
            }
        }
        let step: Vec<f64> = (0..n).map(|k| m[k][n] / m[k][k]).collect();
        // Shorter steps, as long as the whole one makes it worse.
        let mut part = 1.0;
        loop {
            let next: Vec<f64> = (0..n).map(|k| volts[k] + part * step[k]).collect();
            let (o, s, new) = off(&next);
            if new < size || part < 1e-3 {
                (volts, now, slopes, size) = (next, o, s, new);
                break;
            }
            part /= 2.0;
        }
    }
    (size < 1e-4).then_some(volts)
}

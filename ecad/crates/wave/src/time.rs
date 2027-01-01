//! From frequencies to time: what a receiver sees of one bit, and the eye that all bits make.

use crate::dense::ZERO;
use ecad_sim::Complex;
use std::f64::consts::{PI, TAU};

/// How finely a bit is cut in time.
pub const STEPS: usize = 64;
/// An edge of 10 % to 90 % that is a bell curve summed up lasts so many times its spread.
const SPREAD: f64 = 2.563;
/// What is left of an edge at the highest frequency that is looked at.
const LEFT: f64 = 1e-4;

/// Which frequencies are needed to follow bits through a network.
#[derive(Clone, Debug)]
pub struct Clocking {
    /// How long a bit lasts, in seconds.
    pub bit: f64,
    /// Of an edge at the driver, from 10 % to 90 %.
    pub edge: f64,
    /// For how many bits echoes are followed. A power of two.
    pub bits: usize,
}

impl Clocking {
    /// `lasting` is how long echoes take to die down.
    pub fn new(bit: f64, edge: f64, lasting: f64) -> Clocking {
        let bits = (lasting / bit).ceil().clamp(16.0, 4096.0) as usize;
        Clocking { bit, edge, bits: bits.next_power_of_two() }
    }

    /// The frequencies to know the network at, from 0 on.
    pub fn hertz(&self) -> Vec<f64> {
        let step = 1.0 / (self.bit * self.bits as f64);
        let spread = self.edge / SPREAD;
        let highest = (-2.0 * LEFT.ln()).sqrt() / (TAU * spread);
        let count = ((highest / step).ceil() as usize).min(self.bits * STEPS / 2 - 1);
        (0..=count).map(|i| i as f64 * step).collect()
    }

    /// What comes out for a single bit, in [`STEPS`] steps for each bit, if `transfer` is what comes
    /// through at each of the frequencies. The bit begins one bit after the start.
    pub fn pulse(&self, transfer: &[Complex]) -> Vec<f64> {
        let size = self.bits * STEPS;
        let step = 1.0 / (self.bit * self.bits as f64);
        let spread = self.edge / SPREAD;
        let mut all = vec![ZERO; size];
        for (i, &through) in transfer.iter().enumerate().take(size / 2) {
            let f = i as f64 * step;
            let turn = PI * f * self.bit;
            let bit = if i == 0 { 1.0 } else { turn.sin() / turn };
            let edge = (-0.5 * (TAU * f * spread).powi(2)).exp();
            let size_here = bit * edge / self.bits as f64;
            // Half a bit for its middle, and one that it waits.
            let late = Complex::polar(size_here, -(360.0 * f * self.bit * 1.5) % 360.0);
            let value = through * late;
            all[i] = value;
            if i > 0 {
                all[size - i] = Complex::new(value.re, -value.im);
            }
        }
        transform(&mut all);
        all.into_iter().map(|v| v.re).collect()
    }
}

/// The sum of all frequencies at each time. The number of values is a power of two.
pub fn transform(values: &mut [Complex]) {
    let n = values.len();
    assert!(n.is_power_of_two());
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            values.swap(i, j);
        }
    }
    let turns: Vec<Complex> = (0..n / 2)
        .map(|k| {
            let (sin, cos) = (TAU * k as f64 / n as f64).sin_cos();
            Complex::new(cos, sin)
        })
        .collect();
    let mut size = 2;
    while size <= n {
        for block in values.chunks_mut(size) {
            let (low, high) = block.split_at_mut(size / 2);
            for (k, (a, b)) in low.iter_mut().zip(high).enumerate() {
                let turned = *b * turns[k * (n / size)];
                (*a, *b) = (*a + turned, *a - turned);
            }
        }
        size *= 2;
    }
}

/// The room between the ones and the zeros at a receiver, for the worst that any bits can do.
#[derive(Clone, PartialEq, Debug)]
pub struct Eye {
    /// The least height at each of [`STEPS`] places in a bit, with the middle of the eye in the middle.
    /// Below zero where it is closed.
    pub open: Vec<f64>,
    /// What the signal has at the best place without any echo or noise.
    pub full: f64,
    /// How much of that echoes of its own take at the best place, and how much neighbours do.
    pub echoes: f64,
    pub noise: f64,
    /// From the start of the bit at the driver to the middle of the eye, in seconds.
    pub delay: f64,
    /// The same as [`Eye::open`] for two bits, so that it shows how the eye shuts on both sides, and what neighbours
    /// take of it at each place. How long a bit lasts.
    pub wide: Vec<[f64; 2]>,
    pub bit: f64,
    /// When half of a lone edge is there, in seconds after it left the driver. And the same for one of a line that goes
    /// up and down with every bit for a long time, as clocks do.
    pub edge: f64,
    pub beat: f64,
}

impl Eye {
    /// `own` is the pulse of the signal, `others` are what its neighbours do with one bit of theirs, all
    /// as [`Clocking::pulse`] gives them. They all go by the same clock. `more` is what comes from
    /// elsewhere at any time.
    ///
    /// All bits that came before and after are taken as the worst ones, which is the bound that
    /// Casper and others gave in 2002. No pattern of bits is worse.
    pub fn of(clocking: &Clocking, own: &[f64], others: &[Vec<f64>], more: f64) -> Eye {
        let bits = clocking.bits;
        let sum = |pulse: &[f64], at: usize| -> f64 { (0..bits).map(|k| pulse[k * STEPS + at].abs()).sum() };
        let more = more.max(0.0);
        // The bit itself is the largest value, where the pulse is as wide as a bit: the place where the
        // energy of a bit is the largest.
        let window = |start: usize| -> f64 { (0..STEPS).map(|i| own[(start + i) % own.len()]).sum() };
        let start = (0..own.len()).max_by(|&a, &b| window(a).total_cmp(&window(b))).unwrap_or(0);
        let noise_at: Vec<f64> = (0..STEPS).map(|at| more + others.iter().map(|o| sum(o, at)).sum::<f64>()).collect();
        let each = (0..STEPS).map(|i| {
            let here = (start + i) % own.len();
            let main = own[here];
            let echoes = sum(own, here % STEPS) - main.abs();
            (main, echoes, noise_at[here % STEPS])
        });
        let each: Vec<(f64, f64, f64)> = each.collect();
        let open: Vec<f64> = each.iter().map(|(m, e, n)| m - e - n).collect();
        // The middle of the open part, or the best place if there is none.
        let best = (0..STEPS).max_by(|&a, &b| open[a].total_cmp(&open[b])).unwrap_or(0);
        let is_open = |i: &usize| open[*i] > 0.0;
        let from = (0..=best).rev().take_while(is_open).last().unwrap_or(best);
        let to = (best..STEPS).take_while(is_open).last().unwrap_or(best);
        let middle = (from + to) / 2;
        let (full, echoes, noise) = each[middle];
        let turned = |values: &dyn Fn(usize) -> f64, none: f64| -> Vec<f64> {
            let at = |i: usize| (middle + i).checked_sub(STEPS / 2).filter(|&at| at < STEPS);
            (0..STEPS).map(|i| at(i).map_or(none, values)).collect()
        };
        // The pulse waits one bit before it begins.
        let delay = ((start + middle) as f64 / STEPS as f64 - 1.0) * clocking.bit;
        // All bits one after the other are an edge that stays up.
        let mut step = own.to_vec();
        (STEPS..step.len()).for_each(|i| step[i] += step[i - STEPS]);
        let wide = (0..2 * STEPS).map(|i| {
            let here = (start + middle + i + own.len() - STEPS) % own.len();
            let noise = noise_at[here % STEPS];
            [own[here] + own[here].abs() - sum(own, here % STEPS) - noise, noise]
        });
        let wide = wide.collect();
        let end = step[step.len() - STEPS..].iter().sum::<f64>() / STEPS as f64;
        let half = crossing(&step, end / 2.0).unwrap_or(0.0);
        // Every second bit, on and on.
        let twice = 2 * STEPS;
        let round: Vec<f64> = (0..2 * twice).map(|i| own.iter().skip(i % twice).step_by(twice).sum()).collect();
        let time = |place: f64| (place / STEPS as f64 - 1.0) * clocking.bit;
        Eye {
            open: turned(&|at| open[at], f64::MIN.max(-full.abs())),
            full,
            echoes,
            noise,
            delay,
            wide,
            bit: clocking.bit,
            edge: time(half),
            beat: time(beat(&round, end / 2.0, half)),
        }
    }

    /// The height in the middle.
    pub fn height(&self) -> f64 {
        self.open[STEPS / 2]
    }

    /// How high it is for a part of a bit, wherever that is best.
    pub fn height_for(&self, part: f64) -> f64 {
        let count = ((part * STEPS as f64).ceil() as usize).clamp(1, STEPS);
        let least = |w: &[f64]| w.iter().copied().fold(f64::INFINITY, f64::min);
        self.open.windows(count).map(least).fold(f64::MIN, f64::max)
    }

    /// From when to when the eye is as high as `height`, in seconds after the start of the bit at the driver, and if
    /// `is_calm` as if there were no neighbours. `None` if it is never as high.
    pub fn times(&self, height: f64, is_calm: bool) -> Option<[f64; 2]> {
        let high = |i: usize| self.wide[i][0] + if is_calm { self.wide[i][1] } else { 0.0 };
        let all = self.wide.len();
        let best = (STEPS / 2..all - STEPS / 2).max_by(|&a, &b| high(a).total_cmp(&high(b))).filter(|&b| high(b) >= height)?;
        let from = (0..=best).rev().take_while(|&i| high(i) >= height).last()?;
        let to = (best..all).take_while(|&i| high(i) >= height).last()?;
        let part = |inner: usize, outer: usize| (high(inner) - height) / (high(inner) - high(outer));
        let first = from as f64 - if from > 0 { part(from, from - 1) } else { 0.0 };
        let last = to as f64 + if to + 1 < all { part(to, to + 1) } else { 0.0 };
        Some([first, last].map(|i| self.delay + (i / STEPS as f64 - 1.0) * self.bit))
    }

    /// For which part of a bit the eye is higher than `height`.
    pub fn width(&self, height: f64) -> f64 {
        let is_open = |i: &usize| self.open[*i] >= height;
        let before = (0..STEPS / 2).rev().take_while(is_open).count();
        let after = (STEPS / 2..STEPS).take_while(is_open).count();
        (before + after) as f64 / STEPS as f64
    }
}

/// Where values first go over `level`, between two of them.
fn crossing(values: &[f64], level: f64) -> Option<f64> {
    let is_over = |v: f64| (v >= level) == (level >= values[0]);
    let i = (1..values.len()).find(|&i| is_over(values[i]))?;
    Some(i as f64 - (values[i] - level) / (values[i] - values[i - 1]))
}

/// Where a line that goes up and down all the time goes up over `level`, nearest to `half`. `round` holds it twice.
fn beat(round: &[f64], level: f64, half: f64) -> f64 {
    let long = round.len() as f64 / 2.0;
    let ups = (1..round.len()).filter(|&i| round[i - 1] < level && round[i] >= level);
    let each = ups.map(|i| i as f64 - (round[i] - level) / (round[i] - round[i - 1]));
    let off = |place: f64| {
        let off = (place - half).rem_euclid(long);
        if off > long / 2.0 { off - long } else { off }
    };
    each.map(off).min_by(|a, b| a.abs().total_cmp(&b.abs())).map_or(half, |off| half + off)
}

/// The most that a neighbour can do with any bits, at the worst time.
pub fn worst(pulse: &[f64]) -> f64 {
    let at = |at: usize| pulse.iter().skip(at).step_by(STEPS).map(|v| v.abs()).sum::<f64>();
    (0..STEPS).map(at).fold(0.0, f64::max)
}

/// What a receiver sees of a row of bits, in [`STEPS`] steps for each. Starts once echoes of earlier
/// bits are there, so the first [`Clocking::bits`] bits are left out.
pub fn follow(clocking: &Clocking, pulse: &[f64], bits: &[bool]) -> Vec<f64> {
    let first = clocking.bits;
    let mut out = Vec::with_capacity(bits.len().saturating_sub(first) * STEPS);
    for now in first..bits.len() {
        for at in 0..STEPS {
            let each = (0..clocking.bits).filter(|k| bits[now - k]);
            out.push(each.map(|k| pulse[k * STEPS + at]).sum());
        }
    }
    out
}

/// Bits in a random order that is always the same: the pattern PRBS-15 of the standards.
pub fn random_bits(count: usize) -> Vec<bool> {
    let mut state: u32 = 0x7fff;
    (0..count)
        .map(|_| {
            let new = (state >> 14 ^ state >> 13) & 1;
            state = (state << 1 | new) & 0x7fff;
            new == 1
        })
        .collect()
}

/// What a receiver sees after the driver was told to go up, and after it was told to go down, in [`STEPS`] steps for each
/// bit. Both begin with where the line was at rest. Unlike a pulse this holds for drivers that rise in another way than
/// they fall.
#[derive(Clone, PartialEq, Debug)]
pub struct Edges {
    pub up: Vec<f64>,
    pub down: Vec<f64>,
}

impl Edges {
    /// Volts at rest, low and high.
    pub fn rests(&self) -> [f64; 2] {
        [self.up[0], self.down[0]]
    }

    /// What an edge has changed so many steps after it began.
    fn change(&self, is_up: bool, after: usize) -> f64 {
        let [low, high] = self.rests();
        match is_up {
            true => self.up.get(after).map_or(high - low, |v| v - low),
            false => self.down.get(after).map_or(low - high, |v| v - high),
        }
    }

    /// The least volts of a one, or the most of a zero, so many steps after the bit began, with the worst bits before it
    /// and, if they have begun by then, after it.
    pub fn worst(&self, is_one: bool, after: usize) -> f64 {
        let before = self.up.len().max(self.down.len()).div_ceil(STEPS);
        let better = |a: f64, b: f64| if is_one { a.min(b) } else { a.max(b) };
        let none = if is_one { f64::INFINITY } else { f64::NEG_INFINITY };
        // The worst that can be there with the last bit a zero or a one, from bit to bit.
        let mut worst = self.rests();
        for age in (0..=before + after / STEPS).rev() {
            // The bit that is looked at is the one that began `after` steps ago.
            let ago = age * STEPS + after % STEPS;
            let up = worst[0] + self.change(true, ago);
            let down = worst[1] + self.change(false, ago);
            worst = [better(worst[0], down), better(worst[1], up)];
            if age == after / STEPS {
                worst[usize::from(!is_one)] = none;
            }
        }
        better(worst[0], worst[1])
    }

    /// What a receiver sees of a row of bits, in [`STEPS`] steps for each. The line was at rest at the first one before.
    pub fn follow(&self, bits: &[bool]) -> Vec<f64> {
        let long = self.up.len().max(self.down.len());
        let mut out = Vec::with_capacity(bits.len() * STEPS);
        let mut begun: std::collections::VecDeque<(usize, bool)> = Default::default();
        let mut base = self.rests()[usize::from(bits[0])];
        let mut last = bits[0];
        for (i, &bit) in bits.iter().enumerate() {
            if bit != last {
                begun.push_back((i * STEPS, bit));
                last = bit;
            }
            while let Some(&(at, up)) = begun.front().filter(|b| i * STEPS >= b.0 + long) {
                base += self.change(up, usize::MAX);
                begun.pop_front();
                let _ = at;
            }
            for k in 0..STEPS {
                let now = i * STEPS + k;
                out.push(base + begun.iter().map(|&(at, up)| self.change(up, now - at)).sum::<f64>());
            }
        }
        out
    }
}

impl Eye {
    /// The same as [`Eye::of`] for a driver whose edges are known. Gives beside the eye the least volts of a one and the
    /// most of a zero, for the same places in the bit and with noise.
    pub fn of_edges(clocking: &Clocking, own: &Edges, others: &[Vec<f64>], more: f64) -> (Eye, Vec<[f64; 2]>) {
        let long = own.up.len().max(own.down.len());
        // A single one among zeros.
        let lone: Vec<f64> =
            (0..long).map(|i| own.change(true, i) + if i < STEPS { 0.0 } else { own.change(false, i - STEPS) }).collect();
        let window = |start: usize| -> f64 { lone[start..start + STEPS].iter().sum() };
        let start = (0..=long.saturating_sub(STEPS)).max_by(|&a, &b| window(a).total_cmp(&window(b))).unwrap_or(0);
        let more = more.max(0.0);
        let sum = |pulse: &[f64], at: usize| pulse.iter().skip(at).step_by(STEPS).map(|v| v.abs()).sum::<f64>();
        let each: Vec<([f64; 2], f64, f64)> = (0..STEPS)
            .map(|i| {
                let here = start + i;
                let noise = more + others.iter().map(|o| sum(o, here % STEPS)).sum::<f64>();
                ([own.worst(false, here), own.worst(true, here)], lone[here.min(long - 1)], noise)
            })
            .collect();
        let open: Vec<f64> = each.iter().map(|(l, _, n)| l[1] - l[0] - n).collect();
        let best = (0..STEPS).max_by(|&a, &b| open[a].total_cmp(&open[b])).unwrap_or(0);
        let is_open = |i: &usize| open[*i] > 0.0;
        let from = (0..=best).rev().take_while(is_open).last().unwrap_or(best);
        let to = (best..STEPS).take_while(is_open).last().unwrap_or(best);
        let middle = (from + to) / 2;
        let (levels, full, noise) = each[middle];
        let shut = f64::MIN.max(-full.abs());
        let rests = own.rests();
        let level = (rests[0] + rests[1]) / 2.0;
        let edges = [&own.up, &own.down].map(|e| crossing(e, level).unwrap_or(0.0));
        let half = (edges[0] + edges[1]) / 2.0;
        // So many bits that all that came before the last two is gone.
        let count = 2 * long.div_ceil(2 * STEPS) + 2;
        let bits: Vec<bool> = (0..count + 2).map(|i| i % 2 == 0).collect();
        let wide = (0..2 * STEPS).map(|i| {
            // Nothing is there before the driver begins.
            let here = (start + middle + i).checked_sub(STEPS);
            let noise = each[(middle + i) % STEPS].2;
            [here.map_or(shut, |here| own.worst(true, here) - own.worst(false, here) - noise), noise]
        });
        let wide = wide.collect();
        let time = |place: f64| place / STEPS as f64 * clocking.bit;
        let (edge, beat) = (time(half), time(beat(&own.follow(&bits)[(count - 2) * STEPS..], level, half)));
        let turned = |i: usize| (i + middle).checked_sub(STEPS / 2).filter(|&at| at < STEPS);
        let volts = |i: usize| {
            let at = turned(i).unwrap_or(if i < STEPS / 2 { 0 } else { STEPS - 1 });
            [each[at].0[0] + each[at].2 / 2.0, each[at].0[1] - each[at].2 / 2.0]
        };
        let eye = Eye {
            open: (0..STEPS).map(|i| turned(i).map_or(shut, |at| open[at])).collect(),
            full,
            echoes: full - (levels[1] - levels[0]),
            noise,
            delay: (start + middle) as f64 / STEPS as f64 * clocking.bit,
            wide,
            bit: clocking.bit,
            edge,
            beat,
        };
        (eye, (0..STEPS).map(volts).collect())
    }
}

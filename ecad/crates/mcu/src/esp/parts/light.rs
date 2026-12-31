//! Four counters and six outputs, or eight in the ESP32-S3, and twice that in the first ESP32, that make pulses of a chosen width (LEDC), for lights, servos and motors.

use super::super::model::Model;
use super::{Parts, base, due, source};

/// A counter: when its period began, ticks of a count, and counts of a period.
#[derive(Clone, Copy, Debug, Default)]
struct Count {
    begun: f64,
    step: f64,
    top: f64,
    /// Where it stands still, if it does.
    stands: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Output {
    from: f64,
    /// In sixteenths of a count.
    duty: u32,
    /// What it still owes of those.
    owes: u32,
    more: f64,
    /// New values wait for the end of the period.
    waits: bool,
    /// The step of a change, how often it is still done, and periods until then.
    changes: Option<(u32, u32, u32)>,
    ends: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Light {
    counts: [Count; 8],
    outputs: [Output; 16],
    /// The steps of the changes, 16 for each output.
    ramps: [[u32; 16]; 16],
}

/// The signals of the outputs.
pub const SIGNALS: [u8; 16] = [0, 1, 2, 3, 4, 5, 163, 164, 208, 209, 210, 211, 212, 213, 214, 215];
const INTS: u32 = base::LIGHT + 0xC0;
/// How far the registers of the second half are behind those of the first.
const HALF: u32 = 0x800;

fn channel(k: usize) -> u32 {
    base::LIGHT + k as u32 / 8 * HALF + k as u32 % 8 * 0x14
}

fn counter(t: usize) -> u32 {
    base::LIGHT + t as u32 / 4 * HALF + 0xA0 + t as u32 % 4 * 8
}

impl Parts {
    /// Ticks of a cycle of the clock for a part, with its divider.
    pub(super) fn clock(&self, at: u32, choices: [f64; 4], divides: bool) -> f64 {
        let conf = self.get(base::CLOCKS + at);
        let hz = choices[(conf >> 20 & 3) as usize];
        let mut by = 1.0;
        if divides {
            let (a, b) = (f64::from(conf & 63), f64::from(conf >> 6 & 63));
            by = f64::from((conf >> 12 & 0xFF) + 1) + if a > 0.0 { b / a } else { 0.0 };
        }
        super::HZ as f64 / hz * by
    }

    /// How many counters it has. Each of them has two outputs.
    fn lights(&self) -> usize {
        if self.model() == Model::First { 8 } else { 4 }
    }

    fn light_clock(&self, t: usize) -> f64 {
        if self.model() == Model::First {
            return self.older_light_clock(t);
        }
        let s = self.speeds();
        self.clock(0x38, [s.light, s.light, s.own, s.quartz], false)
    }

    /// Takes over what the registers of a counter say.
    fn see_count(&mut self, t: usize, now: u64) {
        let conf = self.get(counter(t));
        let step = self.light_clock(t) * f64::from((conf >> 5 & 0x3FFFF).max(256)) / 256.0;
        let top = f64::from(1u32 << (conf & 31).min(20));
        let at = self.count_at(t, now);
        let c = &mut self.light.counts[t];
        let is_held = conf >> 24 & 1 != 0;
        let at = if is_held { 0.0 } else { at % top };
        c.stands = (is_held || conf >> 23 & 1 != 0).then_some(at);
        (c.step, c.top) = (step, top);
        c.begun = now as f64 - at * step;
    }

    fn count_at(&self, t: usize, now: u64) -> f64 {
        let c = &self.light.counts[t];
        match c.stands {
            Some(at) => at,
            None if c.step == 0.0 => 0.0,
            None => (now as f64 - c.begun) / c.step,
        }
    }

    fn timer_of(&self, k: usize) -> usize {
        (self.get(channel(k)) & 3) as usize + k / 8 * 4
    }

    /// Whether somebody needs to know of each period of a counter.
    fn is_awaited(&self, t: usize) -> bool {
        self.has(INTS + t as u32 / 4 * HALF + 8, t as u32 % 4)
            || (0..self.lights() * 2).any(|k| {
                let o = &self.light.outputs[k];
                self.timer_of(k) == t
                    && (o.waits
                        || o.changes.is_some()
                        || self.has(channel(k), 15)
                        || self.has(channel(k), 2) && self.is_listened(SIGNALS[k]))
            })
    }

    pub(super) fn light_moves(&mut self, now: u64) {
        for t in 0..self.lights() {
            let c = self.light.counts[t];
            if c.stands.is_some() || c.step == 0.0 {
                continue;
            }
            let period = c.step * c.top;
            let missed = ((now as f64 + 0.5 - c.begun) / period).floor();
            if missed >= 1.0 {
                self.light.counts[t].begun += period * missed;
                self.period_ends(t);
            }
        }
        for k in 0..self.lights() * 2 {
            let level = self.light_level(k, now);
            self.put_signal(SIGNALS[k], level, now);
        }
        self.tell_light();
        self.plan_light(now);
    }

    fn period_ends(&mut self, t: usize) {
        let ints = INTS + t as u32 / 4 * HALF;
        self.set(ints, self.get(ints) | 1 << (t % 4));
        for k in 0..self.lights() * 2 {
            if self.timer_of(k) != t {
                continue;
            }
            if self.has(channel(k), 15) {
                self.light.outputs[k].ends += 1;
                if self.light.outputs[k].ends > self.bits(channel(k), 5, 10) {
                    self.light.outputs[k].ends = 0;
                    self.set(ints, self.get(ints) | 1 << (12 + k % 8));
                }
            }
            self.change(k);
            let o = &mut self.light.outputs[k];
            o.owes += o.duty & 15;
            o.more = f64::from(o.owes >> 4);
            o.owes &= 15;
        }
    }

    /// Goes a period further with a change that the program has asked for.
    fn change(&mut self, k: usize) {
        if self.light.outputs[k].waits {
            self.take_values(k);
            return;
        }
        let Some((row, times, periods)) = self.light.outputs[k].changes else { return };
        if periods > 1 {
            self.light.outputs[k].changes = Some((row, times, periods - 1));
            return;
        }
        let ramp = self.light.ramps[k][(row & 15) as usize];
        let by = (ramp >> 11 & 0x3FF) << 4;
        let o = &mut self.light.outputs[k];
        o.duty = if ramp & 1 != 0 { o.duty + by } else { o.duty.saturating_sub(by) } & 0x1FF_FFFF;
        let next = Some((row, times - 1, ramp >> 1 & 0x3FF)).filter(|n| n.1 > 0);
        self.light.outputs[k].changes = next.or_else(|| self.ramp(k, row + 1));
        if self.light.outputs[k].changes.is_none() {
            let ints = INTS + k as u32 / 8 * HALF;
            self.set(ints, self.get(ints) | 1 << (4 + k % 8));
            self.set(channel(k) + 0x0C, 0);
        }
    }

    fn ramp(&self, k: usize, row: u32) -> Option<(u32, u32, u32)> {
        let rows = self.bits(channel(k) - k as u32 % 8 * 0x14 + 0x180 + k as u32 % 8 * 4, 0, 5);
        (row < rows.min(16)).then(|| {
            let ramp = self.light.ramps[k][row as usize];
            (row, ramp >> 21 & 0x3FF, ramp >> 1 & 0x3FF)
        })
    }

    fn take_values(&mut self, k: usize) {
        let from = f64::from(self.get(channel(k) + 4) & 0xF_FFFF);
        let duty = self.get(channel(k) + 8) & 0x1FF_FFFF;
        let changes = if self.has(channel(k) + 0x0C, 31) { self.ramp(k, 0) } else { None };
        let o = &mut self.light.outputs[k];
        (o.from, o.duty, o.changes, o.waits) = (from, duty, changes, false);
    }

    fn light_level(&self, k: usize, now: u64) -> bool {
        let conf = self.get(channel(k));
        if conf >> 2 & 1 == 0 {
            return conf >> 3 & 1 != 0;
        }
        let t = self.timer_of(k);
        let (o, top) = (&self.light.outputs[k], self.light.counts[t].top);
        // A tick is a small part of a count, so an edge is met although it is rounded.
        let at = self.count_at(t, now) + 0.5 / self.light.counts[t].step.max(1.0);
        let until = o.from + f64::from(o.duty >> 4) + o.more;
        at >= o.from && at < until || at + top < until
    }

    fn plan_light(&mut self, now: u64) {
        let mut next = f64::INFINITY;
        for t in 0..self.lights() {
            let c = self.light.counts[t];
            if c.stands.is_some() || c.step == 0.0 || !self.is_awaited(t) {
                continue;
            }
            next = next.min(c.begun + c.step * c.top);
            let after = now as f64 + 0.5;
            for k in 0..self.lights() * 2 {
                if self.timer_of(k) == t && self.has(channel(k), 2) && self.is_listened(SIGNALS[k]) {
                    let o = &self.light.outputs[k];
                    let until = o.from + f64::from(o.duty >> 4) + o.more;
                    for edge in [o.from, until, until - c.top] {
                        let at = c.begun + edge * c.step;
                        if edge < c.top && at > after {
                            next = next.min(at);
                        }
                    }
                }
            }
        }
        let next = if next.is_finite() { (next.ceil() as u64).max(now + 1) } else { u64::MAX };
        self.set_due(due::LIGHT, next);
    }

    fn tell_light(&mut self) {
        let is_told = [INTS, INTS + HALF].iter().any(|at| self.get(*at) & self.get(at + 8) != 0);
        self.raise(source::LIGHT, is_told);
    }

    /// The clock for all of it is another one now.
    pub(super) fn see_light(&mut self, now: u64) {
        for t in 0..self.lights() {
            self.see_count(t, now);
        }
        self.light_moves(now);
    }

    pub(super) fn read_light(&self, k: u32, now: u64) -> u32 {
        let (half, at) = ((k / HALF) as usize, base::LIGHT + k);
        match k % HALF {
            0x00..=0x9F if k % HALF % 0x14 == 0x10 => self.light.outputs[(k % HALF / 0x14) as usize + half * 8].duty,
            0xA4 | 0xAC | 0xB4 | 0xBC => {
                let t = ((k % HALF - 0xA4) / 8) as usize + half * 4;
                (self.count_at(t, now) % self.light.counts[t].top.max(1.0)) as u32
            }
            0xC4 => self.get(at - 4) & self.get(at + 4),
            0x100..=0x17F if k & 15 == 12 => {
                let o = ((k % HALF - 0x100) / 16) as usize + half * 8;
                self.light.ramps[o][(self.get(at - 4) & 15) as usize]
            }
            _ => self.get(at),
        }
    }

    pub(super) fn write_light(&mut self, k: u32, value: u32, now: u64) {
        let at = base::LIGHT + k;
        let (half, k) = ((k / HALF) as usize, k % HALF);
        match k {
            0x00..=0x9F => {
                let o = (k / 0x14) as usize + half * 8;
                match k % 0x14 {
                    0 => {
                        self.set(at, value & !(1 << 4 | 1 << 16));
                        if value >> 16 & 1 != 0 {
                            self.light.outputs[o].ends = 0;
                        }
                        if value >> 4 & 1 != 0 {
                            self.light.outputs[o].waits = true;
                            // Nothing goes on that it could wait for.
                            if self.light.counts[self.timer_of(o)].stands.is_some() {
                                self.take_values(o);
                            }
                        }
                    }
                    0x10 => {}
                    _ => self.set(at, value),
                }
            }
            0xA0..=0xBF if k & 4 == 0 => {
                self.set(at, value & !(1 << 26));
                self.see_count(((k - 0xA0) / 8) as usize + half * 4, now);
            }
            0xC0 => self.set(at, value),
            0xC4 => {}
            0xCC => self.set(at - 0xC, self.get(at - 0xC) & !value),
            0x100..=0x17F => {
                self.set(at, value);
                if k & 15 == 0 {
                    let o = ((k - 0x100) / 16) as usize + half * 8;
                    self.light.ramps[o][(self.get(at + 4) & 15) as usize] = value;
                }
                return;
            }
            _ => self.set(at, value),
        }
        self.light_moves(now);
    }
}

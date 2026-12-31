//! Two ways out and two into the chip, or four of each, for rows of pulses with lengths of their own (RMT), as remote
//! controls and coloured lights take them.

use super::super::model::Model;
use super::{Parts, base, due, older, source};

/// The signals of the ways, in both directions.
const SIGNALS: [u8; 8] = [71, 72, 161, 162, 228, 229, 230, 231];
/// Something that a chip doesn't tell.
const UNTOLD: u32 = 99;

/// Where a chip has the registers, and the first bit of each thing that a way tells.
struct Form {
    ways: usize,
    /// Words of memory for each way, and how many ways before the first one into the chip have theirs.
    room: u32,
    before: u32,
    out: u32,
    into: u32,
    /// How far each way out and into the chip is.
    seen_out: u32,
    seen_into: u32,
    tells: u32,
    waves: u32,
    limits_out: u32,
    limits_into: u32,
    memory: u32,
    /// The bits that say how much memory a way takes: for those out a mask, for the others where they begin, too.
    size_out: u32,
    size_into: (u32, u32),
    end: u32,
    wrong: u32,
    part: u32,
    rounds: u32,
    heard: u32,
    full: u32,
    heard_part: u32,
}

const TWO: Form = Form {
    ways: 2,
    room: 48,
    before: 2,
    out: 0x10,
    into: 0x18,
    seen_out: 0x28,
    seen_into: 0x30,
    tells: 0x38,
    waves: 0x48,
    limits_out: 0x58,
    limits_into: 0x60,
    memory: 0x400,
    size_out: 7,
    size_into: (23, 7),
    end: 0,
    wrong: 4,
    part: 8,
    rounds: 12,
    heard: 2,
    full: 6,
    heard_part: 10,
};
/// The ESP32-S3.
const FOUR: Form = Form {
    ways: 4,
    room: 48,
    before: 4,
    out: 0x20,
    into: 0x30,
    seen_out: 0x50,
    seen_into: 0x60,
    tells: 0x70,
    waves: 0x80,
    limits_out: 0xA0,
    limits_into: 0xB0,
    memory: 0x800,
    size_out: 15,
    size_into: (24, 15),
    end: 0,
    wrong: 4,
    part: 8,
    rounds: 12,
    heard: 16,
    full: 20,
    heard_part: 24,
};

/// The first ESP32, each of whose ways goes in one direction or the other.
const EIGHT: Form = Form {
    ways: 8,
    room: 64,
    before: 0,
    out: older::PULSE_OUT,
    into: older::PULSE_INTO,
    seen_out: 0x180,
    seen_into: 0x1A0,
    tells: older::PULSE_TOLD,
    waves: older::PULSE_WAVES,
    limits_out: older::PULSE_LIMITS,
    limits_into: 0x240,
    memory: 0x800,
    size_out: 15,
    size_into: (24, 15),
    end: 0,
    wrong: 8,
    part: 16,
    rounds: UNTOLD,
    heard: 24,
    full: 8,
    heard_part: UNTOLD,
};

/// The ESP32-S2, which can also count how often it sends the same.
const FOUR_OLDER: Form = Form { ways: 4, rounds: 28, ..EIGHT };

#[derive(Clone, Copy, Debug, Default)]
struct Out {
    runs: bool,
    /// The half of a word that comes next, from the start of its memory.
    half: u32,
    words: u32,
    rounds: u32,
    /// When the half that goes on now ends, and the next change of a carrier.
    ends: f64,
    wave: Option<(f64, bool)>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Into {
    half: u32,
    words: u32,
    /// Since when the level is what it is, if something has come.
    since: Option<u64>,
    level: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Pulses {
    out: [Out; 8],
    into: [Into; 8],
}

impl Parts {
    fn pulses_form(&self) -> &'static Form {
        match self.model() {
            Model::First => &EIGHT,
            Model::S2 => &FOUR_OLDER,
            Model::S3 => &FOUR,
            _ => &TWO,
        }
    }

    fn conf_out(&self, k: usize) -> u32 {
        base::PULSES + self.pulses_form().out + k as u32 * 4
    }

    fn conf_into(&self, k: usize) -> u32 {
        base::PULSES + self.pulses_form().into + k as u32 * 8
    }

    fn limits_out(&self, k: usize) -> u32 {
        base::PULSES + self.pulses_form().limits_out + k as u32 * 4
    }

    /// What has happened, and 8 bytes further what the program wants to be told of.
    fn pulses_tell(&self) -> u32 {
        base::PULSES + self.pulses_form().tells
    }

    fn pulses_clock(&self, k: usize) -> f64 {
        match self.model() {
            Model::First => return self.older_pulse_clock(k),
            Model::S2 => return self.s2_pulse_clock(k),
            _ => {}
        }
        let s = self.speeds();
        self.clock(0x30, [s.usual, s.usual, s.own, s.quartz], true)
    }

    fn happens_to_pulses(&mut self, bit: u32) {
        let at = self.pulses_tell();
        self.set(at, self.get(at) | 1u32.checked_shl(bit).unwrap_or(0));
    }

    fn tell_pulses(&mut self) {
        let at = self.pulses_tell();
        let told = self.get(at) & self.get(at + 8);
        self.raise(source::PULSES, told != 0);
    }

    /// Goes to the next half of a word, at the moment at which the last one ended.
    fn next_pulse(&mut self, k: usize) {
        let conf = self.get(self.conf_out(k));
        let by = f64::from(if conf >> 8 & 0xFF == 0 { 256 } else { conf >> 8 & 0xFF });
        let step = self.pulses_clock(k) * by;
        let form = self.pulses_form();
        let size = (conf >> 16 & form.size_out).max(1) * form.room;
        for _ in 0..=size * 2 {
            let o = self.pulses.out[k];
            if o.half >= size * 2 {
                if conf >> 4 & 1 == 0 {
                    // The memory ended before the row did.
                    self.happens_to_pulses(form.wrong + k as u32);
                    return self.pulses_end(k);
                }
                self.pulses.out[k].half = 0;
                continue;
            }
            let word = self.get(base::PULSES + form.memory + (k as u32 * form.room + o.half / 2) * 4);
            let part = if o.half & 1 == 0 { word & 0xFFFF } else { word >> 16 };
            let length = part & 0x7FFF;
            if length == 0 {
                if conf >> 3 & 1 != 0 && o.half != 0 {
                    let limit = self.get(self.limits_out(k));
                    let o = &mut self.pulses.out[k];
                    (o.half, o.words) = (0, 0);
                    if limit >> 19 & 1 != 0 {
                        o.rounds += 1;
                        if o.rounds >= (limit >> 9 & 0x3FF).max(1) {
                            o.rounds = 0;
                            self.happens_to_pulses(form.rounds + k as u32);
                            if limit >> 21 & 1 != 0 {
                                return self.pulses_end(k);
                            }
                        }
                    }
                    continue;
                }
                // It has read the word that ends the row, and stands behind it.
                self.pulses.out[k].half = (o.half / 2 + 1) % size * 2;
                self.happens_to_pulses(form.end + k as u32);
                return self.pulses_end(k);
            }
            let o = &mut self.pulses.out[k];
            let begins = o.ends;
            o.ends += f64::from(length) * step;
            o.half += 1;
            let is_whole = o.half & 1 == 0;
            o.words += u32::from(is_whole);
            let words = o.words;
            let limit = self.get(self.limits_out(k)) & 0x1FF;
            if is_whole && limit != 0 && words >= limit {
                self.pulses.out[k].words = 0;
                self.happens_to_pulses(form.part + k as u32);
            }
            let level = part >> 15 != 0;
            // A carrier runs while the level is the chosen one.
            let has_wave = conf >> 21 & 1 != 0 && (conf >> 22 & 1 != 0) == level;
            self.pulses.out[k].wave = has_wave.then(|| (begins + self.wave_part(k, true), true));
            let now = begins as u64;
            return self.put_signal(SIGNALS[k], level, now);
        }
    }

    fn wave_part(&self, k: usize, is_high: bool) -> f64 {
        let duty = self.get(base::PULSES + self.pulses_form().waves + k as u32 * 4);
        let cycles = if is_high { duty >> 16 } else { duty & 0xFFFF };
        f64::from(cycles + 1) * self.pulses_clock(k)
    }

    fn pulses_end(&mut self, k: usize) {
        self.pulses.out[k].runs = false;
        self.pulses.out[k].wave = None;
        let conf = self.get(self.conf_out(k));
        let level = conf >> 6 & 1 != 0 && conf >> 5 & 1 != 0;
        let now = self.pulses.out[k].ends as u64;
        self.put_signal(SIGNALS[k], level, now);
    }

    pub(super) fn pulses_move(&mut self, now: u64) {
        let until = now as f64 + 0.5;
        for k in 0..self.pulses_form().ways {
            while self.pulses.out[k].runs {
                let o = self.pulses.out[k];
                if let Some((at, high)) = o.wave
                    && at < o.ends
                {
                    if at > until {
                        break;
                    }
                    let next = at + self.wave_part(k, !high);
                    self.pulses.out[k].wave = Some((next, !high));
                    let level = self.has(self.conf_out(k), 22) == !high;
                    self.put_signal(SIGNALS[k], level, at as u64);
                } else if o.ends > until {
                    break;
                } else {
                    self.next_pulse(k);
                }
            }
            self.is_it_quiet(k, now);
        }
        self.tell_pulses();
        self.plan_pulses(now);
    }

    fn plan_pulses(&mut self, now: u64) {
        let mut next = f64::INFINITY;
        for o in self.pulses.out.iter().filter(|o| o.runs) {
            next = next.min(o.ends).min(o.wave.map_or(f64::INFINITY, |w| w.0));
        }
        for k in 0..self.pulses_form().ways {
            if let Some(ends) = self.quiet_from(k) {
                next = next.min(ends);
            }
        }
        let next = if next.is_finite() { (next.ceil() as u64).max(now + 1) } else { u64::MAX };
        self.set_due(due::PULSES, next);
    }

    // What comes in.

    fn step_into(&self, k: usize) -> f64 {
        let by = match self.get(self.conf_into(k)) & 0xFF {
            0 => 256,
            by => by,
        };
        self.pulses_clock(k) * f64::from(by)
    }

    fn quiet_from(&self, k: usize) -> Option<f64> {
        let limit = f64::from(self.get(self.conf_into(k)) >> 8 & 0x7FFF);
        let since = self.pulses.into[k].since?;
        Some(since as f64 + limit * self.step_into(k))
    }

    fn is_it_quiet(&mut self, k: usize, now: u64) {
        if self.quiet_from(k).is_some_and(|at| at <= now as f64 + 0.5) {
            self.keep_pulse(k, 0);
            self.pulses.into[k].since = None;
            self.happens_to_pulses(self.pulses_form().heard + k as u32);
        }
    }

    fn keep_pulse(&mut self, k: usize, length: u32) {
        let conf = self.get(self.conf_into(k));
        let form = self.pulses_form();
        let size = (conf >> form.size_into.0 & form.size_into.1).max(1) * form.room;
        let mut i = self.pulses.into[k];
        if i.half >= size * 2 {
            if !self.has(self.conf_into(k) + 4, 13) {
                return self.happens_to_pulses(form.full + k as u32);
            }
            i.half = 0;
        }
        let at = base::PULSES + form.memory + ((k as u32 + form.before) * form.room + i.half / 2) * 4;
        let part = length.min(0x7FFF) | u32::from(i.level) << 15;
        let old = self.get(at);
        let new = if i.half & 1 == 0 { part } else { old & 0xFFFF | part << 16 };
        self.set(at, new);
        i.half += 1;
        if i.half & 1 == 0 {
            i.words += 1;
            if i.words >= (self.get(base::PULSES + form.limits_into + k as u32 * 4) & 0x1FF).max(1) {
                i.words = 0;
                self.happens_to_pulses(form.heard_part + k as u32);
            }
        }
        self.pulses.into[k] = i;
    }

    pub(super) fn pulses_hear(&mut self, k: usize, level: bool, now: u64) {
        if !self.has(self.conf_into(k) + 4, 0) {
            return;
        }
        if let Some(since) = self.pulses.into[k].since {
            let length = ((now - since) as f64 / self.step_into(k)).round() as u32;
            self.keep_pulse(k, length.max(1));
        }
        self.pulses.into[k].since = Some(now);
        self.pulses.into[k].level = level;
        self.tell_pulses();
        self.plan_pulses(now);
    }

    /// How far a way has come in the memory, out of the chip and into it.
    pub(super) fn pulse_places(&self, k: usize) -> (u32, u32) {
        let form = self.pulses_form();
        let (out, into) = (&self.pulses.out[k], &self.pulses.into[k]);
        (k as u32 * form.room + out.half / 2, (k as u32 + form.before) * form.room + into.half.div_ceil(2))
    }

    pub(super) fn read_pulses(&self, k: u32) -> u32 {
        let form = self.pulses_form();
        let at = base::PULSES + k;
        let ways = form.ways as u32;
        let way = |from: u32| (from..from + ways * 4).contains(&k).then(|| (k - from) / 4);
        if let Some(way) = way(form.seen_out) {
            let o = &self.pulses.out[way as usize];
            way * form.room + o.half / 2 | u32::from(o.runs) << if ways == 2 { 9 } else { 22 }
        } else if let Some(way) = way(form.seen_into) {
            (way + form.before) * form.room + self.pulses.into[way as usize].half.div_ceil(2)
        } else if k == form.tells + 4 {
            self.get(at - 4) & self.get(at + 4)
        } else {
            self.get(at)
        }
    }

    pub(super) fn write_pulses(&mut self, k: u32, value: u32, now: u64) {
        let form = self.pulses_form();
        let at = base::PULSES + k;
        let ways = form.ways as u32;
        let is_in = |from: u32| (from..from + ways * 4).contains(&k);
        if k >= form.memory {
            return self.set(at, value);
        }
        if is_in(form.out) {
            let way = ((k - form.out) / 4) as usize;
            self.set(at, value & !(7 | 1 << 7 | 3 << 23));
            if value >> 1 & 1 != 0 {
                (self.pulses.out[way].half, self.pulses.out[way].words) = (0, 0);
            }
            if value >> 7 & 1 != 0 && self.pulses.out[way].runs {
                self.pulses.out[way].ends = now as f64;
                self.pulses_end(way);
            }
            if value & 1 != 0 {
                let o = &mut self.pulses.out[way];
                (o.runs, o.ends, o.words) = (true, now as f64, 0);
            } else if !self.pulses.out[way].runs {
                let level = value >> 6 & 1 != 0 && value >> 5 & 1 != 0;
                self.put_signal(SIGNALS[way], level, now);
            }
        } else if (form.into..form.into + ways * 8).contains(&k) && k & 4 != form.into & 4 {
            let way = ((k - form.into) / 8) as usize;
            self.set(at, value & !(6 | 3 << 14));
            if value >> 1 & 1 != 0 || value & 1 == 0 {
                let i = &mut self.pulses.into[way];
                i.since = None;
                if value >> 1 & 1 != 0 {
                    (i.half, i.words) = (0, 0);
                }
            }
        } else if is_in(form.seen_out) || is_in(form.seen_into) || k == form.tells + 4 {
        } else if k == form.tells + 12 {
            let tells = self.pulses_tell();
            self.set(tells, self.get(tells) & !value);
        } else {
            if is_in(form.limits_out) && value >> 20 & 1 != 0 {
                self.pulses.out[((k - form.limits_out) / 4) as usize].rounds = 0;
            }
            self.set(at, if is_in(form.limits_out) { value & !(1 << 20) } else { value });
        }
        self.pulses_move(now);
    }
}

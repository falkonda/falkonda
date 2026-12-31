//! The converter of an nRF52 (SAADC): up to eight channels, one after the other, into a list in memory.

use super::{Block, Events, List, Question, US, Unit, Want};
use crate::{Reference, Source};

const BEGAN: Events = 1;
const ENDED: Events = 1 << 1;
const DONE: Events = 1 << 2;
const RESULT: Events = 1 << 3;
const MEASURED: Events = 1 << 4;
const STOPPED: Events = 1 << 5;

#[derive(Clone, Copy, Debug)]
struct Channel {
    /// The two pins, what is done to them, and the limits that it tells of.
    ends: [u32; 2],
    set: u32,
    limits: u32,
}

#[derive(Clone, Debug)]
pub(super) struct Volts {
    is_on: bool,
    channels: [Channel; 8],
    bits: u32,
    /// So many samples as a power of two make one, and how many of them there are.
    many: u32,
    taken: u32,
    rate: u32,
    list: List,
    is_open: bool,
    /// The channel whose voltage it wants to know, and when; the one of its two ends.
    at: Option<(usize, u64)>,
    second: bool,
    first: f64,
    asked: bool,
    puts: Option<u16>,
    measures: u64,
    /// When it begins again by itself.
    again: u64,
}

impl Default for Volts {
    fn default() -> Volts {
        Volts {
            is_on: false,
            channels: [Channel { ends: [0; 2], set: 0x2_0000, limits: 0x7FFF_8000 }; 8],
            bits: 0,
            many: 0,
            taken: 0,
            rate: 0,
            list: List::default(),
            is_open: false,
            at: None,
            second: false,
            first: 0.0,
            asked: false,
            puts: None,
            measures: u64::MAX,
            again: u64::MAX,
        }
    }
}

impl Channel {
    /// Cycles until its voltage is there: 3 to 40 µs, then 2 µs for the conversion.
    fn long(&self) -> u64 {
        ([3, 5, 10, 15, 20, 40, 40, 40][(self.set >> 16 & 7) as usize] + 2) * US
    }

    fn is_pair(&self) -> bool {
        self.set >> 20 & 1 != 0
    }

    fn source(&self, second: bool) -> Source {
        match self.ends[usize::from(second)] {
            k @ 1..=8 => Source::Pin(k as u8 - 1),
            9 | 0xD => Source::Supply,
            _ => Source::Ground,
        }
    }
}

impl Volts {
    pub fn is_at_work(&self) -> bool {
        self.at.is_some()
    }

    /// The next channel that is on.
    fn begin(&mut self, from: usize, now: u64) {
        let next = (from..8).find(|k| self.channels[*k].ends[0] != 0);
        let long = |c: &Channel| c.long() << if c.set >> 24 & 1 != 0 { self.many } else { 0 };
        self.at = next.map(|k| (k, now + long(&self.channels[k])));
        (self.second, self.asked) = (false, false);
    }

    /// Whether it wants to know a voltage now.
    pub fn asks(&self, now: u64) -> bool {
        self.at.is_some_and(|a| a.1 <= now)
    }

    pub fn put_off(&mut self, now: u64) {
        if let Some(at) = &mut self.at {
            at.1 = now + 1;
        }
    }

    pub fn question(&self) -> Option<Question> {
        let (k, _) = self.at.filter(|_| self.asked)?;
        let c = &self.channels[k];
        // A quarter of the supply, or 0.6 V made inside.
        let reference = if c.set >> 12 & 1 != 0 { Reference::Supply } else { Reference::Band };
        Some((c.source(self.second), reference))
    }

    /// The voltage as a part of the reference.
    pub fn give(&mut self, part: f64) -> Events {
        let Some((k, now)) = self.at.filter(|_| self.asked) else { return 0 };
        self.asked = false;
        let c = self.channels[k];
        let part = if c.ends[usize::from(self.second)] == 0xD { part / 5.0 } else { part };
        if c.is_pair() && !self.second {
            (self.first, self.second) = (part, true);
            self.at = Some((k, now + 1));
            return 0;
        }
        let part = if c.is_pair() { self.first - part } else { part };
        let times = [1.0 / 6.0, 0.2, 0.25, 1.0 / 3.0, 0.5, 1.0, 2.0, 4.0][(c.set >> 8 & 7) as usize];
        let times = if c.set >> 12 & 1 != 0 { times * 4.0 } else { times };
        let bits = 8 + 2 * self.bits.min(3);
        let whole = f64::from(1u32 << if c.is_pair() { bits - 1 } else { bits });
        let least = if c.is_pair() { -whole } else { 0.0 };
        let value = (part * times * whole).floor().clamp(least, whole - 1.0) as i16;
        self.second = false;
        let mut events = DONE;
        let is_burst = c.set >> 24 & 1 != 0;
        self.taken += 1;
        if self.many > 0 && !is_burst && self.taken >> self.many == 0 {
            self.begin(k + 1, now);
            return events;
        }
        self.taken = 0;
        events |= RESULT;
        if value > (c.limits >> 16) as i16 {
            events |= 1 << (6 + 2 * k);
        }
        if value < c.limits as i16 {
            events |= 1 << (7 + 2 * k);
        }
        if self.is_open && self.list.left > 0 {
            self.puts = Some(value as u16);
        }
        self.begin(k + 1, now);
        events
    }

    fn close(&mut self) -> Events {
        self.is_open = false;
        self.list.amount = self.list.done();
        ENDED
    }
}

impl Unit for Volts {
    fn read(&mut self, at: u32, _now: u64) -> u32 {
        match at {
            0x400 => self.at.is_some().into(),
            0x500 => self.is_on.into(),
            0x510..=0x58C => {
                let c = &self.channels[(at as usize - 0x510) / 16];
                [c.ends[0], c.ends[1], c.set, c.limits][(at / 4) as usize & 3]
            }
            0x5F0 => self.bits,
            0x5F4 => self.many,
            0x5F8 => self.rate,
            0x62C..=0x634 => self.list.read(at - 0x62C),
            _ => 0,
        }
    }

    fn write(&mut self, at: u32, value: u32, _now: u64) -> Events {
        match at {
            0x500 => {
                self.is_on = value & 1 != 0;
                if !self.is_on {
                    (self.at, self.is_open, self.again) = (None, false, u64::MAX);
                }
            }
            0x510..=0x58C => {
                let c = &mut self.channels[(at as usize - 0x510) / 16];
                match at >> 2 & 3 {
                    2 => c.set = value,
                    3 => c.limits = value,
                    k => c.ends[k as usize] = value,
                }
            }
            0x5F0 => self.bits = value & 7,
            0x5F4 => self.many = (value & 15).min(8),
            0x5F8 => self.rate = value & 0x17FF,
            0x62C..=0x630 => self.list.write(at - 0x62C, value),
            _ => {}
        }
        0
    }

    fn task(&mut self, at: u32, now: u64) -> Events {
        if !self.is_on {
            return 0;
        }
        match at {
            0x00 => {
                self.list.begin();
                (self.is_open, self.taken) = (true, 0);
                BEGAN
            }
            0x04 => {
                if self.at.is_none() {
                    self.begin(0, now);
                    if self.rate >> 12 & 1 != 0 {
                        self.again = now + u64::from((self.rate & 0x7FF).max(80)) * 4;
                    }
                }
                0
            }
            0x08 => {
                (self.at, self.again) = (None, u64::MAX);
                let events = if self.is_open { self.close() } else { 0 };
                events | STOPPED
            }
            0x0C => {
                self.measures = now + 100 * US;
                0
            }
            _ => 0,
        }
    }

    fn tell(&mut self, _block: Block, _now: u64) {}

    fn next(&self) -> u64 {
        let at = self.at.filter(|_| !self.asked).map_or(u64::MAX, |a| a.1);
        at.min(self.measures).min(self.again)
    }

    fn look(&mut self, now: u64) -> Events {
        let mut events = 0;
        if self.measures <= now {
            self.measures = u64::MAX;
            events |= MEASURED;
        }
        if self.again <= now {
            self.again += u64::from((self.rate & 0x7FF).max(80)) * 4;
            if self.at.is_none() {
                self.begin(0, now);
            }
        }
        if self.asks(now) {
            self.asked = true;
        }
        events
    }

    fn wants(&mut self) -> Option<Want> {
        let value = self.puts.take()?;
        self.list.step(2).map(|at| Want::Write(at, 1, value.into()))
    }

    fn put(&mut self, _now: u64) -> Events {
        if self.is_open && self.list.left == 0 { self.close() } else { 0 }
    }
}

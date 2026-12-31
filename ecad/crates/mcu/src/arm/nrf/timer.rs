//! The timers of an nRF52: 16 MHz, divided, up to 32 bits.

use super::{Block, Events, Unit};

#[derive(Clone, Copy, Debug)]
pub(super) struct Timer {
    /// How many values it compares with.
    many: usize,
    runs: bool,
    /// It counts tasks and not time.
    counts: bool,
    bits: u32,
    divider: u32,
    compares: [u32; 6],
    shorts: u32,
    /// The count at a cycle.
    count: u32,
    at: u64,
    due: u64,
}

impl Timer {
    pub fn new(many: usize) -> Timer {
        Timer { many, runs: false, counts: false, bits: 0, divider: 4, compares: [0; 6], shorts: 0, count: 0, at: 0, due: u64::MAX }
    }

    pub fn is_on(&self) -> bool {
        self.runs && !self.counts
    }

    fn mask(&self) -> u32 {
        [0xFFFF, 0xFF, 0xFF_FFFF, !0][self.bits as usize & 3]
    }

    fn step(&self) -> u64 {
        4 << self.divider.min(9)
    }

    fn catch_up(&mut self, now: u64) {
        if self.is_on() {
            let steps = now.saturating_sub(self.at) / self.step();
            self.count = self.count.wrapping_add(steps as u32) & self.mask();
            self.at += steps * self.step();
        } else {
            self.at = now;
        }
    }

    /// Steps until the count is a value again.
    fn until(&self, value: u32) -> u64 {
        let left = value.wrapping_sub(self.count) & self.mask();
        if left == 0 { u64::from(self.mask()) + 1 } else { left.into() }
    }

    fn see(&mut self) {
        let all = self.compares[..self.many].iter().filter(|c| **c <= self.mask()).map(|c| self.until(*c)).min();
        self.due = match all {
            Some(steps) if self.is_on() => self.at + steps * self.step(),
            _ => u64::MAX,
        };
    }

    /// The count has just come to a new value.
    fn compare(&mut self) -> Events {
        let met = (0..self.many).filter(|k| self.compares[*k] == self.count).fold(0, |all, k| all | 1u32 << k);
        if met & self.shorts & 0x3F != 0 {
            self.count = 0;
        }
        if met & self.shorts >> 8 & 0x3F != 0 {
            self.runs = false;
        }
        met << 16
    }
}

impl Unit for Timer {
    fn read(&mut self, at: u32, _now: u64) -> u32 {
        match at {
            0x504 => u32::from(self.counts),
            0x508 => self.bits,
            0x510 => self.divider,
            0x540..=0x554 => self.compares[(at as usize - 0x540) / 4],
            _ => 0,
        }
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Events {
        self.catch_up(now);
        match at {
            0x504 => self.counts = value & 3 != 0,
            0x508 => {
                self.bits = value & 3;
                self.count &= self.mask();
            }
            0x510 => self.divider = value & 15,
            0x540..=0x554 => self.compares[(at as usize - 0x540) / 4] = value,
            _ => {}
        }
        self.see();
        0
    }

    fn task(&mut self, at: u32, now: u64) -> Events {
        self.catch_up(now);
        let mut events = 0;
        match at {
            0x00 if !self.runs => (self.runs, self.at) = (true, now),
            0x04 => self.runs = false,
            0x08 if self.runs && self.counts => {
                self.count = self.count.wrapping_add(1) & self.mask();
                events = self.compare();
            }
            0x0C => (self.count, self.at) = (0, now),
            0x10 => (self.runs, self.count) = (false, 0),
            0x40..=0x54 => self.compares[(at as usize - 0x40) / 4] = self.count,
            _ => {}
        }
        self.see();
        events
    }

    fn tell(&mut self, block: Block, _now: u64) {
        self.shorts = block.shorts;
    }

    fn next(&self) -> u64 {
        self.due
    }

    fn look(&mut self, now: u64) -> Events {
        let mut events = 0;
        while self.due <= now {
            let steps = (self.due - self.at) / self.step();
            self.count = self.count.wrapping_add(steps as u32) & self.mask();
            self.at = self.due;
            events |= self.compare();
            self.see();
        }
        events
    }
}

//! The counters of an nRF52 for long times (RTC). They count the slow clock of 32,768 Hz, divided, up to 24 bits.

use super::{Block, Events, Unit};

const MASK: u32 = 0xFF_FFFF;

#[derive(Clone, Copy, Debug)]
pub(super) struct Beat {
    many: usize,
    runs: bool,
    divider: u32,
    compares: [u32; 4],
    /// Events that are told at all: to the processor, and to other parts.
    listens: Events,
    routes: Events,
    /// The cycle from which on the slow clock is counted.
    pub slow: Option<u64>,
    /// The count at an edge of the slow clock.
    count: u32,
    edge: u64,
    due: u64,
}

impl Beat {
    pub fn new(many: usize) -> Beat {
        Beat {
            many,
            runs: false,
            divider: 0,
            compares: [0; 4],
            listens: 0,
            routes: 0,
            slow: None,
            count: 0,
            edge: 0,
            due: u64::MAX,
        }
    }

    /// 64 MHz are 1953.125 times 32,768 Hz.
    fn edges(&self, now: u64) -> u64 {
        self.slow.map_or(0, |from| now.saturating_sub(from) * 8 / 15_625)
    }

    fn cycle(&self, edge: u64) -> u64 {
        self.slow.map_or(u64::MAX, |from| from + (edge * 15_625).div_ceil(8))
    }

    fn step(&self) -> u64 {
        u64::from(self.divider) + 1
    }

    fn catch_up(&mut self, now: u64) {
        let edges = self.edges(now);
        if self.runs {
            let steps = edges.saturating_sub(self.edge) / self.step();
            self.count = self.count.wrapping_add(steps as u32) & MASK;
            self.edge += steps * self.step();
        } else {
            self.edge = edges;
        }
    }

    pub fn set_slow(&mut self, slow: Option<u64>, now: u64) {
        self.catch_up(now);
        self.slow = slow;
        self.edge = self.edges(now);
        self.see();
    }

    fn see(&mut self) {
        let wanted = self.listens | self.routes;
        let until = |value: u32| match value.wrapping_sub(self.count) & MASK {
            0 => u64::from(MASK) + 1,
            left => left.into(),
        };
        let mut least = u64::MAX;
        if wanted & 1 != 0 {
            least = 1;
        }
        if wanted & 2 != 0 {
            least = least.min(until(0));
        }
        for k in (0..self.many).filter(|k| wanted >> (16 + k) & 1 != 0) {
            least = least.min(until(self.compares[k]));
        }
        let is_on = self.runs && self.slow.is_some() && least != u64::MAX;
        self.due = if is_on { self.cycle(self.edge + least * self.step()) } else { u64::MAX };
    }
}

impl Unit for Beat {
    fn read(&mut self, at: u32, now: u64) -> u32 {
        match at {
            0x504 => {
                self.catch_up(now);
                self.count
            }
            0x340..=0x348 => self.routes,
            0x508 => self.divider,
            0x540..=0x54C => self.compares[(at as usize - 0x540) / 4],
            _ => 0,
        }
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Events {
        self.catch_up(now);
        match at {
            0x340 => self.routes = value,
            0x344 => self.routes |= value,
            0x348 => self.routes &= !value,
            0x508 if !self.runs => self.divider = value & 0xFFF,
            0x540..=0x54C => self.compares[(at as usize - 0x540) / 4] = value & MASK,
            _ => {}
        }
        self.see();
        0
    }

    fn task(&mut self, at: u32, now: u64) -> Events {
        self.catch_up(now);
        match at {
            0x00 => self.runs = true,
            0x04 => self.runs = false,
            0x08 => (self.count, self.edge) = (0, self.edges(now)),
            0x0C => (self.count, self.edge) = (0xFF_FFF0, self.edges(now)),
            _ => {}
        }
        self.see();
        0
    }

    fn tell(&mut self, block: Block, now: u64) {
        self.catch_up(now);
        self.listens = block.listens;
        self.see();
    }

    fn next(&self) -> u64 {
        self.due
    }

    fn look(&mut self, now: u64) -> Events {
        self.catch_up(now);
        let wanted = self.listens | self.routes;
        let mut events = 1;
        events |= u32::from(self.count == 0) << 1;
        for k in 0..self.many {
            events |= u32::from(self.compares[k] == self.count) << (16 + k);
        }
        self.see();
        events & wanted
    }
}

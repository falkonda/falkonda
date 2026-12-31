//! The waves of an nRF52 (PWM): four channels with a common counter of 16 MHz, divided. Their widths come from two
//! sequences in memory, period by period.

use super::{Block, Events, Unit, Want};

const STOPPED: Events = 1 << 1;
const BEGAN: Events = 1 << 2;
const ENDED: Events = 1 << 4;
const PERIOD: Events = 1 << 6;
const LOOPED: Events = 1 << 7;

#[derive(Clone, Copy, Default, Debug)]
struct Sequence {
    at: u32,
    count: u32,
    /// Periods that each step lasts more, and those behind the last one.
    more: u32,
    behind: u32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Wave {
    is_on: bool,
    pins: [u32; 4],
    goes_back: bool,
    top: u32,
    divider: u32,
    decoder: u32,
    loops: u32,
    all: [Sequence; 2],
    shorts: u32,
    /// The sequence that is played, its next step, and how many rounds are left.
    plays: Option<usize>,
    step: u32,
    rounds: u32,
    /// Periods until the next step.
    left: u32,
    /// The widths now, those of the next step, and how many halves of a word are still to come from memory.
    widths: [u16; 4],
    ahead: [u16; 4],
    fetches: u32,
    is_ahead: bool,
    /// Since when this period runs, and its length.
    begun: Option<u64>,
    long: u32,
    edges: u8,
    stops: bool,
    is_watched: bool,
}

impl Default for Wave {
    fn default() -> Wave {
        Wave {
            is_on: false,
            pins: [!0; 4],
            goes_back: false,
            top: 0x3FF,
            divider: 0,
            decoder: 0,
            loops: 0,
            all: Default::default(),
            shorts: 0,
            plays: None,
            step: 0,
            rounds: 0,
            left: 0,
            widths: [0; 4],
            ahead: [0; 4],
            fetches: 0,
            is_ahead: false,
            begun: None,
            long: 0,
            edges: 0,
            stops: false,
            is_watched: false,
        }
    }
}

impl Wave {
    pub fn is_on(&self) -> bool {
        self.begun.is_some()
    }

    /// Halves of a word for each step.
    fn size(&self) -> u32 {
        [1, 2, 4, 4][self.decoder as usize & 3]
    }

    fn unit(&self) -> u64 {
        4 << self.divider
    }

    fn period(&self) -> u64 {
        u64::from(self.long.max(1)) * self.unit() * if self.goes_back { 2 } else { 1 }
    }

    /// Asks for the widths of the next step, if there is one.
    fn fetch(&mut self) {
        let Some(s) = self.plays else { return };
        if self.step + self.size() <= self.all[s].count {
            (self.fetches, self.is_ahead) = (self.size(), false);
        }
    }

    fn play(&mut self, s: usize, now: u64) -> Events {
        self.plays = Some(s);
        self.step = 0;
        self.stops = false;
        self.fetch();
        if self.fetches == 0 {
            self.is_ahead = true;
        }
        if self.begun.is_none() {
            // The first period begins as soon as its widths are there, which is at once.
            self.left = 0;
            self.begun = Some(now);
            self.edges = 0;
        }
        BEGAN << s
    }

    /// Takes over the widths that came.
    fn load(&mut self) {
        self.is_ahead = false;
        let a = self.ahead;
        self.long = self.top;
        self.widths = match self.decoder & 3 {
            0 => [a[0]; 4],
            1 => [a[0], a[0], a[1], a[1]],
            2 => a,
            _ => {
                self.long = u32::from(a[3] & 0x7FFF);
                [a[0], a[1], a[2], 0]
            }
        };
        self.step += self.size();
        if let Some(s) = self.plays {
            let is_last = self.step >= self.all[s].count;
            self.left = self.all[s].more + if is_last { self.all[s].behind } else { 0 };
        }
        self.fetch();
    }

    /// The edges of a channel in this period: whether it begins high, and the cycles at which it changes.
    fn edges_of(&self, k: usize) -> (bool, [u64; 2]) {
        let wide = u64::from(self.widths[k] & 0x7FFF).min(self.long.into());
        let is_up = self.widths[k] >> 15 != 0;
        let at = wide * self.unit();
        let back = if self.goes_back { self.period() - at } else { u64::MAX };
        // With a width of nothing it is as if the edge had been already.
        (is_up, [at, back])
    }

    /// A new period begins.
    fn turn(&mut self, now: u64) -> Events {
        let mut events = PERIOD;
        self.begun = Some(now);
        self.edges = 0;
        if self.stops {
            (self.begun, self.plays, self.stops) = (None, None, false);
            return events | STOPPED;
        }
        if self.left > 0 {
            self.left -= 1;
            return events;
        }
        let Some(s) = self.plays else { return events };
        if self.step < self.all[s].count {
            // By a task and not by time.
            if self.decoder >> 8 & 1 == 0 && self.is_ahead {
                self.load();
            }
            return events;
        }
        events |= ENDED << s;
        self.plays = None;
        if self.shorts >> s & 1 != 0 {
            self.stops = true;
        }
        if self.loops > 0 {
            if s == 0 {
                return events | self.go(1, now);
            }
            self.rounds -= u32::from(self.rounds > 0);
            if self.rounds > 0 {
                return events | self.go(0, now);
            }
            events |= LOOPED;
            for s in 0..2 {
                if self.shorts >> (2 + s) & 1 != 0 {
                    self.rounds = self.loops;
                    return events | self.go(s, now);
                }
            }
            self.stops |= self.shorts >> 4 & 1 != 0;
        }
        events
    }

    /// Goes on with a sequence at once.
    fn go(&mut self, s: usize, now: u64) -> Events {
        self.left = 0;
        self.play(s, now)
    }
}

impl Unit for Wave {
    fn read(&mut self, at: u32, _now: u64) -> u32 {
        match at {
            0x500 => self.is_on.into(),
            0x504 => self.goes_back.into(),
            0x508 => self.top,
            0x50C => self.divider,
            0x510 => self.decoder,
            0x514 => self.loops,
            0x520..=0x54C => {
                let s = &self.all[(at as usize - 0x520) / 32];
                [s.at, s.count, s.more, s.behind][(at / 4) as usize & 3]
            }
            0x560..=0x56C => self.pins[(at as usize - 0x560) / 4],
            _ => 0,
        }
    }

    fn write(&mut self, at: u32, value: u32, _now: u64) -> Events {
        match at {
            0x500 => {
                self.is_on = value & 1 != 0;
                if !self.is_on {
                    (self.begun, self.plays, self.fetches) = (None, None, 0);
                }
            }
            0x504 => self.goes_back = value & 1 != 0,
            0x508 => self.top = value & 0x7FFF,
            0x50C => self.divider = value & 7,
            0x510 => self.decoder = value & 0x103,
            0x514 => self.loops = value & 0xFFFF,
            0x520..=0x54C if at & 0x10 == 0 => {
                let s = &mut self.all[(at as usize - 0x520) / 32];
                match at & 12 {
                    0 => s.at = value,
                    4 => s.count = value & 0x7FFF,
                    8 => s.more = value & 0xFF_FFFF,
                    _ => s.behind = value & 0xFF_FFFF,
                }
            }
            0x560..=0x56C => self.pins[(at as usize - 0x560) / 4] = value,
            _ => {}
        }
        0
    }

    fn task(&mut self, at: u32, now: u64) -> Events {
        match at {
            0x04 if self.begun.is_none() => STOPPED,
            0x04 => {
                self.stops = true;
                0
            }
            0x08 | 0x0C if self.is_on => {
                self.rounds = self.loops;
                self.play((at == 0x0C).into(), now)
            }
            0x10 => {
                if self.is_ahead {
                    self.load();
                }
                0
            }
            _ => 0,
        }
    }

    fn tell(&mut self, block: Block, _now: u64) {
        self.shorts = block.shorts;
    }

    fn next(&self) -> u64 {
        let Some(begun) = self.begun else { return u64::MAX };
        // Still waits for its first widths.
        if self.fetches > 0 && !self.is_ahead && self.long == 0 {
            return u64::MAX;
        }
        let end = begun + self.period();
        if !self.is_watched {
            return end;
        }
        let mut next = end;
        for k in (0..4).filter(|k| self.pins[*k] >> 31 == 0) {
            for (i, at) in self.edges_of(k).1.into_iter().enumerate() {
                if self.edges >> (2 * k + i) & 1 == 0 && at > 0 && at < self.period() {
                    next = next.min(begun + at);
                }
            }
        }
        next
    }

    fn look(&mut self, now: u64) -> Events {
        let Some(begun) = self.begun else { return 0 };
        for k in 0..4 {
            for (i, at) in self.edges_of(k).1.into_iter().enumerate() {
                if at != u64::MAX && begun + at <= now {
                    self.edges |= 1 << (2 * k + i);
                }
            }
        }
        if begun + self.period() <= now { self.turn(now) } else { 0 }
    }

    fn wants(&mut self) -> Option<Want> {
        let s = self.plays?;
        let have = self.size() - self.fetches.min(self.size());
        (self.fetches > 0).then(|| Want::Read(self.all[s].at.wrapping_add((self.step + have) * 2), 1))
    }

    fn take(&mut self, value: u32, _now: u64) -> Events {
        let k = self.size() - self.fetches.min(self.size());
        self.ahead[k as usize & 3] = value as u16;
        self.fetches -= 1;
        if self.fetches == 0 {
            self.is_ahead = true;
            // The first step of a sequence doesn't wait for a period.
            if self.step == 0 && self.left == 0 && self.edges == 0 {
                self.load();
            }
        }
        0
    }

    fn pins(&self) -> &[u32] {
        if self.is_on { &self.pins } else { &[] }
    }

    fn level(&self, k: usize, now: u64) -> Option<bool> {
        let begun = self.begun?;
        let (is_up, [one, two]) = self.edges_of(k);
        let at = now.saturating_sub(begun);
        Some(is_up != (at >= one && at < two))
    }

    fn watched(&mut self, is: bool) {
        self.is_watched = is;
    }
}

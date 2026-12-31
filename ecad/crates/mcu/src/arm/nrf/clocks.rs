//! The two clocks of an nRF52, what its supply tells, and why it began.

use super::super::around::Why;
use super::{Events, US, Unit};

/// Until the quartz of 32 MHz swings well, and the slow clocks: its own, that of a quartz, that from the fast one.
const FAST: u64 = 360 * US;
const SLOW: [u64; 3] = [600 * US, 250_000 * US, 400 * US];

const FAST_BEGAN: Events = 1;
const SLOW_BEGAN: Events = 1 << 1;
const MEASURED: Events = 1 << 3;
const TIMED: Events = 1 << 4;
const PLUGGED: Events = 1 << 7;
const PLUG_READY: Events = 1 << 9;

#[derive(Clone, Debug)]
pub(super) struct Clocks {
    pub has_quartz: bool,
    has_usb: bool,
    /// When the quartz swings well, if it is wanted.
    fast: Option<u64>,
    /// When the slow clock was asked for and is ready, and since when it is counted.
    slow: Option<u64>,
    counts: Option<u64>,
    source: u32,
    used: u32,
    /// The measuring of its own slow clock, and the time until the next one.
    measures: u64,
    timed: u64,
    pause: u32,
    why: u32,
    stays: [u32; 2],
    /// The converters for its supply are on.
    pub saves: bool,
    pub is_off: bool,
    /// Whether there is a computer at the USB port. The next start tells the program.
    pub has_computer: bool,
    /// When the supply of the USB port stands, which it does only while that is on, and whether it was told.
    port: Option<u64>,
    is_port_told: bool,
    waits: Events,
    /// That it began was told, of the fast and of the slow one.
    told: [bool; 2],
}

impl Clocks {
    pub fn new(has_quartz: bool, has_usb: bool) -> Clocks {
        Clocks {
            has_quartz,
            has_usb,
            fast: None,
            slow: None,
            counts: None,
            source: 0,
            used: 0,
            measures: u64::MAX,
            timed: u64::MAX,
            pause: 0,
            why: 0,
            stays: [0; 2],
            saves: false,
            is_off: false,
            has_computer: true,
            port: None,
            is_port_told: false,
            waits: 0,
            told: [false; 2],
        }
    }

    /// After a reset.
    pub fn begin(&mut self, old: &Clocks, why: Why, was_off: bool, _now: u64) {
        if why != Why::Power {
            let bit = match why {
                _ if was_off => 1 << 16,
                Why::Pin => 1,
                Why::Guard => 1 << 1,
                _ => 1 << 2,
            };
            self.why = old.why | bit;
            self.stays = old.stays;
        }
        self.has_computer = old.has_computer;
        self.waits = if self.has_usb && self.has_computer { PLUGGED } else { 0 };
    }

    pub fn take_events(&mut self) -> Events {
        std::mem::take(&mut self.waits)
    }

    /// The cycle from which on the slow clock is counted.
    pub fn slow(&self) -> Option<u64> {
        self.counts
    }

    /// The USB port was turned on or off. How long its supply takes to stand is a guess.
    pub fn set_port(&mut self, is_on: bool, now: u64) {
        let is_on = is_on && self.has_usb && self.has_computer;
        if is_on != self.port.is_some() {
            (self.port, self.is_port_told) = (is_on.then_some(now + 100 * US), false);
        }
    }

    /// Whether the fast clock is that of the quartz.
    pub fn is_exact(&self, now: u64) -> bool {
        self.fast.is_some_and(|at| at <= now)
    }
}

impl Unit for Clocks {
    fn read(&mut self, at: u32, now: u64) -> u32 {
        match at {
            0x400 => self.why,
            0x408 => self.fast.is_some().into(),
            // The fast one always runs while somebody can ask.
            0x40C => 1 << 16 | u32::from(self.is_exact(now)),
            0x414 => self.slow.is_some().into(),
            0x418 => u32::from(self.slow.is_some_and(|at| at <= now)) << 16 | self.used,
            0x41C => self.used,
            0x438 if self.has_usb && self.has_computer => 1 | u32::from(self.port.is_some_and(|at| at <= now)) << 1,
            0x500 => 0,
            0x518 => self.source,
            0x51C | 0x520 => self.stays[(at as usize - 0x51C) / 4],
            0x538 => self.pause,
            0x578 => self.saves.into(),
            0x640 => 0,
            _ => 0,
        }
    }

    fn write(&mut self, at: u32, value: u32, _now: u64) -> Events {
        match at {
            0x400 => self.why &= !value,
            0x500 => self.is_off |= value & 1 != 0,
            0x518 => self.source = value & 3,
            0x51C | 0x520 => self.stays[(at as usize - 0x51C) / 4] = value & 0xFF,
            0x538 => self.pause = value & 0x7F,
            0x578 => self.saves = value & 1 != 0,
            _ => {}
        }
        0
    }

    fn task(&mut self, at: u32, now: u64) -> Events {
        match at {
            // Without a quartz it never begins.
            0x00 if self.fast.is_none() => self.fast = Some(if self.has_quartz { now + FAST } else { u64::MAX }),
            // A second time it tells at once.
            0x00 if self.is_exact(now) => return FAST_BEGAN,
            0x04 => (self.fast, self.told[0]) = (None, false),
            0x08 if self.slow.is_none() => {
                self.used = self.source.min(2);
                self.slow = Some(now + SLOW[self.used as usize]);
                // Until a quartz swings, its own one is taken.
                self.counts = Some(now + SLOW[0]);
            }
            0x08 if self.told[1] => return SLOW_BEGAN,
            0x0C => (self.slow, self.counts, self.told[1]) = (None, None, false),
            0x10 => self.measures = now + 16_000 * US,
            0x14 => self.timed = now + u64::from(self.pause.max(1)) * 250_000 * US,
            0x18 => self.timed = u64::MAX,
            _ => {}
        }
        0
    }

    fn next(&self) -> u64 {
        let fast = self.fast.filter(|_| !self.told[0]).unwrap_or(u64::MAX);
        let slow = self.slow.filter(|_| !self.told[1]).unwrap_or(u64::MAX);
        let port = self.port.filter(|_| !self.is_port_told).unwrap_or(u64::MAX);
        fast.min(slow).min(port).min(self.measures).min(self.timed)
    }

    fn look(&mut self, now: u64) -> Events {
        let mut events = 0;
        if self.fast.is_some_and(|at| at <= now) && !self.told[0] {
            self.told[0] = true;
            events |= FAST_BEGAN;
        }
        if self.slow.is_some_and(|at| at <= now) && !self.told[1] {
            self.told[1] = true;
            events |= SLOW_BEGAN;
        }
        if self.port.is_some_and(|at| at <= now) && !self.is_port_told {
            self.is_port_told = true;
            events |= PLUG_READY;
        }
        if self.measures <= now {
            self.measures = u64::MAX;
            events |= MEASURED;
        }
        if self.timed <= now {
            self.timed = u64::MAX;
            events |= TIMED;
        }
        events
    }
}

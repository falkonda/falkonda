//! The serial ports of an nRF52, byte by byte (UART) or from lists in memory (UARTE), bit by bit at their pins.

use super::{Block, Events, List, Unit, Want};
use std::collections::VecDeque;

const MAY: Events = 1;
const HEARD: Events = 1 << 2;
const HEARD_ALL: Events = 1 << 4;
const SENT: Events = 1 << 7;
const SENT_ALL: Events = 1 << 8;
const WRONG: Events = 1 << 9;
const LATE: Events = 1 << 17;
const HEARS: Events = 1 << 19;
const SENDS: Events = 1 << 20;
const STOPPED: Events = 1 << 22;

/// Its pins, in the order of its registers.
const RTS: usize = 0;
const SEND: usize = 1;
const CTS: usize = 2;
const HEAR: usize = 3;

#[derive(Clone, Debug)]
pub(super) struct Serial {
    mode: u32,
    pins: [u32; 4],
    speed: u32,
    config: u32,
    shorts: u32,
    source: u32,
    /// Lists: what it hears, and what it sends.
    lists: [List; 2],
    sends_on: bool,
    hears_on: bool,
    /// One byte waits to be sent. That from a list is fetched just before.
    waits: Option<u8>,
    fetches: bool,
    /// The bits that go out and the cycle of the first one.
    out: Option<(u16, u64, u8)>,
    passed: u32,
    is_watched: bool,
    /// The other side holds it back.
    is_held: bool,
    /// Bytes that nobody took yet, with whether they came well.
    heard: VecDeque<u8>,
    /// What comes in: when it began, how many bits there are, and which.
    comes: Option<(u64, u32, u32)>,
    level: bool,
    /// When it stops to listen for good.
    late: Option<u64>,
    typed: VecDeque<u8>,
    typing: Option<(u64, u8)>,
    pub said: Vec<u8>,
}

impl Default for Serial {
    fn default() -> Serial {
        Serial {
            mode: 0,
            pins: [!0; 4],
            speed: 0x0400_0000,
            config: 0,
            shorts: 0,
            source: 0,
            lists: Default::default(),
            sends_on: false,
            hears_on: false,
            waits: None,
            fetches: false,
            out: None,
            passed: 0,
            is_watched: false,
            is_held: false,
            heard: VecDeque::new(),
            comes: None,
            level: true,
            late: None,
            typed: VecDeque::new(),
            typing: None,
            said: Vec::new(),
        }
    }
}

impl Serial {
    pub fn is_on(&self) -> bool {
        self.sends_on || self.hears_on
    }

    pub fn hears_on(&self) -> bool {
        self.hears_on && self.mode != 0
    }

    fn has_lists(&self) -> bool {
        self.mode == 8
    }

    /// Cycles of a bit: whole steps of 16 MHz.
    fn bit(&self) -> u64 {
        4 * ((1u64 << 32) / u64::from(self.speed.max(1 << 16)))
    }

    fn has_parity(&self) -> bool {
        self.config & 0xE != 0
    }

    fn parity(&self, byte: u8) -> u32 {
        (byte.count_ones() + (self.config >> 8 & 1)) & 1
    }

    /// Bits of a byte with those around it.
    fn count(&self) -> u32 {
        10 + u32::from(self.has_parity()) + (self.config >> 4 & 1)
    }

    fn go(&mut self, byte: u8, now: u64) {
        let mut bits = 0xFE00 | u16::from(byte) << 1;
        if self.has_parity() {
            bits = bits & !0x200 | (self.parity(byte) as u16) << 9 | 0xFC00;
        }
        (self.out, self.passed) = (Some((bits, now, byte)), 1);
    }

    /// Begins with the next byte, if there is one and the other side lets it.
    fn send(&mut self, now: u64) {
        if self.out.is_some() || !self.sends_on || self.config & 1 != 0 && self.is_held {
            return;
        }
        if self.has_lists() {
            self.fetches = self.lists[1].left > 0;
        } else if let Some(byte) = self.waits.take() {
            self.go(byte, now);
        }
    }

    pub fn hear(&mut self, bytes: &[u8], now: u64) {
        self.typed.extend(bytes);
        self.listen(now);
    }

    fn listen(&mut self, now: u64) {
        if self.typing.is_none()
            && self.hears_on()
            && self.heard.len() < 4
            && let Some(byte) = self.typed.pop_front()
        {
            self.typing = Some((now + self.bit() * u64::from(self.count()), byte));
        }
    }

    fn came(&mut self, byte: u8, flags: u32) -> Events {
        let mut events = 0;
        if flags != 0 {
            self.source |= flags;
            events |= WRONG;
        }
        if self.heard.len() >= 6 {
            self.source |= 1;
            return events | WRONG;
        }
        self.heard.push_back(byte);
        // Byte by byte, the next one is told once this one is read.
        if self.has_lists() || self.heard.len() == 1 { events | HEARD } else { events }
    }

    /// Ends to listen. With a list, that is closed.
    fn end_hearing(&mut self) -> Events {
        self.hears_on = false;
        self.comes = None;
        let mut events = LATE;
        if self.has_lists() && self.lists[0].is_open {
            events |= self.close();
        }
        events
    }

    fn close(&mut self) -> Events {
        let list = &mut self.lists[0];
        list.amount = list.done();
        list.is_open = false;
        list.left = 0;
        HEARD_ALL
    }

    fn open(&mut self) -> Events {
        self.lists[0].begin();
        self.lists[0].is_open = true;
        HEARS
    }
}

impl Unit for Serial {
    fn read(&mut self, at: u32, _now: u64) -> u32 {
        match at {
            0x480 => self.source,
            0x500 => self.mode,
            0x508..=0x514 => self.pins[(at as usize - 0x508) / 4],
            0x518 => {
                let byte = self.heard.pop_front().unwrap_or(0);
                byte.into()
            }
            0x524 => self.speed,
            0x534..=0x540 => self.lists[0].read(at - 0x534),
            0x544..=0x550 => self.lists[1].read(at - 0x544),
            0x56C => self.config,
            _ => 0,
        }
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Events {
        match at {
            0x480 => self.source &= !value,
            0x500 => {
                self.mode = value & 15;
                if self.mode == 0 {
                    (self.sends_on, self.hears_on, self.out, self.comes) = (false, false, None, None);
                    (self.waits, self.fetches) = (None, false);
                    self.heard.clear();
                }
            }
            0x508..=0x514 => self.pins[(at as usize - 0x508) / 4] = value,
            0x51C => {
                if self.sends_on && !self.has_lists() {
                    self.waits = Some(value as u8);
                    self.send(now);
                }
            }
            0x524 => self.speed = value,
            0x534..=0x540 => self.lists[0].write(at - 0x534, value),
            0x544..=0x550 => self.lists[1].write(at - 0x544, value),
            0x56C => self.config = value,
            _ => {}
        }
        0
    }

    fn task(&mut self, at: u32, now: u64) -> Events {
        // Arduino's programs for the nRF52840 stop the port of their bootloader and wait for its answer. Without that
        // bootloader they would wait for ever.
        if at == 4 && !self.hears_on {
            return LATE;
        }
        if self.mode == 0 {
            return 0;
        }
        match at {
            0x00 => {
                self.hears_on = true;
                self.late = None;
                let events = if self.has_lists() { self.open() } else { 0 };
                self.listen(now);
                return events;
            }
            // It still takes what is on its way, for five bytes.
            0x04 if self.hears_on => {
                let left = if self.has_lists() { 5 } else { 0 };
                self.late = Some(now + left * 10 * self.bit());
            }
            0x08 => {
                self.sends_on = true;
                if self.has_lists() {
                    self.lists[1].begin();
                    if self.lists[1].left == 0 {
                        self.lists[1].amount = 0;
                        return SENDS | SENT_ALL;
                    }
                    self.send(now);
                    return SENDS;
                }
            }
            0x0C => {
                let was_at_work = self.out.is_some() || self.fetches;
                (self.sends_on, self.fetches) = (false, false);
                if self.has_lists() {
                    if !was_at_work {
                        return STOPPED;
                    }
                    // The byte on its way still goes out, and then it tells.
                    self.lists[1].amount = self.lists[1].done();
                    self.lists[1].left = 0;
                }
            }
            0x1C => (self.sends_on, self.hears_on) = (false, false),
            0x2C => {
                // What came after the list was closed goes to a new one.
                self.lists[0].begin();
                self.lists[0].amount = 0;
                return HEARD_ALL;
            }
            _ => {}
        }
        0
    }

    fn tell(&mut self, block: Block, _now: u64) {
        self.shorts = block.shorts;
    }

    fn next(&self) -> u64 {
        let mut next = self.late.unwrap_or(u64::MAX);
        if let Some((_, begun, _)) = self.out {
            let count = if self.is_watched { self.passed.min(self.count()) } else { self.count() };
            next = next.min(begun + self.bit() * u64::from(count));
        }
        if let Some((begun, count, _)) = self.comes {
            next = next.min(begun + self.bit() / 2 + self.bit() * u64::from(count));
        }
        next.min(self.typing.map_or(u64::MAX, |t| t.0))
    }

    fn look(&mut self, now: u64) -> Events {
        let mut events = 0;
        if let Some((_, begun, byte)) = self.out {
            let count = (now.saturating_sub(begun) / self.bit()) as u32;
            self.passed = count + 1;
            if count >= self.count() {
                self.out = None;
                self.said.push(byte);
                events |= SENT;
                if self.has_lists() && self.lists[1].left == 0 {
                    if self.sends_on {
                        self.lists[1].amount = self.lists[1].done();
                        events |= SENT_ALL;
                    } else {
                        events |= SENT_ALL | STOPPED;
                    }
                }
                self.send(now);
            }
        }
        if let Some((begun, count, bits)) = self.comes
            && begun + self.bit() / 2 + self.bit() * u64::from(count) <= now
        {
            let bits = bits | u32::from(self.level) << count;
            let last = 9 + u32::from(self.has_parity());
            if count == 0 && self.level {
                self.comes = None;
            } else if count == last {
                self.comes = None;
                let byte = (bits >> 1) as u8;
                let is_even = !self.has_parity() || self.parity(byte) == bits >> 9 & 1;
                let is_break = bits == 0;
                let flags = u32::from(!is_even) << 1 | u32::from(!self.level) << 2 | u32::from(is_break) << 3;
                events |= self.came(byte, flags);
            } else {
                self.comes = Some((begun, count + 1, bits));
            }
        }
        if let Some((_, byte)) = self.typing.filter(|t| t.0 <= now) {
            self.typing = None;
            events |= self.came(byte, 0);
        }
        if self.late.is_some_and(|at| at <= now) {
            self.late = None;
            events |= self.end_hearing();
        }
        self.listen(now);
        events
    }

    fn wants(&mut self) -> Option<Want> {
        if std::mem::take(&mut self.fetches) {
            return self.lists[1].step(1).map(|at| Want::Read(at, 0));
        }
        if self.has_lists() && self.lists[0].is_open && self.lists[0].left > 0 {
            let byte = self.heard.pop_front()?;
            return self.lists[0].step(1).map(|at| Want::Write(at, 0, byte.into()));
        }
        None
    }

    fn take(&mut self, value: u32, now: u64) -> Events {
        self.go(value as u8, now);
        0
    }

    fn put(&mut self, now: u64) -> Events {
        if self.has_lists() && self.lists[0].is_open && self.lists[0].left == 0 {
            let mut events = self.close();
            if self.shorts & 1 << 5 != 0 {
                events |= self.open();
            } else if self.shorts & 1 << 6 != 0 {
                self.late = Some(now);
            }
            return events;
        }
        0
    }

    fn pins(&self) -> &[u32] {
        if self.mode == 0 { &[] } else { &self.pins }
    }

    fn level(&self, k: usize, now: u64) -> Option<bool> {
        match k {
            SEND => {
                let Some((bits, begun, _)) = self.out else { return Some(true) };
                let k = now.saturating_sub(begun) / self.bit();
                Some(k > 15 || bits >> k & 1 != 0)
            }
            RTS => Some(!self.hears_on || self.heard.len() > 3),
            _ => None,
        }
    }

    fn see(&mut self, k: usize, level: bool, now: u64) -> Events {
        match k {
            HEAR => {
                if self.level && !level && self.comes.is_none() && self.hears_on() {
                    self.comes = Some((now, 0, 0));
                }
                self.level = level;
            }
            CTS => {
                self.is_held = level;
                self.send(now);
                return if level { MAY << 1 } else { MAY };
            }
            _ => {}
        }
        0
    }

    fn watched(&mut self, is: bool) {
        self.is_watched = is;
    }
}

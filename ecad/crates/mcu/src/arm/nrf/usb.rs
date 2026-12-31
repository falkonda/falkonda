//! The USB port of an nRF52 as a device. The computer at its other end is [`Host`].

use super::{Block, Events, US, Unit, Want};
use crate::host::{Came, Device, Host};
use std::collections::VecDeque;

const RESET: Events = 1;
const STARTED: Events = 1 << 1;
const DONE: Events = 1 << 10;
const FRAME: Events = 1 << 21;
const NEWS: Events = 1 << 22;
const SETUP: Events = 1 << 23;
const DATA: Events = 1 << 24;

#[derive(Clone, Debug)]
pub(super) struct Usb {
    wires: Wires,
    host: Host,
    is_on: bool,
    is_up: bool,
    pub has_computer: bool,
    /// Why the event for news came.
    causes: u32,
    shorts: u32,
    has_frames: bool,
    /// Ends whose bytes are to be moved: eight that go to the computer, then eight that come from there.
    waits: VecDeque<usize>,
    moved: u32,
}

/// One end: its place in memory, and the bytes that it holds.
#[derive(Clone, Copy, Debug)]
struct End {
    at: u32,
    most: u32,
    amount: u32,
    bytes: [u8; 64],
    size: u32,
    /// For the computer they lie ready. From there, there is room for them.
    is_ready: bool,
    is_stalled: bool,
}

/// The side of the chip.
#[derive(Clone, Debug)]
struct Wires {
    ends: [End; 16],
    on: [u32; 2],
    setup: [u8; 8],
    /// The end of a request may come, or it was refused.
    may_end: bool,
    is_refused: bool,
    address: u32,
    data: u32,
    status: u32,
    events: Events,
}

const EMPTY: End = End { at: 0, most: 0, amount: 0, bytes: [0; 64], size: 0, is_ready: false, is_stalled: false };

impl Wires {
    /// Whether the data of the request goes to the computer.
    fn gives(&self) -> bool {
        self.setup[0] & 0x80 != 0 && (self.setup[6] | self.setup[7]) != 0
    }

    fn end(&mut self) -> Came {
        if std::mem::take(&mut self.may_end) { Came::Bytes(Vec::new()) } else { Came::Later }
    }
}

impl Device for Wires {
    fn reset(&mut self) {
        for end in &mut self.ends {
            (end.is_ready, end.is_stalled, end.size) = (false, false, 0);
        }
        (self.address, self.data, self.status) = (0, 0, 0);
        self.events |= RESET;
    }

    fn ask(&mut self, bytes: [u8; 8]) {
        self.setup = bytes;
        (self.ends[0].is_ready, self.ends[8].is_ready) = (false, false);
        (self.is_refused, self.may_end) = (false, false);
        if bytes[..2] == [0, 5] {
            // It takes its address by itself.
            self.address = bytes[2].into();
            self.may_end = true;
        }
        self.events |= SETUP;
    }

    fn get(&mut self, end: u8) -> Came {
        let k = usize::from(end & 7);
        if k == 0 && self.is_refused || self.ends[k].is_stalled {
            return Came::Refused;
        }
        if k == 0 && !self.gives() {
            return self.end();
        }
        let e = &mut self.ends[k];
        if !e.is_ready || k > 0 && self.on[0] >> k & 1 == 0 {
            return Came::Later;
        }
        e.is_ready = false;
        let bytes = e.bytes[..e.size as usize].to_vec();
        if k == 0 {
            self.events |= DONE;
        } else {
            self.data |= 1 << k;
            self.events |= DATA;
        }
        Came::Bytes(bytes)
    }

    fn give(&mut self, end: u8, bytes: &[u8]) -> Came {
        let k = usize::from(end & 7);
        if k == 0 && self.is_refused || self.ends[8 + k].is_stalled {
            return Came::Refused;
        }
        if k == 0 && self.gives() {
            return self.end();
        }
        let e = &mut self.ends[8 + k];
        if !e.is_ready || k > 0 && self.on[1] >> k & 1 == 0 {
            return Came::Later;
        }
        (e.is_ready, e.size) = (false, bytes.len() as u32);
        e.bytes[..bytes.len()].copy_from_slice(bytes);
        if k == 0 {
            self.events |= DONE;
        } else {
            self.data |= 1 << (16 + k);
            self.events |= DATA;
        }
        Came::Bytes(Vec::new())
    }
}

impl Usb {
    pub fn new() -> Usb {
        Usb {
            wires: Wires {
                ends: [EMPTY; 16],
                on: [1; 2],
                setup: [0; 8],
                may_end: false,
                is_refused: false,
                address: 0,
                data: 0,
                status: 0,
                events: 0,
            },
            host: Host::new(US),
            is_on: false,
            is_up: false,
            has_computer: true,
            causes: 0,
            shorts: 0,
            has_frames: false,
            waits: VecDeque::new(),
            moved: 0,
        }
    }

    /// After a reset the computer has to find it again, but what was said stays.
    pub fn keep(&mut self, old: &mut Usb) {
        self.host.said = std::mem::take(&mut old.host.said);
        self.has_computer = old.has_computer;
    }

    /// Whether a program is at work with a serial port here.
    pub fn is_open(&self) -> bool {
        self.host.is_open()
    }

    pub fn is_on(&self) -> bool {
        self.is_on
    }

    pub fn hear(&mut self, bytes: &[u8], now: u64) {
        self.host.hear(bytes, now);
    }

    pub fn said(&mut self) -> &mut Vec<u8> {
        &mut self.host.said
    }

    /// What the wires have to tell, and what follows from it by itself.
    fn events(&mut self, now: u64) -> Events {
        let mut events = std::mem::take(&mut self.wires.events);
        if events & DONE != 0 {
            if self.shorts & 1 != 0 {
                events |= self.task(4, now);
            }
            if self.shorts & 2 != 0 {
                events |= self.task(0x28, now);
            }
            if self.shorts & 4 != 0 {
                events |= self.task(0x50, now);
            }
        }
        events
    }

    /// The bytes of an end have been moved.
    fn end(&mut self, now: u64) -> Events {
        let Some(k) = self.waits.pop_front() else { return 0 };
        let e = &mut self.wires.ends[k];
        (e.amount, e.is_ready) = (self.moved, true);
        if k < 8 {
            e.size = self.moved;
        } else if k == 8 {
            // The program has to ask for the next bytes of a request.
            e.is_ready = false;
        }
        self.moved = 0;
        self.host.stir(now);
        if k < 8 {
            return 1 << (2 + k);
        }
        let mut events = 1 << (12 + k - 8);
        if k == 8 && self.shorts & 8 != 0 {
            events |= self.task(0x50, now);
        }
        if k == 8 && self.shorts & 16 != 0 {
            events |= self.task(0x4C, now);
        }
        events
    }

    /// How many bytes the first end in the row moves.
    fn amount(&self, k: usize) -> u32 {
        let e = &self.wires.ends[k];
        if k < 8 { e.most.min(64) } else { e.most.min(e.size) }
    }
}

impl Unit for Usb {
    fn read(&mut self, at: u32, now: u64) -> u32 {
        let w = &self.wires;
        let k = (at as usize & 0x1F) / 4;
        match at {
            0x400 => self.causes,
            0x420..=0x43C => w.ends[k].is_stalled.into(),
            0x444..=0x460 => w.ends[8 + (at as usize - 0x444) / 4].is_stalled.into(),
            0x468 => w.status,
            0x46C => w.data,
            0x470 => w.address,
            0x480..=0x49C => w.setup[k].into(),
            0x4A0..=0x4BC => w.ends[8 + k].size,
            0x4C0 => 1 << 16,
            0x500 => self.is_on.into(),
            0x504 => self.is_up.into(),
            0x510 => w.on[0],
            0x514 => w.on[1],
            0x520 => {
                self.host.count(now);
                self.host.frame as u32 & 0x7FF
            },
            0x600..=0x69C | 0x700..=0x79C => {
                let (k, word) = ((at as usize & 0xFF) / 20, at % 0x100 % 20 / 4);
                let e = &w.ends[k + if at >= 0x700 { 8 } else { 0 }];
                [e.at, e.most, e.amount, 0, 0][word as usize]
            }
            _ => 0,
        }
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Events {
        let mut events = 0;
        let w = &mut self.wires;
        match at {
            0x400 => self.causes &= !value,
            0x468 => w.status &= !value,
            0x46C => w.data &= !value,
            0x4A0..=0x4BC => {
                // Whatever is written, there is room for the next bytes.
                w.ends[8 + (at as usize - 0x4A0) / 4].is_ready = true;
            }
            0x500 => {
                let was = std::mem::replace(&mut self.is_on, value & 1 != 0);
                if self.is_on && !was {
                    self.causes |= 1 << 11;
                    events |= NEWS;
                }
            }
            0x504 => self.is_up = value & 1 != 0,
            0x510 => w.on[0] = value & 0x1FF,
            0x514 => w.on[1] = value & 0x1FF,
            0x518 => {
                let k = (value & 7) as usize + if value & 0x80 != 0 { 0 } else { 8 };
                w.ends[k].is_stalled = value & 0x100 != 0;
            }
            0x600..=0x69C | 0x700..=0x79C => {
                let k = (at as usize & 0xFF) / 20 + if at >= 0x700 { 8 } else { 0 };
                match at % 0x100 % 20 {
                    0 => w.ends[k].at = value,
                    4 => w.ends[k].most = value & 0x7F,
                    _ => {}
                }
            }
            _ => {}
        }
        if self.host.plug(self.is_on && self.is_up && self.has_computer, now) {
            self.waits.clear();
            self.moved = 0;
        }
        self.host.stir(now);
        events
    }

    fn task(&mut self, at: u32, now: u64) -> Events {
        let mut events = 0;
        let k = at as usize / 4;
        match k {
            1..=8 | 10..=17 => {
                self.waits.push_back(if k < 9 { k - 1 } else { k - 2 });
                events = STARTED;
            }
            0x13 => self.wires.ends[8].is_ready = true,
            0x14 => self.wires.may_end = true,
            0x15 => self.wires.is_refused = true,
            _ => {}
        }
        self.host.stir(now);
        events
    }

    fn tell(&mut self, block: Block, now: u64) {
        self.shorts = block.shorts;
        self.has_frames = block.listens & FRAME != 0;
        // Those from before do not count.
        self.host.count(now);
    }

    fn next(&self) -> u64 {
        // The beat of its frames only if a program listens to it.
        self.host.next().min(if self.has_frames { self.host.next_frame() } else { u64::MAX })
    }

    fn look(&mut self, now: u64) -> Events {
        let was = self.host.frame;
        self.host.look(now, &mut self.wires);
        let is_new = self.has_frames && self.host.has_frames() && self.host.frame != was;
        self.events(now) | if is_new { FRAME } else { 0 }
    }

    fn wants(&mut self) -> Option<Want> {
        let k = *self.waits.front()?;
        let e = &self.wires.ends[k];
        let at = e.at.wrapping_add(self.moved);
        if self.amount(k) == 0 {
            return Some(Want::Nothing);
        }
        if k < 8 {
            return Some(Want::Read(at, 0));
        }
        let byte = e.bytes[self.moved as usize & 63];
        Some(Want::Write(at, 0, byte.into()))
    }

    fn take(&mut self, value: u32, now: u64) -> Events {
        let Some(&k) = self.waits.front() else { return 0 };
        if k >= 8 {
            return 0;
        }
        if self.moved < self.amount(k) {
            self.wires.ends[k].bytes[self.moved as usize & 63] = value as u8;
            self.moved += 1;
        }
        if self.moved >= self.amount(k) { self.end(now) } else { 0 }
    }

    fn put(&mut self, now: u64) -> Events {
        let Some(&k) = self.waits.front() else { return 0 };
        self.moved = (self.moved + 1).min(self.amount(k));
        if self.moved >= self.amount(k) { self.end(now) } else { 0 }
    }
}

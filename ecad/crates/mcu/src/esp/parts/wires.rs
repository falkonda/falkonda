//! The part that leads a bus of two wires (I2C). It works bit by bit on the pins: what is on the bus holds
//! the wires itself, and how fast they rise is the matter of their resistors.

use super::super::model::Model;
use super::{Parts, base, due, source};
use std::collections::VecDeque;

/// The registers of each one, its clock, its interrupt, its moment, and the signals of its wires. Only some
/// chips have a second one.
struct Way {
    at: u32,
    clock: u32,
    source: u8,
    moment: usize,
    wires: [u8; 2],
}

const WAYS: [Way; 2] = [
    Way { at: base::WIRES, clock: 0x24, source: source::WIRES, moment: due::WIRES, wires: [45, 46] },
    Way { at: base::MORE_WIRES, clock: 0x1E4, source: source::MORE_WIRES, moment: due::MORE_WIRES, wires: [55, 56] },
];
const CLOCK: usize = 0;
const DATA: usize = 1;
/// Bytes that wait, on each side.
const ROOM: usize = 32;

mod tells {
    pub const FULL: u32 = 1;
    pub const EMPTY: u32 = 1 << 1;
    pub const LOST: u32 = 1 << 2;
    pub const END: u32 = 1 << 3;
    pub const TAKEN: u32 = 1 << 5;
    pub const DONE: u32 = 1 << 7;
    pub const LATE: u32 = 1 << 8;
    pub const BEGUN: u32 = 1 << 9;
    pub const REFUSED: u32 = 1 << 10;
}

/// What it does next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Now {
    #[default]
    Rests,
    /// Looks at the next command.
    Command,
    /// A start: both wires let go, the data wire down, the clock down.
    Start(u8),
    Stop(u8),
    /// A bit: the clock is down and the data wire is set; the clock is let go; it is up; it ends.
    Set,
    Release,
    Wait,
    Sample,
    Fall,
}

#[derive(Clone, Debug, Default)]
pub struct Wires {
    does: Now,
    command: u32,
    /// Bytes left of a command, bits done of a byte, and the byte.
    left: u32,
    bit: u32,
    byte: u32,
    /// The clock wire is held down between commands.
    holds: bool,
    waits_since: u64,
    out: VecDeque<u8>,
    into: VecDeque<u8>,
    refused: bool,
    tells: u32,
}

const WRITE: u32 = 1;
const STOP: u32 = 2;
const READ: u32 = 3;
const END: u32 = 4;
const START: u32 = 6;

impl Parts {
    fn wires_step(&self, n: usize) -> f64 {
        if self.model().is_older() {
            // The ESP32-S2 can choose a clock of 1 MHz.
            let is_slow = self.model() == Model::S2 && !self.has(WAYS[n].at + 0x04, 11);
            return super::HZ as f64 / if is_slow { 1e6 } else { self.first_bus() };
        }
        let from = self.has(base::CLOCKS + WAYS[n].clock, 20);
        let from = if from { self.speeds().own } else { self.speeds().quartz };
        let clock = self.get(base::CLOCKS + WAYS[n].clock);
        let (a, b) = (f64::from(clock & 63), f64::from(clock >> 6 & 63));
        let by = f64::from((clock >> 12 & 0xFF) + 1) + if a > 0.0 { b / a } else { 0.0 };
        by * super::HZ as f64 / from
    }

    /// Ticks of what a register says, in cycles of its clock.
    fn wires_time(&self, n: usize, k: u32, more: u32) -> u64 {
        let most = if self.model().is_older() { 0x3FFF } else { 0x1FF };
        let cycles = (self.get(WAYS[n].at + k) & most) + more;
        (f64::from(cycles) * self.wires_step(n)).max(1.0) as u64
    }

    fn command(&self, n: usize) -> u32 {
        let command = self.get(WAYS[n].at + 0x58 + self.wires[n].command * 4);
        if !self.model().is_older() {
            return command;
        }
        let does = [START, WRITE, READ, STOP, END, 0, 0, 0][(command >> 11 & 7) as usize];
        command & !(7 << 11) | does << 11
    }

    /// How many commands there is room for.
    fn commands(&self) -> u32 {
        if self.model().is_older() { 16 } else { 8 }
    }

    fn high_time(&self, n: usize) -> u64 {
        let high = self.get(WAYS[n].at + 0x38);
        let cycles = match self.model() {
            Model::First => (high & 0x3FFF) + 1,
            Model::S2 => (high & 0x3FFF) + (high >> 14 & 0x3FFF) + 1,
            _ => (high & 0x1FF) + (high >> 9 & 0x7F) + 1,
        };
        (f64::from(cycles) * self.wires_step(n)) as u64
    }

    pub(super) fn wires_move(&mut self, n: usize, now: u64) {
        let mut wait = 0;
        // Several steps can fall on one moment.
        while wait == 0 && self.wires[n].does != Now::Rests {
            wait = self.wire_step(n, now);
        }
        let next = if self.wires[n].does == Now::Rests { u64::MAX } else { now + wait };
        self.set_due(WAYS[n].moment, next);
        self.tell_wires(n);
    }

    /// Does one step, and says how long it takes until the next.
    fn wire_step(&mut self, n: usize, now: u64) -> u64 {
        let low = self.wires_time(n, 0x00, 1);
        let hold = self.wires_time(n, 0x30, 1).min(low);
        match self.wires[n].does {
            Now::Rests => 0,
            Now::Command => {
                if self.wires[n].command >= self.commands() {
                    self.wires[n].does = Now::Rests;
                    return 0;
                }
                let command = self.command(n);
                self.wires[n].left = command & 0xFF;
                match command >> 11 & 7 {
                    START => self.wires[n].does = Now::Start(0),
                    STOP => self.wires[n].does = Now::Stop(0),
                    END => {
                        self.command_done(n);
                        self.wires[n].tells |= tells::END;
                        self.wires[n].does = Now::Rests;
                    }
                    WRITE | READ if self.wires[n].left > 0 => {
                        (self.wires[n].bit, self.wires[n].byte) = (0, 0);
                        self.wires[n].does = Now::Set;
                    }
                    _ => self.command_done(n),
                }
                0
            }
            Now::Start(0) => {
                self.wires[n].does = Now::Start(1);
                if self.wires[n].holds {
                    self.put_signal(WAYS[n].wires[DATA], true, now);
                    low
                } else {
                    0
                }
            }
            Now::Start(1) => {
                self.put_signal(WAYS[n].wires[CLOCK], true, now);
                self.wires[n].does = Now::Start(2);
                if self.wires[n].holds { self.wires_time(n, 0x44, 1) } else { 0 }
            }
            Now::Start(2) => {
                if !self.input(WAYS[n].wires[DATA]) || !self.input(WAYS[n].wires[CLOCK]) {
                    // Somebody else has the bus, or holds a wire down.
                    self.wires[n].tells |= tells::TAKEN;
                    self.wires[n].does = Now::Rests;
                    self.wires[n].holds = false;
                    return 0;
                }
                self.put_signal(WAYS[n].wires[DATA], false, now);
                self.wires[n].does = Now::Start(3);
                self.wires_time(n, 0x40, 1)
            }
            Now::Start(_) => {
                self.put_signal(WAYS[n].wires[CLOCK], false, now);
                self.wires[n].holds = true;
                self.wires[n].tells |= tells::BEGUN;
                self.command_done(n);
                0
            }
            Now::Stop(0) => {
                self.wires[n].does = Now::Stop(1);
                hold
            }
            Now::Stop(1) => {
                self.put_signal(WAYS[n].wires[DATA], false, now);
                self.wires[n].does = Now::Stop(2);
                low - hold
            }
            Now::Stop(2) => {
                self.put_signal(WAYS[n].wires[CLOCK], true, now);
                self.wires[n].does = Now::Stop(3);
                self.wires_time(n, 0x4C, 1)
            }
            Now::Stop(3) => {
                self.put_signal(WAYS[n].wires[DATA], true, now);
                self.wires[n].does = Now::Stop(4);
                self.wires_time(n, 0x48, 1)
            }
            Now::Stop(_) => {
                self.wires[n].holds = false;
                self.wires[n].tells |= tells::DONE;
                self.command_done(n);
                self.wires[n].does = Now::Rests;
                0
            }
            Now::Set if self.wires[n].bit == 0 && self.wires[n].byte == 0 => {
                // The byte that comes next: one bit above it says that it is there.
                let is_read = self.command(n) >> 11 & 7 == READ;
                self.wires[n].byte = 0x100
                    | if is_read {
                        0
                    } else {
                        match self.wires[n].out.pop_front() {
                            Some(byte) => byte.into(),
                            None => {
                                // It has nothing to send and holds the clock until it has.
                                self.wires[n].byte = 0;
                                return low;
                            }
                        }
                    };
                hold
            }
            Now::Set => {
                let command = self.command(n);
                let is_read = command >> 11 & 7 == READ;
                let level = match (self.wires[n].bit, is_read) {
                    (8, true) => command >> 10 & 1 != 0,
                    (8, false) | (_, true) => true,
                    (k, false) => self.wires[n].byte >> (7 - k) & 1 != 0,
                };
                self.put_signal(WAYS[n].wires[DATA], level, now);
                self.wires[n].does = Now::Release;
                (low - hold).max(1)
            }
            Now::Release => {
                self.put_signal(WAYS[n].wires[CLOCK], true, now);
                self.wires[n].does = Now::Wait;
                self.wires[n].waits_since = now;
                (self.wires_step(n) * 3.0) as u64
            }
            Now::Wait => {
                if self.input(WAYS[n].wires[CLOCK]) {
                    self.wires[n].does = Now::Sample;
                    return self.high_time(n) / 2;
                }
                let limit = self.get(WAYS[n].at + 0x0C);
                let (cycles, is_on) = match self.model() {
                    Model::First => (limit & 0xF_FFFF, limit & 0xF_FFFF != 0),
                    Model::S2 => (limit & 0xFF_FFFF, limit >> 24 & 1 != 0),
                    _ => (1u32 << (limit & 31).min(22), limit >> 5 & 1 != 0),
                };
                let ticks = f64::from(cycles) * self.wires_step(n);
                if is_on && (now - self.wires[n].waits_since) as f64 > ticks {
                    self.wires[n].tells |= tells::LATE;
                    self.wires[n].does = Now::Rests;
                    self.wires[n].holds = false;
                    return 0;
                }
                (self.wires_step(n) * 2.0) as u64
            }
            Now::Sample => {
                let level = self.input(WAYS[n].wires[DATA]);
                let command = self.command(n);
                let is_read = command >> 11 & 7 == READ;
                match (self.wires[n].bit, is_read) {
                    (0..=7, true) => {
                        self.wires[n].byte |= u32::from(level) << (7 - self.wires[n].bit);
                    }
                    (8, false) => {
                        // The manual says 0 for an answer. `esp-hal`, which is tried on real chips, takes a 0 at the
                        // end for a mistake, so it is the other way round.
                        self.set(WAYS[n].at + 8, u32::from(!level));
                        let should = command >> 9 & 1 != 0;
                        self.wires[n].refused = command >> 8 & 1 != 0 && level != should;
                    }
                    _ => {}
                }
                self.wires[n].does = Now::Fall;
                let high = self.high_time(n);
                high - high / 2
            }
            Now::Fall => {
                self.put_signal(WAYS[n].wires[CLOCK], false, now);
                self.wires[n].does = Now::Set;
                self.wires[n].bit += 1;
                if self.wires[n].bit <= 8 {
                    return hold;
                }
                if self.command(n) >> 11 & 7 == READ {
                    if self.wires[n].into.len() < ROOM {
                        self.wires[n].into.push_back(self.wires[n].byte as u8);
                    } else {
                        self.wires[n].tells |= tells::LOST;
                    }
                }
                (self.wires[n].bit, self.wires[n].byte) = (0, 0);
                self.wires[n].left -= 1;
                if self.wires[n].refused {
                    self.wires[n].refused = false;
                    self.wires[n].tells |= tells::REFUSED;
                    self.wires[n].does = Now::Stop(0);
                } else if self.wires[n].left == 0 {
                    self.command_done(n);
                }
                0
            }
        }
    }

    fn command_done(&mut self, n: usize) {
        let k = self.wires[n].command.min(self.commands() - 1);
        let at = WAYS[n].at + 0x58 + k * 4;
        self.set(at, self.get(at) | 1 << 31);
        self.wires[n].command = k + 1;
        self.wires[n].does = Now::Command;
    }

    fn tell_wires(&mut self, n: usize) {
        let conf = self.get(WAYS[n].at + 0x18);
        let w = &mut self.wires[n];
        if w.into.len() as u32 > conf & 31 {
            w.tells |= tells::FULL;
        }
        if (w.out.len() as u32) < conf >> 5 & 31 {
            w.tells |= tells::EMPTY;
        }
        let told = w.tells & self.get(WAYS[n].at + 0x28);
        self.raise(WAYS[n].source, told != 0);
    }

    pub(super) fn read_wires(&mut self, n: usize, k: u32) -> u32 {
        match k {
            0x08 => {
                let w = &self.wires[n];
                let is_busy = w.does != Now::Rests;
                self.get(WAYS[n].at + 8) & 1
                    | u32::from(is_busy) << 4
                    | (w.into.len() as u32) << 8
                    | (w.out.len() as u32) << 18
            }
            0x1C => {
                let byte = self.wires[n].into.pop_front().unwrap_or(0);
                self.tell_wires(n);
                byte.into()
            }
            0x20 => self.wires[n].tells,
            0x2C => self.wires[n].tells & self.get(WAYS[n].at + 0x28),
            _ => self.get(WAYS[n].at + k),
        }
    }

    pub(super) fn write_wires(&mut self, n: usize, k: u32, value: u32, now: u64) {
        let at = WAYS[n].at + k;
        match k {
            0x04 => {
                self.set(at, value & !(1 << 5 | 3 << 10));
                if value >> 10 & 1 != 0 {
                    self.start_wires(n, now);
                }
                if value >> 5 & 1 != 0 && value >> 4 & 1 != 0 {
                    self.wires[n].command = 0;
                    self.wires[n].does = Now::Command;
                    self.set_due(WAYS[n].moment, now + self.wires_step(n) as u64);
                }
            }
            0x18 => {
                self.set(at, value & !(3 << 12));
                if value >> 12 & 1 != 0 {
                    self.wires[n].into.clear();
                }
                if value >> 13 & 1 != 0 {
                    self.wires[n].out.clear();
                }
            }
            0x1C => {
                if self.wires[n].out.len() < ROOM {
                    self.wires[n].out.push_back(value as u8);
                }
            }
            0x24 => self.wires[n].tells &= !value,
            0x80 => {
                self.set(at, value & !1);
                if value & 1 != 0 {
                    // Pulses on the clock, for something that hangs.
                    self.wires[n].holds = false;
                }
            }
            0x08 | 0x20 | 0x2C => {}
            _ => self.set(at, value),
        }
        self.tell_wires(n);
    }

    pub(super) fn start_wires(&mut self, n: usize, now: u64) {
        self.wires[n] = Wires::default();
        self.set_due(WAYS[n].moment, u64::MAX);
        self.put_signal(WAYS[n].wires[CLOCK], true, now);
        self.put_signal(WAYS[n].wires[DATA], true, now);
    }
}

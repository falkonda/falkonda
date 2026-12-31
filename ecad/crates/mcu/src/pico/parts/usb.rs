//! The USB port as a device. The computer at its other end is [`Host`].

use crate::host::{Came, Device, Host};
use crate::pico::TICKS;

const US: u64 = (TICKS / 1e6) as u64;
const ROOM: usize = 4096;

mod status {
    pub const VBUS: u32 = 1;
    pub const CONNECTED: u32 = 1 << 16;
    pub const SETUP: u32 = 1 << 17;
    pub const DONE: u32 = 1 << 18;
    pub const RESET: u32 = 1 << 19;
    pub const ACK: u32 = 1 << 30;
}

#[derive(Clone, Debug)]
pub(super) struct Usb {
    wires: Wires,
    host: Host,
}

/// The side of the chip.
#[derive(Clone, Debug)]
struct Wires {
    memory: Box<[u8; ROOM]>,
    words: [u32; 40],
    status: u32,
    buffers: u32,
    stalls: u32,
    /// Which of its two buffers each way uses next.
    second: u32,
    /// The program has taken note that the plug is in. Zephyr does, and it is told only once.
    knows_power: bool,
}

impl Wires {
    fn word(&self, at: usize) -> u32 {
        u32::from_le_bytes([0, 1, 2, 3].map(|k| self.memory[(at + k) % ROOM]))
    }

    fn set_word(&mut self, at: usize, value: u32) {
        for (k, b) in value.to_le_bytes().into_iter().enumerate() {
            self.memory[(at + k) % ROOM] = b;
        }
    }

    /// The buffer of one way that comes next: where its half of the control is, and where its bytes are.
    fn buffer(&mut self, way: usize) -> (usize, usize, u32) {
        let at = 0x80 + way * 4;
        let control = self.word(at);
        if control >> 12 & 1 != 0 {
            self.second &= !(1 << way);
            self.set_word(at, control & !(1 << 12));
        }
        let ways = if way < 2 { self.words[19] & 1 << 30 } else { self.word(way * 4) };
        let base = if way < 2 { 0x100 } else { (ways & 0xFFC0) as usize };
        let is_double = ways >> 30 & 1 != 0;
        let k = if is_double { (self.second >> way & 1) as usize } else { 0 };
        (at + 2 * k, base + 64 * k, ways)
    }

    fn used(&mut self, way: usize, at: usize, control: u32, ways: u32) {
        let [low, high] = (control as u16).to_le_bytes();
        (self.memory[at], self.memory[at + 1]) = (low, high);
        let second = self.second >> way & 1 != 0;
        self.second ^= u32::from(ways >> 30 & 1 != 0) << way;
        let tells = if way < 2 { self.words[19] } else { ways };
        if tells >> 29 & 1 != 0 || tells >> 28 & 1 != 0 && second {
            self.buffers |= 1 << way;
        }
        self.status |= if control >> 14 & 1 != 0 { status::DONE } else { 0 } | status::ACK;
    }

    fn half(&self, at: usize) -> u32 {
        u16::from_le_bytes([self.memory[at], self.memory[at + 1]]).into()
    }

    fn is_refused(&self, way: usize, control: u32) -> bool {
        control >> 11 & 1 != 0 && (way > 1 || self.words[26] >> way & 1 != 0)
    }
}

impl Device for Wires {
    fn reset(&mut self) {
        self.status |= status::RESET | status::CONNECTED;
    }

    fn ask(&mut self, bytes: [u8; 8]) {
        self.memory[..8].copy_from_slice(&bytes);
        self.status |= status::SETUP;
        self.words[26] &= !3;
    }

    fn get(&mut self, end: u8) -> Came {
        let way = usize::from(end & 15) * 2;
        let (at, from, ways) = self.buffer(way);
        let control = self.half(at);
        if self.is_refused(way, control) {
            return Came::Refused;
        }
        if control >> 10 & 1 == 0 || control >> 15 & 1 == 0 {
            return Came::Later;
        }
        let bytes = (0..(control & 0x3FF) as usize).map(|k| self.memory[(from + k) % ROOM]).collect();
        self.used(way, at, control & !(1 << 15 | 1 << 10), ways);
        Came::Bytes(bytes)
    }

    fn give(&mut self, end: u8, bytes: &[u8]) -> Came {
        let way = usize::from(end & 15) * 2 + 1;
        let (at, to, ways) = self.buffer(way);
        let control = self.half(at);
        if self.is_refused(way, control) {
            return Came::Refused;
        }
        if control >> 10 & 1 == 0 {
            return Came::Later;
        }
        for (k, b) in bytes.iter().enumerate() {
            self.memory[(to + k) % ROOM] = *b;
        }
        self.used(way, at, control & !(1 << 10 | 0x3FF) | 1 << 15 | bytes.len() as u32, ways);
        Came::Bytes(Vec::new())
    }
}

impl Usb {
    pub fn new() -> Usb {
        Usb {
            wires: Wires {
                memory: Box::new([0; ROOM]),
                words: [0; 40],
                status: 0,
                buffers: 0,
                stalls: 0,
                second: 0,
                knows_power: false,
            },
            host: Host::new(US),
        }
    }

    /// Whether a program is at work with a serial port here.
    pub fn is_open(&self) -> bool {
        self.host.is_open()
    }

    pub fn is_host(&self) -> bool {
        self.wires.words[16] & 2 != 0
    }

    pub fn hear(&mut self, bytes: &[u8], now: u64) {
        self.host.hear(bytes, now);
    }

    pub fn said(&mut self) -> &mut Vec<u8> {
        &mut self.host.said
    }

    pub fn next(&self) -> u64 {
        // The beat of its frames only if a program listens to it.
        let beats = self.wires.words[36] >> 17 & 1 != 0;
        self.host.next().min(if beats { self.host.next_frame() } else { u64::MAX })
    }

    pub fn look(&mut self, now: u64) {
        self.host.look(now, &mut self.wires);
    }

    fn raw(&self) -> u32 {
        let s = self.wires.status;
        let bit = |is: bool, k: u32| u32::from(is) << k;
        bit(s & status::DONE != 0, 3)
            | bit(self.wires.buffers != 0, 4)
            | bit(self.status_now() & status::VBUS != 0 && !self.wires.knows_power, 11)
            | bit(s & status::RESET != 0, 12)
            | bit(s & status::CONNECTED != 0, 13)
            | bit(s & status::SETUP != 0, 16)
            | bit(self.host.has_frames() && self.host.frame != u64::from(self.wires.words[18]), 17)
            | bit(self.wires.stalls != 0, 19)
    }

    fn status_now(&self) -> u32 {
        // The program can say by itself that the plug is in, or a pin does.
        let power = self.wires.words[30];
        let is_in = power >> 3 & 1 == 0 || power >> 2 & 1 != 0;
        self.wires.status | if is_in { status::VBUS } else { 0 } | 1 << 2
    }

    pub fn line(&self) -> bool {
        self.raw() & self.wires.words[36] | self.wires.words[37] != 0
    }

    pub fn read_memory(&self, at: u32) -> u32 {
        self.wires.word(at as usize & !3)
    }

    pub fn write_memory(&mut self, at: u32, bytes: &[u8], now: u64) {
        for (k, b) in bytes.iter().enumerate() {
            self.wires.memory[(at as usize + k) % ROOM] = *b;
        }
        if at < 0x100 {
            self.host.stir(now);
        }
    }

    pub fn read(&mut self, at: u32) -> u32 {
        let words = &mut self.wires.words;
        match at {
            0x48 => {
                words[18] = self.host.frame as u32;
                self.host.frame as u32 & 0x7FF
            }
            0x50 => self.status_now(),
            0x58 => self.wires.buffers,
            0x5C => self.wires.second,
            0x64 => words[24],
            0x70 => self.wires.stalls,
            0x8C => self.raw(),
            0x98 => self.raw() & self.wires.words[36] | self.wires.words[37],
            _ => words[at as usize / 4 % 40],
        }
    }

    pub fn write(&mut self, at: u32, value: u32, now: u64) {
        let w = &mut self.wires;
        match at {
            0x50 => {
                w.status &= !value;
                w.knows_power |= value & status::VBUS != 0;
            }
            0x58 => w.buffers &= !value,
            0x70 => w.stalls &= !value,
            0x64 | 0x8C | 0x98 | 0x48 => {}
            _ => w.words[at as usize / 4 % 40] = value,
        }
        if self.status_now() & status::VBUS == 0 {
            self.wires.knows_power = false;
        }
        let w = &self.wires;
        let is_plugged = w.words[16] & 3 == 1 && w.words[19] >> 16 & 1 != 0;
        if self.host.plug(is_plugged, now) {
            self.wires.second = 0;
        }
        self.host.stir(now);
    }
}

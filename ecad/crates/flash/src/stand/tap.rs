//! Four wires of a probe, JTAG (IEEE 1149.1), and what is behind them: the debug port of ARM (IHI 0031, "JTAG-DP"), or
//! that of a RISC-V processor ("RISC-V External Debug Support", version 0.13) with its way to the memory.

use super::{board::Board, wire::Wire};
use ecad_mcu::{Chip, EspModel};

/// The sixteen states, in the order of the standard: first those before any scan, then seven for data and seven for
/// instructions.
#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Reset,
    Idle,
    /// Select, capture, shift, first exit, pause, second exit, update, and whether it is the row for instructions.
    Scan(u8, bool),
}

/// One of those in the chain, the one next to the probe's input first.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Arm,
    /// The pins of an STM32, which nobody asks here.
    Pins,
    Risc,
}

struct Device {
    kind: Kind,
    number: u32,
    /// Bits of an instruction, the one that holds, and what is shifted.
    length: u32,
    instruction: u32,
    shift: u64,
    /// Bits of what is shifted.
    bits: u32,
}

pub struct Tap {
    state: State,
    chain: Vec<Device>,
    arm: Wire,
    /// What the last access gave.
    last: u32,
    risc: Risc,
}

/// The debug module of a RISC-V processor, as far as it reads and writes memory while the program runs.
#[derive(Default)]
struct Risc {
    control: u32,
    /// `sbcs`, where it reads next, and what it has read.
    bus: u32,
    at: u32,
    data: u32,
    /// What the next scan brings, and how it went.
    answer: u32,
    status: u32,
}

impl Tap {
    pub fn new(board: &Board) -> Tap {
        let device = |kind, number, length| Device { kind, number, length, instruction: 0, shift: 0, bits: length };
        let chain = match &board.chip {
            Chip::Stm32(c) if c.is_big() => vec![device(Kind::Arm, 0x4BA0_0477, 4), device(Kind::Pins, 0x0643_1041, 5)],
            Chip::Stm32(_) => vec![device(Kind::Arm, 0x3BA0_0477, 4), device(Kind::Pins, 0x1641_0041, 5)],
            Chip::Esp(c) => match c.model {
                EspModel::C6 => vec![device(Kind::Risc, 0x0000_DC25, 5)],
                EspModel::C3 => vec![device(Kind::Risc, 0x0000_5C25, 5)],
                EspModel::H2 => vec![device(Kind::Risc, 0x0001_0C25, 5)],
                _ => Vec::new(),
            },
            // These have only the two wires.
            _ => Vec::new(),
        };
        let mut tap = Tap { state: State::Reset, chain, arm: Wire::new(board), last: 0, risc: Risc::default() };
        tap.reset();
        tap
    }

    fn reset(&mut self) {
        for d in &mut self.chain {
            d.instruction = d.idcode();
        }
    }

    /// One clock. Gives the output as it was before the edge.
    pub fn clock(&mut self, tms: bool, tdi: bool, board: &mut Board) -> bool {
        if board.faults.is_off || self.chain.is_empty() {
            return true;
        }
        let mut out = true;
        if let State::Scan(2, _) = self.state {
            // Each passes its lowest bit on to the one before it.
            let mut input = tdi;
            for d in self.chain.iter_mut().rev() {
                let bit = d.shift & 1 != 0;
                d.shift = d.shift >> 1 | u64::from(input) << (d.bits - 1);
                input = bit;
            }
            out = input;
        }
        self.state = match (self.state, tms) {
            (State::Reset, true) => State::Reset,
            (State::Reset | State::Idle, false) => State::Idle,
            (State::Idle, true) => State::Scan(0, false),
            (State::Scan(0, false), true) => State::Scan(0, true),
            (State::Scan(0, true), true) => State::Reset,
            (State::Scan(0, i), false) => State::Scan(1, i),
            (State::Scan(1 | 2, i), false) => State::Scan(2, i),
            (State::Scan(1 | 2, i), true) => State::Scan(3, i),
            (State::Scan(3, i), false) => State::Scan(4, i),
            (State::Scan(4, i), false) => State::Scan(4, i),
            (State::Scan(4, i), true) => State::Scan(5, i),
            (State::Scan(5, i), false) => State::Scan(2, i),
            (State::Scan(3 | 5, i), true) => State::Scan(6, i),
            (State::Scan(_, _), true) => State::Scan(0, false),
            (State::Scan(_, _), false) => State::Idle,
        };
        match self.state {
            State::Reset => self.reset(),
            State::Scan(1, true) => {
                for d in &mut self.chain {
                    (d.shift, d.bits) = (1, d.length);
                }
            }
            State::Scan(6, true) => {
                for d in &mut self.chain {
                    d.instruction = d.shift as u32;
                }
            }
            State::Scan(1, false) => self.capture(),
            State::Scan(6, false) => self.update(board),
            _ => {}
        }
        out
    }

    fn capture(&mut self) {
        for d in &mut self.chain {
            (d.shift, d.bits) = match (d.kind, d.instruction) {
                (_, i) if i == d.idcode() => (d.number.into(), 32),
                // The answer to the one before, which went well (2).
                (Kind::Arm, 0xA | 0xB) => (u64::from(self.last) << 3 | 2, 35),
                (Kind::Arm, 0x8) => (0, 35),
                // Version 1, seven bits of an address, and no cycles of rest.
                (Kind::Risc, 0x10) => (u64::from(1 | 7u32 << 4 | self.risc.status << 10), 32),
                (Kind::Risc, 0x11) => (u64::from(self.risc.answer) << 2 | u64::from(self.risc.status), 41),
                _ => (0, 1),
            };
        }
    }

    fn update(&mut self, board: &mut Board) {
        for d in &self.chain {
            match (d.kind, d.instruction) {
                (Kind::Arm, i @ (0xA | 0xB)) => {
                    let (is_read, at, data) = (d.shift & 1 != 0, (d.shift as u32 >> 1 & 3) * 4, (d.shift >> 3) as u32);
                    self.last = self.arm.access(i == 0xB, is_read, at, data, board);
                }
                (Kind::Risc, 0x10) if d.shift >> 16 & 3 != 0 => self.risc.status = 0,
                (Kind::Risc, 0x11) => {
                    let (op, data, at) = (d.shift & 3, (d.shift >> 2) as u32, (d.shift >> 34) as u32 & 0x7F);
                    match op {
                        1 => self.risc.answer = self.risc.read(at, board),
                        2 => self.risc.write(at, data, board),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }
}

impl Device {
    fn idcode(&self) -> u32 {
        match self.kind {
            Kind::Arm => 0xE,
            Kind::Pins | Kind::Risc => 1,
        }
    }
}

impl Risc {
    /// Reads from the memory where `at` is, and goes on by a word if it should.
    fn load(&mut self, board: &mut Board) {
        match board.read(self.at) {
            Some(value) => self.data = value,
            // There is nothing at this address.
            None => self.bus |= 2 << 12,
        }
        if self.bus >> 16 & 1 != 0 {
            self.at = self.at.wrapping_add(4);
        }
    }

    fn read(&mut self, at: u32, board: &mut Board) -> u32 {
        match at {
            0x10 => self.control,
            // Runs, is known, and nobody has to say who he is. The version of the standard.
            0x11 => if self.control & 1 != 0 { 3 << 10 | 1 << 7 | 2 } else { 0 },
            // Version 1 of it, 32 bits of an address, words of 32 bits.
            0x38 => self.bus & 0x0071_F000 | 1 << 29 | 2 << 17 | 32 << 5 | 1 << 2,
            0x39 => self.at,
            0x3C => {
                let value = self.data;
                if self.bus >> 15 & 1 != 0 && self.bus >> 12 & 7 == 0 {
                    self.load(board);
                }
                value
            }
            _ => 0,
        }
    }

    fn write(&mut self, at: u32, value: u32, board: &mut Board) {
        match at {
            0x10 => self.control = value,
            0x38 => self.bus = value & 0x0017_8000 | self.bus & !value & 0x7000,
            0x39 => {
                self.at = value;
                if self.bus >> 20 & 1 != 0 && self.bus >> 12 & 7 == 0 {
                    self.load(board);
                }
            }
            0x3C => {
                if !board.write(self.at, 4, value) {
                    self.bus |= 2 << 12;
                }
            }
            _ => {}
        }
    }
}

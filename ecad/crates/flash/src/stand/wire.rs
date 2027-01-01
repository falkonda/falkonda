//! The two wires of a probe, SWD, bit by bit as ARM writes it down in IHI 0031 (ADIv5.2), and behind them the debug port
//! and the way to the memory of the chip.

use super::board::Board;

/// What wakes a port that sleeps ("Selection alert sequence"), the first bit lowest.
const ALERT: u128 = 0x19BC_0EA2_E3DD_AFE9_8685_2D95_6209_F392;

/// What the two wires are at.
#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    /// JTAG at first, or asleep. Only certain long patterns get it out of that.
    Deaf,
    /// Behind the alert. So many more bits, which say what to become.
    Alerted(u32, u32),
    Idle,
    /// Bits of a request so far, and how many.
    Asks(u32, u32),
    /// An answer: clocks since the request.
    Answers { request: u32, clock: u32, ack: u32, data: u32 },
}

/// One of the ports on the same wires. Chips with more than one tell them apart by a number.
struct Port {
    number: Option<u32>,
    select: u32,
    control: u32,
    /// What was read last.
    buffer: u32,
    /// The first access port: how wide and where.
    width: u32,
    at: u32,
    /// What Nordic has beside it: reset and erase.
    extra: u32,
}

pub struct Wire {
    state: State,
    ports: Vec<Port>,
    /// The one that listens, and whether it waits for its number to be read after a reset of the line.
    chosen: Option<usize>,
    is_fresh: bool,
    ones: u32,
    recent: u128,
    /// The line as the chip drives it, or none.
    line: Option<bool>,
    parity: u32,
}

const ERROR: u32 = 1 << 5;
const IS_READ: u32 = 1 << 2;

impl Wire {
    pub fn new(board: &Board) -> Wire {
        let numbers: &[Option<u32>] = if matches!(board.chip, ecad_mcu::Chip::Pico) {
            &[Some(0x0100_2927), Some(0x1100_2927), Some(0xF100_2927)]
        } else {
            &[None]
        };
        let port = |number: &Option<u32>| Port { number: *number, select: 0, control: 0, buffer: 0, width: 0, at: 0, extra: 0 };
        Wire {
            state: State::Deaf,
            ports: numbers.iter().map(port).collect(),
            chosen: None,
            is_fresh: false,
            ones: 0,
            recent: 0,
            line: None,
            parity: 0,
        }
    }

    /// The line was held high for long enough.
    fn begin(&mut self) {
        self.state = State::Idle;
        self.is_fresh = true;
        // With several on one line none of them listens until its number comes.
        self.chosen = (self.ports.len() == 1).then_some(0);
    }

    /// One clock. `out` is what the probe drives, if it does. Gives the line behind the edge.
    pub fn clock(&mut self, out: Option<bool>, board: &mut Board) -> bool {
        if board.faults.is_off {
            return true;
        }
        if let Some(bit) = out {
            self.ones = if bit { self.ones + 1 } else { 0 };
            self.recent = self.recent >> 1 | u128::from(bit) << 127;
        }
        let is_deaf = matches!(self.state, State::Deaf);
        if self.ones >= 50 && !is_deaf && !matches!(self.state, State::Alerted(..)) {
            self.begin();
            return true;
        }
        match (self.state, out) {
            (State::Deaf, Some(_)) => {
                let can_sleep = self.ports[0].number.is_some();
                if self.recent == ALERT && can_sleep {
                    self.state = State::Alerted(0, 0);
                } else if !can_sleep && (self.recent >> 112) as u16 == 0xE79E {
                    self.begin();
                }
            }
            (State::Alerted(count, bits), Some(bit)) => {
                let bits = bits | u32::from(bit) << count;
                self.state = match count + 1 {
                    12 if bits == 0x1A0 => State::Idle,
                    12 => State::Deaf,
                    n => State::Alerted(n, bits),
                };
                self.chosen = None;
            }
            (State::Idle, Some(true)) => self.state = State::Asks(1, 1),
            (State::Asks(bits, count), Some(bit)) => {
                let bits = bits | u32::from(bit) << count;
                self.state = if count < 7 { State::Asks(bits, count + 1) } else { self.asked(bits, board) };
            }
            // Nobody drives in the middle of a request: the line floats up.
            (State::Asks(..), None) => self.state = State::Deaf,
            (State::Answers { request, clock, ack, data }, out) => return self.answer(request, clock, ack, data, out, board),
            _ => {}
        }
        self.line.take().unwrap_or(out.unwrap_or(true))
    }

    /// All eight bits are there: start, which port, read or write, two bits of an address, parity, stop, park.
    fn asked(&mut self, bits: u32, board: &mut Board) -> State {
        let parity = (bits >> 1 & 0xF).count_ones() & 1;
        if bits >> 5 & 1 != parity || bits >> 6 != 0b10 {
            // It says nothing any more until the line is held high again.
            self.chosen = None;
            return State::Idle;
        }
        self.parity = 0;
        // A number that says who is meant. Nobody answers to that.
        if bits & 0x1F == 0b11001 && self.is_fresh && self.ports[0].number.is_some() {
            return State::Answers { request: bits, clock: 0, ack: 7, data: 0 };
        }
        let Some(k) = self.chosen else {
            return State::Answers { request: bits, clock: 0, ack: 7, data: 0 };
        };
        let is_ap = bits & 2 != 0;
        let (is_read, at) = (bits & IS_READ != 0, (bits >> 3 & 3) * 4);
        // After a reset of the line its number has to be read first.
        if self.is_fresh && (is_ap || !is_read || at != 0) {
            return State::Answers { request: bits, clock: 0, ack: 7, data: 0 };
        }
        self.is_fresh = false;
        if is_ap && self.ports[k].control & ERROR != 0 {
            return State::Answers { request: bits, clock: 0, ack: 4, data: 0 };
        }
        let data = if is_read { self.read(k, is_ap, at, board) } else { 0 };
        State::Answers { request: bits, clock: 0, ack: 1, data }
    }

    fn answer(&mut self, request: u32, clock: u32, ack: u32, mut data: u32, out: Option<bool>, board: &mut Board) -> bool {
        let is_read = request & IS_READ != 0;
        let is_silent = ack == 7;
        let bit = match clock {
            0..=2 => !is_silent && ack >> clock & 1 != 0 || is_silent,
            3..=34 if is_read && ack == 1 => data >> (clock - 3) & 1 != 0,
            35 if is_read && ack == 1 => data.count_ones() & 1 != 0,
            5..=36 if !is_read => {
                data |= u32::from(out == Some(true)) << (clock - 5);
                true
            }
            37 if !is_read => {
                if out == Some(data.count_ones() & 1 != 0) {
                    self.written(request, ack, data, board);
                }
                true
            }
            _ => true,
        };
        self.state = if clock < 37 { State::Answers { request, clock: clock + 1, ack, data } } else { State::Idle };
        bit
    }

    /// The same over four wires: what an access gives comes with the next one, also from the port itself.
    pub(super) fn access(&mut self, is_ap: bool, is_read: bool, at: u32, data: u32, board: &mut Board) -> u32 {
        if is_ap && self.ports[0].control & ERROR != 0 {
            return 0;
        }
        if !is_read {
            self.write(0, is_ap, at, data, board);
            return 0;
        }
        let value = self.read(0, is_ap, at, board);
        match at {
            _ if is_ap => self.ports[0].buffer,
            // `RDBUFF` has nothing to say here, as each answer comes with the next scan anyway.
            0xC => 0,
            _ => value,
        }
    }

    fn written(&mut self, request: u32, ack: u32, data: u32, board: &mut Board) {
        let at = (request >> 3 & 3) * 4;
        if request & 0x1F == 0b11001 && self.is_fresh && self.ports[0].number.is_some() {
            self.chosen = self.ports.iter().position(|p| p.number == Some(data));
            return;
        }
        if ack == 1
            && let Some(k) = self.chosen
        {
            self.write(k, request & 2 != 0, at, data, board);
        }
    }

    fn read(&mut self, k: usize, is_ap: bool, at: u32, board: &mut Board) -> u32 {
        let rescue = self.ports[k].number == Some(0xF100_2927);
        if is_ap {
            // What is read comes with the next one.
            let new = if rescue { 0 } else { self.read_ap(k, at, board) };
            return std::mem::replace(&mut self.ports[k].buffer, new);
        }
        let port = &mut self.ports[k];
        match (at, port.select & 0xF) {
            (0, _) => board.numbers().0,
            // Power is there as soon as it is asked for.
            (4, 0) => port.control | (port.control >> 28 & 1) << 29 | (port.control >> 30 & 1) << 31,
            (4, 2) => port.number.unwrap_or(0) & 0x0FFF_FFFF,
            (4, 3) => port.number.unwrap_or(0) & 0xF000_0000,
            (0xC, _) | (8, _) => port.buffer,
            _ => 0,
        }
    }

    fn write(&mut self, k: usize, is_ap: bool, at: u32, data: u32, board: &mut Board) {
        let rescue = self.ports[k].number == Some(0xF100_2927);
        if is_ap {
            if !rescue {
                self.write_ap(k, at, data, board);
            }
            return;
        }
        let port = &mut self.ports[k];
        match (at, port.select & 0xF) {
            // `ABORT` takes the errors away.
            (0, _) if data & 1 << 2 != 0 => port.control &= !ERROR,
            (4, 0) => {
                let was = port.control;
                // A one takes an error away there, over four wires.
                port.control = data & 0x5000_0F01 | was & ERROR & !data;
                // The port that only rescues resets the chip once its power is taken away.
                if rescue && data >> 28 & 1 == 0 {
                    board.reset();
                }
            }
            (8, _) => port.select = data,
            _ => {}
        }
    }

    fn read_ap(&mut self, k: usize, at: u32, board: &mut Board) -> u32 {
        let port = &mut self.ports[k];
        let place = port.select & 0xF0 | at;
        let is_nordic = matches!(board.chip, ecad_mcu::Chip::Nrf(_));
        match (port.select >> 24, place) {
            (0, 0xFC) => board.numbers().1,
            (0, 0xF8) => 0xE00F_F003,
            (0, 0x00) => port.width | 1 << 6 | 0x0300_0000,
            (0, 0x04) => port.at,
            (0, 0x0C) => {
                let value = self.load(k, board);
                let port = &mut self.ports[k];
                let step = 1 << (port.width & 3);
                if port.width >> 4 & 3 == 1 {
                    port.at = port.at & !0x3FF | port.at.wrapping_add(step) & 0x3FF;
                }
                value
            }
            (0, 0x10..=0x1C) => {
                let base = port.at & !15;
                port.at = base | (place & 0xC);
                let value = self.load(k, board);
                self.ports[k].at = base;
                value
            }
            (1, 0xFC) if is_nordic => 0x0288_0000,
            (1, 0x00) if is_nordic => port.extra,
            (1, 0x0C) if is_nordic => u32::from(!board.is_locked),
            _ => 0,
        }
    }

    fn load(&mut self, k: usize, board: &mut Board) -> u32 {
        let port = &mut self.ports[k];
        let is_closed = board.is_locked && matches!(board.chip, ecad_mcu::Chip::Nrf(_));
        match board.read(port.at).filter(|_| !is_closed) {
            Some(value) => value,
            None => {
                port.control |= ERROR;
                0
            }
        }
    }

    fn write_ap(&mut self, k: usize, at: u32, data: u32, board: &mut Board) {
        let port = &mut self.ports[k];
        let place = port.select & 0xF0 | at;
        let is_nordic = matches!(board.chip, ecad_mcu::Chip::Nrf(_));
        match (port.select >> 24, place) {
            (0, 0x00) => port.width = data & 0x37,
            (0, 0x04) => port.at = data,
            (0, 0x0C) => {
                let width = (port.width & 3).min(2);
                self.store(k, 1 << width, data, board);
                let port = &mut self.ports[k];
                if port.width >> 4 & 3 == 1 {
                    port.at = port.at & !0x3FF | port.at.wrapping_add(1 << width) & 0x3FF;
                }
            }
            (0, 0x10..=0x1C) => {
                let base = port.at & !15;
                port.at = base | (place & 0xC);
                self.store(k, 4, data, board);
                self.ports[k].at = base;
            }
            (1, 0x00) if is_nordic => {
                if port.extra & 1 != 0 && data & 1 == 0 {
                    board.reset();
                }
                port.extra = data & 1;
            }
            (1, 0x04) if is_nordic && data & 1 != 0 => board.open(),
            _ => {}
        }
    }

    fn store(&mut self, k: usize, count: u32, data: u32, board: &mut Board) {
        let port = &mut self.ports[k];
        let is_closed = board.is_locked && matches!(board.chip, ecad_mcu::Chip::Nrf(_));
        // Less than a word lies where its address says.
        let value = data >> (8 * (port.at & 3));
        if is_closed || !board.write(port.at, count, value) {
            port.control |= ERROR;
        }
    }
}

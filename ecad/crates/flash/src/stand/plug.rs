//! A USB plug that isn't there: what is burnt into an RP2040 ("PICOBOOT") and into an STM32F4 (DFU, as ST has widened
//! it), and behind them the same simulated chip.

use super::board::Board;
use super::probe::{Shared, lock};
use super::tap::Tap;
use crate::chips;
use crate::trouble::{Done, Trouble};
use crate::usb::{Kind, Plug};
use ecad_mcu::Chip;
use std::time::Duration;

pub struct StandInPlug {
    board: Shared,
    // RP2040: what is expected next, and why the last thing was refused.
    bytes: Option<(u32, usize)>,
    ready: Option<Vec<u8>>,
    wrong: u8,
    // STM32: the state, the address, and whether the last thing was refused.
    state: u8,
    at: u32,
    is_wrong: bool,
}

const SLOW: u8 = 4;
const IDLE: u8 = 2;
const DOWN: u8 = 5;
const ERROR: u8 = 10;

impl StandInPlug {
    /// Plugs a board in whose button or jumper is set, so that it waits in its loader.
    pub fn new(board: Shared) -> StandInPlug {
        lock(&board).enter();
        StandInPlug { board, bytes: None, ready: None, wrong: 0, state: IDLE, at: 0, is_wrong: false }
    }

    /// Something goes over the cable.
    fn goes(&self) -> Done<()> {
        let mut board = lock(&self.board);
        if board.faults.is_off || !board.send() || !board.is_loading() { Err(Trouble::Gone("USB cable".to_owned())) } else { Ok(()) }
    }

    fn refuse<T>(&mut self, why: u8) -> Done<T> {
        self.wrong = why;
        Err(Trouble::Said("the chip refuses it".to_owned()))
    }

    /// One of the 32 bytes that the RP2040 takes.
    fn command(&mut self, all: &[u8]) -> Done<()> {
        let word = |k: usize| u32::from_le_bytes([all[k], all[k + 1], all[k + 2], all[k + 3]]);
        if all.len() != 32 || word(0) != 0x431F_D10B {
            return self.refuse(1);
        }
        let (what, bytes, at, count) = (all[8], word(12), word(16), word(20));
        let board = self.board.clone();
        let mut board = lock(&board);
        let from = at.wrapping_sub(0x1000_0000);
        match what {
            0x01 | 0x06 | 0x07 => self.ready = Some(Vec::new()),
            0x02 => {
                self.ready = Some(Vec::new());
                board.leave();
            }
            0x03 => {
                if from % 4096 != 0 || count % 4096 != 0 {
                    return self.refuse(4);
                }
                if !board.erase(from, count) {
                    return self.refuse(5);
                }
                self.ready = Some(Vec::new());
            }
            0x05 if from % 256 == 0 && bytes == count => self.bytes = Some((from, count as usize)),
            0x84 if bytes == count => {
                // Behind its end it begins again, as the lines for it aren't wired.
                let store = board.store();
                let size = store.len();
                self.ready = Some((0..count as usize).map(|k| store[(from as usize + k) % size]).collect());
            }
            _ => return self.refuse(2),
        }
        Ok(())
    }
}

impl Plug for StandInPlug {
    fn ask(&mut self, kind: Kind, what: u8, value: u16, count: u16) -> Done<Vec<u8>> {
        self.goes()?;
        if kind == Kind::Vendor {
            return Ok(if what == 0x42 { vec![0, 0, 0, 0, self.wrong, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] } else { Vec::new() });
        }
        let mut board = lock(&self.board);
        match what {
            3 => {
                let out = vec![if self.is_wrong { 0x0B } else { 0 }, 1, 0, 0, self.state, 0];
                // It tells once that it is busy, and then that it is done.
                if self.state == SLOW {
                    self.state = if self.is_wrong { ERROR } else { DOWN };
                }
                Ok(out)
            }
            2 if value >= 2 => {
                if board.is_locked {
                    (self.state, self.is_wrong) = (ERROR, true);
                    return Ok(Vec::new());
                }
                let from = (self.at - 0x0800_0000) as usize + usize::from(value - 2) * usize::from(count);
                self.state = 9;
                Ok(board.store().get(from..from + usize::from(count)).map(<[u8]>::to_vec).unwrap_or_default())
            }
            _ => Ok(Vec::new()),
        }
    }

    fn tell(&mut self, kind: Kind, what: u8, value: u16, bytes: &[u8]) -> Done<()> {
        self.goes()?;
        if kind == Kind::Vendor {
            (self.bytes, self.ready) = (None, None);
            return Ok(());
        }
        let mut board = lock(&self.board);
        match what {
            4 => (self.state, self.is_wrong) = (IDLE, false),
            6 => self.state = IDLE,
            1 => {
                self.state = SLOW;
                let at = bytes.get(1..5).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                match (value, bytes.first()) {
                    (_, None) => board.leave(),
                    (0, Some(0x92)) => {
                        let size = board.store().len() as u32;
                        board.erase(0, size);
                        board.is_locked = false;
                    }
                    (0, Some(0x21)) => self.at = at.unwrap_or(0),
                    (0, Some(0x41)) => {
                        let (at, size) = (at.unwrap_or(0), board.store().len() as u32);
                        let sector = chips::sectors(&board.chip, size).into_iter().find(|s| s.contains(&at));
                        self.is_wrong = board.is_locked || sector.is_none_or(|s| !board.erase(s.start - 0x0800_0000, s.end - s.start));
                    }
                    (k, _) if k >= 2 => {
                        let from = (self.at - 0x0800_0000) + u32::from(k - 2) * 2048;
                        self.is_wrong = board.is_locked || !board.burn(from, bytes);
                    }
                    _ => self.is_wrong = true,
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn send(&mut self, bytes: &[u8], _: Duration) -> Done<()> {
        self.goes()?;
        match self.bytes.take() {
            Some((at, count)) if count == bytes.len() => {
                lock(&self.board).burn(at, bytes);
                self.ready = Some(Vec::new());
                Ok(())
            }
            Some(_) => self.refuse(3),
            // The end of what was read.
            None if bytes.is_empty() => Ok(()),
            None => self.command(bytes),
        }
    }

    fn get(&mut self, count: usize, _: Duration) -> Done<Vec<u8>> {
        // After the last command it still says so, and is gone then.
        if let Some(all) = self.ready.take() {
            if all.len() > count {
                self.ready = Some(all[count..].to_vec());
                return Ok(all[..count].to_vec());
            }
            return Ok(all);
        }
        self.goes()?;
        self.refuse(1)
    }

    fn clear(&mut self) -> Done<()> {
        self.goes()
    }

    fn name(&self) -> String {
        match &lock(&self.board).chip {
            Chip::Stm32(c) if c.is_big() => {
                let size = c.flash as u32;
                let large = (size >> 17).saturating_sub(1);
                format!("@Internal Flash  /0x08000000/04*016Kg,01*064Kg,{large:02}*128Kg")
            }
            _ => String::new(),
        }
    }
}

/// The interface of an ESP32 that drives the JTAG wires inside of it.
pub struct StandInJtag {
    board: Shared,
    tap: Tap,
    bits: Vec<bool>,
    last: u8,
    out: std::collections::VecDeque<u8>,
}

impl StandInJtag {
    pub fn new(board: Shared) -> StandInJtag {
        let tap = Tap::new(&lock(&board));
        StandInJtag { board, tap, bits: Vec::new(), last: 0, out: std::collections::VecDeque::new() }
    }

    fn half(&mut self, half: u8, board: &mut Board) {
        match half {
            0..=7 => {
                self.last = half;
                let out = self.tap.clock(half & 1 != 0, half & 2 != 0, board);
                if half & 4 != 0 {
                    self.bits.push(out);
                }
            }
            0xA => {
                let bits = std::mem::take(&mut self.bits);
                self.out.extend(bits.chunks(8).map(|b| b.iter().enumerate().fold(0, |n, (k, b)| n | u8::from(*b) << k)));
            }
            0xC.. => (0..1u32 << (2 * (half & 3))).for_each(|_| self.half(self.last, board)),
            _ => {}
        }
    }
}

impl Plug for StandInJtag {
    fn ask(&mut self, _: Kind, _: u8, _: u16, _: u16) -> Done<Vec<u8>> {
        Ok(Vec::new())
    }

    fn tell(&mut self, _: Kind, _: u8, _: u16, _: &[u8]) -> Done<()> {
        Ok(())
    }

    fn send(&mut self, bytes: &[u8], _: Duration) -> Done<()> {
        let board = self.board.clone();
        let mut board = lock(&board);
        if board.faults.is_off || !board.send() {
            return Err(Trouble::Gone("USB cable".to_owned()));
        }
        board.wait_for_computer();
        for byte in bytes {
            self.half(byte >> 4, &mut board);
            self.half(byte & 15, &mut board);
        }
        Ok(())
    }

    fn get(&mut self, count: usize, _: Duration) -> Done<Vec<u8>> {
        let count = count.min(self.out.len());
        Ok(self.out.drain(..count).collect())
    }

    fn clear(&mut self) -> Done<()> {
        Ok(())
    }

    fn name(&self) -> String {
        String::new()
    }
}

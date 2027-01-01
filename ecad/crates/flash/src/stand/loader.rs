//! The other end of a serial port that isn't there: the loaders that chips have burnt in or bring along, and behind them
//! the same simulated chip as behind the probe.

use super::board::Board;
use super::probe::{Shared, lock};
use crate::chips;
use crate::serial::Line;
use crate::trouble::{Done, Trouble};
use ecad_mcu::Chip;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// One that understands what comes byte by byte.
pub trait Speaks: Send {
    fn hear(&mut self, byte: u8, board: &mut Board, out: &mut VecDeque<u8>);
}

/// Who is at the other end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// What the chip itself listens with after a reset.
    Loader,
    /// An Arduino as a programmer for a chip that has none.
    Programmer,
}

/// A port that isn't there.
pub struct StandInPort {
    board: Shared,
    speaks: Box<dyn Speaks>,
    end: End,
    /// Whether BOOT0 of an STM32 is set.
    pub is_boot: bool,
    out: VecDeque<u8>,
    dtr: bool,
    last: Instant,
}

impl StandInPort {
    pub fn new(board: Shared, end: End) -> StandInPort {
        let speaks: Box<dyn Speaks> = match &lock(&board).chip {
            Chip::Stm32(_) => Box::new(St::default()),
            _ => Box::new(Stk { heard: Vec::new(), at: 0, is_isp: end == End::Programmer, is_ready: false }),
        };
        StandInPort { board, speaks, end, is_boot: true, out: VecDeque::new(), dtr: false, last: Instant::now() }
    }
}

const NAME: &str = "port of the stand-in";

impl Line for StandInPort {
    fn send(&mut self, bytes: &[u8]) -> Done<()> {
        let mut board = lock(&self.board);
        for byte in bytes {
            if !board.send() {
                return Err(Trouble::Gone(NAME.to_owned()));
            }
            if board.faults.is_off {
                continue;
            }
            if board.is_loading() {
                self.speaks.hear(*byte, &mut board, &mut self.out);
            } else {
                board.core.hear(&[*byte]);
            }
        }
        Ok(())
    }

    fn get(&mut self, count: usize, most: Duration) -> Done<Vec<u8>> {
        let mut board = lock(&self.board);
        if !board.send() {
            return Err(Trouble::Gone(NAME.to_owned()));
        }
        if !board.is_loading() {
            // The program runs as fast as the clock on the wall.
            let now = self.last.elapsed().min(Duration::from_millis(200));
            self.last = Instant::now();
            board.pass(now.as_secs_f64());
            self.out.extend(board.core.said());
            if self.out.is_empty() {
                drop(board);
                std::thread::sleep(most.min(Duration::from_millis(10)));
            }
        }
        let count = count.min(self.out.len());
        Ok(self.out.drain(..count).collect())
    }

    fn pull(&mut self, dtr: bool, _: bool) -> Done<()> {
        let mut board = lock(&self.board);
        let was = std::mem::replace(&mut self.dtr, dtr);
        if self.end == End::Programmer {
            return Ok(());
        }
        let is_st = matches!(board.chip, Chip::Stm32(_));
        // The capacitor only passes on that the line goes down. That of an STM32 is held as long as it is down.
        if if is_st { was && !dtr && self.is_boot } else { !was && dtr } {
            board.enter();
        }
        Ok(())
    }

    fn set(&mut self, baud: u32, _: bool) -> Done<()> {
        let mut board = lock(&self.board);
        if self.end == End::Programmer && baud == 19_200 {
            board.enter();
        }
        Ok(())
    }

    fn clear(&mut self) -> Done<()> {
        self.out.clear();
        Ok(())
    }

    fn pause(&mut self, time: Duration) {
        lock(&self.board).pass(time.as_secs_f64());
    }
}

/// The language of the STK500 (AVR061), as Optiboot and ArduinoISP speak it.
struct Stk {
    heard: Vec<u8>,
    at: u32,
    is_isp: bool,
    /// Somebody has begun to program.
    is_ready: bool,
}

impl Speaks for Stk {
    fn hear(&mut self, byte: u8, board: &mut Board, out: &mut VecDeque<u8>) {
        self.heard.push(byte);
        let heard = &self.heard;
        let count = match heard[0] {
            0x42 => 22,
            0x55 => 4,
            0x56 => 6,
            0x74 => 5,
            0x64 if heard.len() < 4 => 4,
            0x64 => 5 + usize::from(u16::from_be_bytes([heard[1], heard[2]])),
            _ => 2,
        };
        if heard.len() < count {
            return;
        }
        let all = std::mem::take(&mut self.heard);
        if all.last() != Some(&0x20) {
            // Out of step.
            return out.extend([0x15]);
        }
        out.push_back(0x14);
        let size = board.store().len() as u32;
        // Optiboot lies in the last 512 bytes and doesn't write over itself.
        let room = if self.is_isp { size } else { size - 512 };
        match all[0] {
            0x50 => self.is_ready = true,
            0x51 => board.leave(),
            0x55 => self.at = u32::from(u16::from_le_bytes([all[1], all[2]])) * 2,
            0x56 => {
                if self.is_isp && all[1] == 0xAC && all[2] & 0xE0 == 0x80 {
                    board.erase(0, size);
                    board.is_locked = false;
                }
                out.push_back(0);
            }
            0x75 => {
                let kind = match size {
                    0x8000 => 0x950F,
                    0x4000 => 0x9406,
                    0x2000 => 0x930A,
                    _ => 0x9205u16,
                };
                out.push_back(if self.is_isp && !self.is_ready { 0 } else { 0x1E });
                out.extend(kind.to_be_bytes());
            }
            0x74 => {
                let count = usize::from(u16::from_be_bytes([all[1], all[2]]));
                let at = self.at as usize;
                let store = board.store();
                out.extend((at..at + count).map(|k| store.get(k).copied().unwrap_or(0xFF)));
            }
            0x64 => {
                let bytes = &all[4..all.len() - 1];
                let each = chips::sectors(&board.chip, size).first().map_or(128, |s| s.end - s.start);
                if self.at < room {
                    if !self.is_isp {
                        board.erase(self.at / each * each, each);
                    }
                    board.burn(self.at, bytes);
                }
            }
            _ => {}
        }
        out.push_back(0x10);
    }
}

/// The loader of ST (AN3155).
#[derive(Default)]
struct St {
    heard: Vec<u8>,
    is_met: bool,
    /// The thing that was asked for, and its address once that is known.
    what: Option<(u8, Option<u32>)>,
}

const YES: u8 = 0x79;
const NO: u8 = 0x1F;

impl Speaks for St {
    fn hear(&mut self, byte: u8, board: &mut Board, out: &mut VecDeque<u8>) {
        if !self.is_met {
            if byte == 0x7F {
                self.is_met = true;
                out.push_back(YES);
            }
            return;
        }
        self.heard.push(byte);
        let is_big = matches!(&board.chip, Chip::Stm32(c) if c.is_big());
        let count = match (self.what, self.heard[0]) {
            (None, _) | (Some((0x11, Some(_))), _) => 2,
            (Some((0x11 | 0x31 | 0x21, None)), _) => 5,
            (Some((0x31, Some(_))), n) => usize::from(n) + 3,
            (Some((0x44, _)), _) if self.heard.len() < 2 => 2,
            (Some((0x44, _)), high) => usize::from(u16::from_be_bytes([high, self.heard[1]])) * 2 + 5,
            (Some(_), n) => usize::from(n) + 3,
        };
        if self.heard.len() < count {
            return;
        }
        let all = std::mem::take(&mut self.heard);
        let what = self.what.take();
        let Some((what, at)) = what else {
            return self.begins(all[0], all[1], is_big, board, out);
        };
        let (bytes, sum) = all.split_at(all.len() - 1);
        let is_right = if (what, at.is_some()) == (0x11, true) { all[1] == !all[0] } else { bytes.iter().fold(0, |s, b| s ^ b) == sum[0] };
        if !is_right {
            return out.push_back(NO);
        }
        out.push_back(YES);
        match (what, at) {
            (0x11 | 0x31, None) => self.what = Some((what, Some(u32::from_be_bytes([all[0], all[1], all[2], all[3]])))),
            (0x21, None) => {
                self.is_met = false;
                board.leave();
            }
            (0x11, Some(at)) => {
                let count = usize::from(all[0]) + 1;
                out.extend((0..count).map(|k| {
                    let at = at + k as u32;
                    match at.checked_sub(0x0800_0000) {
                        Some(k) if (k as usize) < board.store().len() => board.store()[k as usize],
                        _ => board.core.peek(0, at, 1).map_or(0, |b| b[0]),
                    }
                }));
            }
            (0x31, Some(at)) => {
                board.burn(at.wrapping_sub(0x0800_0000), &bytes[1..]);
            }
            (0x43, _) => bytes[1..].iter().for_each(|n| drop(board.erase(u32::from(*n) * 1024, 1024))),
            (0x44, _) => {
                let size = board.store().len() as u32;
                let cut = chips::sectors(&board.chip, size);
                for n in bytes[2..].chunks(2) {
                    let n = u32::from(u16::from_be_bytes([n[0], n[1]]));
                    if let Some(s) = cut.iter().find(|s| chips::sector_number(s.start, size) == n) {
                        board.erase(s.start - 0x0800_0000, s.end - s.start);
                    }
                }
            }
            _ => {}
        }
    }
}

impl St {
    fn begins(&mut self, what: u8, other: u8, is_big: bool, board: &mut Board, out: &mut VecDeque<u8>) {
        // Each byte comes with its opposite. While it is locked it only says who it is, and opens.
        if what != !other || board.is_locked && !matches!(what, 0x00 | 0x02 | 0x92) {
            return out.push_back(NO);
        }
        out.push_back(YES);
        let erase = if is_big { 0x44 } else { 0x43 };
        match what {
            0x00 => out.extend([11, 0x22, 0x00, 0x01, 0x02, 0x11, 0x21, 0x31, erase, 0x63, 0x73, 0x82, 0x92, YES]),
            0x02 => {
                let id = board.read(0xE004_2000).unwrap_or(0) as u16 & 0xFFF;
                out.push_back(1);
                out.extend(id.to_be_bytes());
                out.push_back(YES);
            }
            0x92 => {
                out.push_back(YES);
                let size = board.store().len() as u32;
                board.erase(0, size);
                board.is_locked = false;
                self.is_met = false;
            }
            _ => self.what = Some((what, None)),
        }
    }
}

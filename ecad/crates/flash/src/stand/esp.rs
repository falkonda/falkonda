//! The loader of an ESP32 that isn't there, as Espressif describes it ("Serial Protocol" in the documentation of its
//! `esptool`), at the other end of a pair of ports that the system makes. First the one that is burnt in, and then the one
//! that the library puts into its memory: that it is there is believed, and what it does is done here.

use super::board::Board;
use super::probe::{Shared, lock};
use ecad_mcu::{Chip, EspModel};
use flate2::write::ZlibDecoder;
use md5::{Digest, Md5};
use serialport::{SerialPort, TTYPort};
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The speaking end. It ends with this.
pub struct StandInEsp {
    is_over: Arc<AtomicBool>,
}

impl Drop for StandInEsp {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
    }
}

impl StandInEsp {
    /// Gives the end for the library too, and what does the same as a reset.
    pub fn open(board: &Shared) -> Result<(StandInEsp, TTYPort, Box<dyn Fn() + Send>), serialport::Error> {
        let (mut far, near) = TTYPort::pair()?;
        far.set_timeout(Duration::from_millis(20))?;
        let is_over = Arc::new(AtomicBool::new(false));
        let (shared, over) = (board.clone(), is_over.clone());
        lock(board).enter();
        std::thread::spawn(move || {
            let mut loader = Loader { board: shared, port: far, regs: HashMap::new(), is_fast: false, unpacks: None, at: 0, read: None };
            while !over.load(Ordering::Relaxed) && loader.packet().is_ok() {}
        });
        let shared = board.clone();
        Ok((StandInEsp { is_over }, near, Box::new(move || lock(&shared).leave())))
    }
}

struct Loader {
    board: Shared,
    port: TTYPort,
    /// Registers that were written.
    regs: HashMap<u32, u32>,
    /// The second loader runs.
    is_fast: bool,
    unpacks: Option<ZlibDecoder<Vec<u8>>>,
    /// Where the next bytes go.
    at: u32,
    /// What is still to be read, and all of it.
    read: Option<(u32, u32, Md5)>,
}

/// What ends a packet, and how it is written within one (SLIP).
const END: u8 = 0xC0;
const ESCAPE: u8 = 0xDB;

impl Loader {
    fn byte(&mut self) -> std::io::Result<Option<u8>> {
        let mut one = [0];
        match self.port.read(&mut one) {
            Ok(1) => Ok(Some(one[0])),
            Ok(_) => Err(ErrorKind::UnexpectedEof.into()),
            Err(e) if e.kind() == ErrorKind::TimedOut => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Takes one packet and answers. An error ends it, as if the cable was pulled out.
    fn packet(&mut self) -> std::io::Result<()> {
        if self.byte()? != Some(END) {
            return Ok(());
        }
        let mut all = Vec::new();
        loop {
            match self.byte()? {
                Some(END) if all.is_empty() => {}
                Some(END) => break,
                Some(ESCAPE) => all.push(if self.byte()? == Some(0xDC) { END } else { ESCAPE }),
                Some(b) => all.push(b),
                None => return Ok(()),
            }
        }
        let board = self.board.clone();
        let mut board = lock(&board);
        if !board.send() {
            return Err(ErrorKind::BrokenPipe.into());
        }
        if board.faults.is_off || !board.is_loading() {
            return Ok(());
        }
        if self.read.is_some() {
            return self.more(&mut board);
        }
        if all.len() < 8 || all[0] != 0 {
            return Ok(());
        }
        let data = all.split_off(8);
        let sum = u32::from_le_bytes([all[4], all[5], all[6], all[7]]);
        self.answer(all[1], sum, &data, &mut board)
    }

    fn send(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        let mut out = vec![END];
        for b in bytes {
            match *b {
                END => out.extend([ESCAPE, 0xDC]),
                ESCAPE => out.extend([ESCAPE, 0xDD]),
                b => out.push(b),
            }
        }
        out.push(END);
        self.port.write_all(&out)
    }

    fn say(&mut self, what: u8, value: u32, data: &[u8], error: u8) -> std::io::Result<()> {
        let mut end = vec![u8::from(error != 0), error];
        if !self.is_fast {
            end.extend([0, 0]);
        }
        let mut all = vec![1, what];
        all.extend(((data.len() + end.len()) as u16).to_le_bytes());
        all.extend(value.to_le_bytes());
        all.extend(data);
        all.extend(end);
        self.send(&all)
    }

    fn answer(&mut self, what: u8, sum: u32, data: &[u8], board: &mut Board) -> std::io::Result<()> {
        let word = |k: usize| data.get(4 * k..4 * k + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        // What it says to something that it doesn't know.
        const UNKNOWN: u8 = 5;
        match what {
            0x08 => {
                for _ in 0..8 {
                    self.say(what, 0x0707_1220, &[], 0)?;
                }
                Ok(())
            }
            0x14 => {
                let Chip::Esp(kind) = board.chip else { return Ok(()) };
                let number = match kind.model {
                    EspModel::C3 => 5u32,
                    EspModel::S3 => 9,
                    EspModel::C6 => 13,
                    EspModel::H2 => 16,
                    // These two came before that question.
                    EspModel::First => return self.say(what, 0, &[], UNKNOWN),
                    EspModel::S2 => 2,
                };
                let mut all = vec![0; 12];
                if board.is_locked {
                    // Secure boot, and a loader that only writes.
                    all[0] = 5;
                }
                all.extend(number.to_le_bytes());
                all.extend([0; 4]);
                self.say(what, 0, &all, 0)
            }
            0x0A => {
                let at = word(0);
                let value = match (at, &board.chip) {
                    (0x4000_1000, Chip::Esp(k)) if k.model == EspModel::First => 0x00F0_1D83,
                    (0x4000_1000, Chip::Esp(k)) if k.model == EspModel::S2 => 0x0000_07C6,
                    _ => match self.regs.get(&at) {
                        Some(value) => *value,
                        None => board.core.peek(0, at, 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    },
                };
                self.say(what, value, &[], 0)
            }
            0x09 => {
                let (at, value) = (word(0), word(1));
                self.regs.insert(at, value);
                // A command to the flash, which is done at once: who are you. Four megabytes, or what the chip has.
                if at & 0xFFF == 0 && value == 1 << 18 {
                    let size = board.store().len() as u32;
                    self.regs.insert(at, 0);
                    self.regs.insert(at + 0x58, size.trailing_zeros() << 16 | 0x40C8);
                    self.regs.insert(at + 0x80, size.trailing_zeros() << 16 | 0x40C8);
                }
                self.say(what, 0, &[], 0)
            }
            0x05 | 0x0B | 0x0D => self.say(what, 0, &[], 0),
            0x0F => {
                self.say(what, 0, &[], 0)
            }
            0x07 => {
                let error = if is_right(&data[16..], sum) { 0 } else { 7 };
                self.say(what, 0, &[], error)
            }
            0x06 => {
                self.say(what, 0, &[], 0)?;
                self.is_fast = true;
                self.send(b"OHAI")
            }
            0x02 | 0x10 if self.is_fast || what == 2 => {
                self.at = word(3);
                self.unpacks = (what == 0x10).then(|| ZlibDecoder::new(Vec::new()));
                let count = word(0).next_multiple_of(0x1000);
                let is_there = board.erase(self.at, count);
                self.say(what, 0, &[], if is_there { 0 } else { UNKNOWN })
            }
            0x03 | 0x11 => {
                let data = &data[16..];
                if !is_right(data, sum) {
                    return self.say(what, 0, &[], 7);
                }
                let bytes = match &mut self.unpacks {
                    Some(z) => {
                        z.write_all(data)?;
                        z.flush()?;
                        std::mem::take(z.get_mut())
                    }
                    None => data.to_vec(),
                };
                let is_there = board.burn(self.at, &bytes);
                self.at += bytes.len() as u32;
                self.say(what, 0, &[], if is_there { 0 } else { 8 })
            }
            0x04 | 0x12 => self.say(what, 0, &[], 0),
            0x13 if self.is_fast => {
                let (at, count) = (word(0) as usize, word(1) as usize);
                let sum = board.store().get(at..at + count).map(|b| Md5::digest(b).to_vec());
                match sum {
                    Some(sum) => self.say(what, 0, &sum, 0),
                    None => self.say(what, 0, &[], UNKNOWN),
                }
            }
            0xD2 if self.is_fast => {
                self.say(what, 0, &[], 0)?;
                self.read = Some((word(0), word(0) + word(1), Md5::new()));
                self.more(board)
            }
            _ => self.say(what, 0, &[], UNKNOWN),
        }
    }

    /// The next piece of what is read, or the sum of all of it behind the last one.
    fn more(&mut self, board: &mut Board) -> std::io::Result<()> {
        let Some((at, end, mut sum)) = self.read.take() else { return Ok(()) };
        if at == end {
            return self.send(&sum.finalize());
        }
        let count = (end - at).min(0x1000);
        let bytes = board.store()[at as usize..(at + count) as usize].to_vec();
        sum.update(&bytes);
        self.read = Some((at + count, end, sum));
        self.send(&bytes)
    }
}

fn is_right(data: &[u8], sum: u32) -> bool {
    u32::from(data.iter().fold(0xEF, |s, b| s ^ b)) == sum
}

//! An RP2040 by its USB plug: what is burnt into it waits there if the button BOOTSEL is held while it gets its power.
//! It looks like a drive, and beside that it has an interface for programs, "PICOBOOT" (data sheet of the RP2040, 2.8.5).

use super::{Kind, Plug};
use crate::chips;
use crate::link::{Found, Link, Piece, Step, Tell, compare, tell, trimmed};
use crate::load::Load;
use crate::trouble::{Done, Trouble};
use ecad_mcu::Chip;
use std::time::Duration;

const FLASH: u32 = 0x1000_0000;
const MAGIC: u32 = 0x431F_D10B;
const SECTOR: u32 = 0x1000;
/// Bytes in one go.
const PIECE: usize = 0x4000;

const EXCLUSIVE: u8 = 0x01;
const REBOOT: u8 = 0x02;
const ERASE: u8 = 0x03;
const WRITE: u8 = 0x05;
const LEAVE_XIP: u8 = 0x06;
/// This bit says that bytes come back.
const READ: u8 = 0x84;

pub struct Pico {
    plug: Box<dyn Plug>,
    chip: Chip,
    found: Found,
    count: u32,
}

impl Pico {
    pub fn open(mut plug: Box<dyn Plug>, chip: &Chip) -> Done<Pico> {
        // As if nobody had talked to it yet.
        plug.clear()?;
        plug.tell(Kind::Vendor, 0x41, 0, &[])?;
        let found = Found { name: "RP2040".to_owned(), flash: None, number: None };
        let mut pico = Pico { plug, chip: *chip, found, count: 0 };
        if !matches!(chip, Chip::Pico) {
            return Err(Trouble::Other { wanted: chip.name().to_owned(), found: "an RP2040".to_owned() });
        }
        // The drive is gone for the computer as long as we are here.
        pico.say(EXCLUSIVE, &[1], 0)?;
        pico.end_in()?;
        pico.say(LEAVE_XIP, &[], 0)?;
        pico.end_in()?;
        let size = pico.measure()?;
        pico.found.flash = Some(size);
        Ok(pico)
    }

    fn say(&mut self, what: u8, with: &[u8], bytes: u32) -> Done<()> {
        self.count += 1;
        let mut all = Vec::with_capacity(32);
        all.extend(MAGIC.to_le_bytes());
        all.extend(self.count.to_le_bytes());
        all.extend([what, with.len() as u8, 0, 0]);
        all.extend(bytes.to_le_bytes());
        all.extend(with);
        all.resize(32, 0);
        self.plug.send(&all, Duration::from_secs(3))
    }

    /// What ends each of them: an empty packet in the other direction. It comes when all is done.
    fn end_in(&mut self) -> Done<()> {
        match self.plug.get(0, Duration::from_secs(10)) {
            Ok(_) => Ok(()),
            Err(Trouble::Said(_)) => {
                let why = self.plug.ask(Kind::Vendor, 0x42, 0, 16).ok().and_then(|s| s.get(4).copied()).unwrap_or(0);
                self.plug.clear()?;
                self.plug.tell(Kind::Vendor, 0x41, 0, &[])?;
                Err(Trouble::Said(format!("the chip refuses it with the number {why}")))
            }
            Err(e) => Err(e),
        }
    }

    fn take(&mut self, at: u32, count: usize) -> Done<Vec<u8>> {
        let with = [at.to_le_bytes(), (count as u32).to_le_bytes()].concat();
        self.say(READ, &with, count as u32)?;
        let mut all = Vec::with_capacity(count);
        while all.len() < count {
            let some = self.plug.get(count - all.len(), Duration::from_secs(5))?;
            if some.is_empty() {
                return Err(Trouble::Slow("The chip"));
            }
            all.extend(some);
        }
        self.plug.send(&[], Duration::from_secs(3))?;
        Ok(all)
    }

    /// Its flash begins again behind its end.
    fn measure(&mut self) -> Done<u32> {
        let first = self.take(FLASH, 0x1000)?;
        if first.iter().all(|b| *b == first[0]) {
            return Ok(2 << 20);
        }
        let mut size = 1 << 19;
        while size < 16 << 20 && self.take(FLASH + size, 0x1000)? != first {
            size *= 2;
        }
        Ok(size)
    }

    fn burn(&mut self, parts: &[(u32, Vec<u8>)], to: Tell) -> Done<()> {
        let all: usize = parts.iter().map(|p| p.1.len()).sum();
        let mut done = 0;
        for (at, bytes) in parts {
            tell(to, Step::Erase, done, all)?;
            self.say(ERASE, &[at.to_le_bytes(), (bytes.len() as u32).to_le_bytes()].concat(), 0)?;
            self.end_in()?;
            done += bytes.len();
        }
        done = 0;
        for (at, bytes) in parts {
            tell(to, Step::Write, done, all)?;
            self.say(WRITE, &[at.to_le_bytes(), (bytes.len() as u32).to_le_bytes()].concat(), bytes.len() as u32)?;
            self.plug.send(bytes, Duration::from_secs(5))?;
            self.end_in()?;
            done += bytes.len();
        }
        Ok(())
    }
}

impl Link for Pico {
    fn found(&self) -> &Found {
        &self.found
    }

    fn read(&mut self, to: Tell) -> Done<Vec<Piece>> {
        let size = self.found.flash.unwrap_or(2 << 20) as usize;
        let mut all = Vec::with_capacity(size);
        while all.len() < size {
            tell(to, Step::Read, all.len(), size)?;
            all.extend(self.take(FLASH + all.len() as u32, PIECE.min(size - all.len()))?);
        }
        tell(to, Step::Read, 1, 1)?;
        let bytes = trimmed(all);
        Ok(if bytes.is_empty() { Vec::new() } else { vec![(FLASH, bytes)] })
    }

    fn write(&mut self, load: &Load, to: Tell) -> Done<()> {
        let size = self.found.flash.unwrap_or(2 << 20);
        let end = load.pieces.last().map_or(0, |p| p.0 + p.1.len() as u32 - FLASH);
        if end > size {
            return Err(Trouble::TooLarge { bytes: end as usize, room: size as usize });
        }
        let all = load.len();
        let mut parts = Vec::new();
        for s in chips::sectors(&self.chip, end.next_multiple_of(SECTOR)) {
            if let Some(wanted) = load.part(s.start, s.end) {
                tell(to, Step::Read, (s.start - FLASH) as usize, end as usize)?;
                if self.take(s.start, wanted.len())? != wanted {
                    parts.push((s.start, wanted));
                }
            }
        }
        self.burn(&parts, to).map_err(Trouble::amid)?;
        let mut done = 0;
        for (at, bytes) in &load.pieces {
            for (k, wanted) in bytes.chunks(PIECE).enumerate() {
                tell(to, Step::Check, done, all).map_err(Trouble::amid)?;
                let at = at + (k * PIECE) as u32;
                compare(at, wanted, &self.take(at, wanted.len()).map_err(Trouble::amid)?)?;
                done += wanted.len();
            }
        }
        Ok(())
    }

    fn start(&mut self) -> Done<()> {
        // From the flash, in a moment.
        let mut with = vec![0; 8];
        with.extend(100u32.to_le_bytes());
        self.say(REBOOT, &with, 0)?;
        self.end_in()
    }
}

/// Most programs with a serial port over USB go back into the loader if somebody opens it with this speed.
pub fn touch(path: &str) -> Done<()> {
    let mut port = serialport::new(path, 1200).open().map_err(|e| crate::serial::trouble(&e, path))?;
    // The chip may be gone already before the second line.
    let _ = port.write_data_terminal_ready(false);
    std::thread::sleep(Duration::from_millis(100));
    Ok(())
}

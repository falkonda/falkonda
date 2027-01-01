//! An STM32 over a serial port: the loader that ST has burnt into each of them (AN2606, and AN3155 for its language).
//! It runs if the pin BOOT0 is high during a reset, and listens at PA10 and PA9.

use super::Line;
use crate::chips;
use crate::link::{Found, Link, Piece, Step, Tell, compare, tell, trimmed};
use crate::load::Load;
use crate::trouble::{Done, Trouble};
use ecad_mcu::Chip;
use std::time::Duration;

const YES: u8 = 0x79;
const NO: u8 = 0x1F;
const BAUD: u32 = 115_200;
/// Bytes in one piece.
const PIECE: usize = 256;
const SHORT: Duration = Duration::from_millis(500);
const LONG: Duration = Duration::from_secs(20);

const LOOK: &str = "Set BOOT0 to 1 and press reset, so that the loader runs that is burnt into the chip. Then PA9 goes to RX of \
                    the adapter and PA10 to TX.";

pub struct Stm {
    line: Box<dyn Line>,
    chip: Chip,
    found: Found,
    is_locked: bool,
    /// It erases by numbers of two bytes.
    is_wide: bool,
}

fn sum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |s, b| s ^ b)
}

impl Stm {
    pub fn open(mut line: Box<dyn Line>, chip: &Chip) -> Done<Stm> {
        line.set(BAUD, true)?;
        // Some adapters are wired so that these two lines do what hands do otherwise: RTS is BOOT0, DTR the reset.
        line.pull(true, true)?;
        line.pause(Duration::from_millis(20));
        line.pull(false, true)?;
        line.pause(Duration::from_millis(50));
        let mut stm = Stm { line, chip: *chip, found: Found::default(), is_locked: false, is_wide: false };
        stm.meet()?;
        // What it can do, and who it is.
        stm.say(0x00)?;
        let all = stm.list()?;
        stm.is_wide = all.contains(&0x44);
        stm.say(0x02)?;
        let id = stm.list()?;
        let id = id.iter().fold(0, |n, b| n << 8 | u32::from(*b));
        let wanted = chip.name().to_owned();
        let Some(name) = chips::stm32(id) else { return Err(Trouble::Other { wanted, found: format!("an STM32 with the number {id:#x}") }) };
        stm.found.name = name.to_owned();
        if !chips::is_like(chip, id) {
            return Err(Trouble::Other { wanted, found: format!("an {name}") });
        }
        match stm.measure() {
            Ok(()) => {}
            // Nothing else makes it refuse to read.
            Err(Trouble::Locked { .. }) => stm.is_locked = true,
            Err(e) => return Err(e),
        }
        Ok(stm)
    }

    /// Asks how large its flash is, and for its number.
    fn measure(&mut self) -> Done<()> {
        let is_big = matches!(&self.chip, Chip::Stm32(c) if c.is_big());
        let size = self.take(if is_big { 0x1FFF_7A20 } else { 0x1FFF_F7E0 }, 4)?;
        let size = if is_big { [size[2], size[3]] } else { [size[0], size[1]] };
        self.found.flash = Some(u32::from(u16::from_le_bytes(size)) << 10).filter(|s| (0x4000..=0x20_0000).contains(s));
        let number = self.take(if is_big { 0x1FFF_7A10 } else { 0x1FFF_F7E8 }, 12)?;
        self.found.number = Some(number.iter().rev().map(|b| format!("{b:02X}")).collect());
        Ok(())
    }

    fn meet(&mut self) -> Done<()> {
        for _ in 0..3 {
            self.line.clear()?;
            self.line.send(&[0x7F])?;
            // It says no if it has met us before.
            if matches!(self.line.get(1, SHORT)?[..], [YES | NO]) {
                return Ok(());
            }
        }
        Err(Trouble::Silent(LOOK))
    }

    fn answer(&mut self, most: Duration) -> Done<bool> {
        match self.line.get(1, most)?[..] {
            [YES] => Ok(true),
            [NO] => Ok(false),
            [] => Err(Trouble::Slow("The chip")),
            _ => Err(Trouble::Said("the chip doesn't understand what it is told".to_owned())),
        }
    }

    fn send(&mut self, bytes: &[u8], most: Duration) -> Done<()> {
        self.line.send(bytes)?;
        if self.answer(most)? { Ok(()) } else { Err(Trouble::Said("the chip refuses it".to_owned())) }
    }

    /// Begins something. It refuses most of them while it is locked.
    fn say(&mut self, what: u8) -> Done<()> {
        self.line.send(&[what, !what])?;
        if self.answer(SHORT)? { Ok(()) } else { Err(Trouble::Locked { chip: self.found.name.clone(), opens: true }) }
    }

    /// How many less one, and then as many bytes.
    fn list(&mut self) -> Done<Vec<u8>> {
        let count = *self.line.get(1, SHORT)?.first().ok_or(Trouble::Slow("The chip"))? as usize + 1;
        let all = self.line.get(count, SHORT)?;
        if all.len() == count && self.answer(SHORT)? { Ok(all) } else { Err(Trouble::Slow("The chip")) }
    }

    fn place(&mut self, at: u32) -> Done<()> {
        let mut all = at.to_be_bytes().to_vec();
        all.push(sum(&all));
        self.send(&all, SHORT)
    }

    fn take(&mut self, at: u32, count: usize) -> Done<Vec<u8>> {
        self.say(0x11)?;
        self.place(at)?;
        let n = (count - 1) as u8;
        self.send(&[n, !n], SHORT)?;
        let all = self.line.get(count, Duration::from_secs(2))?;
        if all.len() == count { Ok(all) } else { Err(Trouble::Slow("The chip")) }
    }

    fn size(&self) -> u32 {
        self.found.flash.or(self.chip.flash().map(|f| f.1)).unwrap_or(0)
    }

    fn is_closed(&self) -> Done<()> {
        if self.is_locked { Err(Trouble::Locked { chip: self.found.name.clone(), opens: true }) } else { Ok(()) }
    }

    fn burn(&mut self, parts: &[(u32, Vec<u8>)], all: usize, to: Tell) -> Done<()> {
        let mut done = 0;
        for (at, bytes) in parts {
            for (k, piece) in bytes.chunks(PIECE).enumerate().filter(|(_, p)| p.iter().any(|b| *b != 0xFF)) {
                tell(to, Step::Write, done + k * PIECE, all)?;
                self.say(0x31)?;
                self.place(at + (k * PIECE) as u32)?;
                let mut whole = vec![(piece.len() - 1) as u8];
                whole.extend(piece);
                whole.push(sum(&whole));
                self.send(&whole, Duration::from_secs(2))?;
            }
            done += bytes.len();
        }
        Ok(())
    }

    fn erase(&mut self, numbers: &[u32], to: Tell) -> Done<()> {
        for (k, some) in numbers.chunks(if self.is_wide { 8 } else { 16 }).enumerate() {
            tell(to, Step::Erase, k * 16, numbers.len())?;
            let mut all = Vec::new();
            if self.is_wide {
                all.extend(((some.len() - 1) as u16).to_be_bytes());
                some.iter().for_each(|n| all.extend((*n as u16).to_be_bytes()));
            } else {
                all.push((some.len() - 1) as u8);
                some.iter().for_each(|n| all.push(*n as u8));
            }
            all.push(sum(&all));
            self.say(if self.is_wide { 0x44 } else { 0x43 })?;
            self.send(&all, LONG)?;
        }
        Ok(())
    }
}

impl Link for Stm {
    fn found(&self) -> &Found {
        &self.found
    }

    fn read(&mut self, to: Tell) -> Done<Vec<Piece>> {
        self.is_closed()?;
        let size = self.size() as usize;
        let mut all = Vec::with_capacity(size);
        while all.len() < size {
            tell(to, Step::Read, all.len(), size)?;
            all.extend(self.take(0x0800_0000 + all.len() as u32, PIECE)?);
        }
        tell(to, Step::Read, 1, 1)?;
        let bytes = trimmed(all);
        Ok(if bytes.is_empty() { Vec::new() } else { vec![(0x0800_0000, bytes)] })
    }

    fn write(&mut self, load: &Load, to: Tell) -> Done<()> {
        self.is_closed()?;
        let (size, end) = (self.size(), load.pieces.last().map_or(0, |p| p.0 + p.1.len() as u32 - 0x0800_0000));
        if end > size {
            return Err(Trouble::TooLarge { bytes: end as usize, room: size as usize });
        }
        let is_big = matches!(&self.chip, Chip::Stm32(c) if c.is_big());
        let cut = chips::sectors(&self.chip, size);
        let parts: Vec<(u32, u32, Vec<u8>)> = cut
            .iter()
            .enumerate()
            .filter_map(|(k, s)| {
                let number = if is_big { chips::sector_number(s.start, size) } else { k as u32 };
                Some((number, s.start, load.part(s.start, s.end)?))
            })
            .collect();
        let numbers: Vec<u32> = parts.iter().map(|p| p.0).collect();
        let parts: Vec<(u32, Vec<u8>)> = parts.into_iter().map(|p| (p.1, p.2)).collect();
        let all = parts.iter().map(|p| p.1.len()).sum();
        tell(to, Step::Erase, 0, 1)?;
        self.erase(&numbers, to).map_err(Trouble::amid)?;
        self.burn(&parts, all, to).map_err(Trouble::amid)?;
        let (mut done, all) = (0, load.len());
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
        if self.is_locked {
            return Ok(());
        }
        self.say(0x21)?;
        self.place(0x0800_0000)?;
        self.line.set(BAUD, false)
    }

    fn unlock(&mut self, to: Tell) -> Done<()> {
        if !self.is_locked {
            return Ok(());
        }
        tell(to, Step::Unlock, 0, 1)?;
        self.say(0x92)?;
        // It erases everything, says so, and begins anew.
        if !self.answer(LONG * 2)? {
            return Err(Trouble::Locked { chip: self.found.name.clone(), opens: false });
        }
        self.line.pause(Duration::from_millis(100));
        self.meet()?;
        self.is_locked = false;
        self.measure()?;
        tell(to, Step::Unlock, 1, 1)
    }
}

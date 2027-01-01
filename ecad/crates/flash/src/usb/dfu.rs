//! An STM32F4 by its USB plug: the loader of ST, which runs if BOOT0 is high during a reset (AN3156, "USB DFU protocol
//! used in the STM32 bootloader").

use super::{Kind, Plug};
use crate::chips;
use crate::link::{Found, Link, Piece, Step, Tell, compare, tell, trimmed};
use crate::load::Load;
use crate::trouble::{Done, Trouble};
use ecad_mcu::Chip;
use std::time::Duration;

const FLASH: u32 = 0x0800_0000;
const PIECE: usize = 2048;
const DOWN: u8 = 1;
const UP: u8 = 2;
const STATUS: u8 = 3;
const CLEAR: u8 = 4;
const ABORT: u8 = 6;
const ERROR: u8 = 10;
const BUSY: u8 = 4;

pub struct Dfu {
    plug: Box<dyn Plug>,
    chip: Chip,
    found: Found,
    is_locked: bool,
}

/// How large the flash is by what the interface is called: `@Internal Flash  /0x08000000/04*016Kg,01*064Kg,03*128Kg`.
fn size(name: &str) -> Option<u32> {
    let cut = name.split('/').nth(2)?;
    cut.split(',')
        .map(|part| {
            let (count, each) = part.split_once('*')?;
            let digits: String = each.chars().take_while(char::is_ascii_digit).collect();
            let unit = if each[digits.len()..].starts_with('K') { 1024 } else { 1 };
            Some(count.trim().parse::<u32>().ok()? * digits.parse::<u32>().ok()? * unit)
        })
        .sum()
}

impl Dfu {
    pub fn open(plug: Box<dyn Plug>, chip: &Chip) -> Done<Dfu> {
        let wanted = chip.name().to_owned();
        if !matches!(chip, Chip::Stm32(c) if c.is_big()) {
            return Err(Trouble::Other { wanted, found: "an STM32 with a USB loader".to_owned() });
        }
        // It doesn't say which one it is, only how its flash is cut.
        let name = plug.name();
        let Some(flash) = size(&name).filter(|_| name.contains("*016K")) else {
            return Err(Trouble::Other { wanted, found: "an STM32 of another family".to_owned() });
        };
        let found = Found { name: format!("STM32F4 with {} KB", flash >> 10), flash: Some(flash), number: None };
        if chip.flash().is_some_and(|f| f.1 > flash) {
            return Err(Trouble::Other { wanted, found: format!("an {}", found.name) });
        }
        let mut dfu = Dfu { plug, chip: *chip, found, is_locked: false };
        dfu.calm()?;
        dfu.is_locked = matches!(dfu.take(0, 4), Err(Trouble::Locked { .. }));
        Ok(dfu)
    }

    /// The state, and how it went.
    fn status(&mut self) -> Done<(u8, u8)> {
        let s = self.plug.ask(Kind::Class, STATUS, 0, 6)?;
        if s.len() < 6 {
            return Err(Trouble::Slow("The chip"));
        }
        if s[4] == BUSY {
            let time = u32::from_le_bytes([s[1], s[2], s[3], 0]);
            std::thread::sleep(Duration::from_millis(time.min(5000).into()));
        }
        Ok((s[4], s[0]))
    }

    fn calm(&mut self) -> Done<()> {
        if self.status()?.0 == ERROR {
            self.plug.tell(Kind::Class, CLEAR, 0, &[])?;
        }
        self.plug.tell(Kind::Class, ABORT, 0, &[])
    }

    /// Waits until what was told is done.
    fn done(&mut self, most: u32) -> Done<()> {
        let mut waited = 0;
        loop {
            match self.status()? {
                (ERROR, _) => {
                    self.plug.tell(Kind::Class, CLEAR, 0, &[])?;
                    return Err(Trouble::Locked { chip: self.found.name.clone(), opens: true });
                }
                (BUSY, _) if waited < most => waited += 1,
                (BUSY, _) => return Err(Trouble::Slow("The flash")),
                _ => return Ok(()),
            }
        }
    }

    fn order(&mut self, what: u8, at: Option<u32>) -> Done<()> {
        let mut all = vec![what];
        all.extend(at.iter().flat_map(|a| a.to_le_bytes()));
        self.plug.tell(Kind::Class, DOWN, 0, &all)?;
        self.done(1000)
    }

    /// So many bytes from a place on, counted from the begin of the flash.
    fn take(&mut self, at: u32, count: usize) -> Done<Vec<u8>> {
        self.order(0x21, Some(FLASH + at))?;
        self.plug.tell(Kind::Class, ABORT, 0, &[])?;
        let bytes = self.plug.ask(Kind::Class, UP, 2, count as u16);
        let state = self.status()?;
        if state.0 == ERROR {
            self.plug.tell(Kind::Class, CLEAR, 0, &[])?;
            return Err(Trouble::Locked { chip: self.found.name.clone(), opens: true });
        }
        self.plug.tell(Kind::Class, ABORT, 0, &[])?;
        bytes
    }

    fn is_closed(&self) -> Done<()> {
        if self.is_locked { Err(Trouble::Locked { chip: self.found.name.clone(), opens: true }) } else { Ok(()) }
    }

    fn burn(&mut self, parts: &[(u32, Vec<u8>)], to: Tell) -> Done<()> {
        let all: usize = parts.iter().map(|p| p.1.len()).sum();
        let mut done = 0;
        for (at, bytes) in parts {
            tell(to, Step::Erase, done, all)?;
            self.order(0x41, Some(*at))?;
            done += bytes.len();
        }
        done = 0;
        for (at, bytes) in parts {
            for (k, piece) in bytes.chunks(PIECE).enumerate().filter(|(_, p)| p.iter().any(|b| *b != 0xFF)) {
                tell(to, Step::Write, done + k * PIECE, all)?;
                self.order(0x21, Some(at + (k * PIECE) as u32))?;
                self.plug.tell(Kind::Class, DOWN, 2, piece)?;
                self.done(1000)?;
            }
            done += bytes.len();
        }
        Ok(())
    }
}

impl Link for Dfu {
    fn found(&self) -> &Found {
        &self.found
    }

    fn read(&mut self, to: Tell) -> Done<Vec<Piece>> {
        self.is_closed()?;
        let size = self.found.flash.unwrap_or(0) as usize;
        let mut all = Vec::with_capacity(size);
        while all.len() < size {
            tell(to, Step::Read, all.len(), size)?;
            all.extend(self.take(all.len() as u32, PIECE)?);
        }
        tell(to, Step::Read, 1, 1)?;
        let bytes = trimmed(all);
        Ok(if bytes.is_empty() { Vec::new() } else { vec![(FLASH, bytes)] })
    }

    fn write(&mut self, load: &Load, to: Tell) -> Done<()> {
        self.is_closed()?;
        let size = self.found.flash.unwrap_or(0);
        let end = load.pieces.last().map_or(0, |p| p.0 + p.1.len() as u32 - FLASH);
        if end > size {
            return Err(Trouble::TooLarge { bytes: end as usize, room: size as usize });
        }
        let cut = chips::sectors(&self.chip, size);
        let parts: Vec<(u32, Vec<u8>)> = cut.into_iter().filter_map(|s| Some((s.start, load.part(s.start, s.end)?))).collect();
        tell(to, Step::Erase, 0, 1)?;
        self.burn(&parts, to).map_err(Trouble::amid)?;
        let (mut done, all) = (0, load.len());
        for (at, bytes) in &load.pieces {
            for (k, wanted) in bytes.chunks(PIECE).enumerate() {
                tell(to, Step::Check, done, all).map_err(Trouble::amid)?;
                let at = at + (k * PIECE) as u32;
                compare(at, wanted, &self.take(at - FLASH, wanted.len()).map_err(Trouble::amid)?)?;
                done += wanted.len();
            }
        }
        Ok(())
    }

    fn start(&mut self) -> Done<()> {
        if self.is_locked {
            return Ok(());
        }
        self.order(0x21, Some(FLASH))?;
        self.plug.tell(Kind::Class, DOWN, 2, &[])?;
        // It is gone with that, so nobody has to answer.
        let _ = self.status();
        Ok(())
    }

    fn unlock(&mut self, to: Tell) -> Done<()> {
        if !self.is_locked {
            return Ok(());
        }
        tell(to, Step::Unlock, 0, 1)?;
        self.plug.tell(Kind::Class, DOWN, 0, &[0x92])?;
        let _ = self.status();
        // It erases everything, and comes back as a new device.
        Err(Trouble::Again)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_name_says_the_size() {
        assert_eq!(super::size("@Internal Flash  /0x08000000/04*016Kg,01*064Kg,03*128Kg"), Some(512 << 10));
        assert_eq!(super::size("something"), None);
    }
}

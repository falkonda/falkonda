//! An ATmega over a serial port. Two ways speak the same language (AVR061, "STK500 Communication Protocol"): the loader
//! that an Arduino brings along, Optiboot, and another Arduino with the sketch "ArduinoISP", which is wired to the pins
//! of a chip that has no loader.

use super::Line;
use crate::chips;
use crate::link::{Found, Link, Piece, Step, Tell, compare, tell, trimmed};
use crate::load::Load;
use crate::trouble::{Done, Trouble};
use ecad_mcu::Chip;
use std::time::Duration;

const OK: u8 = 0x10;
const SYNC: u8 = 0x14;
/// Ends each thing that is asked.
const END: u8 = 0x20;
/// The speeds of the loaders that boards are sold with: the Uno and newer Nanos, older Nanos, the Pro Mini with 8 MHz.
const SPEEDS: [u32; 3] = [115_200, 57_600, 38_400];
/// That of the sketch that makes a programmer out of an Arduino.
const ISP: u32 = 19_200;
const WAIT: Duration = Duration::from_millis(300);

const LOADER: &str = "An ATmega only takes a program this way if a loader like Optiboot is on it, as on an Arduino. Look at the \
                      port and the cable, and press reset in the moment you click. A new chip needs a programmer.";
const PROGRAMMER: &str = "Look if the sketch ArduinoISP is on the programmer, if a capacitor of 10 µF is between its reset and GND, \
                          and if the six wires are right.";

/// Each size of chip, with the numbers of its three kinds: those with P, without, and with PB.
const SIGNATURES: [(u32, [u16; 3]); 4] = [
    (0x8000, [0x950F, 0x9514, 0x9516]),
    (0x4000, [0x940B, 0x9406, 0x9415]),
    (0x2000, [0x930F, 0x930A, 0x9316]),
    (0x1000, [0x920A, 0x9205, 0x9210]),
];

pub struct Stk {
    line: Box<dyn Line>,
    chip: Chip,
    found: Found,
    is_isp: bool,
}

impl Stk {
    /// Resets the board and talks to its loader.
    pub fn open(line: Box<dyn Line>, chip: &Chip) -> Done<Stk> {
        Stk::connect(line, chip, false)
    }

    /// Talks to a programmer.
    pub fn open_isp(line: Box<dyn Line>, chip: &Chip) -> Done<Stk> {
        Stk::connect(line, chip, true)
    }

    fn connect(line: Box<dyn Line>, chip: &Chip, is_isp: bool) -> Done<Stk> {
        let mut stk = Stk { line, chip: *chip, found: Found::default(), is_isp };
        if !stk.meet()? {
            return Err(Trouble::Silent(if is_isp { PROGRAMMER } else { LOADER }));
        }
        if is_isp {
            let each = chips::sectors(chip, 0x8000).first().map_or(128, |s| s.end - s.start) as u16;
            let flash = chip.flash().map_or(0x8000, |f| f.1).to_be_bytes();
            let [high, low] = each.to_be_bytes();
            // The code of the chip, how it is talked to, and the sizes of its memories.
            let mut set = vec![0x42, 0x86, 0, 0, 1, 1, 1, 1, 3, 0xFF, 0xFF, 0xFF, 0xFF, high, low, 4, 0];
            set.extend(flash);
            stk.ask(&set, 0)?;
            stk.ask(&[0x50], 0)?;
        }
        let number = stk.ask(&[0x75], 3)?;
        let kind = u16::from_be_bytes([number[1], number[2]]);
        let named = SIGNATURES.iter().find(|s| number[0] == 0x1E && s.1.contains(&kind));
        let Some((size, kinds)) = named else {
            if is_isp && matches!(number[..], [0, 0, 0] | [0xFF, 0xFF, 0xFF]) {
                return Err(Trouble::Silent(PROGRAMMER));
            }
            let found = format!("a chip with the signature {:02X} {:02X} {:02X}", number[0], number[1], number[2]);
            return Err(Trouble::Other { wanted: chip.name().to_owned(), found });
        };
        let name = format!("ATmega{}8{}", if *size == 0x8000 { "32" } else if *size == 0x4000 { "16" } else if *size == 0x2000 { "8" } else { "4" }, match kinds.iter().position(|k| *k == kind) { Some(0) => "P", Some(1) => "", _ => "PB" });
        stk.found = Found { name, flash: Some(*size), number: None };
        if chip.flash().map(|f| f.1) != Some(*size) {
            return Err(Trouble::Other { wanted: chip.name().to_owned(), found: format!("an {}", stk.found.name) });
        }
        Ok(stk)
    }

    /// Finds the speed at which somebody answers.
    fn meet(&mut self) -> Done<bool> {
        let speeds = if self.is_isp { &[ISP][..] } else { &SPEEDS[..] };
        for speed in speeds {
            self.line.set(*speed, false)?;
            self.press()?;
            for _ in 0..4 {
                self.line.clear()?;
                self.line.send(&[0x30, END])?;
                if self.line.get(2, WAIT)? == [SYNC, OK] {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// A reset through the capacitor that an Arduino has at this line.
    fn press(&mut self) -> Done<()> {
        self.line.pull(false, false)?;
        self.line.pause(Duration::from_millis(100));
        self.line.pull(true, true)?;
        // A programmer begins anew too, and its loader waits for a second or two first.
        self.line.pause(Duration::from_millis(if self.is_isp { 2000 } else { 80 }));
        Ok(())
    }

    fn ask(&mut self, what: &[u8], count: usize) -> Done<Vec<u8>> {
        let mut all = what.to_vec();
        all.push(END);
        self.line.send(&all)?;
        let answer = self.line.get(count + 2, Duration::from_millis(1000))?;
        if answer.len() < count + 2 {
            return Err(Trouble::Slow("The chip"));
        }
        if answer[0] != SYNC || answer[count + 1] != OK {
            return Err(Trouble::Said("the chip doesn't understand what it is told".to_owned()));
        }
        Ok(answer[1..=count].to_vec())
    }

    /// It counts its flash in words of two bytes.
    fn go_to(&mut self, at: u32) -> Done<()> {
        let [low, high] = ((at / 2) as u16).to_le_bytes();
        self.ask(&[0x55, low, high], 0).map(drop)
    }

    fn page(&mut self, at: u32, count: u32) -> Done<Vec<u8>> {
        self.go_to(at)?;
        let [high, low] = (count as u16).to_be_bytes();
        self.ask(&[0x74, high, low, b'F'], count as usize)
    }
}

impl Link for Stk {
    fn found(&self) -> &Found {
        &self.found
    }

    fn read(&mut self, to: Tell) -> Done<Vec<Piece>> {
        let size = self.found.flash.unwrap_or(0);
        let mut all = Vec::with_capacity(size as usize);
        while all.len() < size as usize {
            tell(to, Step::Read, all.len(), size as usize)?;
            let at = all.len() as u32;
            all.extend(self.page(at, 128)?);
        }
        tell(to, Step::Read, 1, 1)?;
        let bytes = trimmed(all);
        Ok(if bytes.is_empty() { Vec::new() } else { vec![(0, bytes)] })
    }

    fn write(&mut self, load: &Load, to: Tell) -> Done<()> {
        let size = self.found.flash.unwrap_or(0);
        let end = load.pieces.last().map_or(0, |p| p.0 + p.1.len() as u32);
        if end > size {
            return Err(Trouble::TooLarge { bytes: end as usize, room: size as usize });
        }
        let pages: Vec<(u32, Vec<u8>)> =
            chips::sectors(&self.chip, size).into_iter().filter_map(|s| Some((s.start, load.part(s.start, s.end)?))).collect();
        let mut parts = Vec::new();
        if self.is_isp {
            // Nothing else erases a page there than what erases all.
            tell(to, Step::Erase, 0, 1)?;
            self.ask(&[0x56, 0xAC, 0x80, 0, 0], 1).map_err(Trouble::amid)?;
            self.line.pause(Duration::from_millis(20));
            self.ask(&[0x50], 0).map_err(Trouble::amid)?;
            parts = pages.clone();
        } else {
            for (k, (at, wanted)) in pages.iter().enumerate() {
                tell(to, Step::Read, k, pages.len())?;
                if self.page(*at, wanted.len() as u32)? != *wanted {
                    parts.push((*at, wanted.clone()));
                }
            }
        }
        for (k, (at, wanted)) in parts.iter().enumerate() {
            tell(to, Step::Write, k, parts.len()).map_err(Trouble::amid)?;
            let [high, low] = (wanted.len() as u16).to_be_bytes();
            let mut all = vec![0x64, high, low, b'F'];
            all.extend(wanted);
            self.go_to(*at).and_then(|()| self.ask(&all, 0)).map_err(Trouble::amid)?;
        }
        for (k, (at, wanted)) in pages.iter().enumerate() {
            tell(to, Step::Check, k, pages.len()).map_err(Trouble::amid)?;
            let now = self.page(*at, wanted.len() as u32).map_err(Trouble::amid)?;
            if let Err(e) = compare(*at, wanted, &now) {
                // The loader never writes over itself, and lies at the end.
                let is_loader = !self.is_isp && *at >= size - 0x800 && !parts.is_empty();
                return Err(if is_loader { Trouble::TooLarge { bytes: end as usize, room: *at as usize } } else { e });
            }
        }
        Ok(())
    }

    fn start(&mut self) -> Done<()> {
        self.ask(&[0x51], 0)?;
        if !self.is_isp {
            self.line.pull(false, false)?;
        }
        Ok(())
    }
}

//! What a processor finds at its addresses: memory, the burnt-in program, and the flash through its table.

use super::memory::Memory;
use std::sync::Arc;

/// Where things are in a chip.
#[derive(Clone, Copy, Debug)]
pub struct Map {
    pub rom: u32,
    /// Where a processor begins.
    pub start: u32,
    pub ram: (u32, u32),
    pub low: (u32, u32),
    pub flash: (u32, u32),
    /// What is seen at a second place too: from where to where, and where it is really.
    pub also: &'static [(u32, u32, u32)],
    /// Memory that only the program sees. It is kept behind the other.
    pub inner: (u32, u32),
    /// Where the program sees the last part of the memory once more, with its words in the opposite order.
    pub turned: (u32, u32),
    /// The second processor of the first ESP32 has a ROM of its own. It differs from the other only in these addresses:
    /// what each processor has for itself stands so much later for the second.
    pub apart: (u32, u32, u32),
    /// Whether its processor changes a word in one go (the letter A of RISC-V).
    pub has_atomics: bool,
}

/// A row of the table for the flash that points somewhere.
pub const VALID: u16 = 1 << 15;
/// It leads to the memory beside the chip, which stands behind the same table as the flash.
pub const BESIDE: u16 = 1 << 14;
const ROW: u16 = BESIDE - 1;

/// The rows of the table for the flash. A smaller chip leaves some out.
pub type Table = [u16; ROWS];
pub const ROWS: usize = 640;

#[derive(Clone, Debug)]
pub struct Space {
    pub map: Map,
    pub rom: Arc<[u8]>,
    pub ram: Memory,
    /// The small memory that stays on in deep sleep.
    pub low: Memory,
    pub flash: Memory,
    /// The memory beside the chip (PSRAM), if it has one.
    pub beside: Memory,
    pub table: Table,
    /// Bytes of a page of the table, as a power of two.
    pub page: u32,
    pub other_table: bool,
}

/// Where a byte is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Rom(usize),
    Ram(usize),
    Low(usize),
    Flash(usize),
    Beside(usize),
}

impl Map {
    /// Whether an address, or a second name of it, is one of these.
    fn is_in(&self, what: (u32, u32), at: u32) -> bool {
        let within = |r: (u32, u32)| (r.0..r.1).contains(&at);
        within(what) || self.also.iter().any(|a| within((a.0, a.1)) && (what.0..what.1).contains(&a.2))
    }

    pub fn is_flash(&self, at: u32) -> bool {
        self.is_in(self.flash, at)
    }

    /// Memory that a program can be loaded into.
    pub fn is_ram(&self, at: u32) -> bool {
        let within = |r: (u32, u32)| (r.0..r.1).contains(&at);
        self.is_in(self.ram, at) || self.is_in(self.low, at) || within(self.inner) || within(self.turned)
    }
}

impl Space {
    pub fn new(map: Map, rom: Arc<[u8]>, flash: Memory) -> Space {
        let size = |r: (u32, u32)| (r.1 - r.0) as usize;
        Space {
            map,
            rom,
            ram: Memory::new(size(map.ram) + size(map.inner), 0),
            low: Memory::new(size(map.low), 0),
            flash,
            beside: Memory::new(0, 0),
            table: [0; ROWS],
            page: 16,
            other_table: false,
        }
    }

    /// Finds what is at an address, if so many bytes from there are of one kind.
    pub fn place(&self, at: u32, size: u32) -> Option<Place> {
        let m = &self.map;
        let within = |r: (u32, u32)| at >= r.0 && at < r.1 && r.1 - at >= size;
        let off = |from: u32| (at - from) as usize;
        if within(m.ram) {
            Some(Place::Ram(off(m.ram.0)))
        } else if within(m.flash) {
            let k = off(m.flash.0);
            let row = *self.table.get(k >> self.page)?;
            let at = usize::from(row & ROW) << self.page | k & ((1 << self.page) - 1);
            if row & BESIDE != 0 {
                return (row & VALID != 0 && at < self.beside.len()).then_some(Place::Beside(at));
            }
            // Nothing answers behind the end of the flash, and it shows its first bytes again.
            (row & VALID != 0).then(|| Place::Flash(at % self.flash.len()))
        } else if within((m.rom, m.rom + self.rom.len() as u32)) {
            Some(Place::Rom(off(m.rom)))
        } else if within(m.low) {
            Some(Place::Low(off(m.low.0)))
        } else if within(m.inner) {
            Some(Place::Ram(off(m.inner.0) + (m.ram.1 - m.ram.0) as usize))
        } else if within(m.turned) {
            let last = (m.ram.1 - m.ram.0) as usize - 4;
            Some(Place::Ram(last - (off(m.turned.0) & !3) | at as usize & 3))
        } else {
            let (from, _, to) = m.also.iter().find(|a| within((a.0, a.1)))?;
            self.place(at - from + to, size)
        }
    }

    pub fn load(&self, at: u32, size: u32) -> Option<u32> {
        let get = |m: &Memory, k| match size {
            1 => m.byte(k),
            2 => m.half(k),
            _ => m.word(k),
        };
        Some(match self.place(at, size)? {
            Place::Ram(k) => get(&self.ram, k),
            Place::Low(k) => get(&self.low, k),
            Place::Flash(k) => get(&self.flash, k),
            Place::Beside(k) => get(&self.beside, k),
            Place::Rom(k) => {
                let bytes = self.rom.get(k..k + size as usize)?;
                bytes.iter().rev().fold(0, |sum, b| sum << 8 | u32::from(*b))
            }
        })
    }

    /// What the second processor reads in place of a word that the first would read.
    pub fn second(&self, at: u32, word: u32) -> u32 {
        let (from, to, more) = self.map.apart;
        let is_rom = at.wrapping_sub(self.map.rom) < self.rom.len() as u32;
        if (from..to).contains(&word) && is_rom { word + more } else { word }
    }

    pub fn store(&mut self, at: u32, size: u32, value: u32) -> Option<()> {
        let put = |m: &mut Memory, k| match size {
            1 => m.set_byte(k, value),
            2 => m.set_half(k, value),
            _ => m.set_word(k, value),
        };
        match self.place(at, size)? {
            Place::Ram(k) => put(&mut self.ram, k),
            Place::Low(k) => put(&mut self.low, k),
            Place::Beside(k) => put(&mut self.beside, k),
            _ => return None,
        }
        Some(())
    }

    /// Many bytes, for parts that move them without the processor.
    pub fn read(&self, at: u32, size: usize) -> Vec<u8> {
        (0..size as u32).map(|k| self.load(at.wrapping_add(k), 1).unwrap_or(0) as u8).collect()
    }

    pub fn write(&mut self, at: u32, bytes: &[u8]) {
        for (k, b) in bytes.iter().enumerate() {
            self.store(at.wrapping_add(k as u32), 1, (*b).into());
        }
    }

    /// Says that instructions from here have been taken apart.
    pub fn is_code(&mut self, at: u32, size: u32) {
        let (from, to) = self.map.turned;
        if (from..to).contains(&at) {
            for word in (at & !3..at + size).step_by(4) {
                if let Some(Place::Ram(k)) = self.place(word, 4) {
                    self.ram.is_code(k, k + 4);
                }
            }
            return;
        }
        let end = |k: usize| k + size as usize;
        match self.place(at, size) {
            Some(Place::Ram(k)) => self.ram.is_code(k, end(k)),
            Some(Place::Low(k)) => self.low.is_code(k, end(k)),
            Some(Place::Flash(k)) => self.flash.is_code(k, end(k)),
            Some(Place::Beside(k)) => self.beside.is_code(k, end(k)),
            _ => {}
        }
    }

    pub fn is_stale(&self) -> bool {
        self.ram.is_stale | self.low.is_stale | self.flash.is_stale | self.beside.is_stale | self.other_table
    }

    pub fn forget_code(&mut self) {
        for m in [&mut self.ram, &mut self.low, &mut self.flash, &mut self.beside] {
            m.forget_code();
        }
        self.other_table = false;
    }
}

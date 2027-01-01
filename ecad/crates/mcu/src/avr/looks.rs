//! What a debugger sees of an ATmega, and changes in it. gdb counts the program in bytes, and puts the memory behind it.

use super::{Avr, SPH, SPL};
use crate::looks::{AVR, Register};
use crate::probe::At;

/// Where gdb has the memory, and the bytes that stay without power.
const DATA: u32 = 0x80_0000;
const EEPROM: u32 = 0x81_0000;

impl Avr {
    fn stack(&self) -> u16 {
        u16::from_le_bytes([self.data[SPL], self.data[SPH]])
    }

    pub(super) fn at(&self) -> At {
        At { which: 0, now: self.now, pc: u32::from(self.pc) * 2, stack: self.stack().into() }
    }

    pub(super) fn stands(&mut self) -> bool {
        let places = self.probe.watches().then(|| self.probe.watched().to_vec());
        let new = places.map(|p| self.peek_all(&p));
        self.probe.stands(self.at(), new, false)
    }

    pub fn registers(&self) -> Vec<Register> {
        let own = self.data[..32].iter().chain([&self.status]).map(|b| (8, u32::from(*b)));
        let more = [(16, self.stack().into()), (32, u32::from(self.pc) * 2)];
        AVR.iter().zip(own.chain(more)).map(|(name, (bits, value))| Register::new(name, bits, value.into())).collect()
    }

    pub fn set_register(&mut self, which: usize, value: u32) {
        match which {
            0..32 => self.data[which] = value as u8,
            32 => self.status = value as u8,
            33 => [self.data[SPL], self.data[SPH]] = (value as u16).to_le_bytes(),
            34 => (self.pc, self.sleeps) = ((value / 2) as u16, false),
            _ => {}
        }
    }

    /// What is in the memory, if there is something. To look changes nothing.
    pub fn peek(&mut self, at: u32, count: u32) -> Option<Vec<u8>> {
        let end = at.checked_add(count)?;
        match at {
            ..DATA => (end <= 0x8000).then(|| (at..end).map(|k| self.flash(k as u16)).collect()),
            DATA..EEPROM => {
                let (from, to) = ((at - DATA) as usize, (end - DATA) as usize);
                if to > self.data.len() {
                    return None;
                }
                // To read a part can change it.
                let mut copy = self.clone();
                Some((from..to).map(|k| copy.load(k as u16)).collect())
            }
            _ => None,
        }
    }

    pub(super) fn peek_all(&mut self, places: &[(u32, u32)]) -> Vec<u8> {
        places.iter().flat_map(|&(at, count)| self.peek(at, count).unwrap_or(vec![0; count as usize])).collect()
    }

    /// Writes to the memory, or to a part as the program would. False if nothing is there.
    pub fn poke(&mut self, at: u32, bytes: &[u8]) -> bool {
        let Some(from) = at.checked_sub(DATA).filter(|f| *f as usize + bytes.len() <= self.data.len()) else {
            return false;
        };
        for (k, byte) in (from as u16..).zip(bytes) {
            self.store(k, *byte);
        }
        true
    }

    /// Stops when one of these pieces of memory has changed.
    pub fn watch_memory(&mut self, places: Vec<(u32, u32)>) {
        let seen = self.peek_all(&places);
        self.probe.watch(places, seen);
    }

    pub fn step_from_here(&mut self, range: (u32, u32)) {
        self.probe.step(self.at(), range);
    }
}

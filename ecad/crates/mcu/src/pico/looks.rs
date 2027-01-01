//! What a debugger sees of an RP2040, and changes in it. Each of its two processors is asked by its number.

use super::cpu::{SP, Size};
use super::{FLASH, Pico};
use crate::looks::{ARM, Register};
use crate::probe::At;

/// The instruction that asks for a debugger.
const BREAK: u16 = 0xBE;

impl Pico {
    pub(super) fn at(&self, which: usize) -> At {
        let c = &self.cpus[which];
        At { which, now: c.now, pc: c.pc, stack: c.r[SP] }
    }

    /// Whether a debugger lets it stand here. An instruction that only asks for one is gone over.
    pub(super) fn stands(&mut self, which: usize) -> Option<bool> {
        let asks = self.w.code(self.cpus[which].pc).is_some_and(|op| op >> 8 == BREAK);
        let new = self.probe.watches().then(|| self.watched());
        if self.probe.stands(self.at(which), new, asks) {
            self.cpus.iter_mut().for_each(|c| c.forget_mark());
            return Some(true);
        }
        if asks {
            let period = self.w.parts.period;
            self.cpus[which].pc += 2;
            self.cpus[which].now += period;
        }
        asks.then_some(false)
    }

    fn watched(&self) -> Vec<u8> {
        self.probe.watched().iter().flat_map(|&(at, count)| self.memory(at, count).unwrap_or(vec![0; count as usize])).collect()
    }

    fn memory(&self, at: u32, count: u32) -> Option<Vec<u8>> {
        (0..count).map(|k| self.w.peek(at.wrapping_add(k)).map(|b| b as u8)).collect()
    }

    pub fn registers(&self, which: usize) -> Vec<Register> {
        ARM.iter().zip(self.cpus[which].seen()).map(|(name, value)| Register::new(name, 32, value.into())).collect()
    }

    pub fn set_register(&mut self, which: usize, register: usize, value: u32) {
        self.cpus[which].set_seen(register, value);
    }

    /// What is in the memory, if there is something. To look changes nothing.
    pub fn peek(&mut self, which: usize, at: u32, count: u32) -> Option<Vec<u8>> {
        if let Some(all) = self.memory(at, count) {
            return Some(all);
        }
        // To read a part can change it.
        let kept = self.keep();
        let fault = self.cpus[which].fault.take();
        let mut out = Vec::new();
        for from in at..at.saturating_add(count) {
            let value = if from & 3 == 0 || out.is_empty() {
                self.cpus[which].load(&mut self.w, from & !3, Size::Word) >> (8 * (from & 3))
            } else {
                u32::from_le_bytes([out[out.len() - 1], 0, 0, 0])
            };
            if self.cpus[which].fault.is_some() {
                break;
            }
            // All bytes of the word at once, as a part may give another one next time.
            let bytes = value.to_le_bytes();
            let have = if from & 3 == 0 || out.is_empty() { 4 - (from & 3) as usize } else { 0 };
            out.extend(&bytes[..have]);
        }
        self.go_back(&kept);
        self.cpus[which].fault = fault;
        (out.len() >= count as usize).then(|| {
            out.truncate(count as usize);
            out
        })
    }

    /// Writes to the memory, or to a part as the program would. False if nothing is there.
    pub fn poke(&mut self, which: usize, at: u32, bytes: &[u8]) -> bool {
        if at >> 26 == FLASH >> 26 {
            return false;
        }
        let fault = self.cpus[which].fault.take();
        let mut k = 0;
        while k < bytes.len() {
            let (rest, to) = (&bytes[k..], at.wrapping_add(k as u32));
            let (size, step) = match rest.len() {
                4.. if to & 3 == 0 => (Size::Word, 4),
                2.. if to & 1 == 0 => (Size::Half, 2),
                _ => (Size::Byte, 1),
            };
            let value = rest[..step].iter().rev().fold(0, |all, b| all << 8 | u32::from(*b));
            self.cpus[which].store(&mut self.w, to, size, value);
            if self.cpus[which].fault.is_some() {
                break;
            }
            k += step;
        }
        self.cpus[which].fault = fault;
        k >= bytes.len()
    }

    /// Stops when one of these pieces of memory has changed.
    pub fn watch_memory(&mut self, places: Vec<(u32, u32)>) {
        self.probe.watch(places, Vec::new());
        let seen = self.watched();
        self.probe.watch(self.probe.watched().to_vec(), seen);
    }

    pub fn step_from_here(&mut self, which: usize, range: (u32, u32)) {
        // One that the program has not begun yet has no instruction to do. Then the other one steps.
        let (which, range) = if self.cpus[which & 1].is_off { (1 - (which & 1), (0, 0)) } else { (which, range) };
        self.probe.step(self.at(which), range);
    }

    /// A debugger holds it where it begins, before what is burnt in looks for a program.
    pub fn hold(&mut self) {
        self.w.parts.waits_for_cable = false;
        self.cpus[0].begin(0, 0x2004_1F00, super::rom::waits_at());
    }

    /// Loops that only wait are looked at anew.
    pub fn forget_marks(&mut self) {
        self.cpus.iter_mut().for_each(|c| c.forget_mark());
    }
}

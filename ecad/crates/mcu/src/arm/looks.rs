//! What a debugger sees of an STM32 or nRF52, and changes in it.

use super::ops::{Op, Size};
use super::{Arm, SP};
use crate::looks::{ARM, FLOAT, Register};
use crate::probe::At;

impl Arm {
    pub(super) fn at(&self) -> At {
        At { which: 0, now: self.core.now, pc: self.core.pc, stack: self.core.r[SP] }
    }

    /// Whether a debugger lets it stand here. An instruction that only asks for one is gone over.
    pub(super) fn stands(&mut self) -> Option<bool> {
        let asks = matches!(self.line(self.core.pc), Some(line) if line.op == Op::Break);
        let places = self.probe.watches().then(|| self.probe.watched().to_vec());
        let new = places.map(|p| self.peek_all(&p));
        if self.probe.stands(self.at(), new, asks) {
            self.forget_marks();
            return Some(true);
        }
        if asks {
            self.core.pc += 2;
            self.core.now += 1;
        }
        asks.then_some(false)
    }

    pub fn has_unit(&self) -> bool {
        self.shape.is_big
    }

    pub fn registers(&self) -> Vec<Register> {
        let core = (0..15).map(|k| self.core.r[k]).chain([self.core.pc, self.status()]);
        let more = [8, 9, 16, 17, 19, 20].map(|k| self.special(k));
        let mut all: Vec<Register> = ARM.iter().zip(core.chain(more)).map(|(n, v)| Register::new(n, 32, v.into())).collect();
        if self.shape.is_big {
            let s = &self.unit.s;
            let pairs = s.chunks_exact(2).map(|p| u64::from(p[1]) << 32 | u64::from(p[0]));
            all.extend(FLOAT.iter().zip(pairs).map(|(n, v)| Register::new(n, 64, v)));
            all.push(Register::new("fpscr", 32, self.unit.status.into()));
        }
        all
    }

    pub fn set_register(&mut self, which: usize, value: u64) {
        let low = value as u32;
        match which {
            SP => self.core.r[SP] = low & !3,
            0..=14 => self.core.r[which] = low,
            15 => {
                self.core.pc = low & !1;
                (self.core.fault, self.core.block, self.core.sleeps) = (None, 0, false);
            }
            16 => self.set_flags(low),
            17..=22 => self.set_special([8, 9, 16, 17, 19, 20][which - 17], 2, low),
            23..=38 if self.shape.is_big => {
                let k = (which - 23) * 2;
                (self.unit.s[k], self.unit.s[k + 1]) = (low, (value >> 32) as u32);
            }
            39 => self.unit.status = low,
            _ => {}
        }
        self.after();
    }

    /// What is in the memory, if there is something. To look changes nothing.
    pub fn peek(&mut self, at: u32, count: u32) -> Option<Vec<u8>> {
        let end = at.checked_add(count)?;
        let inside = |from: u32, size: usize| (at.wrapping_sub(from) as usize).checked_add(count as usize).is_some_and(|e| e <= size);
        if inside(super::memory::RAM, self.shape.ram) {
            let k = at.wrapping_sub(super::memory::RAM) as usize;
            return Some(self.ram.bytes[k..k + count as usize].to_vec());
        }
        if at < 0x1000_0000 {
            let byte = |k: u32| self.program.load((at.wrapping_add(k) & 0x7FF_FFFF) as usize, 1).map(|b| b as u8);
            return (0..count).map(byte).collect();
        }
        // To read a part can change it.
        let kept = self.keep();
        let (fault, mut out) = (self.core.fault.take(), Vec::new());
        let mut from = at;
        while from < end {
            let (size, step) = if from & 3 == 0 && end - from >= 4 { (Size::Word, 4) } else { (Size::Byte, 1) };
            let value = self.load(from, size);
            if self.core.fault.is_some() {
                break;
            }
            out.extend(&value.to_le_bytes()[..step]);
            from += step as u32;
        }
        self.go_back(&kept);
        self.core.fault = fault;
        (out.len() == count as usize).then_some(out)
    }

    pub(super) fn peek_all(&mut self, places: &[(u32, u32)]) -> Vec<u8> {
        places.iter().flat_map(|&(at, count)| self.peek(at, count).unwrap_or(vec![0; count as usize])).collect()
    }

    /// Writes to the memory, or to a part as the program would. False if nothing is there.
    pub fn poke(&mut self, at: u32, bytes: &[u8]) -> bool {
        let fault = self.core.fault.take();
        let count = bytes.len() as u32;
        let mut k = 0;
        while k < count {
            let rest = &bytes[k as usize..];
            let to = at.wrapping_add(k);
            let (size, step) = match rest {
                [_, _, _, _, ..] if to & 3 == 0 => (Size::Word, 4),
                [_, _, ..] if to & 1 == 0 => (Size::Half, 2),
                _ => (Size::Byte, 1),
            };
            let value = rest[..step].iter().rev().fold(0, |all, b| all << 8 | u32::from(*b));
            self.store(to, size, value);
            if self.core.fault.is_some() {
                break;
            }
            k += step as u32;
        }
        self.core.fault = fault;
        self.after();
        k >= count
    }

    /// Stops when one of these pieces of memory has changed.
    pub fn watch_memory(&mut self, places: Vec<(u32, u32)>) {
        let seen = self.peek_all(&places);
        self.probe.watch(places, seen);
    }

    /// Time goes by while a debugger holds it: the parts around the core go on, and the program does not. What counts
    /// inside of the core stands still, and the watchdog waits.
    pub fn rest(&mut self, until: f64) {
        let end = self.cycle(until).max(self.core.now);
        loop {
            let due = self.parts.next();
            if due > end || self.parts.wants_reset() {
                break;
            }
            self.core.now = due.max(self.core.now);
            self.parts.look(due);
            self.after();
            if self.parts.next() == due {
                break;
            }
        }
        self.core.now = self.cycle(until).max(self.core.now);
    }

    /// Loops that only wait are looked at anew.
    pub fn forget_marks(&mut self) {
        self.mark.is_set = false;
    }

    pub fn step_from_here(&mut self, range: (u32, u32)) {
        self.probe.step(self.at(), range);
    }
}

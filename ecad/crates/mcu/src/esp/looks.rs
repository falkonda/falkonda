//! What a debugger sees of an ESP32 with a RISC-V processor, and changes in it.

use super::Esp;
use super::core::Cpu;
use super::cores::Cores;
use super::space::Space;
use crate::looks::{CONTROL, RISC, Register};
use crate::probe::{At, Probe};

impl Cpu {
    pub(super) fn at(&self) -> At {
        At { which: 0, now: self.now, pc: self.pc, stack: self.x[2] }
    }

    /// Whether a debugger lets it stand here. An instruction that only asks for one is gone over.
    pub(super) fn stands(&mut self, space: &Space, probe: &mut Probe) -> Option<bool> {
        let size = match (space.load(self.pc, 2), space.load(self.pc.wrapping_add(2), 2)) {
            (Some(0x9002), _) => 2,
            (Some(0x0073), Some(0x0010)) => 4,
            _ => 0,
        };
        let new = probe.watches().then(|| watched(space, probe.watched()));
        if probe.stands(self.at(), new, size > 0) {
            return Some(true);
        }
        self.pc += size;
        self.now += u64::from(self.step) * u64::from(size > 0);
        (size > 0).then_some(false)
    }
}

fn watched(space: &Space, places: &[(u32, u32)]) -> Vec<u8> {
    places.iter().flat_map(|p| space.read(p.0, p.1 as usize)).collect()
}

impl Esp {
    /// Whether a debugger can look into it: not yet into the older kind.
    pub fn is_risc(&self) -> bool {
        matches!(self.cores, Cores::Risc(_))
    }

    pub fn registers(&self) -> Vec<Register> {
        let Cores::Risc(cpu) = &self.cores else { return Vec::new() };
        let own = cpu.x.iter().copied().chain([cpu.pc]);
        let more = CONTROL.iter().zip([cpu.status, cpu.table, cpu.scratch, cpu.back, cpu.cause, cpu.value]);
        let own = RISC.iter().zip(own).map(|(name, value)| Register::new(name, 32, value.into()));
        own.chain(more.map(|((name, _), value)| Register::new(name, 32, value.into()))).collect()
    }

    pub fn set_register(&mut self, which: usize, value: u32) {
        let Cores::Risc(cpu) = &mut self.cores else { return };
        match which {
            1..32 => cpu.x[which] = value,
            32 => (cpu.pc, cpu.sleeps) = (value & !1, false),
            33 => cpu.status = value,
            34 => cpu.table = value,
            35 => cpu.scratch = value,
            36 => cpu.back = value & !1,
            37 => cpu.cause = value,
            38 => cpu.value = value,
            _ => {}
        }
        cpu.alone = None;
    }

    /// What is in the memory, if there is something. To look changes nothing.
    pub fn peek(&mut self, at: u32, count: u32) -> Option<Vec<u8>> {
        let end = at.checked_add(count)?;
        let own: Option<Vec<u8>> = (at..end).map(|k| self.space.load(k, 1).map(|b| b as u8)).collect();
        if own.is_some() {
            return own;
        }
        // To read a part can change it.
        let kept = self.keep();
        let now = self.moment();
        let words = (at & !3..end).step_by(4).map(|k| {
            let word = self.space.load(k, 4);
            word.or_else(|| self.parts.load(k, 4, now, &mut self.space)).map(u32::to_le_bytes)
        });
        let words: Option<Vec<[u8; 4]>> = words.collect();
        self.go_back(&kept);
        let first = (at & 3) as usize;
        Some(words?.into_iter().flatten().skip(first).take(count as usize).collect())
    }

    /// Writes to the memory, or to a part as the program would. False if nothing is there.
    pub fn poke(&mut self, at: u32, bytes: &[u8]) -> bool {
        let mut k = 0;
        while k < bytes.len() {
            let (rest, to) = (&bytes[k..], at.wrapping_add(k as u32));
            let step = match rest.len() {
                4.. if to & 3 == 0 => 4,
                2.. if to & 1 == 0 => 2,
                _ => 1,
            };
            let value = rest[..step].iter().rev().fold(0, |all, b| all << 8 | u32::from(*b));
            let now = self.moment();
            let done = self.space.store(to, step as u32, value);
            if done.or_else(|| self.parts.store(to, step as u32, value, now, &mut self.space)).is_none() {
                return false;
            }
            k += step;
        }
        true
    }

    /// Stops when one of these pieces of memory has changed.
    pub fn watch_memory(&mut self, places: Vec<(u32, u32)>) {
        let seen = watched(&self.space, &places);
        self.probe.watch(places, seen);
    }

    pub fn step_from_here(&mut self, range: (u32, u32)) {
        if let Cores::Risc(cpu) = &self.cores {
            self.probe.step(cpu.at(), range);
        }
    }
}

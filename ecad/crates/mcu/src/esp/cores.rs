//! The processors of a chip: one of RISC-V, or one or two of the older Xtensa kind. Two of them run by turns, a
//! microsecond each, as they share one memory and the same parts.

use super::core;
use super::model::{Model, Processors};
use super::parts::{HZ, Parts};
use super::space::Space;
use super::xtensa;
use crate::Probe;

/// Ticks that one of two may be ahead of the other.
const AHEAD: u64 = HZ / 1_000_000;

/// Pieces of the program, taken apart.
#[derive(Clone, Debug, Default)]
pub struct Codes {
    risc: core::Code,
    old: xtensa::Code,
}

#[derive(Clone, Debug)]
pub enum Cores {
    Risc(core::Cpu),
    Old(Box<Pair>),
}

/// The second one stands still until the first one starts it.
#[derive(Clone, Debug)]
pub struct Pair {
    cpus: [xtensa::Cpu; 2],
    is_on: bool,
    /// There is no second one.
    is_single: bool,
}

impl Cores {
    pub fn new(model: Model, now: u64, step: u32) -> Cores {
        let from = model.map().start;
        match model.processors() {
            Processors::Risc => Cores::Risc(core::Cpu::new(from, now, step)),
            kind => {
                let cpu = |k| xtensa::Cpu::new(from, now, step, k);
                Cores::Old(Box::new(Pair { cpus: [cpu(false), cpu(true)], is_on: false, is_single: kind == Processors::One }))
            }
        }
    }

    /// The moment up to which all of them have run.
    #[inline]
    pub fn now(&self) -> u64 {
        match self {
            Cores::Risc(cpu) => cpu.now,
            Cores::Old(pair) => pair.now(),
        }
    }

    /// Ticks of a cycle.
    pub fn step(&self) -> u32 {
        match self {
            Cores::Risc(cpu) => cpu.step,
            Cores::Old(pair) => pair.cpus[0].step,
        }
    }

    pub fn pc(&self) -> u32 {
        match self {
            Cores::Risc(cpu) => cpu.pc,
            Cores::Old(pair) => pair.cpus[0].pc,
        }
    }

    /// Whether all of them wait for something to happen.
    pub fn sleeps(&self) -> bool {
        match self {
            Cores::Risc(cpu) => cpu.sleeps,
            Cores::Old(pair) => pair.sleeps(),
        }
    }

    /// Goes on by a piece of the program, or to where something else happens, but not beyond `last`. True if a debugger
    /// lets it stand still. The older kind isn't asked for that yet.
    pub fn go(&mut self, codes: &mut Codes, space: &mut Space, parts: &mut Parts, probe: &mut Probe, last: u64) -> bool {
        match self {
            Cores::Risc(cpu) => {
                cpu.set_step(parts.step);
                if cpu.sleeps && parts.wakes() {
                    cpu.sleeps = false;
                }
                if cpu.takes_interrupts()
                    && let Some(line) = parts.line()
                {
                    if probe.is_on {
                        probe.interrupted(cpu.at());
                    }
                    cpu.sleeps = false;
                    cpu.trap(1 << 31 | line, 0);
                    return false;
                }
                let limit = parts.next.min(last);
                if cpu.sleeps {
                    parts.hunger.waited += limit.saturating_sub(cpu.now);
                    cpu.now = limit.max(cpu.now);
                } else {
                    if probe.is_on
                        && let Some(stands) = cpu.stands(space, probe)
                    {
                        return stands;
                    }
                    cpu.piece(&mut codes.risc, space, parts, probe, limit);
                }
            }
            Cores::Old(pair) => pair.go(&mut codes.old, space, parts, last),
        }
        false
    }

    /// The registers, to look for mistakes.
    pub fn state(&self) -> String {
        match self {
            Cores::Risc(cpu) => cpu.state(),
            Cores::Old(pair) => pair.running().iter().map(xtensa::Cpu::state).collect::<Vec<_>>().join("\n"),
        }
    }
}

impl Pair {
    fn running(&self) -> &[xtensa::Cpu] {
        &self.cpus[..1 + usize::from(self.is_on)]
    }

    #[inline]
    fn now(&self) -> u64 {
        let first = self.cpus[0].now;
        if self.is_on { first.min(self.cpus[1].now) } else { first }
    }

    fn sleeps(&self) -> bool {
        self.running().iter().all(|c| c.sleeps)
    }

    fn go(&mut self, code: &mut xtensa::Code, space: &mut Space, parts: &mut Parts, last: u64) {
        let second = parts.second();
        self.is_on = second.is_on;
        let held = second.held;
        if std::mem::take(&mut second.begins) {
            let now = self.cpus[0].now;
            self.cpus[1] = xtensa::Cpu::new(space.map.start, now, parts.step, true);
        }
        let count = 1 + usize::from(self.is_on);
        for (k, cpu) in self.cpus[..count].iter_mut().enumerate() {
            cpu.set_step(parts.step);
            let outside = parts.outside(k);
            cpu.see(outside);
            if held[k] {
                continue;
            }
            if let Some(level) = cpu.wanted(outside) {
                cpu.interrupt(level);
            }
        }
        // The one that is behind goes on. One that waits, or is held by the other, is never behind one that works.
        let rests = [0, 1].map(|k| self.cpus[k].sleeps || held[k]);
        let is_second = self.is_on && (self.cpus[1].now, rests[1]) < (self.cpus[0].now, rests[0]);
        let (cpu_rests, other_rests) = if is_second { (rests[1], rests[0]) } else { (rests[0], rests[1]) };
        let (mine, other) = self.cpus.split_at_mut(1);
        let (cpu, other) = if is_second { (&mut other[0], &mut mine[0]) } else { (&mut mine[0], &mut other[0]) };
        let own = |cpu: &xtensa::Cpu, k: usize| if held[k] { u64::MAX } else { cpu.next };
        let mut limit = parts.next.min(last).min(own(cpu, usize::from(is_second)));
        if self.is_on {
            limit = limit.min(if other_rests { own(other, usize::from(!is_second)) } else { other.now + AHEAD });
        }
        let from = cpu.now;
        if cpu_rests {
            cpu.now = limit.max(cpu.now);
            parts.hunger.waited += (cpu.now - from) / if self.is_single { 1 } else { 2 };
        } else {
            cpu.piece(code, space, parts, limit);
        }
        if self.is_single {
            return;
        }
        if !self.is_on {
            parts.hunger.waited += (cpu.now - from) / 2;
        } else if other_rests && other.now < cpu.now {
            parts.hunger.waited += (cpu.now - other.now) / 2;
            other.now = cpu.now;
        }
    }
}

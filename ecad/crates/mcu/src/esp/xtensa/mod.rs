//! The Xtensa processor of the ESP32, S2 and S3. It has 64 registers and sees 16 of them through a window that
//! moves with each call, and loops that need no jump.

mod core;
mod float;
mod ops;

use super::model::Model;
use super::parts::Parts;
use super::space::{Map, Space};
use super::Memory;
pub use core::{Code, Cpu};

/// Runs a bare program that lies in memory from `at` on, until it waits for an interrupt or a time is over, and gives
/// back the memory. It is there to hold the processor against others.
pub fn run_bare(at: u32, memory: &[u8], pc: u32, cycles: u64) -> Vec<u8> {
    let ram = (at, at + memory.len() as u32);
    let map = Map { rom: 0, ram, start: 0, low: (0, 0), flash: (0, 0), also: &[], inner: (0, 0), turned: (0, 0), apart: (0, 0, 0), has_atomics: false };
    let mut space = Space::new(map, Vec::new().into(), Memory::new(0, 0));
    space.ram.put(0, memory);
    let mut parts = Parts::new(Model::C6.burnt().resets.clone(), None);
    let (mut cpu, mut code) = (Cpu::new(pc, 0, 1, false), Code::default());
    while !cpu.sleeps && cpu.now < cycles {
        cpu.piece(&mut code, &mut space, &mut parts, cycles);
        parts.is_urgent = false;
    }
    space.ram.bytes.to_vec()
}

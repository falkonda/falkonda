//! The part that sends sound to a chip with an amplifier or a converter (I2S): a clock for the bits, a
//! wire that says which side is meant, and one with the numbers, which it takes from memory by itself.
//! Listening and quick pulses (PDM) are missing.

use super::super::model::Model;
use super::{HZ, Parts, base, carrier, due};
use crate::esp::space::Space;
use crate::{Stop, Tones};

/// Signals: the clock of the bits, the side, and the data.
const CLOCK: [u8; 2] = [13, 152];
const SIDE: [u8; 2] = [14, 153];
const DATA: [u8; 2] = [15, 154];
/// Where each of the two has its registers and its clock. Only the ESP32-S3 has a second one.
const BASES: [u32; 2] = [base::SOUND, base::MORE_SOUND];
const CLOCKS: [u32; 2] = [0x70, 0x210];
const DUES: [usize; 2] = [due::SOUND, due::MORE_SOUND];
/// So many frames are taken out of memory at once. The real one has room for 64 words.
const FRAMES: u32 = 16;

/// How what goes out is laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shape {
    /// Numbers for each frame, bits that each has room for, and bits that count.
    slots: u32,
    room: u32,
    bits: u32,
    /// Ticks for each bit.
    bit: f64,
    /// Bits for which the wire for the side has its first level, and that level.
    first: u32,
    first_level: bool,
    /// The data come one bit after the side has changed.
    late: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Sound {
    runs: bool,
    shape: Shape,
    /// The numbers that go out now, with their first bit highest.
    words: Vec<u32>,
    begun: f64,
    /// Halves of bits that are out already, if somebody has to see the edges.
    half: Option<u32>,
    has_asked: bool,
    /// The last bit of the frame before.
    last: bool,
}

impl Sound {
    pub(super) fn runs(&self) -> bool {
        self.runs
    }
}

impl Parts {
    fn has_sound(&self, u: usize, bit: u32) -> bool {
        self.has(BASES[u] + 0x24, bit)
    }

    /// Ticks of its clock, from the source and a division that isn't whole.
    fn sound_clock(&self, u: usize) -> f64 {
        if self.model() == Model::First {
            return self.older_sound_clock(u);
        }
        let conf = self.get(base::CLOCKS + CLOCKS[u]);
        let hz = self.speeds().sound[(conf >> 20 & 3) as usize];
        let parts = self.get(base::CLOCKS + CLOCKS[u] + 4);
        let (z, y, x) = (parts & 0x1FF, parts >> 9 & 0x1FF, parts >> 18 & 0x1FF);
        let part = if z == 0 {
            0.0
        } else {
            let less = f64::from(z) / f64::from((x + 1) * z + y);
            if parts >> 27 & 1 != 0 { 1.0 - less } else { less }
        };
        HZ as f64 / hz * (f64::from((conf >> 12 & 0xFF).max(1)) + part)
    }

    fn sound_shape(&self, u: usize) -> Shape {
        let conf = self.get(BASES[u] + 0x2C);
        let room = (conf >> 24 & 31) + 1;
        Shape {
            slots: self.bits(BASES[u] + 0x54, 16, 4) + 1,
            room,
            bits: ((conf >> 13 & 31) + 1).min(room),
            bit: self.sound_clock(u) * f64::from((conf >> 7 & 63) + 1),
            first: (conf & 0x7F) + 1,
            first_level: self.has_sound(u, 17),
            late: conf >> 29 & 1 != 0,
        }
    }

    /// Takes the numbers of the next frames out of memory.
    fn take_sound(&mut self, u: usize, space: &mut Space) {
        let shape = self.sound_shape(u);
        self.sounds[u].shape = shape;
        let enabled = self.get(BASES[u] + 0x54) & 0xFFFF;
        let is_on = |k: u32| enabled >> k & 1 != 0;
        let (is_mono, is_same) = (self.has_sound(u, 5), self.has_sound(u, 6));
        let skips = self.has(BASES[u] + 0x54, 20);
        // With one number for all, the others are only told what the first one is.
        let takes = |k: u32| if is_mono { k == enabled.trailing_zeros() } else { skips || is_on(k) };
        let is_first = self.model() == Model::First;
        let size = match shape.bits {
            0..=16 if is_first => 2,
            _ if is_first => 4,
            0..=8 => 1,
            9..=16 => 2,
            17..=24 if !self.has_sound(u, 16) => 3,
            _ => 4,
        };
        let count = (0..shape.slots).filter(|k| takes(*k)).count() * size * FRAMES as usize;
        let mut bytes = self.fetch(carrier::SOUND + u as u32, count, space).unwrap_or_default();
        bytes.resize(count, 0);
        if is_first && size == 2 && self.older_sound_turns(u) {
            bytes.chunks_exact_mut(4).for_each(|word| word.rotate_left(2));
        }
        let mut bytes = bytes.chunks_exact(size);
        let single = self.get(BASES[u] + 0x68);
        let (is_big, is_low_first) = (self.has_sound(u, 7), self.has_sound(u, 18));
        let is_left = self.has_sound(u, 15);
        let raise = |value: u32| {
            // Numbers that don't fill their place stand at its upper end in the first ESP32.
            let value = value << (32 - if is_first { size as u32 * 8 } else { shape.bits });
            let value = if is_low_first { value.reverse_bits() << (32 - shape.bits) } else { value };
            if is_left { value } else { value >> (shape.room - shape.bits) }
        };
        let mut words = Vec::with_capacity((shape.slots * FRAMES) as usize);
        for _ in 0..FRAMES {
            let mut before = None;
            for k in 0..shape.slots {
                let own = takes(k).then(|| bytes.next()).flatten().map(|b| {
                    let add = |sum: u32, b: &u8| sum << 8 | u32::from(*b);
                    raise(if is_big { b.iter().fold(0, add) } else { b.iter().rev().fold(0, add) })
                });
                let own = own.filter(|_| is_on(k));
                before = own.or(before);
                words.push(own.or(before.filter(|_| is_same)).unwrap_or_else(|| raise(single)));
            }
        }
        self.sounds[u].words = words;
    }

    fn sound_bits(&self, u: usize) -> u32 {
        self.sounds[u].words.len() as u32 * self.sounds[u].shape.room
    }

    /// The level of the data and of the side at a bit.
    fn sound_levels(&self, u: usize, bit: u32) -> (bool, bool) {
        let Sound { shape, words, last, .. } = &self.sounds[u];
        let is_first = bit % (shape.slots * shape.room) < shape.first;
        let own = |bit: u32| words[(bit / shape.room) as usize] >> (31 - bit % shape.room) & 1 != 0;
        let data = match (shape.late, bit) {
            (true, 0) => *last,
            (true, _) => own(bit - 1),
            _ => own(bit),
        };
        (data, is_first == shape.first_level)
    }

    /// What goes out now, for those who can take it at once.
    pub fn tones(&self, speed: f64) -> Option<Tones> {
        let u = self.tones_of;
        let Sound { shape, words, .. } = &self.sounds[u];
        let is_even = shape.slots * shape.room == 2 * shape.first;
        if self.sounds[u].half != Some(0) || !self.sounds[u].runs || !is_even {
            return None;
        }
        Some(Tones {
            clock: self.only_pin(CLOCK[u])?,
            side: self.only_pin(SIDE[u])?,
            data: self.only_pin(DATA[u])?,
            words: words.clone(),
            slots: shape.slots as usize,
            room: shape.room,
            is_late: shape.late,
            is_left_first: !shape.first_level,
            frame: f64::from(shape.slots * shape.room) * shape.bit / speed,
        })
    }

    /// Whoever is on the wires has them all.
    pub fn tones_are_taken(&mut self, now: u64) {
        let u = self.tones_of;
        self.sounds[u].half = None;
        self.set_due(DUES[u], self.sound_ends(u).max(now + 1));
    }

    fn sound_ends(&self, u: usize) -> u64 {
        (self.sounds[u].begun + f64::from(self.sound_bits(u)) * self.sounds[u].shape.bit) as u64
    }

    pub(super) fn sound_moves(&mut self, u: usize, now: u64, space: &mut Space) {
        if !self.sounds[u].runs {
            return;
        }
        let Some(half) = self.sounds[u].half else {
            // The next ones, right behind the last.
            self.sounds[u].begun += f64::from(self.sound_bits(u)) * self.sounds[u].shape.bit;
            return self.begin_sound(u, now, space);
        };
        if half == 0 && !self.sounds[u].has_asked {
            if self.stop.is_some() {
                // First what else has just happened has to be seen.
                return self.set_due(DUES[u], now + 1);
            }
            self.sounds[u].has_asked = true;
            self.stop = Some(Stop::Tones);
            self.tones_of = u;
            self.is_urgent = true;
            // Without somebody who takes them it goes on by itself.
            return self.set_due(DUES[u], now + 1);
        }
        if half >= self.sound_bits(u) * 2 {
            self.sounds[u].last = self.sounds[u].words.last().is_some_and(|w| {
                w >> (32 - self.sounds[u].shape.room) & 1 != 0
            });
            self.sounds[u].half = None;
            return self.sound_moves(u, now, space);
        }
        if half % 2 == 0 {
            let (data, side) = self.sound_levels(u, half / 2);
            self.put_signal(CLOCK[u], false, now);
            self.put_signal(SIDE[u], side, now);
            self.put_signal(DATA[u], data, now);
        } else {
            self.put_signal(CLOCK[u], true, now);
        }
        self.sounds[u].half = Some(half + 1);
        let next = self.sounds[u].begun + f64::from(half + 1) * self.sounds[u].shape.bit / 2.0;
        self.set_due(DUES[u], (next as u64).max(now + 1));
    }

    fn begin_sound(&mut self, u: usize, now: u64, space: &mut Space) {
        self.take_sound(u, space);
        self.sounds[u].has_asked = false;
        let is_seen = [CLOCK[u], SIDE[u], DATA[u]].iter().any(|s| self.is_listened(*s));
        self.sounds[u].half = is_seen.then_some(0);
        let next = if is_seen { now + 1 } else { self.sound_ends(u).max(now + 1) };
        self.set_due(DUES[u], next);
    }

    pub(super) fn read_sound(&self, u: usize, k: u32) -> u32 {
        match k {
            0x10 => self.get(BASES[u] + 0x0C) & self.get(BASES[u] + 0x14),
            0x6C => u32::from(!self.sounds[u].runs),
            _ => self.get(BASES[u] + k),
        }
    }

    pub(super) fn write_sound(&mut self, u: usize, k: u32, value: u32, now: u64, space: &mut Space) {
        let at = BASES[u] + k;
        match k {
            0x18 => self.set(BASES[u] + 0x0C, self.get(BASES[u] + 0x0C) & !value),
            0x0C | 0x10 => {}
            // The settings are taken over at once.
            // Its orders to begin anew go away by themselves.
            0x20 => self.set(at, value & !(1 << 8 | 3)),
            0x24 => {
                self.set(at, value & !(1 << 8 | 3));
                // It runs by its own clock, and with plain numbers.
                let runs = value & 1 << 2 != 0 && value & (1 << 3 | 1 << 20 | 1) == 0;
                if runs && !self.sounds[u].runs {
                    self.sounds[u] = Sound { runs, begun: now as f64, ..Sound::default() };
                    self.begin_sound(u, now, space);
                } else if !runs {
                    self.stop_sound(u);
                }
            }
            _ => self.set(at, value),
        }
    }

    pub(super) fn stop_sound(&mut self, u: usize) {
        self.sounds[u] = Sound::default();
        self.set_due(DUES[u], u64::MAX);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{memory::Memory, model};
    use super::*;
    use std::sync::Arc;

    /// Libraries in Rust set the bit that begins anew and never take it away, as it goes away by itself.
    #[test]
    fn it_runs_after_an_order_to_begin_anew() {
        let mut parts = Parts::new(Arc::new([]), None);
        let mut space = Space::new(model::C6, Arc::new([]), Memory::new(0, 0));
        parts.write_sound(0, 0x24, 1, 0, &mut space);
        assert!(!parts.sounds[0].runs);
        let kept = parts.read_sound(0, 0x24);
        parts.write_sound(0, 0x24, kept | 1 << 2, 0, &mut space);
        assert!(parts.sounds[0].runs);
    }
}

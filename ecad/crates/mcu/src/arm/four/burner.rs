//! The flash of an STM32F4 as the program sees it: how long it waits for it, and how it erases and writes it.

use crate::arm::around::{Burn, Waits};

const KEYS: [u32; 2] = [0x4567_0123, 0xCDEF_89AB];
const LOCKED: u32 = 1 << 31;
/// A number has its place in the flash after so long, in seconds.
const WRITES: f64 = 16e-6;

#[derive(Clone, Debug)]
pub struct Burner {
    size: usize,
    /// Two halves with sectors of their own.
    is_double: bool,
    access: u32,
    status: u32,
    control: u32,
    options: u32,
    keys: usize,
    /// It is at work until then.
    pub ends: Option<u64>,
    pub burns: Option<Burn>,
}

impl Burner {
    pub fn new(size: usize, is_large: bool) -> Burner {
        Burner {
            size,
            is_double: is_large && size > 1 << 20,
            access: 0,
            status: 0,
            control: LOCKED,
            options: 0x0FFF_AAED,
            keys: 0,
            ends: None,
            burns: None,
        }
    }

    pub fn waits(&self) -> Waits {
        let data = u64::from(self.access & 15);
        let is_cached = self.access & 1 << 9 != 0;
        // Without its memory for lines, what was read ahead is lost behind a jump.
        Waits { data, jump: if data > 0 && !is_cached { data + 1 } else { data }, is_cached }
    }

    /// Where a sector begins, and its size.
    fn sector(&self, k: usize) -> Option<(usize, usize)> {
        let half = if self.is_double { self.size / 2 } else { self.size };
        let (bank, k) = if self.is_double { (k / 16, k % 16) } else { (0, k) };
        let (from, size) = match k {
            0..=3 => (k * 0x4000, 0x4000),
            4 => (0x1_0000, 0x1_0000),
            _ => ((k - 4) * 0x2_0000, 0x2_0000),
        };
        (from < half).then_some((bank * half + from, size))
    }

    /// Seconds to erase so many bytes, by how many are written at once.
    fn long(&self, size: usize) -> f64 {
        let k = (self.control >> 8 & 3).min(2) as usize;
        match size {
            0x4000 => [0.4, 0.3, 0.25][k],
            0x1_0000 => [1.2, 0.7, 0.55][k],
            0x2_0000 => [2.0, 1.3, 1.0][k],
            _ => [16.0, 11.0, 8.0][k] * size as f64 / (1 << 20) as f64,
        }
    }

    pub fn read(&self, at: u32, now: u64) -> u32 {
        match at {
            0x00 => self.access,
            0x0C => self.status | u32::from(self.ends.is_some_and(|e| e > now)) << 16,
            0x10 => self.control,
            0x14 => self.options,
            _ => 0,
        }
    }

    pub fn write(&mut self, at: u32, value: u32, now: u64, hz: f64) {
        match at {
            0x00 => self.access = value & 0x070F,
            0x04 => {
                let is_right = KEYS.get(self.keys) == Some(&value);
                // After a wrong one it stays closed until the next reset.
                self.keys = if is_right { self.keys + 1 } else { usize::MAX };
                if self.keys == 2 {
                    (self.control, self.keys) = (self.control & !LOCKED, 0);
                }
            }
            0x0C => self.status &= !value,
            0x10 if self.control & LOCKED == 0 => {
                self.control = value & 0x8300_83FF;
                if value & 1 << 16 == 0 || self.ends.is_some() {
                    return;
                }
                let what = if value & 2 != 0 {
                    self.sector((value >> 3 & 31) as usize)
                } else if value & 1 << 2 != 0 {
                    let is_all = !self.is_double || value & 1 << 15 != 0;
                    Some((0, if is_all { self.size } else { self.size / 2 }))
                } else if value & 1 << 15 != 0 && self.is_double {
                    Some((self.size / 2, self.size / 2))
                } else {
                    None
                };
                match what {
                    Some((from, size)) => {
                        self.burns = Some(Burn::Erase { from, size });
                        self.ends = Some(now + (self.long(size) * hz) as u64);
                    }
                    None => self.status |= 1 << 7,
                }
            }
            _ => {}
        }
    }

    /// The program writes to a place in the flash.
    pub fn store(&mut self, at: usize, count: usize, value: u32, now: u64, hz: f64) {
        if self.control & (LOCKED | 1) != 1 {
            self.status |= 1 << 7;
        } else if count != 1 << (self.control >> 8 & 3) {
            self.status |= 1 << 6;
        } else if at + count <= self.size {
            self.burns = Some(Burn::Bytes { at, value, count });
            self.ends = Some(self.ends.unwrap_or(now).max(now) + (WRITES * hz) as u64);
        }
    }

    pub fn look(&mut self, now: u64) {
        if self.ends.is_some_and(|e| e <= now) {
            self.ends = None;
            if self.control & 1 << 24 != 0 {
                self.status |= 1;
            }
        }
    }

    pub fn asks(&self) -> bool {
        self.status & 1 != 0 && self.control & 1 << 24 != 0 || self.status & 0xF2 != 0 && self.control & 1 << 25 != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sectors_are_where_the_sheet_says() {
        let small = Burner::new(0x8_0000, false);
        assert_eq!(small.sector(3), Some((0xC000, 0x4000)));
        assert_eq!(small.sector(4), Some((0x1_0000, 0x1_0000)));
        assert_eq!(small.sector(7), Some((0x6_0000, 0x2_0000)));
        assert_eq!(small.sector(8), None);
        let large = Burner::new(0x20_0000, true);
        assert_eq!(large.sector(16), Some((0x10_0000, 0x4000)));
        assert_eq!(large.sector(27), Some((0x1E_0000, 0x2_0000)));
    }

    #[test]
    fn it_only_writes_when_it_is_open() {
        let mut b = Burner::new(0x4_0000, false);
        b.store(0, 4, 5, 0, 1e6);
        assert!(b.burns.is_none() && b.read(0x0C, 0) == 1 << 7);
        b.write(0x04, KEYS[0], 0, 1e6);
        b.write(0x04, KEYS[1], 0, 1e6);
        b.write(0x10, 1 | 2 << 8, 0, 1e6);
        b.store(8, 4, 5, 10, 1e6);
        assert!(matches!(b.burns, Some(Burn::Bytes { at: 8, value: 5, count: 4 })));
        assert_eq!((b.read(0x0C, 20) >> 16, b.read(0x0C, 26) >> 16), (1, 0));
        b.look(26);
        b.write(0x10, 2 | 5 << 3 | 2 << 8 | 1 << 16, 30, 1e6);
        assert!(matches!(b.burns, Some(Burn::Erase { from: 0x2_0000, size: 0x2_0000 })));
        assert_eq!(b.ends, Some(1_000_030));
    }
}

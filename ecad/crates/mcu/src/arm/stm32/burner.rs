//! The flash of an STM32F1 as the program sees it, from PM0075: two keys open it, pages of 1024 bytes are erased one by
//! one or all at once, and it is written in halves of a word.

use crate::arm::around::Burn;

const KEYS: [u32; 2] = [0x4567_0123, 0xCDEF_89AB];
const LOCKED: u32 = 1 << 7;
/// Bytes of a page in chips with up to 128 KB, which are all that run here.
pub const PAGE: usize = 1024;
/// Typical seconds for half a word, and for a page or all.
const WRITES: f64 = 52.5e-6;
const ERASES: f64 = 30e-3;

#[derive(Clone, Debug)]
pub struct Burner {
    size: usize,
    status: u32,
    control: u32,
    at: u32,
    keys: usize,
    /// It is at work until then.
    pub ends: Option<u64>,
    pub burns: Option<Burn>,
}

impl Burner {
    pub fn new(size: usize) -> Burner {
        Burner { size, status: 0, control: LOCKED, at: 0, keys: 0, ends: None, burns: None }
    }

    pub fn read(&self, at: u32, now: u64) -> u32 {
        match at {
            0x0C => self.status | u32::from(self.ends.is_some_and(|e| e > now)),
            0x10 => self.control,
            0x14 => self.at,
            // Nothing is protected.
            0x1C => 0x03FF_FFFC,
            0x20 => !0,
            _ => 0,
        }
    }

    pub fn write(&mut self, at: u32, value: u32, now: u64, hz: f64) {
        match at {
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
                self.control = value & 0x16B7 | value & LOCKED;
                if value & 1 << 6 == 0 || self.ends.is_some() {
                    return;
                }
                let place = (self.at & 0x7FF_FFFF) as usize & !(PAGE - 1);
                self.burns = match value & 6 {
                    2 if place < self.size => Some(Burn::Erase { from: place, size: PAGE }),
                    4 => Some(Burn::Erase { from: 0, size: self.size }),
                    _ => return,
                };
                self.ends = Some(now + (ERASES * hz) as u64);
            }
            0x14 => self.at = value,
            _ => {}
        }
    }

    /// The program writes to a place in the flash. Gives whether that may be: anything but half a word is a fault.
    pub fn store(&mut self, at: usize, count: usize, value: u32, now: u64, hz: f64) -> bool {
        if count != 2 {
            return false;
        }
        if self.control & (LOCKED | 1) != 1 {
            self.status |= 1 << 2;
        } else if at + count <= self.size {
            self.burns = Some(Burn::Bytes { at, value, count });
            self.ends = Some(self.ends.unwrap_or(now).max(now) + (WRITES * hz) as u64);
        }
        true
    }

    pub fn look(&mut self, now: u64) {
        if self.ends.is_some_and(|e| e <= now) {
            self.ends = None;
            self.control &= !(1 << 6);
            self.status |= 1 << 5;
        }
    }

    pub fn asks(&self) -> bool {
        self.status & 1 << 5 != 0 && self.control & 1 << 12 != 0 || self.status & 0x14 != 0 && self.control & 1 << 10 != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_only_writes_when_it_is_open() {
        let mut b = Burner::new(0x1_0000);
        assert!(!b.store(0, 4, 5, 0, 1e6), "a whole word is a fault");
        assert!(b.store(0, 2, 5, 0, 1e6) && b.burns.is_none() && b.read(0x0C, 0) == 1 << 2);
        b.write(0x04, KEYS[0], 0, 1e6);
        b.write(0x04, KEYS[1], 0, 1e6);
        b.write(0x10, 1, 0, 1e6);
        assert!(b.store(8, 2, 5, 10, 1e6));
        assert!(matches!(b.burns, Some(Burn::Bytes { at: 8, value: 5, count: 2 })));
        assert_eq!((b.read(0x0C, 20) & 1, b.read(0x0C, 62) & 1), (1, 0));
        b.look(62);
        b.write(0x10, 2, 70, 1e6);
        b.write(0x14, 0x0800_0C10, 70, 1e6);
        b.write(0x10, 2 | 1 << 6, 70, 1e6);
        assert!(matches!(b.burns, Some(Burn::Erase { from: 0x0C00, size: PAGE })));
        assert_eq!(b.ends, Some(30_070));
    }
}

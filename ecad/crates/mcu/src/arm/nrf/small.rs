//! Small parts of an nRF52: the sensor for the temperature, chance, one cipher, the watchdog, and events that a
//! program makes itself.

use super::{Block, Events, US, Unit, Want};
use aes::Aes128;
use aes::cipher::{BlockEncrypt, KeyInit};

/// The temperature inside, at 25 °C.
#[derive(Clone, Copy, Debug)]
pub(super) struct Kelvin {
    due: u64,
}

impl Default for Kelvin {
    fn default() -> Kelvin {
        Kelvin { due: u64::MAX }
    }
}

impl Unit for Kelvin {
    fn read(&mut self, at: u32, _now: u64) -> u32 {
        // Quarters of a degree.
        if at == 0x508 { 100 } else { 0 }
    }

    fn task(&mut self, at: u32, now: u64) -> Events {
        self.due = if at == 0 { now + 36 * US } else { u64::MAX };
        0
    }

    fn next(&self) -> u64 {
        self.due
    }

    fn look(&mut self, _now: u64) -> Events {
        self.due = u64::MAX;
        1
    }
}

/// Numbers by chance. Here they are always the same ones, so that a run can be done again.
#[derive(Clone, Copy, Debug)]
pub(super) struct Dice {
    seed: u64,
    config: u32,
    runs: bool,
    shorts: u32,
    due: u64,
}

impl Default for Dice {
    fn default() -> Dice {
        Dice { seed: 0x9E37_79B9_7F4A_7C15, config: 0, runs: false, shorts: 0, due: u64::MAX }
    }
}

impl Dice {
    /// A reset doesn't begin with the same numbers again.
    pub fn begin(&mut self, old: &Dice) {
        self.seed = old.seed;
    }

    fn long(&self) -> u64 {
        if self.config & 1 != 0 { 120 * US } else { 30 * US }
    }
}

impl Unit for Dice {
    fn read(&mut self, at: u32, _now: u64) -> u32 {
        match at {
            0x504 => self.config,
            0x508 => (self.seed >> 32) as u32 & 0xFF,
            _ => 0,
        }
    }

    fn write(&mut self, at: u32, value: u32, _now: u64) -> Events {
        if at == 0x504 {
            self.config = value & 1;
        }
        0
    }

    fn task(&mut self, at: u32, now: u64) -> Events {
        self.runs = at == 0;
        self.due = if self.runs { now + self.long() } else { u64::MAX };
        0
    }

    fn tell(&mut self, block: Block, _now: u64) {
        self.shorts = block.shorts;
    }

    fn next(&self) -> u64 {
        self.due
    }

    fn look(&mut self, now: u64) -> Events {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.runs &= self.shorts & 1 == 0;
        self.due = if self.runs { now + self.long() } else { u64::MAX };
        1
    }
}

/// AES for one block: the key, the text, and the place for what comes out, one after the other in memory.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cipher {
    at: u32,
    /// Words that were read and written, or none if it rests.
    step: Option<u32>,
    words: [u32; 8],
    due: u64,
}

impl Default for Cipher {
    fn default() -> Cipher {
        Cipher { at: 0, step: None, words: [0; 8], due: u64::MAX }
    }
}

impl Unit for Cipher {
    fn read(&mut self, at: u32, _now: u64) -> u32 {
        if at == 0x504 { self.at } else { 0 }
    }

    fn write(&mut self, at: u32, value: u32, _now: u64) -> Events {
        if at == 0x504 {
            self.at = value;
        }
        0
    }

    fn task(&mut self, at: u32, now: u64) -> Events {
        if at == 0 {
            (self.step, self.due) = (Some(0), now + 7 * US);
            0
        } else {
            let was = self.step.take();
            self.due = u64::MAX;
            if was.is_some() { 2 } else { 0 }
        }
    }

    fn next(&self) -> u64 {
        self.due
    }

    fn look(&mut self, _now: u64) -> Events {
        (self.due, self.step) = (u64::MAX, None);
        1
    }

    fn wants(&mut self) -> Option<Want> {
        let k = self.step?;
        let at = self.at.wrapping_add(4 * k);
        match k {
            0..8 => Some(Want::Read(at, 2)),
            8..12 => {
                self.step = Some(k + 1);
                Some(Want::Write(at, 2, self.words[k as usize - 8]))
            }
            _ => None,
        }
    }

    fn take(&mut self, value: u32, _now: u64) -> Events {
        let Some(k) = self.step else { return 0 };
        self.words[k as usize & 7] = value;
        self.step = Some(k + 1);
        if k == 7 {
            let bytes: Vec<u8> = self.words.iter().flat_map(|w| w.to_le_bytes()).collect();
            let mut block = aes::Block::clone_from_slice(&bytes[16..]);
            Aes128::new(aes::cipher::generic_array::GenericArray::from_slice(&bytes[..16])).encrypt_block(&mut block);
            for (to, from) in self.words.iter_mut().zip(block.chunks_exact(4)) {
                *to = u32::from_le_bytes([from[0], from[1], from[2], from[3]]);
            }
        }
        0
    }
}

/// The watchdog.
#[derive(Clone, Copy, Debug)]
pub(super) struct Guard {
    long: u32,
    config: u32,
    /// The places that want to be fed, and those that weren't yet.
    places: u32,
    hungry: u32,
    listens: Events,
    due: u64,
    is_late: bool,
    pub has_bitten: bool,
}

impl Default for Guard {
    fn default() -> Guard {
        Guard { long: !0, config: 1, places: 1, hungry: 0, listens: 0, due: u64::MAX, is_late: false, has_bitten: false }
    }
}

impl Guard {
    fn feed(&mut self, now: u64) {
        self.hungry = self.places;
        self.due = now + (u64::from(self.long.max(15)) + 1) * 15_625 / 8;
    }

    fn runs(&self) -> bool {
        self.due != u64::MAX
    }
}

impl Unit for Guard {
    fn read(&mut self, at: u32, _now: u64) -> u32 {
        match at {
            0x400 => self.runs().into(),
            0x404 => self.hungry,
            0x504 => self.long,
            0x508 => self.places,
            0x50C => self.config,
            _ => 0,
        }
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Events {
        match at {
            // Nothing can be changed once it runs.
            0x504 if !self.runs() => self.long = value,
            0x508 if !self.runs() => self.places = value & 0xFF,
            0x50C if !self.runs() => self.config = value & 9,
            0x600..=0x61C if value == 0x6E52_4635 && self.runs() && !self.is_late => {
                self.hungry &= !(1 << ((at - 0x600) / 4));
                if self.hungry == 0 {
                    self.feed(now);
                }
            }
            _ => {}
        }
        0
    }

    fn task(&mut self, at: u32, now: u64) -> Events {
        if at == 0 && !self.runs() {
            self.feed(now);
        }
        0
    }

    fn tell(&mut self, block: Block, _now: u64) {
        self.listens = block.listens;
    }

    fn next(&self) -> u64 {
        self.due
    }

    fn look(&mut self, now: u64) -> Events {
        if self.is_late || self.listens & 1 == 0 {
            self.has_bitten = true;
            return 0;
        }
        // The program has two beats of the slow clock to write something down.
        self.is_late = true;
        self.due = now + 2 * 15_625 / 8;
        1
    }
}

/// Each task of these makes its event.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Post;

impl Unit for Post {
    fn task(&mut self, at: u32, _now: u64) -> Events {
        if at < 0x40 { 1 << (at / 4) } else { 0 }
    }
}

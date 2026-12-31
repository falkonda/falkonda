//! Four counters of pulses, or eight in the first ESP32, at pins (PCNT), as for the wheels of encoders.

use super::super::model::Model;
use super::{Parts, base, source};

#[derive(Clone, Copy, Debug, Default)]
pub struct Counts {
    values: [i32; 8],
}

/// Where a chip has the registers: how many counters, their values, what they tell, how each one stands, and what holds
/// them.
struct Form {
    units: usize,
    values: u32,
    tells: u32,
    stands: u32,
    holds: u32,
}

const FOUR: Form = Form { units: 4, values: 0x30, tells: 0x40, stands: 0x50, holds: 0x60 };
const EIGHT: Form = Form { units: 8, values: 0x100, tells: 0x120, stands: 0x140, holds: 0x160 };

/// The first of their signals: for each counter two that it counts and two that turn the direction.
pub const FIRST: u8 = 101;
pub const SECOND: u8 = 208;

fn unit(u: usize) -> u32 {
    base::COUNTS + u as u32 * 12
}

impl Parts {
    fn counts_form(&self) -> &'static Form {
        if self.model() == Model::First { &EIGHT } else { &FOUR }
    }

    pub(super) fn counts_hear(&mut self, signal: u8, level: bool) {
        let form = self.counts_form();
        // The second four have theirs somewhere else.
        let k = if signal >= SECOND { usize::from(signal - SECOND) + 16 } else { usize::from(signal - FIRST) };
        let (u, way) = (k / 4, k % 4);
        // Only the first two are counted.
        if way > 1 || self.has(base::COUNTS + form.holds, u as u32 * 2 + 1) {
            return;
        }
        if self.has(base::COUNTS + form.holds, u as u32 * 2) {
            return;
        }
        let conf = self.get(unit(u)) >> (16 + way * 8);
        let mode = if level { conf >> 2 & 3 } else { conf & 3 };
        let other = self.input(signal + 2);
        let turns = if other { conf >> 4 & 3 } else { conf >> 6 & 3 };
        let by = match (mode, turns) {
            (1, 0) | (2, 1) => 1,
            (2, 0) | (1, 1) => -1,
            _ => return,
        };
        self.count(u, by);
    }

    fn count(&mut self, u: usize, by: i32) {
        let half = |at: u32, from: u32| (self.get(at) >> from) as i16;
        let (low, high) = (half(unit(u) + 8, 16), half(unit(u) + 8, 0));
        let marks = [half(unit(u) + 4, 16), half(unit(u) + 4, 0)];
        let old = self.counts.values[u];
        let mut new = old + by;
        let mut told = 0;
        let is_on = |bit: u32| self.has(unit(u), bit);
        if new == high.into() && high != 0 {
            told |= u32::from(is_on(12)) << 5;
            new = 0;
        } else if new == low.into() && low != 0 {
            told |= u32::from(is_on(13)) << 4;
            new = 0;
        }
        for (k, bit) in [(0, 15), (1, 14)] {
            if new == marks[k].into() && is_on(bit) {
                told |= 1 << (2 + k);
            }
        }
        let zero = match (old, new) {
            (1.., 0) => 0,
            (..=-1, 0) => 1,
            (_, ..=-1) => 2,
            _ => 3,
        };
        if new == 0 && is_on(11) {
            told |= 1 << 6;
        }
        self.counts.values[u] = new;
        if told != 0 {
            let form = self.counts_form();
            self.set(base::COUNTS + form.stands + u as u32 * 4, told | zero);
            let at = base::COUNTS + form.tells;
            self.set(at, self.get(at) | 1 << u);
            self.tell_counts();
        }
    }

    fn tell_counts(&mut self) {
        let at = base::COUNTS + self.counts_form().tells;
        let told = self.get(at) & self.get(at + 8);
        self.raise(source::COUNTS, told != 0);
    }

    pub(super) fn read_counts(&self, k: u32) -> u32 {
        let form = self.counts_form();
        let at = base::COUNTS + k;
        if (form.values..form.values + form.units as u32 * 4).contains(&k) {
            u32::from(self.counts.values[((k - form.values) / 4) as usize] as u16)
        } else if k == form.tells + 4 {
            self.get(at - 4) & self.get(at + 4)
        } else {
            self.get(at)
        }
    }

    pub(super) fn write_counts(&mut self, k: u32, value: u32) {
        let form = self.counts_form();
        let at = base::COUNTS + k;
        let ways = form.units as u32 * 4;
        if (form.values..form.values + ways).contains(&k) || (form.stands..form.stands + ways).contains(&k) {
            return;
        }
        match k.wrapping_sub(form.tells) {
            0 | 4 => {}
            0xC => self.set(at - 0xC, self.get(at - 0xC) & !value),
            _ => self.set(at, value),
        }
        if k == form.holds {
            for u in 0..form.units {
                if value >> (u * 2) & 1 != 0 {
                    self.counts.values[u] = 0;
                }
            }
        }
        self.tell_counts();
    }
}

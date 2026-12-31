//! The ESP32-H2: nearly the ESP32-C6 without Wi-Fi. Its parts are the same, some at another place, and it has
//! a quartz of 32 MHz with other clocks from it.

use super::super::model::Model;
use super::front::{Bits, Front, OWN, Row, Wiring, row};
use super::{HZ, Parts, base, source};

const MATRIX: u32 = base::MATRIX;
const MODEM: u32 = 0x600A_D000;
const RADIOS: [std::ops::Range<u32>; 3] =
    [0x6004_0000..0x6004_8000, 0x600A_0000..0x600A_1000, 0x600A_2000..0x600A_4000];
/// The parts of its Bluetooth, and where the ESP32-C6 has them.
const BLUE: [(u32, u32); 4] = [
    (0x600A_1000, 0x600A_1000),
    (0x600A_1800, 0x600A_1800),
    (0x600A_4000, 0x600A_8800),
    (0x600A_5000, 0x600A_9400),
];

const WHOLE: &[Bits] = &[(0, 32, 0)];

/// Parts of 4 KB that stand somewhere else, and where the ESP32-C6 has them.
const MOVED: [(u32, u32); 9] = [
    (0x6000_5000, base::MORE_WIRES),
    (0x6000_6000, 0x6000_5000),
    (0x6000_7000, base::PULSES),
    (0x6000_8000, base::LIGHT),
    (0x6000_9000, base::TIMERS),
    (0x6000_A000, base::TIMERS + 0x1000),
    (0x6000_B000, base::TICKS),
    (0x6000_C000, 0x6000_B000),
    (0x6000_D000, base::SOUND),
];
/// Those at the same place, from and to.
const SAME: [(u32, u32); 9] = [
    (0x6000_0000, 0x6000_5000),
    (0x6000_E000, 0x6001_0000),
    (0x6001_2000, 0x6001_6000),
    (0x6008_0000, 0x6008_2000),
    (0x6008_8000, 0x6008_E000),
    (0x6009_0000, 0x6009_2000),
    (0x600B_0000, 0x600B_3000),
    (0x600C_5000, 0x600C_6000),
    (0x600C_8000, 0x600C_8800),
];

/// A source of interrupts, and what the ESP32-C6 has for it.
const SOURCES: [(u8, u8); 39] = [
    (0, source::POWER),
    (2, source::LOW_TIMER),
    (4, source::LOW_GUARD),
    (7, source::PROCESSOR),
    (8, source::PROCESSOR + 1),
    (9, source::PROCESSOR + 2),
    (10, source::PROCESSOR + 3),
    (13, 28),
    (15, source::BLUE),
    (22, source::PINS),
    (23, source::PINS_URGENT),
    (30, 40),
    (31, 41),
    (32, 42),
    (33, source::UART),
    (34, source::UART + 1),
    (35, source::LIGHT),
    (37, source::USB),
    (38, source::PULSES),
    (39, source::WIRES),
    (40, source::MORE_WIRES),
    (41, source::TIMERS),
    (42, source::TIMERS + 2),
    (43, source::TIMERS + 3),
    (44, source::TIMERS + 5),
    (45, source::TICKS),
    (46, source::TICKS + 1),
    (47, source::TICKS + 2),
    (48, source::VOLTS),
    (49, source::BRIDGE),
    (50, source::COUNTS),
    (53, source::CARRIER_IN),
    (54, source::CARRIER_IN + 1),
    (55, source::CARRIER_IN + 2),
    (56, source::CARRIER_OUT),
    (57, source::CARRIER_OUT + 1),
    (58, source::CARRIER_OUT + 2),
    (59, source::BUS),
    (60, source::CIPHER),
];
const MORE_SOURCES: [(u8, u8); 3] =
    [(61, source::DIGEST), (62, source::LONG), (63, source::CURVE)];

/// The registers of the clocks, and those of the ESP32-C6.
const CLOCKS: [(u32, u32); 47] = [
    (0x00, 0x00),
    (0x04, 0x04),
    (0x08, 0x08),
    (0x0C, 0x0C),
    (0x10, 0x10),
    (0x14, 0x14),
    (0x18, 0x18),
    (0x20, 0x20),
    (0x24, 0x24),
    (0x28, 0x1E0),
    (0x2C, 0x1E4),
    (0x30, 0x28),
    (0x34, 0x2C),
    (0x38, 0x30),
    (0x3C, 0x34),
    (0x40, 0x38),
    (0x44, 0x3C),
    (0x48, 0x40),
    (0x4C, 0x44),
    (0x50, 0x48),
    (0x54, 0x4C),
    (0x58, 0x50),
    (0x5C, 0x54),
    (0x60, 0x58),
    (0x64, 0x5C),
    (0x68, 0x60),
    (0x6C, 0x6C),
    (0x70, 0x70),
    (0x74, 0x74),
    (0x78, 0x78),
    (0x7C, 0x7C),
    (0x80, 0x80),
    (0x84, 0x84),
    (0x88, 0x88),
    (0x8C, 0x8C),
    (0x94, 0x94),
    (0x98, 0x98),
    (0x9C, 0x9C),
    (0xA0, 0xA0),
    (0xB8, 0xBC),
    (0xBC, 0xC0),
    (0xC0, 0xC4),
    (0xC4, 0xC8),
    (0xC8, 0xCC),
    (0xCC, 0xD0),
    (0xD4, 0xD8),
    (0xE0, 0xE4),
];

/// Whether a register keeps its value in deep sleep.
pub(super) fn stays(at: u32) -> bool {
    let own = at.wrapping_sub(OWN);
    (base::POWER..base::POWER + 0x4000).contains(&own) && own & !0x3FF != base::LOW_GUARD
}

impl Front {
    pub fn h2() -> Front {
        let mut pieces = Vec::new();
        for (from, to) in SAME {
            pieces.extend((from..to).step_by(0x800).map(|at| (at, at)));
        }
        for (from, to) in MOVED {
            pieces.extend([(from, to), (from + 0x800, to + 0x800)]);
        }
        pieces.push((MODEM + 0x800, base::ANALOG));
        pieces.extend(BLUE);
        let mut rows: Vec<Row> = Vec::new();
        // One more register stands before these of the power, and before these of the watchdog.
        rows.push(row(base::POWER + 0x158, base::POWER + 0x1B0, &[]));
        for k in (0x15C..=0x1A4).step_by(4) {
            rows.push(row(base::POWER + k, base::POWER + k - 4, WHOLE));
        }
        rows.push(row(base::LOW_GUARD + 0x14, base::LOW_GUARD + 0x40, &[]));
        for k in (0x18..=0x34).step_by(4) {
            rows.push(row(base::LOW_GUARD + k, base::LOW_GUARD + k - 4, WHOLE));
        }
        let wiring = Wiring {
            fast: &[(0, 64), (1, 68), (2, 67), (3, 66), (4, 63), (5, 65), (23, 101), (24, 102), (25, 103), (26, 104), (27, 105)],
            fast_by: 2,
            held: &[9, 23, 24],
            serial: (24, 23),
            plain: 0x0E60_7FC3,
            count: 31,
        };
        Front::new(Model::H2, wiring, &pieces, rows, &[], &[])
    }
}

impl Parts {
    /// Ticks of a cycle of its processor.
    pub(super) fn h2_step(&self) -> u32 {
        let by = (self.own(base::CLOCKS + 0x114) & 0xFF) + 1;
        let one = match self.own(base::CLOCKS + 0x10C) >> 16 & 3 {
            0 => self.quartz() as u32,
            1 => (HZ / 96_000_000) as u32,
            2 => (HZ as f64 / self.speeds().own) as u32,
            _ => (HZ / 64_000_000) as u32,
        };
        one * by
    }

    pub(super) fn read_h2(&mut self, at: u32, now: u64) -> Option<u32> {
        let k = at & 0xFFF;
        Some(match at & 0xFFFF_F000 {
            MATRIX => match k {
                0x104 => self.h2_wants(0),
                0x108 => self.h2_wants(32),
                0x10C => 0,
                _ => self.own(at),
            },
            base::CLOCKS => self.own(at),
            // Its Bluetooth has a counter of 24 bits, which goes by the slow clock.
            0x600B_3000 if k == 0x44 => (now as f64 / HZ as f64 * self.slow()) as u64 as u32 & 0xFF_FFFF,
            // A measurement of the radio is done at once.
            _ if RADIOS.iter().any(|r| r.contains(&at)) => {
                let value = self.own(at);
                self.asked.answer(at, value)
            }
            _ => return None,
        })
    }

    /// The sources that want something, as this chip counts them.
    fn h2_wants(&self, from: u8) -> u32 {
        let is_there = |s: &&(u8, u8)| (from..from + 32).contains(&s.0) && self.lines.wants(s.1);
        let all = SOURCES.iter().chain(&MORE_SOURCES);
        all.filter(is_there).fold(0, |all, s| all | 1 << (s.0 - from))
    }

    /// Whether nothing else is to be done with what was written.
    pub(super) fn write_h2(&mut self, at: u32, value: u32, now: u64) -> bool {
        let k = at & 0xFFF;
        match at & 0xFFFF_F000 {
            MATRIX => {
                self.set_own(at, value);
                for (_, to) in SOURCES.iter().chain(&MORE_SOURCES).filter(|s| u32::from(s.0) == k / 4) {
                    self.lines.set_way(usize::from(*to), value as u8 & 31);
                }
                self.is_urgent = true;
            }
            base::CLOCKS => self.write_h2_clocks(at, k, value, now),
            _ if RADIOS.iter().any(|r| r.contains(&at)) => {
                self.asked.forget();
                self.set_own(at, value);
            }
            _ => return false,
        }
        true
    }

    fn write_h2_clocks(&mut self, at: u32, k: u32, value: u32, now: u64) {
        // The word that lets new clocks begin is done at once.
        self.set_own(at, if k == 0x148 { 0 } else { value });
        if matches!(k, 0x10C | 0x114) {
            self.see_step();
        }
        let Some((_, to)) = CLOCKS.iter().find(|c| c.0 == k) else { return };
        // Which clock a part takes has other numbers here.
        let chosen = value >> 20 & 3;
        let same = match k {
            0x48 | 0x4C | 0x54 | 0x58 => [0, 2, 1, 0][chosen as usize],
            0x38 => [3, 2][(chosen & 1) as usize],
            0x40 => [3, 2, 1, 3][chosen as usize],
            0xA0 => [2, 3, 1, 2][chosen as usize],
            _ => chosen,
        };
        let same = match k {
            // This one has the bit that turns it on where others have the choice.
            0x38 => value & 0xF_FFFF | same << 20 | (value >> 21 & 1) << 22,
            _ => value & !(3 << 20) | same << 20,
        };
        self.write_clocks(*to, same, now);
    }

    /// What is burnt in, besides its address: revision 1.2, and what the factory measured at a typical one.
    pub(super) fn burn_h2(&mut self) {
        self.set(base::FUSES + 0x48, 0xFFFE_0242);
        self.set(base::FUSES + 0x50, 1 << 21 | 2 << 18);
        self.burn(130, 2);
        for k in 0..4 {
            self.burn(145 + k * 10, 600);
        }
        for k in 0..4 {
            self.burn(k * 32, 0x5A17_0000 | k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::memory::Memory;
    use super::super::Space;
    use super::*;
    use std::sync::Arc;

    #[test]
    fn its_bluetooth_has_a_counter_and_gives_its_clock() {
        let burnt = Model::H2.burnt();
        let mut parts = Parts::new(burnt.resets.clone(), burnt.front);
        let mut space = Space::new(super::super::super::model::C6, Arc::new([]), Memory::new(0, 0));
        let mut at = |parts: &mut Parts, us: u64| parts.load(0x600B_3044, 4, us * HZ / 1_000_000, &mut space).unwrap();
        let (first, later) = (at(&mut parts, 1000), at(&mut parts, 11_000));
        assert!((later - first).abs_diff((parts.slow() / 100.0) as u32) <= 1, "{first} {later}");
        // The program asks for the clock with this bit, and waits until it is gone.
        let now = 11_000 * HZ / 1_000_000;
        parts.store(0x600A_1928, 4, 1 << 27, now, &mut space).unwrap();
        assert_eq!(parts.load(0x600A_1928, 4, now, &mut space), Some(0));
        assert_eq!(parts.load(0x600A_1924, 4, now, &mut space), Some(11_000));
    }
}

//! The ESP32-S3. Its parts are those of the ESP32-C3 with a few more of them, and many of its registers stand at
//! other places. So each address becomes the one that the ESP32-C3 has for the same, and what it doesn't have goes to
//! places that are free there. Two processors, more pins and the way to memory beside the chip are its own.

use super::super::model::Model;
use super::super::space::{BESIDE, Space, VALID};
use super::c3::{self, WHOLE};
use super::front::{Bits, Front, OWN, Row, Wiring, row};
use super::{Parts, base, due, otg, source};

const SERIAL: [u32; 3] = [0x6000_0000, 0x6001_0000, 0x6002_E000];
const LOW: u32 = 0x6000_8000;
const SENS: u32 = 0x6000_7000;
/// Free places for what the ESP32-C3 doesn't have among what stays on, and beside its clocks.
const LOW_MORE: u32 = 0x6000_7800;
const SYSTEM_MORE: u32 = 0x6000_7A00;
const MATRIX: u32 = 0x600C_2000;
const CACHE: u32 = 0x600C_4000;
const TABLE: u32 = 0x600C_5000;
const CARRIER: u32 = 0x6003_F000;
const TIMERS: [u32; 2] = [0x6001_F000, 0x6002_0000];
const VOLTS: u32 = 0x6004_0000;
const SPI1: u32 = 0x6000_2000;

/// The second processor, as the first one treats it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Second {
    pub is_on: bool,
    /// It begins at its start now.
    pub begins: bool,
    /// Processors that stand still because one of them wants that.
    pub held: [bool; 2],
}

/// Where the ESP32-C3 has what is at an address among those that stay on, from its first one.
fn low(k: u32) -> Option<u32> {
    Some(match k {
        0x00..=0x6C => k,
        0x74..=0x88 => k - 4,
        0x90..=0xDC => k - 8,
        0xE8..=0xF8 => k - 0x10,
        0x120 => 0xEC,
        0x128..=0x130 => k - 0x38,
        0x138 | 0x13C => k - 0x38,
        0x140 => 0x108,
        0x144 => 0x124,
        _ => return None,
    })
}

/// The address at which the ESP32-C3 has the same.
pub fn as_c3(at: u32) -> u32 {
    let k = at & 0xFFF;
    match at >> 12 {
        0x60007 if k < 0x800 => LOW + 0x800 + k,
        0x60007 => 0x600D_0000 + k,
        0x60008 => match k {
            0x000..0x400 => low(k).map_or(LOW_MORE + (k & 0x1FF), |to| LOW + to),
            0x400..0x800 => at,
            0x800..0x1000 => SENS + k - 0x800,
            _ => at,
        },
        0x6000F => 0x6002_D000 + k,
        0x6002D => 0x6000_F000 + k,
        0x60038 => 0x6004_3000 + k,
        0x600C0 => match k {
            0x00 | 0x04 => SYSTEM_MORE + k,
            0x08..0x64 => at - 8,
            0x64..0x100 => SYSTEM_MORE + k,
            _ => at,
        },
        _ => at,
    }
}

/// Where the ESP32-C6 has the parts that the ESP32-C3 lacks.
const MORE_PIECES: [(u32, u32); 14] = [
    (0x6002_7000, base::MORE_WIRES),
    (0x6002_7800, base::MORE_WIRES + 0x800),
    (0x6002_5000, base::MORE_BUS),
    (0x6002_5800, base::MORE_BUS + 0x800),
    (0x6000_F000, base::MORE_SOUND),
    (0x6000_F800, base::MORE_SOUND + 0x800),
    (0x6002_C000, base::MORE_BRIDGE),
    (0x6002_C800, base::MORE_BRIDGE + 0x800),
    (SERIAL[2], base::MORE_SERIAL),
    (SERIAL[2] + 0x800, base::MORE_SERIAL + 0x800),
    (0x6001_7000, base::COUNTS),
    (0x6001_7800, base::COUNTS + 0x800),
    (0x6001_E000, base::BRIDGE),
    (0x6001_E800, base::BRIDGE + 0x800),
];

/// What a reset of a part is for: its bit, the part as the ESP32-C6 counts them, and its first register.
pub(super) const RENEWS: [(u32, u32, u32); 5] = [
    (10, 0x94, 0x6001_7000),
    (16, 0x21C, 0x6002_5000),
    (17, 0x9C, 0x6001_E000),
    (18, 0x1E0, 0x6002_7000),
    (20, 0x204, 0x6002_C000),
];

/// What can wake it, and the same in the ESP32-C6.
pub(super) const WAKERS: &[(u32, u32)] =
    &[(0, 1), (1, 1 << 1), (2, 1 << 2), (3, 1 << 4), (5, 1 << 3 | 1 << 5), (6, 1 << 6), (7, 1 << 7), (10, 1 << 10)];

/// Whether a register that the ESP32-C3 lacks keeps its value in deep sleep.
pub(super) fn stays(at: u32) -> bool {
    (LOW_MORE..LOW_MORE + 0x200).contains(&at.wrapping_sub(OWN))
}

/// The first 22 pins in the part that stays on in sleep.
const LOW_PADS: u32 = 0x6000_8400;
const LOW_COUNT: u32 = 22;

/// Whether a register chooses the clock of a part that only this one has.
pub(super) fn chooses_clock(at: u32) -> bool {
    matches!(at, 0x6002_E078 | 0x6002_7054 | 0x6002_50E8 | 0x6000_F030..=0x6000_F03C)
}

/// Rows of signals with numbers that follow each other: the first, how many, and the first of the numbers here.
pub(super) fn signals(rows: &[(u8, u8, u8)]) -> Vec<(u8, u8)> {
    rows.iter().flat_map(|(own, count, to)| (0..*count).map(move |k| (own + k, to + k))).collect()
}

const BOTH: [(u8, u8, u8); 16] = [
    (12, 1, 6),
    (15, 1, 9),
    (18, 1, 129),
    (67, 4, 131),
    (81, 2, 71),
    (83, 2, 161),
    (89, 2, 45),
    (91, 2, 55),
    (102, 1, 64),
    (103, 1, 65),
    (104, 1, 66),
    (105, 1, 67),
    (221, 8, 28),
    // Those of the second processor.
    (129, 3, 200),
    (252, 4, 203),
    (54, 1, 207),
];
const INTO: [(u8, u8, u8); 3] = [(33, 16, 101), (160, 9, 87), (169, 9, 140)];
const OUT: [(u8, u8, u8); 17] = [
    (22, 1, 13),
    (24, 1, 14),
    (25, 1, 15),
    (28, 1, 152),
    (29, 1, 153),
    (30, 1, 154),
    (66, 1, 130),
    (71, 2, 135),
    (127, 1, 137),
    (73, 6, 0),
    (79, 2, 163),
    (101, 1, 63),
    (110, 1, 68),
    (111, 5, 101),
    (93, 8, 240),
    (160, 6, 87),
    (166, 6, 140),
];

/// The sources of interrupts, and what the parts call them.
const SOURCES: [(u8, u8); 50] = [
    (0, source::AIR),
    (2, source::BEAT),
    (16, source::PINS),
    (17, source::PINS_URGENT),
    (21, source::BUS),
    (22, source::MORE_BUS),
    (27, source::UART),
    (28, source::UART + 1),
    (29, source::MORE_SERIAL),
    (31, source::BRIDGE),
    (32, source::MORE_BRIDGE),
    (35, source::LIGHT),
    (38, source::OTG),
    (39, source::POWER),
    (39, source::LOW_TIMER),
    (39, source::LOW_GUARD),
    (40, source::PULSES),
    (41, source::COUNTS),
    (42, source::WIRES),
    (43, source::MORE_WIRES),
    (50, source::TIMERS),
    (51, source::TIMERS + 1),
    (52, source::TIMERS + 2),
    (53, source::TIMERS + 3),
    (54, source::TIMERS + 4),
    (55, source::TIMERS + 5),
    (57, source::TICKS),
    (58, source::TICKS + 1),
    (59, source::TICKS + 2),
    (65, source::VOLTS),
    (66, source::CARRIER_INS[0]),
    (67, source::CARRIER_INS[1]),
    (68, source::CARRIER_INS[2]),
    (69, source::CARRIER_INS[3]),
    (70, source::CARRIER_INS[4]),
    (71, source::CARRIER_OUTS[0]),
    (72, source::CARRIER_OUTS[1]),
    (73, source::CARRIER_OUTS[2]),
    (74, source::CARRIER_OUTS[3]),
    (75, source::CARRIER_OUTS[4]),
    (76, source::LONG),
    (77, source::DIGEST),
    (78, source::CIPHER),
    (79, source::PROCESSOR),
    (80, source::PROCESSOR + 1),
    (81, source::PROCESSOR + 2),
    (82, source::PROCESSOR + 3),
    (96, source::USB),
    (97, source::USB),
    (98, source::USB),
];

const CONF: &[Bits] = &[
    (0, 6, 0),
    (6, 1, 21),
    (8, 9, 6),
    (17, 1, 22),
    (18, 1, 23),
    (19, 1, 15),
    (22, 1, 16),
    (26, 1, 18),
    (27, 1, 19),
];
const RINGS: &[Bits] = &[(0, 1, 0), (1, 1, 2), (2, 1, 1)];

fn serial_rows() -> Vec<Row> {
    let mut rows = Vec::new();
    for (at, to) in SERIAL.into_iter().zip([base::UART, base::UART + 0x1000, base::MORE_SERIAL]) {
        rows.extend([
            row(at + 0x20, to + 0x20, CONF),
            row(at + 0x24, to + 0x24, &[(0, 8, 0), (10, 8, 8)]),
            row(at + 0x24, to + 0x64, &[(21, 1, 1), (23, 1, 0)]),
            row(at + 0x60, to + 0x64, &[(17, 10, 2)]),
            row(at + 0x28, to + 0x7C, WHOLE),
            row(at + 0x2C, to + 0x80, WHOLE),
            row(at + 0x30, to + 0x84, WHOLE),
            row(at + 0x34, to + 0x3C, &[(0, 6, 17)]),
            row(at + 0x6C, to + 0x70, WHOLE),
            row(at + 0x70, to + 0x74, WHOLE),
            row(at + 0x74, to + 0x78, WHOLE),
        ]);
        rows.extend([0x3C, 0x40, 0x64, 0x68, 0x78, 0x7C, 0x80].map(|k| row(at + k, to + 0x8C, &[])));
    }
    rows
}

/// The converters. The row of what is measured stays as it was written.
fn volts_rows() -> Vec<Row> {
    let to = base::VOLTS;
    let mut rows = vec![
        row(VOLTS, to, &[(23, 1, 23)]),
        row(VOLTS + 0x3C, to + 0x28, &[(14, 4, 18), (19, 4, 22), (31, 1, 31)]),
        row(VOLTS + 0x40, to + 0x2C, WHOLE),
        row(VOLTS + 0x44, to + 0x34, WHOLE),
        row(VOLTS + 0x48, to + 0x38, WHOLE),
        row(VOLTS + 0x58, to + 0x3C, WHOLE),
        row(VOLTS + 0x6C, to + 0x50, WHOLE),
        row(VOLTS + 0x78, to + 0x30, WHOLE),
    ];
    rows.extend((0..4).map(|k| row(VOLTS + 0x5C + k * 4, to + 0x40 + k * 4, WHOLE)));
    let own = (0x18..0x3C).step_by(4).chain([0x70, 0x74]);
    rows.extend(own.map(|k| row(VOLTS + k, to + 0x300, &[])));
    rows
}

/// Each of its five ways has all its registers together, first those into memory and then those out of it.
fn carrier_rows() -> Vec<Row> {
    let mut rows = Vec::new();
    for way in 0..5 {
        let (at, to) = (CARRIER + way * 0xC0, base::CARRIER + way * 0xC0);
        let told = base::CARRIER + if way < 3 { way * 0x10 } else { 0x500 + (way - 3) * 0x10 };
        for (from, told, conf) in [(0x00, told, 0x70), (0x60, told + 0x30, 0xD0)] {
            let own = [
                (0x00, 0x00),
                (0x04, 0x04),
                (0x18, 0x08),
                (0x1C, 0x0C),
                (0x20, 0x10),
                (0x24, 0x14),
                (0x28, 0x18),
                (0x2C, 0x1C),
                (0x30, 0x20),
                (0x34, 0x24),
                (0x38, 0x28),
                (0x44, 0x2C),
                (0x48, 0x30),
            ];
            rows.extend(own.map(|(k, c)| row(at + from + k, to + conf + c, WHOLE)));
            let ints = [(0x08, 0x0), (0x0C, 0x4), (0x10, 0x8), (0x14, 0xC)];
            rows.extend(ints.map(|(k, i)| row(at + from + k, told + i, WHOLE)));
        }
    }
    rows
}

impl Front {
    pub fn s3() -> Front {
        let mut rows = c3::shared();
        rows.extend(serial_rows());
        rows.extend(carrier_rows());
        for (k, at) in TIMERS.into_iter().enumerate() {
            let to = base::TIMERS + k as u32 * 0x1000;
            rows.extend([0x70, 0x74, 0x78, 0x7C].map(|k| row(at + k, to + k, RINGS)));
        }
        rows.extend(volts_rows());
        // Where the flash tells that it is done.
        rows.extend((0..4).map(|k| row(SPI1 + 0xF0 + k * 4, base::FLASH + 0xC0 + k * 4, WHOLE)));
        let pieces = [&c3::PIECES[..], &MORE_PIECES].concat();
        let wiring = Wiring {
            fast: &[(9, 66), (10, 68), (11, 65), (12, 63), (13, 64), (14, 67)],
            fast_by: 4,
            held: &[0, 43, 44],
            serial: (43, 44),
            plain: 0x3F_FFFF | 0x7E << 32 | 3 << 45,
            count: 49,
        };
        let (into, out) = (signals(&[&BOTH[..], &INTO].concat()), signals(&[&BOTH[..], &OUT].concat()));
        Front::new(Model::S3, wiring, &pieces, rows, &into, &out)
    }
}

impl Parts {
    pub(super) fn read_s3(&mut self, at: u32, now: u64, space: &mut Space) -> Option<u32> {
        let k = at & 0xFFF;
        Some(match at & 0xFFFF_F000 {
            MATRIX => match k & 0x7FF {
                r @ 0x18C..=0x198 => self.s3_wants((r - 0x18C) as u8 * 8),
                _ => self.own(at),
            },
            CACHE => cache_done(k, self.own(at)),
            TABLE if k < 0x800 => {
                let row = space.table[(k / 4) as usize];
                let page = u32::from(row & !(VALID | BESIDE));
                page | u32::from(row & VALID == 0) << 14 | u32::from(row & BESIDE != 0) << 15
            }
            TABLE => self.own(at),
            LOW if k == 0x424 => (self.levels() as u32) << 10,
            SENS => match k {
                0x50 => self.own(at) & !0x1FF | 1 << 8 | self.warmth_number(),
                _ => self.own(at),
            },
            _ if at == 0x6003_4F6C || at == 0x6003_5110 => self.any_number(now),
            _ => return self.read_c3(at, now, space),
        })
    }

    /// The clocks of the parts that only this one has, as the ESP32-C6 chooses them.
    pub(super) fn s3_clocks(&self, bus: u32, is_fast: bool) -> Vec<(u32, u32)> {
        let own = |at: u32| self.own(at);
        let is_quartz = |has: bool| u32::from(!has && is_fast) << 20;
        let choice = |c: u32| if c == 1 { bus } else { c };
        let mut all = Vec::new();
        let conf = own(SERIAL[2] + 0x78);
        all.push((0x1F4, conf & 0xF_FFFF | choice(conf >> 20 & 3) << 20 | 1 << 22));
        let conf = own(0x6002_7054);
        let by = (conf & 0xFF) << 12 | conf >> 8 & 63 | (conf >> 14 & 63) << 6;
        all.push((0x1E4, by | (conf >> 20 & 1) << 20 | 1 << 22));
        all.push((0x218, is_quartz(own(0x6002_50E8) >> 2 & 1 == 0) | 1 << 22));
        let conf = own(0x6000_F034);
        all.push((0x210, (conf & 0xFF) << 12 | (conf >> 27 & 3) << 20 | 1 << 22));
        all.push((0x214, own(0x6000_F03C)));
        // What drives motors always has its 160 MHz.
        all.extend([(0xA0, 1 << 22), (0x208, 1 << 22)]);
        all
    }

    /// The sources that want something, as this chip counts them.
    fn s3_wants(&self, from: u8) -> u32 {
        let is_there = |s: &&(u8, u8)| (from..from + 32).contains(&s.0) && self.lines.wants(s.1);
        SOURCES.iter().filter(is_there).fold(0, |all, s| all | 1 << (s.0 - from))
    }

    /// Whether nothing else is to be done with what was written.
    pub(super) fn write_s3(&mut self, at: u32, value: u32, now: u64, space: &mut Space) -> bool {
        let k = at & 0xFFF;
        match at & 0xFFFF_F000 {
            MATRIX => {
                self.set_own(at, value);
                let of_source = |s: &&(u8, u8)| u32::from(s.0) == (k & 0x7FF) / 4;
                for (_, to) in SOURCES.iter().filter(of_source) {
                    let (source, line) = (usize::from(*to), value as u8 & 31);
                    if k < 0x800 {
                        self.lines.set_way(source, line);
                    } else {
                        self.lines.set_second_way(source, line);
                    }
                }
                self.is_urgent = true;
            }
            CACHE => self.set_own(at, value),
            TABLE if k < 0x800 => {
                let row = &mut space.table[(k / 4) as usize];
                let has = |bit: u32, mark: u16| if value >> bit & 1 != 0 { mark } else { 0 };
                let new = value as u16 & 0x3FFF | has(15, BESIDE) | (has(14, VALID) ^ VALID);
                space.other_table |= *row != new;
                *row = new;
                self.is_urgent |= space.other_table;
            }
            _ if at == SYSTEM_MORE => {
                let was_reset = self.own(at) & 4 != 0;
                self.set_own(at, value);
                self.see_second(was_reset && value & 4 == 0);
            }
            // The program holds or resets one of the two.
            _ if at == LOW || at == LOW + low(0xBC).unwrap_or(0) => {
                self.set_own(at, value & !(1 << 4));
                self.see_second(at == LOW && value >> 4 & 1 != 0);
                return at != LOW || self.write_c3(at, value & !(1 << 4), now, space);
            }
            SENS => self.write_s3_sens(at, k, value, now),
            LOW if (0x400..0x800).contains(&k) => {
                // Written as they are, or only the ones that stand in the value set or cleared.
                let (to, set) = match k - 0x400 {
                    0x04 => (at - 4, Some(true)),
                    0x10 => (at - 4, Some(true)),
                    0x08 | 0x14 => (at - 8, Some(false)),
                    _ => (at, None),
                };
                let old = self.own(to);
                self.set_own(to, match set {
                    Some(true) => old | value,
                    Some(false) => old & !value,
                    None => value,
                });
                self.see_pins(now);
            }
            _ => {
                let is_done = self.write_c3(at, value, now, space);
                if otg::is_chosen_by(at) {
                    self.see_otg(now);
                }
                return is_done;
            }
        }
        true
    }

    /// What the part that stays on does with one of its pins, if the program gave it to that: whether it drives it, the
    /// level, whether only a low one, and what pulls, as the usual register has it.
    pub(super) fn s3_low_pin(&self, k: u32) -> Option<(bool, bool, bool, u32)> {
        let pad = if k < LOW_COUNT { self.own(LOW_PADS + 0x84 + k * 4) } else { 0 };
        if pad >> 19 & 1 == 0 {
            return None;
        }
        let bit = |at: u32| self.own(LOW_PADS + at) >> (10 + k) & 1 != 0;
        let is_open = self.own(LOW_PADS + 0x28 + k * 4) >> 2 & 1 != 0;
        let pull = (pad >> 28 & 1) << 7 | (pad >> 27 & 1) << 8 | (pad >> 13 & 1) << 9;
        Some((bit(0x0C), bit(0), is_open, pull))
    }

    /// The pins that may wake it by their level: a single one, and any of some.
    pub(super) fn s3_pins_wake(&self) -> u32 {
        let (one, conf) = (self.own(LOW_PADS + 0xDC) >> 27, self.own(as_c3(0x6000_8064)));
        let is_one = one < LOW_COUNT && self.levels() >> one & 1 == u64::from(conf >> 30 & 1);
        u32::from(is_one) | u32::from(self.s3_chosen() != 0) << 1
    }

    /// Those of the chosen pins that are at the level that wakes it.
    fn s3_chosen(&self) -> u32 {
        let chosen = self.own(as_c3(0x6000_80E0)) & 0x3F_FFFF;
        let is_high = self.own(as_c3(0x6000_8064)) >> 31 != 0;
        let levels = self.levels() as u32;
        chosen & if is_high { levels } else { !levels }
    }

    pub(super) fn s3_woke(&mut self, is_by_pins: bool) {
        let found = if is_by_pins { self.s3_chosen() } else { 0 };
        self.set_own(as_c3(0x6000_80E4), found);
    }

    /// A single measurement: for each converter the channels as bits, and their ranges.
    fn write_s3_sens(&mut self, at: u32, k: u32, value: u32, now: u64) {
        let (is_second, ranges) = match k {
            0x0C => (false, 0x14),
            0x30 => (true, 0x38),
            _ => return self.set_own(at, value),
        };
        let was = self.own(at);
        let starts = value >> 17 & 1 != 0 && was >> 17 & 1 == 0;
        // What it found last stays there until the next one is done.
        let found = if starts { 0 } else { was & 0x1_FFFF };
        self.set_own(at, value & !0x1_FFFF | found);
        if starts {
            let channel = (value >> 19 & 0xFFF).trailing_zeros().min(9);
            let range = self.own(SENS + ranges) >> (channel * 2) & 3;
            self.volts.is_second = is_second;
            self.ask(channel as u8, range as u8, false);
            // About 20 microseconds, with its waking.
            self.set_due(due::VOLTS, now + super::HZ / 50_000);
        }
    }

    pub(super) fn s3_measured(&mut self, found: u32, is_second: bool) {
        let at = SENS + if is_second { 0x30 } else { 0x0C };
        self.set_own(at, self.own(at) & !0x1_FFFF | found | 1 << 16);
    }

    /// The next one of a row: its channel and its range. Each converter has a table, and if both work they take turns.
    pub(super) fn s3_next(&mut self) -> (u8, u8) {
        let conf = self.own(VOLTS);
        let step = self.volts.step;
        let both = conf >> 3 & 3 != 0;
        let (is_second, k) = if both { (step & 1 != 0, step / 2) } else { (conf >> 5 & 1 != 0, step) };
        let count = |second: bool| (conf >> if second { 19 } else { 15 } & 15) + 1;
        let k = k % count(is_second);
        self.volts.is_second = is_second;
        let whole = if both { 2 * count(false) * count(true) } else { count(is_second) };
        self.volts.step = (step + 1) % whole;
        let table = VOLTS + if is_second { 0x28 } else { 0x18 };
        if self.model() == Model::S2 {
            // Here each has two bits more, for how many it wants.
            let row = self.own(table + k / 4 * 4) >> (24 - k % 4 * 8) & 0xFF;
            return ((row >> 4) as u8, (row & 3) as u8);
        }
        let row = self.own(table + k / 4 * 4) >> (18 - k % 4 * 6) & 63;
        ((row >> 2 & 15) as u8, (row & 3) as u8)
    }

    fn see_second(&mut self, begins: bool) {
        /// This number holds one, in two parts.
        const HOLDS: u32 = 0x86;
        let control = self.own(SYSTEM_MORE);
        let (first, rest) = (self.own(LOW), self.own(LOW + low(0xBC).unwrap_or(0)));
        let is_held = |low: u32, high: u32| {
            (first >> low & 3) | (rest >> high & 0x3F) << 2 == HOLDS
        };
        let old = self.second;
        self.second = Second {
            is_on: control & 0b110 == 0b010,
            begins: old.begins || begins,
            held: [is_held(2, 26), is_held(0, 20) || control & 1 != 0],
        };
        self.is_urgent = true;
    }

    /// What is burnt in, besides its address: revision 0.2, and what the factory measured at a typical one.
    pub(super) fn burn_s3(&mut self) {
        self.set(base::FUSES + 0x48, 0x0242);
        self.set(base::FUSES + 0x50, 2 << 18);
        // Its two converters: the voltage of 850 mV in each range, each as the way from the next one.
        self.burn(128, 1);
        let marks = [(201, 80), (209, 94), (217, 110), (225, 180), (233, 40), (241, 10), (248, 20)];
        for (bit, value) in marks {
            self.burn(bit, value);
        }
        self.set(base::FUSES + 0x58, 15 << 26);
        for (bit, value) in [(149, 100), (157, 20), (163, 20), (169, 20), (175, 100), (183, 20), (189, 20), (195, 20)] {
            self.burn(bit, value);
        }
        for k in 0..4 {
            self.burn(k * 32, 0x5A17_0000 | k);
        }
    }
}

/// What the program asks of the cache is done at once: the bits that say so.
fn cache_done(k: u32, value: u32) -> u32 {
    match k {
        0x1C | 0x7C => value | 1 << 2,
        0x28 | 0x4C | 0xA0 => value | 1 << 3,
        0x34 | 0x40 | 0x88 | 0x94 => value | 1 << 1,
        0x130 => value | 1 << 12 | 1,
        0x150 | 0x154 => value & !4 | (value & 1) << 2,
        _ => value,
    }
}

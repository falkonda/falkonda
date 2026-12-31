//! The ESP32-C3: where its registers lead, and those that are its own. Its sleep, its clocks, its interrupts
//! and its cache are made another way than in the ESP32-C6.

use super::super::model::Model;
use super::super::space::{Space, VALID};
use super::front::{Bits, Front, OWN, Row, Wiring, row};
use super::{HZ, Parts, base, older, reset, s2, s3, source};

const SERIAL: [u32; 2] = [0x6000_0000, 0x6001_0000];
const PINS: u32 = 0x6000_4000;
const LOW: u32 = 0x6000_8000;
const ANALOG: u32 = 0x6000_E000;
const WIRES: u32 = 0x6001_3000;
const PULSES: u32 = 0x6001_6000;
const LIGHT: u32 = 0x6001_9000;
const TIMERS: [u32; 2] = [0x6001_F000, 0x6002_0000];
const BUS: u32 = 0x6002_4000;
const CHANCE: u32 = 0x6002_60B0;
const SOUND: u32 = 0x6002_D000;
const CARRIER: u32 = 0x6003_F000;
const BLUETOOTH: u32 = 0x6003_1000;
pub(super) const AIR: u32 = 0x6003_3000;
pub(super) const BEAT: u32 = 0x6003_5000;
const VOLTS: u32 = 0x6004_0000;
const SYSTEM: u32 = 0x600C_0000;
const MATRIX: u32 = 0x600C_2000;
const CACHE: u32 = 0x600C_4000;
const TABLE: u32 = 0x600C_5000;

/// Each place of 2 KB, and where the ESP32-C6 has the same.
pub(super) const PIECES: [(u32, u32); 48] = [
    (SERIAL[0], base::UART),
    (SERIAL[1], base::UART + 0x1000),
    (0x6000_2000, base::FLASH),
    (0x6000_3000, base::FLASH_TABLE),
    (PINS, base::PINS),
    (LOW + 0x800, base::FUSES),
    (0x6000_9000, base::MUX),
    (ANALOG, base::ANALOG),
    (WIRES, base::WIRES),
    (PULSES, base::PULSES),
    (LIGHT, base::LIGHT),
    (TIMERS[0], base::TIMERS),
    (TIMERS[1], base::TIMERS + 0x1000),
    (0x6002_3000, base::TICKS),
    (BUS, base::BUS),
    (0x6002_B000, 0x6000_B000),
    (SOUND, base::SOUND),
    (0x6003_A000, base::CIPHER),
    (0x6003_A800, base::CIPHER + 0x800),
    (0x6003_B000, base::DIGEST),
    (0x6003_B800, base::DIGEST + 0x800),
    (0x6003_C000, base::LONG),
    (0x6003_C800, base::LONG + 0x800),
    (0x6003_D000, 0x6008_C000),
    (0x6003_D800, 0x6008_C800),
    (0x6003_E000, 0x6008_D000),
    (0x6003_E800, 0x6008_D800),
    (CARRIER, base::CARRIER),
    (VOLTS, base::VOLTS),
    (0x6004_3000, base::USB),
    // The rest of those that are longer.
    (0x6000_2800, base::FLASH + 0x800),
    (0x6000_3800, base::FLASH_TABLE + 0x800),
    (PINS + 0x800, base::PINS + 0x800),
    (0x6000_9800, base::MUX + 0x800),
    (WIRES + 0x800, base::WIRES + 0x800),
    (PULSES + 0x800, base::PULSES + 0x800),
    (LIGHT + 0x800, base::LIGHT + 0x800),
    (TIMERS[0] + 0x800, base::TIMERS + 0x800),
    (TIMERS[1] + 0x800, base::TIMERS + 0x1800),
    (0x6002_3800, base::TICKS + 0x800),
    (BUS + 0x800, base::BUS + 0x800),
    (0x6002_B800, 0x6000_B800),
    (SOUND + 0x800, base::SOUND + 0x800),
    (CARRIER + 0x800, base::CARRIER + 0x800),
    (VOLTS + 0x800, base::VOLTS + 0x800),
    (0x6004_3800, base::USB + 0x800),
    (SERIAL[0] + 0x800, base::UART + 0x800),
    (SERIAL[1] + 0x800, base::UART + 0x1800),
];

/// Signals of the pins that have another number, and that one.
const SIGNALS: [(u8, u8); 32] = [
    (0, 121),
    (1, 122),
    (2, 123),
    (3, 124),
    (4, 114),
    (5, 115),
    (45, 0),
    (46, 1),
    (47, 2),
    (48, 3),
    (49, 4),
    (50, 5),
    (51, 71),
    (52, 72),
    (53, 45),
    (54, 46),
    (55, 83),
    (56, 84),
    (57, 85),
    (58, 86),
    (59, 18),
    (69, 101),
    (70, 102),
    (71, 103),
    (72, 104),
    (73, 105),
    (74, 73),
    (75, 74),
    (76, 75),
    (123, 125),
    (124, 126),
    (125, 127),
];

/// A source of interrupts, and what the ESP32-C6 has for it. Some of those are one here.
const SOURCES: [(u8, u8); 36] = [
    (0, source::AIR),
    (2, source::BEAT),
    (16, source::PINS),
    (17, source::PINS_URGENT),
    (19, source::BUS),
    (20, 41),
    (21, source::UART),
    (22, source::UART + 1),
    (23, source::LIGHT),
    (26, source::USB),
    (27, source::POWER),
    (27, source::LOW_TIMER),
    (27, source::LOW_GUARD),
    (28, source::PULSES),
    (29, source::WIRES),
    (32, source::TIMERS),
    (33, source::TIMERS + 2),
    (34, source::TIMERS + 3),
    (35, source::TIMERS + 5),
    (37, source::TICKS),
    (38, source::TICKS + 1),
    (39, source::TICKS + 2),
    (43, source::VOLTS),
    (44, source::CARRIER_IN),
    (44, source::CARRIER_OUT),
    (45, source::CARRIER_IN + 1),
    (45, source::CARRIER_OUT + 1),
    (46, source::CARRIER_IN + 2),
    (46, source::CARRIER_OUT + 2),
    (47, source::LONG),
    (48, source::CIPHER),
    (49, source::DIGEST),
    (50, source::PROCESSOR),
    (51, source::PROCESSOR + 1),
    (52, source::PROCESSOR + 2),
    (53, source::PROCESSOR + 3),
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
pub(super) const IN_INTS: &[Bits] = &[(0, 3, 0), (5, 1, 3), (7, 1, 4), (9, 2, 5)];
pub(super) const OUT_INTS: &[Bits] = &[(3, 2, 0), (6, 1, 2), (8, 1, 3), (11, 2, 4)];
const LIGHT_INTS: &[Bits] = &[(0, 10, 0), (10, 6, 12)];
pub(super) const WHOLE: &[Bits] = &[(0, 32, 0)];

/// What can wake it, and the same in the ESP32-C6.
const WAKERS: &[(u32, u32)] =
    &[(2, 0b110), (3, 1 << 4), (5, 1 << 3 | 1 << 5), (6, 1 << 6), (7, 1 << 7), (10, 1 << 10)];

/// Places that the parts of the program for the radio ask again and again.
fn is_radio(at: u32) -> bool {
    matches!(at >> 12, 0x60005..=0x60007 | 0x6001C..=0x6001E)
}

/// Whether a register keeps its value in deep sleep.
pub(super) fn stays(at: u32) -> bool {
    let own = at.wrapping_sub(OWN);
    (LOW..LOW + 0x1000).contains(&own) && !(LOW + 0x90..LOW + 0xB8).contains(&own)
}

/// The part for Wi-Fi is the same in a smaller form, and its registers stand closer together.
fn air() -> Vec<Row> {
    const LOW: &[Bits] = &[(0, 16, 0)];
    let (from, to) = (AIR, 0x600A_4000);
    let mut rows = vec![
        row(from + 0x84, to + 0x80, WHOLE),
        row(from + 0x88, to + 0x84, WHOLE),
        row(from + 0x8C, to + 0x88, WHOLE),
        row(from + 0x90, to + 0x8C, WHOLE),
        row(from + 0xC34, to + 0xC40, WHOLE),
        row(from + 0xC3C, to + 0xC48, WHOLE),
        row(from + 0xC40, to + 0xC4C, WHOLE),
        row(from + 0xC64, to + 0xC70, WHOLE),
        row(from + 0xCAC, to + 0xCB4, WHOLE),
        row(from + 0xCB0, to + 0xCB8, WHOLE),
        row(from + 0xD14, to + 0xDDC, WHOLE),
        row(from + 0x814, to + 0x814, WHOLE),
        row(from + 0x400, to + 0x400, WHOLE),
    ];
    // Whom it listens to, and who it is, both twice.
    for k in [0, 8] {
        rows.extend([
            row(from + k, to + k, WHOLE),
            row(from + 0x04 + k, to + 0x04 + k, LOW),
            row(from + 0x24 + k, to + 0x04 + k, &[(16, 1, 31)]),
            row(from + 0x40 + k, to + 0x5C + k, WHOLE),
            row(from + 0x44 + k, to + 0x60 + k, LOW),
            row(from + 0x64 + k, to + 0x60 + k, &[(16, 1, 16)]),
        ]);
    }
    // The queues, and what became of a frame.
    for q in 0..5 {
        let (short, long) = (q * 76, q * 116);
        rows.extend([
            row(from + 0xD08 - q * 8, to + 0xD6C - q * 16, WHOLE),
            row(from + 0x12F8 - short, to + 0x1488 - long, WHOLE),
            row(from + 0x1320 - short, to + 0x14EC - long, &[(12, 4, 12), (16, 8, 24)]),
        ]);
    }
    rows.extend((0..25 * 10).map(|k| row(from + 0x1400 + k * 4, to + 0x1800 + k * 4, WHOLE)));
    // Its clocks. What they tell stands one bit higher.
    let (from, to) = (BEAT, 0x600A_D000);
    let every = [(0x0C, 0x14), (0x10, 0x18), (0x14, 0x1C), (0x18, 0x20), (0x1C, 0x24), (0x20, 0x2C)];
    rows.extend(every.map(|(a, b)| row(from + a, to + b, WHOLE)));
    for k in 0..4 {
        rows.push(row(from + 0x28 + k * 12, to + 0x50 + k * 8, &[(26, 1, 26), (28, 1, 19)]));
        rows.push(row(from + 0x30 + k * 12, to + 0x54 + k * 8, WHOLE));
    }
    rows.extend((0..4).map(|k| row(from + 0x110 + k * 4, to + 0xA8 + k * 4, &[(1, 8, 0)])));
    rows
}

/// The rows that the ESP32-S3 has too.
pub(super) fn shared() -> Vec<Row> {
    shared_but(air())
}

/// The same with another part for Wi-Fi.
pub(super) fn shared_but(mut rows: Vec<Row>) -> Vec<Row> {
    for t in 0..4 {
        let bits = &[(0, 4, 0), (4, 18, 5), (22, 4, 23)];
        rows.push(row(LIGHT + 0xA0 + t * 8, base::LIGHT + 0xA0 + t * 8, bits));
    }
    rows.push(row(LIGHT + 0xD0, base::LIGHT + 0xD0, &[]));
    rows.push(row(BUS + 0x08, base::BUS + 0x08, &[(0, 23, 0), (25, 1, 23), (26, 1, 25)]));
    for k in 0..4 {
        rows.push(row(SYSTEM + 0x28 + k * 4, base::PRIORITY + 0x90 + k * 4, &[(0, 1, 0)]));
    }
    // What stays on. Its sleep, its clock and its watchdog tell with one interrupt.
    for (at, sleep, guard, clock) in
        [(0x40, 0x164, 0x2C, 0x30), (0x44, 0x15C, 0x24, 0x28), (0x48, 0x160, 0x28, 0x2C), (0x4C, 0x168, 0x30, 0x34)]
    {
        rows.push(row(LOW + at, base::POWER + sleep, &[(0, 1, 31), (1, 1, 30)]));
        rows.push(row(LOW + at, base::LOW_GUARD + guard, &[(3, 1, 31)]));
        rows.push(row(LOW + at, base::LOW_TIMER + clock, &[(10, 1, 31)]));
    }
    rows.extend([
        row(LOW + 0x04, base::LOW_TIMER, WHOLE),
        row(LOW + 0x08, base::LOW_TIMER + 0x04, &[(0, 16, 0), (16, 1, 31)]),
        row(LOW + 0x10, base::LOW_TIMER + 0x14, WHOLE),
        row(LOW + 0x14, base::LOW_TIMER + 0x18, WHOLE),
        row(LOW + 0xDC, base::LOW_TIMER + 0x1C, WHOLE),
        row(LOW + 0xE0, base::LOW_TIMER + 0x20, WHOLE),
        row(LOW + 0x88, base::ALWAYS + 0x24, &[(31, 1, 0)]),
        row(LOW + 0x70, base::LOW_CLOCKS, &[(30, 2, 0)]),
    ]);
    for k in 0..7 {
        rows.push(row(LOW + 0x90 + k * 4, base::LOW_GUARD + k * 4, WHOLE));
    }
    rows
}

impl Front {
    pub fn c3() -> Front {
        let mut rows = shared();
        for (k, at) in SERIAL.into_iter().enumerate() {
            let to = base::UART + k as u32 * 0x1000;
            rows.extend([
                row(at + 0x20, to + 0x20, CONF),
                row(at + 0x24, to + 0x24, &[(0, 8, 0), (9, 8, 8)]),
                row(at + 0x24, to + 0x64, &[(19, 1, 1), (21, 1, 0)]),
                row(at + 0x60, to + 0x64, &[(16, 10, 2)]),
                row(at + 0x28, to + 0x7C, WHOLE),
                row(at + 0x2C, to + 0x80, WHOLE),
                row(at + 0x30, to + 0x84, WHOLE),
                row(at + 0x34, to + 0x3C, &[(0, 6, 17)]),
                row(at + 0x6C, to + 0x70, WHOLE),
                row(at + 0x70, to + 0x74, WHOLE),
                row(at + 0x74, to + 0x78, WHOLE),
            ]);
            // These have nothing to say for the parts.
            for k in [0x3C, 0x40, 0x64, 0x68, 0x78, 0x7C, 0x80] {
                rows.push(row(at + k, to + 0x8C, &[]));
            }
        }
        for k in (0xC0..0xD0).step_by(4) {
            rows.push(row(LIGHT + k, base::LIGHT + k, LIGHT_INTS));
        }
        for way in 0..3 {
            for k in (0..0x10).step_by(4) {
                let at = CARRIER + way * 0x10 + k;
                rows.push(row(at, base::CARRIER + way * 0x10 + k, IN_INTS));
                rows.push(row(at, base::CARRIER + 0x30 + way * 0x10 + k, OUT_INTS));
            }
        }
        for k in [0x40, 0x44, 0x48] {
            rows.push(row(CARRIER + k, base::CARRIER + 0x64, &[]));
        }
        let wiring = Wiring {
            fast: &[(2, 64), (4, 66), (5, 67), (6, 63), (7, 65), (10, 68)],
            fast_by: 2,
            held: &[9, 20, 21],
            serial: (21, 20),
            plain: 0xF_FF0F,
            count: 31,
        };
        Front::new(Model::C3, wiring, &PIECES, rows, &SIGNALS, &SIGNALS)
    }
}

impl Parts {
    /// Ticks of a cycle of its processor.
    pub(super) fn c3_step(&self) -> u32 {
        let conf = self.own(SYSTEM + 0x58);
        let by = (conf & 0x3FF) + 1;
        match conf >> 10 & 3 {
            1 if self.own(SYSTEM + 0x08) & 3 == 2 => (HZ / 240_000_000) as u32,
            1 if self.own(SYSTEM + 0x08) & 3 == 1 => (HZ / 160_000_000) as u32,
            1 => (HZ / 80_000_000) as u32,
            2 => (HZ as f64 / super::FAST) as u32 * by,
            _ => self.quartz() as u32 * by,
        }
    }

    /// Where the pulses choose their clock.
    fn c3_pulses_clock(&self) -> u32 {
        if self.model() == Model::S3 { 0xC0 } else { 0x68 }
    }

    fn c3_volts_clock(&self) -> u32 {
        match self.model() {
            Model::S3 => 0x70,
            Model::S2 => 0x5C,
            _ => 0x54,
        }
    }

    /// Each part chooses its clock with a register of its own. The ESP32-C6 has them all in one place.
    pub(super) fn c3_clocks(&mut self, now: u64) {
        let is_fast = self.own(SYSTEM + 0x58) >> 10 & 3 == 1;
        // The bus of the parts has 80 MHz, and only the quartz until the fast clock is chosen.
        let bus = if is_fast { 1 } else { 3 };
        let choice = |c: u32| if c == 1 { bus } else { c };
        if self.model() == Model::S2 {
            return self.take_clocks(self.s2_clocks(bus, is_fast), now);
        }
        let is_quartz = |has: bool| u32::from(!has && is_fast) << 20;
        let own = |at: u32| self.own(at);
        let pulses = self.c3_pulses_clock();
        let mut all = Vec::with_capacity(16);
        for (k, at) in SERIAL.into_iter().enumerate() {
            let conf = own(at + 0x78);
            all.push((4 + k as u32 * 0x0C, conf & 0xF_FFFF | choice(conf >> 20 & 3) << 20 | 1 << 22));
        }
        let conf = own(WIRES + 0x54);
        let by = (conf & 0xFF) << 12 | conf >> 8 & 63 | (conf >> 14 & 63) << 6;
        all.push((0x24, by | (conf >> 20 & 1) << 20 | 1 << 22));
        let conf = own(PULSES + pulses);
        let by = (conf >> 4 & 0xFF) << 12 | conf >> 12 & 63 | (conf >> 18 & 63) << 6;
        all.push((0x30, by | choice(conf >> 24 & 3) << 20 | 1 << 22));
        all.push((0x38, choice(own(LIGHT + 0xD0) & 3) << 20 | 1 << 22));
        for (k, at) in TIMERS.into_iter().enumerate() {
            let k = k as u32 * 0x0C;
            all.push((0x40 + k, is_quartz(own(at) >> 9 & 1 != 0) | 1 << 22));
            all.push((0x44 + k, is_quartz(own(at + 0x48) >> 21 & 1 != 0) | 1 << 22));
        }
        let conf = own(SOUND + 0x34);
        all.push((0x70, (conf & 0xFF) << 12 | (conf >> 27 & 3) << 20 | 1 << 22));
        all.push((0x74, own(SOUND + 0x3C)));
        let conf = own(VOLTS + self.c3_volts_clock());
        let by = (conf & 0xFF) << 12 | conf >> 8 & 63 | (conf >> 14 & 63) << 6;
        all.push((0x84, by | is_quartz(conf >> 21 & 3 != 2) | 1 << 22));
        all.push((0xC4, is_quartz(own(BUS + 0xE8) >> 2 & 1 == 0) | 1 << 22));
        if self.model() == Model::S3 {
            all.extend(self.s3_clocks(bus, is_fast));
        }
        self.take_clocks(all, now);
    }

    fn take_clocks(&mut self, all: Vec<(u32, u32)>, now: u64) {
        for (k, value) in all {
            if self.get(base::CLOCKS + k) != value {
                self.write_clocks(k, value, now);
            }
        }
        self.see_step();
    }

    pub(super) fn read_c3(&mut self, at: u32, now: u64, space: &mut Space) -> Option<u32> {
        let k = at & 0xFFF;
        Some(match at & 0xFFFF_F000 {
            PINS if (0x154..0x618).contains(&k) => self.own(at),
            LOW if k < 0x800 => match k {
                // Both processors of the older chips have a place here.
                0x38 => self.why | self.why << 6 | 3 << 12,
                0xF8 => self.woke(base::POWER + 0x140),
                0xF0 => self.woke(base::POWER + 0x144),
                0x110 => self.own(at) & !0x3F | self.get(base::ALWAYS + 0x40) & 0x3F,
                _ => return None,
            },
            // The clock of 480 MHz is always tuned already.
            ANALOG if k == 0x40 => self.own(at) | 1 << 24,
            // The converter of the radio is always done, and the rest after it was asked for a while.
            ANALOG if k == 0x50 => self.own(at) | 7 << 24,
            ANALOG if k > 0x40 => {
                let value = self.own(at);
                self.asked.answer(at, value)
            }
            MATRIX => match k {
                0xF8 => self.c3_wants(0),
                0xFC => self.c3_wants(32),
                0x104 => self.lines.read(0x2000_1000),
                0x108 => self.lines.read(0x2000_1004),
                0x10C => 0,
                0x110 => self.lines.read(0x2000_100C),
                0x114..=0x190 => self.lines.read(0x2000_1010 + k - 0x114),
                0x194 => self.lines.read(0x2000_1090),
                _ => self.own(at),
            },
            // What the program asks of the cache is done at once.
            CACHE => {
                let value = self.own(at);
                match k {
                    0x1C => value | 1 << 2,
                    0x28 | 0x34 => value | 1 << 1,
                    0x40 => value | 1 << 3,
                    0xB0 => 1,
                    0xCC => value & !4 | (value & 1) << 2,
                    _ => value,
                }
            }
            TABLE if k < 0x200 => {
                let row = space.table[(k / 4) as usize];
                u32::from(row & 0xFF) | u32::from(row & VALID == 0) << 8
            }
            _ if at == CHANCE => self.any_number(now),
            BEAT if k == 0 => (now / (HZ / 1_000_000)) as u32,
            BEAT if k == 0x7C => self.any_number(now),
            // A measurement is done at once.
            0x6000_6000 if k == 0x174 => self.own(at) | 1 << 16,
            _ if is_radio(at) => {
                let value = self.own(at);
                self.asked.answer(at, value)
            }
            _ => return None,
        })
    }

    /// The sources that want something, as this chip counts them.
    fn c3_wants(&self, from: u8) -> u32 {
        let is_there = |s: &&(u8, u8)| (from..from + 32).contains(&s.0) && self.lines.wants(s.1);
        SOURCES.iter().filter(is_there).fold(0, |all, s| all | 1 << (s.0 - from))
    }

    /// Why it woke, or why it didn't sleep.
    pub(super) fn woke(&self, at: u32) -> u32 {
        let why = self.get(at);
        let wakers = if self.model().is_like_s3() || self.model() == Model::First { s3::WAKERS } else { WAKERS };
        wakers.iter().filter(|w| w.1 & why != 0).fold(0, |all, w| all | 1 << w.0)
    }

    /// Whether nothing else is to be done with what was written.
    pub(super) fn write_c3(&mut self, at: u32, value: u32, now: u64, space: &mut Space) -> bool {
        let k = at & 0xFFF;
        match at & 0xFFFF_F000 {
            PINS => return self.write_c3_pins(at, k, value, now),
            LOW if k < 0x800 => return self.write_c3_low(at, k, value, now),
            SYSTEM => return self.write_c3_system(at, k, value, now, space),
            MATRIX => {
                self.set_own(at, value);
                match k {
                    0x00..=0xF4 => {
                        for (_, to) in SOURCES.iter().filter(|s| u32::from(s.0) == k / 4) {
                            self.lines.set_way(usize::from(*to), value as u8 & 31);
                        }
                    }
                    0x104..=0x10C => self.lines.write(0x2000_1000 + k - 0x104, value),
                    0x114..=0x190 => self.lines.write(0x2000_1010 + k - 0x114, value),
                    0x194 => self.lines.write(0x2000_1090, value),
                    _ => {}
                }
                self.is_urgent = true;
                return true;
            }
            TABLE if k < 0x200 => {
                let row = &mut space.table[(k / 4) as usize];
                let new = value as u16 & 0xFF | if value >> 8 & 1 == 0 { VALID } else { 0 };
                space.other_table |= *row != new;
                *row = new;
                self.is_urgent |= space.other_table;
                return true;
            }
            BLUETOOTH => {
                self.see_bluetooth();
                // A start from anew is over at once.
                self.set_own(at, if k == 0 { value & !(0xF << 28) } else { value });
                return true;
            }
            LIGHT if k < 0xA0 && k % 0x14 == 0x0C => {
                // One step of a change, which stands in the register itself.
                self.set_own(at, value);
                let o = k / 0x14;
                let has = |bit: u32| value >> bit & 1;
                let ramp = has(30) | (value >> 10 & 0x3FF) << 1 | (value & 0x3FF) << 11 | (value >> 20 & 0x3FF) << 21;
                self.write_light(0x104 + o * 0x10, 0, now);
                self.write_light(0x100 + o * 0x10, ramp, now);
                self.write_light(0x180 + o * 4, 1, now);
                self.write_light(k, value & 1 << 31, now);
                return true;
            }
            _ => {}
        }
        self.hunger.is_new |= Parts::feeds(at);
        if at & !0xFFF == ANALOG {
            self.asked.forget();
        }
        if is_radio(at) {
            self.asked.forget();
            self.set_own(at, value);
            return true;
        }
        let chooses_clock = SERIAL.contains(&at.wrapping_sub(0x78))
            || at == WIRES + 0x54
            || at == PULSES + self.c3_pulses_clock()
            || at == LIGHT + 0xD0
            || TIMERS.contains(&at)
            || TIMERS.contains(&at.wrapping_sub(0x48))
            || (SOUND + 0x30..=SOUND + 0x3C).contains(&at)
            || at == BUS + 0xE8
            || at == VOLTS + self.c3_volts_clock()
            || self.model() == Model::S3 && s3::chooses_clock(at);
        if chooses_clock {
            self.set_own(at, value);
            self.c3_clocks(now);
        }
        if SERIAL.contains(&at.wrapping_sub(0x80)) {
            // New values are taken at once.
            self.set_own(at, value & !(1 << 31));
            return true;
        }
        false
    }

    fn write_c3_pins(&mut self, at: u32, k: u32, value: u32, now: u64) -> bool {
        let Some(front) = self.front else { return false };
        match k {
            0x154..=0x550 => {
                self.set_own(at, value);
                let signal = u32::from(front.signals[((k - 0x154) / 4) as usize]);
                // The ESP32-S3 has a bit more for the number of the pin.
                let bits = if front.model.is_like_s3() { 6 } else { 5 };
                let from = match value & ((1 << bits) - 1) {
                    0x1E if bits == 5 => 0x38,
                    0x1F if bits == 5 => 0x3C,
                    p => p,
                };
                self.write_pins(0x154 + signal * 4, from | (value >> bits & 3) << 6, now);
            }
            0x554..=0x614 => {
                self.set_own(at, value);
                // With one bit more its number for the program itself is 256.
                let (value, signal) = if front.model.is_like_s3() {
                    (value >> 1, value & 0x1FF)
                } else {
                    (value, value & 0xFF)
                };
                let signal = front.outs.get(signal as usize).map_or(128, |s| u32::from(*s));
                self.write_pins(k, value & !0xFF | signal, now);
            }
            _ => return false,
        }
        true
    }

    fn write_c3_system(
        &mut self,
        at: u32,
        k: u32,
        value: u32,
        now: u64,
        space: &mut Space,
    ) -> bool {
        let old = self.own(at);
        self.set_own(at, value);
        match k {
            0x08 | 0x58 => self.c3_clocks(now),
            0x10 | 0x14 => (self.hunger.is_new, self.is_urgent) = (true, true),
            0x18 => {
                let all = [
                    (6, 0xC0, if self.model() == Model::S2 { older::BUSES[0] } else { BUS }),
                    (7, 0x20, WIRES),
                    (9, 0x2C, PULSES),
                    (11, 0x34, LIGHT),
                    (28, 0x80, VOLTS),
                ];
                let more = match self.model() {
                    Model::S3 => &s3::RENEWS[..],
                    Model::S2 => &s2::RENEWS[..],
                    _ => &[],
                };
                for (bit, part, from) in all.into_iter().chain(more.iter().copied()) {
                    if value & !old & 1 << bit != 0 {
                        self.forget_own(from, 0x400);
                        self.renew(part, now);
                        self.c3_clocks(now);
                    }
                }
            }
            0x48 if value >> 8 & 1 != 0 => {
                // A sum over the memory that stays on, by which what is burnt in knows if it is whole.
                let from = space.map.low.0 + (value >> 9 & 0x7FF) * 4;
                let count = (value >> 20 & 0x7FF) + 1;
                let sum = space.read(from, count as usize * 4).iter().fold(!0u32, |sum, b| {
                    (0..8).fold(sum ^ u32::from(*b), |s, _| s >> 1 ^ (s & 1) * 0xEDB8_8320)
                });
                self.set_own(at + 4, !sum);
                self.set_own(at, value | 1 << 31);
            }
            0x28..=0x34 => return false,
            _ => {}
        }
        true
    }

    /// What is burnt in, besides its address: revision 0.4, and what the factory measured at a typical one.
    pub(super) fn burn_c3(&mut self) {
        self.set(base::FUSES + 0x48, 0x0242);
        self.set(base::FUSES + 0x50, 4 << 18);
        self.burn(128, 1);
        self.burn(140, 0x50);
        for k in 0..4 {
            self.burn(148 + k * 10, 600);
        }
        for k in 0..4 {
            self.burn(k * 32, 0x5A17_0000 | k);
        }
    }

    /// The registers of a part as they are after a reset.
    fn forget_own(&mut self, from: u32, size: u32) {
        for at in (from..from + size).step_by(4) {
            self.set_own(at, 0);
        }
        let resets = self.resets.clone();
        for (at, value) in resets.iter().filter(|r| (from + OWN..from + OWN + size).contains(&r.0)) {
            self.set(*at, *value);
        }
    }

    fn write_c3_low(&mut self, at: u32, k: u32, value: u32, now: u64) -> bool {
        match k {
            0x00 => {
                self.set_own(at, value & !(1 << 31 | 1 << 5));
                if value >> 31 != 0 {
                    self.wants_reset = Some(reset::PROGRAM);
                } else if value >> 5 & 1 != 0 {
                    self.wants_reset = Some(reset::PROCESSOR);
                }
                self.is_urgent |= self.wants_reset.is_some();
            }
            0x0C => {
                self.set_own(at, value & !(1 << 31));
                if value >> 31 != 0 {
                    self.write_low(base::LOW_TIMER + 0x10, 1 << 28, now);
                }
            }
            0x18 => {
                self.set_own(at, value & !(1 << 31 | 1 << 1));
                if value >> 1 & 1 != 0 {
                    self.write_power(0x130, 1 << 31);
                }
                if value >> 31 != 0 {
                    self.c3_sleeps();
                }
            }
            0x100 => return self.write_c3_ints(self.own(LOW + 0x40) | value, now),
            0x104 => return self.write_c3_ints(self.own(LOW + 0x40) & !value, now),
            0xD0 | 0xD4 if self.model().is_like_s3() => {
                self.set_own(at, value);
                // The first 22 have a register of their own, and the others stand in the second one from bit 1 on.
                let held = u64::from(self.own(LOW + 0xD0) & 0x3F_FFFF) | u64::from(self.own(LOW + 0xD4) >> 1) << 22;
                self.set(base::ALWAYS + 0x2C, held as u32);
                self.set(base::ALWAYS + 0x30, (held >> 32) as u32);
                self.see_pins(now);
            }
            0xD0 | 0xD4 => {
                self.set_own(at, value);
                let held = self.own(LOW + 0xD0) & 0x3F | self.own(LOW + 0xD4);
                self.set(base::ALWAYS + 0x2C, held);
                self.see_pins(now);
            }
            0x110 => {
                self.set_own(at, value & !(1 << 6));
                // For each pin whether it may wake it, and whether by a high level.
                let (mut chosen, mut high) = (0, 0);
                for p in 0..6 {
                    chosen |= (value >> (31 - p) & 1) << p;
                    high |= u32::from(value >> (23 - p * 3) & 7 == 5) << p;
                }
                let to = base::ALWAYS + 0x40;
                self.write_low(to, (value >> 6 & 1) << 14 | chosen << 15 | high << 23, now);
            }
            _ => return false,
        }
        true
    }

    fn write_c3_ints(&mut self, value: u32, now: u64) -> bool {
        self.set_own(LOW + 0x40, value);
        self.write_power(0x164, (value & 1) << 31 | (value >> 1 & 1) << 30);
        self.write_low(base::LOW_GUARD + 0x2C, (value >> 3 & 1) << 31, now);
        self.write_low(base::LOW_TIMER + 0x30, (value >> 10 & 1) << 31, now);
        true
    }

    /// The program lets it sleep: says what may wake it, and what speaks against it.
    fn c3_sleeps(&mut self) {
        let is_deep = self.own(LOW + 0x88) >> 31 != 0;
        let conf = self.own(LOW + 0x68);
        let may_refuse = conf >> if is_deep { 31 } else { 30 } & 1 != 0;
        self.lies_down(is_deep, self.own(LOW + 0x3C) >> 15, conf >> 12 & 0x3_FFFF, may_refuse);
    }

    /// Goes to sleep with what may wake it and what speaks against it, as the older chips count that.
    pub(super) fn lies_down(&mut self, is_deep: bool, wakes: u32, refuses: u32, may_refuse: bool) {
        let wakers = if self.model().is_like_s3() || self.model() == Model::First { s3::WAKERS } else { WAKERS };
        let all = |chosen: u32| {
            wakers.iter().filter(|w| chosen >> w.0 & 1 != 0).fold(0, |all, w| all | w.1)
        };
        // Of the pins only the first ones have a say while the rest is off.
        let off = if is_deep { 0b100 } else { 0 };
        self.set(base::POWER + 0x128, all(wakes) & !off);
        self.set(base::POWER + 0x124, all(refuses) & !off | u32::from(may_refuse) << 31);
        self.write_power(0x120, 1 << 31);
    }
}

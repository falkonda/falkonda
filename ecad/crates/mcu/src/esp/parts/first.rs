//! The first ESP32, which has no letter behind its name. Its parts are older than those of all others: the registers
//! lie elsewhere, the bits in them too, and each part that moves bytes by itself does that with registers of its own.
//! What does the same goes to the registers that the ESP32-C6 has for it.

use super::super::model::Model;
use super::super::space::{BESIDE, Space, VALID};
use super::c3::WHOLE;
use super::first_ciphers::{CIPHER, DIGEST, LONG};
use super::front::{Bits, Front, Row, Wiring, row};
use super::s3::{Second, signals};
use super::{HZ, Parts, base, older, reset, source};

/// What is at 0x3FF0_0000 stands from here on.
pub(super) const START: u32 = 0x6000_0000;
const SYSTEM: u32 = START;
const TABLE: u32 = START + 0x1_0000;
const SERIAL: [u32; 3] = [START + 0x4_0000, START + 0x5_0000, START + 0x6_E000];
const FLASH: u32 = START + 0x4_2000;
pub(super) const PINS: u32 = START + 0x4_4000;
pub(super) const LOW: u32 = START + 0x4_8000;
const MUX: u32 = START + 0x4_9000;
/// The memory that stays on in sleep, as the processor sees it.
const QUICK_MEMORY: u32 = START + 0x8_0000;
const FUSES: u32 = START + 0x5_A000;
const TIMERS: [u32; 2] = [START + 0x5_F000, START + 0x6_0000];
pub(super) const BUS_CLOCK: u32 = START + 0x6_6000;
const CHANCE: u32 = START + 0x7_5144;

/// The part for Wi-Fi, and its clocks.
const AIR: u32 = START + 0x7_3000;
const BEAT: u32 = START + 0x7_5000;

/// Parts of the chip are seen at two places.
pub fn as_own(at: u32) -> u32 {
    match at {
        0x3FF0_0000..0x3FF8_0000 => at - 0x3FF0_0000 + START,
        0x6000_0000..0x6004_0000 => at + 0x4_0000,
        _ => 0,
    }
}

const PIECES: [(u32, u32); 8] = [
    (SERIAL[0], base::UART),
    (SERIAL[1], base::UART + 0x1000),
    (SERIAL[2], base::MORE_SERIAL),
    (PINS, base::PINS),
    (TIMERS[0], base::TIMERS),
    (TIMERS[1], base::TIMERS + 0x1000),
    (SERIAL[0] + 0x800, base::UART + 0x800),
    (SERIAL[1] + 0x800, base::UART + 0x1800),
];

/// The pins in the order in which their registers stand.
const ORDER: [u32; 36] = [
    36, 37, 38, 39, 34, 35, 32, 33, 25, 26, 27, 14, 12, 13, 15, 2, 0, 4, 16, 17, 9, 10, 11, 6, 7, 8, 5, 18, 19, 20,
    21, 22, 3, 1, 23, 24,
];

/// The sources of interrupts, and what the parts call them. Each processor hears the pins on its own.
const SOURCES: [(u8, u8); 42] = [
    (0, source::AIR),
    (14, source::TIMERS),
    (15, source::TIMERS + 1),
    (16, source::TIMERS + 2),
    (17, source::LONG_TIMERS),
    (18, source::TIMERS + 3),
    (19, source::TIMERS + 4),
    (20, source::TIMERS + 5),
    (21, source::LONG_TIMERS + 1),
    (22, source::PINS),
    (22, source::PINS_URGENT),
    (24, source::PROCESSOR),
    (25, source::PROCESSOR + 1),
    (26, source::PROCESSOR + 2),
    (27, source::PROCESSOR + 3),
    (30, source::BUS),
    (31, source::MORE_BUS),
    (32, source::CARRIER_INS[3]),
    (32, source::CARRIER_OUTS[3]),
    (33, source::CARRIER_INS[4]),
    (33, source::CARRIER_OUTS[4]),
    (34, source::UART),
    (35, source::UART + 1),
    (36, source::MORE_SERIAL),
    (39, source::BRIDGE),
    (40, source::MORE_BRIDGE),
    (43, source::LIGHT),
    (46, source::POWER),
    (46, source::LOW_TIMER),
    (46, source::LOW_GUARD),
    (47, source::PULSES),
    (48, source::COUNTS),
    (49, source::WIRES),
    (50, source::MORE_WIRES),
    (51, source::LONG),
    (52, source::CARRIER_INS[2]),
    (52, source::CARRIER_OUTS[2]),
    (53, source::CARRIER_INS[0]),
    (53, source::CARRIER_OUTS[0]),
    (54, source::CARRIER_INS[1]),
    (54, source::CARRIER_OUTS[1]),
    (56, source::VOLTS),
];

pub(super) const CONF: &[Bits] =
    &[(0, 6, 0), (6, 1, 21), (8, 9, 6), (17, 1, 22), (18, 1, 23), (19, 1, 15), (22, 1, 16)];
const RINGS: &[Bits] = &[(0, 1, 0), (1, 1, 2), (2, 1, 1), (3, 1, 3)];
/// Its first processor hears a pin by another bit than its second.
const LISTENS: &[Bits] = &[(2, 1, 2), (7, 3, 7), (10, 1, 10), (13, 1, 14), (15, 1, 13)];

fn serial_rows() -> Vec<Row> {
    let mut rows = Vec::new();
    for (at, to) in SERIAL.into_iter().zip([base::UART, base::UART + 0x1000, base::MORE_SERIAL]) {
        rows.extend([
            row(at + 0x20, to + 0x20, CONF),
            row(at + 0x24, to + 0x24, &[(0, 7, 0), (8, 7, 8)]),
            // How long it is quiet stands in bytes there.
            row(at + 0x24, to + 0x64, &[(24, 7, 5), (31, 1, 0)]),
            row(at + 0x34, to + 0x3C, &[(0, 6, 17)]),
        ]);
        rows.extend([0x18, 0x28, 0x2C, 0x30].map(|k| row(at + k, to + 0x8C, &[])));
        rows.extend((0x38..0x80).step_by(4).map(|k| row(at + k, to + 0x8C, &[])));
    }
    rows
}

pub(super) fn timer_rows(timers: [u32; 2]) -> Vec<Row> {
    let mut rows = Vec::new();
    for (k, at) in timers.into_iter().enumerate() {
        let to = base::TIMERS + k as u32 * 0x1000;
        // A third one in each group, which the system counts by.
        rows.push(row(at + 0x70, to + super::ticks::LONG, WHOLE));
        rows.push(row(at + 0x74, to + super::ticks::LONG + 0x80, WHOLE));
        rows.extend((0x78..0x98).step_by(4).map(|k| row(at + k, to + super::ticks::LONG + k - 0x74, WHOLE)));
        rows.extend((0..4).map(|k| row(at + 0x98 + k * 4, to + 0x70 + k * 4, RINGS)));
    }
    rows
}

/// What stays on.
fn low_rows() -> Vec<Row> {
    let mut rows = Vec::new();
    // Its sleep, its clock and its watchdog tell with one interrupt.
    for (at, sleep, guard, clock) in
        [(0x3C, 0x164, 0x2C, 0x30), (0x40, 0x15C, 0x24, 0x28), (0x44, 0x160, 0x28, 0x2C), (0x48, 0x168, 0x30, 0x34)]
    {
        rows.push(row(LOW + at, base::POWER + sleep, &[(0, 1, 31), (1, 1, 30)]));
        rows.push(row(LOW + at, base::LOW_GUARD + guard, &[(3, 1, 31)]));
        rows.push(row(LOW + at, base::LOW_TIMER + clock, &[(8, 1, 31)]));
    }
    rows.extend([
        row(LOW + 0x04, base::LOW_TIMER, WHOLE),
        row(LOW + 0x08, base::LOW_TIMER + 0x04, &[(0, 16, 0), (16, 1, 31)]),
        row(LOW + 0x10, base::LOW_TIMER + 0x14, WHOLE),
        row(LOW + 0x14, base::LOW_TIMER + 0x18, WHOLE),
        row(LOW + 0x70, base::LOW_CLOCKS, &[(30, 2, 0)]),
        row(LOW + 0x84, base::ALWAYS + 0x24, &[(31, 1, 0)]),
        row(LOW + 0x8C, base::LOW_GUARD, &[(10, 1, 12), (19, 13, 19)]),
    ]);
    rows.extend((1..7).map(|k| row(LOW + 0x8C + k * 4, base::LOW_GUARD + k * 4, WHOLE)));
    rows
}

/// Whether a register keeps its value in deep sleep.
pub(super) fn stays(at: u32) -> bool {
    let own = at.wrapping_sub(super::front::OWN);
    (LOW..LOW + 0x800).contains(&own) && !(LOW + 0x8C..LOW + 0xA8).contains(&own)
}

/// Where the older part for Wi-Fi has what differs from chip to chip.
pub(super) struct AirPlaces {
    pub from: u32,
    /// Whether it hears, and the chain of what it hears.
    pub hears: u32,
    /// What it tells of, what happened, and what is seen.
    pub events: [u32; 3],
    /// What was sent: seen, and there.
    pub done: [u32; 2],
    pub ready: u32,
    pub queue: u32,
}

const AIR_PLACES: AirPlaces = AirPlaces {
    from: AIR,
    hears: 0x84,
    events: [0xC40, 0xC48, 0xC4C],
    done: [0xCC4, 0xCC8],
    ready: 0xD24,
    queue: 0xD20,
};

/// The part for Wi-Fi is an older form of that of the ESP32-C6.
pub(super) fn air(own: AirPlaces) -> Vec<Row> {
    const LOW: &[Bits] = &[(0, 16, 0)];
    // Something was sent, and something came.
    const EVENTS: &[Bits] = &[(7, 1, 7), (5, 1, 14)];
    let (from, to) = (own.from, 0x600A_4000);
    let mut rows = vec![
        row(from + own.events[0], to + 0xC40, EVENTS),
        row(from + own.events[1], to + 0xC48, EVENTS),
        row(from + own.events[2], to + 0xC4C, EVENTS),
        row(from + own.done[0], to + 0xCB4, WHOLE),
        row(from + own.done[1], to + 0xCB8, WHOLE),
        row(from + own.ready, to + 0xDDC, WHOLE),
        row(from + 0x814, to + 0x814, WHOLE),
    ];
    rows.extend((0..16).step_by(4).map(|k| row(from + own.hears + k, to + 0x80 + k, WHOLE)));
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
        let (short, long) = (q * 60, q * 116);
        rows.extend([
            row(from + own.queue - q * 8, to + 0xD6C - q * 16, WHOLE),
            row(from + 0x1258 - short, to + 0x1488 - long, WHOLE),
            row(from + 0x1270 - short, to + 0x14EC - long, &[(12, 4, 12), (16, 8, 24)]),
        ]);
    }
    rows.extend((0..25 * 10).map(|k| row(from + 0x1400 + k * 4, to + 0x1800 + k * 4, WHOLE)));
    rows
}

/// Places that the parts of the program for the radio ask again and again.
fn is_radio(at: u32) -> bool {
    matches!(at.wrapping_sub(START) >> 12, 0x45 | 0x46 | 0x4E | 0x5C | 0x5D | 0x71 | 0x72)
}

/// The flash, whose commands go out by the same bits as in the others.
fn flash_rows() -> Vec<Row> {
    let mut rows = vec![
        row(FLASH + 0x08, base::FLASH + 0x08, WHOLE),
        row(FLASH + 0x10, base::FLASH + 0x2C, WHOLE),
        row(FLASH + 0x18, base::FLASH + 0x14, &[(12, 6, 16), (31, 1, 31)]),
        row(FLASH + 0x1C, base::FLASH + 0x18, WHOLE),
        row(FLASH + 0x20, base::FLASH + 0x1C, &[(0, 6, 0), (26, 6, 26)]),
        row(FLASH + 0x24, base::FLASH + 0x20, WHOLE),
        row(FLASH + 0x28, base::FLASH + 0x24, WHOLE),
        row(FLASH + 0x2C, base::FLASH + 0x28, WHOLE),
        row(FLASH + 0x34, base::FLASH + 0x34, WHOLE),
    ];
    rows.extend((0..16).map(|k| row(FLASH + 0x80 + k * 4, base::FLASH + 0x58 + k * 4, WHOLE)));
    rows
}

impl Front {
    pub fn first() -> Front {
        let mut rows = serial_rows();
        rows.extend(timer_rows(TIMERS));
        rows.extend(low_rows());
        rows.extend(flash_rows());
        rows.extend(air(AIR_PLACES));
        rows.extend(older::rows());
        rows.extend((0..40).map(|p| row(PINS + 0x88 + p * 4, base::PINS + 0x74 + p * 4, LISTENS)));
        // Which pins have told, for the first processor and for the second.
        for (at, to) in [(0x68, 0x5C), (0x60, 0x60), (0x7C, 0x68), (0x74, 0x6C)] {
            rows.push(row(PINS + at, base::PINS + to, WHOLE));
        }
        rows.extend([0x64, 0x6C, 0x70, 0x78, 0x80, 0x84].map(|k| row(PINS + k, base::PINS + 0x70, &[])));
        let wiring = Wiring {
            fast: &[
                (14, 63),
                (12, 64),
                (13, 65),
                (4, 66),
                (2, 67),
                (15, 68),
                (18, 130),
                (19, 131),
                (23, 132),
                (21, 133),
                (22, 134),
                (5, 135),
            ],
            fast_by: 2,
            held: &[0, 1, 3, 5, 15],
            serial: (1, 3),
            // All but those of the flash, of the first serial port and of JTAG.
            plain: 0xFF_FFFF_FFFF & !(0b1111_1100_1010 | 0b1111 << 12),
            count: 40,
        };
        let (into, out) = (signals(&[&older::BOTH[..], &older::INTO].concat()), signals(&[&older::BOTH[..], &older::OUT].concat()));
        let pieces = [&PIECES[..], &older::PIECES].concat();
        Front::new(Model::First, wiring, &pieces, rows, &into, &out)
    }
}

/// The row of the table for the flash that a word of the chip's own table stands for. Each of those is for 64 KB, or for
/// 32 KB of the memory beside it, and here all are for 32 KB.
fn row_of(word: u32) -> Option<(usize, bool)> {
    match word {
        0..64 => Some((358 + word as usize * 2, false)),
        // The first 13 lead to places where other memory is.
        77..256 => Some(((word as usize - 77) * 2, false)),
        1152..1280 => Some((486 + word as usize - 1152, true)),
        _ => None,
    }
}

impl Parts {
    pub(super) fn first_step(&self) -> u32 {
        match self.own(LOW + 0x70) >> 27 & 3 {
            1 => (HZ / [80_000_000, 160_000_000, 240_000_000, 80_000_000][(self.own(SYSTEM + 0x3C) & 3) as usize]) as u32,
            2 => (HZ as f64 / self.speeds().own) as u32,
            _ => self.quartz() as u32 * ((self.own(BUS_CLOCK) & 0x3FF) + 1),
        }
    }

    /// The parts have 80 MHz, or the clock of the quartz as long as the processor has that. The ESP32-C6 has a register
    /// for the clock of each.
    pub(super) fn first_clocks(&mut self, now: u64) {
        let is_fast = self.own(LOW + 0x70) >> 27 & 3 == 1;
        let bus = u32::from(is_fast) << 20 | 1 << 22;
        let mut all = Vec::with_capacity(16);
        for (at, to) in SERIAL.into_iter().zip([0x04, 0x10, 0x1F4]) {
            // The other choice is a clock of 1 MHz that is always the same.
            let is_bus = self.own(at + 0x20) >> 27 & 1 != 0;
            all.push((to, if is_bus { bus } else { 39 << 12 | 1 << 22 }));
        }
        all.extend([0x40, 0x44, 0x4C, 0x50, 0xC4, 0x218].map(|k| (k, bus)));
        // What drives motors always has its 160 MHz.
        all.extend([(0xA0, 1 << 22), (0x208, 1 << 22)]);
        for (k, value) in all {
            if self.get(base::CLOCKS + k) != value {
                self.write_clocks(k, value, now);
            }
        }
        self.see_light(now);
        self.see_step();
    }

    pub(super) fn read_first(&mut self, at: u32, now: u64) -> Option<u32> {
        let k = at & 0xFFF;
        Some(match at & 0xFFFF_F000 {
            SYSTEM => match k {
                // The cache is emptied at once, and it rests.
                0x40 | 0x58 => self.own(at) & !(1 << 5) | (self.own(at) >> 4 & 1) << 5,
                0x3F0 | 0x418 => self.own(at) | 1 << 7,
                0xEC..=0xF4 => self.first_wants((k - 0xEC) as u8 * 8),
                0xF8..=0x100 => self.first_wants((k - 0xF8) as u8 * 8),
                _ => return None,
            },
            CIPHER if k == 4 => 1,
            LONG if k == 0x818 => 1,
            LOW => match k {
                0x0C => self.own(at) | 1 << 30,
                0x34 => {
                    let why = if self.why == reset::PROCESSOR_GUARD1 { reset::PROCESSOR_GUARD0 } else { self.why };
                    why | why << 6 | 3 << 12
                }
                0x38 => self.own(at) & !0x7FF | self.woke(base::POWER + 0x140),
                0xC0 => self.own(at) | 1 << 19,
                _ => return self.read_older(at),
            },
            PINS if (0x130..0x5D0).contains(&k) => self.own(at),
            // What is burnt in is read anew for a moment, and the start looks for that.
            FUSES if k == 0x104 => u32::from(now < self.fuses_ready),
            _ if at == CHANCE => self.any_number(now),
            // Its library counts the bytes that wait by where they are written and read.
            _ if SERIAL.contains(&(at.wrapping_sub(0x60))) => {
                let which = SERIAL.iter().position(|s| s + 0x60 == at)?;
                (self.waiting(which) & 127) << 13
            }
            AIR if k == 0xC00 => (now / (HZ / 1_000_000)) as u32,
            AIR if k == 0x90 => self.last_buffer(),
            // Which version of the parts for Bluetooth it has.
            _ if at == START + 0x7_1204 => 0x0800_0900,
            _ if is_radio(at) => {
                let value = self.own(at);
                self.asked.answer(at, value)
            }
            FLASH if k == 0 => return Some(self.read_flash(0, now)),
            _ => return self.read_older(at),
        })
    }

    /// The sources that want something, as this chip counts them.
    fn first_wants(&self, from: u8) -> u32 {
        let is_there = |s: &&(u8, u8)| (from..from + 32).contains(&s.0) && self.lines.wants(s.1);
        SOURCES.iter().filter(is_there).fold(0, |all, s| all | 1 << (s.0 - from))
    }

    /// Whether nothing else is to be done with what was written.
    pub(super) fn write_first(&mut self, at: u32, value: u32, now: u64, space: &mut Space) -> bool {
        self.see_missing_first(at, value);
        if is_radio(at) {
            self.asked.forget();
        }
        let k = at & 0xFFF;
        match at & 0xFFFF_F000 {
            SYSTEM => self.write_first_system(at, k, value, now),
            t @ (0x6001_0000..=0x6001_3000) => {
                self.set_own(at, value);
                // Both processors get the same table, so the first one's is enough.
                if t < TABLE + 0x2000
                    && let Some((first, is_beside)) = row_of((at - TABLE) / 4)
                {
                    let valid = if value >> 8 & 1 == 0 { VALID } else { 0 };
                    let page = value as u16 & 0xFF;
                    let new = if is_beside { [page | valid | BESIDE; 2] } else { [page * 2 | valid, page * 2 + 1 | valid] };
                    let count = if is_beside { 1 } else { 2 };
                    for (row, new) in space.table[first..first + count].iter_mut().zip(new) {
                        space.other_table |= *row != new;
                        *row = new;
                    }
                    self.is_urgent |= space.other_table;
                }
            }
            DIGEST => self.write_first_digest(k, value),
            CIPHER => self.write_first_cipher(k, value),
            BEAT if k == 0x10 => {
                self.set_own(at, value & 7);
                // The clocks of the network it belongs to, of the one it opens, and of its neighbours.
                for clock in 0..3 {
                    let at = [BEAT + 0x14, BEAT + 0x54, BEAT + 0x90][clock];
                    if value >> clock & 1 != 0 {
                        let count = self.network_time(clock, now);
                        self.set_own(at, count as u32);
                        self.set_own(at + 4, (count >> 32) as u32);
                    }
                    if value >> (6 + clock) & 1 != 0 {
                        let at = [BEAT + 0x24, BEAT + 0x60, BEAT + 0x9C][clock];
                        let count = u64::from(self.own(at)) | u64::from(self.own(at + 4)) << 32;
                        self.set_clock(clock, count, now);
                    }
                }
            }
            LONG => self.write_first_long(k, value),
            MUX if k > 0 => {
                self.set_own(at, value);
                if let Some(pin) = ORDER.get(k as usize / 4 - 1) {
                    // The numbers for a plain pin and for the first other use are the other way round.
                    let by = [0, 2, 1, 3, 4, 5, 6, 7][(value >> 12 & 7) as usize];
                    self.set(base::MUX + 4 + pin * 4, value & !(7 << 12) | by << 12);
                    self.see_pins(now);
                }
            }
            PINS => return self.write_first_pins(at, k, value, now),
            FUSES if k == 0x104 => self.fuses_ready = now + HZ / 1_000_000,
            FUSES if k < 0x98 => {}
            LOW if k < 0x400 => return self.write_first_low(at, k, value, now, space),
            FLASH if k == 0 => {
                // It takes the address from the highest bit on, but not for its short commands.
                let address = self.own(FLASH + 4);
                let is_plain = value >> 18 & 1 == 0;
                self.set(base::FLASH + 4, if is_plain { address } else { address >> 8 });
                self.write_flash(0, value, now, space);
            }
            _ if self.write_older(at, value, now, space) => {}
            _ => {
                if at == BUS_CLOCK || SERIAL.contains(&at.wrapping_sub(0x20)) {
                    self.set_own(at, value);
                    self.first_clocks(now);
                }
                return false;
            }
        }
        true
    }

    fn write_first_system(&mut self, at: u32, k: u32, value: u32, now: u64) {
        let old = self.own(at);
        self.set_own(at, value);
        match k {
            0x2C | 0x30 | 0x34 => self.see_first_second(k == 0x2C && old & 1 != 0 && value & 1 == 0),
            0x3C => self.first_clocks(now),
            0xC4 => {
                for (bit, part) in RENEWS {
                    if value & !old & 1 << bit != 0 {
                        self.renew(part, now);
                        self.first_clocks(now);
                    }
                }
            }
            0xDC..=0xE8 => {
                let which = (k - 0xDC) / 4;
                self.raise(source::PROCESSOR + which as u8, value & 1 != 0);
                self.is_urgent = true;
            }
            0x104..=0x328 => {
                let is_second = k >= 0x218;
                let number = (k - if is_second { 0x218 } else { 0x104 }) / 4;
                for (_, to) in SOURCES.iter().filter(|s| u32::from(s.0) == number) {
                    let (source, line) = (usize::from(*to), value as u8 & 31);
                    match (*to, is_second) {
                        (source::PINS, true) | (source::PINS_URGENT, false) => {}
                        (_, true) => self.lines.set_second_way(source, line),
                        (_, false) => self.lines.set_way(source, line),
                    }
                }
                self.is_urgent = true;
            }
            _ => {}
        }
    }

    fn write_first_pins(&mut self, at: u32, k: u32, value: u32, now: u64) -> bool {
        let Some(front) = self.front else { return false };
        match k {
            0x130..0x530 => {
                self.set_own(at, value);
                let signal = u32::from(front.signals[((k - 0x130) / 4) as usize]);
                self.write_pins(0x154 + signal * 4, value & 0xFF, now);
            }
            0x530..0x5D0 => {
                self.set_own(at, value);
                // Its number for the program itself is 256.
                let signal = front.outs.get(value as usize & 0x1FF).map_or(128, |s| u32::from(*s));
                self.write_pins(k - 0x530 + 0x554, value >> 1 & !0xFF | signal, now);
            }
            _ => return false,
        }
        true
    }

    fn write_first_low(&mut self, at: u32, k: u32, value: u32, now: u64, space: &Space) -> bool {
        match k {
            0x00 => {
                self.set_own(at, value & !(1 << 31 | 1 << 5 | 1 << 4));
                if value >> 31 != 0 {
                    self.wants_reset = Some(reset::PROGRAM);
                } else if value >> 5 & 1 != 0 {
                    self.wants_reset = Some(reset::PROCESSOR);
                }
                self.is_urgent |= self.wants_reset.is_some();
                self.see_first_second(value >> 4 & 1 != 0);
            }
            0x0C => {
                self.set_own(at, value & !(1 << 31));
                if value >> 31 != 0 {
                    self.write_low(base::LOW_TIMER + 0x10, 1 << 28, now);
                }
            }
            0x18 => {
                self.set_own(at, value & !(1 << 31));
                if value >> 31 != 0 {
                    let is_deep = self.own(LOW + 0x84) >> 31 != 0;
                    if self.own(LOW + 0x38) >> 14 & 1 != 0 {
                        // Its clock wakes it without being told to ring.
                        let to = base::LOW_TIMER + 0x04;
                        self.write_low(to, self.get(to) | 1 << 31, now);
                    }
                    // Only its pins may speak against sleep.
                    let conf = self.own(LOW + 0x64);
                    let may_refuse = conf >> if is_deep { 27 } else { 26 } & 1 != 0;
                    self.lies_down(is_deep, self.own(LOW + 0x38) >> 11 & 0x7FF, (conf >> 24 & 1) << 2, may_refuse);
                }
            }
            0x70 => {
                self.set_own(at, value);
                self.first_clocks(now);
                return false;
            }
            0x100 if value >> 8 & 1 != 0 => {
                // A sum over the memory that stays on, by which the start sees if it is still whole. Which one Espressif
                // took isn't told. The start only compares it with an earlier one.
                let (from, words) = (value >> 9 & 0x7FF, (value >> 20 & 0x7FF) + 1);
                let bytes = space.read(QUICK_MEMORY + from * 4, words as usize * 4);
                let sum = bytes.iter().fold(!0u32, |sum, b| {
                    (0..8).fold(sum ^ u32::from(*b), |s, _| s >> 1 ^ if s & 1 != 0 { 0xEDB8_8320 } else { 0 })
                });
                self.set_own(at, value | 1 << 31);
                self.set_own(at + 4, !sum);
            }
            0xAC => {
                self.set_own(at, value);
                self.see_first_second(false);
            }
            _ => return false,
        }
        true
    }

    fn see_first_second(&mut self, begins: bool) {
        /// This number holds one, in two parts.
        const HOLDS: u32 = 0x86;
        let (gate, reset, stands) = (self.own(SYSTEM + 0x30), self.own(SYSTEM + 0x2C), self.own(SYSTEM + 0x34));
        let (first, rest) = (self.own(LOW), self.own(LOW + 0xAC));
        let is_held = |low: u32, high: u32| (first >> low & 3) | (rest >> high & 0x3F) << 2 == HOLDS;
        let old = *self.second();
        let new = Second {
            is_on: gate & 1 != 0 && reset & 1 == 0,
            begins: old.begins || begins,
            held: [is_held(2, 26), is_held(0, 20) || stands & 1 != 0],
        };
        *self.second() = new;
        self.is_urgent = true;
    }

    /// The pins that say at the start where the program comes from. Number 0 has to be high for the flash.
    pub(super) fn first_strap(&self) -> u32 {
        let (levels, watched) = (self.levels(), self.pins.watched);
        let is = |p: u32, usual: bool| if watched >> p & 1 != 0 { levels >> p & 1 != 0 } else { usual };
        [(5, true), (15, true), (4, false), (2, false), (0, true), (12, false)]
            .into_iter()
            .enumerate()
            .fold(0, |all, (bit, (pin, usual))| all | u32::from(is(pin, usual)) << bit)
    }

    /// What is burnt in: its address with a sum, revision 3.1, the package of the usual modules, and the voltage that the
    /// factory measured at a typical one.
    pub fn burn_case(&mut self, case: u32, is_single: bool) {
        self.case = case << 9 | u32::from(is_single);
        self.burn_first();
    }

    pub(super) fn burn_first(&mut self) {
        let low = 0xCAFE_0001 + self.number * 4;
        let mac = [0x02, 0x42, (low >> 24) as u8, (low >> 16) as u8, (low >> 8) as u8, low as u8];
        let sum = mac.iter().fold(0u8, |sum, b| {
            (0..8).fold(sum ^ b, |s, _| s >> 1 ^ if s & 1 != 0 { 0x8C } else { 0 })
        });
        self.older_carriers();
        self.set_own(FUSES + 0x04, low);
        self.set_own(FUSES + 0x08, 0x0242 | u32::from(sum) << 16);
        self.set_own(FUSES + 0x0C, 1 << 15 | 1 << 13 | if self.case == 0 { 1 << 9 } else { self.case });
        // How fast its own clock is, in 100 kHz, by which the start finds out which quartz it has.
        self.set_own(FUSES + 0x10, 85 | 0x10 << 8);
        self.set_own(FUSES + 0x14, 1 << 20 | 1 << 24);
        self.set_own(BUS_CLOCK + 0x7C, self.own(BUS_CLOCK + 0x7C) | 1 << 31);
    }
}

/// What a reset of a part is for: its bit, and the part as the ESP32-C6 counts them.
const RENEWS: [(u32, u32); 9] = [
    (6, 0xC0),
    (7, 0x20),
    (9, 0x2C),
    (10, 0x94),
    (11, 0x34),
    (16, 0x21C),
    (17, 0x9C),
    (18, 0x1E0),
    (20, 0x204),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::esp::{Esp, EspKind};

    /// A module, what it is called here, and the megabytes of its flash and of the memory beside it.
    #[test]
    fn modules_with_a_first_esp32_are_known() {
        for (module, name, flash, beside) in [
            ("ESP32-WROOM-32E-N16", "ESP32", 16, 0),
            ("ESP32-WROOM-32E-N8R2", "ESP32-D0WDR2", 8, 2),
            ("ESP32-WROVER-E-N8R8", "ESP32-WROVER", 8, 8),
            ("ESP32-SOLO-1", "ESP32-S0WD", 4, 0),
            ("ESP32-PICO-D4", "ESP32", 4, 0),
            ("ESP32-PICO-V3-02", "ESP32-D0WDR2", 8, 2),
        ] {
            let kind = EspKind::of(module).unwrap_or_else(|| panic!("{module} is unknown"));
            assert_eq!(kind.model, Model::First, "{module}");
            assert_eq!((kind.name, kind.flash.unwrap_or(4 << 20) >> 20, kind.beside >> 20), (name, flash, beside), "{module}");
        }
    }

    /// Its library counts by where the bytes lie, and not by the number that the part gives.
    #[test]
    fn typed_bytes_are_counted_by_their_places() {
        let mut parts = Esp::new(Model::First, &[], 4 << 20, 40e6).parts;
        for typed in [1, 127, 128] {
            while parts.waiting(0) < typed {
                parts.take(0, b'a', 0);
            }
            let places = parts.read_first(SERIAL[0] + 0x60, 0).unwrap();
            let (read, written) = (places >> 2 & 0x7FF, places >> 13 & 0x7FF);
            let count = if written == read { 128 } else { written - read };
            assert_eq!(count, typed);
        }
    }
}

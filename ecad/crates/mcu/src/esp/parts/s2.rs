//! The ESP32-S2, which stands between the first ESP32 and the ESP32-S3. What stays on, its pins, its converters and what it
//! calculates ciphers with are those of the ESP32-S3. Its buses, its sound and its pulses are led as in the first one, and
//! what moves bytes by itself has registers of its own there too. It has a single processor.

use super::super::model::Model;
use super::super::space::{BESIDE, Space, VALID};
use super::c3::{self, AIR, BEAT, IN_INTS, OUT_INTS, WHOLE};
use super::first::{self, CONF};
use super::front::{Bits, Front, Row, Wiring, row};
use super::older::{self, BUSES, SOUNDS, Ways, carrier_rows};
use super::s3::{self, signals};
use super::{HZ, Parts, base, carrier, source};

/// The parts stand at this address, and most of them at a second one too.
const SEEN: std::ops::Range<u32> = 0x3F40_0000..0x3F50_0000;
const START: u32 = 0x6000_0000;
const CACHE_SEEN: std::ops::Range<u32> = 0x6180_0000..0x6180_2000;
const SERIAL: [u32; 2] = [START, START + 0x1_0000];
const LOW: u32 = START + 0x8000;
const PULSES: u32 = START + 0x1_6000;
const TIMERS: [u32; 2] = [START + 0x1_F000, START + 0x2_0000];
const VOLTS: u32 = START + 0x4_0000;
const MATRIX: u32 = 0x600C_2000;
const CACHE: u32 = 0x600C_4000;
const TABLE: u32 = 0x600C_5000;
/// Rows of the table for the flash and for the memory beside it.
const ROWS: u32 = 384;
/// Free places for its system timer, and for what carries bytes to the ciphers.
const TICKS: u32 = START + 0x6_3000;
const CIPHER_CARRIER: u32 = START + 0x6_F000;
/// And for what the others lack among the registers of its system.
const SYSTEM_MORE: u32 = 0x6000_7B00;

/// The way of the carrier for the ciphers. The two buses have the first ones, and sound the fourth.
const CIPHER_WAY: u32 = 2;

/// The address at which the parts here look for the same.
pub fn as_own(at: u32) -> u32 {
    let at = if SEEN.contains(&at) {
        at - SEEN.start + START
    } else if CACHE_SEEN.contains(&at) {
        return at - CACHE_SEEN.start + CACHE;
    } else {
        at
    };
    let k = at & 0xFFF;
    match at >> 12 {
        0x60007 => 0x600D_0000 + k,
        // Between the clocks the ESP32-S3 has a register more.
        0x60008 if k < 0x3FC => s3::as_c3(if k < 0x8C { at } else { at + 4 }),
        0x60008 => s3::as_c3(at),
        0x6000F => SOUNDS[0] + k,
        0x60016 if (0x400..0x800).contains(&k) => at + 0x400,
        0x6001A if k < 0x800 => LOW + 0x800 + k,
        0x60023 => TICKS + k,
        0x60024 => BUSES[0] + k,
        0x60025 => BUSES[1] + k,
        0x6003F => CIPHER_CARRIER + k,
        0x600C0 => match k {
            0x10..=0x18 => at - 0x10,
            0x40..=0x4C | 0x58..=0x64 | 0x78 | 0x7C => at - 0x30,
            0x8C => at - 0x34,
            0x00..0x100 => SYSTEM_MORE + k,
            _ => at,
        },
        _ => at,
    }
}

const MORE_PIECES: [(u32, u32); 6] = [
    (0x6002_7000, base::MORE_WIRES),
    (0x6002_7800, base::MORE_WIRES + 0x800),
    (0x6001_7000, base::COUNTS),
    (0x6001_7800, base::COUNTS + 0x800),
    (BUSES[0], base::BUS),
    (BUSES[1], base::MORE_BUS),
];

const BOTH: [(u8, u8, u8); 10] = [
    (14, 1, 6),
    (17, 1, 9),
    (72, 1, 130),
    (29, 2, 45),
    (95, 2, 55),
    (108, 1, 63),
    (109, 1, 64),
    (110, 1, 65),
    (111, 1, 66),
    (112, 1, 67),
];
const INTO: [(u8, u8, u8); 4] = [(39, 16, 101), (83, 2, 71), (85, 2, 161), (73, 3, 131)];
const OUT: [(u8, u8, u8); 11] = [
    (23, 1, 13),
    (25, 1, 14),
    (166, 1, 15),
    (73, 3, 131),
    (76, 3, 135),
    (79, 6, 0),
    (85, 2, 163),
    (87, 2, 71),
    (89, 2, 161),
    (117, 1, 68),
    (118, 5, 101),
];

/// What a reset of a part is for: its bit, the part as the ESP32-C6 counts them, and its first register.
pub(super) const RENEWS: [(u32, u32, u32); 3] =
    [(10, 0x94, 0x6001_7000), (16, 0x21C, BUSES[1]), (18, 0x1E0, 0x6002_7000)];

/// The sources of interrupts, and what the parts call them.
const SOURCES: [(u8, u8); 44] = [
    (0, source::AIR),
    (2, source::BEAT),
    (15, source::TIMERS),
    (16, source::TIMERS + 1),
    (17, source::TIMERS + 2),
    (18, source::LONG_TIMERS),
    (19, source::TIMERS + 3),
    (20, source::TIMERS + 4),
    (21, source::TIMERS + 5),
    (22, source::LONG_TIMERS + 1),
    (23, source::PINS),
    (24, source::PINS_URGENT),
    (28, source::PROCESSOR),
    (29, source::PROCESSOR + 1),
    (30, source::PROCESSOR + 2),
    (31, source::PROCESSOR + 3),
    (33, source::BUS),
    (34, source::MORE_BUS),
    (35, source::CARRIER_INS[3]),
    (35, source::CARRIER_OUTS[3]),
    (37, source::UART),
    (38, source::UART + 1),
    (45, source::LIGHT),
    (48, source::OTG),
    (49, source::POWER),
    (49, source::LOW_TIMER),
    (49, source::LOW_GUARD),
    (50, source::PULSES),
    (51, source::COUNTS),
    (52, source::WIRES),
    (53, source::MORE_WIRES),
    (54, source::LONG),
    (55, source::DIGEST),
    (56, source::CIPHER),
    (57, source::CARRIER_INS[0]),
    (57, source::CARRIER_OUTS[0]),
    (58, source::CARRIER_INS[1]),
    (58, source::CARRIER_OUTS[1]),
    (71, source::TICKS),
    (72, source::TICKS + 1),
    (73, source::TICKS + 2),
    (89, source::VOLTS),
    (90, source::CARRIER_INS[2]),
    (90, source::CARRIER_OUTS[2]),
];

fn serial_rows() -> Vec<Row> {
    let mut rows = Vec::new();
    for (at, to) in SERIAL.into_iter().zip([base::UART, base::UART + 0x1000]) {
        rows.extend([
            row(at + 0x20, to + 0x20, CONF),
            row(at + 0x24, to + 0x24, &[(0, 8, 0), (9, 8, 8)]),
            row(at + 0x24, to + 0x64, &[(29, 1, 1), (31, 1, 0)]),
            row(at + 0x5C, to + 0x64, &[(16, 10, 2)]),
            row(at + 0x28, to + 0x7C, WHOLE),
            row(at + 0x2C, to + 0x80, WHOLE),
            row(at + 0x30, to + 0x84, WHOLE),
            row(at + 0x34, to + 0x3C, &[(0, 6, 17)]),
            row(at + 0x68, to + 0x70, WHOLE),
            row(at + 0x6C, to + 0x74, WHOLE),
            row(at + 0x70, to + 0x78, WHOLE),
        ]);
        let rest = (0x38..0x5C).step_by(4).chain([0x60, 0x64, 0x74, 0x78]);
        rows.extend(rest.map(|k| row(at + k, to + 0x8C, &[])));
    }
    rows
}

fn volts_rows() -> Vec<Row> {
    let to = base::VOLTS;
    let mut rows = vec![row(VOLTS, to, &[(23, 1, 23)]), row(VOLTS + 0x58, to + 0x50, WHOLE)];
    rows.extend((0..4).map(|k| row(VOLTS + 0x48 + k * 4, to + 0x40 + k * 4, WHOLE)));
    let own = (0x18..0x48).step_by(4).chain([0x5C]);
    rows.extend(own.map(|k| row(VOLTS + k, to + 0x300, &[])));
    rows
}

fn bus_rows() -> Vec<Row> {
    let mut rows = Vec::new();
    for (u, (at, to)) in BUSES.into_iter().zip([base::BUS, base::MORE_BUS]).enumerate() {
        rows.extend([
            row(at, to, &[(24, 1, 24)]),
            row(at + 0x04, to + 0x04, WHOLE),
            row(at + 0x08, to + 0x08, &[(0, 23, 0), (25, 1, 23), (26, 1, 25)]),
            row(at + 0x10, to + 0x14, &[(0, 5, 17), (13, 5, 22)]),
            row(at + 0x14, to + 0x0C, WHOLE),
            row(at + 0x18, to + 0x10, &[(0, 16, 0), (16, 1, 17), (24, 8, 24)]),
            row(at + 0x1C, to + 0x14, &[(0, 8, 0), (27, 5, 27)]),
            row(at + 0x20, to + 0x18, WHOLE),
            row(at + 0x24, to + 0x1C, WHOLE),
            row(at + 0x28, to + 0xF4, WHOLE),
            row(at + 0x2C, to + 0x20, &[(0, 13, 0), (29, 2, 29)]),
            row(at + 0x30, to + 0x3C, &[(4, 1, 12)]),
            row(at + 0x30, to + 0x34, &[(9, 1, 12)]),
            row(at + 0x30, to + 0xE0, &[(30, 1, 26)]),
        ]);
        let rest = [0x0C].into_iter().chain((0x34..0x98).step_by(4)).chain((0xD8..0x104).step_by(4));
        let is_carrier = |k: &u32| matches!(k, 0x4C..=0x64 | 0x6C | 0x80);
        rows.extend(rest.filter(|k| !is_carrier(k)).map(|k| row(at + k, to + 0x30, &[])));
        rows.extend(carrier_rows(&Ways {
            way: u as u32,
            out: at + 0x50,
            into: at + 0x54,
            resets: at + 0x4C,
            ints: [at + 0x5C, at + 0x58, at + 0x60, at + 0x64],
            ends: [at + 0x6C, at + 0x80],
            ..older::BUS_WAY
        }));
    }
    let at = CIPHER_CARRIER;
    rows.extend(carrier_rows(&Ways {
        way: CIPHER_WAY,
        out: at + 0x24,
        into: at + 0x28,
        resets: at,
        reset_bits: &[(0, 1, 0)],
        out_bits: &[(1, 1, 0), (6, 1, 2)],
        ints: [at + 0x04, at + 0x0C, at + 0x08, at + 0x10],
        into_ints: IN_INTS,
        out_ints: OUT_INTS,
        ends: [at + 0x3C, at + 0x38],
    }));
    rows
}

/// What its four ways for pulses tell, three bits for each, then two kinds that stand together.
const PULSE_TELLS: [Bits; 20] = {
    let mut all = [(0, 1, 0); 20];
    let mut k = 0;
    while k < 4 {
        let w = k as u8;
        all[k] = (w * 3, 1, w);
        all[k + 4] = (w * 3 + 1, 1, 24 + w);
        all[k + 8] = (w * 3 + 2, 1, 8 + w);
        all[k + 12] = (12 + w, 1, 16 + w);
        all[k + 16] = (16 + w, 1, 28 + w);
        k += 1;
    }
    all
};
static TELLS: [Bits; 20] = PULSE_TELLS;

fn pulse_rows() -> Vec<Row> {
    let mut rows = Vec::new();
    for k in 0..4 {
        rows.push(row(PULSES + 0x50 + k * 4, base::PULSES + older::PULSE_TOLD + k * 4, &TELLS));
        rows.push(row(PULSES + 0x60 + k * 4, base::PULSES + older::PULSE_WAVES + k * 4, WHOLE));
        rows.push(row(PULSES + 0x70 + k * 4, base::PULSES + older::PULSE_LIMITS + k * 4, WHOLE));
    }
    rows.extend((0x84..0xA0).step_by(4).chain([0x0, 0x4, 0x8, 0xC]).map(|k| row(PULSES + k, base::PULSES + 0x3FC, &[])));
    rows
}

/// Between two registers of one clock of the network and those of the next.
const NEXT_BEAT: u32 = 0x30;

/// The clocks of Wi-Fi. Each has all of its registers together, and says when a notice is due as long as it runs.
fn beat_rows() -> Vec<Row> {
    let to = base::BEAT;
    let mut rows = vec![
        row(BEAT + 0x18, to + 0x20, WHOLE),
        row(BEAT + 0x1C, to + 0x24, WHOLE),
        row(BEAT + 0x4C, to + 0x20, WHOLE),
        row(BEAT + 0x50, to + 0x24, WHOLE),
    ];
    for k in 0..4 {
        rows.push(row(BEAT + 0x24 + k * NEXT_BEAT, to + 0x50 + k * 8, &[(28, 1, 19)]));
        rows.push(row(BEAT + 0x48 + k * NEXT_BEAT, to + 0x54 + k * 8, WHOLE));
    }
    rows.extend((0..4).map(|k| row(BEAT + 0x198 + k * 4, to + 0xA8 + k * 4, &[(1, 8, 0)])));
    rows
}

impl Front {
    pub fn s2() -> Front {
        let mut rows = first::air(first::AirPlaces {
            from: AIR,
            hears: 0x88,
            events: [0xC34, 0xC3C, 0xC40],
            done: [0xCA4, 0xCA8],
            ready: 0xD0C,
            queue: 0xD00,
        });
        rows.extend(beat_rows());
        rows = c3::shared_but(rows);
        rows.extend(serial_rows());
        rows.extend(first::timer_rows(TIMERS));
        rows.extend(TIMERS.into_iter().zip([0, 0x1000]).map(|(at, k)| row(at + 0xA8, base::TIMERS + k + 0x80, WHOLE)));
        rows.extend(volts_rows());
        rows.extend(bus_rows());
        rows.extend(older::sound_rows(0));
        rows.extend(pulse_rows());
        let pieces = [&c3::PIECES[..], &MORE_PIECES].concat();
        let wiring = Wiring {
            fast: &[(9, 66), (10, 68), (11, 65), (12, 63), (13, 64), (14, 67)],
            fast_by: 4,
            held: &[0, 43, 44],
            serial: (43, 44),
            // Those of the flash, of the serial port and of JTAG have another use first.
            plain: 0x3F_FFFF | 0x7F << 32 | 3 << 45,
            count: 47,
        };
        let (into, out) = (signals(&[&BOTH[..], &INTO].concat()), signals(&[&BOTH[..], &OUT].concat()));
        Front::new(Model::S2, wiring, &pieces, rows, &into, &out)
    }
}

impl Parts {
    pub(super) fn read_s2(&mut self, at: u32, now: u64, space: &mut Space) -> Option<u32> {
        let k = at & 0xFFF;
        Some(match at & 0xFFFF_F000 {
            MATRIX => match k {
                0x17C..=0x184 => self.s2_wants((k - 0x17C) as u8 * 8),
                _ => self.own(at),
            },
            CACHE => match k {
                // What the program asks of the two caches is done at once, and they rest.
                0x00 | 0x40 => self.own(at) | 0x02AA_2A00,
                0x11C => self.own(at) | 1 << 12 | 1,
                _ => self.own(at),
            },
            TABLE if k < ROWS * 4 => {
                let row = space.table[(k / 4) as usize];
                let (is_valid, is_beside) = (row & VALID != 0, row & BESIDE != 0);
                let page = u32::from(row & !(VALID | BESIDE));
                page | u32::from(!is_valid) << 14 | u32::from(is_valid && !is_beside) << 15 | u32::from(is_beside) << 16
            }
            TABLE => self.own(at),
            TICKS => match k {
                0x38 => 1 << 30,
                0x3C => self.read_ticks(0x40, now),
                0x40 => self.read_ticks(0x44, now),
                0x48 => self.read_ticks(0x68, now),
                _ => self.own(at),
            },
            PULSES if (0x30..0x40).contains(&k) => {
                let (out, into) = self.pulse_places((k as usize - 0x30) / 4);
                into | out << 10
            }
            PULSES if k < 0x50 => self.own(at),
            t if SERIAL.contains(&t) && k == 0x64 => {
                let which = usize::from(t == SERIAL[1]);
                (self.waiting(which) & 127) << 11
            }
            t if t == SOUNDS[0] && k == 0xBC => return self.read_older(at),
            BEAT if k == 0x110 => self.any_number(now),
            AIR if k == 0x98 => self.last_buffer(),
            // What the converter of the radio has measured inside: the half of all it can.
            0x6000_E000 if (0x80..0xA0).contains(&k) => 0x800,
            // How strong the radio hears its own tone, from which it works out its delays.
            0x6000_6000 if matches!(k, 0x80 | 0x8C) => 1 << 16,
            0x6000_6000 if k == 0x88 => 77 << 11,
            _ => return self.read_s3(at, now, space),
        })
    }

    /// The sources that want something, as this chip counts them.
    fn s2_wants(&self, from: u8) -> u32 {
        let is_there = |s: &&(u8, u8)| (from..from + 32).contains(&s.0) && self.lines.wants(s.1);
        SOURCES.iter().filter(is_there).fold(0, |all, s| all | 1 << (s.0 - from))
    }

    /// Whether nothing else is to be done with what was written.
    pub(super) fn write_s2(&mut self, at: u32, value: u32, now: u64, space: &mut Space) -> bool {
        let k = at & 0xFFF;
        match at & 0xFFFF_F000 {
            MATRIX => {
                self.set_own(at, value);
                for (_, to) in SOURCES.iter().filter(|s| u32::from(s.0) == k / 4) {
                    self.lines.set_way(usize::from(*to), value as u8 & 31);
                }
                self.is_urgent = true;
            }
            CACHE => self.set_own(at, value),
            TABLE if k < ROWS * 4 => {
                let has = |bit: u32| value >> bit & 1 != 0;
                let mut new = value as u16 & 0x3FFF;
                if !has(14) && (has(15) || has(16)) {
                    new |= VALID;
                }
                if has(16) {
                    new |= BESIDE;
                }
                let row = &mut space.table[(k / 4) as usize];
                space.other_table |= *row != new;
                *row = new;
                self.is_urgent |= space.other_table;
            }
            TICKS => self.write_s2_ticks(k, value, now),
            PULSES if (0x10..0x30).contains(&k) => {
                // What it starts with and what it forgets is over at once.
                let is_second = k & 4 != 0;
                self.set_own(at, if is_second { value & !(1 | 0b1_1100 | 1 << 20) } else { value });
                self.s2_pulses(k as usize / 8 - 2, if is_second { value } else { 0 }, now);
            }
            PULSES if k == 0x80 => {
                self.set_own(at, value);
                (0..4).for_each(|way| self.s2_pulses(way, 0, now));
            }
            CIPHER_CARRIER if k == 0x64 => {
                self.set_own(at, value);
                self.s2_carries(CIPHER_WAY, if value & 1 == 0 { carrier::CIPHER } else { carrier::DIGEST });
            }
            VOLTS if k == 0x58 => {
                self.set_own(at, value);
                // The second bus lends what carries its bytes to the converters.
                self.s2_carries(1, if value >> 31 != 0 { carrier::VOLTS } else { carrier::BUS + 1 });
                return false;
            }
            BEAT if k == 0x14 => {
                // Bits 6 on set a clock to what stands in registers of its own.
                let new = value & !self.own(at);
                self.set_own(at, value & 15);
                for clock in (0..4).filter(|c| new >> (6 + c) & 1 != 0) {
                    let count = [0x2C, 0x30].map(|n| self.own(BEAT + n + clock * NEXT_BEAT));
                    self.write_beat(base::BEAT + 0x18, count[0], now);
                    self.write_beat(base::BEAT + 0x1C, count[1], now);
                    self.write_beat(base::BEAT + 0x14, 1 << (4 + clock), now);
                }
                self.write_beat(base::BEAT + 0x14, value & 15, now);
            }
            BEAT if (0x34..0xF4).contains(&k) && (k - 0x34) % NEXT_BEAT == 0 => {
                self.set_own(at, value);
                self.write_beat(base::BEAT + 0x2C, value, now);
                self.write_beat(base::BEAT + 0x14, 1 << (8 + (k - 0x34) / NEXT_BEAT), now);
            }
            t if t == SOUNDS[0] => return self.write_older(at, value, now, space),
            t if SERIAL.contains(&t) && k == 0x20 => {
                self.set_own(at, value);
                self.c3_clocks(now);
                return false;
            }
            _ => {
                let is_done = self.write_s3(at, value, now, space);
                if at == LOW + 0x4C8 || at == LOW + 0x4CC {
                    self.see_pins(now);
                }
                return is_done;
            }
        }
        true
    }

    fn s2_pulses(&mut self, way: usize, does: u32, now: u64) {
        let at = PULSES + 0x10 + way as u32 * 8;
        let (first, second) = (self.own(at), self.own(at + 4));
        let wraps = self.own(PULSES + 0x80) >> 1 & 1;
        // Carriers can be only on what is sent, and it can be told to stop.
        let more = (first >> 27 & 1) << 20 | (does >> 20 & 1) << 7;
        self.pulses_as_older(way, [first & !(1 << 27), second], does & 0b1_1101, wraps, more, now);
    }

    fn s2_carries(&mut self, way: u32, part: u32) {
        for kind in [0x70, 0xD0] {
            self.set(base::CARRIER + way * 0xC0 + kind + 0x30, part);
        }
    }

    /// What is so from the start.
    pub(super) fn start_s2(&mut self, now: u64) {
        self.older_carriers();
        self.s2_carries(CIPHER_WAY, carrier::CIPHER);
        // Its timer for the system always counts.
        self.write_ticks(0x00, 1 << 30, now);
        (0..4).for_each(|k| self.set(base::BEAT + 0x50 + k * 8, 1 << 26));
    }

    /// A single counter with 80 MHz, and three alarms, whose settings each stand in one register.
    fn write_s2_ticks(&mut self, k: u32, value: u32, now: u64) {
        self.set_own(TICKS + k, value);
        match k {
            0x04 if value >> 31 != 0 => {
                self.write_ticks(0x0C, self.own(TICKS + 0x08), now);
                self.write_ticks(0x10, self.own(TICKS + 0x0C), now);
                self.write_ticks(0x5C, 1, now);
            }
            0x14..=0x34 => {
                let which = if k < 0x2C { (k - 0x14) / 8 } else { (k - 0x2C) / 4 };
                let conf = self.own(TICKS + 0x2C + which * 4);
                for half in [0, 4] {
                    let target = self.own(TICKS + 0x14 + which * 8 + half);
                    self.set(base::TICKS + 0x1C + which * 8 + half, target);
                }
                self.set(base::TICKS + 0x34 + which * 4, conf & 0x7FFF_FFFF);
                let bit = 1 << (24 - which);
                let old = self.get(base::TICKS);
                let new = if conf >> 31 != 0 { old | bit } else { old & !bit };
                if conf >> 31 != 0 {
                    self.write_ticks(0x50 + which * 4, 1, now);
                }
                self.write_ticks(0x00, new, now);
            }
            0x38 if value >> 31 != 0 => self.write_ticks(0x04, 1 << 30, now),
            0x44 => self.write_ticks(0x64, value, now),
            0x4C => self.write_ticks(0x6C, value, now),
            _ => {}
        }
    }

    /// The clocks of its parts, as the ESP32-C6 chooses them. `bus` is 80 MHz or the quartz.
    pub(super) fn s2_clocks(&self, bus: u32, is_fast: bool) -> Vec<(u32, u32)> {
        let on = bus << 20 | 1 << 22;
        let is_quartz = |has: bool| u32::from(!has && is_fast) << 20 | 1 << 22;
        let mut all = Vec::with_capacity(16);
        for (at, to) in SERIAL.into_iter().zip([0x04, 0x10]) {
            // The other choice is a clock of 1 MHz that is always the same.
            let is_bus = self.own(at + 0x20) >> 27 & 1 != 0;
            all.push((to, if is_bus { on } else { 39 << 12 | 3 << 20 | 1 << 22 }));
        }
        let light = self.own(0x6001_90D0) & 3;
        all.push((0x38, if light == 1 { on } else { light << 20 | 1 << 22 }));
        for (at, to) in TIMERS.into_iter().zip([0x40, 0x4C]) {
            all.push((to, is_quartz(self.own(at) >> 9 & 1 != 0)));
            all.push((to + 4, on));
        }
        let conf = self.own(VOLTS + 0x5C);
        let by = (conf & 0xFF) << 12 | conf >> 8 & 63 | (conf >> 14 & 63) << 6;
        all.push((0x84, by | is_quartz(conf >> 21 & 3 != 2)));
        all.extend([(0xC4, on), (0x218, on)]);
        all
    }

    /// Whether the clock of the processor, and so that of most parts, comes from the quick source.
    pub(super) fn s2_bus(&self) -> f64 {
        if self.own(0x600C_0058) >> 10 & 3 == 1 { 80e6 } else { self.speeds().quartz }
    }

    /// Ways for pulses have 80 MHz or 1 MHz, each by itself.
    pub(super) fn s2_pulse_clock(&self, k: usize) -> f64 {
        let is_quick = self.own(PULSES + 0x14 + k as u32 * 8) >> 17 & 1 != 0;
        HZ as f64 / if is_quick { self.s2_bus() } else { 1e6 }
    }

    /// What one of the two outputs for voltages gives, if it is on, in parts of 255 of the supply.
    pub(super) fn s2_voltage(&self, pin: u32) -> Option<u8> {
        let k = pin.checked_sub(17).filter(|k| *k < 2)?;
        let pad = self.own(LOW + 0x4C8 + k * 4);
        (pad >> 11 & 1 != 0 && pad >> 12 & 1 != 0).then_some((pad >> 3) as u8)
    }

    /// Whether what it measured by itself says which of the two converters it was.
    pub(super) fn has_both_volts(&self) -> bool {
        self.own(VOLTS) >> 25 & 1 != 0
    }

    /// What is burnt in, besides its address: revision 1.0, and that the factory measured a typical one.
    pub(super) fn burn_s2(&mut self) {
        self.set(base::FUSES + 0x48, 0x0242);
        self.set(base::FUSES + 0x50, 1 << 18);
        self.burn(132, 1);
        for k in 0..4 {
            self.burn(k * 32, 0x5A17_0000 | k);
        }
    }
}

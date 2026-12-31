//! The parts of the first ESP32 that lead buses, make pulses, count them and measure voltages. Most do the same as those
//! of its followers and have other registers; those that move bytes by themselves have a small carrier of their own.

use super::super::model::Model;
use super::c3::WHOLE;
use super::first::{LOW, START};
use super::front::{Bits, Row, row};
use super::{HZ, Parts, base, carrier, due};
use crate::esp::space::Space;

pub(super) const BUSES: [u32; 2] = [START + 0x6_4000, START + 0x6_5000];
pub(super) const WIRES: [u32; 2] = [START + 0x5_3000, START + 0x6_7000];
pub(super) const SOUNDS: [u32; 2] = [START + 0x4_F000, START + 0x6_D000];
pub(super) const LIGHT: u32 = START + 0x5_9000;
pub(super) const PULSES: u32 = START + 0x5_6000;
pub(super) const COUNTS: u32 = START + 0x5_7000;
pub(super) const BRIDGES: [u32; 2] = [START + 0x5_E000, START + 0x6_C000];
/// The converters, which stand among what stays on.
pub(super) const SENS: u32 = LOW + 0x800;
const PADS: u32 = LOW + 0x400;
/// The second eight outputs of what makes pulses of a chosen width stand here, as the usual eight do.
const MORE_LIGHT: u32 = base::LIGHT + 0x800;

/// The ways of the carrier that stand for the own ones of the two buses and of the two that send sound.
const BUS_WAYS: [u32; 2] = [0, 1];
const SOUND_WAYS: [u32; 2] = [3, 4];

pub(super) const PIECES: [(u32, u32); 9] = [
    (WIRES[0], base::WIRES),
    (WIRES[1], base::MORE_WIRES),
    (COUNTS, base::COUNTS),
    (BRIDGES[0], base::BRIDGE),
    (BRIDGES[1], base::MORE_BRIDGE),
    (BUSES[0], base::BUS),
    (BUSES[1], base::MORE_BUS),
    (PULSES + 0x800, base::PULSES + 0x800),
    (WIRES[0] + 0x800, base::WIRES + 0x800),
];

pub(super) const BOTH: [(u8, u8, u8); 13] = [
    (14, 1, 6),
    (17, 1, 9),
    (198, 1, 129),
    (29, 2, 45),
    (95, 2, 55),
    (8, 3, 63),
    (12, 2, 66),
    (11, 1, 68),
    (61, 2, 101),
    (63, 8, 130),
    (15, 1, 224),
    (18, 1, 225),
    (199, 1, 226),
];
pub(super) const INTO: [(u8, u8, u8); 10] = [
    (31, 6, 87),
    (109, 3, 93),
    (103, 6, 140),
    (112, 3, 146),
    (39, 16, 101),
    (55, 4, 208),
    (71, 12, 212),
    (83, 2, 71),
    (85, 2, 161),
    (87, 4, 228),
];
pub(super) const OUT: [(u8, u8, u8); 14] = [
    (32, 6, 87),
    (108, 6, 140),
    (79, 6, 0),
    (85, 2, 163),
    (71, 8, 208),
    (87, 2, 71),
    (89, 2, 161),
    (91, 4, 228),
    (23, 1, 13),
    (25, 1, 14),
    (163, 1, 15),
    (24, 1, 152),
    (26, 1, 153),
    (189, 1, 154),
];

/// What the eight ways for pulses tell. Three bits for each stand together there, and here all of one kind do.
const PULSE_TELLS: [Bits; 32] = {
    let mut all = [(0, 1, 0); 32];
    let mut k = 0;
    while k < 8 {
        let w = k as u8;
        all[k] = (w * 3, 1, w);
        all[k + 8] = (w * 3 + 1, 1, 24 + w);
        all[k + 16] = (w * 3 + 2, 1, 8 + w);
        all[k + 24] = (24 + w, 1, 16 + w);
        k += 1;
    }
    all
};
static TELLS: [Bits; 32] = PULSE_TELLS;
/// Where the registers for the eight ways stand here, which those of others don't use.
pub(super) const PULSE_OUT: u32 = 0x100;
pub(super) const PULSE_INTO: u32 = 0x140;
pub(super) const PULSE_TOLD: u32 = 0x1C0;
pub(super) const PULSE_WAVES: u32 = 0x200;
pub(super) const PULSE_LIMITS: u32 = 0x220;

/// The registers of a carrier: where they stand, and what they tell.
pub(super) struct Ways {
    pub way: u32,
    pub out: u32,
    pub into: u32,
    pub resets: u32,
    /// Bits of the last for the ways into memory and out of it, and for giving back what is done with.
    pub reset_bits: &'static [Bits],
    pub out_bits: &'static [Bits],
    /// What was done, the interrupts chosen, both, and what is forgotten.
    pub ints: [u32; 4],
    pub into_ints: &'static [Bits],
    pub out_ints: &'static [Bits],
    pub ends: [u32; 2],
}

/// How the carrier of a bus has its bits.
pub(super) const BUS_WAY: Ways = Ways {
    way: 0,
    out: 0,
    into: 0,
    resets: 0,
    reset_bits: &[(2, 1, 0)],
    out_bits: &[(3, 1, 0), (8, 1, 2)],
    ints: [0; 4],
    into_ints: &[(0, 1, 4), (2, 1, 3), (3, 1, 0), (4, 1, 2), (5, 1, 1)],
    out_ints: &[(1, 1, 2), (6, 2, 0), (8, 1, 3)],
    ends: [0; 2],
};

const TO_OUT: &[Bits] = &[(0, 20, 0), (28, 3, 20)];
const TO_INTO: &[Bits] = &[(0, 20, 0), (28, 3, 21)];

pub(super) fn carrier_rows(w: &Ways) -> Vec<Row> {
    let to = base::CARRIER + w.way * 0xC0;
    let told = base::CARRIER + if w.way < 3 { w.way * 0x10 } else { 0x500 + (w.way - 3) * 0x10 };
    let mut rows = vec![
        row(w.out, to + 0xE0, TO_OUT),
        row(w.into, to + 0x80, TO_INTO),
        row(w.resets, to + 0x70, w.reset_bits),
        row(w.resets, to + 0xD0, w.out_bits),
        row(w.ends[0], to + 0x88, WHOLE),
        row(w.ends[1], to + 0xE8, WHOLE),
    ];
    for (at, k) in w.ints.into_iter().zip([0x0, 0x8, 0x4, 0xC]) {
        rows.push(row(at, told + k, w.into_ints));
        rows.push(row(at, told + 0x30 + k, w.out_ints));
    }
    rows
}

pub(super) fn rows() -> Vec<Row> {
    let mut rows = Vec::new();
    for (u, (at, to)) in BUSES.into_iter().zip([base::BUS, base::MORE_BUS]).enumerate() {
        rows.extend([
            row(at, to, &[(18, 1, 24)]),
            row(at + 0x04, to + 0x04, WHOLE),
            row(at + 0x08, to + 0x30, &[]),
            row(at + 0x0C, to + 0x30, &[]),
            row(at + 0x10, to + 0x30, &[]),
            row(at + 0x14, to + 0x14, &[(0, 4, 17), (4, 4, 22)]),
            row(at + 0x18, to + 0x0C, WHOLE),
            row(at + 0x1C, to + 0x30, &[]),
            row(at + 0x20, to + 0x14, &[(0, 8, 0), (26, 5, 27)]),
            row(at + 0x24, to + 0x18, WHOLE),
            row(at + 0x28, to + 0x1C, WHOLE),
            row(at + 0x2C, to + 0xF4, WHOLE),
            row(at + 0x34, to + 0x20, &[(0, 3, 0), (5, 1, 6), (6, 3, 7), (29, 2, 29)]),
            row(at + 0x38, to + 0x3C, &[(4, 1, 12)]),
            row(at + 0x38, to + 0x34, &[(9, 1, 12)]),
            row(at + 0x38, to + 0xE0, &[(30, 1, 26)]),
        ]);
        rows.extend((0x3C..0x68).step_by(4).map(|k| row(at + k, to + 0x30, &[])));
        rows.extend((0..16).map(|k| row(at + 0x80 + k * 4, to + 0x98 + k * 4, WHOLE)));
        rows.extend((0xC0..0x100).step_by(4).map(|k| row(at + k, to + 0x30, &[])));
        rows.extend(carrier_rows(&Ways {
            way: BUS_WAYS[u],
            out: at + 0x104,
            into: at + 0x108,
            resets: at + 0x100,
            ints: [at + 0x114, at + 0x110, at + 0x118, at + 0x11C],
            ends: [at + 0x124, at + 0x138],
            ..BUS_WAY
        }));
    }
    rows.extend((0..2).flat_map(sound_rows));
    rows.extend(light_rows());
    for k in 0..8 {
        rows.push(row(COUNTS + 0x60 + k * 4, base::COUNTS + 0x100 + k * 4, WHOLE));
        rows.push(row(COUNTS + 0x90 + k * 4, base::COUNTS + 0x140 + k * 4, WHOLE));
        rows.push(row(PULSES + 0xB0 + k * 4, base::PULSES + PULSE_WAVES + k * 4, WHOLE));
        rows.push(row(PULSES + 0xD0 + k * 4, base::PULSES + PULSE_LIMITS + k * 4, WHOLE));
    }
    for k in 0..4 {
        rows.push(row(COUNTS + 0x80 + k * 4, base::COUNTS + 0x120 + k * 4, WHOLE));
        rows.push(row(PULSES + 0xA0 + k * 4, base::PULSES + PULSE_TOLD + k * 4, &TELLS));
    }
    rows.push(row(COUNTS + 0xB0, base::COUNTS + 0x160, WHOLE));
    rows
}

/// The part for sound, which the ESP32-S2 has once.
pub(super) fn sound_rows(u: usize) -> Vec<Row> {
    let at = SOUNDS[u];
    carrier_rows(&Ways {
        way: SOUND_WAYS[u],
        out: at + 0x30,
        into: at + 0x34,
        resets: at + 0x60,
        reset_bits: &[(0, 1, 0)],
        out_bits: &[(1, 1, 0), (6, 1, 2)],
        ints: [at + 0x0C, at + 0x14, at + 0x10, at + 0x18],
        into_ints: &[(8, 3, 0), (13, 1, 3), (15, 1, 4)],
        out_ints: &[(11, 2, 0), (14, 1, 2), (16, 1, 3)],
        ends: [at + 0x3C, at + 0x38],
    })
}

fn light_rows() -> Vec<Row> {
    let mut rows = Vec::new();
    for k in 0..8 {
        for (at, to) in [(LIGHT, MORE_LIGHT), (LIGHT + 0xA0, base::LIGHT)] {
            let (at, to) = (at + k * 0x14, to + k * 0x14);
            rows.push(row(at, to, &[(0, 5, 0)]));
            rows.push(row(at + 0x0C, to + 0x0C, &[(31, 1, 31)]));
            rows.extend([0x04, 0x08, 0x10].map(|r| row(at + r, to + r, WHOLE)));
        }
    }
    for k in (0..0x20).step_by(4) {
        rows.push(row(LIGHT + 0x140 + k, MORE_LIGHT + 0xA0 + k, WHOLE));
        rows.push(row(LIGHT + 0x160 + k, base::LIGHT + 0xA0 + k, WHOLE));
    }
    for (at, k) in [(0x180, 0x0), (0x184, 0x4), (0x188, 0x8), (0x18C, 0xC)] {
        rows.push(row(LIGHT + at, MORE_LIGHT + 0xC0 + k, &[(0, 4, 0), (8, 8, 4)]));
        rows.push(row(LIGHT + at, base::LIGHT + 0xC0 + k, &[(4, 4, 0), (16, 8, 4)]));
    }
    rows
}

impl Parts {
    /// The clock that most parts have.
    pub(super) fn first_bus(&self) -> f64 {
        if self.model() == Model::S2 {
            return self.s2_bus();
        }
        if self.own(LOW + 0x70) >> 27 & 3 == 1 { 80e6 } else { self.speeds().quartz }
    }

    /// Ticks of a cycle for one of its counters for light. Each has two clocks to choose from.
    pub(super) fn older_light_clock(&self, t: usize) -> f64 {
        let is_quick = self.has(base::LIGHT + (t as u32 / 4) * 0x800 + 0xA0 + (t as u32 % 4) * 8, 25);
        let hz = match (is_quick, t < 4) {
            (false, _) => 1e6,
            (true, true) if self.own(LIGHT + 0x190) & 1 == 0 => self.speeds().own,
            _ => self.first_bus(),
        };
        HZ as f64 / hz
    }

    /// Ways for pulses have 80 MHz or 1 MHz, each by itself.
    pub(super) fn older_pulse_clock(&self, k: usize) -> f64 {
        let is_quick = self.own(PULSES + 0x24 + k as u32 * 8) >> 17 & 1 != 0;
        HZ as f64 / if is_quick { self.first_bus() } else { 1e6 }
    }

    pub(super) fn older_carriers(&mut self) {
        let parts = [carrier::BUS, carrier::BUS + 1, carrier::SOUND, carrier::SOUND + 1];
        for (way, part) in BUS_WAYS.into_iter().chain(SOUND_WAYS).zip(parts) {
            for kind in [0x70, 0xD0] {
                self.set(base::CARRIER + way * 0xC0 + kind + 0x30, part);
            }
        }
    }

    pub(super) fn read_older(&mut self, at: u32) -> Option<u32> {
        let k = at & 0xFFF;
        let part = at & 0xFFFF_F000;
        if part == PULSES && (0x60..0x80).contains(&k) {
            let way = (k - 0x60) as usize / 4;
            let (out, into) = self.pulse_places(way);
            return Some(into | out << 12);
        }
        if SOUNDS.contains(&part) && k == 0xBC {
            let u = usize::from(part == SOUNDS[1]);
            return Some(6 | u32::from(!self.sounds[u].runs()));
        }
        if at & !0x3FF == SENS {
            return Some(match k & 0x3FF {
                // Its sensor for warmth counts in degrees Fahrenheit.
                0x44 => {
                    let found = (self.warmth * 1.8 + 32.0).round().clamp(0.0, 255.0) as u32;
                    self.own(at) & 0x3F_FFFF | found << 22 | 1 << 30
                }
                // Pads that no finger is on. Each swings about 200,000 times a second, which is counted for so long.
                k @ 0x70..=0x80 => {
                    let count = (f64::from(self.own(SENS + 0x58) & 0xFFFF) / 8e6 * 200e3) as u32;
                    let works = self.own(SENS + 0x8C);
                    let is_on = |pad: u32| u32::from(works >> pad & 1 != 0);
                    let first = (k - 0x70) / 2;
                    is_on(first) * count << 16 | is_on(first + 1) * count
                }
                0x84 => self.own(at) & !0x3FF | 1 << 10,
                _ => return None,
            });
        }
        // The first 18 pins as the part that stays on sees them.
        (at == PADS + 0x24).then(|| {
            let levels = self.levels();
            (0..18).fold(0, |all, k| all | ((levels >> LOW_PINS[k].0) as u32 & 1) << (14 + k))
        })
    }

    /// Whether nothing else is to be done with what was written.
    pub(super) fn write_older(&mut self, at: u32, value: u32, now: u64, space: &mut Space) -> bool {
        let k = at & 0xFFF;
        let part = at & 0xFFFF_F000;
        if let Some(u) = BUSES.iter().position(|b| *b == part) {
            if matches!(k, 0x08 | 0x1C) {
                self.set_own(at, value);
                self.older_bus(u, now, space);
                return true;
            }
        } else if let Some(u) = SOUNDS.iter().position(|b| *b == part) {
            if matches!(k, 0x08 | 0x20 | 0x28 | 0x2C | 0xAC | 0xB0 | 0xB4) {
                self.set_own(at, value);
                self.older_sound(u, now, space);
                return true;
            }
        } else if part == LIGHT {
            if k < 0x140 && k % 0x14 == 0x0C {
                self.set_own(at, value);
                let to = if k < 0xA0 { 0x800 } else { 0 };
                let o = k / 0x14 % 8;
                let ramp = value >> 30 & 1
                    | (value >> 10 & 0x3FF) << 1
                    | (value & 0x3FF) << 11
                    | (value >> 20 & 0x3FF) << 21;
                self.write_light(to + 0x104 + o * 0x10, 0, now);
                self.write_light(to + 0x100 + o * 0x10, ramp, now);
                self.write_light(to + 0x180 + o * 4, 1, now);
                self.write_light(to + o * 0x14 + 0x0C, value & 1 << 31, now);
                if to != 0 && value >> 31 != 0 {
                    // The quick ones take new values without being asked.
                    let conf = self.get(MORE_LIGHT + o * 0x14);
                    self.write_light(to + o * 0x14, conf | 1 << 4, now);
                }
                return true;
            }
            if k == 0x190 {
                self.set_own(at, value);
                self.see_light(now);
                return true;
            }
        } else if part == PULSES && (0x20..0x60).contains(&k) {
            // What it starts with and what it forgets is over at once.
            let is_second = k & 4 != 0;
            self.set_own(at, if is_second { value & !(1 | 0b1_1100) } else { value });
            self.older_pulses(((k - 0x20) / 8) as usize, if is_second { value & 0b1_1101 } else { 0 }, now);
            return true;
        } else if part == PULSES && k == 0xF0 {
            self.set_own(at, value);
            (0..8).for_each(|way| self.older_pulses(way, 0, now));
            return true;
        } else if at & !0x3FF == SENS {
            self.write_older_sens(at, k & 0x3FF, value, now);
            return true;
        } else if at & !0x3FF == PADS {
            self.write_older_pads(at, k & 0x3FF, value, now);
            return true;
        }
        false
    }

    /// How the wires of a bus are used, which stands in two registers there.
    fn older_bus(&mut self, u: usize, now: u64, space: &mut Space) {
        let (ctrl, user) = (self.own(BUSES[u] + 0x08), self.own(BUSES[u] + 0x1C));
        let into = |from: u32, pairs: &[(u32, u32)]| {
            pairs.iter().fold(0, |all, (bit, to)| all | (from >> bit & 1) << to)
        };
        // Some bits say that addresses go over more than one wire, too.
        let ctrl = into(ctrl, &[(14, 14), (20, 15), (23, 5), (23, 14), (24, 6), (24, 15), (25, 23), (26, 25)])
            | into(user, &[(14, 5), (15, 6)]);
        let same = user & 0xFB00_0001;
        let user = same
            | into(user, &[(4, 6), (5, 7), (7, 9), (12, 12), (13, 13), (14, 12), (15, 13), (16, 17), (24, 24), (25, 25)]);
        self.write_bus(u, 0x08, ctrl, now, space);
        self.write_bus(u, 0x10, user, now, space);
    }

    fn older_pulses(&mut self, way: usize, does: u32, now: u64) {
        let at = PULSES + 0x20 + way as u32 * 8;
        let wraps = self.own(PULSES + 0xF0) >> 1 & 1;
        self.pulses_as_older(way, [self.own(at), self.own(at + 4)], does, wraps, 0, now);
    }

    /// Settings of a way for pulses in the older form, and what else to say to one that sends.
    pub(super) fn pulses_as_older(&mut self, way: usize, set: [u32; 2], does: u32, wraps: u32, more: u32, now: u64) {
        let [first, second] = set;
        let size = first >> 24 & 15;
        let out = more
            | does & 1
            | (does >> 3 & 1) << 1
            | (second >> 6 & 1) << 3
            | wraps << 4
            | (second >> 18 & 3) << 5
            | (first & 0xFF) << 8
            | size << 16
            | (first >> 28 & 3) << 21;
        let into = [first & 0xFF | (first >> 8 & 0x7FFF) << 8 | size << 24, second >> 1 & 1 | (does >> 2 & 1) << 1];
        for (k, value) in into.into_iter().enumerate() {
            self.write_pulses(PULSE_INTO + way as u32 * 8 + k as u32 * 4, value, now);
        }
        self.write_pulses(PULSE_OUT + way as u32 * 4, out, now);
    }

    /// How sound goes out, as the ESP32-C6 has it.
    fn older_sound(&mut self, u: usize, now: u64, space: &mut Space) {
        let own = |k: u32| self.own(SOUNDS[u] + k);
        let (conf, rate, shape) = (own(0x08), own(0xB0), own(0x2C));
        let bits = (rate >> 12 & 63).clamp(8, 32);
        let is = |bit: u32| conf >> bit & 1 != 0;
        // One number for both sides, or one side only.
        let is_single = own(0x20) >> 13 & 1 != 0;
        let single = own(0x28);
        let is_same = !matches!(shape & 7, 3 | 4);
        let slots = if is_single { if shape & 7 == 4 { 2 } else { 1 } } else { 3 };
        let does = u32::from(is(4) && own(0xB4) & 1 == 0 && own(0xA8) >> 5 & 1 == 0) << 2
            | u32::from(is(6)) << 3
            | u32::from(is_single) << 5
            | u32::from(is_same) << 6
            | 1 << 15
            | u32::from(is(8)) << 17;
        let form = bits - 1 | (rate & 63).max(1).wrapping_sub(1) << 7 | (bits - 1) << 13 | (bits - 1) << 24;
        self.write_sound(u, 0x2C, form | u32::from(is(10)) << 29, now, space);
        self.write_sound(u, 0x54, slots | 1 << 16 | 1 << 20, now, space);
        self.write_sound(u, 0x68, single, now, space);
        self.write_sound(u, 0x24, does, now, space);
    }

    /// Ticks of the clock for sound.
    pub(super) fn older_sound_clock(&self, u: usize) -> f64 {
        let conf = self.own(SOUNDS[u] + 0xAC);
        let (whole, b, a) = (f64::from((conf & 0xFF).max(2)), f64::from(conf >> 8 & 63), f64::from(conf >> 14 & 63));
        HZ as f64 / 160e6 * (whole + if a > 0.0 { b / a } else { 0.0 })
    }

    /// In which halves of a word two short numbers stand. For one side alone the later one goes first.
    pub(super) fn older_sound_turns(&self, u: usize) -> bool {
        let is_single = self.own(SOUNDS[u] + 0x20) >> 13 & 1 != 0;
        is_single || self.own(SOUNDS[u] + 0x08) >> 16 & 1 == 0
    }

    fn write_older_sens(&mut self, at: u32, k: u32, value: u32, now: u64) {
        let (is_second, ranges, width) = match k {
            0x54 => (false, 0x34, 0),
            0x94 => (true, 0x38, 2),
            _ => {
                self.set_own(at, value);
                if matches!(k, 0x98 | 0x9C) {
                    self.see_pins(now);
                }
                return;
            }
        };
        let was = self.own(at);
        let starts = value >> 17 & 1 != 0 && was >> 17 & 1 == 0;
        let found = if starts { 0 } else { was & 0x1_FFFF };
        self.set_own(at, value & !0x1_FFFF | found);
        if starts {
            let channel = (value >> 19 & 0xFFF).trailing_zeros().min(9);
            let range = self.own(SENS + ranges) >> (channel * 2) & 3;
            self.volts.is_second = is_second;
            self.volts.less = 3 - (self.own(SENS + 0x2C) >> width & 3);
            self.ask(channel as u8, range as u8, false);
            self.set_due(due::VOLTS, now + HZ / 50_000);
        }
    }

    pub(super) fn older_measured(&mut self, found: u32, is_second: bool) {
        let at = SENS + if is_second { 0x94 } else { 0x54 };
        self.set_own(at, self.own(at) & !0x1_FFFF | found >> self.volts.less | 1 << 16);
    }

    fn write_older_pads(&mut self, at: u32, k: u32, value: u32, now: u64) {
        // Written as they are, or only the ones that stand in the value set or cleared.
        let (to, set) = match k {
            0x04 | 0x10 | 0x1C => (at - 4, Some(true)),
            0x08 | 0x14 | 0x20 => (at - 8, Some(false)),
            0x24 => return,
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

    /// What the part that stays on does with one of its pins, if the program gave it to that: whether it drives it, the
    /// level, whether only a low one, and what pulls, as the usual register has it.
    pub(super) fn older_low_pin(&self, pin: u32) -> Option<(bool, bool, bool, u32)> {
        let (k, pad) = low_pad(pin)?;
        let conf = self.own(PADS + pad.at);
        if conf >> pad.chosen & 1 == 0 {
            return None;
        }
        let bit = |at: u32| self.own(PADS + at) >> (14 + k) & 1 != 0;
        let is_open = self.own(PADS + 0x28 + k * 4) >> 2 & 1 != 0;
        Some((bit(0x0C) && pad.pulls != 0, bit(0), is_open, self.older_pull(pin) | (conf >> pad.hears & 1) << 9))
    }

    /// What pulls at one of the pins that stay on. Their own registers decide that, also while the program has them.
    pub(super) fn older_pull(&self, pin: u32) -> u32 {
        match low_pad(pin) {
            Some((_, pad)) if pad.pulls != 0 => {
                let conf = self.own(PADS + pad.at);
                (conf >> (pad.pulls + 1) & 1) << 7 | (conf >> pad.pulls & 1) << 8
            }
            _ => 0,
        }
    }

    /// Whether a pin stays as it is, whatever the program does.
    pub(super) fn older_holds(&self, pin: u32) -> bool {
        let bit = |at: u32, bit: u32| self.own(PADS + at) >> bit & 1 != 0;
        match pin {
            // The ones that don't stay on, by the bits of a register for all of them.
            1 => bit(0x74, 1),
            3 => bit(0x74, 0),
            5 => bit(0x74, 8),
            6..=11 => bit(0x74, pin - 4),
            16..=19 => bit(0x74, pin - 7),
            21..=23 => bit(0x74, pin - 7),
            25 | 26 => bit(0x84 + (pin - 25) * 4, 29),
            32 => bit(0x8C, 24),
            33 => bit(0x8C, 29),
            _ => low_pad(pin).is_some_and(|(_, pad)| pad.at >= 0x94 && bit(pad.at, 31)),
        }
    }

    pub(super) fn is_low_pin(&self, pin: u32) -> bool {
        low_pad(pin).is_some()
    }

    /// What one of the two outputs for voltages gives, if it is on, in parts of 255 of the supply.
    pub(super) fn older_voltage(&self, pin: u32) -> Option<u8> {
        let k = pin.checked_sub(25).filter(|k| *k < 2)?;
        let pad = self.own(PADS + 0x84 + k * 4);
        (pad >> 18 & 1 != 0 && pad >> 10 & 1 != 0).then_some((pad >> 19) as u8)
    }

    /// The pins that may wake it by their level: a single one, and any of some.
    pub(super) fn older_pins_wake(&self) -> u32 {
        let conf = self.own(LOW + 0x60);
        let one = self.own(PADS + 0xBC) >> 27;
        let is_one = LOW_PINS.get(one as usize).is_some_and(|p| {
            self.levels() >> p.0 & 1 == u64::from(conf >> 30 & 1)
        });
        let (chosen, high) = self.older_chosen();
        // The two ways to ask: any of them is high, or all of them are low.
        let is_any = if conf >> 31 != 0 { high != 0 } else { chosen != 0 && high == 0 };
        u32::from(is_one) | u32::from(is_any) << 1
    }

    fn older_chosen(&self) -> (u32, u32) {
        let chosen = self.own(LOW + 0xCC) & 0x3_FFFF;
        let levels = self.levels();
        let high = (0..18).filter(|k| levels >> LOW_PINS[*k].0 & 1 != 0).fold(0, |all, k| all | 1 << k);
        (chosen, chosen & high)
    }

    pub(super) fn older_woke(&mut self, is_by_pins: bool) {
        let (chosen, high) = self.older_chosen();
        let found = match (is_by_pins, self.own(LOW + 0x60) >> 31 != 0) {
            (false, _) => 0,
            (true, true) => high,
            (true, false) => chosen,
        };
        self.set_own(LOW + 0xD0, found);
    }
}

/// One of the 18 pins that stay on: its number, and in which register which bits say that it belongs to the part that
/// stays on, that it hears, and that it is pulled up (one further: down).
#[derive(Clone, Copy)]
struct Pad(u32, u32, u32, u32, u32);

struct Place {
    at: u32,
    chosen: u32,
    hears: u32,
    pulls: u32,
}

const LOW_PINS: [Pad; 18] = [
    Pad(36, 0x7C, 27, 19, 0),
    Pad(37, 0x7C, 26, 14, 0),
    Pad(38, 0x7C, 25, 9, 0),
    Pad(39, 0x7C, 24, 4, 0),
    Pad(34, 0x80, 29, 23, 0),
    Pad(35, 0x80, 28, 18, 0),
    Pad(25, 0x84, 17, 11, 27),
    Pad(26, 0x88, 17, 11, 27),
    Pad(33, 0x8C, 18, 11, 27),
    Pad(32, 0x8C, 17, 5, 22),
    Pad(4, 0x94, 19, 13, 27),
    Pad(0, 0x98, 19, 13, 27),
    Pad(2, 0x9C, 19, 13, 27),
    Pad(15, 0xA0, 19, 13, 27),
    Pad(13, 0xA4, 19, 13, 27),
    Pad(12, 0xA8, 19, 13, 27),
    Pad(14, 0xAC, 19, 13, 27),
    Pad(27, 0xB0, 19, 13, 27),
];

fn low_pad(pin: u32) -> Option<(u32, Place)> {
    let k = LOW_PINS.iter().position(|p| p.0 == pin)?;
    let Pad(_, at, chosen, hears, pulls) = LOW_PINS[k];
    Some((k as u32, Place { at, chosen, hears, pulls }))
}

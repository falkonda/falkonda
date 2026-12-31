//! The converter that measures voltages at GPIO0 to GPIO6, in the ESP32-C3 at GPIO0 to GPIO5, and the sensor for the temperature of the chip.
//! It is a typical one, whose errors are those that Espressif gives for all of them, so that a program that
//! corrects them finds the real voltage.

use super::super::model::Model;
use super::{Parts, base, carrier, due, source};
use crate::esp::space::Space;
use crate::{Reference, Source, Stop};

/// For each range the voltage in millivolts that gives a number. Those stand in every chip.
const MARKS: [(f64, f64); 4] =
    [(750.0, 2850.0), (1000.0, 2850.0), (1500.0, 2900.0), (2800.0, 2850.0)];
/// How far off the straight line is in the two large ranges, by powers of the voltage. The figures are
/// from Espressif's ESP-IDF (Apache-2.0).
const ERRORS: [[f64; 5]; 4] = [
    [0.0; 5],
    [0.0; 5],
    [-1.221_786_476_438_877_5, -1.954_123_107_752e-4, 6.409_679_727e-7, 0.0, 0.0],
    [-0.391_591_043_704_244_5, -3.153_647_085_756_4e-3, 1.249_387_301_4e-6, 0.0, 0.0],
];
/// The same for the ESP32-C3.
const MARKS_C3: [(f64, f64); 4] = [(400.0, 2000.0), (550.0, 2000.0), (750.0, 2000.0), (1370.0, 2000.0)];
const ERRORS_C3: [[f64; 5]; 4] = [
    [-0.225_966_470_500_043, -7.265_418_501_948e-4, 1.094_104_026_81e-5, 0.0, 0.0],
    [0.422_962_339_260_051_6, -7.315_274_909_03e-5, 8.816_656_252_1e-6, 0.0, 0.0],
    [-1.017_859_239_236_435, -9.715_926_529_915_3e-3, 1.497_940_280_38e-5, 0.0, 0.0],
    [
        -1.491_226_277_285_045_3,
        -2.285_499_755_640_99e-2,
        3.563_919_357_17e-5,
        -1.799_645_82e-8,
        4.204_6e-12,
    ],
];
/// And for the ESP32-H2.
const MARKS_H2: [(f64, f64); 4] =
    [(750.0, 2900.0), (1000.0, 2900.0), (1500.0, 2970.0), (2800.0, 2900.0)];
const ERRORS_H2: [[f64; 5]; 4] = [
    [-0.508_199_176_065_888_8, 7.858_995_318_513e-7, 0.0, 0.0, 0.0],
    [-0.835_923_081_890_127_7, 9.025_419_089_179e-7, 0.0, 0.0, 0.0],
    [-1.165_668_771_581_976, 8.294_679_249_061e-7, 0.0, 0.0, 0.0],
    [-0.363_732_962_867_727_3, -1.960_725_973_893_5e-5, 7.871_689_227e-7, 0.0, 0.0],
];

/// And for the ESP32-S3, whose two converters differ a little.
const MARKS_S3: [(f64, f64); 4] = [(850.0, 3664.0), (850.0, 2784.0), (850.0, 1990.0), (850.0, 1080.0)];
const ERRORS_S3: [[[f64; 5]; 4]; 2] = [
    [
        [-2.785_653_141_953_834_4, -5.087_154_056_952_8e-3, 9.798_249_589e-6, 0.0, 0.0],
        [-2.983_102_291_502_869_5, -4.939_318_586_880_6e-3, 1.013_794_305_48e-5, 0.0, 0.0],
        [-2.328_554_574_629_641_7, -1.476_401_810_474_14e-2, 2.083_855_253_14e-5, 0.0, 0.0],
        [
            -0.644_403_418_269_478,
            -6.443_348_886_475_36e-2,
            1.297_891_447_611e-4,
            -7.076_971_8e-8,
            1.351_5e-11,
        ],
    ],
    [
        [-2.566_865_165_432_892_7, 1.353_548_869_615e-4, 3.661_526_518_9e-6, 0.0, 0.0],
        [-2.369_018_469_029_840_4, -6.631_989_422_618_5e-3, 1.189_649_959_59e-5, 0.0, 0.0],
        [-0.945_249_939_702_061_7, -2.009_967_739_543_87e-2, 2.590_114_679_56e-5, 0.0, 0.0],
        [
            1.224_771_976_433_692_4,
            -7.557_179_049_434_62e-2,
            1.478_791_187_119e-4,
            -7.967_252_8e-8,
            1.503_8e-11,
        ],
    ],
];

fn marks(model: Model) -> &'static [(f64, f64); 4] {
    match model {
        // The first one has lines of its own.
        Model::S3 | Model::S2 | Model::First => &MARKS_S3,
        Model::C6 => &MARKS,
        Model::C3 => &MARKS_C3,
        Model::H2 => &MARKS_H2,
    }
}

/// The inputs of the second converter come behind those of the first one.
const SECOND: u8 = 10;

/// The voltage that the answers are given as parts of.
pub const FULL: f64 = 1.1;

const INTS: u32 = base::VOLTS + 0x40;
const DONE: u32 = 1 << 31;

#[derive(Clone, Copy, Debug, Default)]
pub struct Volts {
    /// The channel and the range that are measured now, and whether it is one of a row.
    asks: Option<(u8, u8, bool)>,
    /// The second converter of a chip that has two is asked, and which one is next if both are.
    pub(super) is_second: bool,
    found: u32,
    /// The place in the pattern, and how many have been measured since the last message ended.
    pub(super) step: u32,
    count: u32,
    next: f64,
    smooth: [Option<f64>; 2],
    /// Bits that the first ESP32 was asked to leave out.
    pub(super) less: u32,
}


fn error(model: Model, is_second: bool, range: usize, line: f64) -> f64 {
    let all = match model {
        Model::S3 | Model::S2 | Model::First => &ERRORS_S3[usize::from(is_second)],
        Model::C6 => &ERRORS,
        Model::C3 => &ERRORS_C3,
        Model::H2 => &ERRORS_H2,
    };
    all[range].iter().rev().fold(0.0, |sum, e| sum * line + e)
}

/// The first ESP32 bends its line only in the largest range, from this number on, where the voltage is given every 64. All
/// figures are for a reference of 1.1 V, the typical one: between two tables of Espressif's, for 1.0 V and 1.2 V.
const BENT_FROM: f64 = 2880.0;
const LINES_FIRST: [[(f64, f64); 4]; 2] = [
    [(57_431.0, 75.0), (76_236.0, 78.0), (105_481.0, 107.0), (196_602.0, 142.0)],
    [(57_236.0, 63.0), (76_175.0, 66.0), (105_678.0, 89.0), (197_170.0, 128.0)],
];
const BENT_FIRST: [[u16; 20]; 4] = [
    [
        2240, 2297, 2352, 2405, 2457, 2512, 2564, 2616, 2664, 2709, 2754, 2795, 2832, 2868, 2903, 2937, 2969, 3000,
        3030, 3060,
    ],
    [
        2667, 2706, 2745, 2780, 2813, 2844, 2873, 2901, 2928, 2956, 2982, 3006, 3032, 3059, 3084, 3110, 3135, 3160,
        3184, 3209,
    ],
    [
        2238, 2293, 2347, 2399, 2451, 2507, 2561, 2613, 2662, 2710, 2754, 2792, 2831, 2869, 2904, 2937, 2968, 2999,
        3029, 3059,
    ],
    [
        2657, 2698, 2738, 2774, 2807, 2838, 2867, 2894, 2921, 2946, 2971, 2996, 3020, 3043, 3067, 3092, 3116, 3139,
        3162, 3185,
    ],
];

/// The millivolts that Espressif's own correction makes of a number of the first ESP32.
fn first_millivolts(is_second: bool, range: usize, raw: f64) -> f64 {
    let (slope, from) = LINES_FIRST[usize::from(is_second)][range];
    let line = raw * slope * 1100.0 / 4096.0 / 65_536.0 + from;
    if range < 3 || raw < BENT_FROM {
        return line;
    }
    let k = (((raw - BENT_FROM) / 64.0) as usize).min(18);
    let part = (raw - BENT_FROM) / 64.0 - k as f64;
    let tables = &BENT_FIRST[usize::from(is_second) * 2..][..2];
    let at = |k: usize| f64::from(tables[0][k] + tables[1][k]) / 2.0;
    let bent = at(k) + (at(k + 1) - at(k)) * part;
    // It goes over from one to the other.
    if k == 0 { line + (bent - line) * part } else { bent }
}

/// The ESP32-S2 has 13 bits. The factory measures each at a low voltage and at a high one, and these are the numbers of a
/// typical one there, from Espressif's ESP-IDF (Apache-2.0).
const S2_LOW: f64 = 250.0;
const S2_TOPS: [f64; 4] = [600.0, 800.0, 1000.0, 2000.0];
const S2_LINES: [[(f64, f64); 4]; 2] = [
    [(2231.0, 5775.0), (1643.0, 5693.0), (1290.0, 5723.0), (701.0, 6209.0)],
    [(2305.0, 5817.0), (1693.0, 5703.0), (1343.0, 5731.0), (723.0, 6157.0)],
];

/// The number that a typical chip gives.
fn number(model: Model, is_second: bool, millivolts: f64, range: u8) -> u32 {
    let r = usize::from(range & 3);
    if model == Model::First {
        let (mut low, mut high) = (0.0, 4095.0);
        for _ in 0..20 {
            let middle = (low + high) / 2.0;
            if first_millivolts(is_second, r, middle) < millivolts { low = middle } else { high = middle }
        }
        return f64::round(low) as u32;
    }
    if model == Model::S2 {
        let ((low, high), (_, top)) = (S2_LINES[usize::from(is_second)][r], (0, S2_TOPS[r]));
        let slope = (high - low) / (top - S2_LOW);
        return (low + (millivolts - S2_LOW) * slope).round().clamp(0.0, 8191.0) as u32;
    }
    let (mark, digits) = marks(model)[r];
    let mut line = millivolts;
    for _ in 0..12 {
        line = millivolts + error(model, is_second, r, line);
    }
    (line * digits / mark).round().clamp(0.0, 4095.0) as u32
}

impl Parts {
    /// Ticks of a cycle of its clock.
    fn volts_clock(&self) -> f64 {
        let s = self.speeds();
        self.clock(0x84, [s.quartz, s.light, s.own, s.quartz], true)
    }

    pub(super) fn write_volts(&mut self, k: u32, value: u32, now: u64) {
        let at = base::VOLTS + k;
        let old = self.get(at);
        match k {
            0x40 => self.set(at, value),
            0x44 => self.set(INTS + 4, self.get(INTS + 4) & !value),
            0x4C => self.set(INTS + 4, self.get(INTS + 4) & !value),
            0x48 | 0x2C | 0x30 => {}
            _ => self.set(at, value),
        }
        match k {
            0x00 if value >> 23 & 1 != 0 => self.volts.step = 0,
            0x04 => {
                let is_on = value >> 24 & 1 != 0;
                if is_on && old >> 24 & 1 == 0 {
                    self.volts.next = now as f64 + self.row_step();
                    self.set_due(due::VOLTS, self.volts.next as u64);
                } else if !is_on && self.volts.asks.is_none_or(|a| a.2) {
                    self.volts.asks = None;
                    self.set_due(due::VOLTS, u64::MAX);
                }
            }
            0x20 => {
                if value >> 29 & 1 != 0 && old >> 29 & 1 == 0 && value >> 31 != 0 {
                    let (range, channel) = (value >> 23 & 3, value >> 25 & 15);
                    self.ask(channel as u8, range as u8, false);
                    // Waking takes most of it, then a cycle for each bit.
                    let wait = self.bits(base::VOLTS + 0x0C, 0, 8) + 2 + 13;
                    let ends = now + (f64::from(wait) * self.volts_clock()) as u64;
                    self.set_due(due::VOLTS, ends);
                }
            }
            0x28 if value >> 31 != 0 => self.volts.smooth = [None; 2],
            0x50 if value >> 30 & 1 != 0 => (self.volts.count, self.volts.step) = (0, 0),
            _ => {}
        }
        self.tell_volts();
    }

    /// Ticks from one of a row to the next.
    fn row_step(&self) -> f64 {
        let target = self.bits(base::VOLTS + 0x04, 12, 12).max(1);
        f64::from(target) * 2.0 * self.volts_clock()
    }

    pub(super) fn ask(&mut self, channel: u8, range: u8, is_row: bool) {
        self.volts.asks = Some((channel, range, is_row));
        let first = if self.volts.is_second { SECOND } else { 0 };
        let most = match self.model() {
            Model::S3 | Model::S2 => SECOND - 1,
            Model::First if self.volts.is_second => SECOND - 1,
            _ => 7,
        };
        self.stop = Some(Stop::Sample(Source::Pin(first + channel.min(most)), Reference::Band));
        self.is_urgent = true;
    }

    /// The voltage at the pin that was asked for, as a part of [`FULL`].
    pub fn give(&mut self, part: f64, now: u64, space: &mut Space) {
        let Some((channel, range, is_row)) = self.volts.asks else { return };
        self.volts.found = number(self.model(), self.volts.is_second, part * FULL * 1000.0, range);
        if is_row {
            self.volts.asks = None;
            self.row_goes_on(channel, now, space);
        }
    }

    pub(super) fn volts_move(&mut self, now: u64) {
        if let Some((_, _, false)) = self.volts.asks {
            self.volts.asks = None;
            if self.model().is_like_s3() {
                let second = self.volts.is_second;
                return self.s3_measured(self.volts.found, second);
            }
            if self.model() == Model::First {
                let second = self.volts.is_second;
                return self.older_measured(self.volts.found, second);
            }
            self.set(base::VOLTS + 0x2C, self.volts.found);
            self.set(INTS + 4, self.get(INTS + 4) | DONE);
            self.tell_volts();
        }
        if !self.has(base::VOLTS + 0x04, 24) {
            return;
        }
        if self.model().is_like_s3() {
            let (channel, range) = self.s3_next();
            self.ask(channel, range, true);
        } else {
            // The next of the row: 6 bits in the table, four to a register, from the top down.
            let k = self.volts.step;
            let row = self.get(base::VOLTS + 0x18 + k / 4 * 4) >> (18 - k % 4 * 6) & 63;
            self.volts.step = if k >= self.bits(base::VOLTS, 15, 3) { 0 } else { k + 1 };
            self.ask((row >> 2 & 7) as u8, (row & 3) as u8, true);
        }
        self.volts.next += self.row_step();
        if self.volts.next < now as f64 {
            self.volts.next = now as f64 + self.row_step();
        }
        self.set_due(due::VOLTS, self.volts.next as u64);
    }

    fn row_goes_on(&mut self, channel: u8, now: u64, space: &mut Space) {
        let mut found = self.volts.found;
        // The ESP32-S3 has room for 16 channels, and says which of its two converters it was.
        let is_wide = self.model().is_like_s3();
        let second = u32::from(self.volts.is_second);
        let name = if is_wide { (second + 1) << 3 | u32::from(channel & 7) } else { 8 | u32::from(channel) };
        for (k, (which, by)) in [(22, 29), (18, 26)].into_iter().enumerate() {
            let power = self.bits(base::VOLTS + 0x08, by, 3);
            if self.bits(base::VOLTS + 0x28, which, 4) == name & 15 && power > 0 {
                let new = f64::from(found);
                let old = self.volts.smooth[k].unwrap_or(new);
                let smooth = old + (new - old) / f64::from(1 << power.min(6));
                self.volts.smooth[k] = Some(smooth);
                found = smooth as u32;
            }
        }
        for (k, is_on, low, high) in [(0, 31, 27, 29), (1, 30, 26, 28)] {
            let limits = self.get(base::VOLTS + 0x34 + k * 4);
            if self.has(base::VOLTS + 0x3C, is_on) && limits & 31 == u32::from(channel) | second << 4 {
                let bits = u32::from(found > limits >> 5 & 0x1FFF) << high
                    | u32::from(found < limits >> 18 & 0x1FFF) << low;
                self.set(INTS + 4, self.get(INTS + 4) | bits);
            }
        }
        self.tell_volts();
        if self.has(base::VOLTS + 0x50, 31) {
            self.volts.count += 1;
            let is_end = self.volts.count >= self.bits(base::VOLTS + 0x50, 0, 16);
            if is_end {
                self.volts.count = 0;
            }
            if self.model() == Model::S2 {
                // Two bytes each: 12 bits and the channel, or 11 with the converter too.
                let word = if self.has_both_volts() {
                    found >> 2 | u32::from(channel) << 11 | second << 15
                } else {
                    found >> 1 | u32::from(channel) << 12
                };
                self.deliver(carrier::VOLTS, &(word as u16).to_le_bytes(), is_end, space);
                return;
            }
            let word = found | u32::from(channel) << 13 | second << 17;
            self.deliver(carrier::VOLTS, &word.to_le_bytes(), is_end, space);
        }
        let _ = now;
    }

    fn tell_volts(&mut self) {
        let told = self.get(INTS) & self.get(INTS + 4);
        self.raise(source::VOLTS, told != 0);
    }

    pub(super) fn read_volts(&self, k: u32) -> u32 {
        match k {
            0x48 => self.get(INTS) & self.get(INTS + 4),
            0x58 => self.get(base::VOLTS + k) & !0xFF | self.warmth_number(),
            _ => self.get(base::VOLTS + k),
        }
    }

    /// What the sensor for the temperature says.
    pub(super) fn warmth_number(&self) -> u32 {
                // 0.4386 °C for each step, and the range moves it.
                let ranges = [(5, -2.0), (7, -1.0), (15, 0.0), (11, 1.0), (10, 2.0)];
                let chosen = self.analog.iter().find(|a| a.0 == 0x69 && a.1 == 0x6);
                let chosen = chosen.map_or(15, |a| a.2 & 15);
                let by = ranges.iter().find(|r| r.0 == chosen).map_or(0.0, |r| r.1);
                let out = (self.warmth + 20.52 + 27.88 * by) / 0.4386;
                out.round().clamp(0.0, 255.0) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Espressif's own correction makes of a number.
    fn corrected(model: Model, second: bool, raw: u32, range: usize) -> f64 {
        let marks = marks(model);
        let line = f64::from(raw) * marks[range].0 / marks[range].1;
        line - error(model, second, range, line)
    }

    #[test]
    fn a_program_that_corrects_finds_the_voltage() {
        let all = [(Model::C6, false), (Model::C3, false), (Model::H2, false), (Model::S3, false), (Model::S3, true)];
        for ((model, second), range) in all.into_iter().flat_map(|m| (0..4u8).map(move |r| (m, r))) {
            for part in 1..10 {
                // As far as the sheets say that it can be used.
                let most = match model {
                    Model::C3 => [750.0, 1050.0, 1300.0, 2500.0],
                    Model::S3 => [900.0, 1200.0, 1700.0, 3000.0],
                    _ => [1000.0, 1300.0, 1900.0, 3300.0],
                };
                let millivolts = f64::from(part) * most[usize::from(range)] / 10.0;
                let found = corrected(model, second, number(model, second, millivolts, range), range.into());
                assert!((found - millivolts).abs() < 1.0, "{millivolts} mV became {found}");
            }
        }
    }
}

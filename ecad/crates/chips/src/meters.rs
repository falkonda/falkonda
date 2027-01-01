//! More chips that measure voltages of the board: meters of current and supply, fuel gauges, and
//! converters on I²C and SPI.
//!
//! No data sheet of these was read for this file. The registers are those that the usual programs for
//! them use, compared with the drivers of Linux 7.4 (`checked.txt` of `ecad-bench` says which), and errors are the usual size of their kind.

use ecad_say::word;
use crate::air::warmth;
use crate::cards::{DIE, Die, Kind, Regs, World, card, whole};
use crate::noise::Noise;
use crate::sensors::WORDS;
use crate::slave::{Slave, on};
use crate::{Act, Bus, Change, Drive, Feel, Model, PLAIN, Swaps, Talks};
use std::collections::VecDeque;

const USUAL: &str = word!("its usual error, and its alarms are missing");

pub const MODELS: &[Model] = &[
    Model {
        names: &["INA3221"],
        pins: &["SDA", "SCL", "A0", "IN+1|IN1+|IN_1_P|VIN1+", "IN-1|IN1-|IN_1_N|VIN1-", "IN+2|IN2+|IN_2_P|VIN2+",
            "IN-2|IN2-|IN_2_N|VIN2-", "IN+3|IN3+|IN_3_P|VIN3+", "IN-3|IN3-|IN_3_N|VIN3-"],
        numbers: &[(16, &[7, 6, 5, 12, 11, 15, 14, 2, 1]), (17, &[7, 6, 5, 12, 11, 15, 14, 2, 1])],
        listens: &[1, 2, 3, 4, 5, 6, 7, 8],
        least: 2.7,
        lacks: USUAL,
        make: |name| card(&INA3221, name),
        ..PLAIN
    },
    Model {
        names: &["INA228", "INA237", "INA238"],
        pins: &["SDA", "SCL", "A0", "A1", "IN+|VIN+|INP", "IN-|VIN-|INN", "VBUS|BUS"],
        numbers: &[(10, &[4, 5, 2, 1, 10, 9, 8])],
        listens: &[1, 2, 3, 4, 5, 6],
        least: 2.7,
        lacks: USUAL,
        make: |name| card(&INA228, name),
        ..PLAIN
    },
    Model {
        names: &["LTC2990"],
        pins: &["SDA", "SCL", "ADR0", "ADR1", "V1", "V2", "V3", "V4"],
        numbers: &[(10, &[6, 7, 8, 9, 1, 2, 3, 4])],
        listens: &[1, 2, 3, 4, 5, 6, 7],
        least: 2.9,
        lacks: word!("its usual error, and what is measured at its diodes is a temperature that is set"),
        make: |name| card(&LTC2990, name),
        ..PLAIN
    },
    Model {
        names: &["LTC2991"],
        pins: &["SDA", "SCL", "ADR0", "ADR1", "ADR2", "V1", "V2", "V3", "V4", "V5", "V6", "V7", "V8"],
        listens: &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        least: 2.9,
        lacks: word!("its usual error, its pin for pulses is missing, and what is measured at its diodes is a temperature that is set"),
        make: |name| card(&LTC2991, name),
        ..PLAIN
    },
    Model {
        names: &["MAX9611", "MAX9612"],
        pins: &["SDA", "SCL", "A0", "A1", "RS+", "RS-", "OUT", "SET"],
        numbers: &[(10, &[7, 6, 9, 8, 2, 3, 1, 4])],
        listens: &[1, 2, 3, 4, 5, 7],
        least: 2.7,
        lacks: word!("its usual error, and its amplifier or comparator at OUT is missing"),
        make: |name| card(&MAX9611, name),
        ..PLAIN
    },
    Model {
        names: &["MAX17048", "MAX17043", "MAX17049", "MAX17044", "MAX17058"],
        numbers: &[(8, &[7, 8]), (9, &[7, 8])],
        least: 2.5,
        lacks: word!("it tells how full a usual lithium cell is by its voltage alone, and its alarm is missing"),
        make: |name| card(&GAUGE, name),
        ..PLAIN
    },
    Model {
        names: &["MAX17047", "MAX17050"],
        numbers: &[(10, &[4, 3]), (11, &[4, 3])],
        least: 2.5,
        lacks: word!("it tells how full a usual lithium cell is by its voltage alone, and measures no current"),
        make: |name| card(&BIG_GAUGE, name),
        ..PLAIN
    },
    Model {
        names: &["MCP3421", "MCP3422", "MCP3423", "MCP3424", "MCP3425", "MCP3426", "MCP3427", "MCP3428"],
        pins: &["SDA", "SCL", "CH1+|VIN+", "CH1-|VIN-", "CH2+", "CH2-", "CH3+", "CH3-", "CH4+", "CH4-", "ADR0|A0", "ADR1|A1"],
        numbers: &[
            (6, &[4, 3, 1, 6, 0, 0, 0, 0, 0, 0, 0, 0]),
            (8, &[5, 6, 1, 2, 7, 8, 0, 0, 0, 0, 0, 0]),
            (10, &[7, 8, 1, 2, 4, 5, 0, 0, 0, 0, 9, 10]),
            (14, &[7, 8, 1, 2, 3, 4, 11, 12, 13, 14, 9, 10]),
        ],
        listens: &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        least: 2.7,
        lacks: word!("its usual error"),
        make: |name| on(Slow::new(name)),
        ..PLAIN
    },
    Model {
        names: &["ADS7828", "ADS7830"],
        pins: &["SDA", "SCL", "A0", "A1", "CH0", "CH1", "CH2", "CH3", "CH4", "CH5", "CH6", "CH7", "COM", "REFIN/REFOUT|REF|REFIN"],
        numbers: &[(16, &[15, 14, 12, 13, 1, 2, 3, 4, 5, 6, 7, 8, 11, 10])],
        listens: &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
        least: 2.7,
        lacks: word!("its usual error, and its own reference can't be seen at its pin"),
        make: |name| on(Eight::new(name)),
        ..PLAIN
    },
    Model {
        names: &["MCP3221"],
        pins: &["SDA", "SCL", "AIN"],
        numbers: &[(5, &[4, 5, 3])],
        listens: &[1, 2],
        least: 2.7,
        lacks: word!("its usual error"),
        make: |name| on(Eight::new(name)),
        ..PLAIN
    },
    Model {
        names: &["MCP3201"],
        pins: &["CLK", "CS/SHDN|CS", "DOUT", "IN+", "IN-", "VREF"],
        numbers: &[(8, &[7, 5, 6, 2, 3, 1])],
        listens: &[0, 1, 3, 4, 5],
        least: 2.7,
        lacks: word!("its usual error"),
        make: |_| told(&MCP3201),
        ..STREAMS
    },
    Model {
        names: &["ADS7886", "ADS7887", "ADS7888", "ADS7866", "ADS7867", "ADS7868"],
        pins: &["SCLK", "CS", "SDO", "VIN"],
        numbers: &[(6, &[4, 6, 5, 3])],
        listens: &[0, 1, 3],
        lacks: word!("its usual error"),
        make: |name| match () {
            () if name.contains("7887") || name.contains("7867") => told(&ADS7887),
            () if name.contains("7888") || name.contains("7868") => told(&ADS7888),
            () => told(&ADS7886),
        },
        ..STREAMS
    },
    Model {
        names: &["MAX31855"],
        pins: &["SCK", "CS", "SO", "T+", "T-"],
        numbers: &[(8, &[5, 6, 7, 3, 2])],
        listens: &[0, 1, 3, 4],
        least: 3.0,
        lacks: word!("its usual error, and it feels what is set and not the voltage of a thermocouple"),
        make: |_| told(&MAX31855),
        ..STREAMS
    },
    Model {
        names: &["MAX6675"],
        pins: &["SCK", "CS", "SO", "T+", "T-"],
        numbers: &[(8, &[5, 6, 7, 3, 2])],
        listens: &[0, 1, 3, 4],
        least: 3.0,
        lacks: word!("its usual error, and it feels what is set and not the voltage of a thermocouple"),
        make: |_| told(&MAX6675),
        ..STREAMS
    },
    Model {
        names: &["ADXRS453", "ADXRS450"],
        pins: &["SCLK", "CS", "MISO|SDO", "MOSI|SDI"],
        numbers: &[(16, &[16, 4, 5, 15]), (14, &[5, 10, 3, 12])],
        listens: &[0, 1, 3],
        least: 3.15,
        lacks: word!("its usual error, and its test of itself is missing"),
        make: |_| Box::new(Turns { bus: Bus::default(), own: Turning::default() }),
        ..STREAMS
    },
    Model {
        names: &["ADS8681", "ADS8685", "ADS8689"],
        pins: &["SCLK", "CONVST/CS|~{CS}/CONVST|CONVST/~{CS}|CS", "SDO-0|SDO-0/SERIAL", "SDI", "AIN_P|AIN+", "AIN_GND|AIN-", "RST"],
        numbers: &[(16, &[10, 9, 11, 8, 5, 6, 7]), (17, &[10, 9, 11, 8, 5, 6, 7])],
        listens: &[0, 1, 3, 4, 5, 6],
        least: 2.7,
        needs: 5,
        lacks: word!("its usual error, its alarm and its other ways to send"),
        make: |name| Box::new(Precise::new(name)),
        ..STREAMS
    },
];

const STREAMS: Model = Model { needs: 4, ..PLAIN };

fn nothing() -> Vec<Feel> {
    Vec::new()
}

/// Its usual error as a factor, up to about so much.
fn factor(w: &World, size: f64) -> f64 {
    1.0 + size / 2.0 * w.own(0)
}

const INA3221: Kind = Kind {
    feels: nothing,
    is_meter: true,
    dies: &[Die {
        at: |c| Some(0x40 | c.strap(2)),
        start: |r, _| {
            r.put(&[(0, 0x7127), (0x0E, 0x7FFE), (0x0F, 2), (0x10, 0x2710), (0x11, 0x2328), (0xFE, 0x5449), (0xFF, 0x3220)]);
            (0x07..0x0D).for_each(|k| r.set(k, 0x7FF8));
        },
        is_fixed: |at| matches!(at, 1..=6 | 0x0D | 0xFE | 0xFF),
        wrote: |r, at, _| {
            if at == 0 && r.has(0, 0x8000) {
                r.set(0, 0x7127);
            }
            if at == 0 && matches!(r.get(0) & 7, 1..=3) {
                r.once = r.now + ina_time(r);
            }
        },
        rate: |r| if r.get(0) & 7 > 4 { 1.0 / ina_time(r) } else { 0.0 },
        measure: |r, w| {
            for k in 0..3_u8 {
                if !r.has(0, 0x4000 >> k) {
                    continue;
                }
                let (a, b) = (w.at(3 + 2 * usize::from(k)), w.at(4 + 2 * usize::from(k)));
                if r.has(0, 1) {
                    r.set(1 + 2 * k, whole(((a - b) * factor(w, 0.0025) / 40e-6).round(), 13) << 3);
                }
                if r.has(0, 2) {
                    r.set(2 + 2 * k, whole((b * factor(w, 0.0025) / 8e-3).round(), 13) << 3);
                }
            }
            // The sum of those that are chosen for it, one place further up than each alone.
            let chosen = (0..3_u8).filter(|k| r.has(0x0F, 0x4000 >> k));
            let sum: i64 = chosen.map(|k| i64::from(r.get(1 + 2 * k) as u16 as i16 >> 3)).sum();
            r.set(0x0D, whole(sum as f64, 15) << 1);
            r.raise(0x0F, 1);
            if r.get(0) & 4 == 0 {
                r.clear(0, 3);
            }
        },
        was_read: |r, at| if at == 0x0F { r.clear(0x0F, 1) },
        ..WORDS
    }],
};

/// How long an INA3221 needs for all that it is told to measure.
fn ina_time(r: &Regs) -> f64 {
    let set = r.get(0);
    let long = |shift: u32| [1.4e-4, 2.04e-4, 3.32e-4, 5.88e-4, 1.1e-3, 2.116e-3, 4.156e-3, 8.244e-3][(set >> shift & 7) as usize];
    let count = [1.0, 4.0, 16.0, 64.0, 128.0, 256.0, 512.0, 1024.0][(set >> 9 & 7) as usize];
    let channels = f64::from((set >> 12 & 7).count_ones());
    let one = if set & 1 != 0 { long(3) } else { 0.0 } + if set & 2 != 0 { long(6) } else { 0.0 };
    (count * channels * one).max(1.4e-4)
}

const INA228: Kind = Kind {
    feels: || vec![warmth(25.0, -40.0, 125.0)],
    is_meter: true,
    dies: &[Die {
        at: |c| Some(0x40 | c.strap(3) << 2 | c.strap(2)),
        // Those with 20 bits have longer ones.
        wide: |at| match at {
            0x44 | 0x45 | 0x47 | 0x48 | 0x08 => 3,
            0x49 | 0x4A => 5,
            _ => 2,
        },
        next: |at| at,
        start: |r, name| {
            r.kept = u64::from(name.contains("228"));
            let own = if r.kept == 1 { 0x2281 } else if name.contains("237") { 0x2370 } else { 0x2380 };
            r.put(&[(1, 0xFB68), (2, 0x1000), (0x0B, 1), (0x0C, 0x7FFF), (0x0D, 0x8000), (0x0E, 0x7FFF), (0x10, 0x7FF0),
                (0x11, 0xFFFF), (0x3E, 0x5449), (0x3F, own)]);
        },
        is_fixed: |at| matches!(at, 0x04..=0x0A | 0x3E | 0x3F | 0x40..),
        wrote: |r, at, _| {
            if at == 0 && r.has(0, 0x8000) {
                r.put(&[(0, 0), (1, 0xFB68), (2, 0x1000)]);
            } else if at == 0 && r.has(0, 0x4000) {
                r.clear(0, 0x4000);
                r.set(0x49, 0);
                r.set(0x4A, 0);
            }
            if at == 1 && matches!(r.get(1) >> 12, 1..=7) {
                r.once = r.now + ina228_time(r);
            }
        },
        rate: |r| if r.get(1) >> 12 > 8 { 1.0 / ina228_time(r) } else { 0.0 },
        measure: |r, w| {
            let (is_fine, set) = (r.kept == 1, r.get(1) >> 12);
            let gain = if r.has(0, 0x10) { 4.0 } else { 1.0 };
            let steps = |fine: f64, rough: f64| if is_fine { fine } else { rough };
            if set & 2 != 0 {
                let raw = (w.at(4) - w.at(5)) * factor(w, 0.001) * gain / steps(312.5e-9, 5e-6);
                put_long(r, 0x04, raw);
                // As it is told by the resistor and the wanted step.
                let current = raw * 4096.0 / r.get(2).max(1) as f64;
                put_long(r, 0x07, current);
                let power = current.abs() * w.at(6) / steps(3.2, 0.2);
                r.set(0x08, power.min(16_777_215.0) as u64);
                r.set(0x48, power.min(16_777_215.0) as u64);
                let time = 1.0 / (INA228.dies[0].rate)(r).max(1e-3);
                if is_fine {
                    r.set(0x49, (r.get(0x49) + (power * time / 16.0) as u64) & 0xFF_FFFF_FFFF);
                    r.set(0x4A, r.get(0x4A).wrapping_add((current * time) as i64 as u64) & 0xFF_FFFF_FFFF);
                }
            }
            if set & 1 != 0 {
                put_long(r, 0x05, w.at(6) * factor(w, 0.001) / steps(195.3125e-6, 3.125e-3));
            }
            if set & 4 != 0 {
                let warm = w.feels(0, 0.5, 0.01);
                r.set(0x06, if is_fine { whole(warm * 128.0, 16) } else { whole(warm * 8.0, 12) << 4 });
            }
            r.raise(0x0B, 2);
            if set < 8 {
                r.clear(1, 0xF000);
            }
        },
        was_read: |r, at| if at == 0x0B { r.clear(0x0B, 2) },
        // The longer ones stand 64 places higher here.
        page: |r, at, _| if r.kept == 1 && matches!(at, 4 | 5 | 7..=10) { at | 0x40 } else { at },
        ..DIE
    }],
};

/// A value of 20 bits with four empty ones behind it, and the short one of the simpler kinds.
fn put_long(r: &mut Regs, at: u8, value: f64) {
    r.set(at, whole(value, 16));
    r.set(at | 0x40, whole(value, 20) << 4);
}

fn ina228_time(r: &Regs) -> f64 {
    let set = r.get(1);
    let long = |shift: u32| [50e-6, 84e-6, 150e-6, 280e-6, 540e-6, 1052e-6, 2074e-6, 4120e-6][(set >> shift & 7) as usize];
    let count = [1.0, 4.0, 16.0, 64.0, 128.0, 256.0, 512.0, 1024.0][(set & 7) as usize];
    let wanted = set >> 12;
    let one = [(1, 9), (2, 6), (4, 3)].iter().filter(|k| wanted & k.0 != 0).map(|k| long(k.1)).sum::<f64>();
    (count * one).max(5e-5)
}

const LTC2990: Kind = Kind {
    feels: || vec![warmth(25.0, -40.0, 125.0), Feel { name: word!("Temperature at its diode"), ..warmth(25.0, -40.0, 125.0) }],
    is_meter: true,
    dies: &[Die {
        at: |c| Some(0x4C | u8::from(c.is_high(3)) << 1 | u8::from(c.is_high(2))),
        is_fixed: |at| at != 1 && at != 2,
        wrote: |r, at, _| {
            if at == 2 {
                r.set(0, 1);
                r.once = r.now + 0.167;
            }
        },
        // Again and again once it began, unless it is told to do it once.
        rate: |r| if r.kept == 1 && !r.has(1, 0x40) { 6.0 } else { 0.0 },
        measure: |r, w| {
            r.kept = 1;
            let set = r.get(1);
            let put = |r: &mut Regs, at: u8, word: u64| (r.set(at, word >> 8 | 0x80), r.set(at + 1, word & 255)).0;
            let own = whole(w.feels(0, 0.5, 0.05) * 16.0, 13);
            put(r, 4, own);
            let far = whole(w.feels(1, 0.5, 0.05) * 16.0, 13);
            let volts = |w: &World, k: usize| whole(w.at(4 + k) * factor(w, 0.0025) / 305.18e-6, 15);
            let between = |w: &World, k: usize| whole((w.at(4 + k) - w.at(5 + k)) * factor(w, 0.004) / 19.42e-6, 15);
            let (first, second) = match set & 7 {
                0 => ([volts(w, 0), volts(w, 1)], [far, 0]),
                1 => ([between(w, 0); 2], [far, 0]),
                2 => ([between(w, 0); 2], [volts(w, 2), volts(w, 3)]),
                3 => ([far, 0], [volts(w, 2), volts(w, 3)]),
                4 => ([far, 0], [between(w, 2); 2]),
                5 => ([far, 0], [far, 0]),
                6 => ([between(w, 0); 2], [between(w, 2); 2]),
                _ => ([volts(w, 0), volts(w, 1)], [volts(w, 2), volts(w, 3)]),
            };
            for (k, word) in (0..).zip(first.into_iter().chain(second)) {
                // Only the wanted half.
                if set >> 3 & 3 == 3 || set >> 3 & 3 == 1 + k / 2 {
                    put(r, 6 + 2 * k as u8, word);
                }
            }
            put(r, 14, whole((w.supply() - 2.5) / 305.18e-6, 15));
            r.set(0, 0x7E);
        },
        ..DIE
    }],
};

/// The larger one has a map of its own: each pair of its eight inputs is told alone what it measures.
const LTC2991: Kind = Kind {
    feels: LTC2990.feels,
    is_meter: true,
    dies: &[Die {
        at: |c| Some(0x48 | u8::from(c.is_high(4)) << 2 | u8::from(c.is_high(3)) << 1 | u8::from(c.is_high(2))),
        is_fixed: |at| at == 0 || at > 9,
        wrote: |r, at, _| {
            if at == 1 {
                r.raise(1, 1);
                r.once = r.now + ltc2991_time(r);
            }
        },
        // Again and again only if it is told to.
        rate: |r| if r.has(8, 0x10) && r.has(1, 0xF8) { 1.0 / ltc2991_time(r) } else { 0.0 },
        measure: |r, w| {
            let put = |r: &mut Regs, at: u8, word: u64| (r.set(at, word >> 8 | 0x80), r.set(at + 1, word & 255)).0;
            for pair in 0..4_u8 {
                if !r.has(1, 0x10 << pair) {
                    continue;
                }
                let set = r.get(6 + pair / 2) >> (4 * (pair & 1));
                let (first, at) = (5 + 2 * usize::from(pair), 0x0A + 4 * pair);
                let volts = |w: &World, pin: usize| whole(w.at(pin) * factor(w, 0.0025) / 305.18e-6, 15);
                let words = match (set & 2 != 0, set & 1 != 0) {
                    (true, _) => [whole(w.feels(1, 0.5, 0.05) * 16.0, 13); 2],
                    (_, true) => {
                        let between = (w.at(first) - w.at(first + 1)) * factor(w, 0.004) / 19.075e-6;
                        [volts(w, first), whole(between, 15)]
                    }
                    _ => [volts(w, first), volts(w, first + 1)],
                };
                put(r, at, words[0]);
                put(r, at + 2, words[1]);
                r.raise(0, 3 << (2 * pair));
            }
            if r.has(1, 8) {
                let own = whole(w.feels(0, 0.5, 0.05) * 16.0, 13);
                put(r, 0x1A, own);
                put(r, 0x1C, whole((w.supply() - 2.5) / 305.18e-6, 15));
                r.raise(1, 2);
            }
            r.clear(1, 1);
        },
        ..DIE
    }],
};

/// How long it needs for all that is switched on. A voltage takes 1.5 ms, a temperature 46 ms.
fn ltc2991_time(r: &Regs) -> f64 {
    let one = |pair: u8| match r.get(6 + pair / 2) >> (4 * (pair & 1)) {
        _ if !r.has(1, 0x10 << pair) => 0.0,
        set if set & 2 != 0 => 46e-3,
        _ => 3e-3,
    };
    (0..4).map(one).sum::<f64>() + if r.has(1, 8) { 48e-3 } else { 1e-3 }
}

const MAX9611: Kind = Kind {
    feels: || vec![warmth(25.0, -40.0, 85.0)],
    is_meter: true,
    dies: &[Die {
        at: |c| {
            // Each of the two pins knows four levels: ground, the supply, and a third and two thirds of it.
            let level = |k: usize| (c.volt(k) / c.supply().max(0.1) * 3.0).round().clamp(0.0, 3.0) as u8;
            Some(0x70 | level(3) << 2 | level(2))
        },
        is_fixed: |at| at < 0x0A,
        wrote: |r, at, _| if at == 0x0A { r.once = r.now + if r.get(0x0A) & 7 == 7 { 12.5e-3 } else { 2e-3 } },
        // One kind takes it 2 ms, all of them in turn more.
        rate: |r| if r.get(0x0A) & 7 == 7 { 80.0 } else { 500.0 },
        measure: |r, w| {
            let set = r.get(0x0A) & 7;
            // By how much it makes it larger, its zero lies a few steps higher.
            let (step, zero) = match set {
                1 => (26.88e-6, 1.0),
                2 => (13.44e-6, 3.0),
                _ => (107.5e-6, 1.0),
            };
            let all = [
                ((w.at(4) - w.at(5)) * factor(w, 0.01) / step + zero, set <= 2 || set == 7),
                (w.at(4) * factor(w, 0.01) / 14e-3 + 1.0, set == 3 || set == 7),
                (w.at(6) / 14e-3, set == 4 || set == 7),
                (w.at(7) / 268e-6, set == 5 || set == 7),
            ];
            for (k, (raw, is_wanted)) in (0..).zip(all) {
                if is_wanted {
                    let word = (raw.round().clamp(0.0, 4095.0) as u64) << 4;
                    r.set(2 * k, word >> 8);
                    r.set(2 * k + 1, word & 255);
                }
            }
            if set >= 6 {
                let word = whole(w.felt[0] / 0.48, 9) << 7;
                r.set(8, word >> 8);
                r.set(9, word & 255);
            }
        },
        ..DIE
    }],
};

/// How full a usual lithium cell is at rest, in percent.
fn fullness(volts: f64) -> f64 {
    let curve = [(3.0, 0.0), (3.45, 5.0), (3.6, 10.0), (3.7, 25.0), (3.78, 45.0), (3.87, 60.0), (4.0, 80.0), (4.18, 100.0)];
    let next = curve.iter().position(|p| p.0 > volts).unwrap_or(curve.len());
    match next {
        0 => 0.0,
        k if k == curve.len() => 100.0,
        k => {
            let ((a, from), (b, to)) = (curve[k - 1], curve[k]);
            from + (to - from) * (volts - a) / (b - a)
        }
    }
}

const GAUGE: Kind = Kind {
    feels: nothing,
    is_meter: true,
    dies: &[Die {
        at: |_| Some(0x36),
        // Two bytes, but one can begin at any of them.
        start: |r, name| {
            let is_old = name.contains("17043") || name.contains("17044");
            r.kept = if name.contains("17044") || name.contains("17049") { 2 } else { 1 } | u64::from(is_old) << 8;
            r.put(&[(0x09, if is_old { 3 } else { 0x12 }), (0x0C, 0x97), (0x0D, 0x1C), (0x0A, 0x80), (0x0B, 0x30)]);
            r.set(0x1A, u64::from(!is_old));
        },
        is_fixed: |at| (2..=5).contains(&at) || at == 8 || at == 9 || at == 0x16 || at == 0x17,
        rate: |_| 4.0,
        measure: |r, w| {
            let volts = w.supply() * factor(w, 0.002) / (r.kept & 255) as f64;
            let step = if r.kept >> 8 != 0 { 16.0 } else { 1.0 };
            let raw = ((volts / 78.125e-6 / step).floor() * step).clamp(0.0, 65535.0) as u64;
            r.set(2, raw >> 8);
            r.set(3, raw & 255);
            let full = (fullness(volts) * 256.0) as u64;
            r.set(4, full >> 8);
            r.set(5, full & 255);
        },
        ..DIE
    }],
};

const BIG_GAUGE: Kind = Kind {
    feels: || vec![warmth(25.0, -40.0, 85.0)],
    is_meter: true,
    dies: &[Die {
        at: |_| Some(0x36),
        is_little: true,
        next: |at| at.wrapping_add(1),
        start: |r, _| {
            r.put(&[(0x00, 2), (0x10, 0x07D0), (0x17, 0), (0x18, 0x07D0), (0x1D, 0x2350), (0x21, 0x00AC)]);
        },
        is_fixed: |at| matches!(at, 0x05 | 0x06 | 0x08..=0x0F | 0x19 | 0x1B | 0x21 | 0xFB | 0xFF),
        rate: |_| 5.7,
        measure: |r, w| {
            let volts = w.supply() * factor(w, 0.002);
            let raw = (volts / 625e-6) as u64;
            let full = (fullness(volts) * 256.0) as u64;
            for (at, value) in [(0x09, raw << 3), (0x19, raw << 3), (0xFB, raw << 3), (0x06, full), (0x0D, full), (0x0E, full), (0xFF, full)] {
                r.set(at, value);
            }
            let left = r.get(0x18) * full / 25600;
            r.set(0x05, left);
            r.set(0x0F, left);
            r.set(0x08, whole(w.felt[0] * 256.0, 16));
        },
        ..WORDS
    }],
};

// MCP3421 to MCP3428.

#[derive(Clone, Debug)]
struct Slow {
    /// Channels, and whether it can do 18 bits.
    channels: usize,
    has_most: bool,
    group: u8,
    has_power: bool,
    straps: [bool; 2],
    set: u8,
    raw: i32,
    is_new: bool,
    ready: f64,
    given: usize,
    reads: bool,
    gain: f64,
    noise: Noise,
}

impl Slow {
    fn new(name: &str) -> Slow {
        let name = name.to_uppercase();
        let is = |all: &[&str]| all.iter().any(|n| name.contains(n));
        // `MCP3421A3T` has the fourth of its addresses.
        let group = ["A0", "A1", "A2", "A3", "A4", "A5", "A6", "A7"].iter().position(|n| name.contains(n));
        Slow {
            channels: if is(&["3421", "3425"]) { 1 } else if is(&["3424", "3428"]) { 4 } else { 2 },
            has_most: is(&["3421", "3422", "3423", "3424"]),
            group: group.unwrap_or(0) as u8,
            has_power: false,
            straps: [false; 2],
            set: 0x90,
            raw: 0,
            is_new: false,
            ready: f64::INFINITY,
            given: 0,
            reads: false,
            gain: 1.0,
            noise: Noise::new(3421),
        }
    }

    fn bits(&self) -> u32 {
        let most = if self.has_most { 3 } else { 2 };
        12 + 2 * u32::from((self.set >> 2 & 3).min(most))
    }

    fn lasts(&self) -> f64 {
        1.0 / [240.0, 60.0, 15.0, 3.75][(self.bits() - 12) as usize / 2]
    }
}

impl Talks for Slow {
    fn answers(&self, _now: f64, address: u8) -> bool {
        let straps = u8::from(self.straps[1]) << 2 | u8::from(self.straps[0]);
        let own = if self.channels == 4 || straps != 0 { straps } else { self.group };
        self.has_power && address == 0x68 | own
    }

    fn begins(&mut self, _now: f64, _address: u8, reads: bool) {
        (self.given, self.reads) = (0, reads);
    }

    fn takes(&mut self, now: f64, byte: u8) -> bool {
        self.set = byte & 0x7F;
        let is_steady = byte & 0x10 != 0;
        if is_steady || byte & 0x80 != 0 {
            (self.ready, self.is_new) = (now + self.lasts(), false);
        }
        true
    }

    fn gives(&mut self, _now: f64) -> u8 {
        let k = self.given;
        self.given += 1;
        let count = if self.bits() == 18 { 3 } else { 2 };
        if k < count {
            return (self.raw >> (8 * (count - 1 - k))) as u8;
        }
        self.set | u8::from(!std::mem::take(&mut self.is_new)) << 7
    }
}

impl Slave for Slow {
    fn power(&mut self, now: f64, is_on: bool) {
        (self.has_power, self.set, self.is_new) = (is_on, 0x10, false);
        self.ready = if is_on { now + self.lasts() } else { f64::INFINITY };
    }

    fn seat(&mut self, place: u32) {
        self.noise = Noise::new(3421 + 2 * u64::from(place));
        self.gain = 1.0 + 2e-4 * self.noise.next().clamp(-2.0, 2.0);
    }

    fn edge(&mut self, _now: f64, pin: usize, is_high: bool, _out: &mut Vec<Change>) {
        if pin >= 10 {
            self.straps[pin - 10] = is_high;
        }
    }

    fn due(&self) -> f64 {
        self.ready
    }

    fn asks(&self) -> bool {
        true
    }

    fn hears(&mut self, _now: f64, volts: &[f64]) {
        let channel = usize::from(self.set >> 5 & 3).min(self.channels - 1);
        let seen = volts[2 + 2 * channel] - volts[3 + 2 * channel];
        let full = f64::from(1 << (self.bits() - 1));
        let gain = f64::from(1 << (self.set & 3));
        let raw = seen * self.gain * gain / 2.048 * full + 0.3 * self.noise.next();
        self.raw = raw.round().clamp(-full, full - 1.0) as i32;
    }

    fn wake(&mut self, now: f64, _out: &mut Vec<Change>) {
        self.is_new = true;
        self.ready = if self.set & 0x10 != 0 { now + self.lasts() } else { f64::INFINITY };
    }
}

// ADS7828, ADS7830 and MCP3221.

#[derive(Clone, Debug)]
struct Eight {
    bits: u32,
    /// The MCP3221 with a single channel has no commands.
    is_single: bool,
    group: u8,
    straps: u8,
    has_power: bool,
    command: u8,
    volts: Vec<f64>,
    given: usize,
    due: f64,
    read: f64,
}

impl Eight {
    fn new(name: &str) -> Eight {
        let is_single = name.contains("3221");
        let group = ["A0", "A1", "A2", "A3", "A4", "A5", "A6", "A7"].iter().position(|n| name.contains(n));
        Eight {
            bits: if name.contains("7830") { 8 } else { 12 },
            is_single,
            group: if is_single { group.unwrap_or(5) as u8 } else { 0 },
            straps: 0,
            has_power: false,
            command: 0x8C,
            volts: vec![0.0; 15],
            given: 0,
            due: f64::INFINITY,
            read: f64::NEG_INFINITY,
        }
    }

    fn word(&self) -> u16 {
        let last = self.volts[self.volts.len() - 1];
        let (seen, full) = if self.is_single {
            (self.volts[2], last)
        } else {
            // Which one: even ones first, then odd ones.
            let c = usize::from(self.command >> 4 & 7);
            let channel = c >> 2 & 1 | (c & 3) << 1;
            let seen = if self.command & 0x80 != 0 {
                self.volts[4 + channel] - self.volts[12]
            } else {
                self.volts[4 + (c & 3) * 2 + (c >> 2)] - self.volts[4 + (c & 3) * 2 + 1 - (c >> 2)]
            };
            let outer = if self.volts[13] > 0.05 { self.volts[13] } else { last };
            (seen, if self.command & 8 != 0 { 2.5 } else { outer })
        };
        let steps = f64::from(1 << self.bits);
        (seen / full.max(0.05) * steps).floor().clamp(0.0, steps - 1.0) as u16
    }
}

impl Talks for Eight {
    fn answers(&self, _now: f64, address: u8) -> bool {
        self.has_power && address == 0x48 | if self.is_single { self.group } else { self.straps }
    }

    fn begins(&mut self, now: f64, _address: u8, _reads: bool) {
        self.given = 0;
        // Others will ask soon again, so its voltages are looked at more often from now on.
        self.read = now;
        self.due = self.due.min(now + 1e-3);
    }

    fn takes(&mut self, _now: f64, byte: u8) -> bool {
        self.command = byte;
        true
    }

    fn gives(&mut self, _now: f64) -> u8 {
        let k = self.given;
        self.given += 1;
        if self.bits == 8 { self.word() as u8 } else { self.word().to_be_bytes()[k % 2] }
    }
}

impl Slave for Eight {
    fn power(&mut self, now: f64, is_on: bool) {
        self.has_power = is_on;
        self.due = if is_on { now + 1e-3 } else { f64::INFINITY };
    }

    fn edge(&mut self, _now: f64, pin: usize, is_high: bool, _out: &mut Vec<Change>) {
        if !self.is_single && (pin == 2 || pin == 3) {
            self.straps = self.straps & !(1 << (pin - 2)) | u8::from(is_high) << (pin - 2);
        }
    }

    fn due(&self) -> f64 {
        self.due
    }

    fn asks(&self) -> bool {
        true
    }

    fn hears(&mut self, _now: f64, volts: &[f64]) {
        self.volts.clear();
        self.volts.extend(volts);
    }

    fn wake(&mut self, now: f64, _out: &mut Vec<Change>) {
        self.due = now + if now - self.read < 0.05 { 1e-3 } else { 0.01 };
    }
}

// Those that send a value as soon as they are selected.

struct Tale {
    feels: fn() -> Vec<Feel>,
    /// Whether the first bit comes as it is selected, and not with the first fall of the clock.
    is_early: bool,
    /// The bits that go out, by what is felt and by the voltages.
    bits: fn(&[f64], &[f64]) -> (u32, u32),
}

#[derive(Clone)]
struct Told {
    tale: &'static Tale,
    felt: Vec<f64>,
    has_power: bool,
    clock: bool,
    is_selected: bool,
    /// The clock rose since it was selected.
    has_risen: bool,
    looks: bool,
    says: VecDeque<bool>,
}

impl std::fmt::Debug for Told {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Told").field("says", &self.says).finish_non_exhaustive()
    }
}

fn told(tale: &'static Tale) -> Box<dyn Act> {
    Box::new(Told {
        tale,
        felt: (tale.feels)().iter().map(|f| f.value).collect(),
        has_power: false,
        clock: false,
        is_selected: false,
        has_risen: false,
        looks: false,
        says: VecDeque::new(),
    })
}

/// Part of a voltage as a number of so many bits.
fn part(seen: f64, full: f64, bits: u32) -> u32 {
    let steps = f64::from(1 << bits);
    (seen / full.max(0.05) * steps).floor().clamp(0.0, steps - 1.0) as u32
}

/// Two bits that say nothing, a zero, and then its 12 bits.
const MCP3201: Tale =
    Tale { feels: nothing, is_early: false, bits: |_, v| (part(v[3] - v[4], v[5], 12), 14) };
const ADS7886: Tale =
    Tale { feels: nothing, is_early: true, bits: |_, v| (part(v[3], v[4], 12), 16) };
const ADS7887: Tale =
    Tale { feels: nothing, is_early: true, bits: |_, v| (part(v[3], v[4], 10) << 2, 16) };
const ADS7888: Tale =
    Tale { feels: nothing, is_early: true, bits: |_, v| (part(v[3], v[4], 8) << 4, 16) };

const MAX31855: Tale = Tale {
    feels: || vec![warmth(25.0, -40.0, 125.0), Feel { name: word!("Temperature at its wires"), ..warmth(100.0, -200.0, 1350.0) }],
    is_early: true,
    bits: |felt, _| {
        let hot = whole((felt[1] * 4.0).floor(), 14) as u32;
        let own = whole((felt[0] * 16.0).floor(), 12) as u32;
        (hot << 18 | own << 4, 32)
    },
};

const MAX6675: Tale = Tale {
    feels: || vec![Feel { name: word!("Temperature at its wires"), ..warmth(100.0, 0.0, 1023.0) }],
    is_early: true,
    bits: |felt, _| (((felt[0] * 4.0).round().clamp(0.0, 4095.0) as u32) << 3, 16),
};

impl Told {
    fn next(&mut self, out: &mut Vec<Change>) {
        let to = if self.is_selected { Drive::of(self.says.pop_front().unwrap_or(false)) } else { Drive::Off };
        out.push(Change { pin: 2, to, after: 5e-8 });
    }
}

impl Act for Told {
    fn copy(&self) -> Box<dyn Act> {
        Box::new(self.clone())
    }

    fn power(&mut self, _now: f64, is_on: bool, out: &mut Vec<Change>) {
        (self.has_power, self.is_selected, self.looks) = (is_on, false, false);
        out.push(Change { pin: 2, to: Drive::Off, after: 0.0 });
    }

    fn edge(&mut self, _now: f64, pin: usize, is_high: bool, out: &mut Vec<Change>) {
        match pin {
            1 if self.has_power => {
                self.is_selected = !is_high;
                (self.looks, self.has_risen) = (!is_high, false);
                self.says.clear();
                if is_high {
                    self.next(out);
                }
            }
            0 if self.clock != is_high => {
                self.clock = is_high;
                self.has_risen |= is_high;
                if !is_high && self.is_selected && (self.has_risen || self.tale.is_early) {
                    self.next(out);
                }
            }
            _ => {}
        }
    }

    fn due(&self) -> f64 {
        if self.looks { 0.0 } else { f64::INFINITY }
    }

    fn asks(&self) -> bool {
        true
    }

    fn hears(&mut self, _now: f64, volts: &[f64]) {
        let (word, count) = (self.tale.bits)(&self.felt, volts);
        self.says = (0..count).rev().map(|k| word.checked_shr(k).unwrap_or(0) & 1 != 0).collect();
    }

    fn wake(&mut self, _now: f64, out: &mut Vec<Change>) {
        self.looks = false;
        if self.tale.is_early {
            self.next(out);
        }
    }

    fn feels(&self) -> Vec<Feel> {
        (self.tale.feels)().into_iter().zip(&self.felt).map(|(f, value)| Feel { value: *value, ..f }).collect()
    }

    fn feel(&mut self, which: usize, value: f64) {
        self.felt[which] = value;
    }
}

// ADXRS453: words of 32 bits, each answered with the next one.

#[derive(Clone, Debug, Default)]
struct Turning {
    speed: f64,
    warm: f64,
    has_power: bool,
    heard: u32,
    count: u32,
    /// The answer to the word before.
    says: u32,
}

#[derive(Clone, Debug)]
struct Turns {
    bus: Bus,
    own: Turning,
}

impl Turning {
    fn answer(&self, word: u32) -> u32 {
        // Whether the number of ones is odd is told twice: for the upper half and for all.
        let checked = |word: u32| {
            let word = word & !(1 << 28) | u32::from((word >> 16).count_ones() % 2 == 0) << 28;
            word & !1 | u32::from((word >> 1).count_ones() % 2 == 0)
        };
        let raw = |value: f64| whole(value * 80.0, 16) as u32;
        if word & 0x2000_0000 != 0 {
            // The turning, as valid data, with the number of the question.
            let own = (word >> 28 & 1) << 31 | word >> 31 << 30 | (word >> 30 & 1) << 29;
            return checked(own | 1 << 26 | raw(self.speed) << 10);
        }
        let at = word >> 17 & 0x1FF;
        let register: u32 = match at & 0x1FE {
            0x00 => raw(self.speed),
            0x02 => (whole((self.warm - 45.0) * 5.0, 10) << 6) as u32,
            0x0C => 0x5201,
            0x10 => 0x1234,
            _ => 0,
        };
        // An answer about a register repeats what was asked for.
        checked(0x4E00_0000 | (word >> 26 & 7) << 21 | register << 5)
    }
}

impl Swaps for Turning {
    fn begins(&mut self, _now: f64) {
        (self.heard, self.count) = (0, 0);
    }

    fn swaps(&mut self, _now: f64, byte: u8) -> Option<u8> {
        self.heard = self.heard << 8 | u32::from(byte);
        self.count += 1;
        self.has_power.then(|| (self.says >> (24 - 8 * self.count.min(3))) as u8)
    }

    fn ends(&mut self, _now: f64, bits: u8) {
        if self.count == 4 && bits == 0 {
            self.says = self.answer(self.heard);
        }
    }
}

impl Act for Turns {
    fn copy(&self) -> Box<dyn Act> {
        Box::new(self.clone())
    }

    fn power(&mut self, _now: f64, is_on: bool, out: &mut Vec<Change>) {
        (self.own.has_power, self.own.says) = (is_on, 1);
        if self.own.warm == 0.0 {
            self.own.warm = 25.0;
        }
        out.push(Change { pin: 2, to: Drive::Off, after: 0.0 });
    }

    fn edge(&mut self, now: f64, pin: usize, is_high: bool, out: &mut Vec<Change>) {
        match pin {
            0 => self.bus.clock(now, is_high, Some(2), &mut self.own, out),
            1 => {
                self.bus.select(now, !is_high, Some(2), &mut self.own, out);
                // Its first bit is there before the clock moves.
                let to = Drive::of(self.own.says >> 31 != 0);
                out.push(Change { pin: 2, to: if is_high { Drive::Off } else { to }, after: 1e-8 });
                if !is_high {
                    self.bus.waits((self.own.says >> 24) as u8);
                }
            }
            3 => self.bus.data(is_high),
            _ => {}
        }
    }

    fn feels(&self) -> Vec<Feel> {
        let turns = Feel { name: word!("Turning"), unit: "°/s", least: -300.0, most: 300.0, value: self.own.speed };
        vec![turns, warmth(self.own.warm, -40.0, 105.0)]
    }

    fn feel(&mut self, which: usize, value: f64) {
        *(if which == 0 { &mut self.own.speed } else { &mut self.own.warm }) = value;
    }
}

// ADS8681, ADS8685 and ADS8689: 16 bits with their own reference and ranges, words of 32 bits.

#[derive(Clone, Debug)]
struct Precise {
    bus: Bus,
    own: Sampled,
}

#[derive(Clone, Debug)]
struct Sampled {
    has_power: bool,
    regs: [u8; 64],
    heard: u32,
    count: u32,
    /// What goes out in this talk.
    says: u32,
    /// The register that was asked for in the one before.
    asked: Option<u32>,
    seen: f64,
    looks: bool,
    due: f64,
}

impl Precise {
    fn new(_name: &str) -> Precise {
        let own = Sampled {
            has_power: false,
            regs: [0; 64],
            heard: 0,
            count: 0,
            says: 0,
            asked: None,
            seen: 0.0,
            looks: false,
            due: f64::INFINITY,
        };
        Precise { bus: Bus::default(), own }
    }
}

impl Sampled {
    fn raw(&self) -> u32 {
        // Parts of its reference of 4.096 V, to both sides or to one.
        let set = self.regs[0x14] & 15;
        let full = 4.096 * [3.0, 2.5, 1.5, 1.25, 0.625, 0.0, 0.0, 0.0][usize::from(set & 7)];
        if set & 8 != 0 { part(self.seen, full, 16) } else { part(self.seen + full, 2.0 * full, 16) }
    }
}

impl Swaps for Sampled {
    fn swaps(&mut self, _now: f64, byte: u8) -> Option<u8> {
        self.heard = self.heard << 8 | u32::from(byte);
        self.count += 1;
        self.has_power.then(|| self.says.checked_shl(8 * self.count).map_or(0, |w| (w >> 24) as u8))
    }

    fn ends(&mut self, _now: f64, bits: u8) {
        self.asked = None;
        if self.count < 4 || bits != 0 {
            return;
        }
        let (command, at, value) = (self.heard >> 25, self.heard >> 16 & 0x1FF, self.heard as u16);
        let place = at as usize & 0x3E;
        match command {
            // One byte or two of a register.
            0b1100100 => self.asked = Some(at),
            0b0100100 => self.asked = Some(at | 0x1000),
            0b1101000 => self.regs[place..place + 2].copy_from_slice(&value.to_le_bytes()),
            0b1101001 => self.regs[place + 1] = (value >> 8) as u8,
            0b1101010 => self.regs[place] = value as u8,
            0b1101100 => {
                let [low, high] = value.to_le_bytes();
                self.regs[place] |= low;
                self.regs[place + 1] |= high;
            }
            0b1100000 => {
                let [low, high] = value.to_le_bytes();
                self.regs[place] &= !low;
                self.regs[place + 1] &= !high;
            }
            _ => {}
        }
    }
}

impl Act for Precise {
    fn copy(&self) -> Box<dyn Act> {
        Box::new(self.clone())
    }

    fn power(&mut self, now: f64, is_on: bool, out: &mut Vec<Change>) {
        self.own = Sampled { has_power: is_on, due: if is_on { now + 0.01 } else { f64::INFINITY }, ..Precise::new("").own };
        out.push(Change { pin: 2, to: Drive::Off, after: 0.0 });
    }

    fn edge(&mut self, now: f64, pin: usize, is_high: bool, out: &mut Vec<Change>) {
        match pin {
            0 => self.bus.clock(now, is_high, Some(2), &mut self.own, out),
            1 if is_high => {
                self.bus.select(now, false, Some(2), &mut self.own, out);
                // It samples as it is let go, and works that out until the next talk.
                self.own.looks = self.own.has_power;
            }
            1 => {
                let own = &mut self.own;
                own.says = match own.asked {
                    Some(at) if at & 0x1000 != 0 => u32::from(own.regs[at as usize & 0x3F]) << 24,
                    Some(at) => {
                        let place = at as usize & 0x3E;
                        u32::from(u16::from_le_bytes([own.regs[place], own.regs[place + 1]])) << 16
                    }
                    None => own.raw() << 16,
                };
                (own.heard, own.count) = (0, 0);
                self.bus.select(now, true, Some(2), own, out);
                out.push(Change { pin: 2, to: Drive::of(own.says >> 31 != 0), after: 1e-8 });
                self.bus.waits((own.says >> 24) as u8);
            }
            3 => self.bus.data(is_high),
            _ => {}
        }
    }

    fn due(&self) -> f64 {
        if self.own.looks { 0.0 } else { self.own.due }
    }

    fn asks(&self) -> bool {
        true
    }

    fn hears(&mut self, _now: f64, volts: &[f64]) {
        self.own.seen = volts[4] - volts[5];
    }

    fn wake(&mut self, now: f64, _out: &mut Vec<Change>) {
        (self.own.looks, self.own.due) = (false, now + 0.01);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slave::tests::Line;

    fn word(line: &mut Line, address: u8, at: u8) -> f64 {
        f64::from(i16::from_be_bytes(line.read(address, &[at], 2).try_into().unwrap()))
    }

    fn near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() <= by, "{a} instead of {b}");
    }

    #[test]
    fn an_ina3221_has_three_channels() {
        let mut line = Line::new("INA3221AIRGVR");
        assert_eq!(line.read(0x40, &[0xFF], 2), [0x32, 0x20]);
        line.volts[3..9].copy_from_slice(&[12.05, 12.0, 5.002, 5.0, 3.3, 3.3]);
        line.rests(0.1);
        near(word(&mut line, 0x40, 1) / 8.0 * 40e-6, 0.05, 1e-4);
        near(word(&mut line, 0x40, 2) / 8.0 * 8e-3, 12.0, 0.02);
        near(word(&mut line, 0x40, 3) / 8.0 * 40e-6, 0.002, 4e-5);
        near(word(&mut line, 0x40, 6) / 8.0 * 8e-3, 3.3, 0.01);
        // The sum of all that are chosen for it.
        line.write(0x40, &[0x0F, 0x70, 0]);
        line.rests(0.1);
        near(word(&mut line, 0x40, 0x0D) / 2.0 * 40e-6, 0.052, 2e-4);
        line.write(0x40, &[0, 0, 0]);
        line.volts[4] = 9.0;
        line.rests(0.1);
        near(word(&mut line, 0x40, 2) / 8.0 * 8e-3, 12.0, 0.02);
    }

    #[test]
    fn an_ina228_has_longer_numbers() {
        let mut line = Line::new("INA228AIDGSR");
        line.volts[4..7].copy_from_slice(&[24.01, 24.0, 24.0]);
        // 10 mΩ and steps of 20 µA.
        let cal = (13107.2e6_f64 * 20e-6 * 0.01).round() as u16;
        line.write(0x40, &[&[2][..], &cal.to_be_bytes()].concat());
        line.rests(0.3);
        let long = |own: Vec<u8>| f64::from(u32::from_be_bytes([0, own[0], own[1], own[2]]));
        near(long(line.read(0x40, &[5], 3)) / 16.0 * 195.3125e-6, 24.0, 0.01);
        near(long(line.read(0x40, &[7], 3)) / 16.0 * 20e-6, 1.0, 0.002);
        near(long(line.read(0x40, &[8], 3)) * 3.2 * 20e-6, 24.0, 0.05);
        let mut line = Line::new("INA237");
        line.volts[4..7].copy_from_slice(&[24.01, 24.0, 24.0]);
        line.rests(0.3);
        near(word(&mut line, 0x40, 5) * 3.125e-3, 24.0, 0.01);
        near(word(&mut line, 0x40, 4) * 5e-6, 0.01, 1e-4);
    }

    #[test]
    fn an_ltc2990_measures_as_it_is_told() {
        let mut line = Line::new("LTC2990IMS");
        line.volts[4..9].copy_from_slice(&[1.2, 1.1, 2.5, 0.5, 3.3]);
        line.chip.feel(0, 40.0);
        // Four voltages, once.
        line.write(0x4C, &[1, 0x5F]);
        line.write(0x4C, &[2, 0]);
        assert_eq!(line.read(0x4C, &[0], 1)[0] & 1, 1);
        line.rests(0.2);
        let volts = |line: &mut Line, at| f64::from(word(line, 0x4C, at) as i32 & 0x3FFF) * 305.18e-6;
        near(volts(&mut line, 6), 1.2, 0.01);
        near(volts(&mut line, 12), 0.5, 0.01);
        near(volts(&mut line, 14) + 2.5, 3.3, 0.001);
        near(f64::from(word(&mut line, 0x4C, 4) as i32 & 0x1FFF) / 16.0, 40.0, 1.2);
    }

    #[test]
    fn an_ltc2991_has_eight_inputs() {
        let mut line = Line::new("LTC2991CMS#PBF");
        line.volts[5..14].copy_from_slice(&[1.2, 1.1, 0.0, 0.0, 2.5, 0.5, 0.0, 0.0, 3.3]);
        line.chip.feel(0, 40.0);
        line.chip.feel(1, 70.0);
        // The first two against each other, a diode at the next two, again and again.
        line.write(0x48, &[6, 0x21]);
        line.write(0x48, &[8, 0x10]);
        line.write(0x48, &[1, 0x78]);
        line.rests(0.5);
        let part = |line: &mut Line, at, most: i32| f64::from(word(line, 0x48, at) as i32 & most);
        near(part(&mut line, 0x0A, 0x3FFF) * 305.18e-6, 1.2, 0.01);
        near(part(&mut line, 0x0C, 0x3FFF) * 19.075e-6, 0.1, 0.001);
        near(part(&mut line, 0x0E, 0x1FFF) / 16.0, 70.0, 1.5);
        near(part(&mut line, 0x14, 0x3FFF) * 305.18e-6, 0.5, 0.01);
        near(part(&mut line, 0x1A, 0x1FFF) / 16.0, 40.0, 1.5);
        near(part(&mut line, 0x1C, 0x3FFF) * 305.18e-6 + 2.5, 3.3, 0.001);
        assert_eq!(word(&mut line, 0x48, 0x16), 0.0, "the last two are off");
    }

    #[test]
    fn gauges_know_a_cell() {
        assert!((fullness(3.87) - 60.0).abs() < 1e-9 && fullness(2.8) == 0.0 && fullness(4.2) == 100.0);
        let mut line = Line::new("MAX17048G+T10");
        *line.volts.last_mut().unwrap() = 3.87;
        line.rests(1.0);
        near(f64::from(word(&mut line, 0x36, 2) as i32 as u16) * 78.125e-6, 3.87, 0.01);
        near(word(&mut line, 0x36, 4) / 256.0, 60.0, 2.0);
    }

    #[test]
    fn a_max9611_finds_its_address_by_a_voltage() {
        let mut line = Line::new("MAX9611AUB+");
        line.volts[2..9].copy_from_slice(&[0.0, 3.3, 12.05, 12.0, 0.0, 0.0, 3.3]);
        line.rests(0.1);
        line.write(0x7C, &[0x0A, 7]);
        line.rests(0.1);
        near(f64::from(word(&mut line, 0x7C, 0) as i32 as u16 >> 4) * 107.5e-6, 0.05, 1e-3);
        near(f64::from(word(&mut line, 0x7C, 2) as i32 as u16 >> 4) * 14e-3 - 14e-3, 12.05, 0.13);
        // Eight times larger, 3 ms after it was told, with a zero that lies three steps higher.
        line.volts[4] = 12.01;
        line.write(0x7C, &[0x0A, 2]);
        line.rests(3e-3);
        near((f64::from(word(&mut line, 0x7C, 0) as i32 as u16 >> 4) - 3.0) * 13.44e-6, 0.01, 1e-4);
    }

    #[test]
    fn slow_ones_are_fine() {
        let mut line = Line::new("MCP3421A0T-E/CH");
        line.volts[2..4].copy_from_slice(&[1.0, 0.0]);
        // 18 bits, again and again.
        line.write(0x68, &[0x9C]);
        assert_eq!(line.read(0x68, &[], 4)[3] & 0x80, 0x80, "not yet");
        line.rests(0.3);
        let own = line.read(0x68, &[], 4);
        near(f64::from(i32::from_be_bytes([0, own[0], own[1], own[2]])) / 131_072.0 * 2.048, 1.0, 1e-3);
        assert_eq!(own[3], 0x1C);
        assert_eq!(line.read(0x68, &[], 4)[3] & 0x80, 0x80, "read already");
        let mut line = Line::new("ADS7828E/250");
        line.volts[4..15].copy_from_slice(&[0.0, 0.0, 0.0, 1.25, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 3.3]);
        line.rests(0.1);
        // Channel 3 with its own reference.
        let own = line.read(0x48, &[0xDC], 2);
        assert_eq!(u16::from_be_bytes([own[0], own[1]]), 2048);
    }

    /// Selects one with these pins and reads bits as the clock rises.
    fn bits(line: &mut Line, count: usize) -> u32 {
        line.edge(0, false);
        line.edge(1, false);
        line.rests(1e-6);
        let mut got = 0;
        for _ in 0..count {
            got = got << 1 | u32::from(line.drive(2) == Drive::High);
            line.edge(0, true);
            line.rests(1e-6);
            line.edge(0, false);
            line.rests(1e-6);
        }
        line.edge(1, true);
        line.rests(1e-6);
        got
    }

    #[test]
    fn some_only_send() {
        let mut line = Line::new("MCP3201-BI/SN");
        line.volts[3..7].copy_from_slice(&[1.0, 0.0, 4.0, 5.0]);
        assert_eq!(bits(&mut line, 15) & 0xFFF, 1024);
        let mut line = Line::new("MAX31855KASA+T");
        line.chip.feel(0, 30.0);
        line.chip.feel(1, 512.25);
        let word = bits(&mut line, 32);
        assert_eq!((word >> 18, word >> 4 & 0xFFF, word & 7), (2049, 480, 0));
        let mut line = Line::new("MAX6675ISA");
        assert_eq!(bits(&mut line, 16) >> 3, 400);
        let mut line = Line::new("ADS7887SDBVR");
        line.volts[3..5].copy_from_slice(&[1.25, 5.0]);
        assert_eq!(bits(&mut line, 16) >> 2, 256);
    }

    /// Swaps a word of 32 bits.
    fn swap(line: &mut Line, word: u32) -> u32 {
        line.edge(0, false);
        line.edge(1, false);
        line.rests(1e-6);
        let mut got = 0;
        for k in (0..32).rev() {
            line.edge(3, word >> k & 1 != 0);
            got = got << 1 | u32::from(line.drive(2) == Drive::High);
            line.edge(0, true);
            line.rests(1e-6);
            line.edge(0, false);
            line.rests(1e-6);
        }
        line.edge(1, true);
        line.rests(1e-6);
        got
    }

    #[test]
    fn an_adxrs453_answers_the_question_before() {
        let mut line = Line::new("ADXRS453BRGZ");
        line.chip.feel(0, -50.0);
        swap(&mut line, 0x2000_0000);
        let own = swap(&mut line, 0x8018_0000);
        assert_eq!((own >> 10) as u16 as i16, -4000);
        assert_eq!(own >> 26 & 3, 1);
        assert!(own.count_ones() % 2 == 1 && (own >> 16).count_ones() % 2 == 1);
        // Its number stands in register 0x0C.
        assert_eq!(swap(&mut line, 0) >> 5 & 0xFFFF, 0x5201);
    }

    #[test]
    fn an_ads8681_has_ranges() {
        let mut line = Line::new("ADS8681IPWR");
        line.volts[4] = 3.072;
        swap(&mut line, 0);
        assert_eq!(swap(&mut line, 0xD014_0001) >> 16, 0xA000);
        // From now on ±2.5 times its reference.
        swap(&mut line, 0xC814_0000);
        assert_eq!(swap(&mut line, 0) >> 16, 1);
        assert_eq!(swap(&mut line, 0) >> 16, 0xA666);
    }
}

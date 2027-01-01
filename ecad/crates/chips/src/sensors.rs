//! Sensors that are a set of registers: motion, magnetism, pressure, warmth, light and angles.
//!
//! No data sheet of these was read for this file. The registers are those that the usual programs for
//! them use, compared with the drivers of Linux 7.4 (`checked.txt` of `ecad-bench` says which), and errors and noise are the usual size of their kind.

use ecad_say::word;
use crate::air::{damp, warmth};
use crate::cards::{Card, DIE, Die, Kind, NONE, Regs, Serial, World, card, whole};
use crate::{Drive, Feel, Model, PLAIN};

const NO_ALARM: &str = word!("its usual errors and noise, and its alarms and its queue are missing");
const USUAL: &str = word!("its usual errors and noise, and most of its alarms are missing");

/// What motion feels: tilts, weight, warmth.
const fn push(name: &'static str, most: f64, value: f64) -> Feel {
    Feel { name, unit: "°", least: -most, most, value }
}

fn pushes() -> Vec<Feel> {
    vec![
        push(word!("Tilt sideways"), 180.0, 0.0),
        push(word!("Tilt forwards"), 90.0, 0.0),
        Feel { name: word!("Weight"), unit: "g", least: 0.0, most: 16.0, value: 1.0 },
        warmth(25.0, -40.0, 85.0),
    ]
}

fn moves() -> Vec<Feel> {
    let turns = |name| Feel { name, unit: "°/s", least: -2000.0, most: 2000.0, value: 0.0 };
    let mut all = pushes();
    all.extend([word!("Turning, x"), word!("Turning, y"), word!("Turning, z")].map(turns));
    all
}

/// The same with a compass.
fn all_moves() -> Vec<Feel> {
    let mut all = moves();
    all.push(heading());
    all
}

fn heading() -> Feel {
    Feel { name: word!("Turned from north"), unit: "°", least: 0.0, most: 360.0, value: 0.0 }
}

fn compass() -> Vec<Feel> {
    vec![push(word!("Tilt sideways"), 180.0, 0.0), push(word!("Tilt forwards"), 90.0, 0.0), heading(), warmth(25.0, -40.0, 85.0)]
}

const WARM: usize = 3;

/// A vector that points like this while the board lies flat, as the board sees it.
fn tilted(world: &World, flat: [f64; 3]) -> [f64; 3] {
    let (a, b) = world.felt[0].to_radians().sin_cos();
    let (c, d) = world.felt[1].to_radians().sin_cos();
    let [x, y, z] = flat;
    let z_too = c * x + d * z;
    [d * x - c * z, b * y + a * z_too, b * z_too - a * y]
}

/// The acceleration at its three axes in g.
fn weight(world: &mut World) -> [f64; 3] {
    let all = tilted(world, [0.0, 0.0, world.felt[2]]);
    [0, 1, 2].map(|k| all[k] + 0.02 * world.own(k) + 0.002 * world.noise())
}

/// How fast it turns, in degrees per second.
fn turning(world: &mut World) -> [f64; 3] {
    [0, 1, 2].map(|k| world.feels(4 + k, 0.0, 0.07) + 0.8 * world.own(k + 3))
}

/// The field of the earth in microtesla, as it is in the middle of Europe.
fn field(world: &mut World, which: usize) -> [f64; 3] {
    let (s, c) = world.felt[which].to_radians().sin_cos();
    let all = tilted(world, [20.0 * c, 20.0 * s, -44.0]);
    [0, 1, 2].map(|k| all[k] + 2.0 * world.own(k) + 0.3 * world.noise())
}

fn times(all: [f64; 3], by: f64) -> [f64; 3] {
    all.map(|v| v * by)
}

const LINES: &[&str] = &["SDA|SDI|SDA/SDI|SDA/SDI/SDO|SDX|SDI/SDA|SDIO", "SCL|SCK|SCL/SPC|SCLK|SCX|SCL/SPC|SCL/SCLK|SCL_SPC|SCL/SCK",
    "SDO|SA0|SDO/SA0|AD0|AD0/SDO|SDO/ADDR|ADDR|SDO/AD0|MISO|ASDX|SDO/ALT|SDO/ALT_ADDRESS|SA0/SDO", "CS|CSB|~{CS}|NCS",
    "INT1|INT|DRDY|INT_DRDY|INT1/INT|INT_BMP|INT1_XL"];
const SELECT: usize = 3;
const OUT: usize = 2;
const ALARM: usize = 4;

const BOTH: Die = Die { serial: Serial::Plain, select: SELECT, out: OUT, alarm: ALARM, ..DIE };

/// Spoken to at the lines above.
const ON_LINES: Model = Model { pins: LINES, listens: &[1, 3], lacks: USUAL, ..PLAIN };

/// Its alarm as a push from low to high.
fn high(is_told: bool, is_new: bool) -> Option<Drive> {
    is_told.then(|| Drive::of(is_new))
}

pub const MODELS: &[Model] = &[
    Model {
        names: &["LIS3DH", "LIS2DH", "LIS2DE12", "SC7A20", "LIS3DE"],
        numbers: &[(16, &[6, 4, 7, 8, 11]), (12, &[4, 1, 3, 2, 12]), (14, &[4, 1, 3, 2, 12])],
        make: |name| card(&LIS3, name),
        ..ON_LINES
    },
    Model {
        names: &["LIS2DW12", "LIS2DTW12", "IIS2DLPC"],
        numbers: &[(12, &[4, 1, 3, 2, 12])],
        make: |name| card(&LIS2DW, name),
        ..ON_LINES
    },
    Model {
        names: &["LSM6DS", "ISM330D", "LSM6DS3"],
        numbers: &[(14, &[14, 13, 1, 12, 4])],
        make: |name| card(&LSM6, name),
        ..ON_LINES
    },
    Model { names: &["BMI270"], numbers: BOSCH, make: |name| card(&BMI270, name), ..ON_LINES },
    Model { names: &["BMI160"], numbers: BOSCH, make: |name| card(&BMI160, name), ..ON_LINES },
    Model {
        names: &["MPU9250", "MPU-9250", "MPU9255", "MPU-9255"],
        numbers: &[(24, &[24, 23, 9, 22, 12]), (25, &[24, 23, 9, 22, 12])],
        lacks: NO_ALARM,
        make: |name| card(&MPU9250, name),
        ..ON_LINES
    },
    Model {
        names: &["ICM-20602", "ICM20602", "ICM-20689", "ICM20689", "ICM-20608", "ICM20608", "MPU-6000", "MPU6000"],
        lacks: NO_ALARM,
        make: |name| card(&MPU, name),
        ..ON_LINES
    },
    Model {
        names: &["ICM-20948", "ICM20948"],
        numbers: &[(24, &[24, 23, 9, 22, 12]), (25, &[24, 23, 9, 22, 12])],
        lacks: NO_ALARM,
        make: |name| card(&ICM20948, name),
        ..ON_LINES
    },
    Model {
        names: &["ADXL345", "ADXL343", "ADXL346"],
        numbers: &[(14, &[13, 14, 12, 7, 8])],
        make: |name| card(&ADXL, name),
        ..ON_LINES
    },
    Model {
        names: &["MMA8451", "MMA8452", "MMA8453", "MMA8652", "MMA8653"],
        pins: &["SDA", "SCL", "SA0", "INT1"],
        listens: &[1, 2],
        numbers: &[(16, &[6, 4, 7, 11]), (10, &[10, 1, 0, 5])],
        lacks: USUAL,
        make: |name| card(&MMA, name),
        ..PLAIN
    },
    Model {
        names: &["LSM303C"],
        pins: &["SDA|SDA/SDI/SDO", "SCL|SCL/SPC", "CS_XL", "CS_MAG", "INT_XL", "DRDY_MAG"],
        listens: &[1, 2, 3],
        numbers: &[(12, &[4, 1, 2, 3, 12, 11])],
        lacks: USUAL,
        make: |name| card(&LSM303C, name),
        ..PLAIN
    },
    Model {
        names: &["LSM9DS0"],
        pins: &["SDA", "SCL|SCL_SPC", "CS_G", "CS_XM", "SDO_G|SDO_G_SA0_G|SDO_G/SA0_G", "SDO_XM|SDO_XM_SA0_XM|SDO_XM/SA0_XM",
            "DRDY_G", "INT1_XM"],
        listens: &[1, 2, 3],
        numbers: &[(24, &[24, 21, 19, 20, 22, 23, 12, 13])],
        lacks: USUAL,
        make: |name| card(&LSM9DS0, name),
        ..PLAIN
    },
    Model {
        names: &["LSM9DS1"],
        pins: &["SDA|SDA/SDI/SDO", "SCL|SCL/SPC", "CS_A/G", "CS_M", "SDO_A/G", "SDO_M", "INT1_A/G", "DRDY_M"],
        listens: &[1, 2, 3],
        numbers: &[(24, &[4, 2, 7, 8, 5, 6, 11, 9])],
        lacks: USUAL,
        make: |name| card(&LSM9DS1, name),
        ..PLAIN
    },
    Model {
        names: &["LIS3MDL"],
        pins: &["SDA|SDA/SDI/SDO", "SCL|SCL/SPC", "SDO|SA1|SDO/SA1", "CS", "DRDY"],
        numbers: &[(12, &[11, 1, 9, 10, 8])],
        make: |name| card(&LIS3MDL, name),
        ..ON_LINES
    },
    Model {
        names: &["LIS2MDL", "IIS2MDC"],
        pins: &["SDA|SDA/SDI/SDO", "SCL|SCL/SPC", "-", "CS", "INT/DRDY|DRDY|INT"],
        numbers: &[(12, &[4, 1, 0, 3, 7])],
        make: |name| card(&LIS2MDL, name),
        ..ON_LINES
    },
    Model {
        names: &["QMC5883"],
        pins: &["SDA", "SCL", "DRDY"],
        numbers: &[(16, &[16, 1, 15])],
        lacks: USUAL,
        make: |name| card(&QMC, name),
        ..PLAIN
    },
    Model {
        names: &["HMC5883", "GY-271", "GY-273"],
        pins: &["SDA", "SCL", "DRDY"],
        numbers: &[(16, &[16, 1, 15])],
        lacks: USUAL,
        make: |name| card(&HMC, name),
        ..PLAIN
    },
    Model {
        names: &["L3GD20"],
        numbers: &[(16, &[4, 2, 5, 6, 8])],
        make: |name| card(&L3GD, name),
        ..ON_LINES
    },
    Model {
        names: &["BNO055"],
        pins: &["SDA|COM0", "SCL|COM1", "COM3|ADR|ADDR", "~{RESET}|RST|NRESET"],
        listens: &[1, 2, 3],
        numbers: &[(28, &[20, 19, 17, 11])],
        least: 2.4,
        lacks: word!("it works out its position at once and without drift, and its alarms are missing"),
        make: |name| card(&BNO, name),
        ..PLAIN
    },
    Model {
        names: &["BMP388", "BMP384", "BMP390", "BMP380"],
        pins: &["SDA|SDI", "SCL|SCK", "SDO", "CSB|CS", "INT"],
        numbers: &[(10, &[4, 2, 5, 6, 7])],
        make: |name| card(&BMP3, name),
        ..ON_LINES
    },
    Model {
        names: &["BME680", "BME688"],
        pins: &["SDA|SDI", "SCL|SCK", "SDO", "CSB|CS", "-"],
        numbers: &[(8, &[3, 4, 5, 2, 0]), (6, &[4, 3, 6, 5, 0])],
        lacks: word!("its usual errors and noise, and its resistance to gas is what is set and not told by a gas"),
        make: |name| card(&BME680, name),
        ..ON_LINES
    },
    Model {
        names: &["LPS22H", "LPS33HW", "LPS35HW", "LPS27HHW"],
        numbers: &[(10, &[4, 2, 5, 6, 7])],
        make: |name| card(&LPS22, name),
        ..ON_LINES
    },
    Model {
        names: &["LPS25H"],
        numbers: &[(10, &[4, 2, 5, 6, 7])],
        make: |name| card(&LPS25, name),
        ..ON_LINES
    },
    Model {
        names: &["MPL3115"],
        pins: &["SDA", "SCL", "INT1"],
        numbers: &[(8, &[7, 8, 6])],
        lacks: NO_ALARM,
        make: |name| card(&MPL, name),
        ..PLAIN
    },
    Model {
        names: &["TMP117", "TMP116", "TMP119"],
        pins: &["SDA", "SCL", "ADD0|ADDR|A0", "ALERT"],
        listens: &[1, 2],
        numbers: &[(6, &[6, 1, 4, 3]), (7, &[6, 1, 4, 3])],
        lacks: word!("its usual error, and its alarm is missing"),
        make: |name| card(&TMP117, name),
        ..PLAIN
    },
    Model {
        names: &["TMP421", "TMP422", "TMP423", "TMP441", "TMP442"],
        pins: &["SDA", "SCL", "A0|A0/DX4|A0/DXN2", "A1|A1/DX3|A1/DXP2"],
        listens: &[1, 2, 3],
        numbers: &[(8, &[6, 7, 4, 3])],
        lacks: word!("its usual error, and what is measured at its diodes is a temperature that is set"),
        make: |name| card(&TMP421, name),
        ..PLAIN
    },
    Model {
        names: &["HDC1080"],
        numbers: &[(6, &[1, 6]), (7, &[1, 6])],
        lacks: word!("its usual errors, and it answers at once instead of after its measurement"),
        make: |name| card(&HDC, name),
        ..PLAIN
    },
    Model {
        names: &["HDC1000", "HDC1008", "HDC1010"],
        pins: &["SDA", "SCL", "ADR0|A0", "ADR1|A1"],
        listens: &[1, 2, 3],
        lacks: word!("its usual errors, and it answers at once instead of after its measurement"),
        make: |name| card(&HDC, name),
        ..PLAIN
    },
    Model {
        names: &["MAX44009"],
        pins: &["SDA", "SCL", "A0"],
        listens: &[1, 2],
        numbers: &[(6, &[6, 5, 3]), (7, &[6, 5, 3])],
        least: 1.7,
        lacks: word!("its usual error, and its alarm is missing"),
        make: |name| card(&MAX44009, name),
        ..PLAIN
    },
    Model {
        names: &["OPT3001", "OPT3002", "OPT3004", "OPT3007"],
        pins: &["SDA", "SCL", "ADDR"],
        listens: &[1, 2],
        numbers: &[(6, &[6, 4, 2]), (7, &[6, 4, 2])],
        lacks: word!("its usual error, and its alarm is missing"),
        make: |name| card(&OPT3001, name),
        ..PLAIN
    },
    Model {
        names: &["VEML7700"],
        numbers: &[(4, &[4, 1])],
        lacks: word!("its usual error, and its alarm is missing"),
        make: |name| card(&VEML, name),
        ..PLAIN
    },
    Model {
        names: &["VEML6030"],
        pins: &["SDA", "SCL", "ADDR"],
        listens: &[1, 2],
        lacks: word!("its usual error, and its alarm is missing"),
        make: |name| card(&VEML, name),
        ..PLAIN
    },
    Model {
        names: &["MT6701"],
        pins: &["SDA|A/SDA|SDA/DO", "SCL|B/SCL|SCL/CLK"],
        numbers: &[(8, &[6, 7]), (17, &[6, 7]), (16, &[6, 7])],
        least: 3.0,
        lacks: word!("its pins that tell the angle as a voltage or by pulses are missing"),
        make: |name| card(&MT6701, name),
        ..PLAIN
    },
    Model {
        names: &["AS5600"],
        numbers: &[(8, &[6, 7])],
        least: 3.0,
        lacks: word!("its pin that tells the angle as a voltage is missing"),
        make: |name| card(&AS5600, name),
        ..PLAIN
    },
];

const BOSCH: &[(usize, &[u32])] = &[(14, &[14, 13, 1, 12, 4])];

/// The first address, or the one after it with the pin high.
macro_rules! by_strap {
    ($low:expr) => {
        |card: &Card| Some($low | u8::from(card.is_high(OUT)))
    };
}

// Motion.

const LIS3: Kind = Kind {
    feels: pushes,
    is_meter: false,
    dies: &[Die {
        serial: Serial::Steps,
        is_told_to_step: true,
        at: by_strap!(0x18),
        start: |r, name| {
            r.put(&[(0x0F, if name.contains("SC7A20") { 0x11 } else { 0x33 }), (0x20, 7), (0x1E, 0x10)]);
            // These only have 8 bits.
            r.kept = u64::from(name.contains("LIS2DE") || name.contains("LIS3DE"));
        },
        is_fixed: |at| matches!(at, 0x07..=0x0F | 0x27..=0x2D),
        rate: |r| [0.0, 1.0, 10.0, 25.0, 50.0, 100.0, 200.0, 400.0, 1620.0, 1344.0][(r.get(0x20) >> 4).min(9) as usize],
        measure: |r, w| {
            // 12 mg a step at 16 g, not 8.
            let full = [16384.0, 8192.0, 4096.0, 4000.0 / 3.0][(r.get(0x23) >> 4 & 3) as usize];
            let mut all = weight(w).map(|g| (g * full).clamp(-32768.0, 32767.0));
            // 12 bits, 10 without the finer way, 8 to save power.
            let step = if r.kept != 0 || r.has(0x20, 8) { 256.0 } else if r.has(0x23, 8) { 16.0 } else { 64.0 };
            for (k, value) in all.iter_mut().enumerate() {
                *value = if r.has(0x20, 1 << k) { (*value / step).floor() * step } else { 0.0 };
            }
            r.low_first(0x28, &all);
            r.raise(0x27, 0x0F);
        },
        was_read: |r, at| if at == 0x2D { r.clear(0x27, 0x0F) },
        tells: |r| high(r.has(0x22, 0x10), r.has(0x27, 8)),
        ..BOTH
    }],
};

const LIS2DW: Kind = Kind {
    feels: pushes,
    is_meter: false,
    dies: &[Die {
        at: by_strap!(0x18),
        start: |r, _| r.put(&[(0x0F, 0x44), (0x21, 4)]),
        is_fixed: |at| matches!(at, 0x0D..=0x0F | 0x26..=0x2D | 0x37..=0x3B),
        wrote: |r, at, _| match at {
            0x21 if r.has(0x21, 0x40) => {
                r.set(0x20, 0);
                (0x22..0x40).for_each(|k| r.set(k, 0));
                r.set(0x21, 4);
            }
            // Once, when it is told to.
            0x22 if r.has(0x22, 1) && r.get(0x20) >> 2 & 3 == 2 => {
                r.clear(0x22, 1);
                r.once = r.now + 2e-3;
            }
            _ => {}
        },
        rate: |r| match r.get(0x20) {
            c if c >> 2 & 3 == 2 => 0.0,
            c => [0.0, 12.5, 12.5, 25.0, 50.0, 100.0, 200.0, 400.0, 800.0, 1600.0][(c >> 4).min(9) as usize],
        },
        measure: |r, w| {
            let full = 16384.0 / f64::from(1 << (r.get(0x25) >> 4 & 3));
            // 14 bits, or 12 in the way that takes the least power.
            let step = if r.get(0x20) & 15 == 0 { 16.0 } else { 4.0 };
            r.low_first(0x28, &weight(w).map(|g| (g * full / step).floor() * step));
            r.low_first(0x0D, &[(w.felt[WARM] - 25.0) * 256.0]);
            r.raise(0x27, 1);
        },
        was_read: |r, at| if matches!(at, 0x29 | 0x2B | 0x2D) { r.clear(0x27, 1) },
        tells: |r| high(r.has(0x23, 1), r.has(0x27, 1)),
        ..BOTH
    }],
};

const LSM6: Kind = Kind {
    feels: moves,
    is_meter: false,
    dies: &[Die {
        at: by_strap!(0x6A),
        start: |r, name| {
            let is = |names: &[&str]| names.iter().any(|n| name.contains(n));
            let own = match () {
                () if is(&["LSM6DSO"]) => 0x6C,
                () if is(&["LSM6DST"]) => 0x6D,
                () if is(&["LSM6DSR", "ISM330DH"]) => 0x6B,
                () if is(&["LSM6DS3"]) && !is(&["TR-C"]) => 0x69,
                () => 0x6A,
            };
            r.put(&[(0x0F, own), (0x12, 4)]);
            r.kept = own;
        },
        is_fixed: |at| matches!(at, 0x0F | 0x1A..=0x2D),
        wrote: |r, at, _| {
            if at == 0x12 && r.has(0x12, 1) {
                (0x01..0x0F).chain(0x10..0x1A).for_each(|k| r.set(k, 0));
                r.set(0x12, 4);
            }
        },
        rate: |r| {
            let of = |at| [0.0, 12.5, 26.0, 52.0, 104.0, 208.0, 416.0, 833.0, 1666.0, 3332.0, 6664.0, 1.6][(r.get(at) >> 4).min(11) as usize];
            f64::max(of(0x10), of(0x11))
        },
        measure: |r, w| {
            let (a, g) = (r.get(0x10), r.get(0x11));
            // 0.061 mg a step at 2 g, and 8.75 m°/s at 250 °/s, a bit more than the range.
            let full = 1000.0 / 0.061 / [1.0, 8.0, 2.0, 4.0][(a >> 2 & 3) as usize];
            let fast = 1000.0 / 8.75 / if g & 2 != 0 { 0.5 } else { [1.0, 2.0, 4.0, 8.0][(g >> 2 & 3) as usize] };
            let (push, turns) = (weight(w), turning(w));
            if g >> 4 > 0 {
                r.low_first(0x22, &times(turns, fast));
                r.raise(0x1E, 2);
            }
            if a >> 4 > 0 {
                r.low_first(0x28, &times(push, full));
                r.raise(0x1E, 1);
            }
            let steps = if r.kept == 0x69 { 16.0 } else { 256.0 };
            r.low_first(0x20, &[(w.felt[WARM] - 25.0) * steps]);
            r.raise(0x1E, 4);
        },
        was_read: |r, at| match at {
            0x21 => r.clear(0x1E, 4),
            0x23 | 0x25 | 0x27 => r.clear(0x1E, 2),
            0x29 | 0x2B | 0x2D => r.clear(0x1E, 1),
            _ => {}
        },
        tells: |r| high(r.has(0x0D, 3), r.get(0x0D) & r.get(0x1E) & 3 != 0),
        ..BOTH
    }],
};

const BMI270: Kind = Kind {
    feels: moves,
    is_meter: false,
    dies: &[Die {
        serial: Serial::Late,
        at: by_strap!(0x68),
        // All of the file with its own program goes into one place.
        next: |at| if at == 0x5E { at } else { at.wrapping_add(1) },
        start: |r, _| {
            r.put(&[(0x00, 0x24), (0x03, 0x10), (0x40, 0xA8), (0x41, 2), (0x42, 0xA9), (0x7C, 3), (0x5E, 0), (0x21, 0)]);
        },
        is_fixed: |at| matches!(at, 0x00..=0x2D),
        wrote: |r, at, _| match (at, r.get(at)) {
            (0x59, 0) => r.set(0x21, 0),
            // Its program is in, so it says that it works.
            (0x59, _) if r.kept >= 8192 => r.set(0x21, 1),
            (0x59, _) => r.set(0x21, 2),
            (0x5E, _) => r.kept += 1,
            (0x7E, 0xB6) => {
                (BMI270.dies[0].start)(r, "");
                r.put(&[(0x7D, 0), (0x43, 0), (0x7E, 0), (0x59, 0)]);
                r.kept = 0;
            }
            _ => {}
        },
        rate: |r| {
            let of = |at| 25.0 * 2f64.powi((r.get(at) & 15).clamp(1, 13) as i32 - 6);
            match (r.get(0x21) & 15 == 1, r.has(0x7D, 4), r.has(0x7D, 2)) {
                (false, ..) | (_, false, false) => 0.0,
                (_, true, false) => of(0x40),
                (_, false, true) => of(0x42),
                _ => of(0x40).max(of(0x42)),
            }
        },
        measure: |r, w| {
            let (push, turns) = (weight(w), turning(w));
            if r.has(0x7D, 4) {
                r.low_first(0x0C, &times(push, 16384.0 / f64::from(1 << (r.get(0x41) & 3))));
                r.raise(0x03, 0x80);
                r.raise(0x1D, 0x80);
            }
            if r.has(0x7D, 2) {
                r.low_first(0x12, &times(turns, 16.384 * f64::from(1 << (r.get(0x43) & 7).min(4))));
                r.raise(0x03, 0x40);
                r.raise(0x1D, 0x40);
            }
            if r.has(0x7D, 8) {
                r.low_first(0x22, &[(w.felt[WARM] - 23.0) * 512.0]);
            }
        },
        was_read: |r, at| match at {
            0x0C..=0x11 => r.clear(0x03, 0x80),
            0x12..=0x17 => r.clear(0x03, 0x40),
            0x1C | 0x1D => r.set(at, 0),
            _ => {}
        },
        tells: |r| {
            let is_on = r.has(0x03, 0xC0) == r.has(0x53, 2);
            (r.has(0x53, 8) && r.has(0x58, 4)).then(|| if is_on && r.has(0x53, 4) { Drive::Off } else { Drive::of(is_on) })
        },
        ..BOTH
    }],
};

const BMI160: Kind = Kind {
    feels: moves,
    is_meter: false,
    dies: &[Die {
        at: by_strap!(0x68),
        start: |r, _| r.put(&[(0x00, 0xD1), (0x40, 0x28), (0x41, 3), (0x42, 0x28), (0x43, 0)]),
        is_fixed: |at| at < 0x40,
        wrote: |r, at, _| {
            if at != 0x7E {
                return;
            }
            match r.get(0x7E) {
                mode @ 0x10..=0x12 => r.set(0x03, r.get(0x03) & !0x30 | (mode & 3) << 4),
                mode @ 0x14..=0x17 => r.set(0x03, r.get(0x03) & !0x0C | (mode & 3) << 2),
                0xB6 => {
                    r.set(0x03, 0);
                    (BMI160.dies[0].start)(r, "");
                }
                _ => {}
            }
        },
        rate: |r| {
            let of = |at| 25.0 * 2f64.powi((r.get(at) & 15).clamp(1, 13) as i32 - 6);
            let [push, turns] = [(0x30, 0x40), (0x0C, 0x42)].map(|(on, at)| if r.has(0x03, on) { of(at) } else { 0.0 });
            push.max(turns)
        },
        measure: |r, w| {
            let (push, turns) = (weight(w), turning(w));
            if r.has(0x03, 0x0C) {
                r.low_first(0x0C, &times(turns, 16.384 * f64::from(1 << (r.get(0x43) & 7).min(4))));
                r.raise(0x1B, 0x40);
            }
            if r.has(0x03, 0x30) {
                let range = match r.get(0x41) & 15 {
                    5 => 4.0,
                    8 => 8.0,
                    12 => 16.0,
                    _ => 2.0,
                };
                r.low_first(0x12, &times(push, 32768.0 / range));
                r.raise(0x1B, 0x80);
            }
            r.low_first(0x20, &[(w.felt[WARM] - 23.0) * 512.0]);
        },
        was_read: |r, at| match at {
            0x0C..=0x11 => r.clear(0x1B, 0x40),
            0x12..=0x17 => r.clear(0x1B, 0x80),
            _ => {}
        },
        tells: |r| {
            let is_told = r.has(0x51, 0x10) && r.has(0x53, 8) && r.has(0x56, 0x80);
            is_told.then(|| Drive::of(r.has(0x1B, 0xC0) == r.has(0x53, 2)))
        },
        ..BOTH
    }],
};

/// The chips with the registers of an MPU-6500.
const INVENSE: Die = Die {
    at: by_strap!(0x68),
    start: |r, name| {
        let is = |names: &[&str]| names.iter().any(|n| name.contains(n));
        let own = match () {
            () if is(&["9250"]) => 0x71,
            () if is(&["9255"]) => 0x73,
            () if is(&["20602"]) => 0x12,
            () if is(&["20608"]) => 0xAF,
            () if is(&["20689"]) => 0x98,
            () => 0x68,
        };
        r.put(&[(0x6B, if own == 0x68 { 0x40 } else { 1 }), (0x75, own)]);
        r.kept = own;
    },
    is_fixed: |at| matches!(at, 0x3A..=0x60 | 0x75),
    wrote: |r, at, _| {
        if at == 0x6B && r.has(0x6B, 0x80) {
            let own = r.kept;
            (0x0D..0x75).for_each(|k| r.set(k, 0));
            r.set(0x6B, if own == 0x68 { 0x40 } else { 1 });
        }
    },
    rate: |r| {
        let fast = if matches!(r.get(0x1A) & 7, 0 | 7) { 8000.0 } else { 1000.0 };
        if r.has(0x6B, 0x40) { 0.0 } else { fast / (r.get(0x19) + 1) as f64 }
    },
    measure: |r, w| {
        let (push, turns) = (weight(w), turning(w));
        let of = |at| f64::from(1 << (r.get(at) >> 3 & 3));
        let (full, fast) = (16384.0 / of(0x1C), 131.072 / of(0x1B));
        r.high_first(0x3B, &times(push, full));
        r.high_first(0x43, &times(turns, fast));
        let warm = w.felt[WARM];
        let raw = match r.kept {
            0x68 => (warm - 36.53) * 340.0,
            0x71 | 0x73 => (warm - 21.0) * 333.87,
            _ => (warm - 25.0) * 326.8,
        };
        r.high_first(0x41, &[raw]);
        r.raise(0x3A, 1);
    },
    was_read: |r, at| if at == 0x3A { r.clear(0x3A, 1) },
    tells: |r| r.has(0x38, 1).then(|| Drive::of(r.has(0x3A, 1) != r.has(0x37, 0x80))),
    ..BOTH
};

const MPU: Kind = Kind { feels: moves, is_meter: false, dies: &[INVENSE] };

const MPU9250: Kind = Kind {
    feels: all_moves,
    is_meter: false,
    dies: &[
        INVENSE,
        // The compass in the same package, spoken to once the first one lets its lines through.
        Die {
            at: |c| c.regs(0).has(0x37, 2).then_some(0x0C),
            start: |r, _| r.put(&[(0x00, 0x48), (0x10, 176), (0x11, 176), (0x12, 165)]),
            is_fixed: |at| at < 0x0A || (0x10..=0x12).contains(&at),
            wrote: |r, at, _| {
                if at == 0x0A && r.get(0x0A) & 15 == 1 {
                    r.once = r.now + 8e-3;
                }
            },
            rate: |r| match r.get(0x0A) & 15 {
                2 => 8.0,
                6 => 100.0,
                _ => 0.0,
            },
            measure: |r, w| {
                let field = field(w, 7);
                // Its axes lie in another way, and it has steps of 0.15 or 0.6 µT.
                let own = [field[1], field[0], -field[2]];
                let adjusts = [0x10, 0x11, 0x12].map(|at| (r.get(at) as f64 - 128.0) / 256.0 + 1.0);
                let step = if r.has(0x0A, 0x10) { 0.15 } else { 0.6 };
                r.low_first(0x03, &[0, 1, 2].map(|k| own[k] / adjusts[k] / step));
                r.set(0x02, 1);
                r.set(0x09, r.get(0x0A) & 0x10);
                if r.get(0x0A) & 15 == 1 {
                    r.clear(0x0A, 15);
                }
            },
            was_read: |r, at| if at == 0x09 { r.set(0x02, 0) },
            ..DIE
        },
    ],
};

const ICM20948: Kind = Kind {
    feels: all_moves,
    is_meter: false,
    dies: &[
        Die {
            at: by_strap!(0x68),
            start: |r, _| r.put(&[(0x00, 0xEA), (0x06, 0x41)]),
            is_fixed: |at| matches!(at, 0x00 | 0x17..=0x65),
            wrote: |r, at, _| {
                // Four sets of registers with the same numbers. The ranges stand in the third one.
                if at == 0x7F {
                    let bank = r.get(0x7F) >> 4 & 3;
                    let old = r.kept & 3;
                    if old == 0 && bank != 0 {
                        r.kept = r.kept & !0xFF00 | r.get(0x06) << 8;
                    }
                    if old == 2 {
                        let ranges = (r.get(0x01) >> 1 & 3) | (r.get(0x14) >> 1 & 3) << 2;
                        r.kept = r.kept & !0xF0 | ranges << 4;
                    }
                    if bank == 0 {
                        r.set(0x00, 0xEA);
                        r.set(0x06, r.kept >> 8 & 255);
                    }
                    if bank == 2 {
                        r.set(0x01, (r.kept >> 4 & 3) << 1);
                        r.set(0x14, (r.kept >> 6 & 3) << 1);
                    }
                    r.kept = r.kept & !3 | bank;
                } else if at == 0x06 && r.kept & 3 == 0 && r.has(0x06, 0x80) {
                    r.set(0x06, 0x41);
                    r.kept = 0;
                } else if at == 0x0F && r.kept & 3 == 0 {
                    r.kept = r.kept & !(1 << 16) | (r.get(0x0F) >> 1 & 1) << 16;
                }
            },
            rate: |r| {
                let power = if r.kept & 3 == 0 { r.get(0x06) } else { r.kept >> 8 & 255 };
                if power & 0x40 != 0 { 0.0 } else { 1125.0 }
            },
            measure: |r, w| {
                if r.kept & 3 != 0 {
                    return;
                }
                let (push, turns) = (weight(w), turning(w));
                let of = |shift: u32| f64::from(1 << (r.kept >> shift & 3));
                let (fast, full) = (131.072 / of(4), 16384.0 / of(6));
                r.high_first(0x2D, &times(push, full));
                r.high_first(0x33, &times(turns, fast));
                r.high_first(0x39, &[(w.felt[WARM] - 21.0) * 333.87]);
                r.set(0x1A, 1);
            },
            was_read: |r, at| if at == 0x1A && r.kept & 3 == 0 { r.set(0x1A, 0) },
            ..BOTH
        },
        Die {
            at: |c| (c.regs(0).kept >> 16 & 1 != 0).then_some(0x0C),
            start: |r, _| r.put(&[(0x00, 0x48), (0x01, 0x09)]),
            is_fixed: |at| at < 0x30,
            wrote: |r, at, _| {
                if at == 0x31 && r.get(0x31) == 1 {
                    r.once = r.now + 8e-3;
                }
            },
            rate: |r| match r.get(0x31) {
                2 => 10.0,
                4 => 20.0,
                6 => 50.0,
                8 => 100.0,
                _ => 0.0,
            },
            measure: |r, w| {
                let own = field(w, 7);
                r.low_first(0x11, &[own[0] / 0.15, -own[1] / 0.15, -own[2] / 0.15]);
                r.set(0x10, 1);
                if r.get(0x31) == 1 {
                    r.set(0x31, 0);
                }
            },
            was_read: |r, at| if at == 0x18 { r.set(0x10, 0) },
            ..DIE
        },
    ],
};

const ADXL: Kind = Kind {
    feels: pushes,
    is_meter: false,
    dies: &[Die {
        serial: Serial::Steps,
        at: |c| Some(if c.is_high(OUT) { 0x1D } else { 0x53 }),
        start: |r, name| r.put(&[(0x00, if name.contains("346") { 0xE6 } else { 0xE5 }), (0x2C, 0x0A)]),
        is_fixed: |at| matches!(at, 0x00 | 0x30 | 0x32..=0x37 | 0x39),
        rate: |r| if r.has(0x2D, 8) { 3200.0 / f64::from(1 << (15 - (r.get(0x2C) & 15))) } else { 0.0 },
        measure: |r, w| {
            let set = r.get(0x31);
            let part = if set & 8 != 0 { 1.0 } else { f64::from(1 << (set & 3)) };
            let by = 256.0 / part * if set & 4 != 0 { 64.0 } else { 1.0 };
            // It adds what is set for that, in steps of 15.6 mg.
            let push = weight(w);
            let moved = [0, 1, 2].map(|k| push[k] + f64::from(r.get(0x1E + k as u8) as u8 as i8) / 64.0);
            r.low_first(0x32, &times(moved, by));
            r.raise(0x30, 0x80);
        },
        was_read: |r, at| if matches!(at, 0x33 | 0x35 | 0x37) { r.clear(0x30, 0x80) },
        // The other pin takes those whose bit is set there.
        tells: |r| (r.has(0x2E, 0x80) && !r.has(0x2F, 0x80)).then(|| Drive::of(r.has(0x30, 0x80) != r.has(0x31, 0x20))),
        ..BOTH
    }],
};

const MMA: Kind = Kind {
    feels: pushes,
    is_meter: false,
    dies: &[Die {
        alarm: 3,
        at: |c| Some(if c.is_called("865") { 0x1D } else { 0x1C | u8::from(c.is_high(2)) }),
        start: |r, name| {
            let all = [("8451", 0x1A, 14), ("8452", 0x2A, 12), ("8453", 0x3A, 10), ("8652", 0x4A, 12), ("8653", 0x5A, 10)];
            let (_, own, bits) = all.into_iter().find(|a| name.contains(a.0)).unwrap_or(all[0]);
            r.set(0x0D, own);
            r.kept = bits;
        },
        is_fixed: |at| at < 0x09 || at == 0x0D,
        wrote: |r, at, _| {
            if at == 0x2B && r.has(0x2B, 0x40) {
                (0x0E..0x32).for_each(|k| r.set(k, 0));
            }
        },
        rate: |r| match r.get(0x2A) {
            c if c & 1 == 0 => 0.0,
            c => [800.0, 400.0, 200.0, 100.0, 50.0, 12.5, 6.25, 1.56][(c >> 3 & 7) as usize],
        },
        measure: |r, w| {
            let step = f64::from(1 << (16 - r.kept));
            let full = 16384.0 / f64::from(1 << (r.get(0x0E) & 3).min(2));
            r.high_first(0x01, &weight(w).map(|g| (g * full / step).floor() * step));
            r.set(0x00, 0x0F);
        },
        was_read: |r, at| if at == 0x06 || at == 0x05 { r.set(0x00, 0) },
        tells: |r| {
            let is_told = r.has(0x2D, 1) && r.has(0x2E, 1);
            is_told.then(|| Drive::of(r.has(0x00, 8) == r.has(0x2C, 2)))
        },
        ..DIE
    }],
};

const LSM303C: Kind = Kind {
    feels: || {
        let mut all = pushes();
        all.push(heading());
        all
    },
    is_meter: false,
    dies: &[
        Die {
            serial: Serial::Plain,
            select: 2,
            out: 0,
            alarm: 4,
            at: |_| Some(0x1D),
            start: |r, _| r.put(&[(0x0F, 0x41), (0x20, 7), (0x23, 4)]),
            is_fixed: |at| matches!(at, 0x0F | 0x27..=0x2D),
            rate: |r| [0.0, 10.0, 50.0, 100.0, 200.0, 400.0, 800.0, 0.0][(r.get(0x20) >> 4 & 7) as usize],
            measure: |r, w| {
                // 0.061 mg a step at 2 g.
                let full = 1000.0 / 0.061 / [1.0, 1.0, 2.0, 4.0][(r.get(0x23) >> 4 & 3) as usize];
                r.low_first(0x28, &times(weight(w), full));
                r.set(0x27, 0x0F);
            },
            was_read: |r, at| if at == 0x2D { r.set(0x27, 0) },
            tells: |r| high(r.has(0x22, 1), r.has(0x27, 8)),
            ..DIE
        },
        Die {
            serial: Serial::Steps,
            select: 3,
            out: 0,
            alarm: 5,
            is_told_to_step: true,
            at: |_| Some(0x1E),
            start: |r, _| r.put(&[(0x0F, 0x3D), (0x20, 0x10), (0x22, 3)]),
            is_fixed: |at| matches!(at, 0x0F | 0x27..=0x2F),
            rate: magnet_rate,
            measure: |r, w| {
                // 0.58 mG a step at its only range of 16 G.
                r.low_first(0x28, &times(field(w, 4), 10.0 / 0.58));
                r.low_first(0x2E, &[(w.felt[WARM] - 25.0) * 8.0]);
                r.set(0x27, 0x0F);
            },
            was_read: |r, at| if at == 0x2D { r.set(0x27, 0) },
            tells: |r| Some(Drive::of(r.has(0x27, 8))),
            ..DIE
        },
    ],
};

/// How often the newer compasses of that maker measure.
fn magnet_rate(r: &Regs) -> f64 {
    let fast = 0.625 * f64::from(1 << (r.get(0x20) >> 2 & 7));
    if r.get(0x22) & 3 == 0 { fast } else { 0.0 }
}

const LSM9DS0: Kind = Kind {
    feels: all_moves,
    is_meter: false,
    dies: &[
        Die { select: 2, out: 4, alarm: 6, at: |c| Some(0x6A | u8::from(c.is_high(4))), ..GYRO },
        Die {
            serial: Serial::Steps,
            is_told_to_step: true,
            select: 3,
            out: 5,
            alarm: 7,
            at: |c| Some(if c.is_high(5) { 0x1D } else { 0x1E }),
            start: |r, _| r.put(&[(0x0F, 0x49), (0x20, 7), (0x24, 0x18), (0x25, 0x20), (0x26, 2)]),
            is_fixed: |at| matches!(at, 0x05..=0x0F | 0x27..=0x2D),
            rate: |r| [0.0, 3.125, 6.25, 12.5, 25.0, 50.0, 100.0, 200.0, 400.0, 800.0, 1600.0][(r.get(0x20) >> 4).min(10) as usize],
            measure: |r, w| {
                let full = 1000.0 / [0.061, 0.122, 0.183, 0.244, 0.732][(r.get(0x21) >> 3 & 7).min(4) as usize];
                r.low_first(0x28, &times(weight(w), full));
                r.set(0x27, 0x0F);
                if r.get(0x26) & 3 == 0 {
                    let step = [0.08, 0.16, 0.32, 0.48][(r.get(0x25) >> 5 & 3) as usize];
                    r.low_first(0x08, &times(field(w, 7), 10.0 / step));
                    r.set(0x07, 0x0F);
                }
                if r.has(0x24, 0x80) {
                    r.low_first(0x05, &[(w.felt[WARM] - 25.0) * 8.0]);
                }
            },
            was_read: |r, at| match at {
                0x0D => r.set(0x07, 0),
                0x2D => r.set(0x27, 0),
                _ => {}
            },
            tells: |r| high(r.has(0x22, 4), r.has(0x27, 8)),
            ..DIE
        },
    ],
};

/// A gyroscope alone, as the L3GD20.
const GYRO: Die = Die {
    serial: Serial::Steps,
    is_told_to_step: true,
    at: by_strap!(0x6A),
    start: |r, name| {
        r.put(&[(0x0F, if name.contains("20H") { 0xD7 } else { 0xD4 }), (0x20, 7)]);
        // How often it measures at its slowest.
        r.kept = if name.contains("20H") { 100 } else { 95 };
    },
    is_fixed: |at| matches!(at, 0x0F | 0x26..=0x2D),
    rate: |r| if r.has(0x20, 8) { r.kept as f64 * f64::from(1 << (r.get(0x20) >> 6 & 3)) } else { 0.0 },
    measure: |r, w| {
        let step = [8.75, 17.5, 70.0, 70.0][(r.get(0x23) >> 4 & 3) as usize];
        r.low_first(0x28, &times(turning(w), 1000.0 / step));
        // It counts down as it gets warmer.
        r.set(0x26, whole(25.0 - w.felt[WARM], 8));
        r.set(0x27, 0x0F);
    },
    was_read: |r, at| if at == 0x2D { r.set(0x27, 0) },
    tells: |r| high(r.has(0x22, 8), r.has(0x27, 8)),
    ..DIE
};

const L3GD: Kind = Kind {
    feels: moves,
    is_meter: false,
    dies: &[Die { select: SELECT, out: OUT, alarm: ALARM, ..GYRO }],
};

const LSM9DS1: Kind = Kind {
    feels: all_moves,
    is_meter: false,
    dies: &[
        Die {
            serial: Serial::Plain,
            select: 2,
            out: 4,
            alarm: 6,
            at: |c| Some(0x6A | u8::from(c.is_high(4))),
            start: |r, _| r.put(&[(0x0F, 0x68), (0x1E, 0x38), (0x1F, 0x38), (0x22, 4)]),
            is_fixed: |at| matches!(at, 0x0F | 0x14..=0x1D | 0x26..=0x2D),
            rate: |r| {
                let of = |at| [0.0, 14.9, 59.5, 119.0, 238.0, 476.0, 952.0, 0.0][(r.get(at) >> 5 & 7) as usize];
                f64::max(of(0x10), of(0x20))
            },
            measure: |r, w| {
                let step = [8.75, 17.5, 35.0, 70.0][(r.get(0x10) >> 3 & 3) as usize];
                let full = 1000.0 / [0.061, 0.732, 0.122, 0.244][(r.get(0x20) >> 3 & 3) as usize];
                let (push, turns) = (weight(w), turning(w));
                r.low_first(0x18, &times(turns, 1000.0 / step));
                r.low_first(0x28, &times(push, full));
                r.low_first(0x15, &[(w.felt[WARM] - 25.0) * 16.0]);
                (r.set(0x17, 7), r.set(0x27, 7));
            },
            was_read: |r, at| match at {
                0x1D => (r.clear(0x17, 2), r.clear(0x27, 2)).0,
                0x2D => (r.clear(0x17, 1), r.clear(0x27, 1)).0,
                _ => {}
            },
            tells: |r| high(r.has(0x0C, 3), r.get(0x0C) & r.get(0x17) & 1 != 0 || r.has(0x0C, 2) && r.has(0x17, 2)),
            ..DIE
        },
        Die {
            select: 3,
            out: 5,
            alarm: 7,
            at: |c| Some(0x1C | u8::from(c.is_high(5)) << 1),
            ..MAGNET
        },
    ],
};

/// The LIS3MDL, also in the package of the LSM9DS1.
const MAGNET: Die = Die {
    serial: Serial::Steps,
    is_told_to_step: true,
    at: |c| Some(0x1C | u8::from(c.is_high(OUT)) << 1),
    start: |r, _| r.put(&[(0x0F, 0x3D), (0x20, 0x10), (0x22, 3)]),
    is_fixed: |at| matches!(at, 0x0F | 0x27..=0x2F),
    rate: magnet_rate,
    measure: |r, w| {
        // It is the last thing that they feel.
        let which = if w.felt.len() > 4 { 7 } else { 2 };
        let full = 6842.0 / f64::from((r.get(0x21) >> 5 & 3) as u32 + 1);
        r.low_first(0x28, &times(field(w, which), full / 100.0));
        r.set(0x27, 0x0F);
    },
    was_read: |r, at| if at == 0x2D { r.set(0x27, 0) },
    tells: |r| Some(Drive::of(r.has(0x27, 8))),
    ..DIE
};

const LIS3MDL: Kind =
    Kind { feels: compass, is_meter: false, dies: &[Die { select: SELECT, out: OUT, alarm: ALARM, ..MAGNET }] };

const LIS2MDL: Kind = Kind {
    feels: compass,
    is_meter: false,
    dies: &[Die {
        serial: Serial::Plain,
        select: SELECT,
        // One line for both directions.
        out: 0,
        alarm: ALARM,
        at: |_| Some(0x1E),
        start: |r, _| r.put(&[(0x4F, 0x40), (0x60, 3)]),
        is_fixed: |at| matches!(at, 0x4F | 0x67..=0x6F),
        wrote: |r, at, _| match r.get(0x60) & 3 {
            1 if at == 0x60 => r.once = r.now + 9.4e-3,
            _ => {}
        },
        rate: |r| if r.get(0x60) & 3 == 0 { [10.0, 20.0, 50.0, 100.0][(r.get(0x60) >> 2 & 3) as usize] } else { 0.0 },
        measure: |r, w| {
            r.low_first(0x68, &times(field(w, 2), 10.0 / 1.5));
            r.low_first(0x6E, &[(w.felt[WARM] - 25.0) * 8.0]);
            r.set(0x67, 0x0F);
            if r.get(0x60) & 3 == 1 {
                r.raise(0x60, 3);
            }
        },
        was_read: |r, at| if at == 0x6D { r.set(0x67, 0) },
        tells: |r| high(r.has(0x62, 1), r.has(0x67, 8)),
        ..DIE
    }],
};

const QMC: Kind = Kind {
    feels: compass,
    is_meter: false,
    dies: &[Die {
        alarm: 2,
        at: |_| Some(0x0D),
        start: |r, _| r.put(&[(0x0D, 0xFF), (0x0A, 1)]),
        is_fixed: |at| at < 0x09 || at == 0x0D,
        rate: |r| if r.get(0x09) & 3 == 1 { [10.0, 50.0, 100.0, 200.0][(r.get(0x09) >> 2 & 3) as usize] } else { 0.0 },
        measure: |r, w| {
            let full = if r.get(0x09) >> 4 & 3 == 0 { 120.0 } else { 30.0 };
            r.low_first(0x00, &times(field(w, 2), full));
            r.low_first(0x07, &[(w.felt[WARM] - 25.0) * 100.0]);
            r.raise(0x06, 1);
        },
        was_read: |r, at| if at == 0x05 { r.clear(0x06, 1) },
        tells: |r| high(!r.has(0x0A, 1), r.has(0x06, 1)),
        ..DIE
    }],
};

const HMC: Kind = Kind {
    feels: compass,
    is_meter: false,
    dies: &[Die {
        at: |_| Some(0x1E),
        // Its three letters.
        start: |r, _| r.put(&[(0x00, 0x10), (0x01, 0x20), (0x02, 1), (0x0A, 0x48), (0x0B, 0x34), (0x0C, 0x33)]),
        is_fixed: |at| at > 2,
        wrote: |r, at, _| {
            if at == 2 && r.get(2) & 3 == 1 {
                r.once = r.now + 6e-3;
            }
        },
        rate: |r| match r.get(2) & 3 {
            0 => [0.75, 1.5, 3.0, 7.5, 15.0, 30.0, 75.0, 75.0][(r.get(0) >> 2 & 7) as usize],
            _ => 0.0,
        },
        measure: |r, w| {
            let full = [1370.0, 1090.0, 820.0, 660.0, 440.0, 390.0, 330.0, 230.0][(r.get(1) >> 5) as usize];
            let [x, y, z] = times(field(w, 2), full / 100.0);
            r.high_first(0x03, &[x, z, y]);
            r.set(0x09, 1);
            if r.get(2) & 3 == 1 {
                r.set(2, 3);
            }
        },
        was_read: |r, at| if at == 0x08 { r.set(0x09, 0) },
        ..DIE
    }],
};

const BNO: Kind = Kind {
    feels: all_moves,
    is_meter: false,
    dies: &[Die {
        at: |c| Some(0x28 | u8::from(c.is_high(2))),
        wakes: 0.4,
        start: |r, _| {
            r.put(&[(0x00, 0xA0), (0x01, 0xFB), (0x02, 0x32), (0x03, 0x0F), (0x04, 0x11), (0x05, 0x03), (0x06, 0x15)]);
            r.put(&[(0x36, 0x0F), (0x3B, 0x80), (0x3D, 0x10), (0x41, 0x24)]);
        },
        is_fixed: |at| at < 0x3B && at != 0x07,
        wrote: |r, at, _| {
            if at == 0x3F && r.has(0x3F, 0x20) {
                (r.set(0x3D, 0x10), r.set(0x3E, 0), r.set(0x3B, 0x80), r.set(0x3F, 0)).0
            }
            // From 8 on it works out how it lies.
            r.set(0x39, if r.get(0x3D) & 15 >= 8 { 5 } else { 0 });
            r.set(0x35, if r.get(0x3D) & 15 >= 8 { 0xFF } else { 0 });
        },
        rate: |r| if r.get(0x3D) & 15 == 0 || r.get(0x3E) & 3 == 2 { 0.0 } else { 100.0 },
        measure: |r, w| {
            let set = r.get(0x3B);
            let push = if set & 1 != 0 { 1000.0 } else { 980.665 };
            let turns = if set & 2 != 0 { 900f64.to_radians() } else { 16.0 };
            let angles = if set & 4 != 0 { 900f64.to_radians() } else { 16.0 };
            let (own, spins, north) = (weight(w), turning(w), field(w, 7));
            r.low_first(0x08, &times(own, push));
            r.low_first(0x0E, &times(north, 16.0));
            r.low_first(0x14, &times(spins, turns));
            r.set(0x34, whole(w.felt[WARM], 8));
            if r.get(0x3D) & 15 < 8 {
                return;
            }
            let [side, front, head] = [w.felt[0], w.felt[1], w.felt[7].rem_euclid(360.0)];
            r.low_first(0x1A, &[head * angles, side * angles, front * angles]);
            let half = |a: f64| (a.to_radians() / 2.0).sin_cos();
            // The heading goes round with the clock.
            let ((a, b), (c, d), (e, f)) = (half(side), half(front), half(-head));
            let turned = [b * d * f + a * c * e, a * d * f - b * c * e, b * c * f + a * d * e, b * d * e - a * c * f];
            r.low_first(0x20, &turned.map(|q| q * 16384.0));
            let still = tilted(w, [0.0, 0.0, 1.0]);
            let moved = tilted(w, [0.0, 0.0, w.felt[2] - 1.0]);
            r.low_first(0x28, &times(moved, push));
            r.low_first(0x2E, &times(still, push));
        },
        ..DIE
    }],
};

// Pressure.

fn weather() -> Vec<Feel> {
    vec![warmth(25.0, -40.0, 85.0), Feel { name: word!("Pressure"), unit: "hPa", least: 300.0, most: 1100.0, value: 1013.25 }]
}

/// What makes these numbers of an own piece: temperature by steps, and pressure at 25 °C.
const BMP3: Kind = Kind {
    feels: weather,
    is_meter: false,
    dies: &[Die {
        serial: Serial::Late,
        at: by_strap!(0x76),
        start: |r, name| {
            r.put(&[(0x00, if name.contains("390") { 0x60 } else { 0x50 }), (0x03, 0x10), (0x1C, 2)]);
            // T1 to T3 and P1 to P11. Those left out are 0.
            for (at, word) in [(0x31, 27000_u16), (0x33, 18000), (0x36, 100), (0x38, 16384), (0x3C, 25000)] {
                (r.set(at, u64::from(word & 255)), r.set(at + 1, u64::from(word >> 8))).0
            }
        },
        is_fixed: |at| at < 0x15 || (0x30..=0x57).contains(&at),
        wrote: |r, at, _| match at {
            0x1B if matches!(r.get(0x1B) >> 4 & 3, 1 | 2) => {
                // Once, as long as the wanted steps take.
                let steps = |shift: u32| f64::from(1 << (r.get(0x1C) >> shift & 7).min(5));
                r.once = r.now + 0.234e-3 + 0.392e-3 + 2.02e-3 * steps(0) + 0.163e-3 + 2.02e-3 * steps(3);
            }
            0x7E if r.get(0x7E) == 0xB6 => r.put(&[(0x1B, 0), (0x1C, 2), (0x1D, 0), (0x1F, 0), (0x03, 0x10), (0x19, 0)]),
            _ => {}
        },
        rate: |r| if r.get(0x1B) >> 4 & 3 == 3 { 200.0 / 2f64.powi((r.get(0x1D) & 31).min(17) as i32) } else { 0.0 },
        measure: |r, w| {
            let (warm, press) = (w.feels(0, 0.3, 0.005), w.feels(1, 0.3, 0.01) * 100.0);
            let by_warmth = f64::from(r.pair(0x33)) / f64::from(1 << 30);
            if r.has(0x1B, 2) {
                r.three(0x07, warm / by_warmth + 256.0 * f64::from(r.pair(0x31)));
                r.raise(0x03, 0x40);
            }
            if r.has(0x1B, 1) {
                let step = (f64::from(r.pair(0x36)) - 16384.0) / f64::from(1 << 20);
                r.three(0x04, (press - 8.0 * f64::from(r.pair(0x3C))) / step);
                r.raise(0x03, 0x20);
            }
            r.raise(0x11, 8);
            if matches!(r.get(0x1B) >> 4 & 3, 1 | 2) {
                r.clear(0x1B, 0x30);
            }
        },
        was_read: |r, at| match at {
            0x06 => r.clear(0x03, 0x20),
            0x09 => r.clear(0x03, 0x40),
            0x11 => r.set(0x11, 0),
            _ => {}
        },
        tells: |r| {
            let is_on = r.has(0x11, 8) == r.has(0x19, 2);
            r.has(0x19, 0x40).then(|| if is_on && r.has(0x19, 1) { Drive::Off } else { Drive::of(is_on) })
        },
        ..BOTH
    }],
};

/// The numbers of an own BME680 with which a program works out what it measured. The bytes from 0x89
/// and from 0xE1 on.
const GAS: [[f64; 10]; 3] = [
    // T1 to T3.
    [26000.0, 26400.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    // P1 to P10.
    [36500.0, -10400.0, 88.0, 7000.0, -100.0, 30.0, 40.0, -2000.0, -2500.0, 30.0],
    // H1 to H7.
    [800.0, 1020.0, 0.0, 45.0, 20.0, 120.0, -100.0, 0.0, 0.0, 0.0],
];

/// Finds what a rule turns into a wanted value, if it goes one way only.
fn undo(mut least: f64, mut most: f64, wanted: f64, rule: impl Fn(f64) -> f64) -> f64 {
    let is_up = rule(most) > rule(least);
    for _ in 0..40 {
        let middle = (least + most) / 2.0;
        *(if (rule(middle) > wanted) == is_up { &mut most } else { &mut least }) = middle;
    }
    (least + most) / 2.0
}

fn gas_warmth(raw: f64) -> f64 {
    let [t1, t2, t3, ..] = GAS[0];
    let fine = raw / 131_072.0 - t1 / 8192.0;
    (raw / 16384.0 - t1 / 1024.0) * t2 + fine * fine * t3 * 16.0
}

fn gas_press(raw: f64, fine: f64) -> f64 {
    let [p1, p2, p3, p4, p5, p6, p7, p8, p9, p10] = GAS[1];
    let a = fine / 2.0 - 64000.0;
    let b = a * a * (p6 / 131_072.0) + a * p5 * 2.0;
    let b = b / 4.0 + p4 * 65536.0;
    let a = (p3 * a * a / 16384.0 + p2 * a) / 524_288.0;
    let p = (1_048_576.0 - raw - b / 4096.0) * 6250.0 / ((1.0 + a / 32768.0) * p1);
    let c = (p / 256.0).powi(3) * (p10 / 131_072.0);
    p + (p9 * p * p / 2_147_483_648.0 + p * (p8 / 32768.0) + c + p7 * 128.0) / 16.0
}

fn gas_damp(raw: f64, fine: f64) -> f64 {
    let [h1, h2, h3, h4, h5, h6, h7, ..] = GAS[2];
    let warm = fine / 5120.0;
    let a = raw - (h1 * 16.0 + h3 / 2.0 * warm);
    let b = a * (h2 / 262_144.0 * (1.0 + h4 / 16384.0 * warm + h5 / 1_048_576.0 * warm * warm));
    b + (h6 / 16384.0 + h7 / 2_097_152.0 * warm) * b * b
}

const BME680: Kind = Kind {
    feels: || {
        let mut all = weather();
        all.push(damp(45.0));
        all.push(Feel { name: word!("Resistance to gas"), unit: "kΩ", least: 1.0, most: 500.0, value: 50.0 });
        all
    },
    is_meter: false,
    dies: &[Die {
        at: by_strap!(0x76),
        // Over SPI it has two halves, and only seven bits to say where.
        page: |r, at, is_serial| if !is_serial || at == 0x73 || r.has(0x73, 0x10) { at } else { at | 0x80 },
        start: |r, name| {
            let mut own = [0_u8; 41];
            let mut two = |at: usize, value: f64| own[at..at + 2].copy_from_slice(&(value as i32 as u16).to_le_bytes());
            let [t, p, h] = GAS;
            two(33, t[0]);
            two(1, t[1]);
            two(5, p[0]);
            two(7, p[1]);
            two(11, p[3]);
            two(13, p[4]);
            two(19, p[7]);
            two(21, p[8]);
            two(35, -1000.0);
            two(33, t[0]);
            let one = [(3, t[2]), (9, p[2]), (15, p[6]), (16, p[5]), (23, p[9]), (28, h[2]), (29, h[3]), (30, h[4]),
                (31, h[5]), (32, h[6]), (37, -30.0), (38, 18.0)];
            one.into_iter().for_each(|(at, value)| own[at] = value as i32 as u8);
            let (h1, h2) = (h[0] as u16, h[1] as u16);
            own[25] = (h2 >> 4) as u8;
            own[26] = ((h2 & 15) << 4 | h1 & 15) as u8;
            own[27] = (h1 >> 4) as u8;
            for (k, byte) in own.into_iter().enumerate() {
                let at = if k < 25 { 0x89 + k } else { 0xE1 + k - 25 };
                r.set(at as u8, u64::from(byte));
            }
            r.put(&[(0xD0, 0x61), (0x00, 45), (0x02, 0x10), (0xF0, u64::from(name.contains("688")))]);
        },
        is_fixed: |at| matches!(at, 0x00..=0x2F | 0x80..=0xDF | 0xE1..=0xFF),
        wrote: |r, at, _| match at {
            0x74 if r.get(0x74) & 3 == 1 => {
                let steps = |at, shift: u32| f64::from([0, 1, 2, 4, 8, 16, 16, 16][(r.get(at) >> shift & 7) as usize]);
                let all = steps(0x74, 5) + steps(0x74, 2) + steps(0x72, 0);
                let heats = if r.has(0x71, 0x10) {
                    let set = r.get(0x64);
                    f64::from([1, 4, 16, 64][(set >> 6 & 3) as usize]) * (set & 63) as f64 * 1e-3
                } else {
                    0.0
                };
                r.once = r.now + 1.963e-3 * all + 5e-3 + heats;
                r.set(0x1D, 0x20 | if heats > 0.0 { 0x40 } else { 0 });
            }
            0xE0 if r.get(0xE0) == 0xB6 => (0x50..0x78).chain([0x1D, 0xE0]).for_each(|k| r.set(k, 0)),
            _ => {}
        },
        measure: |r, w| {
            let fine = w.feels(0, 0.3, 0.005) * 5120.0;
            let press = w.feels(1, 0.3, 0.01) * 100.0;
            let humid = w.feels(2, 1.0, 0.02).clamp(0.0, 100.0);
            let warm = undo(0.0, 1_048_575.0, fine, gas_warmth).round();
            // What the program will work out from it.
            let fine = gas_warmth(warm);
            let press = undo(100_000.0, 800_000.0, press, |raw| gas_press(raw, fine)).round() as u64;
            let humid = undo(0.0, 65535.0, humid, |raw| gas_damp(raw, fine)).round() as u64;
            let warm = warm as u64;
            for (at, value) in [(0x1F, press), (0x22, warm)] {
                r.set(at, value >> 12);
                r.set(at + 1, value >> 4 & 255);
                r.set(at + 2, (value & 15) << 4);
            }
            r.set(0x25, humid >> 8);
            r.set(0x26, humid & 255);
            if r.has(0x71, 0x10) {
                // Whichever of its ranges fits, with the exact factor of each.
                let ohms = w.feels(3, 0.0, 0.05) * 1000.0;
                // The BME688 has another formula, and other registers for it.
                let is_newer = r.get(0xF0) != 0;
                let of = |range: i32, raw: f64| match is_newer {
                    true => 262144e6 / 2f64.powi(range) / (4096.0 + 3.0 * (raw - 512.0)),
                    false => 8e6 / 2f64.powi(range) / ((raw - 512.0) / 1340.0 + 1.0),
                };
                let range = (0..16).rev().find(|k| of(*k, 200.0) >= ohms).unwrap_or(0);
                let raw = undo(0.0, 1023.0, ohms, |raw| of(range, raw)).round() as u64;
                let at = if is_newer { 0x2C } else { 0x2A };
                r.set(at, raw >> 2);
                r.set(at + 1, (raw & 3) << 6 | 0x30 | range as u64);
            } else {
                r.set(0x2B, 0);
                r.set(0x2D, 0);
            }
            r.set(0x1D, 0x80);
            r.clear(0x74, 3);
        },
        ..Die { alarm: NONE, ..BOTH }
    }],
};

const LPS22: Kind = Kind {
    feels: weather,
    is_meter: false,
    dies: &[Die {
        at: |c| Some(0x5C | u8::from(c.is_high(OUT))),
        start: |r, name| {
            let own = if name.contains("22HH") || name.contains("27HH") { 0xB3 } else { 0xB1 };
            r.put(&[(0x0F, own), (0x11, 0x10)]);
        },
        is_fixed: |at| matches!(at, 0x0F | 0x24..=0x2C),
        wrote: |r, at, _| {
            if at == 0x11 && r.has(0x11, 4) {
                r.set(0x10, 0);
                r.set(0x11, 0x10);
                r.set(0x12, 0);
            } else if at == 0x11 && r.has(0x11, 1) {
                r.once = r.now + 0.014;
            }
        },
        rate: |r| [0.0, 1.0, 10.0, 25.0, 50.0, 75.0, 100.0, 200.0][(r.get(0x10) >> 4 & 7) as usize],
        measure: |r, w| {
            let (warm, press) = (w.feels(0, 0.4, 0.01), w.feels(1, 0.3, 0.008));
            r.three(0x28, press * 4096.0);
            r.low_first(0x2B, &[warm * 100.0]);
            r.set(0x27, 3);
            r.clear(0x11, 1);
        },
        was_read: |r, at| match at {
            0x2A => r.clear(0x27, 1),
            0x2C => r.clear(0x27, 2),
            _ => {}
        },
        tells: |r| high(r.has(0x12, 4), r.has(0x27, 1)),
        ..BOTH
    }],
};

const LPS25: Kind = Kind {
    feels: weather,
    is_meter: false,
    dies: &[Die {
        serial: Serial::Steps,
        is_told_to_step: true,
        at: |c| Some(0x5C | u8::from(c.is_high(OUT))),
        start: |r, _| r.put(&[(0x0F, 0xBD), (0x10, 5)]),
        is_fixed: |at| matches!(at, 0x0F | 0x25..=0x2C),
        wrote: |r, at, _| {
            if at == 0x21 && r.has(0x21, 1) {
                r.once = r.now + 0.04;
            }
        },
        rate: |r| if r.has(0x20, 0x80) { [0.0, 1.0, 7.0, 12.5, 25.0, 0.0, 0.0, 0.0][(r.get(0x20) >> 4 & 7) as usize] } else { 0.0 },
        measure: |r, w| {
            let (warm, press) = (w.feels(0, 0.4, 0.01), w.feels(1, 0.3, 0.01));
            r.three(0x28, press * 4096.0);
            r.low_first(0x2B, &[(warm - 42.5) * 480.0]);
            r.set(0x27, 3);
            r.clear(0x21, 1);
        },
        was_read: |r, at| match at {
            0x2A => r.clear(0x27, 2),
            0x2C => r.clear(0x27, 1),
            _ => {}
        },
        tells: |r| high(r.has(0x23, 1), r.has(0x27, 2)),
        ..BOTH
    }],
};

const MPL: Kind = Kind {
    feels: weather,
    is_meter: false,
    dies: &[Die {
        at: |_| Some(0x60),
        start: |r, _| r.set(0x0C, 0xC4),
        is_fixed: |at| at < 0x0D,
        wrote: |r, at, _| {
            if at == 0x26 && r.has(0x26, 4) {
                r.set(0x26, 0);
            } else if at == 0x26 && r.has(0x26, 2) {
                r.once = r.now + 2e-3 + 4e-3 * f64::from(1 << (r.get(0x26) >> 3 & 7));
            }
        },
        rate: |r| if r.has(0x26, 1) { 1.0 / f64::from(1 << (r.get(0x27) & 15)) } else { 0.0 },
        measure: |r, w| {
            let (warm, press) = (w.feels(0, 0.5, 0.05), w.feels(1, 0.5, 0.015));
            let value = match r.has(0x26, 0x80) {
                true => 44330.77 * (1.0 - (press / 1013.26).powf(0.190_263_2)) * 256.0,
                false => press * 100.0 * 64.0,
            };
            let value = whole(value, 24) & !15;
            r.set(0x01, value >> 16);
            r.set(0x02, value >> 8 & 255);
            r.set(0x03, value & 255);
            r.high_first(0x04, &[(warm * 16.0).round() * 16.0]);
            r.set(0x00, 0x0E);
            r.set(0x06, 0x0E);
            r.clear(0x26, 2);
        },
        was_read: |r, at| if at == 0x01 || at == 0x05 { (r.set(0x00, 0), r.set(0x06, 0)).0 },
        ..DIE
    }],
};

// Warmth.

/// Registers of two bytes.
pub const WORDS: Die = Die { wide: |_| 2, next: |at| at, ..DIE };

fn plain_warmth() -> Vec<Feel> {
    vec![warmth(25.0, -55.0, 150.0)]
}

const TMP117: Kind = Kind {
    feels: plain_warmth,
    is_meter: false,
    dies: &[Die {
        at: |c| Some(0x48 | c.strap(2)),
        start: |r, name| {
            let own = if name.contains("116") { 0x1116 } else if name.contains("119") { 0x2117 } else { 0x0117 };
            r.put(&[(0, 0x8000), (1, 0x0220), (2, 0x6000), (3, 0x8000), (0x0F, own)]);
        },
        is_fixed: |at| matches!(at, 0 | 0x0F),
        wrote: |r, at, before| match r.get(1) {
            set if at == 1 => {
                let set = if set & 2 != 0 { 0x0220 } else { set & 0x0FFC | before & 0xF000 };
                r.set(1, set);
                if set >> 10 & 3 == 3 {
                    r.once = r.now + 0.0155 * [1.0, 8.0, 32.0, 64.0][(set >> 5 & 3) as usize];
                }
            }
            _ => {}
        },
        rate: |r| {
            let set = r.get(1);
            let least = 0.0155 * [1.0, 8.0, 32.0, 64.0][(set >> 5 & 3) as usize];
            let wanted = [0.0155, 0.125, 0.25, 0.5, 1.0, 4.0, 8.0, 16.0][(set >> 7 & 7) as usize];
            if matches!(set >> 10 & 3, 1 | 3) { 0.0 } else { 1.0 / f64::max(least, wanted) }
        },
        measure: |r, w| {
            let raw = (w.feels(0, 0.05, 0.004) * 128.0).floor() + f64::from(r.get(7) as u16 as i16);
            r.set(0, whole(raw, 16));
            r.raise(1, 0x2000);
            if r.get(1) >> 10 & 3 == 3 {
                r.set(1, r.get(1) & !0x0C00 | 0x0400);
            }
        },
        was_read: |r, at| if at < 2 { r.clear(1, 0x2000) },
        ..WORDS
    }],
};

const TMP421: Kind = Kind {
    feels: || vec![warmth(25.0, -40.0, 125.0), Feel { name: word!("Temperature at its diode"), ..warmth(25.0, -40.0, 125.0) }],
    is_meter: false,
    dies: &[Die {
        // Open pins count too.
        at: |c| {
            Some(match (c.is_used(3).then(|| c.is_high(3)), c.is_used(2).then(|| c.is_high(2))) {
                (None, None) => 0x2A,
                (None, Some(low)) => 0x1C | u8::from(low),
                (Some(top), None) => 0x1E | u8::from(top),
                (Some(top), Some(low)) => 0x4C | u8::from(top) << 1 | u8::from(low),
            })
        },
        start: |r, name| {
            let own = (0x21..=0x23).find(|k| name.contains(&format!("42{}", k & 15)));
            r.put(&[(0x0B, 7), (0xFE, 0x55), (0xFF, own.unwrap_or(0x41)), (0x0A, 0x1C)]);
        },
        is_fixed: |at| at < 0x09 || matches!(at, 0x10..=0x13 | 0xFE | 0xFF),
        wrote: |r, at, _| {
            if at == 0x0F {
                r.once = r.now + 0.115;
            }
        },
        rate: |r| if r.has(0x09, 0x40) { 0.0 } else { [0.0625, 0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0][(r.get(0x0B) & 7) as usize] },
        measure: |r, w| {
            let moves = if r.has(0x09, 4) { 64.0 } else { 0.0 };
            let own = w.feels(0, 0.5, 0.02);
            let far = [0, 1, 2].map(|_| w.feels(1, 0.5, 0.02));
            for (k, warm) in (0..).zip([own, far[0], far[1], far[2]]) {
                let word = whole(((warm + moves) * 16.0).floor() * 16.0, 16);
                r.set(k, word >> 8);
                r.set(0x10 + k, word & 255);
            }
        },
        ..DIE
    }],
};

const HDC: Kind = Kind {
    feels: || vec![warmth(25.0, -40.0, 125.0), damp(45.0)],
    is_meter: false,
    dies: &[Die {
        at: |c| Some(if c.is_called("1080") { 0x40 } else { 0x40 | u8::from(c.is_high(2)) | u8::from(c.is_high(3)) << 1 }),
        next: |at| if at == 0 { 1 } else { at },
        wakes: 0.015,
        start: |r, name| {
            let own = if name.contains("1080") { 0x1050 } else { 0x1000 };
            r.put(&[(2, 0x1000), (0xFB, 0x1234), (0xFC, 0x5678), (0xFD, 0x9A00), (0xFE, 0x5449), (0xFF, own)]);
        },
        is_fixed: |at| at != 2,
        wrote: |r, _, _| r.set(2, r.get(2) & 0x3700),
        rate: |_| 100.0,
        measure: |r, w| {
            let (warm, damp) = (w.feels(0, 0.15, 0.01), w.feels(1, 1.0, 0.05).clamp(0.0, 99.9));
            r.set(0, ((warm + 40.0) / 165.0 * 65536.0).clamp(0.0, 65535.0) as u64 & !3);
            r.set(1, (damp / 100.0 * 65536.0) as u64 & !3);
        },
        ..WORDS
    }],
};

// Light.

fn lux() -> Vec<Feel> {
    vec![Feel { name: word!("Light"), unit: "lx", least: 0.0, most: 100_000.0, value: 300.0 }]
}

const MAX44009: Kind = Kind {
    feels: lux,
    is_meter: false,
    dies: &[Die {
        at: |c| Some(0x4A | u8::from(c.is_high(2))),
        start: |r, _| r.put(&[(2, 3), (5, 0xFF), (7, 0xFF)]),
        is_fixed: |at| matches!(at, 0 | 3 | 4),
        rate: |r| {
            // It chooses its time by itself, unless it is told one.
            let set = r.get(2);
            let time = if set & 0x40 != 0 { 0.8 / f64::from(1 << (set & 7)) } else { 0.1 };
            if set & 0x80 != 0 { 1.0 / time } else { 1.25 }
        },
        measure: |r, w| {
            let steps = (w.felt[0] * (1.0 + 0.05 * w.own(0)) / 0.045).max(0.0);
            let power = (0..14).find(|k| steps / 2f64.powi(*k) < 255.5).unwrap_or(14);
            let part = (steps / 2f64.powi(power)).round().min(255.0) as u64;
            r.set(3, (power as u64) << 4 | part >> 4);
            r.set(4, part & 15);
        },
        ..DIE
    }],
};

const OPT3001: Kind = Kind {
    feels: lux,
    is_meter: false,
    dies: &[Die {
        at: |c| Some(0x44 | c.strap(2)),
        start: |r, _| r.put(&[(1, 0xC810), (2, 0xC000), (3, 0xBFFF), (0x7E, 0x5449), (0x7F, 0x3001)]),
        is_fixed: |at| matches!(at, 0 | 0x7E | 0x7F),
        wrote: |r, at, _| {
            if at == 1 && r.get(1) >> 9 & 3 == 1 {
                r.once = r.now + if r.has(1, 0x800) { 0.8 } else { 0.1 };
            }
        },
        rate: |r| match r.get(1) {
            set if set & 0x400 == 0 => 0.0,
            set => if set & 0x800 != 0 { 1.25 } else { 10.0 },
        },
        measure: |r, w| {
            let steps = (w.felt[0] * (1.0 + 0.05 * w.own(0)) * 100.0).max(0.0);
            let fixed = Some((r.get(1) >> 12) as i32).filter(|k| *k < 12);
            let fits = |k: &i32| steps / 2f64.powi(*k) < 4095.5;
            let power = fixed.unwrap_or_else(|| (0..12).find(fits).unwrap_or(11));
            let part = (steps / 2f64.powi(power)).round().min(4095.0) as u64;
            r.set(0, (power as u64) << 12 | part);
            r.raise(1, 0x80);
            if r.get(1) >> 9 & 3 == 1 {
                r.clear(1, 0x600);
            }
        },
        was_read: |r, at| if at == 1 { r.clear(1, 0x80) },
        ..WORDS
    }],
};

const VEML: Kind = Kind {
    feels: lux,
    is_meter: false,
    dies: &[Die {
        at: |c| Some(if c.is_called("6030") && c.is_high(2) { 0x48 } else { 0x10 }),
        is_little: true,
        start: |r, _| r.put(&[(0, 1), (7, 0xC481)]),
        is_fixed: |at| at > 3,
        rate: |r| if r.has(0, 1) { 0.0 } else { 1.0 / veml_time(r) },
        measure: |r, w| {
            let gain = [1.0, 2.0, 0.125, 0.25][(r.get(0) >> 11 & 3) as usize];
            let step = 0.0042 * (0.8 / veml_time(r)) * (2.0 / gain);
            let steps = (w.felt[0] * (1.0 + 0.05 * w.own(0)) / step).round().clamp(0.0, 65535.0);
            // The other one sees more of the light that people don't.
            r.set(4, steps as u64);
            r.set(5, (steps * 1.8).min(65535.0) as u64);
        },
        ..WORDS
    }],
};

/// How long it gathers light.
fn veml_time(r: &Regs) -> f64 {
    match r.get(0) >> 6 & 15 {
        12 => 0.025,
        8 => 0.05,
        1 => 0.2,
        2 => 0.4,
        3 => 0.8,
        _ => 0.1,
    }
}

// Angles.

fn angle() -> Vec<Feel> {
    vec![Feel { name: word!("Turned"), unit: "°", least: 0.0, most: 360.0, value: 0.0 }]
}

const MT6701: Kind = Kind {
    feels: angle,
    is_meter: false,
    dies: &[Die {
        at: |_| Some(0x06),
        is_fixed: |at| at < 5,
        rate: |_| 1000.0,
        measure: |r, w| {
            let part = (w.feels(0, 0.0, 0.01) / 360.0).rem_euclid(1.0);
            let word = (part * 16384.0) as u64;
            r.set(3, word >> 6);
            r.set(4, (word & 63) << 2);
        },
        ..DIE
    }],
};

const AS5600: Kind = Kind {
    feels: angle,
    is_meter: false,
    dies: &[Die {
        at: |_| Some(0x36),
        // The angle stays where it is, so that it can be read again and again.
        next: |at| match at {
            0x0D | 0x0F | 0x1C => at - 1,
            _ => at + 1,
        },
        // A magnet is there, as strong as it should be.
        start: |r, _| r.put(&[(0x0B, 0x20), (0x1A, 128), (0x1B, 0x07), (0x1C, 0xD0)]),
        is_fixed: |at| matches!(at, 0x0B..=0x1C),
        rate: |_| 1000.0,
        measure: |r, w| {
            let raw = ((w.feels(0, 0.0, 0.03) / 360.0).rem_euclid(1.0) * 4096.0) as u64;
            r.set(0x0C, raw >> 8);
            r.set(0x0D, raw & 255);
            let of = |at| r.get(at) << 8 & 0xF00 | r.get(at + 1);
            let (from, to) = (of(1), of(3));
            let wide = if to == from { 4096 } else { (to + 4096 - from) % 4096 };
            let moved = ((raw + 4096 - from) % 4096 * 4096 / wide).min(4095);
            r.set(0x0E, moved >> 8);
            r.set(0x0F, moved & 255);
        },
        ..DIE
    }],
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slave::tests::Line;

    fn low(bytes: &[u8]) -> Vec<f64> {
        bytes.chunks(2).map(|b| f64::from(i16::from_le_bytes([b[0], b[1]]))).collect()
    }

    fn high(bytes: &[u8]) -> Vec<f64> {
        bytes.chunks(2).map(|b| f64::from(i16::from_be_bytes([b[0], b[1]]))).collect()
    }

    fn near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() <= by, "{a} instead of {b}");
    }

    #[test]
    fn each_says_who_it_is() {
        for (name, address, at, own) in [
            ("LIS3DHTR", 0x18, 0x0F, 0x33),
            ("LIS2DW12TR", 0x18, 0x0F, 0x44),
            ("LSM6DS3TR-C", 0x6A, 0x0F, 0x6A),
            ("LSM6DSOTR", 0x6A, 0x0F, 0x6C),
            ("BMI270", 0x68, 0x00, 0x24),
            ("BMI160", 0x68, 0x00, 0xD1),
            ("MPU-9250", 0x68, 0x75, 0x71),
            ("ICM-20948", 0x68, 0x00, 0xEA),
            ("ADXL345BCCZ", 0x53, 0x00, 0xE5),
            ("MMA8451QR1", 0x1C, 0x0D, 0x1A),
            ("LSM303CTR", 0x1D, 0x0F, 0x41),
            ("LSM303CTR", 0x1E, 0x0F, 0x3D),
            ("LSM9DS0TR", 0x1E, 0x0F, 0x49),
            ("LSM9DS1TR", 0x1C, 0x0F, 0x3D),
            ("BNO055", 0x28, 0x00, 0xA0),
            ("BMP388", 0x76, 0x00, 0x50),
            ("BMP390L", 0x76, 0x00, 0x60),
            ("BME680", 0x76, 0xD0, 0x61),
            ("LPS22HHTR", 0x5C, 0x0F, 0xB3),
            ("LPS22HBTR", 0x5C, 0x0F, 0xB1),
            ("MPL3115A2", 0x60, 0x0C, 0xC4),
            ("QMC5883L", 0x0D, 0x0D, 0xFF),
        ] {
            assert_eq!(Line::new(name).read(address, &[at], 1), [own], "{name}");
        }
        assert_eq!(Line::new("TMP117NAIDRVR").read(0x48, &[0x0F], 2), [0x01, 0x17]);
        assert_eq!(Line::new("OPT3001DNPR").read(0x44, &[0x7E], 2), [0x54, 0x49]);
    }

    #[test]
    fn like_ones_differ_in_what_the_makers_say() {
        // At 16 g, with 8 bits only in the last two.
        for (name, full) in [("LIS3DHTR", 4000.0 / 3.0), ("LIS2DE12TR", 1280.0)] {
            let mut line = Line::new(name);
            line.write(0x18, &[0x20, 0x57]);
            line.write(0x18, &[0x23, 0xB8]);
            line.rests(0.1);
            near(low(&line.read(0x18, &[0xA8], 6))[2], full, 40.0);
        }
        // 25 °C are zero here, and not 21 °C.
        let mut line = Line::new("ICM-20602");
        line.chip.feel(WARM, 25.0);
        line.write(0x68, &[0x6B, 1]);
        line.rests(0.1);
        near(high(&line.read(0x68, &[0x41], 2))[0], 0.0, 40.0);
        let mut line = Line::new("HDC1010YPAR");
        line.edge(3, true);
        assert_eq!(line.chip.addresses(), [0x42]);
        let mut line = Line::new("VEML6030");
        line.edge(2, true);
        assert_eq!(line.chip.addresses(), [0x48]);
        assert_eq!(Line::new("LSM6DSTTR").read(0x6A, &[0x0F], 1), [0x6D]);
    }

    #[test]
    fn those_for_motion_feel_the_same() {
        // How to wake each, where its three axes stand, and how many steps a g has.
        type Row = (&'static str, u8, &'static [[u8; 2]], u8, f64);
        let all: [Row; 7] = [
            ("LIS3DHTR", 0x18, &[[0x20, 0x57], [0x23, 0x88]], 0xA8, 16384.0),
            ("LIS2DW12TR", 0x18, &[[0x20, 0x54]], 0x28, 16384.0),
            ("LSM6DSLTR", 0x6A, &[[0x10, 0x40]], 0x28, 16393.0),
            ("BMI160", 0x68, &[[0x7E, 0x11]], 0x12, 16384.0),
            ("ADXL345", 0x53, &[[0x2D, 8]], 0x32, 256.0),
            ("LSM303C", 0x1D, &[[0x20, 0x37]], 0x28, 16393.0),
            ("LSM9DS0", 0x1E, &[[0x20, 0x57]], 0xA8, 16393.0),
        ];
        for (name, address, wakes, at, full) in all {
            let mut line = Line::new(name);
            line.chip.feel(0, 30.0);
            wakes.iter().for_each(|pair| assert_eq!(line.write(address, pair), 3, "{name}"));
            line.rests(0.2);
            let own = low(&line.read(address, &[at], 6));
            for (value, real) in own.iter().zip([0.0, 0.5, 0.866]) {
                near(value / full, real, 0.02);
            }
        }
    }

    #[test]
    fn a_bmi270_needs_its_program() {
        let mut line = Line::new("BMI270");
        for pair in [[0x7C, 0], [0x59, 0], [0x7D, 0x0E]] {
            line.write(0x68, &pair);
        }
        line.write(0x68, &[0x59, 1]);
        line.rests(0.1);
        assert_eq!(line.read(0x68, &[0x21], 1), [2]);
        assert_eq!(line.read(0x68, &[0x0C], 6), [0; 6]);
        line.write(0x68, &[0x59, 0]);
        for _ in 0..256 {
            line.write(0x68, &[&[0x5E][..], &[7; 32]].concat());
        }
        line.write(0x68, &[0x59, 1]);
        assert_eq!(line.read(0x68, &[0x21], 1), [1]);
        // 100 times a second, told at its pin.
        line.write(0x68, &[0x53, 0x0A]);
        line.write(0x68, &[0x58, 4]);
        line.chip.feel(6, 90.0);
        line.rests(0.1);
        assert_eq!(line.drive(ALARM), Drive::High);
        near(low(&line.read(0x68, &[0x0C], 6))[2] / 4096.0, 1.0, 0.02);
        near(low(&line.read(0x68, &[0x12], 6))[2] / 16.384, 90.0, 2.0);
        assert_eq!(line.drive(ALARM), Drive::Low);
    }

    #[test]
    fn a_compass_hides_behind_an_mpu9250() {
        let mut line = Line::new("MPU9250");
        assert_eq!(line.write(0x0C, &[0]), 0);
        line.write(0x68, &[0x37, 2]);
        assert_eq!(line.read(0x0C, &[0], 1), [0x48]);
        line.write(0x0C, &[0x0A, 0x16]);
        line.chip.feel(7, 90.0);
        line.rests(0.1);
        assert_eq!(line.read(0x0C, &[2], 1), [1]);
        let own = low(&line.read(0x0C, &[3], 7)[..6]);
        // Its y is the x of the others.
        near(own[0] * 0.15 * (1.0 + 48.0 / 256.0), 20.0, 3.0);
        near(own[1] * 0.15 * (1.0 + 48.0 / 256.0), 0.0, 3.0);
    }

    /// Speaks over SPI, and gives what came back.
    fn swap(line: &mut Line, select: usize, out: usize, bytes: &[u8]) -> Vec<u8> {
        line.edge(1, false);
        line.edge(select, false);
        let own = bytes.iter().map(|byte| {
            let got = (0..8).rev().fold(0, |got, k| {
                line.edge(0, byte >> k & 1 != 0);
                line.rests(1e-7);
                let seen = u8::from(line.drive(out) == Drive::High);
                line.edge(1, true);
                line.rests(1e-7);
                line.edge(1, false);
                got << 1 | seen
            });
            got
        });
        let own = own.collect();
        line.edge(select, true);
        own
    }

    #[test]
    fn they_speak_over_spi_too() {
        let mut line = Line::new("LSM6DSL");
        assert_eq!(swap(&mut line, 3, 2, &[0x8F, 0]), [0, 0x6A]);
        swap(&mut line, 3, 2, &[0x10, 0x40]);
        line.rests(0.1);
        near(low(&swap(&mut line, 3, 2, &[0xA8, 0, 0, 0, 0, 0, 0])[1..])[2] / 16393.0, 1.0, 0.02);
        // With a byte that says nothing first.
        let mut line = Line::new("BMP388");
        assert_eq!(swap(&mut line, 3, 2, &[0x80, 0, 0])[2], 0x50);
        // Two in the same package.
        let mut line = Line::new("LSM9DS0");
        assert_eq!(swap(&mut line, 2, 4, &[0x8F, 0])[1], 0xD4);
        assert_eq!(swap(&mut line, 3, 5, &[0x8F, 0])[1], 0x49);
        // The second half of its registers is reached another way.
        let mut line = Line::new("BME680");
        assert_eq!(swap(&mut line, 3, 2, &[0xD0, 0])[1], 0x61);
        for (name, own) in [("BME680", 0), ("BME688", 1)] {
            assert_eq!(Line::new(name).read(0x76, &[0xF0], 1)[0], own);
        }
    }

    #[test]
    fn a_bmp388_tells_the_pressure() {
        let mut line = Line::new("BMP388");
        line.chip.feel(0, 31.0);
        line.chip.feel(1, 950.0);
        line.write(0x76, &[0x1B, 0x13]);
        assert_eq!(line.read(0x76, &[0x03], 1)[0] & 0x60, 0);
        line.rests(0.05);
        assert_eq!(line.read(0x76, &[0x03], 1)[0] & 0x60, 0x60);
        let own = line.read(0x76, &[0x04], 6);
        let raw = |k: usize| f64::from(u32::from_le_bytes([own[k], own[k + 1], own[k + 2], 0]));
        let set = line.read(0x76, &[0x31], 21);
        let word = |k: usize| f64::from(u16::from_le_bytes([set[k], set[k + 1]]));
        // As the maker's program does it, with floating point.
        let part = raw(3) - word(0) * 256.0;
        let warm = part * word(2) / 2f64.powi(30) + part * part * f64::from(set[4] as i8) / 2f64.powi(48);
        near(warm, 31.0, 0.7);
        let step = (word(5) as u16 as i16 as f64 - 16384.0) / 2f64.powi(20);
        let by_warmth = (word(7) as u16 as i16 as f64 - 16384.0) / 2f64.powi(29);
        near(word(11) * 8.0 + raw(0) * (step + by_warmth * warm), 95_000.0, 80.0);
    }

    #[test]
    fn a_bme680_tells_the_air() {
        let mut line = Line::new("BME680");
        for (k, value) in [(0, 18.0), (1, 990.0), (2, 61.0), (3, 120.0)] {
            line.chip.feel(k, value);
        }
        for pair in [[0x72, 1], [0x64, 0x59], [0x5A, 0x70], [0x71, 0x10], [0x74, 0x25]] {
            line.write(0x76, &pair);
        }
        assert_eq!(line.read(0x76, &[0x1D], 1)[0] & 0x80, 0, "it still measures");
        line.rests(0.2);
        let own = line.read(0x76, &[0x1D], 15);
        assert_eq!(own[0], 0x80);
        let set = [line.read(0x76, &[0x89], 25), line.read(0x76, &[0xE1], 16)].concat();
        let two = |k: usize| f64::from(i16::from_le_bytes([set[k], set[k + 1]]));
        let free = |k: usize| f64::from(u16::from_le_bytes([set[k], set[k + 1]]));
        let one = |k: usize| f64::from(set[k] as i8);
        let twenty = |k: usize| f64::from(u32::from(own[k]) << 12 | u32::from(own[k + 1]) << 4 | u32::from(own[k + 2]) >> 4);
        let raw = twenty(5);
        let a = (raw / 16384.0 - free(33) / 1024.0) * two(1);
        let b = raw / 131_072.0 - free(33) / 8192.0;
        let fine = a + b * b * one(3) * 16.0;
        near(fine / 5120.0, 18.0, 0.7);
        let a = fine / 2.0 - 64000.0;
        let b = a * a * (one(16) / 131_072.0) + a * two(13) * 2.0;
        let b = b / 4.0 + two(11) * 65536.0;
        let a = (one(9) * a * a / 16384.0 + two(7) * a) / 524_288.0;
        let p = (1_048_576.0 - twenty(2) - b / 4096.0) * 6250.0 / ((1.0 + a / 32768.0) * free(5));
        let c = (p / 256.0).powi(3) * (f64::from(set[23]) / 131_072.0);
        let p = p + (two(21) * p * p / 2_147_483_648.0 + p * (two(19) / 32768.0) + c + one(15) * 128.0) / 16.0;
        near(p, 99_000.0, 80.0);
        let warm = fine / 5120.0;
        let (h1, h2) = (u32::from(set[27]) << 4 | u32::from(set[26]) & 15, u32::from(set[25]) << 4 | u32::from(set[26]) >> 4);
        let a = f64::from(u16::from_be_bytes([own[8], own[9]])) - (f64::from(h1) * 16.0 + one(28) / 2.0 * warm);
        let b = a * f64::from(h2) / 262_144.0 * (1.0 + one(29) / 16384.0 * warm + one(30) / 1_048_576.0 * warm * warm);
        near(b + (f64::from(set[31]) / 16384.0 + one(32) / 2_097_152.0 * warm) * b * b, 61.0, 2.5);
        // Warm enough, and there.
        assert_eq!(own[14] & 0x30, 0x30);
        let raw = f64::from(u16::from(own[13]) << 2 | u16::from(own[14]) >> 6);
        let ohms = 1.0 / (0.000_000_125 * f64::from(1 << (own[14] & 15)) * ((raw - 512.0) / 1340.0 + 1.0));
        near(ohms, 120e3, 400.0);
    }

    #[test]
    fn those_for_warmth_and_light_tell_it() {
        let mut line = Line::new("TMP117");
        line.chip.feel(0, -12.5);
        line.rests(2.0);
        near(high(&line.read(0x48, &[0], 2))[0] / 128.0, -12.5, 0.15);
        // One with both of its pins open, and one with a diode.
        let mut line = Line::new("TMP421AIDCNT");
        assert_eq!(line.chip.addresses(), [0x4C]);
        line.chip.feel(1, 80.0);
        line.rests(1.0);
        near(f64::from(line.read(0x4C, &[1], 1)[0]), 80.0, 1.6);
        line.chip.wires(&[true, true, false, false]);
        assert_eq!(line.chip.addresses(), [0x2A]);
        let mut line = Line::new("HDC1080DMBR");
        let own = line.read(0x40, &[0], 4);
        near(f64::from(u16::from_be_bytes([own[0], own[1]])) / 65536.0 * 165.0 - 40.0, 25.0, 0.4);
        near(f64::from(u16::from_be_bytes([own[2], own[3]])) / 655.36, 45.0, 2.5);
        let mut line = Line::new("MAX44009EDT+T");
        line.chip.feel(0, 1000.0);
        line.rests(1.0);
        let (a, b) = (line.read(0x4A, &[3], 1)[0], line.read(0x4A, &[4], 1)[0]);
        near(f64::from(a << 4 | b & 15) * f64::from(1 << (a >> 4)) * 0.045, 1000.0, 120.0);
        let mut line = Line::new("OPT3001");
        line.write(0x44, &[1, 0xCC, 0x10]);
        line.rests(1.0);
        let own = u16::from_be_bytes(line.read(0x44, &[0], 2).try_into().unwrap());
        near(0.01 * f64::from(1 << (own >> 12)) * f64::from(own & 0xFFF), 300.0, 33.0);
    }

    #[test]
    fn those_for_angles_tell_it() {
        let mut line = Line::new("AS5600-ASOM");
        line.chip.feel(0, 90.0);
        line.rests(0.01);
        near(f64::from(u16::from_be_bytes(line.read(0x36, &[0x0C], 2).try_into().unwrap())), 1024.0, 2.0);
        let mut line = Line::new("MT6701CT-STD");
        line.chip.feel(0, 90.0);
        line.rests(0.01);
        let own = line.read(0x06, &[3], 2);
        near(f64::from(u16::from(own[0]) << 6 | u16::from(own[1]) >> 2), 4096.0, 4.0);
    }
}

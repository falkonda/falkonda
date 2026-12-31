//! The pins of the first ESP32, the C6, C3, H2, S2 and S3 and of the modules with them, as symbols and footprints call them.

use super::model::Model;

/// What a pad of it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pad {
    Pin(usize),
    Reset,
    Quartz,
}

/// Pins that have another name than their number, in the ESP32-C6.
const NAMES: &[(&str, usize)] = &[
    ("XTAL_32K_P", 0),
    ("XTAL_32K_N", 1),
    ("MTMS", 4),
    ("MTDI", 5),
    ("MTCK", 6),
    ("MTDO", 7),
    ("USB_D-", 12),
    ("USB_D+", 13),
    ("TXD0", 16),
    ("U0TXD", 16),
    ("TXD", 16),
    ("RXD0", 17),
    ("U0RXD", 17),
    ("RXD", 17),
    ("SDIO_CMD", 18),
    ("SDIO_CLK", 19),
    ("SDIO_DATA0", 20),
    ("SDIO_DATA1", 21),
    ("SDIO_DATA2", 22),
    ("SDIO_DATA3", 23),
];

/// And in the ESP32-C3.
const NAMES_C3: &[(&str, usize)] = &[
    ("XTAL_32K_P", 0),
    ("XTAL_32K_N", 1),
    ("MTMS", 4),
    ("MTDI", 5),
    ("MTCK", 6),
    ("MTDO", 7),
    ("USB_D-", 18),
    ("USB_D+", 19),
    ("RXD0", 20),
    ("U0RXD", 20),
    ("RXD", 20),
    ("TXD0", 21),
    ("U0TXD", 21),
    ("TXD", 21),
];

/// And in the ESP32-H2.
const NAMES_H2: &[(&str, usize)] = &[
    ("MTMS", 2),
    ("MTDO", 3),
    ("MTCK", 4),
    ("MTDI", 5),
    ("XTAL_32K_P", 13),
    ("XTAL_32K_N", 14),
    ("RXD0", 23),
    ("U0RXD", 23),
    ("RXD", 23),
    ("TXD0", 24),
    ("U0TXD", 24),
    ("TXD", 24),
    ("USB_D-", 26),
    ("USB_D+", 27),
];

/// And in the ESP32-S3.
const NAMES_S3: &[(&str, usize)] = &[
    ("XTAL_32K_P", 15),
    ("XTAL_32K_N", 16),
    ("USB_D-", 19),
    ("USB_D+", 20),
    ("SPICS1", 26),
    ("SPIHD", 27),
    ("SPIWP", 28),
    ("SPICS0", 29),
    ("SPICLK", 30),
    ("SPIQ", 31),
    ("SPID", 32),
    ("MTCK", 39),
    ("MTDO", 40),
    ("MTDI", 41),
    ("MTMS", 42),
    ("TXD0", 43),
    ("U0TXD", 43),
    ("TXD", 43),
    ("RXD0", 44),
    ("U0RXD", 44),
    ("RXD", 44),
    ("SPICLK_P", 47),
    ("SPICLK_N", 48),
];

/// And in the ESP32-S2.
const NAMES_S2: &[(&str, usize)] = &[
    ("XTAL_32K_P", 15),
    ("XTAL_32K_N", 16),
    ("DAC_1", 17),
    ("DAC_2", 18),
    ("USB_D-", 19),
    ("USB_D+", 20),
    ("SPICS1", 26),
    ("SPIHD", 27),
    ("SPIWP", 28),
    ("SPICS0", 29),
    ("SPICLK", 30),
    ("SPIQ", 31),
    ("SPID", 32),
    ("MTCK", 39),
    ("MTDO", 40),
    ("MTDI", 41),
    ("MTMS", 42),
    ("TXD0", 43),
    ("U0TXD", 43),
    ("TXD", 43),
    ("RXD0", 44),
    ("U0RXD", 44),
    ("RXD", 44),
];

/// And in the first ESP32.
const NAMES_FIRST: &[(&str, usize)] = &[
    ("TXD0", 1),
    ("U0TXD", 1),
    ("TXD", 1),
    ("RXD0", 3),
    ("U0RXD", 3),
    ("RXD", 3),
    ("MTDI", 12),
    ("MTCK", 13),
    ("MTMS", 14),
    ("MTDO", 15),
    ("32K_XP", 32),
    ("32K_XN", 33),
    ("VDET_1", 34),
    ("VDET_2", 35),
    ("SENSOR_VP", 36),
    ("SENSOR_CAPP", 37),
    ("SENSOR_CAPN", 38),
    ("SENSOR_VN", 39),
    ("SD_CLK", 6),
    ("SD_DATA_0", 7),
    ("SD_DATA_1", 8),
    ("SD_DATA_2", 9),
    ("SD_DATA_3", 10),
    ("SD_CMD", 11),
    ("CLK", 6),
    ("SCK", 6),
    ("SD0", 7),
    ("SDO", 7),
    ("SD1", 8),
    ("SDI", 8),
    ("SD2", 9),
    ("SHD", 9),
    ("SD3", 10),
    ("SWP", 10),
    ("CMD", 11),
    ("SCS", 11),
    // As ready boards call them.
    ("SVP", 36),
    ("VP", 36),
    ("SVN", 39),
    ("VN", 39),
    ("RX0", 3),
    ("TX0", 1),
];

/// By the name of a pin, in capitals: `IO4`, `GPIO4/ADC1_CH4`, `MTMS`.
pub fn pad_of(model: Model, name: &str) -> Option<Pad> {
    let (names, count) = match model {
        Model::C6 => (NAMES, 24),
        Model::C3 => (NAMES_C3, 22),
        Model::H2 => (NAMES_H2, 28),
        Model::S3 => (NAMES_S3, 49),
        Model::S2 => (NAMES_S2, 47),
        Model::First => (NAMES_FIRST, 40),
    };
    let words = || name.split(|c: char| !c.is_ascii_alphanumeric() && !"_+-".contains(c));
    let words = || words().map(|w| w.trim_matches(['-', '_'])).filter(|w| !w.is_empty());
    let pin = |w: &str| {
        let number = w.strip_prefix("GPIO").or_else(|| w.strip_prefix("IO"))?;
        number.trim_start_matches('_').parse().ok().filter(|n| *n < count)
    };
    if let Some(p) = words().find_map(pin) {
        return Some(Pad::Pin(p));
    }
    // The minus of the USB belongs to its name.
    let own = |w: &str| names.iter().find(|n| n.0 == w).map(|n| Pad::Pin(n.1));
    if let Some(p) = name.split(['/', ' ', '(', ')', ',']).find_map(own) {
        return Some(p);
    }
    words().find_map(|w| match w {
        "EN" | "CHIP_EN" | "CHIP_PU" | "RST" | "RESET" | "NRST" => Some(Pad::Reset),
        "XTAL_P" | "XTAL_N" => Some(Pad::Quartz),
        _ => None,
    })
}

const R: i8 = -1;
const Q: i8 = -2;
/// Neither a pin nor the reset.
const N: i8 = -3;

/// ESP32-C6-WROOM-1 and WROOM-1U, from their data sheet, version 1.4, table 3-1.
const WROOM: [i8; 29] = [
    N, N, R, 4, 5, 6, 7, 0, 1, 8, 10, 11, 12, 13, 9, 18, 19, 20, 21, 22, 23, N, 15, 17, 16, 3, 2,
    N, N,
];
/// ESP32-C6-MINI-1, the first 31 of its 53 pads.
const MINI: [i8; 31] = [
    N, N, N, N, 2, 3, N, R, 4, 5, N, 0, 1, N, 6, 7, 12, 13, 14, 15, N, 8, 9, 18, 19, 20, 21, 22,
    23, 17, 16,
];
/// The chip alone in its package with 40 pins, and with flash inside in the one with 32, from tables 2-1
/// and 2-2 of the data sheet.
const LARGE: [i8; 41] = [
    N, N, N, R, N, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, N, N, N, N, N, N, N, 15, N, 16,
    17, 18, 19, 20, 21, 22, 23, N, Q, Q, N, N,
];
const SMALL: [i8; 33] = [
    N, N, N, R, N, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 13, 14, 15, N, 16, 17, 18, 19, 20, 21, 22, 23,
    N, Q, Q, N, N,
];

/// ESP32-C3-WROOM-02 and WROOM-02U.
const WROOM_C3: [i8; 19] = [N, R, 4, 5, 6, 7, 8, 9, N, 10, 20, 21, 18, 19, 3, 2, 1, 0, N];
/// ESP32-C3-MINI-1, the first 31 of its 53 pads.
const MINI_C3: [i8; 31] = [
    N, N, N, N, 2, 3, N, R, N, N, N, 0, 1, N, N, 10, N, 4, 5, 6, 7, 8, 9, N, N, 18, 19, N, N, 20, 21,
];
/// The chip alone, from table 2-1 of its data sheet. Its flash hangs on GPIO12 to GPIO17.
const CHIP_C3: [i8; 33] = [
    N, N, N, 0, 1, 2, R, 3, 4, 5, N, 6, 7, 8, 9, 10, N, N, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, Q, Q,
    N, N, N,
];

/// ESP32-H2-MINI-1, the first 31 of its 53 pads, from its data sheet, version 1.6, table 3-1.
const MINI_H2: [i8; 31] = [
    N, N, N, N, 2, 3, N, R, 0, 1, N, 13, 14, N, N, 12, N, 4, 5, 10, 11, 8, 9, 22, 25, 26, 27, N, N, 23,
    24,
];
/// The chip alone, from table 2-1 of its data sheet. Its flash is inside.
const CHIP_H2: [i8; 33] = [
    N, N, 0, 1, 2, 3, 4, 5, N, 8, 9, 10, 11, 12, 13, 14, R, N, N, N, 22, 23, 24, 25, 26, 27, N, Q, Q, N, N,
    N, N,
];

/// ESP32-S3-WROOM-1, WROOM-1U and WROOM-2.
const WROOM_S3: [i8; 41] = [
    N, N, R, 4, 5, 6, 7, 15, 16, 17, 18, 8, 19, 20, 3, 46, 9, 10, 11, 12, 13, 14, 21, 47, 48, 45, 0, 35, 36,
    37, 38, 39, 40, 41, 42, 44, 43, 2, 1, N, N,
];
/// ESP32-S3-MINI-1 and MINI-1U, the first 45 of their 65 pads.
const MINI_S3: [i8; 45] = [
    N, N, N, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 26, 47, 33, 34, 48,
    35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, N, N, 46, R,
];
/// The chip alone.
const CHIP_S3: [i8; 57] = [
    N, N, N, R, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, N, 15, 16, 17, 18, 19, 20, 21, 26, N, 27, 28,
    29, 30, 31, 32, 48, 47, 33, 34, 35, 36, 37, 38, 39, 40, N, 41, 42, 43, 44, 45, 46, Q, Q, N, N, N,
];

/// ESP32-S2-WROOM and WROVER, with the inner or the outer antenna.
const WROVER_S2: [i8; 43] = [
    N, N, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 26, N, 33, 34, 35, 36, 37, 38,
    39, 40, 41, 42, 43, 44, 45, 46, R, N, N,
];
/// ESP32-S2-SOLO and SOLO-2, from their data sheet, table 3.
const SOLO_S2: [i8; 41] = [
    N, N, R, 4, 5, 6, 7, 15, 16, 17, 18, 8, 19, 20, 3, 46, 9, 10, 11, 12, 13, 14, 21, 33, 34, 45, 0, 35, 36,
    37, 38, 39, 40, 41, 42, 44, 43, 2, 1, N, N,
];
/// ESP32-S2-MINI-1 and MINI-2, the first 45 of their 65 pads.
const MINI_S2: [i8; 45] = [
    N, N, N, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 26, N, 33, 34, N,
    35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, N, N, 46, R,
];
/// The chip alone.
const CHIP_S2: [i8; 57] = [
    N, N, N, N, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, N, 15, 16, 17, 18, 19, 20, N, 21, 26, N, 27, 28, 29,
    30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, N, 41, 42, 43, 44, 45, N, Q, Q, N, 46, R, N,
];

/// The first ones: ESP32-WROOM-32 with its successors, where the newer ones leave out the pins of the flash.
const WROOM_FIRST: [i8; 39] = [
    N, N, R, 36, 39, 34, 35, 32, 33, 25, 26, 27, 14, 12, N, 13, 9, 10, 11, 6, 7, 8, 15, 2, 0, 4, 16, 17, 5, 18, 19,
    N, 21, 3, 1, 22, 23, N, N,
];
/// The chip alone, from table 2-1 of its data sheet. PICO-D4 has the same pads.
const CHIP_FIRST: [i8; 49] = [
    N, N, N, N, 36, 37, 38, 39, R, 34, 35, 32, 33, 25, 26, 27, 14, 12, N, 13, 15, 2, 0, 4, 16, N, 17, 9, 10, 11, 6, 7,
    8, 5, 18, 23, N, 19, 22, 3, 1, 21, N, Q, Q, N, N, N, N,
];

/// By the number of a pad and how many there are.
pub fn numbered(model: Model, number: u32, count: usize) -> Option<Pad> {
    let table: &[i8] = match (model, count) {
        (Model::C6, 28 | 29) => &WROOM,
        (Model::C6, 53) => &MINI,
        (Model::C6, 40 | 41) => &LARGE,
        (Model::C6, 32 | 33) => &SMALL,
        (Model::C3, 18 | 19) => &WROOM_C3,
        (Model::C3, 53) => &MINI_C3,
        (Model::C3, 32 | 33) => &CHIP_C3,
        (Model::H2, 53) => &MINI_H2,
        (Model::H2, 32 | 33) => &CHIP_H2,
        (Model::S3, 40 | 41) => &WROOM_S3,
        (Model::S3, 65) => &MINI_S3,
        (Model::S3, 56 | 57) => &CHIP_S3,
        (Model::S2, 42 | 43) => &WROVER_S2,
        (Model::S2, 40 | 41) => &SOLO_S2,
        (Model::S2, 65) => &MINI_S2,
        (Model::S2, 56 | 57) => &CHIP_S2,
        (Model::First, 38 | 39) => &WROOM_FIRST,
        (Model::First, 48 | 49) => &CHIP_FIRST,
        _ => return None,
    };
    match *table.get(number.checked_sub(1)? as usize)? {
        R => Some(Pad::Reset),
        Q => Some(Pad::Quartz),
        k => usize::try_from(k).ok().map(Pad::Pin),
    }
}

/// The pins at which the two converters of the first ESP32 measure, in their order.
const MEASURED: [&[usize]; 2] = [&[36, 37, 38, 39, 32, 33, 34, 35], &[4, 0, 2, 15, 13, 12, 14, 27, 25, 26]];

/// The channel at a pin of the first ESP32, those of the second converter from 10 on.
pub fn first_channel(pin: usize) -> Option<usize> {
    let at = |own: &[usize]| own.iter().position(|p| *p == pin);
    at(MEASURED[0]).or_else(|| at(MEASURED[1]).map(|k| 10 + k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_are_known_by_every_name() {
        for (name, pin) in [
            ("IO4", 4),
            ("GPIO14", 14),
            ("GPIO12/USB_D-", 12),
            ("USB_D-", 12),
            ("USB_D+", 13),
            ("RXD0", 17),
            ("TXD0/IO16", 16),
            ("SDIO_DATA3", 23),
            ("XTAL_32K_N", 1),
        ] {
            assert_eq!(pad_of(Model::C6, name), Some(Pad::Pin(pin)), "{name}");
        }
        assert_eq!(pad_of(Model::C6, "CHIP_PU"), Some(Pad::Reset));
        assert_eq!(pad_of(Model::C6, "XTAL_N"), Some(Pad::Quartz));
        assert_eq!(pad_of(Model::C6, "SPICLK"), None);
        assert_eq!(pad_of(Model::C6, "GND"), None);
        for (name, pin) in [("USB_D-", 18), ("TXD0", 21), ("U0RXD/GPIO20", 20), ("MTDO", 7)] {
            assert_eq!(pad_of(Model::C3, name), Some(Pad::Pin(pin)), "{name}");
        }
        assert_eq!(pad_of(Model::C3, "IO23"), None);
    }

    #[test]
    fn each_table_has_every_pin_once() {
        for (table, count) in [(&WROOM[..], 23), (&MINI, 22), (&LARGE, 23), (&SMALL, 22), (&WROOM_C3, 15), (&MINI_C3, 15), (&CHIP_C3, 21), (&MINI_H2, 19), (&CHIP_H2, 19), (&WROOM_S3, 36), (&MINI_S3, 39), (&CHIP_S3, 45), (&WROVER_S2, 37), (&CHIP_S2, 43), (&SOLO_S2, 36), (&MINI_S2, 37), (&WROOM_FIRST, 32), (&CHIP_FIRST, 34)] {
            let mut pins: Vec<i8> = table.iter().copied().filter(|p| *p >= 0).collect();
            pins.sort_unstable();
            let all = pins.len();
            pins.dedup();
            assert_eq!((pins.len(), all), (count, count));
            assert_eq!(table.iter().filter(|p| **p == R).count(), 1);
        }
    }
}

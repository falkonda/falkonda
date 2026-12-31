//! The pins of the ESP32-C6, C3 and H2 and of the modules with them, as symbols and footprints call them.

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

/// By the name of a pin, in capitals: `IO4`, `GPIO4/ADC1_CH4`, `MTMS`.
pub fn pad_of(model: Model, name: &str) -> Option<Pad> {
    let (names, count) = match model {
        Model::C6 => (NAMES, 24),
        Model::C3 => (NAMES_C3, 22),
        Model::H2 => (NAMES_H2, 28),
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
        _ => return None,
    };
    match *table.get(number.checked_sub(1)? as usize)? {
        R => Some(Pad::Reset),
        Q => Some(Pad::Quartz),
        k => usize::try_from(k).ok().map(Pad::Pin),
    }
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
        for (table, count) in [(&WROOM[..], 23), (&MINI, 22), (&LARGE, 23), (&SMALL, 22), (&WROOM_C3, 15), (&MINI_C3, 15), (&CHIP_C3, 21), (&MINI_H2, 19), (&CHIP_H2, 19)] {
            let mut pins: Vec<i8> = table.iter().copied().filter(|p| *p >= 0).collect();
            pins.sort_unstable();
            let all = pins.len();
            pins.dedup();
            assert_eq!((pins.len(), all), (count, count));
            assert_eq!(table.iter().filter(|p| **p == R).count(), 1);
        }
    }
}

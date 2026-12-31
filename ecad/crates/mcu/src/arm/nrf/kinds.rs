//! The chips of the family nRF52, the modules with them, and their pins.

use crate::Firmware;

/// One of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Nrf {
    pub name: &'static str,
    /// What its maker calls it inside: 0x52840.
    number: u32,
    pub flash: usize,
    pub ram: usize,
    pub(super) pins: usize,
}

const fn kind(name: &'static str, number: u32, flash: usize, ram: usize, pins: usize) -> Nrf {
    Nrf { name, number, flash: flash * 1024, ram: ram * 1024, pins }
}

const ALL: [Nrf; 7] = [
    kind("nRF52805", 0x52805, 192, 24, 32),
    kind("nRF52810", 0x52810, 192, 24, 32),
    kind("nRF52811", 0x52811, 192, 24, 32),
    kind("nRF52820", 0x52820, 256, 32, 32),
    kind("nRF52832", 0x52832, 512, 64, 32),
    kind("nRF52833", 0x52833, 512, 128, 42),
    kind("nRF52840", 0x52840, 1024, 256, 48),
];

/// Modules, by how their names begin, and the chip in them. The longer ones come first.
const MODULES: [(&str, u32); 30] = [
    ("MDBT50Q-512K", 0x52833),
    ("MDBT50Q-P512K", 0x52833),
    ("MDBT50Q-U512K", 0x52833),
    ("MDBT50Q", 0x52840),
    ("MDBT42Q-P192K", 0x52810),
    ("MDBT42Q-192K", 0x52810),
    ("MDBT42Q", 0x52832),
    ("MDBT42V", 0x52832),
    ("E73-2G4M08S1C", 0x52840),
    ("E73-2G4M08S1E", 0x52833),
    ("E73-2G4M04S1B", 0x52832),
    ("E73-2G4M04S1A", 0x52810),
    ("BL651", 0x52810),
    ("BL652", 0x52832),
    ("BL653", 0x52833),
    ("BL654", 0x52840),
    ("NINA-B1", 0x52832),
    ("NINA-B3", 0x52840),
    ("NINA-B4", 0x52833),
    ("ANNA-B1", 0x52832),
    ("BMD-300", 0x52832),
    ("BMD-301", 0x52832),
    ("BMD-350", 0x52832),
    ("BMD-330", 0x52810),
    ("BMD-360", 0x52811),
    ("BMD-34", 0x52840),
    ("ISP1507", 0x52832),
    ("ISP1807", 0x52840),
    ("RAK4630", 0x52840),
    ("RAK4631", 0x52840),
];

impl Nrf {
    /// By what a part is called, in capitals: `NRF52840-QIAA`, or a module such as `MDBT50Q-1MV2`.
    pub fn of(names: &str) -> Option<Nrf> {
        names.split_whitespace().find_map(|word| {
            let numbered = |n: u32| ALL.into_iter().find(|k| k.number == n);
            let module = || {
                let plain = word.replace('_', "-");
                // Its maker or the library may stand in front.
                let of = |m: &(&str, u32)| plain.match_indices(m.0).any(|(k, _)| !plain[..k].ends_with(|c: char| c.is_ascii_alphanumeric()));
                numbered(MODULES.iter().find(|m| of(m))?.1)
            };
            let Some(at) = word.find("NRF52") else { return module() };
            let number = word.get(at + 3..at + 8).and_then(|n| u32::from_str_radix(n, 16).ok());
            let own = numbered(number?)?;
            // The smaller one of the first: `NRF52832-QFAB`.
            let is_small = own.number == 0x52832 && word[at..].contains("AB");
            Some(if is_small { kind(own.name, own.number, 256, 32, own.pins) } else { own })
        })
    }

    pub(super) fn has_usb(&self) -> bool {
        matches!(self.number, 0x52820 | 0x52833 | 0x52840)
    }

    /// Two of its pins are for NFC first.
    pub(super) fn has_near(&self) -> bool {
        matches!(self.number, 0x52832 | 0x52833 | 0x52840)
    }

    pub(super) fn has_ciphers(&self) -> bool {
        self.number == 0x52840
    }

    pub(super) fn is_first(&self) -> bool {
        self.number == 0x52832
    }

    /// The pin that can be its reset.
    pub(crate) fn reset(&self) -> usize {
        if matches!(self.number, 0x52820 | 0x52833 | 0x52840) { 18 } else { 21 }
    }

    /// What its maker wrote about each chip.
    pub(super) fn made(&self, at: u32) -> u32 {
        /// The sensor for the temperature: six slopes, six offsets, and where each line ends.
        const LINES: [u32; 17] = [
            0x326, 0x348, 0x3AA, 0x40E, 0x4BD, 0x5A3, 0x3FEF, 0x3FBE, 0x3FBE, 0x12, 0x124, 0x27C, 0xE2, 0, 0x14, 0x19,
            0x50,
        ];
        match at {
            0x010 => 4096,
            0x014 => self.flash as u32 / 4096,
            // Numbers by which programs tell one chip from another, and the address for the radio.
            0x060 => 0x5EED_0001,
            0x064 => 0x0F0F_5284,
            0x080..=0x09C => (at * 0x9E37_79B1).rotate_left(13),
            0x0A0 => !0,
            0x0A4 => 0x1234_5678,
            0x0A8 => 0xFFFF_C0DE,
            0x100 => self.number,
            // As letters: AAD0, AAE0 and the like.
            0x104 => u32::from_be_bytes(if self.is_first() { *b"AAE0" } else { *b"AAD0" }),
            0x108 => if self.number == 0x52840 { 0x2004 } else { 0x2000 },
            0x10C => self.ram as u32 / 1024,
            0x110 => self.flash as u32 / 1024,
            0x130 => self.inner(),
            0x134 => if self.is_first() { 5 } else { 3 },
            0x350 => 0xBB42_319F,
            0x404..=0x444 => LINES[(at as usize - 0x404) / 4],
            _ => !0,
        }
    }

    fn inner(&self) -> u32 {
        match self.number {
            0x52805 => 0xF,
            0x52810 => 0xA,
            0x52811 => 0xE,
            0x52820 => 0x10,
            0x52832 => 6,
            0x52833 => 0xD,
            _ => 8,
        }
    }

    /// The numbers in its core by which older programs find out about its faults.
    pub(super) fn number(&self, k: usize) -> u32 {
        [self.inner(), 0, if self.is_first() { 0x50 } else { 0x30 }, 0][k & 3]
    }
}

/// `P0.13` is 13 and `P1.09` is 41. By the name of a pin, in capitals, also `P0_13`, `P0.13/AIN1` or `P013`.
pub(crate) fn pin_of(name: &str) -> Option<usize> {
    let mut rest = name;
    while let Some(k) = rest.find('P') {
        let is_begin = !rest[..k].ends_with(|c: char| c.is_ascii_alphanumeric());
        rest = &rest[k + 1..];
        let mut chars = rest.chars();
        let Some(port) = chars.next().filter(|c| is_begin && matches!(c, '0' | '1')) else { continue };
        let more = chars.as_str().trim_start_matches(['.', '_']);
        let digits = more.len() - more.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let has_dot = more.len() < chars.as_str().len();
        if digits == 0 || digits > 2 || !has_dot && digits != 2 {
            continue;
        }
        let bit: usize = more[..digits].parse().ok()?;
        let most = if port == '0' { 32 } else { 16 };
        if bit < most {
            return Some(if port == '0' { bit } else { 32 + bit });
        }
    }
    None
}

/// The nRF52832 in its package with 48 pins, for boards that don't have their names.
const FEW: [&str; 48] = [
    "DEC1", "P0.00", "P0.01", "P0.02", "P0.03", "P0.04", "P0.05", "P0.06", "P0.07", "P0.08", "P0.09", "P0.10", "VDD",
    "P0.11", "P0.12", "P0.13", "P0.14", "P0.15", "P0.16", "P0.17", "P0.18", "P0.19", "P0.20", "RESET", "SWDCLK",
    "SWDIO", "P0.22", "P0.23", "P0.24", "ANT", "VSS", "DEC2", "DEC3", "XC1", "XC2", "VDD", "P0.25", "P0.26", "P0.27",
    "P0.28", "P0.29", "P0.30", "P0.31", "NC", "VSS", "DEC4", "DCC", "VDD",
];

pub(crate) fn name_of(number: usize, count: usize) -> Option<&'static str> {
    let k = number.checked_sub(1)?;
    if matches!(count, 48 | 49) { FEW.get(k).copied() } else { None }
}

/// Where the settings of the user lie.
pub(crate) const SETTINGS: u32 = 0x1000_1000;

/// Finds where a program begins, and the whole flash with it. Often something else belongs in front: a bootloader,
/// and Nordic's library for the radio.
pub(crate) fn place(firmware: &Firmware, chip: &Nrf) -> Option<(u32, Vec<u8>)> {
    /// Without anything, behind the first page, behind a bootloader of Arduino, and behind five of Nordic's libraries.
    const USUAL: [u32; 9] = [0, 0x1000, 0x1_0000, 0x1_9000, 0x1_C000, 0x2_3000, 0x2_6000, 0x2_7000, 0x3_1000];
    let flash = firmware.image(0, chip.flash);
    let word = |at: usize| Some(u32::from_le_bytes(flash.get(at..at + 4)?.try_into().ok()?));
    // A program begins with the end of its memory, then where it starts and where it goes with a mistake.
    let is_begin = |at: usize, base: usize| {
        let end = (base - at + flash.len()) as u32;
        let is_code = |w: u32| w & 1 != 0 && w >= base as u32 && w < end;
        word(at).is_some_and(|w| w >> 24 == 0x20 && w & 3 == 0) && (1..4).all(|k| word(at + 4 * k).is_some_and(is_code))
    };
    if firmware.is_plain {
        // Plain bytes don't say where they belong, but the places in them do.
        // Most programs answer mistakes with a loop of one instruction, so that lies where the table says.
        let loops = |base: &u32| {
            let to = |k: usize| (word(4 * k)? as usize & !1).checked_sub(*base as usize);
            (2..16).filter(|k| to(*k).and_then(|at| flash.get(at..at + 2)) == Some(&[0xFE, 0xE7])).count()
        };
        let base = USUAL.into_iter().filter(|base| is_begin(0, *base as usize)).max_by_key(loops)?;
        let whole = [vec![0xFF; base as usize], flash].concat();
        return (whole.len() <= chip.flash).then_some((base, whole));
    }
    let mut begins: Vec<u32> = firmware.pieces.iter().map(|p| p.0).filter(|at| (*at as usize) < chip.flash).collect();
    begins.sort_unstable();
    begins.into_iter().find(|at| is_begin(*at as usize, *at as usize)).map(|at| (at, flash))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_by_name() {
        let of = |n: &str| Nrf::of(n).map(|k| (k.name, k.flash / 1024, k.ram / 1024));
        assert_eq!(of("NRF52840"), Some(("nRF52840", 1024, 256)));
        assert_eq!(of("NRF52832-QFAA"), Some(("nRF52832", 512, 64)));
        assert_eq!(of("NRF52832-QFAB"), Some(("nRF52832", 256, 32)));
        assert_eq!(of("RF_MODULE:RAYTAC_MDBT50Q"), Some(("nRF52840", 1024, 256)));
        assert_eq!(of("MDBT50Q-512K"), Some(("nRF52833", 512, 128)));
        assert_eq!(of("E73-2G4M08S1C-52840"), Some(("nRF52840", 1024, 256)));
        assert_eq!(of("NRF5340"), None);
        assert_eq!(of("NRF51822"), None);
        assert_eq!(of("NRF24L01"), None);
    }

    #[test]
    fn pins_by_name() {
        for (name, pin) in [
            ("P0.13", 13),
            ("P1.09", 41),
            ("P0.02/AIN0", 2),
            ("AIN0/P0.02", 2),
            ("P0_31", 31),
            ("P013", 13),
            ("NFC1/P0.09", 9),
        ] {
            assert_eq!(pin_of(name), Some(pin), "{name}");
        }
        for name in ["VDD", "DEC1", "P1.16", "P0", "SWDIO", "DP", "PAD", "P05"] {
            assert_eq!(pin_of(name), None, "{name}");
        }
        let mut all: Vec<usize> = (1..=48).filter_map(|n| pin_of(name_of(n, 48)?)).collect();
        all.sort_unstable();
        all.dedup();
        // All but the one for the reset.
        assert_eq!(all.len(), 31);
    }
}

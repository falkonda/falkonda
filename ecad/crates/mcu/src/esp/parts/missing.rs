//! What a program has turned on that isn't simulated, so that nobody takes its silence for the real thing.

use ecad_say::word;
use super::Parts;
use super::first::START;
use super::older::SENS;

const NAMES: [&str; 28] = [
    word!("microphones over I2S"),
    word!("the CAN bus"),
    word!("sleep that keeps the radio in step"),
    word!("the small processor that runs on in sleep"),
    word!("the wide port (PARLIO)"),
    word!("events that go from part to part without the processor"),
    word!("SPI as the one that is asked"),
    word!("I2C as the one that is asked"),
    word!("outputs with sigma-delta"),
    word!("filters for glitches"),
    word!("signatures with a hidden key"),
    word!("I2C and the serial port of the small processor"),
    word!("Bluetooth"),
    word!("sound as quick pulses (PDM)"),
    word!("sound over I2S by the clock of another chip"),
    word!("instructions for many numbers at once"),
    word!("the port for cameras"),
    word!("the port for displays with many wires"),
    word!("cards over SDMMC (over SPI they work)"),
    word!("pads that feel a finger"),
    word!("USB as the one that others are plugged into"),
    word!("a network with a cable (Ethernet)"),
    word!("the sensor for magnets"),
    word!("sound that goes to the pins for voltages"),
    word!("fast readings of voltages that go to memory by themselves"),
    word!("SDIO as the one that is asked"),
    word!("the wave that the pins for voltages make by themselves"),
    word!("Bluetooth in ways other than showing itself, looking for others and talking to them"),
];

impl Parts {
    /// Whether a program has turned Bluetooth on.
    pub(super) fn has_bluetooth(&self) -> bool {
        self.missing >> 12 & 1 != 0
    }

    /// Looks at what is written, if nothing else happens there.
    pub(super) fn see_missing(&mut self, at: u32, value: u32) {
        let has = |bit: u32| value >> bit & 1 != 0;
        let what = match at {
            0x6000_C020 if has(2) => 0,
            0x6000_C024 if has(2) && has(20) => 13,
            0x6000_C024 if has(2) && has(3) => 14,
            0x6000_B000 | 0x6000_D000 if !has(0) => 1,
            0x600B_0128 if value & 1 << 3 != 0 => 2,
            0x600B_0180 if value & 0xFFFF != 0 => 3,
            0x6001_5000 if has(1) => 4,
            0x6001_5008 if has(19) => 4,
            0x6001_3004 | 0x6001_3010 if value != 0 => 5,
            0x6008_10E0 if has(26) => 6,
            0x6000_4010 if value & 0x7FFF != 0 => 7,
            0x6009_1F00..=0x6009_1F0C if value & 0xFF != 0 => 8,
            0x6009_1F30..=0x6009_1F4C if has(0) => 9,
            0x6008_C000..=0x6008_DFFF if value != 0 => 10,
            0x600B_1804 if has(5) => 11,
            _ => return,
        };
        self.missing |= 1 << what;
    }

    /// The same for the ESP32-S3, at its own addresses. What others have too is seen above.
    pub(super) fn see_missing_s3(&mut self, at: u32, value: u32) {
        let has = |bit: u32| value >> bit & 1 != 0;
        let what = match at {
            0x6004_1008 if has(29) => 16,
            0x6004_1014 if has(27) => 17,
            0x6002_802C if has(31) => 18,
            0x6000_8100 | 0x6000_80FC if has(31) => 3,
            0x6000_810C if has(31) => 19,
            0x6008_0440 if has(12) => 20,
            0x6002_B000 if !has(0) => 1,
            0x6003_1000..=0x6003_1FFF => 12,
            _ => return,
        };
        self.missing |= 1 << what;
    }

    /// And for the ESP32-S2, whose parts stand at two addresses.
    pub(super) fn see_missing_s2(&mut self, at: u32, value: u32) {
        let has = |bit: u32| value >> bit & 1 != 0;
        let part = |k: u32| self.own(super::older::SOUNDS[0] + k);
        let what = match at & 0xF_FFFF {
            _ if !matches!(at >> 20, 0x3F4 | 0x600) => return,
            0x0_F030 if has(29) && part(0xA8) >> 5 & 1 != 0 => 17,
            0x0_F030 if has(29) && part(0x08) >> 6 & 1 != 0 => 14,
            0x0_F034 if has(29) => if part(0xA8) & 1 != 0 { 16 } else { 0 },
            0x0_4F00..=0x0_4F1C if value & 0xFF != 0 => 8,
            0x0_80F8 if has(31) => 3,
            0x0_8108 if has(31) => 19,
            0x0_891C if has(16) => 26,
            0x1_3010 | 0x2_7010 if value & 0x7FFF != 0 => 7,
            0x2_4030 | 0x2_5030 if has(30) => 6,
            0x2_B000 if !has(0) => 1,
            0x3_D000..=0x3_EFFF if value != 0 => 10,
            0x4_0060 if has(12) => 23,
            _ => return,
        };
        self.missing |= 1 << what;
    }

    /// The same for the first ESP32, which has its parts elsewhere.
    pub(super) fn see_missing_first(&mut self, at: u32, value: u32) {
        let has = |bit: u32| value >> bit & 1 != 0;
        let what = match at.wrapping_sub(START) {
            // The start uses the part for sound to make chance, but takes nothing to memory then.
            k @ (0x4_F030 | 0x4_F034 | 0x6_D030 | 0x6_D034) if has(29) => {
                let part = |k2: u32| self.own(START + (k & 0xF_F000) + k2);
                let (conf, second, pulses) = (part(0x08), part(0xA8), part(0xB4));
                let is_first = k < 0x6_0000;
                match (k & 4 == 0, second >> 5 & 1 != 0) {
                    (true, true) if is_first && self.own(SENS + 0x98) >> 22 & 1 != 0 => 23,
                    (true, true) => 17,
                    (true, false) if pulses & 1 != 0 => 13,
                    (true, false) if conf >> 6 & 1 != 0 => 14,
                    (true, false) => return,
                    (false, _) if second & 1 != 0 => 16,
                    (false, true) if is_first => 24,
                    (false, _) if pulses & 2 != 0 => 13,
                    (false, _) => 0,
                }
            }
            0x4_8478 if has(31) => 22,
            0x4_8018 if has(24) => 3,
            0x4_8898 if has(16) => 26,
            0x4_8884 if has(12) => 19,
            0x4_4F00..=0x4_4F1C if value & 0xFF != 0 => 8,
            0x5_3010 | 0x6_7010 if value & 0x7FFF != 0 => 7,
            0x6_4038 | 0x6_5038 if has(30) => 6,
            0x5_8000 if value != 0 => 25,
            0x6_802C if has(31) => 18,
            0x6_9018 if has(1) || has(13) => 21,
            0x6_B000 if !has(0) => 1,
            0x7_1200 if has(8) => 12,
            _ => return,
        };
        self.missing |= 1 << what;
    }

    pub(super) fn see_bluetooth(&mut self) {
        self.missing |= 1 << 12;
    }

    pub(super) fn see_other_bluetooth(&mut self) {
        self.missing |= 1 << 27;
    }

    pub fn see_vectors(&mut self) {
        self.missing |= 1 << 15;
    }

    pub fn misses(&self) -> Vec<&'static str> {
        let is_there = |k: &usize| self.missing >> k & 1 != 0;
        (0..NAMES.len()).filter(is_there).map(|k| NAMES[k]).collect()
    }
}

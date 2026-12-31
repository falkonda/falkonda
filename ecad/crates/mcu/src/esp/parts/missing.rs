//! What a program has turned on that isn't simulated, so that nobody takes its silence for the real thing.

use super::Parts;

const NAMES: [&str; 21] = [
    "microphones over I2S",
    "the CAN bus",
    "sleep that keeps the radio in step",
    "the small processor that runs on in sleep",
    "the wide port (PARLIO)",
    "events that go from part to part without the processor",
    "SPI as the one that is asked",
    "I2C as the one that is asked",
    "outputs with sigma-delta",
    "filters for glitches",
    "signatures with a hidden key",
    "I2C and the serial port of the small processor",
    "Bluetooth",
    "sound as quick pulses (PDM)",
    "sound over I2S by the clock of another chip",
    "instructions for many numbers at once",
    "the port for cameras",
    "the port for displays with many wires",
    "cards over SDMMC (over SPI they work)",
    "pads that feel a finger",
    "USB as the one that others are plugged into",
];

impl Parts {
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
            0x600A_1000..=0x600A_27FF if value != 0 => 12,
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

    pub(super) fn see_bluetooth(&mut self) {
        self.missing |= 1 << 12;
    }

    pub fn see_vectors(&mut self) {
        self.missing |= 1 << 15;
    }

    pub fn misses(&self) -> Vec<&'static str> {
        let is_there = |k: &usize| self.missing >> k & 1 != 0;
        (0..NAMES.len()).filter(is_there).map(|k| NAMES[k]).collect()
    }
}

//! What an ESP32-C6 takes from its supply, by its data sheet (version 1.6, section 5.6), and an ESP32-C3 by the
//! tables 5-7 to 5-9 of its own, and the others by theirs, at 3.3 V and 25 °C.

use super::super::model::Model;
use super::{HZ, Parts, base, first::START, sleep::Sleep};
use crate::meter::{Meter, Need, Phase};

struct Figures {
    /// The processor with the clocks of all parts off, and what each hertz adds while it works and waits.
    base: f64,
    /// For all processors together.
    works: f64,
    waits: f64,
    /// What the clocks of all parts add.
    parts: f64,
    /// The radio beside a processor that waits at 160 MHz: listening, and sending at full power as 802.11b and
    /// in the newer ways.
    hears: f64,
    sends_old: f64,
    sends: f64,
    /// The same for Bluetooth, sending with 9 dBm, as the library does unless a program wants something else.
    near_hears: f64,
    near_sends: f64,
    /// Light sleep with the clocks off, and with nearly all of it without power. Deep sleep with its clock.
    light: f64,
    lighter: f64,
    deep: f64,
}

/// 27 mA at 160 MHz and 19 mA at 80 MHz, and 17 and 14 mA while it waits.
const C6: Figures = Figures {
    base: 11e-3,
    works: 0.1e-9,
    waits: 0.0375e-9,
    parts: 11e-3,
    hears: 78e-3 - 17e-3,
    sends_old: 354e-3 - 17e-3,
    sends: 300e-3 - 17e-3,
    near_hears: 71e-3 - 17e-3,
    near_sends: 190e-3 - 17e-3,
    light: 180e-6,
    lighter: 35e-6,
    deep: 7e-6,
};
/// 23 mA and 17 mA, and 16 and 13 mA while it waits.
const C3: Figures = Figures {
    base: 10.5e-3,
    works: 0.077e-9,
    waits: 0.035e-9,
    parts: 5e-3,
    hears: 84e-3 - 16e-3,
    sends_old: 335e-3 - 16e-3,
    sends: 285e-3 - 16e-3,
    near_hears: 0.0,
    near_sends: 0.0,
    light: 130e-6,
    lighter: 130e-6,
    deep: 5e-6,
};
/// By tables of its own sheet, version 1.3: 10 mA at 96 MHz and 4 mA at 32 MHz, and 6 and 3 mA while it waits.
const H2: Figures = Figures {
    base: 1.3e-3,
    works: 0.0915e-9,
    waits: 0.049e-9,
    parts: 7e-3,
    hears: 24e-3,
    sends_old: 140e-3,
    sends: 140e-3,
    near_hears: 24e-3,
    near_sends: 140e-3,
    light: 85e-6,
    lighter: 25e-6,
    deep: 7e-6,
};

/// By tables 5-7 to 5-10 of its own sheet, version 2.2: 49.6 mA at 160 MHz and 33.1 mA at 80 MHz with both processors at
/// work, and 27.6 and 22 mA while they wait. In deep sleep its memory stays on.
const S3: Figures = Figures {
    base: 16.6e-3,
    works: 0.206e-9,
    waits: 0.069e-9,
    parts: 14.5e-3,
    hears: 88e-3 - 27.6e-3,
    sends_old: 340e-3 - 27.6e-3,
    sends: 283e-3 - 27.6e-3,
    near_hears: 0.0,
    near_sends: 0.0,
    light: 240e-6,
    lighter: 240e-6,
    deep: 7e-6,
};

/// By tables 5-7 to 5-9 of its own sheet, version 1.9: 12, 16 and 23 mA at 80, 160 and 240 MHz at work, 10.5, 14 and 20 mA
/// while it waits, which a straight line meets within 1.3 mA, and 8 mA for the clocks of all parts. In deep sleep its
/// memory stays on.
const S2: Figures = Figures {
    base: 5.7e-3,
    works: 0.0706e-9,
    waits: 0.0571e-9,
    parts: 8e-3,
    hears: 63e-3 - 14e-3,
    sends_old: 310e-3 - 14e-3,
    sends: 220e-3 - 14e-3,
    near_hears: 0.0,
    near_sends: 0.0,
    light: 750e-6,
    lighter: 750e-6,
    deep: 25e-6,
};

/// By table 4-2 of its own sheet, version 5.3: 20 to 31 mA at 80 MHz, 27 to 44 mA at 160 MHz and 30 to 68 mA at 240 MHz,
/// from waiting to both processors at work, and 95 to 100 mA while it hears. What it takes at the moment of sending is from
/// the sheet of the module WROOM-32E, as the one of the chip has only averages with half of the time silent. No sheet tells
/// what the clocks of its parts take.
const FIRST: Figures = Figures {
    base: 15.5e-3,
    works: 0.205e-9,
    waits: 0.0625e-9,
    parts: 0.0,
    hears: 100e-3 - 25.5e-3,
    sends_old: 379e-3 - 25.5e-3,
    sends: 276e-3 - 25.5e-3,
    near_hears: 0.0,
    near_sends: 0.0,
    light: 800e-6,
    lighter: 800e-6,
    deep: 10e-6,
};

/// The registers of the clocks with a bit for a part, and which bits. Those of the paths of the clock and
/// of the memories are always on and in the figures of the processor.
const SWITCHES: [(u32, u32); 36] = [
    (0x00, 1),
    (0x04, 1 << 22),
    (0x0C, 1),
    (0x10, 1 << 22),
    (0x20, 1),
    (0x24, 1 << 22),
    (0x28, 1),
    (0x2C, 1),
    (0x30, 1 << 22),
    (0x34, 1),
    (0x38, 1 << 22),
    (0x3C, 1),
    (0x40, 1 << 22),
    (0x44, 1 << 22),
    (0x48, 1),
    (0x4C, 1 << 22),
    (0x50, 1 << 22),
    (0x5C, 1),
    (0x64, 1),
    (0x6C, 1),
    (0x80, 0b101),
    (0x88, 1 << 22),
    (0x8C, 1),
    (0x94, 1),
    (0x98, 1),
    (0x9C, 1),
    (0xA4, 1),
    (0xB0, 1),
    (0xB4, 0b11101),
    (0xBC, 1),
    (0xC0, 1),
    (0xC8, 1),
    (0xCC, 1),
    (0xD0, 1),
    (0xD8, 1),
    (0xE4, 1),
];

/// The clocks of the radio, and the one that only its part that isn't digital needs. The converter for
/// voltages uses some of the others.
const RADIO_CLOCKS: u32 = 0x600A_9814;
const FRONT: u32 = 1 << 14;
/// The library puts bits here when it switches the radio off between two notices of the router, and takes
/// them away when it switches it on.
const RADIO_OFF: u32 = 0x600A_0910;
const IS_OFF: u32 = 0xA00;
/// The same of the ESP32-C3: the library takes the clocks of the radio away between two notices.
const C3_RADIO_CLOCKS: u32 = 0x6002_6014;
const C3_RADIO: u32 = 1;
/// And in the first ESP32, with the bits that its library sets while the radio is on.
const FIRST_RADIO_CLOCKS: u32 = START + 0xCC;
const FIRST_RADIO: u32 = 0x3C9;
/// The ESP32-S2 has the bits of the first one, at another place.
const S2_RADIO_CLOCKS: u32 = START + 0x2_6090;

/// Counts the current.
#[derive(Clone, Copy, Default, Debug)]
pub struct Hunger {
    pub meter: Meter,
    /// Ticks in which the processor only waited, or of two half of what each of them did.
    pub waited: u64,
    /// Something may have changed it.
    pub is_new: bool,
}

impl Parts {
    /// Whether a place has to do with the current.
    pub(super) fn feeds(at: u32) -> bool {
        matches!(at, RADIO_CLOCKS | RADIO_OFF | C3_RADIO_CLOCKS | FIRST_RADIO_CLOCKS | S2_RADIO_CLOCKS)
    }

    /// How much of its parts has a clock.
    fn awake_parts(&self) -> f64 {
        if self.model().is_like_c3() {
            // Bits of the chip itself, without those of its memories and of what always runs.
            const ALL: [(u32, u32); 2] = [(0x600C_0010, 0x3088_ABF4), (0x600C_0014, 0x47E)];
            let on: u32 = ALL.iter().map(|(at, bits)| (self.own(*at) & bits).count_ones()).sum();
            let all: u32 = ALL.iter().map(|a| a.1.count_ones()).sum();
            return f64::from(on) / f64::from(all);
        }
        let is_on = |s: &&(u32, u32)| self.get(base::CLOCKS + s.0) & s.1 == s.1;
        SWITCHES.iter().filter(is_on).count() as f64 / SWITCHES.len() as f64
    }

    /// The current that it takes now, in amperes.
    pub fn need(&self) -> Need {
        let f = match self.model() {
            Model::C6 => &C6,
            Model::C3 => &C3,
            Model::S3 => &S3,
            Model::S2 => &S2,
            Model::First => &FIRST,
            Model::H2 => &H2,
        };
        match self.rest.sleep {
            Sleep::Deep => return Need::flat(f.deep, Phase::Sleeps),
            // Bit 31 takes the power from all but the smallest part.
            Sleep::Light if self.get(base::POWER + 0x68) >> 31 != 0 => return Need::flat(f.lighter, Phase::Naps),
            Sleep::Light => return Need::flat(f.light, Phase::Naps),
            Sleep::Awake | Sleep::Soon => {}
        }
        let hz = HZ as f64 / f64::from(self.step);
        let parts = f.parts * self.awake_parts();
        let is_on = match self.model() {
            // These clocks are on from the start, whether a program has to do with the radio or not.
            Model::C3 | Model::S3 => self.own(C3_RADIO_CLOCKS) & C3_RADIO != 0 && (self.is_on_air() || self.has_bluetooth()),
            // Its radio doesn't run here.
            Model::H2 => false,
            Model::First => self.own(FIRST_RADIO_CLOCKS) & FIRST_RADIO == FIRST_RADIO,
            Model::S2 => self.own(S2_RADIO_CLOCKS) & FIRST_RADIO == FIRST_RADIO,
            Model::C6 => self.get(RADIO_CLOCKS) & FRONT != 0 && self.get(RADIO_OFF) & IS_OFF == 0,
        };
        let is_near = self.blue.is_used;
        let (radio, phase) = match self.sends_now() {
            Some(rate) if rate <= 11.0 && rate != 6.0 && rate != 9.0 => (f.sends_old, Phase::Sends),
            Some(_) => (f.sends, Phase::Sends),
            None if is_near && !self.is_on_air() => match self.blue.sends() {
                None => (0.0, Phase::Works),
                Some(true) => (f.near_sends, Phase::Sends),
                Some(false) => (f.near_hears, Phase::Hears),
            },
            None if is_on => (f.hears, Phase::Hears),
            None => (0.0, Phase::Works),
        };
        let rest = f.base + parts + radio;
        Need { works: rest + f.works * hz, waits: rest + f.waits * hz, phase }
    }
}

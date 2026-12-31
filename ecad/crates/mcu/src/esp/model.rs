//! The chips of this family that run here: where their memories are, what is burnt in, and what the tools have
//! to know of them.

use super::image;
use super::parts::front::Front;
use super::parts::{first, s3};
use super::space::Map;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Model {
    C6,
    C3,
    H2,
    S3,
    /// The first one, which has no letter behind its name.
    First,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Processors {
    Risc,
    Two,
}

/// Hertz of the clocks that its parts can choose from.
pub struct Speeds {
    pub quartz: f64,
    /// The quick one that needs no quartz.
    pub own: f64,
    /// What the serial ports, timers and the bus take from the multiplied clock, then the lamps with the converter,
    /// and what drives motors.
    pub usual: f64,
    pub light: f64,
    pub bridge: f64,
    pub flash: f64,
    /// By the number of the choice.
    pub sound: [f64; 4],
}

const C6_SPEEDS: Speeds = Speeds {
    quartz: 40e6,
    own: 17.5e6,
    usual: 80e6,
    light: 80e6,
    bridge: 160e6,
    flash: 80e6,
    sound: [40e6, 240e6, 160e6, 160e6],
};
const H2_SPEEDS: Speeds = Speeds {
    quartz: 32e6,
    own: 8.5e6,
    usual: 48e6,
    light: 96e6,
    bridge: 96e6,
    flash: 64e6,
    sound: [32e6, 96e6, 64e6, 64e6],
};

const FIRST_SPEEDS: Speeds = Speeds {
    quartz: 40e6,
    own: 8.5e6,
    usual: 80e6,
    light: 80e6,
    bridge: 160e6,
    flash: 80e6,
    sound: [40e6, 160e6, 160e6, 160e6],
};

pub const C6: Map = Map {
    rom: 0x4000_0000,
    start: 0x4000_0000,
    ram: (0x4080_0000, 0x4088_0000),
    low: (0x5000_0000, 0x5000_4000),
    flash: (0x4200_0000, 0x4300_0000),
    also: &[],
    inner: (0, 0),
    turned: (0, 0),
    apart: (0, 0, 0),
    has_atomics: true,
};

/// Its data and its program see the same memory at two places. The first 16 KB of it are only there for the
/// program, as those are what the cache leaves over.
const C3: Map = Map {
    rom: 0x4000_0000,
    start: 0x4000_0000,
    ram: (0x3FC7_C000, 0x3FCE_0000),
    low: (0x5000_0000, 0x5000_2000),
    flash: (0x4200_0000, 0x4280_0000),
    also: &[
        (0x4037_C000, 0x403E_0000, 0x3FC7_C000),
        (0x3C00_0000, 0x3C80_0000, 0x4200_0000),
        (0x3FF0_0000, 0x3FF2_0000, 0x4004_0000),
    ],
    inner: (0, 0),
    turned: (0, 0),
    apart: (0, 0, 0),
    has_atomics: false,
};

const H2: Map = Map {
    rom: 0x4000_0000,
    start: 0x4000_0000,
    ram: (0x4080_0000, 0x4085_0000),
    low: (0x5000_0000, 0x5000_1000),
    flash: (0x4200_0000, 0x4300_0000),
    also: &[],
    inner: (0, 0),
    turned: (0, 0),
    apart: (0, 0, 0),
    has_atomics: true,
};

/// Both names of the memory are 512 KB long here, though its first 32 KB are only there for the program and its last 64 KB
/// only for data. The two small ones that stay on stand one behind the other.
const S3: Map = Map {
    rom: 0x4000_0000,
    start: 0x4000_0400,
    ram: (0x3FC8_0000, 0x3FD0_0000),
    low: (0x5000_0000, 0x5000_4000),
    flash: (0x4200_0000, 0x4400_0000),
    also: &[
        (0x4037_0000, 0x403E_0000, 0x3FC8_0000),
        (0x3C00_0000, 0x3E00_0000, 0x4200_0000),
        (0x3FF0_0000, 0x3FF2_0000, 0x4004_0000),
        (0x600F_E000, 0x6010_0000, 0x5000_2000),
    ],
    inner: (0, 0),
    turned: (0, 0),
    apart: (0, 0, 0),
    has_atomics: true,
};

/// Its first memory for the program is the 64 KB that the caches may have, and then 128 KB of its own. The flash stands at
/// two places and the memory beside it at a third one. Here they follow each other, in the order of the table.
const FIRST: Map = Map {
    rom: 0x4000_0000,
    start: 0x4000_0400,
    ram: (0x3FFA_0000, 0x4000_0000),
    low: (0x5000_0000, 0x5000_4000),
    flash: (0x400D_0000, 0x4140_0000),
    also: &[
        (0x3F40_0000, 0x3F80_0000, 0x40C0_0000),
        (0x3F80_0000, 0x3FC0_0000, 0x4100_0000),
        (0x3FF9_0000, 0x3FFA_0000, 0x4006_0000),
        (0x3FF8_0000, 0x3FF8_2000, 0x5000_2000),
        (0x400C_0000, 0x400C_2000, 0x5000_2000),
    ],
    inner: (0x4007_0000, 0x400A_0000),
    turned: (0x400A_0000, 0x400C_0000),
    apart: (0x3FFE_0010, 0x3FFE_3F21, 0x3F10),
    has_atomics: true,
};

/// What Espressif has burnt in, and what the registers hold after a reset.
pub struct Burnt {
    pub rom: Arc<[u8]>,
    pub resets: Arc<[(u32, u32)]>,
    /// How the registers lead to the parts, if they aren't those of the ESP32-C6.
    pub front: Option<&'static Front>,
}

fn rows(text: &str) -> Vec<(u32, u32)> {
    let row = |line: &str| {
        let (at, value) = line.split_once(' ')?;
        Some((u32::from_str_radix(at, 16).ok()?, u32::from_str_radix(value, 16).ok()?))
    };
    text.lines().filter_map(row).collect()
}

impl Model {
    pub fn name(self) -> &'static str {
        match self {
            Model::C6 => "ESP32-C6",
            Model::C3 => "ESP32-C3",
            Model::H2 => "ESP32-H2",
            Model::S3 => "ESP32-S3",
            Model::First => "ESP32",
        }
    }

    pub fn map(self) -> Map {
        match self {
            Model::C6 => C6,
            Model::C3 => C3,
            Model::H2 => H2,
            Model::S3 => S3,
            Model::First => FIRST,
        }
    }

    /// Whether its parts are led as those of the ESP32-C3: sleep, clocks, interrupts and the cache.
    pub fn is_like_c3(self) -> bool {
        matches!(self, Model::C3 | Model::S3)
    }

    pub fn processors(self) -> Processors {
        match self {
            Model::S3 | Model::First => Processors::Two,
            _ => Processors::Risc,
        }
    }

    /// What nearly every board has beside it, in hertz.
    pub fn quartz(self) -> f64 {
        self.speeds().quartz
    }

    pub fn speeds(self) -> &'static Speeds {
        match self {
            Model::C6 | Model::C3 | Model::S3 => &C6_SPEEDS,
            Model::H2 => &H2_SPEEDS,
            Model::First => &FIRST_SPEEDS,
        }
    }

    pub fn files(self) -> image::Kind {
        let (number, bootloader): (u16, &'static [u8]) = match self {
            Model::C6 => (13, include_bytes!("../../data/esp32c6.bootloader.gz")),
            Model::C3 => (5, include_bytes!("../../data/esp32c3.bootloader.gz")),
            Model::H2 => (16, include_bytes!("../../data/esp32h2.bootloader.gz")),
            Model::S3 => (9, include_bytes!("../../data/esp32s3.bootloader.gz")),
            Model::First => (0, include_bytes!("../../data/esp32.bootloader.gz")),
        };
        let machine = if self.processors() == Processors::Risc { image::RISC } else { image::XTENSA };
        let begins = if self == Model::First { 0x1000 } else { 0 };
        image::Kind { number, map: self.map(), bootloader, begins, machine }
    }

    pub fn burnt(self) -> &'static Burnt {
        static ALL: [OnceLock<Burnt>; 5] = [const { OnceLock::new() }; 5];
        ALL[self as usize].get_or_init(|| {
            let usual = rows(include_str!("../../data/esp32c6.registers"));
            match self {
                Model::C6 => Burnt {
                    rom: image::unpack(include_bytes!("../../data/esp32c6.rom.gz")).into(),
                    resets: usual.into(),
                    front: None,
                },
                _ => {
                    let (own, rom, front) = match self {
                        Model::H2 => (include_str!("../../data/esp32h2.registers"), &include_bytes!("../../data/esp32h2.rom.gz")[..], Front::h2()),
                        Model::S3 => (include_str!("../../data/esp32s3.registers"), &include_bytes!("../../data/esp32s3.rom.gz")[..], Front::s3()),
                        Model::First => (include_str!("../../data/esp32.registers"), &include_bytes!("../../data/esp32.rom.gz")[..], Front::first()),
                        _ => (include_str!("../../data/esp32c3.registers"), &include_bytes!("../../data/esp32c3.rom.gz")[..], Front::c3()),
                    };
                    let mut own = rows(own);
                    match self {
                        Model::S3 => own.iter_mut().for_each(|r| r.0 = s3::as_c3(r.0)),
                        Model::First => own.iter_mut().for_each(|r| r.0 = first::as_own(r.0)),
                        _ => {}
                    }
                    Burnt {
                        rom: image::unpack(rom).into(),
                        resets: front.resets(&usual, &own).into(),
                        front: Some(Box::leak(Box::new(front))),
                    }
                }
            }
        })
    }
}

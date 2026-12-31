//! The chips of this family that run here: where their memories are, what is burnt in, and what the tools have
//! to know of them.

use super::image;
use super::parts::front::Front;
use super::parts::s3;
use super::space::Map;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Model {
    C6,
    C3,
    H2,
    S3,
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

pub const C6: Map = Map {
    rom: 0x4000_0000,
    start: 0x4000_0000,
    ram: (0x4080_0000, 0x4088_0000),
    low: (0x5000_0000, 0x5000_4000),
    flash: (0x4200_0000, 0x4300_0000),
    also: &[],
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
    has_atomics: false,
};

const H2: Map = Map {
    rom: 0x4000_0000,
    start: 0x4000_0000,
    ram: (0x4080_0000, 0x4085_0000),
    low: (0x5000_0000, 0x5000_1000),
    flash: (0x4200_0000, 0x4300_0000),
    also: &[],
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
        }
    }

    pub fn map(self) -> Map {
        match self {
            Model::C6 => C6,
            Model::C3 => C3,
            Model::H2 => H2,
            Model::S3 => S3,
        }
    }

    /// Whether its parts are led as those of the ESP32-C3: sleep, clocks, interrupts and the cache.
    pub fn is_like_c3(self) -> bool {
        matches!(self, Model::C3 | Model::S3)
    }

    pub fn processors(self) -> Processors {
        match self {
            Model::S3 => Processors::Two,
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
        }
    }

    pub fn files(self) -> image::Kind {
        let (number, bootloader): (u16, &'static [u8]) = match self {
            Model::C6 => (13, include_bytes!("../../data/esp32c6.bootloader.gz")),
            Model::C3 => (5, include_bytes!("../../data/esp32c3.bootloader.gz")),
            Model::H2 => (16, include_bytes!("../../data/esp32h2.bootloader.gz")),
            Model::S3 => (9, include_bytes!("../../data/esp32s3.bootloader.gz")),
        };
        let machine = if self.processors() == Processors::Risc { image::RISC } else { image::XTENSA };
        image::Kind { number, map: self.map(), bootloader, machine }
    }

    pub fn burnt(self) -> &'static Burnt {
        static ALL: [OnceLock<Burnt>; 4] = [const { OnceLock::new() }; 4];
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
                        _ => (include_str!("../../data/esp32c3.registers"), &include_bytes!("../../data/esp32c3.rom.gz")[..], Front::c3()),
                    };
                    let mut own = rows(own);
                    if self == Model::S3 {
                        own.iter_mut().for_each(|r| r.0 = s3::as_c3(r.0));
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

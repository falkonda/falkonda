//! The chips of this family that run here: where their memories are, what is burnt in, and what the tools have
//! to know of them.

use super::image;
use super::parts::front::Front;
use super::space::Map;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Model {
    C6,
    C3,
}

pub const C6: Map = Map {
    rom: 0x4000_0000,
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
        }
    }

    pub fn map(self) -> Map {
        match self {
            Model::C6 => C6,
            Model::C3 => C3,
        }
    }

    pub fn files(self) -> image::Kind {
        let (number, bootloader): (u16, &'static [u8]) = match self {
            Model::C6 => (13, include_bytes!("../../data/esp32c6.bootloader.gz")),
            Model::C3 => (5, include_bytes!("../../data/esp32c3.bootloader.gz")),
        };
        image::Kind { number, map: self.map(), bootloader }
    }

    pub fn burnt(self) -> &'static Burnt {
        static ALL: [OnceLock<Burnt>; 2] = [const { OnceLock::new() }; 2];
        ALL[self as usize].get_or_init(|| {
            let usual = rows(include_str!("../../data/esp32c6.registers"));
            match self {
                Model::C6 => Burnt {
                    rom: image::unpack(include_bytes!("../../data/esp32c6.rom.gz")).into(),
                    resets: usual.into(),
                    front: None,
                },
                Model::C3 => {
                    let own = rows(include_str!("../../data/esp32c3.registers"));
                    let front = Front::c3();
                    Burnt {
                        rom: image::unpack(include_bytes!("../../data/esp32c3.rom.gz")).into(),
                        resets: front.resets(&usual, &own).into(),
                        front: Some(Box::leak(Box::new(front))),
                    }
                }
            }
        })
    }
}

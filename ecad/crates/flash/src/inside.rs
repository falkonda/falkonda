//! What the pins of a chip do just now, from its own registers: chapter 9 of RM0008 (STM32F1), chapter 8 of RM0383
//! (STM32F4), sections 2.3.1 and 2.19.6 of the data sheet of the RP2040, chapters "IO MUX and GPIO Matrix" of the
//! manuals of ESP32-C3, C6 and H2. Those of the nRF52 are from memory, as Nordic keeps its sheets from programs.

use crate::link::Look;
use crate::trouble::Done;
use ecad_mcu::{Chip, EspModel};

/// What a pin is used for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Use {
    Input,
    Output,
    /// A part of the chip has it, such as its serial port.
    Part,
    /// For the converter, or not at all.
    Analog,
}

/// One pin of a chip that runs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct State {
    /// The same number as [`ecad_mcu::Leg::Pin`] has for it.
    pub pin: usize,
    pub name: String,
    pub used: Use,
    pub is_high: bool,
}

fn words(look: &mut dyn Look, at: u32, count: u32) -> Done<Vec<u32>> {
    Ok(look.peek(at, count * 4)?.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())
}

/// Whether the pins of this chip can be seen from outside.
pub fn shows_pins(chip: &Chip) -> bool {
    match chip {
        Chip::Avr(_) => false,
        Chip::Esp(c) => matches!(c.model, EspModel::C6 | EspModel::C3 | EspModel::H2),
        _ => true,
    }
}

/// All pins that the program has switched on.
pub fn pins(chip: &Chip, look: &mut dyn Look) -> Done<Vec<State>> {
    let mut all = Vec::new();
    let bit = |word: u32, k: usize| word >> k & 1 != 0;
    match chip {
        Chip::Stm32(c) => {
            let is_first = !c.is_big();
            let (clocks, shift, count, begin) = if is_first { (0x4002_1018, 2, 7, 0x4001_0800) } else { (0x4002_3830, 0, 11, 0x4002_0000) };
            let clocks = words(look, clocks, 1)?[0] >> shift;
            for port in (0..count).filter(|k| bit(clocks, *k)) {
                let own = words(look, begin + port as u32 * 0x400, 5)?;
                for k in 0..16 {
                    let (used, level) = if is_first {
                        let mode = own[k / 8] >> (4 * (k % 8)) & 15;
                        let used = match (mode & 3, mode >> 2) {
                            (0, 0) => Use::Analog,
                            (0, _) => Use::Input,
                            (_, 0 | 1) => Use::Output,
                            _ => Use::Part,
                        };
                        (used, own[2])
                    } else {
                        ([Use::Input, Use::Output, Use::Part, Use::Analog][(own[0] >> (2 * k) & 3) as usize], own[4])
                    };
                    let name = format!("P{}{k}", (b'A' + port as u8) as char);
                    all.push(State { pin: port * 16 + k, name, used, is_high: bit(level, k) });
                }
            }
        }
        Chip::Nrf(_) => {
            let count = if chip.name() == "nRF52840" || chip.name() == "nRF52833" { 2 } else { 1 };
            for port in 0..count {
                let own = words(look, 0x5000_0510 + 0x300 * port as u32, 2)?;
                for k in 0..if port == 0 { 32 } else { 16 } {
                    // Its parts take pins without saying so here.
                    let used = if bit(own[1], k) { Use::Output } else { Use::Input };
                    all.push(State { pin: port * 32 + k, name: format!("P{port}.{k:02}"), used, is_high: bit(own[0], k) });
                }
            }
        }
        Chip::Pico => {
            // A state and a choice for each.
            let own = words(look, 0x4001_4000, 60)?;
            for (k, two) in own.chunks_exact(2).enumerate() {
                let used = match two[1] & 31 {
                    31 => continue,
                    5 if bit(two[0], 13) => Use::Output,
                    5 => Use::Input,
                    _ => Use::Part,
                };
                all.push(State { pin: k, name: format!("GPIO{k}"), used, is_high: bit(two[0], 17) });
            }
        }
        Chip::Esp(c) if shows_pins(chip) => {
            let (begin, count) = match c.model {
                EspModel::C3 => (0x6000_4000, 22),
                EspModel::H2 => (0x6009_1000, 28),
                _ => (0x6009_1000, 31),
            };
            let (drives, level) = (words(look, begin + 0x20, 1)?[0], words(look, begin + 0x3C, 1)?[0]);
            // Which part gives the level. The last number says that it is the program.
            let from = words(look, begin + 0x554, count)?;
            // How each pad is switched. The serial port has two without the matrix.
            let (pads, serial) = match c.model {
                EspModel::C3 => (0x6000_9004, 20..=21),
                EspModel::H2 => (0x6009_0004, 23..=24),
                _ => (0x6009_0004, 16..=17),
            };
            let pads = words(look, pads, count)?;
            for (k, from) in from.iter().enumerate() {
                let used = match (bit(drives, k), from & 0xFF == 128) {
                    _ if pads[k] >> 12 & 7 > 1 || pads[k] >> 12 & 7 == 0 && serial.contains(&k) => Use::Part,
                    (false, _) => Use::Input,
                    (_, true) => Use::Output,
                    _ => Use::Part,
                };
                all.push(State { pin: k, name: format!("GPIO{k}"), used, is_high: bit(level, k) });
            }
        }
        _ => {}
    }
    Ok(all)
}

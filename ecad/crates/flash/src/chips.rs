//! What one has to know about a chip to write to it from outside: how it says who it is, and how its flash is cut.
//! From PM0075 and RM0008 (STM32F1), RM0090, RM0368, RM0383 and RM0390 (STM32F4), and section 2.8.3 and 2.19 of the data
//! sheet of the RP2040. Those of the nRF52 are from memory, as Nordic keeps its sheets from programs.

use ecad_mcu::Chip;
use std::ops::Range;

/// Where the pieces of its flash lie that are erased as one.
pub fn sectors(chip: &Chip, size: u32) -> Vec<Range<u32>> {
    let (from, _) = chip.flash().unwrap_or((0, 0));
    let even = |each: u32| (0..size.div_ceil(each)).map(|k| from + k * each..from + (k + 1) * each).collect();
    match chip {
        Chip::Stm32(c) if c.is_big() => {
            // Those with two megabytes have two halves that are cut alike.
            let half = if size > 1 << 20 { size / 2 } else { size };
            let mut all = Vec::new();
            let mut at = 0;
            while at < size {
                let long = match (at % half) >> 14 {
                    0..=3 => 0x4000,
                    4..=7 => 0x1_0000,
                    _ => 0x2_0000,
                };
                all.push(from + at..from + at + long);
                at += long;
            }
            all
        }
        // More than 128 KB are cut in pages of two.
        Chip::Stm32(_) => even(if size > 0x2_0000 { 2048 } else { 1024 }),
        Chip::Avr(m) => even(if m.flash > 0x4000 { 128 } else { 64 }),
        _ => even(4096),
    }
}

/// How an STM32F4 numbers a sector.
pub fn sector_number(from: u32, size: u32) -> u32 {
    let at = from & 0x7FF_FFFF;
    let half = if size > 1 << 20 { size / 2 } else { size };
    let (bank, at) = (at / half, at % half);
    let k = match at >> 14 {
        k @ 0..=3 => k,
        4..=7 => 4,
        _ => 4 + (at >> 17),
    };
    bank * 16 + k
}

/// The name of an STM32 by the number in its `DBGMCU_IDCODE`.
pub fn stm32(id: u32) -> Option<&'static str> {
    Some(match id & 0xFFF {
        0x410 => "STM32F103x8 or xB",
        0x412 => "STM32F103x4 or x6",
        0x414 => "STM32F103xC to xE",
        0x430 => "STM32F103xF or xG",
        0x418 => "STM32F105 or F107",
        0x420 | 0x428 => "STM32F100",
        0x413 => "STM32F405 or F407",
        0x419 => "STM32F427, F429, F437 or F439",
        0x423 => "STM32F401xB or xC",
        0x433 => "STM32F401xD or xE",
        0x458 => "STM32F410",
        0x431 => "STM32F411",
        0x421 => "STM32F446",
        0x434 => "STM32F469 or F479",
        0x441 => "STM32F412",
        0x463 => "STM32F413 or F423",
        0x411 => "STM32F2",
        0x422 | 0x432 | 0x438 | 0x439 | 0x446 => "STM32F3",
        0x440 | 0x442 | 0x444 | 0x445 | 0x448 => "STM32F0",
        0x449 | 0x451 | 0x452 => "STM32F7",
        0x450 | 0x480 | 0x483 => "STM32H7",
        0x468 | 0x469 | 0x479 => "STM32G4",
        0x415 | 0x435 | 0x461 | 0x462 | 0x464 | 0x470 | 0x471 => "STM32L4",
        _ => return None,
    })
}

/// Whether an STM32 with this number is one like ours.
pub fn is_like(chip: &Chip, id: u32) -> bool {
    let Chip::Stm32(c) = chip else { return false };
    let id = id & 0xFFF;
    let wanted: &[u32] = match c.name {
        n if n.starts_with("STM32F10") => {
            if c.flash <= 0x8000 { &[0x412] } else { &[0x410] }
        }
        n if n.starts_with("STM32F401") => &[0x423, 0x433],
        "STM32F405" | "STM32F407" | "STM32F415" | "STM32F417" => &[0x413],
        "STM32F427" | "STM32F429" | "STM32F437" | "STM32F439" => &[0x419],
        "STM32F410" => &[0x458],
        "STM32F411" => &[0x431],
        "STM32F412" => &[0x441],
        "STM32F413" | "STM32F423" => &[0x463],
        "STM32F446" => &[0x421],
        _ => &[0x434],
    };
    wanted.contains(&id)
}

/// How many bytes of memory from its begin on can be used to write with.
pub fn memory(chip: &Chip) -> u32 {
    match chip {
        Chip::Stm32(c) => c.ram as u32,
        Chip::Nrf(c) => c.ram as u32,
        Chip::Pico => 0x4_0000,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flash_is_cut_as_the_sheets_say() {
        let pill = Chip::of("STM32F103C8T6").unwrap();
        let cut = sectors(&pill, 0x1_0000);
        assert_eq!((cut.len(), cut[63].clone()), (64, 0x0800_FC00..0x0801_0000));
        let four = Chip::of("STM32F411CEU6").unwrap();
        let cut = sectors(&four, 0x8_0000);
        assert_eq!(cut.len(), 8);
        assert_eq!((cut[3].clone(), cut[4].clone()), (0x0800_C000..0x0801_0000, 0x0801_0000..0x0802_0000));
        for (k, s) in cut.iter().enumerate() {
            assert_eq!(sector_number(s.start, 0x8_0000), k as u32);
        }
        let large = Chip::of("STM32F429ZIT6").unwrap();
        let cut = sectors(&large, 0x20_0000);
        assert_eq!((cut.len(), sector_number(cut[12].start, 0x20_0000), sector_number(cut[23].start, 0x20_0000)), (24, 16, 27));
        assert!(is_like(&pill, 0x2003_6410) && !is_like(&pill, 0x1000_6431));
    }
}

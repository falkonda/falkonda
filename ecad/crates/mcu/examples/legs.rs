//! Writes `data/stm32f4.pins`, which says what each pin of an STM32F4 can be given to:
//! `legs FOLDER > data/stm32f4.pins`, with the folder `variants/STM32F4xx` of Arduino_Core_STM32 (BSD-3-Clause),
//! whose tables are made from ST's own descriptions of its chips.
//!
//! A line is the pin, the number of its alternate function, what that is, and which chips have it, a bit for each
//! of `KINDS`. `T2.1` is a channel of a timer (`N` behind it for the opposite one), `S2` and `R2` send and hear on a
//! serial port, `K1`, `O1`, `I1` and `C1` are clock, out, in and choice of an SPI, `W1` and `L1` clock and data of an I²C, `U+` and
//! `U-` are USB.

use std::collections::BTreeMap;

/// Those with the same peripherals, and other names that they have.
const KINDS: [&str; 10] = ["F401", "F405", "F407", "F410", "F411", "F412", "F413", "F427", "F446", "F469"];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args().nth(1).ok_or("Which folder?")?;
    let mut all: BTreeMap<(char, u8, u8, String), u16> = BTreeMap::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = if name.starts_with("F429") { "F427" } else { &name[..4] };
        let Some(kind) = KINDS.iter().position(|k| *k == kind) else { continue };
        let text = std::fs::read_to_string(entry.path().join("PeripheralPins.c"))?;
        let mut table = "";
        for line in text.lines().map(str::trim) {
            if let Some(rest) = line.split_once("PinMap_").filter(|_| line.contains("[]")) {
                table = rest.1.split('[').next().unwrap_or("");
                continue;
            }
            let Some(rest) = line.strip_prefix("{P") else { continue };
            let words: Vec<&str> = rest.split([',', '(', ')', '}', ' ']).filter(|w| !w.is_empty()).collect();
            let port = rest.chars().next().unwrap_or('?');
            let bit: u8 = words[0][2..].split('_').next().unwrap_or("").parse()?;
            let part = words[1];
            let number = &part[part.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |k| k + 1)..];
            let role = match table {
                "TIM" => {
                    let k = words.iter().position(|w| w.starts_with("GPIO_AF")).ok_or("no function")?;
                    format!("T{number}.{}{}", words[k + 1], if words[k + 2] == "1" { "N" } else { "" })
                }
                "UART_TX" => format!("S{number}"),
                "UART_RX" => format!("R{number}"),
                "SPI_SCLK" => format!("K{number}"),
                "SPI_MOSI" => format!("O{number}"),
                "SPI_MISO" => format!("I{number}"),
                "SPI_SSEL" => format!("C{number}"),
                "I2C_SCL" if part.starts_with("I2C") => format!("W{number}"),
                "I2C_SDA" if part.starts_with("I2C") => format!("L{number}"),
                "USB_OTG_FS" if line.ends_with("_DP") => "U+".to_owned(),
                "USB_OTG_FS" if line.ends_with("_DM") => "U-".to_owned(),
                _ => continue,
            };
            let function = words.iter().find_map(|w| w.strip_prefix("GPIO_AF")).ok_or("no function")?;
            let function = function.split('_').next().unwrap_or("").parse()?;
            *all.entry((port, bit, function, role)).or_default() |= 1 << kind;
        }
    }
    let mut last: Option<(char, u8, u8, u16)> = None;
    for ((port, bit, function, role), kinds) in all {
        println!("{port}{bit} {function} {role} {kinds:X}");
        if last.is_some_and(|l| (l.0, l.1, l.2) == (port, bit, function) && l.3 & kinds != 0) {
            eprintln!("Two at once: {port}{bit} {function} {role}");
        }
        last = Some((port, bit, function, kinds));
    }
    Ok(())
}

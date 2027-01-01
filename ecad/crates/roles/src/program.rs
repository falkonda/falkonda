//! How a program gets into a processor. Without one of these ways a board with it never does anything.

use ecad_say::word;

/// A family of processors.
pub struct Family {
    starts: &'static [&'static str],
    /// The names of the pins of each way in. All of one way are needed. A name with `|` has others that mean the same.
    ways: &'static [&'static [&'static str]],
    /// What a small plug for it has, from the top. Ground comes last and is not said here.
    pub plug: &'static [&'static str],
    /// What one connects there.
    pub tool: &'static str,
}

const SERIAL: &str = word!("a small USB adapter for serial lines, set to 3.3 V");
const TX: &str = "TXD0|U0TXD|TXD";
const RX: &str = "RXD0|U0RXD|RXD";
const V33: &str = "3V3|VDD|VDD3P3";
const EN: &str = "EN|CHIP_EN|CHIP_PU";
const ISP: &str = word!("an ISP programmer, such as a USBasp");

/// The first that fits counts.
const ALL: [Family; 16] = [
    Family { starts: &["ESP32-C3"], ways: &[&[TX, RX], &["IO18|GPIO18", "IO19|GPIO19"]], plug: &[V33, TX, RX, EN, "IO9|GPIO9"], tool: SERIAL },
    Family { starts: &["ESP32-C6"], ways: &[&[TX, RX], &["IO12|GPIO12", "IO13|GPIO13"]], plug: &[V33, TX, RX, EN, "IO9|GPIO9"], tool: SERIAL },
    Family { starts: &["ESP32-H2"], ways: &[&[TX, RX], &["IO26|GPIO26", "IO27|GPIO27"]], plug: &[V33, TX, RX, EN, "IO9|GPIO9"], tool: SERIAL },
    Family { starts: &["ESP32-S2", "ESP32-S3"], ways: &[&[TX, RX], &["USB_D-|IO19", "USB_D+|IO20"]], plug: &[V33, TX, RX, EN, "IO0|GPIO0"], tool: SERIAL },
    Family { starts: &["ESP32"], ways: &[&[TX, RX]], plug: &[V33, TX, RX, EN, "IO0|GPIO0"], tool: SERIAL },
    Family { starts: &["ESP8266", "ESP-"], ways: &[&[TX, RX]], plug: &["VCC|VDD|3V3|VDDA", TX, RX, "RST|EXT_RSTB", "GPIO0|IO0"], tool: SERIAL },
    Family { starts: &["STM32", "GD32", "AT32", "APM32"], ways: &[&["PA13", "PA14"], &["PA11", "PA12"]], plug: &["VDD", "PA13", "PA14", "NRST"], tool: word!("an ST-Link") },
    Family { starts: &["RP2040", "RP2350", "RP2354"], ways: &[&["USB_DP", "USB_DM"], &["SWD|SWDIO", "SWCLK"]], plug: &["SWD|SWDIO", "SWCLK"], tool: word!("a Raspberry Pi debug probe") },
    Family { starts: &["NRF5"], ways: &[&["SWDIO", "SWDCLK|SWCLK"]], plug: &["VDD", "SWDIO", "SWDCLK|SWCLK"], tool: word!("a J-Link or another SWD probe") },
    Family { starts: &["ATSAMD"], ways: &[&["PA30", "PA31"], &["PA24", "PA25"]], plug: &["VDDIN|VDDIO|VDDANA", "PA31", "PA30", "RESET|RESETN"], tool: word!("a J-Link or another SWD probe") },
    Family { starts: &["ATMEGA48", "ATMEGA88", "ATMEGA168", "ATMEGA328"], ways: &[&["PB3", "PB4", "PB5"], &["PD0", "PD1"]], plug: &["VCC", "PB3", "PB4", "PB5", "RESET|PC6"], tool: ISP },
    Family { starts: &["ATMEGA16U", "ATMEGA32U"], ways: &[&["D+|DP", "D-|DM"], &["PB1", "PB2", "PB3"]], plug: &["VCC", "PB2", "PB3", "PB1", "RESET"], tool: ISP },
    Family { starts: &["ATMEGA640", "ATMEGA1280", "ATMEGA2560", "ATMEGA1281", "ATMEGA2561"], ways: &[&["PB1", "PB2", "PB3"], &["PE0", "PE1"]], plug: &["VCC", "PB2", "PB3", "PB1", "RESET"], tool: ISP },
    Family { starts: &["ATTINY25", "ATTINY45", "ATTINY85", "ATTINY13"], ways: &[&["PB0", "PB1", "PB2"]], plug: &["VCC", "PB0", "PB1", "PB2", "RESET|PB5"], tool: ISP },
    Family { starts: &["ATTINY24", "ATTINY44", "ATTINY84"], ways: &[&["PA4", "PA5", "PA6"]], plug: &["VCC", "PA6", "PA5", "PA4", "RESET|PB3"], tool: ISP },
    Family { starts: &["CH32V003"], ways: &[&["PD1"]], plug: &["VDD", "PD1"], tool: word!("a WCH-LinkE") },
];

/// Pins that a processor of Espressif looks at when it starts, by their numbers. A resistor or another chip there can
/// keep programs from getting in. From the chapters "Strapping Pins" of its data sheets.
const STARTS: [(&str, &[u32]); 6] = [
    ("ESP32-C3", &[2, 8, 9]),
    ("ESP32-C6", &[4, 5, 8, 9, 15]),
    ("ESP32-S2", &[0, 45, 46]),
    ("ESP32-S3", &[0, 3, 45, 46]),
    ("ESP32-WROOM", &[0, 2, 5, 12, 15]),
    ("ESP32-WROVER", &[0, 2, 5, 12, 15]),
];

/// Whether a pin decides how the chip with this name starts.
pub fn decides_start(chip: &str, pin: &str) -> bool {
    let chip = chip.to_uppercase();
    let number = |t: &str| t.strip_prefix("GPIO").or(t.strip_prefix("IO"))?.parse::<u32>().ok();
    let own = STARTS.iter().find(|(name, _)| chip.starts_with(name));
    own.is_some_and(|(_, pins)| pin.to_uppercase().split(['/', ' ']).filter_map(number).any(|n| pins.contains(&n)))
}

/// The family of a processor by the name of its symbol. `None` for all others.
pub fn family(name: &str) -> Option<&'static Family> {
    let name = name.to_uppercase();
    // Finished boards have a plug of their own.
    if name.contains("DEVKIT") {
        return None;
    }
    ALL.iter().find(|f| f.starts.iter().any(|s| name.starts_with(s)))
}

/// Whether a pin with this name is the one that a word above means. Pins have many names in one: `TXD0/IO1`.
pub fn is_called(pin: &str, word: &str) -> bool {
    let is_between = |c: char| matches!(c, '/' | '~' | '{' | '}' | '(' | ')' | ' ' | ',');
    word.split('|').any(|w| pin.split(is_between).any(|t| t.eq_ignore_ascii_case(w)))
}

impl Family {
    /// The pins of the first way, if there is no way in: `is_used` tells whether a pin is connected.
    pub fn lacks(&self, names: &[&str], is_used: impl Fn(&str) -> bool) -> Option<Vec<String>> {
        let find = |word: &str| names.iter().find(|n| is_called(n, word)).copied();
        let ways: Vec<Vec<&str>> = self.ways.iter().filter_map(|w| w.iter().map(|p| find(p)).collect()).collect();
        let is_open = |way: &Vec<&str>| way.iter().any(|p| !is_used(p));
        let first = ways.first().filter(|_| ways.iter().all(is_open))?;
        Some(first.iter().map(|p| (*p).to_owned()).collect())
    }

    /// What the tool calls a pin that the chip only numbers: `SWDIO` for PA13 of an STM32.
    pub fn calls(&self, word: &str) -> Option<&'static str> {
        let own: &[(&str, &str)] = match self.starts[0] {
            "STM32" => &[("PA13", "SWDIO"), ("PA14", "SWCLK")],
            "ATSAMD" => &[("PA31", "SWDIO"), ("PA30", "SWCLK")],
            "ATMEGA48" => &[("PB3", "MOSI"), ("PB4", "MISO"), ("PB5", "SCK"), ("RESET|PC6", "RESET")],
            "ATMEGA16U" | "ATMEGA640" => &[("PB2", "MOSI"), ("PB3", "MISO"), ("PB1", "SCK")],
            "ATTINY25" => &[("PB0", "MOSI"), ("PB1", "MISO"), ("PB2", "SCK"), ("RESET|PB5", "RESET")],
            "ATTINY24" => &[("PA6", "MOSI"), ("PA5", "MISO"), ("PA4", "SCK"), ("RESET|PB3", "RESET")],
            "CH32V003" => &[("PD1", "SWIO")],
            _ => &[],
        };
        own.iter().find(|(p, _)| *p == word).map(|(_, name)| *name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_esp32_needs_its_serial_lines() {
        let names = ["GND", "3V3", "EN", "IO0", "TXD0/IO1", "RXD0/IO3", "IO18"];
        let esp = family("ESP32-WROOM-32E").unwrap();
        assert_eq!(esp.lacks(&names, |_| false).unwrap(), ["TXD0/IO1", "RXD0/IO3"]);
        assert_eq!(esp.lacks(&names, |p| p.starts_with("TXD0")).unwrap().len(), 2);
        assert!(esp.lacks(&names, |p| p.contains("XD0")).is_none());
        assert!(family("LM358").is_none());
    }

    #[test]
    fn some_pins_decide_how_a_chip_starts() {
        assert!(decides_start("ESP32-WROOM-32E", "IO2") && !decides_start("ESP32-WROOM-32E", "IO4"));
        assert!(decides_start("ESP32-S3-WROOM-1", "GPIO46/LOG") && !decides_start("ATmega328P", "IO2"));
    }

    #[test]
    fn usb_is_a_way_in_for_those_that_have_it() {
        let names = ["TXD0", "RXD0", "USB_D-/IO19", "USB_D+/IO20"];
        let esp = family("ESP32-S3-WROOM-1").unwrap();
        assert!(esp.lacks(&names, |_| false).is_some());
        assert!(esp.lacks(&names, |p| p.starts_with("USB")).is_none());
    }
}

//! The processors that a list can have, which of their pins are free to use, and their pages.
//!
//! From the hardware design guidelines of Espressif for the ESP32-C3, C6 and S3 (docs.espressif.com, page "Schematic
//! Checklist") and "Hardware design with RP2040" of Raspberry Pi (pages 7 to 11), read on 2026-12-31.

use ecad_say::Said;
use super::plate::{Bit, Legs, Plate, To, V33, bit, capacitor, net, resistor};
use crate::Refusal;
use crate::ready::Ready;
use ecad_schematic::Shape;

/// A pin that a program can use: its number in the program, and the one on the part.
pub struct Io {
    pub gpio: u8,
    pub pad: &'static str,
}

pub struct Brain {
    /// As people write it.
    pub name: &'static str,
    pub symbol: &'static str,
    pub footprint: &'static str,
    pub value: &'static str,
    /// What its 3.3 V supply has to give, in amperes.
    pub amps: f64,
    /// In the order in which they are given away: those side by side on the part follow each other. Pins that decide how the
    /// chip starts, and those that it needs for itself, are not here.
    pub pins: &'static [Io],
    /// Which of them can measure a voltage.
    pub measure: &'static [u8],
    /// Pairs that its first I2C can use, or none if that can go anywhere.
    pub i2c: &'static [(u8, u8)],
    /// Clock, data out and data in of SPI, or none if they can go anywhere.
    pub spi: Option<(u8, u8, u8)>,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A module: numbers of its pins for supply, ground, start, boot, data of USB, what else has to be pulled up, and how
    /// many other pins there are is found in the library.
    Module { supply: &'static str, ground: &'static str, start: &'static str, boot: &'static str, minus: &'static str, plus: &'static str, up: &'static [(&'static str, &'static str)] },
    Rp2040,
}

const fn io(gpio: u8, pad: &'static str) -> Io {
    Io { gpio, pad }
}

pub const BRAINS: &[Brain] = &[
    Brain {
        name: "ESP32-C3",
        symbol: "RF_Module:ESP32-C3-WROOM-02",
        footprint: "RF_Module:ESP32-C3-WROOM-02",
        value: "ESP32-C3-WROOM-02",
        amps: 0.5,
        pins: &[io(4, "3"), io(5, "4"), io(6, "5"), io(7, "6"), io(10, "10"), io(0, "18"), io(1, "17"), io(3, "15"), io(20, "11"), io(21, "12")],
        measure: &[0, 1, 3, 4],
        i2c: &[],
        spi: None,
        kind: Kind::Module { supply: "1", ground: "9", start: "2", boot: "8", minus: "13", plus: "14", up: &[("16", "IO2"), ("7", "IO8")] },
    },
    Brain {
        name: "ESP32-C6",
        symbol: "RF_Module:ESP32-C6-MINI-1",
        footprint: "RF_Module:ESP32-C6-MINI-1",
        value: "ESP32-C6-MINI-1",
        amps: 0.5,
        pins: &[
            io(18, "24"), io(19, "25"), io(20, "26"), io(21, "27"), io(22, "28"), io(23, "29"), io(14, "19"), io(6, "15"), io(7, "16"), io(3, "6"), io(2, "5"),
            io(1, "13"), io(0, "12"), io(17, "30"), io(16, "31"),
        ],
        measure: &[0, 1, 2, 3, 6],
        i2c: &[],
        spi: None,
        kind: Kind::Module { supply: "3", ground: "1", start: "8", boot: "23", minus: "17", plus: "18", up: &[("22", "IO8")] },
    },
    Brain {
        name: "ESP32-S3",
        symbol: "RF_Module:ESP32-S3-WROOM-1",
        footprint: "RF_Module:ESP32-S3-WROOM-1",
        value: "ESP32-S3-WROOM-1-N16",
        amps: 0.5,
        pins: &[
            io(4, "4"), io(5, "5"), io(6, "6"), io(7, "7"), io(15, "8"), io(16, "9"), io(17, "10"), io(18, "11"), io(8, "12"), io(9, "17"), io(10, "18"),
            io(11, "19"), io(12, "20"), io(13, "21"), io(14, "22"), io(21, "23"), io(47, "24"), io(48, "25"), io(38, "31"), io(39, "32"), io(40, "33"),
            io(41, "34"), io(42, "35"), io(2, "38"), io(1, "39"),
        ],
        measure: &[1, 2, 4, 5, 6, 7, 8, 9, 10],
        i2c: &[],
        spi: None,
        kind: Kind::Module { supply: "2", ground: "1", start: "3", boot: "27", minus: "13", plus: "14", up: &[] },
    },
    Brain {
        name: "RP2040",
        symbol: "MCU_RaspberryPi:RP2040",
        footprint: "Package_DFN_QFN:QFN-56-1EP_7x7mm_P0.4mm_EP3.2x3.2mm",
        value: "RP2040",
        amps: 0.2,
        pins: &[
            io(0, "2"), io(1, "3"), io(2, "4"), io(3, "5"), io(4, "6"), io(5, "7"), io(6, "8"), io(7, "9"), io(8, "11"), io(9, "12"), io(10, "13"), io(11, "14"),
            io(12, "15"), io(13, "16"), io(14, "17"), io(15, "18"), io(16, "27"), io(17, "28"), io(18, "29"), io(19, "30"), io(20, "31"), io(21, "32"),
            io(22, "34"), io(23, "35"), io(24, "36"), io(25, "37"), io(26, "38"), io(27, "39"), io(28, "40"), io(29, "41"),
        ],
        measure: &[26, 27, 28, 29],
        i2c: &[(4, 5), (8, 9), (12, 13), (0, 1), (20, 21)],
        spi: Some((18, 19, 16)),
        kind: Kind::Rp2040,
    },
];

/// A pin with the net on it. `gpio` is its number in a program.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Given {
    pub net: String,
    pub gpio: u8,
    pub pad: &'static str,
}

/// What a net needs of its pin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Need {
    /// Measures a voltage.
    Volts,
    I2cData,
    I2cClock,
    SpiClock,
    SpiOut,
    SpiIn,
    /// Any pin.
    Any,
}

/// Gives each net a pin, the pickiest first, so that what goes to the same place lies side by side.
pub fn give(brain: &Brain, needs: &[(String, Need)]) -> Result<Vec<Given>, String> {
    let short = || {
        format!(
            "the {} has {} pins to use, and this list needs {}. {}",
            brain.name,
            brain.pins.len(),
            needs.len(),
            if brain.pins.len() < 25 { "Take the ESP32-S3 or the RP2040, or leave something out" } else { "Leave something out" }
        )
    };
    let mut free: Vec<&Io> = brain.pins.iter().collect();
    let mut out: Vec<Option<Given>> = vec![None; needs.len()];
    let mut take = |i: usize, fits: &dyn Fn(u8) -> bool| -> Result<(), String> {
        let k = free.iter().position(|p| fits(p.gpio)).ok_or_else(short)?;
        let io = free.remove(k);
        out[i] = Some(Given { net: needs[i].0.clone(), gpio: io.gpio, pad: io.pad });
        Ok(())
    };
    let find = |n: Need| needs.iter().position(|x| x.1 == n);
    let is_measured = |g: u8| brain.measure.contains(&g);
    if let Some((clock, to, from)) = brain.spi {
        for (need, pin) in [(Need::SpiClock, clock), (Need::SpiOut, to), (Need::SpiIn, from)] {
            if let Some(i) = find(need) {
                take(i, &|g| g == pin)?;
            }
        }
    }
    if let (Some(data), Some(clock), Some(&(a, b))) = (find(Need::I2cData), find(Need::I2cClock), brain.i2c.first()) {
        take(data, &|g| g == a)?;
        take(clock, &|g| g == b)?;
    }
    let volts = needs.iter().filter(|n| n.1 == Need::Volts).count();
    if volts > brain.measure.len() {
        return Err(format!("the {} can measure {} voltages, and this list needs {volts}", brain.name, brain.measure.len()));
    }
    for i in (0..needs.len()).filter(|i| needs[*i].1 == Need::Volts) {
        take(i, &is_measured)?;
    }
    let mut taken = Vec::new();
    for (i, (_, need)) in needs.iter().enumerate() {
        let is_done = match need {
            Need::Volts => true,
            Need::I2cData | Need::I2cClock => !brain.i2c.is_empty(),
            Need::SpiClock | Need::SpiOut | Need::SpiIn => brain.spi.is_some(),
            Need::Any => false,
        };
        if !is_done {
            taken.push(i);
        }
    }
    for i in taken {
        // Pins that can measure are kept for later, as long as there are others.
        take(i, &|g| !is_measured(g)).or_else(|_| take(i, &|_| true))?;
    }
    Ok(out.into_iter().flatten().collect())
}

fn button(role: &'static str, why: &str) -> Bit {
    bit("Switch:SW_Push", role, "Button_Switch_SMD:SW_SPST_TL3342", role, why)
}

/// The way a signal goes, seen from the processor.
fn shape(net: &str) -> Shape {
    let inputs = ["BUTTON", "LIGHT", "KNOB", "TURN", "BATTERY", "MISO"];
    let outputs = ["LAMP", "PIXELS", "BUZZER", "SWITCH", "SERVO", "SCL", "SCK", "MOSI", "CARD"];
    match () {
        () if inputs.iter().any(|i| net.starts_with(i)) => Shape::Input,
        () if outputs.iter().any(|o| net.starts_with(o)) => Shape::Output,
        () => Shape::Bidirectional,
    }
}

const I2C_WHY: &str = "holds the I2C line up while nobody talks. 4.7k is good for the few chips and the short lines of one board (BME280 data sheet, page 39)";

/// The page of a processor with its parts.
pub fn page(brain: &Brain, given: &[Given], legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let has_i2c = given.iter().any(|g| g.net == "SDA");
    let at = |pad: &str| given.iter().find(|g| g.pad == pad).map(|g| {
        let shape = shape(&g.net);
        if g.net == "SDA" || g.net == "SCL" { To::Both(g.net.clone(), shape) } else { To::Port(g.net.clone(), shape) }
    });
    let mut check = Vec::new();
    let usb = |ohms: &str, why: &str, p: &mut Plate| -> Result<(), Refusal> {
        p.head("USB data");
        for (own, port) in [("USB_M", "USB_D-"), ("USB_P", "USB_D+")] {
            p.hang(net(own), vec![(resistor(ohms, "USB resistor", why), To::Port(port.into(), Shape::Bidirectional))])?;
        }
        Ok(())
    };
    match brain.kind {
        Kind::Module { supply, ground, start, boot, minus, plus, up } => {
            let mut joins: Vec<(&str, To)> = vec![(supply, V33), (ground, To::Ground), (start, net("EN")), (boot, net("BOOT")), (minus, net("USB_M")), (plus, net("USB_P"))];
            joins.extend(up.iter().map(|(pad, name)| (*pad, net(name))));
            let all = legs.numbers(brain.symbol)?;
            let rest: Vec<(&str, To)> = all.iter().filter(|n| !joins.iter().any(|j| j.0 == **n)).map(|n| (n.as_str(), at(n).unwrap_or(To::Open))).collect();
            joins.extend(rest);
            let why = "runs the program. Wi-Fi, Bluetooth and the antenna are in the module, and it takes new programs over its own USB";
            p.chip(&bit(brain.symbol, brain.value, brain.footprint, "Processor", why), &joins)?;
            p.next_row();
            p.head("Supply of the module");
            p.stores(&V33, &[
                ("10uF 10V X5R", "gives the current for the short bursts of the radio"),
                ("100nF 16V X7R", "takes the quick edges, so it is the closest to the supply pin"),
            ])?;
            p.head("Start and reset");
            let slow = "lets the supply come up before the chip starts, together with its partner: 10k and 1uF, as the maker asks for";
            p.hang(V33, vec![(resistor("10k", "Start resistor", slow), net("EN")), (capacitor("1uF 10V X7R", "Start capacitor", slow), To::Ground)])?;
            p.hang(net("EN"), vec![(button("Reset", "starts the program anew"), To::Ground)])?;
            p.head("Start in loading mode");
            let hold = "holds the pin up, so that the chip starts its program. No large capacitor belongs here, or it would wait for a download";
            p.hang(V33, vec![
                (resistor("10k", "Boot resistor", hold), net("BOOT")),
                (button("Boot", "held down while Reset is pressed, the chip waits for a new program"), To::Ground),
            ])?;
            if !up.is_empty() {
                p.next_row();
                p.head("Pins that decide how the chip starts");
            }
            for (_, name) in up {
                let why = "holds a pin up that decides how the chip starts, as the maker asks for";
                p.hang(V33, vec![(resistor("10k", "Start resistor", why), net(name))])?;
            }
            usb("22", "damps the edges on the data line of USB. The maker suggests to begin with 22 or 33 ohm", &mut p)?;
            check.push(Said::same("Leave the end of the module with the antenna at the edge of the board, without copper below and beside it."));
        }
        Kind::Rp2040 => {
            let v11 = To::Supply("power:+1V1");
            let mut joins = vec![
                ("1 10 22 33 42 49 43 44 48", V33), ("23 50 45", v11.clone()), ("57 19", To::Ground), ("20", net("XIN")), ("21", net("XOUT")), ("26", net("RUN")),
                ("24 25", To::Open), ("46", net("USB_M")), ("47", net("USB_P")), ("51", net("FLASH_D3")), ("52", net("FLASH_CLK")), ("53", net("FLASH_D0")),
                ("54", net("FLASH_D2")), ("55", net("FLASH_D1")), ("56", net("FLASH_CS")),
            ];
            joins.extend(brain.pins.iter().map(|io| (io.pad, at(io.pad).unwrap_or(To::Open))));
            p.chip(&bit(brain.symbol, brain.value, brain.footprint, "Processor", "runs the program, and takes new ones over its own USB"), &joins)?;
            let memory = bit(
                "Memory_Flash:W25Q128JVS", "W25Q128JVSIQ", "Package_SO:SOIC-8_5.3x5.3mm_P1.27mm", "Program memory",
                "keeps the program: 16 MB, the one that Raspberry Pi uses in its own example",
            );
            p.chip(&memory, &[
                ("1", net("FLASH_CS")), ("2", net("FLASH_D1")), ("3", net("FLASH_D2")), ("4", To::Ground), ("5", net("FLASH_D0")), ("6", net("FLASH_CLK")),
                ("7", net("FLASH_D3")), ("8", V33),
            ])?;
            let quartz = bit(
                "Device:Crystal_GND24", "12MHz 10pF ABM8-272-T3", "Crystal:Crystal_SMD_Abracon_ABM8G-4Pin_3.2x2.5mm", "Crystal",
                "gives the clock. The start program of the chip needs 12 MHz for USB",
            );
            p.chip(&quartz, &[("1", net("XIN")), ("2 4", To::Ground), ("3", net("XTAL"))])?;
            p.next_row();
            p.head("Clock");
            let load = "loads the crystal as it is made for: 10 pF with both and the tracks";
            p.hang(net("XOUT"), vec![
                (resistor("1k", "Crystal resistor", "keeps the crystal from being driven too hard"), net("XTAL")),
                (capacitor("15pF 50V C0G", "Crystal capacitor", load), To::Ground),
            ])?;
            p.hang(net("XIN"), vec![(capacitor("15pF 50V C0G", "Crystal capacitor", load), To::Ground)])?;
            p.head("Start in loading mode");
            p.hang(net("FLASH_CS"), vec![
                (resistor("1k", "Boot resistor", "lets the chip still talk to the memory while the button is held"), To::Open),
                (button("Boot", "held down while Reset is pressed, the chip shows up as a drive that takes a new program"), To::Ground),
            ])?;
            p.head("Reset");
            let hold = "holds the pin up, so that the chip runs";
            p.hang(V33, vec![(resistor("10k", "Reset resistor", hold), net("RUN")), (button("Reset", "starts the program anew"), To::Ground)])?;
            usb("27", "makes the data line fit the 90 ohm of USB", &mut p)?;
            p.next_row();
            p.head("One capacitor for each supply pin");
            let near = "takes the quick edges of one supply pin, so it is right beside it";
            p.stores(&V33, &[("100nF 16V X7R", near); 8])?;
            p.stores(&V33, &[("1uF 10V X7R", "steadies the input of the regulator in the chip, beside pin 44")])?;
            p.next_row();
            p.head("Supply of the core, 1.1 V from the chip itself");
            p.stores(&v11, &[("1uF 10V X7R", "keeps the regulator in the chip steady, beside pin 45"), ("100nF 16V X7R", near), ("100nF 16V X7R", near)])?;
        }
    }
    if has_i2c {
        p.head("Lines of I2C");
        for name in ["SDA", "SCL"] {
            p.hang(V33, vec![(resistor("4.7k", "I2C pull-up", I2C_WHY), net(name))])?;
        }
    }
    let below = p.below();
    let radio = if brain.name.starts_with("ESP32") { " with Wi-Fi and Bluetooth" } else { "" };
    let summary = format!("{}: the processor{radio}, with all that it needs to start and to take a program over USB", brain.name);
    Ok(Ready::new(Said::name(format!("Processor {}", brain.name)), Said::name(summary), check, p.d, below))
}

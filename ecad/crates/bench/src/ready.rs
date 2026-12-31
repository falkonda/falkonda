//! Ready boards with a processor that sit on another board: an Arduino Nano, a Raspberry Pi Pico, a Blue Pill.
//! They have a regulator, a USB socket and a lamp of their own.
//!
//! What is on them is from the drawings that their makers publish, and what their lamps for power and their
//! chips for USB take is usual for them.

use crate::element::{Curve, Does, End};
use crate::figures::{Loss, USUAL};
use crate::input::Input;
use crate::stand::Builder;
use crate::view::{Rails, View};
use crate::{Grade, amps, three};
use ecad_board::NetId;
use ecad_mcu::{Chip, Leg};
use ecad_roles::{Kind, NetKind, PadRef};

/// How power goes from one of its supplies to another.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    /// By a Schottky diode.
    Diode,
    /// By a transistor that hardly resists, or by a wire.
    Wire,
    /// So many volts, and what it needs on top.
    Linear(f64, f64),
    /// So many volts, also from less.
    Coil(f64),
}

/// A lamp that the program switches.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Lamp {
    /// The pin of the processor.
    pub pin: usize,
    pub colour: [u8; 3],
    volts: f64,
    ohms: f64,
    /// Whether it shines while the pin is low.
    is_low: bool,
}

const fn lamp(pin: usize, colour: [u8; 3], volts: f64, ohms: f64, is_low: bool) -> Lamp {
    Lamp { pin, colour, volts, ohms, is_low }
}

const RED: [u8; 3] = [255, 50, 40];
const GREEN: [u8; 3] = [60, 255, 90];
const BLUE: [u8; 3] = [60, 110, 255];
const AMBER: [u8; 3] = [255, 150, 40];

#[derive(Debug)]
pub(crate) struct Ready {
    /// What it is called, without anything between the letters and digits.
    names: &'static [&'static str],
    /// Its processor, as [`Chip::of`] knows it, and the clock that it has.
    chip: &'static str,
    quartz: f64,
    /// Its supplies, by the names of their pins.
    rails: &'static [&'static [&'static str]],
    ways: &'static [(usize, usize, Way)],
    /// The supply that comes from its USB socket.
    usb: Option<usize>,
    /// That of its processor, with what it takes, normally and at most.
    core: (usize, f64, f64),
    /// What else is always on, as ohms at a supply.
    rest: Option<(usize, f64)>,
    /// The most that others may take from its regulator, in amperes.
    gives: f64,
    pub lamps: &'static [Lamp],
    /// The pin of the processor behind a name on the board, where that is another one.
    pins: &'static [(&'static str, &'static str)],
    /// The names by the numbers of the pads, if those are all that is known.
    numbers: &'static [&'static str],
    /// Pins of the processor that a resistor on the board holds high, for its button, and how many ohms that has.
    pub holds: &'static [(usize, f64)],
    /// Its USB socket leads to the processor itself, and not to a chip beside it.
    pub talks: bool,
    /// The pin at which it has a colour lamp with a chip of its own, as a WS2812.
    pub glows: Option<usize>,
    /// That lamp is told red first, and not green.
    pub is_red_first: bool,
    /// What of it isn't simulated.
    pub lacks: &'static str,
}

const VOLTS_5: &[&str] = &["5V", "+5V", "VCC"];
const VOLTS_3: &[&str] = &["3V3", "+3V3", "3.3V", "+3.3V", "3V3_OUT", "3V3(OUT)", "3V3OUT"];
const FROM_USB: &[&str] = &["VBUS", "VUSB", "USB"];

const ARDUINO: &[(&str, &str)] = &[
    ("D0", "PD0"), ("D1", "PD1"), ("RX0", "PD0"), ("TX1", "PD1"), ("D2", "PD2"), ("D3", "PD3"), ("D4", "PD4"),
    ("D5", "PD5"), ("D6", "PD6"), ("D7", "PD7"), ("D8", "PB0"), ("D9", "PB1"), ("D10", "PB2"), ("D11", "PB3"),
    ("D12", "PB4"), ("D13", "PB5"), ("A0", "PC0"), ("A1", "PC1"), ("A2", "PC2"), ("A3", "PC3"), ("A4", "PC4"),
    ("A5", "PC5"), ("A6", "ADC6"), ("A7", "ADC7"), ("RST", "PC6"), ("RESET", "PC6"),
];

const PILL_LAMP: &[Lamp] = &[lamp(45, BLUE, 2.8, 510.0, true)];
const XIAO_S3_LAMP: &[Lamp] = &[lamp(21, AMBER, 2.0, 1000.0, true)];
const NUCLEO_LAMP: &[Lamp] = &[lamp(5, GREEN, 2.0, 510.0, false)];

/// Those of WeAct with an STM32F4. Their socket for USB gives its 5 V to the pins as they are.
const fn pill(names: &'static [&'static str], chip: &'static str) -> Ready {
    Ready {
        names,
        chip,
        quartz: 25e6,
        rails: &[VOLTS_5, VOLTS_3],
        ways: &[(0, 1, Way::Linear(3.3, 0.2))],
        usb: Some(0),
        core: (1, 0.03, 0.05),
        rest: Some((1, 1500.0)),
        gives: 0.3,
        lamps: PILL_LAMP,
        pins: &[("R", "NRST"), ("NR", "NRST"), ("RST", "NRST"), ("RESET", "NRST")],
        numbers: &[],
        holds: &[],
        talks: true,
        lacks: "",
        glows: None,
        is_red_first: false,
    }
}

/// What boards with an ESP32 have in common: a regulator behind their USB socket, a button at GPIO9, and a resistor
/// there that holds it high.
const fn esp(names: &'static [&'static str], chip: &'static str, pins: &'static [(&'static str, &'static str)]) -> Ready {
    Ready {
        names,
        chip,
        quartz: 40e6,
        rails: &[&["5V", "+5V", "VBUS", "VCC", "VUSB", "VIN"], &["3V3", "+3V3", "3.3V", "+3.3V", "3V3_OUT", "3V3(OUT)", "3.3", "3V"]],
        ways: &[(0, 1, Way::Linear(3.3, 0.25))],
        usb: Some(0),
        core: (1, 0.03, 0.35),
        rest: None,
        gives: 0.5,
        lamps: &[],
        pins,
        numbers: &[],
        lacks: "its Bluetooth isn't simulated",
        glows: None,
        is_red_first: false,
        holds: &[(9, 1e4)],
        talks: true,
    }
}

/// The same with an ESP32-S3, whose button is at GPIO0.
const fn esp_s3(names: &'static [&'static str], chip: &'static str, pins: &'static [(&'static str, &'static str)]) -> Ready {
    Ready { holds: &[(0, 1e4)], ..esp(names, chip, pins) }
}

/// Espressif's own kit. It has a socket at the chip itself and one with a chip between.
const fn kit_s3(names: &'static [&'static str], chip: &'static str) -> Ready {
    Ready {
        glows: Some(48),
        rest: Some((0, 1500.0)),
        lacks: "its Bluetooth isn't simulated. Its colour lamp is at GPIO48, as on version 1.0; version 1.1 has it at GPIO38",
        ..esp_s3(names, chip, PLAIN_S3)
    }
}

const XIAO_C3: &[(&str, &str)] = &[
    ("D0", "GPIO2"), ("D1", "GPIO3"), ("D2", "GPIO4"), ("D3", "GPIO5"), ("D4", "GPIO6"), ("D5", "GPIO7"), ("D6", "GPIO21"),
    ("D7", "GPIO20"), ("D8", "GPIO8"), ("D9", "GPIO9"), ("D10", "GPIO10"), ("A0", "GPIO2"), ("A1", "GPIO3"), ("A2", "GPIO4"),
    ("SDA", "GPIO6"), ("SCL", "GPIO7"), ("SCK", "GPIO8"), ("MISO", "GPIO9"), ("MOSI", "GPIO10"), ("TX", "GPIO21"), ("RX", "GPIO20"),
];
const XIAO_C6: &[(&str, &str)] = &[
    ("D0", "GPIO0"), ("D1", "GPIO1"), ("D2", "GPIO2"), ("D3", "GPIO21"), ("D4", "GPIO22"), ("D5", "GPIO23"), ("D6", "GPIO16"),
    ("D7", "GPIO17"), ("D8", "GPIO19"), ("D9", "GPIO20"), ("D10", "GPIO18"), ("A0", "GPIO0"), ("A1", "GPIO1"), ("A2", "GPIO2"),
    ("SDA", "GPIO22"), ("SCL", "GPIO23"), ("SCK", "GPIO19"), ("MISO", "GPIO20"), ("MOSI", "GPIO18"), ("TX", "GPIO16"), ("RX", "GPIO17"),
];
const PLAIN_C3: &[(&str, &str)] = &[
    ("TX", "GPIO21"), ("RX", "GPIO20"), ("A0", "GPIO0"), ("A1", "GPIO1"), ("A2", "GPIO2"), ("A3", "GPIO3"), ("A4", "GPIO4"), ("A5", "GPIO5"),
];
const PLAIN_C6: &[(&str, &str)] = &[
    ("TX", "GPIO16"), ("RX", "GPIO17"), ("A0", "GPIO0"), ("A1", "GPIO1"), ("A2", "GPIO2"), ("A3", "GPIO3"), ("A4", "GPIO4"), ("A5", "GPIO5"),
    ("A6", "GPIO6"),
];
const ZERO_C3: &[(&str, &str)] = &[
    ("TX", "GPIO21"), ("RX", "GPIO20"), ("A0", "GPIO0"), ("A1", "GPIO1"), ("A2", "GPIO2"), ("A3", "GPIO3"),
    ("A4", "GPIO4"), ("A5", "GPIO5"), ("D0", "GPIO0"), ("D1", "GPIO1"), ("D2", "GPIO2"), ("D3", "GPIO3"),
    ("D4", "GPIO4"), ("D5", "GPIO5"), ("D6", "GPIO6"), ("D7", "GPIO7"), ("D8", "GPIO8"), ("D9", "GPIO9"),
    ("D10", "GPIO10"), ("D11", "GPIO20"), ("D12", "GPIO21"),
];
const ZERO_C6: &[(&str, &str)] = &[
    ("TX", "GPIO16"), ("RX", "GPIO17"), ("A0", "GPIO0"), ("A1", "GPIO1"), ("A2", "GPIO2"), ("A3", "GPIO3"),
    ("A4", "GPIO4"), ("A5", "GPIO5"), ("A6", "GPIO6"), ("D0", "GPIO0"), ("D1", "GPIO1"), ("D2", "GPIO2"),
    ("D3", "GPIO3"), ("D4", "GPIO4"), ("D5", "GPIO5"), ("D6", "GPIO22"), ("D7", "GPIO21"), ("D8", "GPIO20"),
    ("D9", "GPIO19"), ("D10", "GPIO18"), ("D11", "GPIO15"), ("D12", "GPIO14"), ("D13", "GPIO8"), ("D14", "GPIO6"),
    ("D15", "GPIO7"), ("D16", "GPIO16"), ("D17", "GPIO17"), ("D18", "GPIO9"), ("D19", "GPIO23"), ("D20", "GPIO12"),
    ("D21", "GPIO13"),
];
const MINI_C6: &[(&str, &str)] = &[
    ("TX", "GPIO16"), ("RX", "GPIO17"), ("A0", "GPIO0"), ("A1", "GPIO1"), ("A2", "GPIO2"), ("A3", "GPIO3"),
    ("A4", "GPIO4"), ("A5", "GPIO5"), ("A6", "GPIO6"), ("D0", "GPIO0"), ("D1", "GPIO1"), ("D2", "GPIO2"),
    ("D3", "GPIO3"), ("D4", "GPIO4"), ("D5", "GPIO5"), ("D6", "GPIO6"), ("D7", "GPIO7"), ("D8", "GPIO8"),
    ("D9", "GPIO9"), ("D10", "GPIO14"), ("D11", "GPIO18"), ("D12", "GPIO19"), ("D13", "GPIO15"), ("D14", "GPIO20"),
    ("D15", "GPIO12"), ("D16", "GPIO16"), ("D17", "GPIO17"), ("D18", "GPIO13"), ("D19", "GPIO21"), ("D20", "GPIO22"),
    ("D21", "GPIO23"),
];
const XIAO_S3: &[(&str, &str)] = &[
    ("D0", "GPIO1"), ("D1", "GPIO2"), ("D2", "GPIO3"), ("D3", "GPIO4"), ("D4", "GPIO5"), ("D5", "GPIO6"), ("D6", "GPIO43"),
    ("D7", "GPIO44"), ("D8", "GPIO7"), ("D9", "GPIO8"), ("D10", "GPIO9"), ("A0", "GPIO1"), ("A1", "GPIO2"), ("A2", "GPIO3"),
    ("A3", "GPIO4"), ("A4", "GPIO5"), ("A5", "GPIO6"), ("A8", "GPIO7"), ("A9", "GPIO8"), ("A10", "GPIO9"), ("SDA", "GPIO5"),
    ("SCL", "GPIO6"), ("SCK", "GPIO7"), ("MISO", "GPIO8"), ("MOSI", "GPIO9"), ("TX", "GPIO43"), ("RX", "GPIO44"),
];
const PLAIN_S3: &[(&str, &str)] = &[
    ("TX", "GPIO43"), ("RX", "GPIO44"), ("A0", "GPIO1"), ("A1", "GPIO2"), ("A2", "GPIO3"), ("A3", "GPIO4"), ("A4", "GPIO5"),
    ("A5", "GPIO6"), ("A6", "GPIO7"), ("A7", "GPIO8"), ("A8", "GPIO9"), ("A9", "GPIO10"), ("A10", "GPIO11"), ("A11", "GPIO12"),
    ("A12", "GPIO13"), ("A13", "GPIO14"), ("A14", "GPIO15"), ("A15", "GPIO16"), ("A16", "GPIO17"), ("A17", "GPIO18"),
];
const ZERO_S3: &[(&str, &str)] = &[
    ("TX", "GPIO43"), ("RX", "GPIO44"), ("A0", "GPIO1"), ("A1", "GPIO2"), ("A2", "GPIO3"), ("A3", "GPIO4"), ("A4", "GPIO5"),
    ("A5", "GPIO6"), ("A6", "GPIO7"), ("D0", "GPIO7"), ("D1", "GPIO6"), ("D2", "GPIO5"), ("D3", "GPIO4"), ("D4", "GPIO3"),
    ("D5", "GPIO2"), ("D6", "GPIO1"), ("D7", "GPIO44"), ("D8", "GPIO43"), ("D9", "GPIO40"), ("D10", "GPIO39"), ("D11", "GPIO38"),
    ("D12", "GPIO37"), ("D13", "GPIO36"), ("D14", "GPIO35"), ("D15", "GPIO34"), ("D16", "GPIO33"),
];
const NANO_S3: &[(&str, &str)] = &[
    ("D0", "GPIO44"), ("D1", "GPIO43"), ("RX", "GPIO44"), ("TX", "GPIO43"), ("RX0", "GPIO44"), ("TX1", "GPIO43"), ("D2", "GPIO5"),
    ("D3", "GPIO6"), ("D4", "GPIO7"), ("D5", "GPIO8"), ("D6", "GPIO9"), ("D7", "GPIO10"), ("D8", "GPIO17"), ("D9", "GPIO18"),
    ("D10", "GPIO21"), ("D11", "GPIO38"), ("D12", "GPIO47"), ("D13", "GPIO48"), ("A0", "GPIO1"), ("A1", "GPIO2"), ("A2", "GPIO3"),
    ("A3", "GPIO4"), ("A4", "GPIO11"), ("A5", "GPIO12"), ("A6", "GPIO13"), ("A7", "GPIO14"), ("SDA", "GPIO11"), ("SCL", "GPIO12"),
    ("SCK", "GPIO48"), ("MISO", "GPIO47"), ("MOSI", "GPIO38"), ("SS", "GPIO21"), ("B0", "GPIO46"), ("B1", "GPIO0"),
    ("BOOT0", "GPIO46"), ("BOOT1", "GPIO0"),
];
const FEATHER_S3: &[(&str, &str)] = &[
    ("TX", "GPIO39"), ("RX", "GPIO38"), ("SDA", "GPIO3"), ("SCL", "GPIO4"), ("MOSI", "GPIO35"), ("MO", "GPIO35"), ("SCK", "GPIO36"),
    ("MISO", "GPIO37"), ("MI", "GPIO37"), ("A0", "GPIO18"), ("A1", "GPIO17"), ("A2", "GPIO16"), ("A3", "GPIO15"), ("A4", "GPIO14"),
    ("A5", "GPIO8"), ("D5", "GPIO5"), ("D6", "GPIO6"), ("D9", "GPIO9"), ("D10", "GPIO10"), ("D11", "GPIO11"), ("D12", "GPIO12"),
    ("D13", "GPIO13"),
];
const QTPY_S3: &[(&str, &str)] = &[
    ("TX", "GPIO5"), ("RX", "GPIO16"), ("SDA", "GPIO7"), ("SCL", "GPIO6"), ("MOSI", "GPIO35"), ("MO", "GPIO35"), ("SCK", "GPIO36"),
    ("MISO", "GPIO37"), ("MI", "GPIO37"), ("A0", "GPIO18"), ("A1", "GPIO17"), ("A2", "GPIO9"), ("A3", "GPIO8"),
];
const LOLIN_S3: &[(&str, &str)] = &[
    ("TX", "GPIO43"), ("RX", "GPIO44"), ("SDA", "GPIO42"), ("SCL", "GPIO41"), ("SS", "GPIO10"), ("MOSI", "GPIO11"), ("MISO", "GPIO13"),
    ("SCK", "GPIO12"),
];
const LOLIN_MINI_S3: &[(&str, &str)] = &[
    ("TX", "GPIO43"), ("RX", "GPIO44"), ("SDA", "GPIO35"), ("SCL", "GPIO36"), ("SS", "GPIO10"), ("MOSI", "GPIO11"), ("MISO", "GPIO13"),
    ("SCK", "GPIO12"),
];
/// As its small programs for Arduino name them.
const PLAIN_H2: &[(&str, &str)] = &[
    ("TX", "GPIO24"), ("RX", "GPIO23"), ("A0", "GPIO1"), ("A1", "GPIO2"), ("A2", "GPIO3"), ("A3", "GPIO4"), ("A4", "GPIO5"),
];
const GLYPH_H2: &[(&str, &str)] = &[
    ("TX", "GPIO24"), ("RX", "GPIO23"), ("A1", "GPIO1"), ("A2", "GPIO2"), ("A3", "GPIO3"), ("D0", "GPIO0"), ("D1", "GPIO1"), ("D2", "GPIO2"),
    ("D3", "GPIO3"), ("D4", "GPIO4"), ("D5", "GPIO5"), ("D8", "GPIO8"), ("D9", "GPIO9"), ("D10", "GPIO10"), ("D11", "GPIO11"),
    ("D12", "GPIO12"), ("D13", "GPIO13"), ("D14", "GPIO14"), ("SDA", "GPIO4"), ("SCL", "GPIO5"), ("SCK", "GPIO11"), ("MISO", "GPIO25"),
    ("MOSI", "GPIO22"), ("SS", "GPIO3"),
];
/// Only those that the maker's own program names. The others are told in a picture alone.
const LOLIN_C3: &[(&str, &str)] = &[
    ("D1", "GPIO10"), ("D2", "GPIO8"), ("D5", "GPIO2"), ("D6", "GPIO3"), ("D7", "GPIO4"), ("D8", "GPIO5"), ("SCL", "GPIO10"), ("SDA", "GPIO8"),
    ("SCK", "GPIO2"), ("MISO", "GPIO3"), ("MOSI", "GPIO4"), ("SS", "GPIO5"), ("TX", "GPIO21"), ("RX", "GPIO20"),
];
/// The small Nucleo boards of ST. A second chip on them gives the clock, and has the USB socket.
const fn nucleo(names: &'static [&'static str], chip: &'static str) -> Ready {
    Ready {
        names,
        chip,
        quartz: 8e6,
        rails: &[&["VIN"], VOLTS_5, &["3V3", "+3V3", "3.3V", "+3.3V", "VDD", "IOREF"], &["U5V"], &["E5V"]],
        ways: &[
            (3, 1, Way::Wire),
            (4, 1, Way::Wire),
            (0, 1, Way::Linear(5.0, 1.1)),
            (1, 2, Way::Linear(3.3, 0.2)),
        ],
        usb: Some(3),
        core: (2, 0.02, 0.05),
        // The chip beside it and its lamps.
        rest: Some((1, 125.0)),
        gives: 0.5,
        lamps: NUCLEO_LAMP,
        pins: &[
            ("D0", "PA3"), ("D1", "PA2"), ("D2", "PA10"), ("D3", "PB3"), ("D4", "PB5"), ("D5", "PB4"), ("D6", "PB10"),
            ("D7", "PA8"), ("D8", "PA9"), ("D9", "PC7"), ("D10", "PB6"), ("D11", "PA7"), ("D12", "PA6"), ("D13", "PA5"),
            ("D14", "PB9"), ("D15", "PB8"), ("A0", "PA0"), ("A1", "PA1"), ("A2", "PA4"), ("A3", "PB0"), ("A4", "PC1"),
            ("A5", "PC0"), ("SDA", "PB9"), ("SCL", "PB8"), ("RESET", "NRST"), ("RST", "NRST"),
        ],
        numbers: &[],
        // The button.
        holds: &[(45, 4700.0)],
        talks: false,
        lacks: "",
        glows: None,
        is_red_first: false,
    }
}

const ALL: &[Ready] = &[
    Ready {
        names: &["ARDUINONANOV2", "ARDUINONANOV3", "ARDUINONANO", "NANOV3"],
        chip: "ATMEGA328P",
        quartz: 16e6,
        rails: &[&["VIN"], VOLTS_5, VOLTS_3, FROM_USB],
        ways: &[(3, 1, Way::Diode), (0, 1, Way::Linear(5.0, 1.1)), (1, 2, Way::Linear(3.3, 0.3))],
        usb: Some(3),
        core: (1, 0.012, 0.02),
        rest: Some((1, 620.0)),
        gives: 0.5,
        lamps: &[lamp(5, AMBER, 1.9, 1000.0, false)],
        pins: ARDUINO,
        numbers: &[
            "D1", "D0", "RESET", "GND", "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "D10", "D11", "D12", "D13",
            "3V3", "AREF", "A0", "A1", "A2", "A3", "A4", "A5", "A6", "A7", "+5V", "RESET", "GND", "VIN",
        ],
        lacks: "",
        glows: None,
        is_red_first: false,
        holds: &[],
        talks: false,
    },
    Ready {
        names: &["ARDUINOUNOR3", "ARDUINOUNOR2", "ARDUINOUNO"],
        chip: "ATMEGA328P",
        quartz: 16e6,
        rails: &[&["VIN"], VOLTS_5, VOLTS_3, FROM_USB],
        ways: &[(3, 1, Way::Wire), (0, 1, Way::Linear(5.0, 1.1)), (1, 2, Way::Linear(3.3, 0.3))],
        usb: Some(3),
        core: (1, 0.012, 0.02),
        rest: Some((1, 140.0)),
        gives: 0.8,
        lamps: &[lamp(5, AMBER, 1.9, 1000.0, false)],
        pins: ARDUINO,
        numbers: &[
            "NC", "IOREF", "RESET", "3V3", "+5V", "GND", "GND", "VIN", "A0", "A1", "A2", "A3", "A4", "A5", "D0", "D1",
            "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "D10", "D11", "D12", "D13", "GND", "AREF", "A4", "A5",
        ],
        lacks: "",
        glows: None,
        is_red_first: false,
        holds: &[],
        talks: false,
    },
    Ready {
        names: &["ARDUINOPROMINI", "PROMINI"],
        chip: "ATMEGA328P",
        quartz: 16e6,
        rails: &[&["RAW", "VIN"], VOLTS_5],
        ways: &[(0, 1, Way::Linear(5.0, 0.3))],
        usb: None,
        core: (1, 0.012, 0.02),
        rest: Some((1, 1500.0)),
        gives: 0.15,
        lamps: &[lamp(5, GREEN, 2.0, 1000.0, false)],
        pins: ARDUINO,
        numbers: &[],
        lacks: "",
        glows: None,
        is_red_first: false,
        holds: &[],
        talks: false,
    },
    Ready {
        names: &["RASPBERRYPIPICOW", "RPIPICOW", "PICOW"],
        chip: "RP2040",
        quartz: 12e6,
        rails: &[FROM_USB, &["VSYS"], VOLTS_3],
        ways: &[(0, 1, Way::Diode), (1, 2, Way::Coil(3.3))],
        usb: Some(0),
        core: (2, 0.025, 0.1),
        rest: None,
        gives: 0.3,
        // Its lamp hangs on the chip for Wi-Fi.
        lamps: &[],
        lacks: "its Wi-Fi and the lamp behind that aren't simulated",
        glows: None,
        is_red_first: false,
        pins: &[],
        numbers: &[],
        holds: &[],
        talks: true,
    },
    Ready {
        names: &["RASPBERRYPIPICO", "RPIPICO", "PICO"],
        chip: "RP2040",
        quartz: 12e6,
        rails: &[FROM_USB, &["VSYS"], VOLTS_3],
        ways: &[(0, 1, Way::Diode), (1, 2, Way::Coil(3.3))],
        usb: Some(0),
        core: (2, 0.025, 0.1),
        rest: None,
        gives: 0.3,
        lamps: &[lamp(25, GREEN, 2.0, 470.0, false)],
        pins: &[],
        numbers: &[],
        lacks: "",
        glows: None,
        is_red_first: false,
        holds: &[],
        talks: true,
    },
    Ready {
        names: &["XIAORP2040"],
        chip: "RP2040",
        quartz: 12e6,
        rails: &[&["5V", "+5V", "VBUS", "VCC"], VOLTS_3],
        ways: &[(0, 1, Way::Linear(3.3, 0.3))],
        usb: Some(0),
        core: (1, 0.025, 0.1),
        rest: None,
        gives: 0.5,
        lamps: &[
            lamp(17, RED, 2.0, 1000.0, true),
            lamp(16, GREEN, 2.8, 1000.0, true),
            lamp(25, BLUE, 2.8, 1000.0, true),
        ],
        pins: &[
            ("D0", "GPIO26"), ("D1", "GPIO27"), ("D2", "GPIO28"), ("D3", "GPIO29"), ("D4", "GPIO6"),
            ("D5", "GPIO7"), ("D6", "GPIO0"), ("D7", "GPIO1"), ("D8", "GPIO2"), ("D9", "GPIO4"),
            ("D10", "GPIO3"),
        ],
        numbers: &[],
        lacks: "",
        glows: None,
        is_red_first: false,
        holds: &[],
        talks: true,
    },
    Ready {
        names: &["BLUEPILL"],
        chip: "STM32F103C8T6",
        quartz: 8e6,
        rails: &[VOLTS_5, VOLTS_3],
        ways: &[(0, 1, Way::Linear(3.3, 0.25))],
        usb: Some(0),
        core: (1, 0.03, 0.05),
        rest: Some((1, 1500.0)),
        gives: 0.3,
        lamps: &[lamp(45, GREEN, 2.0, 510.0, true)],
        pins: &[("R", "NRST"), ("RST", "NRST"), ("RESET", "NRST"), ("RES", "NRST")],
        numbers: &[],
        lacks: "",
        glows: None,
        is_red_first: false,
        holds: &[],
        talks: false,
    },
    Ready {
        names: &["ARDUINONANO33BLE", "ARDUINONANO33BLESENSE", "ARDUINONANO33BLESENSEREV2", "NANO33BLE", "NANO33BLESENSE"],
        chip: "NRF52840",
        quartz: 32e6,
        rails: &[&["VIN"], &["5V", "+5V", "VUSB", "VBUS"], VOLTS_3],
        ways: &[(1, 0, Way::Diode), (0, 2, Way::Coil(3.3))],
        usb: Some(1),
        core: (2, 0.005, 0.02),
        rest: None,
        gives: 0.5,
        lamps: &[
            lamp(13, AMBER, 1.9, 1000.0, false),
            lamp(24, RED, 1.9, 330.0, true),
            lamp(16, GREEN, 2.8, 330.0, true),
            lamp(6, BLUE, 2.8, 330.0, true),
            lamp(41, GREEN, 2.0, 1000.0, false),
        ],
        // On this one the program calls D0 what sends, and D1 what hears.
        pins: &[
            ("D1/TX", "P1.03"), ("D0/RX", "P1.10"), ("TX", "P1.03"), ("TX1", "P1.03"), ("RX", "P1.10"),
            ("RX0", "P1.10"), ("D0", "P1.03"), ("D1", "P1.10"), ("D2", "P1.11"), ("D3", "P1.12"), ("D4", "P1.15"),
            ("D5", "P1.13"), ("D6", "P1.14"), ("D7", "P0.23"), ("D8", "P0.21"), ("D9", "P0.27"), ("D10", "P1.02"),
            ("D11", "P1.01"), ("D12", "P1.08"), ("D13", "P0.13"), ("A0", "P0.04"), ("A1", "P0.05"),
            ("A2", "P0.30"), ("A3", "P0.29"), ("A4", "P0.31"), ("A5", "P0.02"), ("A6", "P0.28"), ("A7", "P0.03"),
            ("RST", "RESET"), ("RESET", "RESET"),
        ],
        numbers: &[
            "TX", "RX", "RESET", "GND", "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "D10", "D11", "D12", "D13",
            "3V3", "AREF", "A0", "A1", "A2", "A3", "A4", "A5", "A6", "A7", "+5V", "RESET", "GND", "VIN",
        ],
        lacks: "its Bluetooth and the sensors on it aren't simulated",
        glows: None,
        is_red_first: false,
        holds: &[],
        talks: true,
    },
    Ready {
        names: &["XIAONRF52840", "XIAONRF52840SENSE", "XIAOBLE", "XIAOBLESENSE"],
        chip: "NRF52840",
        quartz: 32e6,
        rails: &[&["5V", "+5V", "VBUS", "VCC", "VUSB"], VOLTS_3],
        ways: &[(0, 1, Way::Linear(3.3, 0.2))],
        usb: Some(0),
        core: (1, 0.005, 0.02),
        rest: None,
        gives: 0.1,
        lamps: &[
            lamp(26, RED, 1.9, 1000.0, true),
            lamp(30, GREEN, 2.8, 1000.0, true),
            lamp(6, BLUE, 2.8, 1000.0, true),
        ],
        pins: &[
            ("D0", "P0.02"), ("D1", "P0.03"), ("D2", "P0.28"), ("D3", "P0.29"), ("D4", "P0.04"), ("D5", "P0.05"),
            ("D6", "P1.11"), ("D7", "P1.12"), ("D8", "P1.13"), ("D9", "P1.14"), ("D10", "P1.15"),
        ],
        numbers: &[],
        lacks: "its Bluetooth, sensors, microphone and second flash aren't simulated",
        glows: None,
        is_red_first: false,
        holds: &[],
        talks: true,
    },
    Ready {
        names: &["FEATHERNRF52840", "FEATHERNRF52840EXPRESS", "FEATHERNRF52840SENSE"],
        chip: "NRF52840",
        quartz: 32e6,
        rails: &[&["USB", "VBUS", "VUSB", "5V", "+5V"], &["BAT", "VBAT"], &["3V3", "+3V3", "3V", "3.3V", "+3.3V"]],
        ways: &[(0, 2, Way::Linear(3.3, 0.4)), (1, 2, Way::Linear(3.3, 0.25))],
        usb: Some(0),
        core: (2, 0.005, 0.02),
        rest: None,
        gives: 0.5,
        lamps: &[lamp(47, RED, 1.9, 1000.0, false), lamp(42, BLUE, 2.8, 1000.0, false)],
        pins: &[
            ("TX", "P0.25"), ("RX", "P0.24"), ("D0", "P0.25"), ("D1", "P0.24"), ("D2", "P0.10"), ("D5", "P1.08"),
            ("D6", "P0.07"), ("D9", "P0.26"), ("D10", "P0.27"), ("D11", "P0.06"), ("D12", "P0.08"),
            ("D13", "P1.09"), ("A0", "P0.04"), ("A1", "P0.05"), ("A2", "P0.30"), ("A3", "P0.28"), ("A4", "P0.02"),
            ("A5", "P0.03"), ("SDA", "P0.12"), ("SCL", "P0.11"), ("SCK", "P0.14"), ("SCLK", "P0.14"),
            ("MOSI", "P0.13"), ("MO", "P0.13"), ("MISO", "P0.15"), ("MI", "P0.15"), ("RST", "RESET"),
        ],
        numbers: &[],
        lacks: "its Bluetooth, colour lamp and second flash aren't simulated",
        glows: None,
        is_red_first: false,
        holds: &[],
        talks: true,
    },
    Ready {
        names: &["NICENANO", "NICENANOV2", "SUPERMININRF52840", "NRF52840SUPERMINI", "PROMICRONRF52840"],
        chip: "NRF52840",
        quartz: 32e6,
        rails: &[&["RAW", "VBUS", "5V", "+5V"], &["B+", "BAT", "BAT+", "VBAT"], &["VCC", "3V3", "+3V3", "3.3V", "+3.3V"]],
        ways: &[(0, 2, Way::Linear(3.3, 0.3)), (1, 2, Way::Linear(3.3, 0.3))],
        usb: Some(0),
        core: (2, 0.005, 0.02),
        rest: None,
        gives: 0.1,
        lamps: &[lamp(15, BLUE, 2.8, 1000.0, false)],
        // The names of a Pro Micro. What is printed on it are those of the chip: 006 is P0.06.
        pins: &[
            ("TX", "P0.06"), ("TX0", "P0.06"), ("TXO", "P0.06"), ("D1", "P0.06"), ("RX", "P0.08"), ("RX1", "P0.08"),
            ("RXI", "P0.08"), ("D0", "P0.08"), ("D2", "P0.17"), ("D3", "P0.20"), ("D4", "P0.22"), ("D5", "P0.24"),
            ("D6", "P1.00"), ("D7", "P0.11"), ("D8", "P1.04"), ("D9", "P1.06"), ("D10", "P0.09"), ("D14", "P1.11"),
            ("D15", "P1.13"), ("D16", "P0.10"), ("A0", "P1.15"), ("A1", "P0.02"), ("A2", "P0.29"), ("A3", "P0.31"),
            ("006", "P0.06"), ("008", "P0.08"), ("017", "P0.17"), ("020", "P0.20"), ("022", "P0.22"),
            ("024", "P0.24"), ("100", "P1.00"), ("011", "P0.11"), ("104", "P1.04"), ("106", "P1.06"),
            ("009", "P0.09"), ("010", "P0.10"), ("111", "P1.11"), ("113", "P1.13"), ("115", "P1.15"),
            ("002", "P0.02"), ("029", "P0.29"), ("031", "P0.31"), ("101", "P1.01"), ("102", "P1.02"),
            ("107", "P1.07"), ("RST", "RESET"),
        ],
        numbers: &[],
        lacks: "its Bluetooth and the switch of its VCC at P0.13 aren't simulated",
        glows: None,
        is_red_first: false,
        holds: &[],
        talks: true,
    },
    esp(&["XIAOESP32C3"], "ESP32-C3-N4", XIAO_C3),
    Ready {
        lamps: &[lamp(8, BLUE, 2.8, 1000.0, true)],
        rest: Some((0, 3000.0)),
        ..esp(&["ESP32C3SUPERMINI", "SUPERMINIESP32C3", "C3SUPERMINI"], "ESP32-C3-N4", PLAIN_C3)
    },
    Ready {
        glows: Some(8),
        rest: Some((0, 1500.0)),
        // A chip beside it has the USB socket.
        talks: false,
        ..esp(&["ESP32C3DEVKITM1", "ESP32C3DEVKITM", "ESP32C3DEVKITC02", "ESP32C3DEVKITC"], "ESP32-C3-N4", PLAIN_C3)
    },
    Ready { glows: Some(10), is_red_first: true, ..esp(&["ESP32C3ZERO"], "ESP32-C3-N4", ZERO_C3) },
    Ready {
        glows: Some(7),
        lacks: "its Bluetooth isn't simulated, and D0, D3, D4 and D10 lead nowhere, as its maker tells them only in a picture",
        ..esp(&["WEMOSC3MINI", "LOLINC3MINI"], "ESP32-C3-N4", LOLIN_C3)
    },
    Ready {
        lamps: &[lamp(15, AMBER, 2.0, 1000.0, true)],
        ..esp(&["XIAOESP32C6"], "ESP32-C6-N4", XIAO_C6)
    },
    Ready {
        lamps: &[lamp(15, BLUE, 2.8, 1000.0, false)],
        glows: Some(8),
        ..esp(&["ESP32C6SUPERMINI", "SUPERMINIESP32C6", "C6SUPERMINI"], "ESP32-C6-N4", MINI_C6)
    },
    Ready {
        glows: Some(8),
        rest: Some((0, 1500.0)),
        ..esp(&["ESP32C6DEVKITC1", "ESP32C6DEVKITC", "ESP32C6DEVKITM1", "ESP32C6DEVKITM"], "ESP32-C6-N8", PLAIN_C6)
    },
    Ready { glows: Some(8), is_red_first: true, ..esp(&["ESP32C6ZERO"], "ESP32-C6-N4", ZERO_C6) },
    Ready {
        quartz: 32e6,
        glows: Some(8),
        rest: Some((0, 1500.0)),
        lacks: "its radio (Bluetooth, Zigbee, Thread) isn't simulated",
        ..esp(&["ESP32H2DEVKITM1", "ESP32H2DEVKITM", "ESP32H2DEVKITLIPO"], "ESP32-H2-N4", PLAIN_H2)
    },
    Ready {
        quartz: 32e6,
        lacks: "its radio (Bluetooth, Zigbee, Thread) and its own lamp at GPIO0 aren't simulated",
        ..esp(&["GLYPHH2", "PCBCUPIDGLYPHH2"], "ESP32-H2-N4", GLYPH_H2)
    },
    Ready { lamps: XIAO_S3_LAMP, ..esp_s3(&["XIAOESP32S3"], "ESP32-S3-N8R8", XIAO_S3) },
    Ready {
        lamps: XIAO_S3_LAMP,
        lacks: "its Bluetooth, its camera and its microphone aren't simulated",
        ..esp_s3(&["XIAOESP32S3SENSE"], "ESP32-S3-N8R8", XIAO_S3)
    },
    Ready { lamps: XIAO_S3_LAMP, ..esp_s3(&["XIAOESP32S3PLUS"], "ESP32-S3-N16R8", XIAO_S3) },
    Ready {
        lamps: &[
            lamp(48, AMBER, 1.9, 1000.0, false),
            lamp(46, RED, 1.9, 330.0, true),
            lamp(0, GREEN, 2.8, 330.0, true),
            lamp(45, BLUE, 2.8, 330.0, true),
        ],
        rails: &[&["VIN"], &["5V", "+5V", "VUSB", "VBUS"], VOLTS_3],
        ways: &[(1, 0, Way::Diode), (0, 2, Way::Coil(3.3))],
        usb: Some(1),
        core: (2, 0.03, 0.35),
        ..esp_s3(&["ARDUINONANOESP32", "NANOESP32"], "ESP32-S3-N16R8", NANO_S3)
    },
    // The kit has been sold with four modules. Without more in its name it is the one that is still made.
    kit_s3(&["ESP32S3DEVKITC1N8", "ESP32S3DEVKITC1UN8", "ESP32S3DEVKITCN8"], "ESP32-S3-WROOM-1-N8"),
    kit_s3(&["ESP32S3DEVKITC1N8R2", "ESP32S3DEVKITC1UN8R2", "ESP32S3DEVKITCN8R2"], "ESP32-S3-WROOM-1-N8R2"),
    kit_s3(&["ESP32S3DEVKITC1N8R8", "ESP32S3DEVKITC1UN8R8", "ESP32S3DEVKITCN8R8"], "ESP32-S3-WROOM-1-N8R8"),
    kit_s3(
        &["ESP32S3DEVKITC1", "ESP32S3DEVKITC1U", "ESP32S3DEVKITC", "ESP32S3DEVKITC1N16R8", "ESP32S3DEVKITC1UN16R8", "ESP32S3DEVKITCN16R8"],
        "ESP32-S3-WROOM-1-N16R8",
    ),
    Ready {
        glows: Some(38),
        lacks: "its Bluetooth isn't simulated",
        ..kit_s3(&["ESP32S3DEVKITC1V11", "ESP32S3DEVKITC1N16R8V11"], "ESP32-S3-WROOM-1-N16R8")
    },
    Ready {
        lacks: "its Bluetooth isn't simulated",
        ..kit_s3(&["ESP32S3DEVKITM1", "ESP32S3DEVKITM", "ESP32S3DEVKITM1N8"], "ESP32-S3-MINI-1-N8")
    },
    Ready {
        glows: Some(48),
        rest: Some((0, 3000.0)),
        ..esp_s3(&["ESP32S3SUPERMINI", "SUPERMINIESP32S3", "S3SUPERMINI"], "ESP32-S3-FH4R2", PLAIN_S3)
    },
    Ready { glows: Some(21), is_red_first: true, ..esp_s3(&["ESP32S3ZERO"], "ESP32-S3-FH4R2", ZERO_S3) },
    Ready { glows: Some(38), ..esp_s3(&["LOLINS3", "WEMOSS3"], "ESP32-S3-WROOM-1-N16R8", LOLIN_S3) },
    Ready { glows: Some(47), is_red_first: true, ..esp_s3(&["LOLINS3MINI", "WEMOSS3MINI"], "ESP32-S3-FH4R2", LOLIN_MINI_S3) },
    Ready {
        rails: &[&["USB", "VBUS", "VUSB", "5V", "+5V"], &["BAT", "VBAT"], &["3V3", "+3V3", "3V", "3.3V", "+3.3V"]],
        ways: &[(0, 2, Way::Linear(3.3, 0.25)), (1, 2, Way::Linear(3.3, 0.25))],
        core: (2, 0.03, 0.35),
        lamps: &[lamp(13, RED, 1.9, 1000.0, false)],
        glows: Some(33),
        lacks: "its Bluetooth, its gauge for the battery and the switch of its colour lamp at GPIO21 aren't simulated",
        ..esp_s3(&["FEATHERESP32S3", "ESP32S3FEATHER"], "ESP32-S3-N4R2", FEATHER_S3)
    },
    Ready {
        glows: Some(39),
        lacks: "its Bluetooth and the switch of its colour lamp at GPIO38 aren't simulated",
        ..esp_s3(&["QTPYESP32S3"], "ESP32-S3-N8", QTPY_S3)
    },
    pill(&["BLACKPILLF401CC", "BLACKPILLSTM32F401CC", "STM32F401CCU6BLACKPILL", "STM32F401CCBLACKPILL", "F401CCBLACKPILL"], "STM32F401CC"),
    pill(&["BLACKPILLF401CE", "BLACKPILLSTM32F401CE", "STM32F401CEU6BLACKPILL", "STM32F401CEBLACKPILL", "F401CEBLACKPILL"], "STM32F401CE"),
    pill(&["BLACKPILL", "WEACTF411", "MINISTM32F4X1", "MINIF4"], "STM32F411CE"),
    nucleo(&["NUCLEO64F401RE", "NUCLEOF401RE"], "STM32F401RE"),
    nucleo(&["NUCLEO64F410RB", "NUCLEOF410RB"], "STM32F410RB"),
    nucleo(&["NUCLEO64F411RE", "NUCLEOF411RE"], "STM32F411RE"),
    nucleo(&["NUCLEO64F446RE", "NUCLEOF446RE"], "STM32F446RE"),
    nucleo(&["NUCLEO64F103RB", "NUCLEOF103RB"], "STM32F103RB"),
];

/// Whether what stands behind the name of a board with an STM32F4 says only how it is built. There was a black one
/// with the chip of the blue one, too.
fn is_only_more(mut rest: &str) -> bool {
    const MORE: [&str; 23] = [
        "STM32F411", "STM32", "F411", "F4", "CEU6", "CCU6", "CE", "U6", "T6", "V20", "V30", "V31", "V2", "V3", "2", "WEACT",
        "BOARD", "MODULE", "SOCKET", "DIP", "PARTLIKE", "ARDUINO", "MORPHO",
    ];
    while let Some(less) = MORE.iter().find_map(|m| rest.strip_prefix(m)) {
        rest = less;
    }
    rest.is_empty()
}

/// The ready board that a part is, by its names in capitals.
pub(crate) fn of_name(names: &str) -> Option<&'static Ready> {
    let bare = |w: &str| w.chars().filter(char::is_ascii_alphanumeric).collect::<String>();
    names.split_whitespace().map(bare).find_map(|word| {
        ALL.iter().find(|r| {
            r.names.iter().any(|name| {
                // What stands behind says how it is built, or that it is quite another one.
                let Some(rest) = word.find(name).map(|k| &word[k + name.len()..]) else { return false };
                let is_whole = name.len() > 5 || word.starts_with(name);
                if r.chip.starts_with("STM32F4") || name.starts_with("NUCLEO") {
                    return is_whole && is_only_more(rest);
                }
                is_whole && ["", "X", "3X", "0", "W", "H", "WH", "V3", "V30", "SMD", "DIP", "COMMON", "DEBUG", "WDEBUG", "EXTENSIVE", "WEXTENSIVE", "BOARD", "MODULE", "SOCKET", "STM32F103C", "STM32F103C8", "STM32F103C8T6", "STM32"].contains(&rest)
                    || is_whole && rest.starts_with("COMMON")
            })
        })
    })
}

impl Ready {
    pub fn chip(&self) -> Option<Chip> {
        Chip::of(self.chip)
    }

    pub fn quartz(&self) -> f64 {
        self.quartz
    }

    /// The pin of the processor at a pad with this name.
    pub fn leg(&self, name: &str, number: &str) -> Option<Leg> {
        let chip = self.chip()?;
        let by_number = || self.numbers.get(number.parse::<usize>().ok()?.checked_sub(1)?).copied();
        let name = if name.is_empty() { by_number()? } else { name };
        if self.rails.iter().any(|r| r.contains(&name)) {
            return None;
        }
        // What the chip calls it says more than a name of the board.
        if let (Chip::Nrf(_), Some(pin @ Leg::Pin(_))) = (chip, chip.leg(name)) {
            return Some(pin);
        }
        if let Some((_, pin)) = self.pins.iter().find(|p| p.0 == name) {
            return chip.leg(pin);
        }
        let words = || name.split(['/', '_', ' ', '(', ')']).filter(|w| !w.is_empty());
        let own = words().find_map(|w| self.pins.iter().find(|p| p.0 == w));
        if let Some((_, pin)) = own {
            return chip.leg(pin);
        }
        // `B12` is what is printed for PB12.
        let port = words().find_map(|w| {
            let is_port = matches!(chip, Chip::Stm32(_)) && w.starts_with(['A', 'B', 'C']);
            let is_one = is_port && (2..=3).contains(&w.len()) && w[1..].bytes().all(|b| b.is_ascii_digit());
            is_one.then(|| chip.leg(&format!("P{w}")))?
        });
        // Boards with an ESP32 have the bare number printed on them: `8`, `0/N`, `IO8`.
        let bare = words().next().filter(|w| matches!(chip, Chip::Esp(_)) && w.bytes().all(|b| b.is_ascii_digit()));
        let bare = bare.and_then(|w| chip.leg(&format!("GPIO{w}")));
        port.or(bare).or_else(|| chip.leg(name))
    }
}

/// So many supplies at most. What is inside has its places behind them.
const LAMPS: u8 = 8;

/// The node between a lamp and its resistor, and that at a pin that doesn't come out.
pub(crate) fn inside(part: u32, lamp: usize) -> [End; 2] {
    let k = LAMPS + 2 * lamp as u8;
    [End::Inside(part, k), End::Inside(part, k + 1)]
}

impl View<'_> {
    /// A processor whose program can be run here, also that of a ready board.
    pub(crate) fn processor(&self, part: u32) -> Option<Chip> {
        self.ready(part).map_or_else(|| Chip::of(&self.names(part)), Ready::chip)
    }

    /// The pin of a processor at a pad, by its name or else its number.
    pub(crate) fn leg(&self, chip: Chip, r: PadRef, count: usize) -> Option<Leg> {
        let number = &self.roles.pad(r).number;
        let by_number = || chip.numbered(number.parse().ok()?, count);
        let own = self.ready(r.part).and_then(|own| own.leg(&self.pin(r), number));
        own.or_else(|| chip.leg(&self.pin(r))).or_else(by_number)
    }

    pub(crate) fn ready(&self, part: u32) -> Option<&'static Ready> {
        // Sockets for it are called so as well, but have no chip.
        of_name(&self.names(part)).filter(|_| self.by_number(part).len() >= 11)
    }

    /// The pads of a ready board where a pin of its processor comes out, the best one first.
    pub(crate) fn ready_pad(&self, part: u32, own: &Ready, pin: usize) -> Option<PadRef> {
        let is_it = |r: &PadRef| own.leg(&self.pin(*r), &self.roles.pad(*r).number) == Some(Leg::Pin(pin));
        self.by_number(part).into_iter().find(is_it)
    }

    fn ready_rail(&self, part: u32, own: &Ready, rail: usize) -> End {
        let is_it = |r: &PadRef| {
            let name = self.pin(*r);
            let number = self.roles.pad(*r).number.parse::<usize>().ok();
            let by_number = number.and_then(|n| own.numbers.get(n.checked_sub(1)?)).copied();
            let name = if name.is_empty() { by_number.unwrap_or("") } else { &name };
            own.rails[rail].contains(&name) && self.net(*r) != NetId::NONE && self.kind(*r) != NetKind::Ground
        };
        self.by_number(part).into_iter().find(is_it).map_or(End::Inside(part, rail as u8), End::Pad)
    }
}

/// Whether nothing but supplies goes through a connector, so that power comes in there and doesn't go out to a
/// sensor.
fn is_entry(v: &View, part: u32) -> bool {
    v.is_entry(part)
        && v.pads(part).all(|r| {
            let net = v.net(r);
            net == NetId::NONE || v.kind(r) != NetKind::Signal || v.is_low(net)
        })
}

impl Builder<'_> {
    /// What is on the ready boards.
    pub(crate) fn ready(&mut self, part: u32, own: &Ready) {
        let v = self.view;
        let end = |rail: usize| v.ready_rail(part, own, rail);
        let ground = v.ground(part);
        for &(from, to, way) in own.ways {
            // Nothing is joined there, so that regulator does nothing.
            let is_open = matches!(end(from), End::Inside(..))
                && own.usb != Some(from)
                && own.ways.iter().all(|w| w.1 != from);
            if is_open {
                continue;
            }
            let (from, to) = (end(from), end(to));
            let does = match way {
                Way::Diode => Does::Diode(Curve::Schottky),
                Way::Wire => Does::Diode(Curve::Ideal(0.1)),
                Way::Linear(volts, drop) => Does::Linear { volts, drop, ohms: drop / own.gives },
                Way::Coil(volts) => Does::Switching { volts, loss: Loss { ..USUAL }, is_up: true },
            };
            match way {
                Way::Diode | Way::Wire => self.add(part, does, [from, to]),
                Way::Linear(..) => self.add(part, does, [from, to, ground, to]),
                Way::Coil(_) => self.add(part, does, [from, to, ground, to, ground]),
            }
        }
        // What it has beside its regulator and its processor.
        let mut made: Vec<End> = own.ways.iter().map(|w| end(w.1)).collect();
        made.dedup();
        for rail in made {
            self.add(part, Does::Capacitor { farads: 10e-6 }, [rail, ground]);
        }
        let (rail, normal, most) = own.core;
        self.add(part, Does::Load { normal, most, volts: 1.0 }, [end(rail), ground]);
        if let Some((rail, ohms)) = own.rest {
            self.add(part, Does::Resistor { ohms }, [end(rail), ground]);
        }
        for (k, lamp) in own.lamps.iter().enumerate() {
            let [middle, inner] = inside(part, k);
            let pin = v.ready_pad(part, own, lamp.pin).map_or(inner, End::Pad);
            let light = Does::Diode(Curve::Light(lamp.volts));
            let resistor = Does::Resistor { ohms: lamp.ohms };
            if lamp.is_low {
                self.add(part, light, [middle, pin]);
                self.add(part, resistor, [end(rail), middle]);
            } else {
                self.add(part, light, [pin, middle]);
                self.add(part, resistor, [middle, ground]);
            }
        }
        for &(pin, ohms) in own.holds {
            if let Some(pad) = v.ready_pad(part, own, pin) {
                self.add(part, Does::Resistor { ohms }, [end(rail), End::Pad(pad)]);
            }
        }
        let volts = own.ways.iter().rev().find_map(|w| match w.2 {
            Way::Linear(volts, _) | Way::Coil(volts) => Some(volts),
            _ => None,
        });
        let makes = volts.map_or(String::new(), |v| format!("makes {} V for up to {} by itself, and ", three(v), amps(own.gives)));
        let says = format!("a ready board that {makes}takes {normal_ma} for its processor", normal_ma = amps(normal));
        self.say(part, Grade::Known, says);
    }

    /// The supplies that a ready board makes, and its USB cable if nothing else brings it power.
    pub(crate) fn ready_power(&mut self, rails: &mut Rails, inputs: &mut Vec<Input>, outs: &[NetId]) {
        let v = self.view;
        let all: Vec<(u32, &Ready)> =
            (0..self.parts.len() as u32).filter(|p| !v.is_absent(*p)).filter_map(|p| Some((p, v.ready(p)?))).collect();
        for &(part, own) in &all {
            for &(_, to, way) in own.ways {
                let volts = match way {
                    Way::Linear(volts, _) | Way::Coil(volts) => volts,
                    Way::Diode | Way::Wire => 5.0,
                };
                if let Some(net) = v.ready_rail(part, own, to).net(&v) {
                    rails.learn(net, volts);
                }
            }
            let Some(usb) = own.usb else { continue };
            let is_brought = (0..own.rails.len()).any(|rail| {
                let Some(net) = v.ready_rail(part, own, rail).net(&v) else { return false };
                rails.nets[rails.of(net) as usize].iter().any(|&net| {
                    outs.contains(&net) || v.on(net).iter().any(|r| r.part != part && is_entry(&v, r.part))
                })
            });
            // A switch, a fuse or a diode may be between a battery and the ready board.
            let is_behind = (0..own.rails.len()).any(|rail| {
                let Some(net) = v.ready_rail(part, own, rail).net(&v) else { return false };
                v.on(net).iter().any(|r| {
                    let is_way = matches!(
                        v.part_kind(r.part),
                        Kind::Switch | Kind::Fuse | Kind::Diode | Kind::Transistor | Kind::Jumper
                    );
                    let beyond = || v.pads(r.part).filter(|o| v.net(*o) != net && v.kind(*o) != NetKind::Ground);
                    is_way && beyond().any(|o| v.on(v.net(o)).iter().any(|e| is_entry(&v, e.part)))
                })
            });
            if is_brought || is_behind {
                continue;
            }
            let end = v.ready_rail(part, own, usb);
            let element = self.elements.len();
            self.add(part, Does::Source { volts: 5.0, ohms: 0.25 }, [end, v.ground(part)]);
            let net = end.net(&v).unwrap_or(NetId::NONE);
            if net != NetId::NONE {
                rails.learn(net, 5.0);
            }
            inputs.push(Input {
                element,
                net,
                part: Some(part),
                volts: 5.0,
                is_guess: false,
                cells: 0,
                is_mains: false,
                span: None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_are_known_by_many_names() {
        for (names, chip) in [
            ("ARDUINO_NANO_V3.X ARDUINO_NANO", "ATMEGA328P"),
            ("ARDUINO NANO ARDUINO_NANO_WITHMOUNTINGHOLES ARDUINO_NANO_V2.X", "ATMEGA328P"),
            ("ARDUINO_UNO_R3", "ATMEGA328P"),
            ("RASPBERRYPI_PICO", "RP2040"),
            ("RASPBERRYPI_PICO_W", "RP2040"),
            ("RASPBERRYPI_PICO_DEBUG", "RP2040"),
            ("PICO", "RP2040"),
            ("XIAO-RP2040-DIP", "RP2040"),
            ("BLUEPILL_STM32F103C", "STM32F103C8T6"),
            ("BLUE-PILL", "STM32F103C8T6"),
            ("ARDUINO_NANO_33_BLE", "NRF52840"),
            ("ARDUINO_NANO_33_BLE_SENSE_REV2", "NRF52840"),
            ("XIAO-NRF52840-SENSE-SMD", "NRF52840"),
            ("ADAFRUIT_FEATHER_NRF52840_EXPRESS", "NRF52840"),
            ("NICE_NANO_V2", "NRF52840"),
            ("BLACKPILL", "STM32F411CE"),
            ("WEACT_BLACKPILL_V3.1", "STM32F411CE"),
            ("BLACKPILL_F411CE_V2.0", "STM32F411CE"),
            ("BLACKPILL-F401CC", "STM32F401CC"),
            ("STM32F401CCU6_BLACKPILL", "STM32F401CC"),
            ("NUCLEO64-F411RE ST_MORPHO_CONNECTOR_144_STLINK", "STM32F411RE"),
            ("NUCLEO-F446RE", "STM32F446RE"),
            ("XIAO-ESP32-C3-SMD", "ESP32-C3-N4"),
            ("ESP32-C3-SUPERMINI", "ESP32-C3-N4"),
            ("ESP32-C3-DEVKITM-1", "ESP32-C3-N4"),
            ("WEMOS_C3_MINI", "ESP32-C3-N4"),
            ("XIAO_ESP32C6", "ESP32-C6-N4"),
            ("ESP32-C6-DEVKITC-1", "ESP32-C6-N8"),
            ("ESP32-H2-DEVKITM-1", "ESP32-H2-N4"),
            ("ESP32-H2-DEVKIT-LIPO", "ESP32-H2-N4"),
            ("GLYPH_H2", "ESP32-H2-N4"),
            ("XIAO-ESP32-S3-SMD", "ESP32-S3-N8R8"),
            ("XIAO_ESP32S3_SENSE", "ESP32-S3-N8R8"),
            ("ARDUINO_NANO_ESP32", "ESP32-S3-N16R8"),
            ("ESP32-S3-DEVKITC", "ESP32-S3-WROOM-1-N16R8"),
            ("ESP32-S3-DEVKITC-1-N8R2", "ESP32-S3-WROOM-1-N8R2"),
            ("ESP32-S3-DEVKITC-1-N8", "ESP32-S3-WROOM-1-N8"),
            ("ESP32-S3-DEVKITC-1-V1.1", "ESP32-S3-WROOM-1-N16R8"),
            ("ESP32-S3-DEVKITM-1", "ESP32-S3-MINI-1-N8"),
            ("ESP32-S3-SUPERMINI", "ESP32-S3-FH4R2"),
            ("ESP32-S3-ZERO", "ESP32-S3-FH4R2"),
            ("LOLIN_S3_MINI", "ESP32-S3-FH4R2"),
            ("LOLIN_S3", "ESP32-S3-WROOM-1-N16R8"),
            ("ADAFRUIT_FEATHER_ESP32-S3", "ESP32-S3-N4R2"),
        ] {
            assert_eq!(of_name(names).and_then(Ready::chip), Chip::of(chip), "{names}");
        }
        for other in [
            "ARDUINO_NANO_EVERY", "ESP32-S3-WROOM-1", "ARDUINO_NANO_RP2040_CONNECT", "RASPBERRYPI_PICO_2",
            "RP2040", "PICOBLADE", "ARDUINO_UNO_R4", "ATMEGA328P-PU", "XIAO-RP2350", "BLACKPILL_STM32F103C8T6", "NUCLEO144-F429ZI", "BLACKPILL_H750",
        ] {
            assert!(of_name(other).is_none(), "{other}");
        }
    }

    #[test]
    fn pins_lead_to_the_processor() {
        let nano = of_name("ARDUINO_NANO").unwrap();
        let pin = |port: u8, bit: u8| Some(Leg::Pin(usize::from((port - b'B') * 8 + bit)));
        assert_eq!(nano.leg("D13", "16"), pin(b'B', 5));
        assert_eq!(nano.leg("SDA/A4", ""), pin(b'C', 4));
        assert_eq!(nano.leg("D1/TX", "1"), pin(b'D', 1));
        assert_eq!(nano.leg("", "2"), pin(b'D', 0));
        assert_eq!(nano.leg("A7", ""), Some(Leg::Analog(7)));
        assert_eq!(nano.leg("RESET", ""), Some(Leg::Reset));
        assert_eq!((nano.leg("+5V", ""), nano.leg("VIN", ""), nano.leg("GND", "")), (None, None, None));
        let pill = of_name("BLUEPILL").unwrap();
        assert_eq!((pill.leg("PC13", ""), pill.leg("B12", ""), pill.leg("R", "")), (Some(Leg::Pin(45)), Some(Leg::Pin(28)), Some(Leg::Reset)));
        let nucleo = of_name("NUCLEO64-F411RE").unwrap();
        assert_eq!(nucleo.leg("STLINK_UART_TX/PA2", "73"), Some(Leg::Pin(2)));
        assert_eq!((nucleo.leg("A2", ""), nucleo.leg("D13", ""), nucleo.leg("PH0", "")), (Some(Leg::Pin(4)), Some(Leg::Pin(5)), Some(Leg::Pin(112))));
        assert_eq!((nucleo.leg("RESET", "14"), nucleo.leg("IOREF", "12")), (Some(Leg::Reset), None));
        let xiao = of_name("XIAO-RP2040").unwrap();
        assert_eq!(xiao.leg("GPIO26/ADC0/A0/D0", "1"), Some(Leg::Pin(26)));
        assert_eq!(xiao.leg("D10", ""), Some(Leg::Pin(3)));
        let pico = of_name("RASPBERRYPI_PICO").unwrap();
        assert_eq!((pico.leg("GPIO16", "21"), pico.leg("RUN", "30")), (Some(Leg::Pin(16)), Some(Leg::Reset)));
        assert_eq!(pico.leg("", "21"), None);
        let uno = of_name("ARDUINO_UNO_R3").unwrap();
        assert_eq!((uno.leg("", "28"), uno.leg("D13", "28"), uno.leg("", "5")), (pin(b'B', 5), pin(b'B', 5), None));
        for (names, name, pin) in [
            ("ARDUINO_NANO_33_BLE", "D13", 13),
            ("ARDUINO_NANO_33_BLE", "D1/TX", 35),
            ("ARDUINO_NANO_33_BLE", "SCL/A5", 2),
            ("XIAO-NRF52840", "D10/MOSI", 47),
            ("XIAO-NRF52840", "P0.29_D3_A3", 29),
            ("ADAFRUIT_FEATHER_NRF52840", "SDA", 12),
            ("NICE_NANO", "006", 6),
            ("NICE_NANO", "P0.06/D0", 6),
            ("NICE_NANO", "D9", 38),
            ("XIAO-ESP32-C3-SMD", "D0", 2),
            ("ESP32-C3-DEVKITM-1", "IO8", 8),
            ("ESP32-C6-DEVKITC-1", "10", 10),
            ("ESP32-C6-DEVKITM-1", "0/N", 0),
            ("ESP32-H2-DEVKITM-1", "10", 10),
            ("GLYPH_H2", "SCL", 5),
            ("WEMOS_C3_MINI", "D1", 10),
            ("XIAO-ESP32-S3", "D6", 43),
            ("ARDUINO_NANO_ESP32", "D13/SCK", 48),
            ("ARDUINO_NANO_ESP32", "A4/SDA", 11),
            ("ESP32-S3-DEVKITC-1", "48", 48),
            ("ESP32-S3-DEVKITC-1", "GPIO4/ADC1_CH3", 4),
        ] {
            assert_eq!(of_name(names).unwrap().leg(name, ""), Some(Leg::Pin(pin)), "{names} {name}");
        }
        let without_lamp = of_name("RASPBERRYPI_PICO_W").unwrap();
        assert!(without_lamp.lamps.is_empty() && !without_lamp.lacks.is_empty() && pico.lacks.is_empty());
    }
}

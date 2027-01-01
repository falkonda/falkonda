//! The processor of a board: which one it is, how a program names its pins, and what each of them can do.
//!
//! Only families that were looked up in their data sheets are here, as a wrong pin costs a board.

use ecad_bench::Made;
use ecad_helper::join::{Bus, Line, Role, mux, roles};
use ecad_helper::view::Chip;
use ecad_mcu::Leg;
use ecad_schematic::{Design, PinKind};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Esp {
    First,
    S2,
    S3,
    C2,
    C3,
    C6,
    H2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    /// RP2040, or the newer RP2350.
    Rp { is_new: bool },
    Stm32,
    Esp(Esp),
    /// nRF52832, or the larger nRF52840.
    Nrf { is_large: bool },
    Atmega328,
}

/// A pin as its number in the chip: `GPIO8` is 8. Where ports have letters, each has 16 of them, and with nRF and
/// AVR 32 and 8.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Pin(pub u16);

/// Those of an AVR that only its converter has are counted from here.
const ONLY_ANALOG: u16 = 40;

#[derive(Clone, Debug)]
pub struct Brain {
    pub reference: String,
    /// The name of its symbol, in capitals.
    pub name: String,
    pub family: Family,
    /// The chip itself, such as `STM32F411CE`.
    pub chip: String,
    /// A ready board with a regulator, a USB socket and a lamp of its own.
    pub made: Option<Made>,
    /// The functions of its pins as the symbol lists them, such as `I2C1_SCL`. Only for STM32.
    functions: BTreeMap<Pin, Vec<String>>,
}

/// What a pin can't be used for freely.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Taken {
    /// Its memory hangs there.
    Memory,
    /// A crystal or the reset.
    Own,
    /// It can only read.
    ReadsOnly,
}

impl Family {
    /// By the name of a symbol, a module or a chip, in capitals.
    pub fn of(name: &str) -> Option<Family> {
        let has = |all: &[&str]| all.iter().any(|w| name.contains(w));
        let esp = |all: &[&str]| all.iter().any(|w| name.contains(&format!("ESP32-{w}")) || name.contains(&format!("ESP32{w}")));
        Some(match () {
            () if name.starts_with("STM32") => Family::Stm32,
            () if has(&["RP2350", "RP2354", "PICO2", "PICO_2"]) && !has(&["PICO2040"]) => Family::Rp { is_new: true },
            () if has(&["RP2040", "PICO2040", "RASPBERRYPI_PICO", "RASPBERRYPIPICO"]) => Family::Rp { is_new: false },
            // Not looked up yet.
            () if esp(&["C5", "C61", "P4", "H4", "E22"]) => return None,
            () if esp(&["C3", "MINI-C3"]) || has(&["ESP32-C3"]) => Family::Esp(Esp::C3),
            () if esp(&["C2"]) || has(&["ESP8684", "ESP8685"]) => match has(&["ESP8685"]) {
                true => Family::Esp(Esp::C3),
                false => Family::Esp(Esp::C2),
            },
            () if esp(&["C6"]) => Family::Esp(Esp::C6),
            () if esp(&["H2"]) => Family::Esp(Esp::H2),
            () if esp(&["S3"]) => Family::Esp(Esp::S3),
            () if esp(&["S2"]) => Family::Esp(Esp::S2),
            () if has(&["ESP32"]) => Family::Esp(Esp::First),
            // Modules of Raytac, u-blox and others are called by their own names.
            () if has(&["NRF52840", "MDBT50Q", "NINA-B3", "NINA-B4", "E73-2G4M08S1C", "BMD-340", "BC840", "BL654"]) => {
                Family::Nrf { is_large: true }
            }
            () if has(&["NRF52832", "MDBT42Q", "MDBT42V", "NINA-B1", "BMD-350", "BMD-300", "ISP1507", "BL652"]) => {
                Family::Nrf { is_large: false }
            }
            () if has(&["ATMEGA48", "ATMEGA88", "ATMEGA168", "ATMEGA328"]) => Family::Atmega328,
            () => return None,
        })
    }

    pub fn is_esp(self) -> bool {
        matches!(self, Family::Esp(_))
    }

    /// The number of a pin, by its name in capitals.
    pub fn pin(self, name: &str) -> Option<Pin> {
        let words = || name.split(|c: char| !c.is_ascii_alphanumeric() && c != '.').filter(|w| !w.is_empty());
        let digits = |t: &str| (!t.is_empty() && t.len() < 3).then(|| t.parse::<u16>().ok())?;
        words().find_map(|w| match self {
            Family::Rp { .. } | Family::Esp(_) => {
                let rest = w.strip_prefix("GPIO").or_else(|| w.strip_prefix("IO")).or_else(|| w.strip_prefix("GP"))?;
                digits(rest).filter(|n| *n < 60).map(Pin)
            }
            Family::Stm32 => {
                let rest = w.strip_prefix('P')?;
                let bank = rest.bytes().next().filter(|b| (b'A'..=b'K').contains(b))?;
                digits(&rest[1..]).filter(|n| *n < 16).map(|n| Pin(u16::from(bank - b'A') * 16 + n))
            }
            Family::Nrf { .. } => {
                let (bank, n) = w.strip_prefix('P')?.split_once('.')?;
                Some(Pin(digits(bank)? * 32 + digits(n).filter(|n| *n < 32)?))
            }
            Family::Atmega328 => {
                if let Some(k) = w.strip_prefix("ADC").and_then(digits).filter(|k| *k >= 6) {
                    return Some(Pin(ONLY_ANALOG + k));
                }
                let rest = w.strip_prefix('P')?;
                let bank = rest.bytes().next().filter(|b| (b'B'..=b'D').contains(b))?;
                digits(&rest[1..]).filter(|n| *n < 8).map(|n| Pin(u16::from(bank - b'B') * 8 + n))
            }
        })
    }

    /// What its maker calls a pin.
    pub fn call(self, pin: Pin) -> String {
        let n = pin.0;
        match self {
            Family::Rp { .. } | Family::Esp(_) => format!("GPIO{n}"),
            Family::Stm32 => format!("P{}{}", char::from(b'A' + (n / 16) as u8), n % 16),
            Family::Nrf { .. } => format!("P{}.{:02}", n / 32, n % 32),
            Family::Atmega328 if n >= ONLY_ANALOG => format!("ADC{}", n - ONLY_ANALOG),
            Family::Atmega328 => format!("P{}{}", char::from(b'B' + (n / 8) as u8), n % 8),
        }
    }
}

/// `I2C1` of STM32 and its lines, for ready boards, whose symbols don't list them. The same with STM32F1 and F4.
const STM32: &[(&str, &[&str])] = &[
    ("PA2", &["USART2_TX"]), ("PA3", &["USART2_RX"]), ("PA4", &["SPI1_NSS"]), ("PA5", &["SPI1_SCK"]),
    ("PA6", &["SPI1_MISO"]), ("PA7", &["SPI1_MOSI"]), ("PA9", &["USART1_TX"]), ("PA10", &["USART1_RX"]),
    ("PB3", &["SPI1_SCK"]), ("PB4", &["SPI1_MISO"]), ("PB5", &["SPI1_MOSI"]), ("PB6", &["I2C1_SCL", "USART1_TX"]),
    ("PB7", &["I2C1_SDA", "USART1_RX"]), ("PB8", &["I2C1_SCL"]), ("PB9", &["I2C1_SDA"]), ("PB10", &["I2C2_SCL"]),
    ("PB13", &["SPI2_SCK"]), ("PB14", &["SPI2_MISO"]), ("PB15", &["SPI2_MOSI"]),
];

/// The number by which a chip is ordered. Symbols leave parts of it open, and some are called like a board.
fn order(name: &str) -> String {
    const BOARDS: &[(&str, &str)] = &[
        ("F429I", "STM32F429ZITX"),
        ("F407", "STM32F407VGTX"),
        ("F411", "STM32F411VETX"),
        ("F303", "STM32F303VCTX"),
        ("F3", "STM32F303VCTX"),
        ("L476", "STM32L476VGTX"),
        ("F103", "STM32F103C8TX"),
    ];
    if ["DISC", "BLUEPILL", "BLUE_PILL"].iter().any(|w| name.contains(w)) {
        if let Some(b) = BOARDS.iter().find(|b| name.contains(b.0)) {
            return b.1.to_owned();
        }
    }
    // The family has nine letters, then come the pins and the memory. The smallest usual one is right for all.
    let mut all: Vec<char> = name.chars().filter(char::is_ascii_alphanumeric).collect();
    all.resize(all.len().max(11), 'X');
    if !"DYFEGKTSCURJMOVQZAIBNPLH".contains(all[9]) {
        all[9] = 'C';
    }
    if !"3468BCDEFGHIJZ".contains(all[10]) {
        all[10] = if all[5] == 'F' && matches!(all[6], '0' | '1') || all[5] == 'G' { '8' } else { 'E' };
    }
    all.into_iter().collect()
}

impl Brain {
    /// A processor for which a program can be written, or nothing if a part is something else.
    pub fn of(design: &Design, chip: &Chip) -> Option<Brain> {
        let part = &design.parts[chip.part];
        let called = format!("{} {}", part.value.to_uppercase(), chip.name);
        let made = Made::of(&called, chip.pins.len());
        let made_name = made.and_then(|m| m.chip()).map(|c| c.name().to_uppercase());
        let name = match &made_name {
            Some(n) => n.clone(),
            None if Family::of(&chip.name).is_some() => chip.name.clone(),
            None => part.value.to_uppercase(),
        };
        // Sockets and programmers are called like the chip, too.
        let family = Family::of(&name).filter(|_| chip.pins.len() >= 14 && !chip.library.starts_with("Connector"))?;
        let mut functions: BTreeMap<Pin, Vec<String>> = BTreeMap::new();
        if family == Family::Stm32 {
            for p in chip.units.iter().flat_map(|u| design.pins(&design.parts[*u])) {
                let Some(pin) = family.pin(&p.pin.name.to_uppercase()) else { continue };
                functions.entry(pin).or_default().extend(p.pin.alternates.iter().map(|a| a.0.to_uppercase()));
            }
            if functions.values().all(Vec::is_empty) {
                for (pin, all) in STM32 {
                    functions.insert(family.pin(pin)?, all.iter().map(|&f| f.to_owned()).collect());
                }
                for k in (0..=7).chain(16..=17).chain(32..=37) {
                    functions.entry(Pin(k)).or_default().push(format!("ADC1_IN{k}"));
                }
            }
        }
        Some(Brain { reference: chip.reference.clone(), name: chip.name.clone(), family, chip: if family == Family::Stm32 { order(&name) } else { name }, made, functions })
    }

    /// The pin behind one of its pads, by name and number.
    pub fn pin(&self, name: &str, number: &str) -> Option<Pin> {
        let name = name.to_uppercase();
        if let Some(leg) = self.made.and_then(|m| m.leg(&name, number)) {
            return match leg {
                Leg::Pin(n) => Some(Pin(n as u16)),
                Leg::Analog(k) => Some(Pin(ONLY_ANALOG + k as u16)),
                _ => None,
            };
        }
        self.family.pin(&name)
    }

    pub fn call(&self, pin: Pin) -> String {
        self.family.call(pin)
    }

    /// The lines of interfaces that can be at a pin. Without a name, any one of the chip can be led there.
    pub fn roles(&self, pin: Pin) -> Vec<Role> {
        match self.family {
            Family::Stm32 => self.functions.get(&pin).into_iter().flatten().flat_map(|f| roles(f)).collect(),
            Family::Rp { .. } => mux::can("RP2040", &self.call(pin)).roles,
            Family::Atmega328 => mux::can("ATMEGA328", &self.call(pin)).roles,
            Family::Esp(_) | Family::Nrf { .. } => Vec::new(),
        }
    }

    /// The interfaces of the chip that can have such a line at a pin, or `None` if all can.
    pub fn which(&self, pin: Pin, bus: Bus, line: Line) -> Option<Vec<String>> {
        if matches!(self.family, Family::Esp(_) | Family::Nrf { .. }) {
            return None;
        }
        let all = self.roles(pin).into_iter().filter(|r| r.bus == bus && r.line == line);
        Some(all.map(|r| r.which).collect())
    }

    /// A pin that can be this line of an interface and has nothing else to do.
    pub fn spare(&self, which: &str, bus: Bus, line: Line, taken: &[Pin]) -> Option<Pin> {
        let can = |p: &&Pin| self.roles(**p).iter().any(|r| r.bus == bus && r.line == line && r.which == which);
        self.functions.keys().filter(can).find(|p| !taken.contains(p)).copied()
    }

    /// The converter and its channel at a pin.
    pub fn analog(&self, pin: Pin) -> Option<(u8, u8)> {
        let n = pin.0 as u8;
        let one = |n: u8| Some((1, n));
        match self.family {
            Family::Rp { .. } => (26..=29).contains(&n).then(|| (0, n - 26)),
            Family::Stm32 => self.functions.get(&pin)?.iter().find_map(|f| {
                let (unit, channel) = f.split_once("_IN")?;
                let unit = unit.strip_prefix("ADC")?;
                // `ADC12_IN3` is a pin of both.
                Some((unit.get(..1).unwrap_or("1").parse().ok()?, channel.trim_start_matches('P').parse().ok()?))
            }),
            Family::Esp(Esp::First) => match n {
                36..=39 => one(n - 36),
                32..=35 => one(n - 28),
                _ => None,
            },
            Family::Esp(Esp::S2 | Esp::S3) => (1..=10).contains(&n).then(|| (1, n - 1)),
            Family::Esp(Esp::C2 | Esp::C3) => (n <= 4).then_some((1, n)),
            Family::Esp(Esp::C6) => (n <= 6).then_some((1, n)),
            Family::Esp(Esp::H2) => (1..=5).contains(&n).then(|| (1, n - 1)),
            Family::Nrf { .. } => match n {
                2..=5 => Some((0, n - 2)),
                28..=31 => Some((0, n - 24)),
                _ => None,
            },
            Family::Atmega328 => match u16::from(n) {
                8..=13 => Some((0, n - 8)),
                k if k >= ONLY_ANALOG => Some((0, n - ONLY_ANALOG as u8)),
                _ => None,
            },
        }
    }

    pub fn taken(&self, pin: Pin) -> Option<Taken> {
        let n = pin.0;
        match self.family {
            Family::Esp(kind) => {
                let memory = match kind {
                    Esp::First => 6..=11,
                    Esp::S2 | Esp::S3 => 26..=32,
                    Esp::C2 | Esp::C3 => 12..=17,
                    Esp::C6 => 24..=30,
                    Esp::H2 => 15..=21,
                };
                let is_reading = (kind == Esp::First && (34..=39).contains(&n)) || (kind == Esp::S2 && n == 46);
                (memory.contains(&n).then_some(Taken::Memory)).or(is_reading.then_some(Taken::ReadsOnly))
            }
            Family::Atmega328 if n >= ONLY_ANALOG => Some(Taken::ReadsOnly),
            Family::Atmega328 => (n == 14).then_some(Taken::Own),
            Family::Rp { .. } | Family::Stm32 | Family::Nrf { .. } => None,
        }
    }

    /// Whether it has resistors of its own at a pin, to the supply or to ground.
    pub fn has_pull(&self, pin: Pin, is_up: bool) -> bool {
        self.taken(pin) != Some(Taken::ReadsOnly) && (is_up || self.family != Family::Atmega328)
    }

    /// The pins of its USB, minus and plus.
    pub fn usb(&self) -> Option<[Pin; 2]> {
        Some(match self.family {
            Family::Esp(Esp::S2 | Esp::S3) => [Pin(19), Pin(20)],
            Family::Esp(Esp::C3) => [Pin(18), Pin(19)],
            Family::Esp(Esp::C6) => [Pin(12), Pin(13)],
            Family::Esp(Esp::H2) => [Pin(26), Pin(27)],
            Family::Stm32 => [Pin(11), Pin(12)],
            _ => return None,
        })
    }

    /// The pins over which its program is loaded and its messages come if it has no USB: out and in.
    pub fn serial(&self) -> Option<[Pin; 2]> {
        Some(match self.family {
            Family::Esp(Esp::First) => [Pin(1), Pin(3)],
            Family::Esp(Esp::S2 | Esp::S3) => [Pin(43), Pin(44)],
            Family::Esp(Esp::C3) => [Pin(21), Pin(20)],
            Family::Esp(Esp::C2) => [Pin(20), Pin(19)],
            Family::Esp(Esp::C6) => [Pin(16), Pin(17)],
            Family::Esp(Esp::H2) => [Pin(24), Pin(23)],
            Family::Atmega328 => [Pin(17), Pin(16)],
            _ => return None,
        })
    }

    /// Whether a debugger, the reset or a quartz is at a pin if the board has it there.
    pub fn is_own(&self, name: &str) -> bool {
        let name = name.to_uppercase();
        const OWN: [&str; 14] = [
            "SWDIO", "SWCLK", "NRST", "RESET", "BOOT0", "XTAL", "OSC", "RUN", "CHIP_PU", "QSPI", "XC1", "XC2", "ANT", "RF",
        ];
        name == "EN" || OWN.iter().any(|w| name.contains(w))
    }
}

/// Whether a pin of a schematic is for power or for nothing.
pub fn is_supply(kind: PinKind) -> bool {
    matches!(kind, PinKind::PowerIn | PinKind::PowerOut | PinKind::NoConnect)
}

#[test]
fn chips_have_whole_names() {
    for (name, whole) in [
        ("STM32F411CEUX", "STM32F411CEUX"),
        ("STM32F103X8", "STM32F103C8"),
        ("STM32F429IDISCOVERY", "STM32F429ZITX"),
        ("STM32F405", "STM32F405CE"),
        ("STM32L433RC_T_X", "STM32L433RCTX"),
    ] {
        assert_eq!(order(name), whole);
    }
}

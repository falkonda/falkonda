//! The pins and a first program in Rust, on `embedded-hal`: with `embassy` for ARM and `esp-hal` for Espressif.

use crate::brain::{Esp, Family, Pin};
use crate::formula::Language;
use crate::known::{Display, Part, Step};
use crate::pen::{COLOURS, NOTE, Pen, about, can_read, dot, hex, list, screen, start, values};
use crate::plan::{Bus, Device, Job, Plan, Pull, Use};
use ecad_helper::join::{Bus as Kind, Line};

/// Words that can't be the name of a field, and names that the board already has.
const WORDS: &[&str] = &[
    "abstract", "adc", "as", "async", "await", "become", "box", "break", "const", "continue", "crate", "delay", "do", "dyn",
    "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "macro", "match",
    "mod", "move", "mut", "new", "override", "priv", "pub", "ref", "return", "self", "static", "struct", "super", "trait",
    "true", "try", "type", "typeof", "unsafe", "unsized", "use", "virtual", "voltages", "watch", "where", "while", "yield",
];

/// `led_red` of `LED_RED`
fn field(plan: &Plan, u: &Use) -> String {
    let name = u.name.to_lowercase();
    let is_taken = WORDS.contains(&name.as_str()) || plan.buses.iter().any(|b| bus(plan, b) == name);
    if is_taken { name + "_pin" } else { name }
}

fn at(plan: &Plan, pin: Pin) -> String {
    let n = pin.0;
    match plan.brain.family {
        Family::Rp { .. } => format!("PIN_{n}"),
        Family::Nrf { .. } => format!("P{}_{:02}", n / 32, n % 32),
        _ => plan.brain.call(pin),
    }
}

/// The interface of the chip that a bus takes: `I2C0`.
fn unit(plan: &Plan, b: &Bus) -> String {
    if !b.which.is_empty() {
        return b.which.clone();
    }
    let place = plan.buses.iter().filter(|x| x.kind == b.kind).position(|x| x == b).unwrap_or(0);
    match (b.kind, plan.brain.family) {
        (Kind::I2c, Family::Nrf { .. }) => format!("TWISPI{place}"),
        (Kind::Spi, Family::Nrf { is_large }) => format!("SPI{}", if is_large { 3 - place } else { 2 - place }),
        (Kind::Uart, Family::Nrf { .. }) => format!("UARTE{place}"),
        (Kind::I2c, _) => format!("I2C{place}"),
        (Kind::Spi, _) => format!("SPI{}", place + 2),
        _ => format!("UART{}", if plan.console().is_some_and(|c| c == b) { 0 } else { place.max(1) }),
    }
}

/// Its field on the board: `i2c0`.
fn bus(plan: &Plan, b: &Bus) -> String {
    unit(plan, b).to_lowercase()
}

/// Whether messages go over USB because no serial port leads anywhere.
fn says_by_usb(plan: &Plan) -> bool {
    !plan.brain.family.is_esp() && plan.console().is_none() && has_usb_code(plan)
}

fn has_usb_code(plan: &Plan) -> bool {
    let is_right = match plan.brain.family {
        Family::Stm32 => plan.brain.chip.starts_with("STM32F4") && plan.quartz.is_some(),
        Family::Nrf { is_large } => is_large,
        _ => true,
    };
    plan.has_usb && is_right
}

fn has(plan: &Plan, kind: Kind) -> bool {
    plan.buses.iter().any(|b| b.kind == kind)
}

fn voltages(plan: &Plan) -> impl Iterator<Item = (&Use, u8, u8, f64)> {
    plan.uses.iter().filter_map(|u| match u.job {
        Job::Voltage { unit, channel, times } => Some((u, unit, channel, times)),
        _ => None,
    })
}

/// How fast the core of an ARM runs as its library starts it, in MHz, where a colour lamp needs to know it.
fn speed(plan: &Plan) -> Option<u32> {
    match plan.brain.family {
        Family::Rp { is_new } => Some(if is_new { 150 } else { 125 }),
        Family::Nrf { .. } => Some(64),
        Family::Stm32 => plan.brain.chip.starts_with("STM32F4").then_some(84),
        _ => None,
    }
}

/// How long the converter of an STM32 looks, and the highest number that it finds.
fn sampling(chip: &str) -> (&'static str, u32) {
    let family = chip.get(5..7).unwrap_or("");
    match family {
        "F0" | "F1" => ("CYCLES71_5", 4095),
        "F3" => ("CYCLES61_5", 4095),
        "F2" | "F4" | "F7" => ("CYCLES84", 4095),
        "G0" | "L0" | "WL" => ("CYCLES79_5", 4095),
        "H7" => ("CYCLES64_5", 65535),
        "U5" => ("CYCLES39_5", 16383),
        "U3" => ("CYCLES46_5", 4095),
        _ => ("CYCLES47_5", 4095),
    }
}

/// The interrupt of a converter that can only be asked for through it.
fn ends(chip: &str, unit: u8) -> Option<&'static str> {
    Some(match (chip.get(5..8)?, unit) {
        ("F10", 3) | ("F30", 3) => "ADC3",
        ("F03" | "F07", _) if chip[5..].starts_with("F030") || chip[5..].starts_with("F070") => "ADC1",
        ("F03" | "F04" | "F05" | "F07" | "F09", _) => "ADC1_COMP",
        ("F10", _) if chip[5..].starts_with("F100") => "ADC1",
        ("F37", _) => "ADC1",
        ("L01", _) if chip[5..].starts_with("L010") => "ADC1",
        ("L01" | "L02" | "L03" | "L04" | "L05" | "L06" | "L07" | "L08", _) => "ADC1_COMP",
        ("F10" | "F30" | "F33", _) => "ADC1_2",
        _ => return None,
    })
}

/// `stm32f411ce` of `STM32F411C_C-E_Ux`, the smaller one of the two.
fn stm32(chip: &str) -> String {
    let chip = chip.to_lowercase();
    let (head, rest) = chip.split_at(chip.len().min(10));
    let size = rest.trim_start_matches(['_', '(']).chars().next().unwrap_or('b');
    format!("{head}{}", if size == 'x' { 'b' } else { size })
}

/// The memory of some can be one piece or two, and the driver wants to be told. As they come from the factory.
fn banks(chip: &str) -> Option<&'static str> {
    let (kind, size) = (chip.get(5..8)?, chip.chars().nth(10)?);
    match (kind, size) {
        ("F42" | "F43" | "F46" | "F47", 'G') | ("F76" | "F77", 'G' | 'I') => Some("single-bank"),
        ("G0B" | "G0C", 'C') | ("G47" | "G48" | "L4R" | "L4P" | "L4Q" | "L55" | "L56", _) => Some("dual-bank"),
        _ => None,
    }
}

/// Its converter and what its numbers come to, on Espressif.
fn calibration(kind: Esp) -> &'static str {
    match kind {
        Esp::First | Esp::S2 | Esp::C2 => "AdcCalLine",
        _ => "AdcCalCurve",
    }
}

/// `src/pins.rs`
pub fn pins(plan: &Plan, name: &str) -> String {
    let mut p = Pen::default();
    p.line(format!("//! {name}: the pins of {} ({}) and what is connected to them.", plan.brain.reference, plan.brain.name));
    p.line("//!");
    p.line(format!("//! {}", NOTE[0]));
    p.line(format!("//! {} `main.rs`.", NOTE[1]));
    p.line("#![allow(dead_code)]");
    p.line("");
    imports(&mut p, plan);
    interrupts(&mut p, plan);
    p.text.push_str(KINDS);
    board(&mut p, plan);
    p.block("impl Board", |p| {
        new(p, plan);
        for (k, (u, unit, _, times)) in voltages(plan).enumerate() {
            measure(p, plan, u, k, unit, times);
        }
        for u in &plan.uses {
            if let Job::Pixels { count, is_red_first } = u.job {
                pixels(p, plan, u, count, is_red_first);
            }
        }
        for d in &plan.devices {
            if can_read(plan, d) {
                read(p, plan, d);
            } else if let Some((display, size)) = screen(plan, d) {
                draw(p, plan, d, display, size);
            }
        }
        try_all(p, plan, name);
        watch(p, plan);
    });
    // Such as the line that hears of a serial port: the program only speaks.
    let takes = |text: &str, u: &Use| {
        let pin = format!("p.{}", at(plan, u.pin));
        text.match_indices(&pin).any(|(k, _)| !text[k + pin.len()..].starts_with(|c: char| c.is_ascii_digit()))
    };
    let silent: Vec<&Use> = plan.uses.iter().filter(|u| !takes(&p.text, u)).collect();
    if !silent.is_empty() {
        p.line("");
        p.line("// Not used by this program:");
        silent.iter().for_each(|u| p.line(format!("// {}, pad {}, {}: {}", plan.brain.call(u.pin), u.number, u.name, u.to)));
    }
    p.line("");
    talk(&mut p, plan);
    if has(plan, Kind::I2c) {
        p.text.push_str(I2C);
    }
    if has(plan, Kind::Spi) {
        p.text.push_str(SPI);
    }
    // Only what is used.
    for (word, text) in NUMBERS {
        let is_used = p.text.match_indices(&format!("{word}(")).any(|(k, _)| {
            !p.text[..k].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        });
        if is_used {
            p.line("");
            p.line(*text);
        }
    }
    without_unused(&p.text)
}

/// Takes out what is brought in and not needed, as the compiler would speak of it. Traits are left alone: their names
/// are never seen where they are used.
fn without_unused(text: &str) -> String {
    const PLAIN: &[&str] = &[
        "Pull", "Level", "Input", "Output", "Speed", "OutputDrive", "InputConfig", "OutputConfig", "peripherals", "Peri", "Rate",
        "Blocking", "Delay",
    ];
    let is_use = |l: &str| l.starts_with("use ");
    let rest: Vec<&str> = text.lines().filter(|l| !is_use(l)).collect();
    let is_needed = |name: &str| {
        if name == "DelayNs" {
            return rest.iter().any(|l| l.contains(".delay_"));
        }
        !PLAIN.contains(&name) || rest.iter().any(|l| l.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|w| w == name))
    };
    let mut out = String::new();
    for line in text.lines() {
        let mut line = line.to_owned();
        if let Some((head, names)) = line.split_once("::{").filter(|_| is_use(&line)) {
            let left: Vec<&str> = names.trim_end_matches("};").split(", ").filter(|n| is_needed(n)).collect();
            line = match left[..] {
                [] => continue,
                [one] if one != "self" => format!("{head}::{one};"),
                _ => format!("{head}::{{{}}};", left.join(", ")),
            };
        } else if is_use(&line) && !is_needed(line.trim_end_matches(';').rsplit("::").next().unwrap_or("")) {
            continue;
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

const KINDS: &str = "
/// A lamp. Some shine while their pin is low.
pub struct Light {
    pin: Output<'static>,
    is_low: bool,
}

impl Light {
    pub fn set(&mut self, is_on: bool) {
        self.pin.set_level((is_on != self.is_low).into());
    }

    pub fn on(&mut self) {
        self.set(true);
    }

    pub fn off(&mut self) {
        self.set(false);
    }
}

/// A button or switch, with the level that it gives while it is pressed.
pub struct Button {
    pin: Input<'static>,
    is_low: bool,
}

impl Button {
    pub fn is_pressed(&self) -> bool {
        self.pin.is_low() == self.is_low
    }
}

";

const I2C: &str = "
/// Writes to a chip on I²C, and says whether it took everything.
fn write(i2c: &mut impl I2c, address: u8, bytes: &[u8]) -> Option<()> {
    i2c.write(address, bytes).ok()
}

/// Reads from it.
fn read(i2c: &mut impl I2c, address: u8, bytes: &mut [u8]) -> Option<()> {
    i2c.read(address, bytes).ok()
}

/// Reads from one of its registers.
fn read_at(i2c: &mut impl I2c, address: u8, register: u8, bytes: &mut [u8]) -> Option<()> {
    i2c.write_read(address, &[register], bytes).ok()
}
";

const SPI: &str = "
/// Sends bytes to the chip that is chosen, and gives back what came at the same time.
fn swap<const N: usize>(spi: &mut impl SpiBus, select: &mut Output, mut bytes: [u8; N]) -> Option<[u8; N]> {
    select.set_low();
    let done = spi.transfer_in_place(&mut bytes).and_then(|()| spi.flush());
    select.set_high();
    done.ok().map(|()| bytes)
}

/// Sends bytes to the chip that is chosen already.
fn send(spi: &mut impl SpiBus, bytes: &[u8]) -> Option<()> {
    spi.write(bytes).and_then(|()| spi.flush()).ok()
}
";

/// Numbers from bytes. Those with an `l` have their lowest byte first.
const NUMBERS: &[(&str, &str)] = &[
    ("u8", "fn u8(b: &[u8], k: usize) -> f64 {\n    b[k].into()\n}"),
    ("s8", "fn s8(b: &[u8], k: usize) -> f64 {\n    (b[k] as i8).into()\n}"),
    ("u16", "fn u16(b: &[u8], k: usize) -> f64 {\n    u16::from_be_bytes([b[k], b[k + 1]]).into()\n}"),
    ("s16", "fn s16(b: &[u8], k: usize) -> f64 {\n    i16::from_be_bytes([b[k], b[k + 1]]).into()\n}"),
    ("l16", "fn l16(b: &[u8], k: usize) -> f64 {\n    u16::from_le_bytes([b[k], b[k + 1]]).into()\n}"),
    ("sl16", "fn sl16(b: &[u8], k: usize) -> f64 {\n    i16::from_le_bytes([b[k], b[k + 1]]).into()\n}"),
    ("u24", "fn u24(b: &[u8], k: usize) -> f64 {\n    u32::from_be_bytes([0, b[k], b[k + 1], b[k + 2]]).into()\n}"),
    ("floor", "fn floor(x: f64) -> f64 {\n    let whole = x as i64 as f64;\n    if whole > x { whole - 1.0 } else { whole }\n}"),
    (
        "pow2",
        "fn pow2(x: f64) -> f64 {\n    let half = if x < 0.0 { 0.5 } else { 2.0 };\n    (0..x.abs() as u32).fold(1.0, |all, _| all * half)\n}",
    ),
];

fn imports(p: &mut Pen, plan: &Plan) {
    let (i2c, spi, uart) = (has(plan, Kind::I2c), has(plan, Kind::Spi), has(plan, Kind::Uart));
    let has_analog = voltages(plan).next().is_some();
    let extra = plan.buses.iter().any(|b| b.kind == Kind::Uart && plan.console() != Some(b));
    p.line("use core::fmt::Arguments;");
    p.line("use embedded_hal::delay::DelayNs;");
    if i2c {
        p.line("use embedded_hal::i2c::I2c;");
    }
    if spi {
        p.line("use embedded_hal::spi::SpiBus;");
    }
    let family = plan.brain.family;
    let hal = match family {
        Family::Rp { .. } => "embassy_rp",
        Family::Stm32 => "embassy_stm32",
        Family::Nrf { .. } => "embassy_nrf",
        _ => "esp_hal",
    };
    if family.is_esp() {
        p.line("use esp_hal::Blocking;");
        p.line("use esp_hal::delay::Delay;");
        p.line("use esp_hal::gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull};");
        p.line("use esp_hal::peripherals;");
        if has_analog {
            let Family::Esp(kind) = family else { return };
            p.line(format!("use esp_hal::analog::adc::{{Adc, {}, AdcConfig, AdcPin, Attenuation}};", calibration(kind)));
        }
        if plan.uses.iter().any(|u| matches!(u.job, Job::Pixels { .. })) {
            p.line("use esp_hal::rmt::{PulseCode, Rmt, RmtConfig, TxChannel, TxConfig};");
        }
        if spi || plan.uses.iter().any(|u| matches!(u.job, Job::Pixels { .. })) {
            p.line("use esp_hal::time::Rate;");
        }
        if i2c {
            p.line("use esp_hal::i2c::master as i2c;");
        }
        if spi {
            p.line("use esp_hal::spi::{Mode, master as spi};");
        }
        if extra {
            p.line("use esp_hal::uart;");
        }
        return;
    }
    p.line(format!("use {hal}::gpio::{{Input, Level, Output{}, Pull{}}};",
        if matches!(family, Family::Nrf { .. }) { ", OutputDrive" } else { "" },
        if family == Family::Stm32 { ", Speed" } else { "" },
    ));
    if plan.uses.iter().any(|u| u.job == Job::Free) {
        p.line(format!("use {hal}::Peri;"));
    }
    p.line(format!("use {hal}::peripherals;"));
    p.line("use embassy_time::Delay;");
    let says = says_by_usb(plan);
    if !says && plan.console().is_some() {
        p.line("use core::cell::RefCell;");
        p.line("use core::fmt::Write;");
        p.line("use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};");
    }
    if says {
        p.line(format!("use {hal}::usb;"));
        p.line("use embassy_executor::InterruptExecutor;");
        p.line(format!("use {hal}::interrupt;"));
        p.line(format!("use {hal}::interrupt::InterruptExt;"));
    }
    match family {
        Family::Rp { .. } => {
            if has_analog {
                p.line("use embassy_rp::adc;");
            }
            i2c.then(|| p.line("use embassy_rp::i2c;"));
            spi.then(|| p.line("use embassy_rp::spi;"));
            uart.then(|| p.line("use embassy_rp::uart;"));
        }
        Family::Stm32 => {
            if has_analog {
                let by = if units(plan).iter().any(|k| ends(&plan.brain.chip, *k).is_some()) { "self, " } else { "" };
                p.line(format!("use embassy_stm32::adc::{{{by}Adc, AdcChannel, AnyAdcChannel, SampleTime}};"));
            }
            if i2c || spi || uart {
                p.line("use embassy_stm32::mode::Blocking;");
            }
            i2c.then(|| p.line("use embassy_stm32::i2c;"));
            spi.then(|| p.line("use embassy_stm32::spi;"));
            uart.then(|| p.line("use embassy_stm32::usart;"));
        }
        _ => {
            if has_analog {
                p.line("use embassy_nrf::saadc::{self, Saadc};");
            }
            i2c.then(|| p.line("use embassy_nrf::twim::{self, Twim};"));
            spi.then(|| p.line("use embassy_nrf::spim::{self, Spim};"));
            uart.then(|| p.line("use embassy_nrf::uarte;"));
        }
    }
}

fn interrupts(p: &mut Pen, plan: &Plan) {
    let mut all = Vec::new();
    let says = says_by_usb(plan);
    match plan.brain.family {
        Family::Rp { .. } if says => {
            all.push("USBCTRL_IRQ => usb::InterruptHandler<peripherals::USB>;".to_owned());
        }
        Family::Stm32 if says => {
            all.push("OTG_FS => usb::InterruptHandler<peripherals::USB_OTG_FS>;".to_owned());
        }
        Family::Nrf { .. } => {
            for b in &plan.buses {
                let unit = unit(plan, b);
                all.push(match b.kind {
                    Kind::I2c => format!("{unit} => twim::InterruptHandler<peripherals::{unit}>;"),
                    Kind::Spi => {
                        let name = if unit == "SPI3" { "SPIM3" } else { &unit };
                        format!("{name} => spim::InterruptHandler<peripherals::{unit}>;")
                    }
                    _ => format!("{unit} => uarte::InterruptHandler<peripherals::{unit}>;"),
                });
            }
            if voltages(plan).next().is_some() {
                all.push("SAADC => saadc::InterruptHandler;".to_owned());
            }
            if says {
                all.push("USBD => usb::InterruptHandler<peripherals::USBD>;".to_owned());
                all.push("CLOCK_POWER => usb::vbus_detect::InterruptHandler;".to_owned());
            }
        }
        _ => {}
    }
    if plan.brain.family == Family::Stm32 {
        let mut names: Vec<(&str, String)> = Vec::new();
        for k in units(plan) {
            let Some(name) = ends(&plan.brain.chip, k) else { continue };
            let own = format!("adc::InterruptHandler<peripherals::ADC{k}>");
            match names.iter_mut().find(|n| n.0 == name) {
                Some(n) => n.1 += &format!(", {own}"),
                None => names.push((name, own)),
            }
        }
        all.extend(names.into_iter().map(|(name, own)| format!("{name} => {own};")));
    }
    if all.is_empty() {
        return;
    }
    let hal = match plan.brain.family {
        Family::Rp { .. } => "embassy_rp",
        Family::Stm32 => "embassy_stm32",
        _ => "embassy_nrf",
    };
    p.line("");
    p.line(format!("{hal}::bind_interrupts!(struct Irqs {{"));
    p.into(|p| all.iter().for_each(|l| p.line(l)));
    p.line("});");
}

/// The pins that chips on a bus need beside it, and their level at rest.
fn helpers(plan: &Plan) -> Vec<(usize, bool)> {
    plan.devices
        .iter()
        .flat_map(|d| [(d.select, true), (d.which, false), (d.reset, true), (d.light, true)])
        .filter_map(|(k, level)| Some((k?, level)))
        .collect()
}

fn free(plan: &Plan, pin: Pin) -> String {
    let at = at(plan, pin);
    if plan.brain.family.is_esp() { format!("peripherals::{at}<'static>") } else { format!("Peri<'static, peripherals::{at}>") }
}

/// The type of a bus, or nothing if it isn't kept on the board.
fn kind(plan: &Plan, b: &Bus) -> Option<String> {
    let unit = unit(plan, b);
    if plan.console() == Some(b) {
        return None;
    }
    Some(match (b.kind, plan.brain.family) {
        (Kind::I2c, Family::Rp { .. }) => format!("i2c::I2c<'static, peripherals::{unit}, i2c::Blocking>"),
        (Kind::Spi, Family::Rp { .. }) => format!("spi::Spi<'static, peripherals::{unit}, spi::Blocking>"),
        (_, Family::Rp { .. }) => "uart::Uart<'static, uart::Blocking>".to_owned(),
        (Kind::I2c, Family::Stm32) => "i2c::I2c<'static, Blocking, i2c::Master>".to_owned(),
        (Kind::Spi, Family::Stm32) => "spi::Spi<'static, Blocking, spi::mode::Master>".to_owned(),
        (_, Family::Stm32) => "usart::Uart<'static, Blocking>".to_owned(),
        (Kind::I2c, Family::Nrf { .. }) => "Twim<'static>".to_owned(),
        (Kind::Spi, Family::Nrf { .. }) => "Spim<'static>".to_owned(),
        (_, Family::Nrf { .. }) => "uarte::Uarte<'static>".to_owned(),
        (Kind::I2c, _) => "i2c::I2c<'static, Blocking>".to_owned(),
        (Kind::Spi, _) => "spi::Spi<'static, Blocking>".to_owned(),
        _ => "uart::Uart<'static, Blocking>".to_owned(),
    })
}

fn units(plan: &Plan) -> Vec<u8> {
    let mut all: Vec<u8> = voltages(plan).map(|v| v.1).collect();
    all.sort_unstable();
    all.dedup();
    all
}

fn board(p: &mut Pen, plan: &Plan) {
    let family = plan.brain.family;
    p.line("/// Everything that is connected, ready to be used.");
    p.block("pub struct Board", |p| {
        for (k, u) in plan.uses.iter().enumerate() {
            let is_helper = helpers(plan).iter().any(|h| h.0 == k);
            let kind = match (&u.job, family) {
                _ if is_helper => "Output<'static>".to_owned(),
                (Job::Light { .. }, _) => "Light".to_owned(),
                (Job::Button { .. }, _) => "Button".to_owned(),
                (Job::Output { .. }, _) => "Output<'static>".to_owned(),
                (Job::Input { .. }, _) => "Input<'static>".to_owned(),
                (Job::Voltage { .. }, Family::Rp { .. }) => "adc::Channel<'static>".to_owned(),
                (Job::Voltage { unit, .. }, Family::Stm32) => format!("AnyAdcChannel<'static, peripherals::ADC{unit}>"),
                (Job::Voltage { .. }, Family::Nrf { .. }) => continue,
                (Job::Voltage { unit, .. }, Family::Esp(kind)) => {
                    let adc = format!("peripherals::ADC{unit}<'static>");
                    format!("AdcPin<{}, {adc}, {}<{adc}>>", free(plan, u.pin), calibration(kind))
                }
                (Job::Pixels { .. }, Family::Esp(_)) => "TxChannel<'static, Blocking>".to_owned(),
                (Job::Pixels { .. }, _) => "Output<'static>".to_owned(),
                (Job::Free, _) => free(plan, u.pin),
                _ => continue,
            };
            p.line(format!("/// {}", about(plan, u)));
            p.line(format!("pub {}: {kind},", field(plan, u)));
        }
        for b in &plan.buses {
            let Some(kind) = kind(plan, b) else { continue };
            let lines: Vec<String> = b.lines.values().map(|k| &plan.uses[*k]).map(|u| format!("{} at {}", u.name, plan.brain.call(u.pin))).collect();
            p.line(format!("/// {}", lines.join(", ")));
            p.line(format!("pub {}: {kind},", bus(plan, b)));
        }
        match family {
            Family::Rp { .. } if !units(plan).is_empty() => p.line("adc: adc::Adc<'static, adc::Blocking>,"),
            Family::Stm32 => units(plan).iter().for_each(|k| p.line(format!("adc{k}: Adc<'static, peripherals::ADC{k}>,"))),
            Family::Nrf { .. } if !units(plan).is_empty() => {
                for (k, (u, ..)) in voltages(plan).enumerate() {
                    p.line(format!("/// {k} is {}", about(plan, u)));
                }
                p.line(format!("voltages: Saadc<'static, {}>,", voltages(plan).count()));
            }
            Family::Esp(_) => {
                for k in units(plan) {
                    p.line(format!("adc{k}: Adc<'static, peripherals::ADC{k}<'static>, Blocking>,"));
                }
            }
            _ => {}
        }
        p.line("pub delay: Delay,");
        // For `watch`.
        for u in plan.uses.iter().filter(|u| matches!(u.job, Job::Button { .. })) {
            p.line(format!("was_{}: bool,", field(plan, u)));
        }
    });
    p.line("");
}

fn pull(pull: Pull) -> &'static str {
    match pull {
        Pull::None => "Pull::None",
        Pull::Up => "Pull::Up",
        Pull::Down => "Pull::Down",
    }
}

fn new(p: &mut Pen, plan: &Plan) {
    let family = plan.brain.family;
    let level = |is_high: bool| if is_high { "Level::High" } else { "Level::Low" };
    let output = |pin: Pin, is_high: bool| match family {
        Family::Rp { .. } => format!("Output::new(p.{}, {})", at(plan, pin), level(is_high)),
        Family::Stm32 => format!("Output::new(p.{}, {}, Speed::Low)", at(plan, pin), level(is_high)),
        Family::Nrf { .. } => format!("Output::new(p.{}, {}, OutputDrive::Standard)", at(plan, pin), level(is_high)),
        _ => format!("Output::new(p.{}, {}, OutputConfig::default())", at(plan, pin), level(is_high)),
    };
    let input = |pin: Pin, own: Pull| match family {
        Family::Esp(_) => format!("Input::new(p.{}, InputConfig::default().with_pull({}))", at(plan, pin), pull(own)),
        _ => format!("Input::new(p.{}, {})", at(plan, pin), pull(own)),
    };
    p.line("/// Gets every pin and bus ready. This works only once.");
    p.block("pub fn new() -> Board", |p| {
        begin(p, plan);
        for k in units(plan) {
            match family {
                Family::Rp { .. } => p.line("let adc = adc::Adc::new_blocking(p.ADC, adc::Config::default());"),
                Family::Stm32 => {
                    let more = match (plan.brain.chip.get(5..7).unwrap_or(""), ends(&plan.brain.chip, k)) {
                        ("G4", _) => ", Default::default()",
                        ("F1", _) | (_, None) => "",
                        _ => ", Irqs",
                    };
                    p.line(format!("let adc{k} = Adc::new(p.ADC{k}{more});"));
                }
                Family::Esp(_) => p.line(format!("let mut config{k} = AdcConfig::new();")),
                _ => {}
            }
        }
        if let Family::Esp(kind) = family {
            for (u, unit, ..) in voltages(plan) {
                p.line(format!(
                    "let {} = config{unit}.enable_pin_with_cal::<_, {}<_>>(p.{}, Attenuation::_11dB).unwrap();",
                    field(plan, u), calibration(kind), at(plan, u.pin)
                ));
            }
            for k in units(plan) {
                p.line(format!("let adc{k} = Adc::new(p.ADC{k}, config{k}).unwrap();"));
            }
        }
        if matches!(family, Family::Nrf { .. }) && voltages(plan).next().is_some() {
            let all: Vec<String> = voltages(plan).map(|v| format!("saadc::ChannelConfig::single_ended(p.{})", at(plan, v.0.pin))).collect();
            p.line(format!("let voltages = Saadc::new(p.SAADC, Irqs, saadc::Config::default(), [{}]);", all.join(", ")));
        }
        for (k, u) in plan.uses.iter().enumerate().filter(|(_, u)| matches!(u.job, Job::Pixels { .. })) {
            if family.is_esp() {
                if plan.uses[..k].iter().all(|u| !matches!(u.job, Job::Pixels { .. })) {
                    p.line("static RMT: static_cell::StaticCell<Rmt<'static>> = static_cell::StaticCell::new();");
                    p.line("let rmt = RMT.init(Rmt::new(p.RMT, RmtConfig::default()).unwrap());");
                }
                p.line("// A tenth of a microsecond is the shortest that a colour lamp needs.");
                p.line("let config = TxConfig::default().with_tick_rate(Rate::from_mhz(10));");
                p.line(format!("let {} = rmt.tx_channel(p.RMT_CH0, config).unwrap().with_pin(p.{});", field(plan, u), at(plan, u.pin)));
            }
        }
        for b in &plan.buses {
            open(p, plan, b);
        }
        let helpers = helpers(plan);
        p.line("Board {");
        p.into(|p| {
            for (k, u) in plan.uses.iter().enumerate() {
                let name = field(plan, u);
                let made = match (&u.job, family) {
                    _ if helpers.iter().any(|h| h.0 == k) => {
                        let is_high = helpers.iter().find(|h| h.0 == k).is_some_and(|h| h.1);
                        output(u.pin, is_high)
                    }
                    (Job::Light { is_low }, _) => format!("Light {{ pin: {}, is_low: {is_low} }}", output(u.pin, *is_low)),
                    (Job::Button { is_low, pull }, _) => format!("Button {{ pin: {}, is_low: {is_low} }}", input(u.pin, *pull)),
                    (Job::Output { is_high }, _) => output(u.pin, *is_high),
                    (Job::Input { pull }, _) => input(u.pin, *pull),
                    (Job::Voltage { .. }, Family::Rp { .. }) => format!("adc::Channel::new_pin(p.{}, Pull::None)", at(plan, u.pin)),
                    (Job::Voltage { .. }, Family::Stm32) => format!("p.{}.degrade_adc()", at(plan, u.pin)),
                    (Job::Voltage { .. }, Family::Nrf { .. }) => continue,
                    (Job::Voltage { .. }, _) | (Job::Pixels { .. }, Family::Esp(_)) => {
                        p.line(format!("{name},"));
                        continue;
                    }
                    (Job::Pixels { .. }, _) => output(u.pin, false),
                    (Job::Free, _) => format!("p.{}", at(plan, u.pin)),
                    _ => continue,
                };
                p.line(format!("{name}: {made},"));
            }
            for b in plan.buses.iter().filter(|b| kind(plan, b).is_some()) {
                p.line(format!("{},", bus(plan, b)));
            }
            match family {
                Family::Rp { .. } if !units(plan).is_empty() => p.line("adc,"),
                Family::Stm32 | Family::Esp(_) => units(plan).iter().for_each(|k| p.line(format!("adc{k},"))),
                Family::Nrf { .. } if !units(plan).is_empty() => p.line("voltages,"),
                _ => {}
            }
            p.line(if family.is_esp() { "delay: Delay::new()," } else { "delay: Delay," });
            for u in plan.uses.iter().filter(|u| matches!(u.job, Job::Button { .. })) {
                p.line(format!("was_{}: false,", field(plan, u)));
            }
        });
        p.line("}");
    });
}

/// Starts the chip, and its way to say something.
fn begin(p: &mut Pen, plan: &Plan) {
    match plan.brain.family {
        Family::Rp { .. } => p.line("let p = embassy_rp::init(Default::default());"),
        Family::Nrf { .. } => p.line("let p = embassy_nrf::init(Default::default());"),
        Family::Esp(_) => p.line("let p = esp_hal::init(esp_hal::Config::default());"),
        _ if plan.brain.chip.starts_with("STM32F4") => {
            p.line("// 84 MHz for the core and 48 MHz for USB, which every STM32F4 can do.");
            p.line("let mut config = embassy_stm32::Config::default();");
            p.block("", |p| {
                p.line("use embassy_stm32::rcc::*;");
                let divide = match plan.quartz {
                    Some(q) => {
                        let hz = q.round() as u32;
                        p.line(format!("config.rcc.hse = Some(Hse {{ freq: embassy_stm32::time::Hertz({hz}), mode: HseMode::Oscillator }});"));
                        p.line("config.rcc.pll_src = PllSource::HSE;");
                        (hz / 1_000_000).max(2)
                    }
                    None => {
                        p.line("config.rcc.hsi = true;");
                        p.line("config.rcc.pll_src = PllSource::HSI;");
                        16
                    }
                };
                p.line("config.rcc.pll = Some(Pll {");
                p.into(|p| {
                    p.line(format!("prediv: PllPreDiv::DIV{divide},"));
                    p.line("mul: PllMul::MUL336,");
                    p.line("divp: Some(PllPDiv::DIV4),");
                    p.line("divq: Some(PllQDiv::DIV7),");
                    p.line("divr: None,");
                });
                p.line("});");
                p.line("config.rcc.sys = Sysclk::PLL1_P;");
                p.line("config.rcc.apb1_pre = APBPrescaler::DIV2;");
                p.line("config.rcc.mux.clk48sel = mux::Clk48sel::PLL1_Q;");
            });
            p.line("let p = embassy_stm32::init(config);");
        }
        _ => p.line("let p = embassy_stm32::init(Default::default());"),
    }
    if says_by_usb(plan) {
        let (driver, name) = match plan.brain.family {
            Family::Rp { .. } => ("usb::Driver::new(p.USB, Irqs)", "SWI_IRQ_0"),
            Family::Nrf { .. } => ("usb::Driver::new(p.USBD, Irqs, usb::vbus_detect::HardwareVbusDetect::new(Irqs))", "EGU0_SWI0"),
            _ => {
                p.line("static mut ROOM: [u8; 256] = [0; 256];");
                p.line("let mut config = usb::Config::default();");
                p.line("config.vbus_detection = false;");
                p.line("// This function runs only once, so nobody else has it.");
                p.line("let room = unsafe { &mut *&raw mut ROOM };");
                ("usb::Driver::new_fs(p.USB_OTG_FS, Irqs, p.PA12, p.PA11, room, config)", "SPI3")
            }
        };
        p.line(format!("interrupt::{name}.set_priority(interrupt::Priority::P2);"));
        p.line(format!("let spawner = TALKS.start(interrupt::{name});"));
        p.line(format!("spawner.spawn(talk({driver}).unwrap());"));
    }
    if let Some(b) = plan.console().filter(|_| !plan.brain.family.is_esp()) {
        let Some(tx) = plan.line(b, Line::Tx) else { return };
        let (unit, tx) = (unit(plan, b), at(plan, tx.pin));
        p.line(match plan.brain.family {
            Family::Rp { .. } => format!("let serial = uart::UartTx::new_blocking(p.{unit}, p.{tx}, uart::Config::default());"),
            Family::Stm32 => format!("let serial = usart::UartTx::new_blocking(p.{unit}, p.{tx}, usart::Config::default()).unwrap();"),
            _ => format!("let serial = uarte::UarteTx::new(p.{unit}, Irqs, p.{tx}, uarte::Config::default());"),
        });
        p.line("SERIAL.lock(|s| s.replace(Some(serial)));");
    }
}

/// The mode of SPI that the chips at a bus want.
fn mode(plan: &Plan, b: &Bus) -> u8 {
    plan.devices.iter().filter(|d| plan.bus(d) == b && can_read(plan, d)).find_map(|d| d.part.map(|p| p.mode)).unwrap_or(0)
}

fn open(p: &mut Pen, plan: &Plan, b: &Bus) {
    if kind(plan, b).is_none() {
        return;
    }
    let (name, unit) = (bus(plan, b), unit(plan, b));
    let of = |l| plan.line(b, l).map(|u| format!("p.{}", at(plan, u.pin)));
    match (b.kind, plan.brain.family) {
        (Kind::I2c, family) => {
            let [Some(data), Some(clock)] = [of(Line::Data), of(Line::Clock)] else { return };
            match family {
                Family::Nrf { .. } => {
                    p.line(format!("static ROOM_{unit}: static_cell::ConstStaticCell<[u8; 64]> = static_cell::ConstStaticCell::new([0; 64]);"));
                    p.line(format!("let {name} = Twim::new(p.{unit}, Irqs, {data}, {clock}, twim::Config::default(), ROOM_{unit}.take());"));
                }
                Family::Esp(_) => p.line(format!(
                    "let {name} = i2c::I2c::new(p.{unit}, i2c::Config::default()).unwrap().with_sda({data}).with_scl({clock});"
                )),
                _ => p.line(format!("let {name} = i2c::I2c::new_blocking(p.{unit}, {clock}, {data}, i2c::Config::default());")),
            }
        }
        (Kind::Spi, family) => {
            let mode = mode(plan, b);
            let (polarity, phase) = (mode & 2 != 0, mode & 1 != 0);
            let Some(clock) = of(Line::Clock) else { return };
            let (mosi, miso) = (of(Line::Mosi), of(Line::Miso));
            let both = |second: &str| match (&mosi, &miso) {
                (Some(o), Some(i)) if second == "miso" => ("", format!("{i}, {o}")),
                (Some(o), Some(i)) => ("", format!("{o}, {i}")),
                (Some(o), None) => ("_txonly", o.clone()),
                (None, i) => ("_rxonly", i.clone().unwrap_or_default()),
            };
            match family {
                Family::Rp { .. } | Family::Stm32 => {
                    p.line(format!("let mut config = spi::Config::default();"));
                    if family == Family::Stm32 {
                        p.line("config.frequency = embassy_stm32::time::Hertz(8_000_000);");
                        p.line(format!("config.mode = spi::MODE_{mode};"));
                    } else {
                        p.line("config.frequency = 8_000_000;");
                        if polarity {
                            p.line("config.polarity = spi::Polarity::IdleHigh;");
                        }
                        if phase {
                            p.line("config.phase = spi::Phase::CaptureOnSecondTransition;");
                        }
                    }
                    let (end, pins) = both("mosi");
                    p.line(format!("let {name} = spi::Spi::new_blocking{end}(p.{unit}, {clock}, {pins}, config);"));
                }
                Family::Nrf { .. } => {
                    p.line("let mut config = spim::Config::default();");
                    p.line("config.frequency = spim::Frequency::M8;");
                    p.line(format!("config.mode = spim::MODE_{mode};"));
                    let (end, pins) = both("miso");
                    p.line(format!("let {name} = Spim::new{end}(p.{unit}, Irqs, {clock}, {pins}, config);"));
                }
                _ => {
                    p.line(format!("let config = spi::Config::default().with_frequency(Rate::from_mhz(8)).with_mode(Mode::_{mode});"));
                    let mut made = format!("let {name} = spi::Spi::new(p.{unit}, config).unwrap().with_sck({clock})");
                    mosi.iter().for_each(|m| made += &format!(".with_mosi({m})"));
                    miso.iter().for_each(|m| made += &format!(".with_miso({m})"));
                    p.line(made + ";");
                }
            }
        }
        (_, family) => {
            let [Some(tx), Some(rx)] = [of(Line::Tx), of(Line::Rx)] else { return };
            p.line(match family {
                Family::Rp { .. } => format!("let {name} = uart::Uart::new_blocking(p.{unit}, {tx}, {rx}, uart::Config::default());"),
                Family::Stm32 => format!("let {name} = usart::Uart::new_blocking(p.{unit}, {rx}, {tx}, usart::Config::default()).unwrap();"),
                Family::Nrf { .. } => format!("let {name} = uarte::Uarte::new(p.{unit}, {rx}, {tx}, Irqs, uarte::Config::default());"),
                _ => format!("let {name} = uart::Uart::new(p.{unit}, uart::Config::default()).unwrap().with_tx({tx}).with_rx({rx});"),
            });
        }
    }
}

fn measure(p: &mut Pen, plan: &Plan, u: &Use, place: usize, unit: u8, times: f64) {
    let name = field(plan, u);
    let times = if (times - 1.0).abs() < 1e-9 { String::new() } else { format!(" * {:?}", (times * 1e4).round() / 1e4) };
    let before = if times.is_empty() { "" } else { ", as it is before the resistors on its way" };
    p.line("");
    p.line(format!("/// The voltage at {}{before}.", u.name));
    p.block(format!("pub fn {name}_volts(&mut self) -> f32"), |p| match plan.brain.family {
        Family::Rp { .. } => {
            p.line(format!("let found = self.adc.blocking_read(&mut self.{name}).unwrap_or(0);"));
            p.line(format!("f32::from(found) * {:.1} / 4095.0{times}", plan.volts));
        }
        Family::Stm32 => {
            let (time, most) = sampling(&plan.brain.chip);
            match ends(&plan.brain.chip, unit) {
                Some(_) => p.line(format!("let found = embassy_futures::block_on(self.adc{unit}.read(&mut self.{name}, SampleTime::{time}));")),
                None => p.line(format!("let found = self.adc{unit}.blocking_read(&mut self.{name}, SampleTime::{time});")),
            }
            p.line(format!("f32::from(found) * {:.1} / {most}.0{times}", plan.volts));
        }
        Family::Nrf { .. } => {
            p.line(format!("let mut found = [0; {}];", voltages(plan).count()));
            p.line("embassy_futures::block_on(self.voltages.sample(&mut found));");
            p.line("// It measures against a voltage of its own.");
            p.line(format!("f32::from(found[{place}].max(0)) * 3.6 / 4095.0{times}"));
        }
        _ => {
            p.block("loop", |p| {
                p.line(format!("let Ok(found) = self.adc{unit}.read_oneshot(&mut self.{name}) else {{ continue }};"));
                p.line("// It comes in thousandths of a volt.");
                p.line(format!("return f32::from(found) / 1000.0{times};"));
            });
        }
    });
}

fn pixels(p: &mut Pen, plan: &Plan, u: &Use, count: usize, is_red_first: bool) {
    let name = field(plan, u);
    let colours = if is_red_first { "red, green, blue" } else { "green, red, blue" };
    p.line("");
    p.line(format!("/// Every colour lamp at {} gets these colours, each from 0 to 255.", u.name));
    p.block(format!("pub fn set_{name}(&mut self, red: u8, green: u8, blue: u8)"), |p| {
        p.line(format!("let colours = [{colours}];"));
        if plan.brain.family.is_esp() {
            p.line("let (high, low) = (Level::High, Level::Low);");
            p.line(format!("let mut bits = [PulseCode::end_marker(); {}];", count * 24 + 1));
            p.block(format!("for (k, bit) in bits[..{}].iter_mut().enumerate()", count * 24), |p| {
                p.line("let is_one = colours[k / 8 % 3] & (0x80 >> (k % 8)) != 0;");
                p.line("let (on, off) = if is_one { (8, 4) } else { (4, 8) };");
                p.line("*bit = PulseCode::new(high, on, low, off);");
            });
            p.line(format!("_ = self.{name}.transmit(&bits);"));
            return;
        }
        let speed = speed(plan).unwrap_or(16);
        // Two or three things have to be done around each wait.
        let (short, long) = (speed * 2 / 5 - 8, speed * 4 / 5 - 8);
        p.line("// Nothing may come in between, as the lamps go by the time alone.");
        p.block("cortex_m::interrupt::free(|_|", |p| {
            p.block(format!("for k in 0..{}", count * 24), |p| {
                p.line("let is_one = colours[k / 8 % 3] & (0x80 >> (k % 8)) != 0;");
                p.line(format!("let (on, off) = if is_one {{ ({long}, {short}) }} else {{ ({short}, {long}) }};"));
                p.line(format!("self.{name}.set_high();"));
                p.line("cortex_m::asm::delay(on);");
                p.line(format!("self.{name}.set_low();"));
                p.line("cortex_m::asm::delay(off);");
            });
        });
        p.text.truncate(p.text.len() - 1);
        p.text.push_str(");\n");
        p.line("self.delay.delay_us(100);");
    });
}

fn small(d: &Device) -> String {
    crate::pen::small(d)
}

fn read(p: &mut Pen, plan: &Plan, d: &Device) {
    let Some(part) = d.part else { return };
    let bus = format!("self.{}", bus(plan, plan.bus(d)));
    let there = d.address.map_or(String::new(), |a| format!(" at 0x{a:02X}"));
    let count = values(part).len();
    p.line("");
    p.line(format!("/// {}{there}: {}. Nothing if it doesn't answer.", d.value, list(part)));
    p.block(format!("pub fn read_{}(&mut self) -> Option<[f64; {count}]>", small(d)), |p| {
        let select = d.select.map(|k| format!("self.{}", field(plan, &plan.uses[k]))).unwrap_or_default();
        steps(p, part, d.address, &bus, &select);
    });
}

fn steps(p: &mut Pen, part: &Part, address: Option<u8>, bus: &str, select: &str) {
    let bits = part.over_spi.unwrap_or(0);
    let at = address.map(|a| format!("0x{a:02X}"));
    let mut shown = Vec::new();
    for step in &part.steps {
        match (step, &at) {
            (Step::Send(b), Some(a)) => p.line(format!("write(&mut {bus}, {a}, &[{}])?;", hex(b))),
            (Step::Send(b), None) => {
                let all = [&[b[0] & !bits], &b[1..]].concat();
                p.line(format!("swap(&mut {bus}, &mut {select}, [{}])?;", hex(&all)));
            }
            (Step::Wait(ms), _) => p.line(format!("self.delay.delay_ms({ms});")),
            (Step::Get { register, count, name }, Some(a)) => {
                p.line(format!("let mut {name} = [0; {count}];"));
                p.line(format!("read_at(&mut {bus}, {a}, 0x{register:02X}, &mut {name})?;"));
            }
            (Step::Get { register, count, name }, None) => {
                let mut all = vec![0; count + 1];
                all[0] = register | bits;
                p.line(format!("let {name} = swap(&mut {bus}, &mut {select}, [{}])?;", hex(&all)));
                p.line(format!("let {name} = &{name}[1..];"));
            }
            (Step::Take { count, name }, Some(a)) => {
                p.line(format!("let mut {name} = [0; {count}];"));
                p.line(format!("read(&mut {bus}, {a}, &mut {name})?;"));
            }
            (Step::Take { .. }, None) => {}
            (Step::Swap { bytes, name }, _) => p.line(format!("let {name} = swap(&mut {bus}, &mut {select}, [{}])?;", hex(bytes))),
            (Step::Let(name, f), _) => p.line(format!("let {name} = {};", f.write(Language::Rust))),
            (Step::Show { value, .. }, _) => shown.push(value.write(Language::Rust)),
        }
    }
    p.line(format!("Some([{}])", shown.join(", ")));
}

fn draw(p: &mut Pen, plan: &Plan, d: &Device, display: &Display, size: [usize; 2]) {
    let (own, bus) = (small(d), format!("self.{}", bus(plan, plan.bus(d))));
    let [width, height] = size;
    let address = d.address.filter(|_| plan.bus(d).kind == Kind::I2c);
    let place = |k: Option<usize>| k.map(|k| format!("self.{}", field(plan, &plan.uses[k])));
    for (word, first, level) in [("command", 0x00, "low"), ("data", 0x40, "high")] {
        p.line("");
        p.block(format!("pub fn {word}_{own}(&mut self, bytes: &[u8]) -> Option<()>"), |p| match address {
            Some(a) => {
                p.line("// Not every chip can send more at once.");
                p.block("for part in bytes.chunks(16)", |p| {
                    p.line(format!("let mut all = [0x{first:02X}; 17];"));
                    p.line("all[1..=part.len()].copy_from_slice(part);");
                    p.line(format!("write(&mut {bus}, 0x{a:02X}, &all[..=part.len()])?;"));
                });
                p.line("Some(())");
            }
            None => {
                place(d.which).iter().for_each(|w| p.line(format!("{w}.set_{level}();")));
                place(d.select).iter().for_each(|s| p.line(format!("{s}.set_low();")));
                p.line(format!("let done = send(&mut {bus}, bytes);"));
                place(d.select).iter().for_each(|s| p.line(format!("{s}.set_high();")));
                p.line("done");
            }
        });
    }
    p.line("");
    p.line(format!("/// Switches the display {} on, {width} x {height} dots. Nothing if it doesn't answer.", d.value));
    p.block(format!("pub fn start_{own}(&mut self) -> Option<()>"), |p| {
        if let Some(r) = place(d.reset) {
            p.line(format!("{r}.set_low();"));
            p.line("self.delay.delay_ms(10);");
            p.line(format!("{r}.set_high();"));
            p.line("self.delay.delay_ms(120);");
        }
        match display {
            Display::Mono { start: own_start, .. } => p.line(format!("self.command_{own}(&[{}])", hex(&start(own_start, height)))),
            Display::Colour { start, .. } => {
                for (command, data, wait) in start {
                    p.line(format!("self.command_{own}(&[0x{command:02X}])?;"));
                    if !data.is_empty() {
                        p.line(format!("self.data_{own}(&[{}])?;", hex(data)));
                    }
                    if *wait > 0 {
                        p.line(format!("self.delay.delay_ms({wait});"));
                    }
                }
                p.line("Some(())");
            }
        }
    });
    p.line("");
    match display {
        Display::Mono { from, .. } => {
            p.line(format!("/// Shows a row, each byte eight dots from top to bottom. There are {} rows.", height / 8));
            p.block(format!("pub fn show_{own}(&mut self, row: u8, bytes: &[u8; {width}]) -> Option<()>"), |p| {
                p.line(format!("self.command_{own}(&[0xB0 + row, 0x{:02X}, 0x{:02X}, 0xAF])?;", from % 16, 0x10 + from / 16));
                p.line(format!("self.data_{own}(bytes)"));
            });
            p.line("");
            p.block(format!("pub fn try_{own}(&mut self) -> Option<()>"), |p| {
                p.line(format!("self.start_{own}()?;"));
                p.line(format!("let stripes = core::array::from_fn(|x| if x / 8 % 2 == 0 {{ 0xFF }} else {{ 0x00 }});"));
                p.line(format!("(0..{}).try_for_each(|row| self.show_{own}(row, &stripes))", height / 8));
            });
        }
        Display::Colour { size: [w, h], dot: count, .. } => {
            p.line(format!("/// What `data_{own}` gets next are the dots of this place, {count} bytes for each."));
            p.block(format!("pub fn window_{own}(&mut self, x: u16, y: u16, width: u16, height: u16) -> Option<()>"), |p| {
                for (command, first, long) in [("0x2A", "x", "width"), ("0x2B", "y", "height")] {
                    p.line(format!("let ([a, b], [c, d]) = ({first}.to_be_bytes(), ({first} + {long} - 1).to_be_bytes());"));
                    p.line(format!("self.command_{own}(&[{command}])?;"));
                    p.line(format!("self.data_{own}(&[a, b, c, d])?;"));
                }
                p.line(format!("self.command_{own}(&[0x2C])"));
            });
            p.line("");
            p.block(format!("pub fn try_{own}(&mut self) -> Option<()>"), |p| {
                p.line(format!("self.start_{own}()?;"));
                let colours: Vec<String> = COLOURS.iter().map(|c| format!("[{}]", hex(&dot(*c, *count)))).collect();
                p.line(format!("const COLOURS: [[u8; {count}]; 8] = [{}];", colours.join(", ")));
                p.line(format!("let mut line = [0; {}];", w * count));
                p.block(format!("for (x, dot) in line.chunks_exact_mut({count}).enumerate()"), |p| {
                    p.line(format!("dot.copy_from_slice(&COLOURS[x * 8 / {w}]);"));
                });
                p.line(format!("self.window_{own}(0, 0, {w}, {h})?;"));
                p.line(format!("(0..{h}).try_for_each(|_| self.data_{own}(&line))"));
            });
        }
    }
}

fn try_all(p: &mut Pen, plan: &Plan, name: &str) {
    p.line("");
    p.line("/// Tries every part once.");
    p.block("pub fn try_all(&mut self)", |p| {
        p.line(format!("say!(\"{name}: trying every part\");"));
        for u in &plan.uses {
            let (n, f) = (&u.name, field(plan, u));
            match &u.job {
                Job::Light { .. } => {
                    p.line(format!("say!(\"{n}: on\");"));
                    p.line(format!("self.{f}.on();"));
                    p.line("self.delay.delay_ms(300);");
                    p.line(format!("self.{f}.off();"));
                }
                Job::Pixels { .. } => {
                    p.line(format!("say!(\"{n}: red, green, blue\");"));
                    p.block("for [red, green, blue] in [[40, 0, 0], [0, 40, 0], [0, 0, 40], [0, 0, 0]]", |p| {
                        p.line(format!("self.set_{f}(red, green, blue);"));
                        p.line("self.delay.delay_ms(200);");
                    });
                }
                Job::Button { .. } => {
                    p.line(format!("say!(\"{n}: {{}}\", if self.{f}.is_pressed() {{ \"pressed\" }} else {{ \"not pressed\" }});"));
                }
                Job::Input { .. } => p.line(format!("say!(\"{n}: {{}}\", if self.{f}.is_high() {{ \"high\" }} else {{ \"low\" }});")),
                Job::Voltage { .. } => {
                    p.line(format!("let volts = self.{f}_volts();"));
                    p.line(format!("say!(\"{n}: {{volts:.2}} V\");"));
                }
                Job::Output { .. } => p.line(format!("say!(\"{n}: left off, as it {}\");", u.to.split(',').next().unwrap_or(""))),
                Job::Line | Job::Free => {}
            }
        }
        for d in &plan.devices {
            tell(p, plan, d);
        }
        p.line("say!(\"Every part tried\");");
    });
}

fn tell(p: &mut Pen, plan: &Plan, d: &Device) {
    let (own, title) = (small(d), format!("{} {}", d.reference, d.value));
    if can_read(plan, d) {
        let all = d.part.map(values).unwrap_or_default();
        let names: Vec<String> = (0..all.len()).map(|k| format!("v{k}")).collect();
        let text: Vec<String> = all.iter().enumerate().map(|(k, (name, unit, digits))| format!("{name} {{v{k}:.{digits}}} {unit}")).collect();
        p.block(format!("match self.read_{own}()"), |p| {
            p.line(format!("Some([{}]) => say!(\"{title}: {}\"),", names.join(", "), text.join(", ")));
            p.line(format!("None => say!(\"{title}: no answer\"),"));
        });
    } else if screen(plan, d).is_some() {
        p.line(format!("let is_there = self.try_{own}().is_some();"));
        p.line(format!("say!(\"{title}: {{}}\", if is_there {{ \"shows stripes\" }} else {{ \"no answer\" }});"));
    } else if plan.bus(d).kind == Kind::I2c {
        let bus = bus(plan, plan.bus(d));
        match d.address {
            Some(a) => {
                p.line(format!("let is_there = read(&mut self.{bus}, 0x{a:02X}, &mut [0]).is_some();"));
                p.line(format!("say!(\"{title}: {{}}\", if is_there {{ \"answers\" }} else {{ \"no answer\" }});"));
            }
            None => p.block("for a in 8..120", |p| {
                p.block(format!("if read(&mut self.{bus}, a, &mut [0]).is_some()"), |p| {
                    p.line(format!("say!(\"{title}: maybe at 0x{{a:02X}}\");"));
                });
            }),
        }
    } else {
        p.line(format!("say!(\"{title}: not tried, as it isn't known here\");"));
    }
}

fn watch(p: &mut Pen, plan: &Plan) {
    let light = plan.uses.iter().find(|u| matches!(u.job, Job::Light { .. }));
    p.line("");
    p.line("/// Says when a button is pressed, and switches the light with it. Belongs into the loop.");
    p.block("pub fn watch(&mut self)", |p| {
        for u in plan.uses.iter().filter(|u| matches!(u.job, Job::Button { .. })) {
            let (n, f) = (&u.name, field(plan, u));
            p.block(format!("if self.{f}.is_pressed() != self.was_{f}"), |p| {
                p.line(format!("self.was_{f} = !self.was_{f};"));
                p.line(format!("say!(\"{n}: {{}}\", if self.was_{f} {{ \"pressed\" }} else {{ \"let go\" }});"));
                if let Some(l) = light {
                    p.line(format!("self.{}.set(self.was_{f});", field(plan, l)));
                }
            });
        }
    });
}

/// How it says something: over a serial port, USB, or as Espressif does it.
fn talk(p: &mut Pen, plan: &Plan) {
    let family = plan.brain.family;
    p.line("/// Sends a line to the computer: `say!(\"{x} is found\")`.");
    p.line("#[macro_export]");
    p.line("macro_rules! say {");
    p.into(|p| p.line("($($text:tt)*) => { $crate::pins::tell(format_args!($($text)*)) };"));
    p.line("}");
    p.line("pub use say;");
    p.line("");
    if family.is_esp() {
        p.block("pub fn tell(text: Arguments)", |p| p.line("esp_println::println!(\"{text}\");"));
    } else if says_by_usb(plan) {
        let (driver, name) = match family {
            Family::Rp { .. } => ("usb::Driver<'static, peripherals::USB>", "SWI_IRQ_0"),
            Family::Nrf { .. } => ("usb::Driver<'static, usb::vbus_detect::HardwareVbusDetect>", "EGU0_SWI0"),
            _ => ("usb::Driver<'static, peripherals::USB_OTG_FS>", "SPI3"),
        };
        p.line("/// USB is looked after beside everything else, so that the program never has to wait for it.");
        p.line("static TALKS: InterruptExecutor = InterruptExecutor::new();");
        p.line("");
        p.line("#[interrupt]");
        p.block(format!("unsafe fn {name}()"), |p| p.line("unsafe { TALKS.on_interrupt() }"));
        p.line("");
        p.line("#[embassy_executor::task]");
        p.block(format!("async fn talk(driver: {driver})"), |p| {
            p.line("embassy_usb_logger::run!(2048, log::LevelFilter::Info, driver);");
        });
        p.line("");
        p.block("pub fn tell(text: Arguments)", |p| p.line("log::info!(\"{text}\");"));
    } else if plan.console().is_some_and(|b| plan.line(b, Line::Tx).is_some()) {
        let kind = match family {
            Family::Rp { .. } => "uart::UartTx<'static, uart::Blocking>",
            Family::Stm32 => "usart::UartTx<'static, Blocking>",
            _ => "uarte::UarteTx<'static>",
        };
        p.line(format!("static SERIAL: Mutex<CriticalSectionRawMutex, RefCell<Option<{kind}>>> = Mutex::new(RefCell::new(None));"));
        p.line("");
        p.line("struct Sender<'a>(&'a mut Serial);");
        p.line(format!("type Serial = {kind};"));
        p.line("");
        p.block("impl Write for Sender<'_>", |p| {
            p.block("fn write_str(&mut self, text: &str) -> core::fmt::Result", |p| {
                match family {
                    Family::Nrf { .. } => p.line("text.as_bytes().chunks(64).try_for_each(|part| self.0.blocking_write(part)).map_err(|_| core::fmt::Error)"),
                    _ => p.line("self.0.blocking_write(text.as_bytes()).map_err(|_| core::fmt::Error)"),
                }
            });
        });
        p.line("");
        p.block("pub fn tell(text: Arguments)", |p| {
            p.line("// It is taken out meanwhile, so that nothing else has to wait for it.");
            p.line("let Some(mut serial) = SERIAL.lock(|s| s.take()) else { return };");
            p.line("_ = write!(Sender(&mut serial), \"{text}\\r\\n\");");
            p.line("SERIAL.lock(|s| s.replace(Some(serial)));");
        });
    } else {
        p.line("/// Neither a serial port nor USB leads anywhere, so nobody hears it.");
        p.block("pub fn tell(_text: Arguments)", |_| {});
    }
    p.line("");
    p.line("/// Says what went wrong, and stops.");
    p.line("#[panic_handler]");
    p.block("fn panic(what: &core::panic::PanicInfo) -> !", |p| {
        p.line("say!(\"{what}\");");
        p.line("loop {}");
    });
}

/// `src/main.rs`, which is written once.
pub fn main(plan: &Plan, name: &str) -> String {
    let (extra, entry) = match plan.brain.family {
        Family::Esp(_) => ("esp_bootloader_esp_idf::esp_app_desc!();\n\n", "esp_hal::main"),
        _ => ("", "cortex_m_rt::entry"),
    };
    format!(
        "//! The program of {name}. This file is yours: Falkonda writes it once and never again.
//! The pins, and what is connected to them, are in `pins.rs`.
#![no_std]
#![no_main]

mod pins;

use embedded_hal::delay::DelayNs;
use pins::Board;

{extra}#[{entry}]
fn main() -> ! {{
    let mut board = Board::new();
    board.try_all();
    loop {{
        // Your program goes here. Until then, a button switches the light.
        board.watch();
        board.delay.delay_ms(20);
    }}
}}
"
    )
}

/// What the program is built for.
pub fn target(plan: &Plan) -> &'static str {
    match plan.brain.family {
        Family::Rp { is_new: false } => "thumbv6m-none-eabi",
        Family::Rp { .. } => "thumbv8m.main-none-eabihf",
        Family::Nrf { .. } => "thumbv7em-none-eabihf",
        Family::Esp(Esp::First) => "xtensa-esp32-none-elf",
        Family::Esp(Esp::S2) => "xtensa-esp32s2-none-elf",
        Family::Esp(Esp::S3) => "xtensa-esp32s3-none-elf",
        Family::Esp(Esp::C2 | Esp::C3) => "riscv32imc-unknown-none-elf",
        Family::Esp(_) => "riscv32imac-unknown-none-elf",
        _ => match plan.brain.chip.get(5..7).unwrap_or("") {
            "F0" | "G0" | "L0" | "C0" | "U0" => "thumbv6m-none-eabi",
            "F1" | "F2" | "L1" => "thumbv7m-none-eabi",
            "L5" | "U5" | "H5" | "WB" if plan.brain.chip.starts_with("STM32WBA") => "thumbv8m.main-none-eabihf",
            "L5" | "U5" | "H5" => "thumbv8m.main-none-eabihf",
            "WL" => "thumbv7em-none-eabi",
            _ => "thumbv7em-none-eabihf",
        },
    }
}

/// The files around the program, each with its place. They are written once, too.
pub fn around(plan: &Plan, name: &str) -> Vec<(&'static str, String)> {
    let mut p = Pen::default();
    let family = plan.brain.family;
    p.line("[package]");
    p.line(format!("name = \"{}\"", crate_name(name)));
    p.line("version = \"0.1.0\"");
    p.line("edition = \"2024\"");
    p.line("");
    p.line("# It stands alone, also inside of another project.");
    p.line("[workspace]");
    p.line("");
    p.line("[dependencies]");
    p.line("embedded-hal = \"1.0\"");
    let usb = says_by_usb(plan);
    let nfc = plan.uses.iter().any(|u| matches!(u.pin.0, 9 | 10) && u.job != Job::Free);
    match family {
        Family::Esp(kind) => {
            let chip = esp(kind);
            p.line(format!("esp-hal = {{ version = \"1.3\", features = [\"{chip}\", \"unstable\"] }}"));
            p.line(format!("esp-println = {{ version = \"0.19\", features = [\"{chip}\"] }}"));
            p.line(format!("esp-bootloader-esp-idf = {{ version = \"0.7\", features = [\"{chip}\"] }}"));
            p.line("static_cell = \"2\"");
        }
        Family::Rp { is_new } => {
            p.line(format!(
                "embassy-rp = {{ version = \"0.10\", features = [\"{}\", \"time-driver\", \"critical-section-impl\"] }}",
                if is_new { "rp235xa" } else { "rp2040" }
            ));
            p.line("cortex-m = \"0.7\"");
        }
        Family::Stm32 => {
            p.line(format!(
                "embassy-stm32 = {{ version = \"0.6\", features = [\"{}\", {}\"memory-x\", \"time-driver-any\"] }}",
                stm32(&plan.brain.chip),
                banks(&plan.brain.chip).map_or(String::new(), |b| format!("\"{b}\", "))
            ));
            p.line("embassy-futures = \"0.1\"");
            p.line("cortex-m = { version = \"0.7\", features = [\"critical-section-single-core\"] }");
        }
        _ => {
            let is_large = family == Family::Nrf { is_large: true };
            p.line(format!(
                "embassy-nrf = {{ version = \"0.11\", features = [\"{}\", \"time-driver-rtc1\"{}] }}",
                if is_large { "nrf52840" } else { "nrf52832" },
                if nfc { ", \"nfc-pins-as-gpio\"" } else { "" }
            ));
            p.line("embassy-futures = \"0.1\"");
            p.line("static_cell = \"2\"");
            p.line("cortex-m = { version = \"0.7\", features = [\"critical-section-single-core\"] }");
        }
    }
    if !family.is_esp() {
        p.line("cortex-m-rt = \"0.7\"");
        p.line("embassy-time = \"0.5\"");
        p.line("embassy-sync = \"0.8\"");
        if usb {
            p.line("embassy-executor = { version = \"0.10\", features = [\"platform-cortex-m\", \"executor-interrupt\"] }");
            p.line("embassy-usb-logger = \"0.6\"");
            p.line("log = \"0.4\"");
        }
    }
    p.line("");
    p.line("[profile.release]");
    p.line("opt-level = \"s\"");
    p.line("lto = true");
    p.line("codegen-units = 1");
    p.line("");
    p.line("# Without this, a chip this small has no room for the program.");
    p.line("[profile.dev]");
    p.line("opt-level = \"s\"");
    let mut files = vec![("Cargo.toml", p.text)];

    let target = target(plan);
    let mut c = Pen::default();
    c.line("[build]");
    c.line(format!("target = \"{target}\""));
    c.line("");
    c.line(format!("[target.{}]", if target.contains('.') { format!("\"{target}\"") } else { target.to_owned() }));
    let (runner, links): (String, &[&str]) = match family {
        Family::Rp { is_new: false } => ("picotool load -u -v -x -t elf".to_owned(), &["--nmagic", "-Tlink.x", "-Tlink-rp.x"]),
        Family::Rp { .. } => ("picotool load -u -v -x -t elf".to_owned(), &["--nmagic", "-Tlink.x"]),
        Family::Esp(_) if target.starts_with("xtensa") => ("espflash flash --monitor".to_owned(), &["-nostartfiles", "-Tlinkall.x"]),
        Family::Esp(_) => ("espflash flash --monitor".to_owned(), &["-Tlinkall.x"]),
        Family::Stm32 => (format!("probe-rs run --chip {}", stm32(&plan.brain.chip).to_uppercase()), &["--nmagic", "-Tlink.x"]),
        _ => {
            let is_large = family == Family::Nrf { is_large: true };
            (format!("probe-rs run --chip {}", if is_large { "nRF52840_xxAA" } else { "nRF52832_xxAA" }), &["--nmagic", "-Tlink.x"])
        }
    };
    c.line("# What `cargo run` puts it onto the board with.");
    c.line(format!("runner = \"{runner}\""));
    let all: Vec<String> = links.iter().map(|l| format!("\"-C\", \"link-arg={l}\"")).collect();
    c.line(format!("rustflags = [{}]", all.join(", ")));
    if target.starts_with("xtensa") {
        c.line("");
        c.line("# The usual compiler doesn't know this processor. This one does: `cargo install espup`, then `espup install`.");
        c.line("[unstable]");
        c.line("build-std = [\"core\"]");
        files.push(("rust-toolchain.toml", "[toolchain]\nchannel = \"esp\"\n".to_owned()));
    }
    files.push((".cargo/config.toml", c.text));

    let memory = match family {
        Family::Rp { is_new: false } => Some("MEMORY {\n    BOOT2 : ORIGIN = 0x10000000, LENGTH = 0x100\n    FLASH : ORIGIN = 0x10000100, LENGTH = 2048K - 0x100\n    RAM : ORIGIN = 0x20000000, LENGTH = 264K\n}\n"),
        Family::Rp { .. } => Some(RP2350),
        Family::Nrf { is_large: true } => Some("MEMORY {\n    FLASH : ORIGIN = 0x00000000, LENGTH = 1024K\n    RAM : ORIGIN = 0x20000000, LENGTH = 256K\n}\n"),
        Family::Nrf { .. } => Some("MEMORY {\n    FLASH : ORIGIN = 0x00000000, LENGTH = 512K\n    RAM : ORIGIN = 0x20000000, LENGTH = 64K\n}\n"),
        _ => None,
    };
    if let Some(memory) = memory {
        files.push(("memory.x", memory.to_owned()));
        files.push(("build.rs", BUILD.to_owned()));
    }
    files
}

const RP2350: &str = "MEMORY {
    FLASH : ORIGIN = 0x10000000, LENGTH = 2048K
    RAM : ORIGIN = 0x20000000, LENGTH = 512K
}

SECTIONS {
    /* The chip looks for this at the beginning. */
    .start_block : ALIGN(4) {
        __start_block_addr = .;
        KEEP(*(.start_block));
        KEEP(*(.boot_info));
    } > FLASH
} INSERT AFTER .vector_table;

_stext = ADDR(.start_block) + SIZEOF(.start_block);

SECTIONS {
    .end_block : ALIGN(4) {
        __end_block_addr = .;
        KEEP(*(.end_block));
    } > FLASH
} INSERT AFTER .uninit;

PROVIDE(start_to_end = __end_block_addr - __start_block_addr);
PROVIDE(end_to_start = __start_block_addr - __end_block_addr);
";

const BUILD: &str = "//! Puts `memory.x`, which says where flash and memory are, where the linker looks for it.

use std::path::PathBuf;

fn main() {
    let out = PathBuf::from(std::env::var_os(\"OUT_DIR\").unwrap());
    std::fs::copy(\"memory.x\", out.join(\"memory.x\")).unwrap();
    println!(\"cargo:rustc-link-search={}\", out.display());
    println!(\"cargo:rerun-if-changed=memory.x\");
}
";

fn esp(kind: Esp) -> &'static str {
    match kind {
        Esp::First => "esp32",
        Esp::S2 => "esp32s2",
        Esp::S3 => "esp32s3",
        Esp::C2 => "esp32c2",
        Esp::C3 => "esp32c3",
        Esp::C6 => "esp32c6",
        Esp::H2 => "esp32h2",
    }
}

/// A name that a package may have.
fn crate_name(name: &str) -> String {
    let all: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let all = all.trim_matches('-').to_owned();
    if all.starts_with(|c: char| c.is_ascii_alphabetic()) { all } else { format!("board-{all}") }
}

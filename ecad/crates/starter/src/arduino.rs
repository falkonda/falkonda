//! The pins and a first program for Arduino.

use crate::brain::{Esp, Family, Pin};
use crate::formula::Language;
use crate::known::{Display, Part, Step};
use crate::pen::{COLOURS, NOTE, Pen, about, can_read, dot, hex, list, screen, start, values};
use crate::plan::{Bus, Device, Job, Plan, Pull, Use, plain};
use ecad_helper::join::{Bus as Kind, Line};

/// The number or name of a pin as this Arduino counts them.
fn pin(plan: &Plan, u: &Use) -> String {
    let n = u.pin.0;
    match plan.brain.family {
        Family::Stm32 => plan.brain.call(u.pin),
        Family::Atmega328 => match n {
            16..=23 => (n - 16).to_string(),
            0..=5 => (n + 8).to_string(),
            8..=13 => format!("A{}", n - 8),
            _ => format!("A{}", n - 40),
        },
        _ => n.to_string(),
    }
}

/// `U2` for the ends of functions.
fn own(d: &Device) -> String {
    let name = plain(&d.reference).to_lowercase();
    let mut c = name.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// The object for a bus: the first one of its kind is `Wire`, `SPI` or `Serial1`.
fn call(plan: &Plan, b: &Bus) -> String {
    let place = plan.buses.iter().filter(|x| x.kind == b.kind).position(|x| x == b).unwrap_or(0);
    let is_rp = matches!(plan.brain.family, Family::Rp { .. });
    let place = if is_rp && b.which.ends_with('1') { 1 } else if is_rp { 0 } else { place };
    match (b.kind, plan.brain.family) {
        (Kind::I2c, _) if place == 0 => "Wire".to_owned(),
        (Kind::I2c, _) => format!("Wire{place}"),
        (Kind::Spi, _) if place == 0 => "SPI".to_owned(),
        (Kind::Spi, _) => format!("SPI{place}"),
        (_, Family::Stm32) => format!("uart{}", if place == 0 { String::new() } else { (place + 1).to_string() }),
        (_, Family::Atmega328 | Family::Nrf { is_large: false }) => "Serial".to_owned(),
        _ => format!("Serial{}", place + 1),
    }
}

/// `pins.h`
pub fn pins(plan: &Plan, name: &str) -> String {
    let mut p = Pen::default();
    p.line(format!("// {name}: the pins of {} ({}) and what is connected to them.", plan.brain.reference, plan.brain.name));
    p.line(format!("// {}", NOTE[0]));
    p.line(format!("// {} {name}.ino.", NOTE[1]));
    p.line("#pragma once");
    p.line("#include <Arduino.h>");
    if plan.brain.family == (Family::Nrf { is_large: true }) {
        p.line("#include <Adafruit_TinyUSB.h>");
    }
    let has = |kind| plan.buses.iter().any(|b| b.kind == kind);
    if has(Kind::I2c) {
        p.line("#include <Wire.h>");
    }
    if has(Kind::Spi) {
        p.line("#include <SPI.h>");
    }
    let has_pixels = plan.uses.iter().any(|u| matches!(u.job, Job::Pixels { .. }));
    if has_pixels && !plan.brain.family.is_esp() {
        p.line("#include <Adafruit_NeoPixel.h>");
    }
    p.text.push_str(KINDS);
    p.line(format!("inline float voltsAt(int pin) {{ return {}; }}", match plan.brain.family {
        Family::Esp(_) => "analogReadMilliVolts(pin) / 1000.0".to_owned(),
        Family::Atmega328 => format!("analogRead(pin) * {:.1} / 1023", plan.volts),
        // They measure against a voltage of their own.
        Family::Nrf { .. } => "analogRead(pin) * 3.6 / 4095".to_owned(),
        _ => format!("analogRead(pin) * {:.1} / 4095", plan.volts),
    }));
    p.line("");
    p.line("// A voltage, as it is before the resistors on its way.");
    p.block("struct Voltage", |p| {
        p.line("int pin;");
        p.line("float times;");
        p.line("float volts() const { return voltsAt(pin) * times; }");
    });
    p.text.truncate(p.text.len() - 1);
    p.line(";");
    p.line("");
    // The usual names of Arduino are for its own boards.
    for u in &plan.uses {
        p.line(format!("#undef {}", u.name));
    }
    p.line("");
    p.block("namespace pins", |p| {
        for u in &plan.uses {
            let (n, name) = (pin(plan, u), &u.name);
            let made = match &u.job {
                Job::Light { is_low } => format!("constexpr Light {name}{{{n}, {is_low}}};"),
                Job::Button { is_low, .. } => format!("constexpr Button {name}{{{n}, {is_low}}};"),
                Job::Voltage { times, .. } => format!("constexpr Voltage {name}{{{n}, {:?}}};", (times * 1e4).round() / 1e4),
                Job::Pixels { .. } if !plan.brain.family.is_esp() => format!("constexpr int {name}_PIN = {n};"),
                _ => format!("constexpr int {name} = {n};"),
            };
            p.line(format!("{made}  // {}", about(plan, u)));
        }
    });
    p.line("");
    objects(&mut p, plan);
    begin(&mut p, plan);
    if plan.devices.iter().any(|d| can_read(plan, d)) {
        p.text.push_str(NUMBERS);
    }
    for b in plan.buses.iter().filter(|b| b.kind == Kind::I2c) {
        i2c(&mut p, plan, b);
    }
    for d in &plan.devices {
        if can_read(plan, d) {
            read(&mut p, plan, d);
        } else if let Some((display, size)) = screen(plan, d) {
            draw(&mut p, plan, d, display, size);
        }
    }
    try_all(&mut p, plan, name);
    watch(&mut p, plan);
    p.text
}

const KINDS: &str = "
// A lamp. Some shine while their pin is low.
struct Light {
    int pin;
    bool isLow;
    void set(bool isOn) const { digitalWrite(pin, isOn != isLow ? HIGH : LOW); }
    void on() const { set(true); }
    void off() const { set(false); }
};

// A button or switch, with the level that it gives while it is pressed.
struct Button {
    int pin;
    bool isLow;
    bool isPressed() const { return (digitalRead(pin) == LOW) == isLow; }
};

";

const NUMBERS: &str = "// Numbers from bytes. Those with an l have their lowest byte first.
inline double u8(const uint8_t *b, int k) { return b[k]; }
inline double s8(const uint8_t *b, int k) { return (int8_t)b[k]; }
inline double u16(const uint8_t *b, int k) { return (uint16_t)(b[k] << 8 | b[k + 1]); }
inline double s16(const uint8_t *b, int k) { return (int16_t)(b[k] << 8 | b[k + 1]); }
inline double l16(const uint8_t *b, int k) { return (uint16_t)(b[k + 1] << 8 | b[k]); }
inline double sl16(const uint8_t *b, int k) { return (int16_t)(b[k + 1] << 8 | b[k]); }
inline double u24(const uint8_t *b, int k) { return (uint32_t)b[k] << 16 | (uint32_t)b[k + 1] << 8 | b[k + 2]; }

";

fn place(plan: &Plan, k: Option<usize>) -> Option<String> {
    k.map(|k| format!("pins::{}", plan.uses[k].name))
}

fn line(plan: &Plan, b: &Bus, l: Line) -> Option<String> {
    plan.line(b, l).map(|u| format!("pins::{}", u.name))
}

/// What Arduino hasn't made by itself.
fn objects(p: &mut Pen, plan: &Plan) {
    for b in &plan.buses {
        let name = call(plan, b);
        match (b.kind, plan.brain.family) {
            (Kind::Uart, Family::Stm32) => {
                let of = |l| line(plan, b, l).unwrap_or("NC".to_owned());
                p.line("#if STM32_CORE_VERSION_MAJOR >= 3");
                p.line(format!("inline Uart {name}({}, {});", of(Line::Rx), of(Line::Tx)));
                p.line("#else");
                p.line(format!("inline HardwareSerial {name}({}, {});", of(Line::Rx), of(Line::Tx)));
                p.line("#endif");
            }
            (Kind::I2c, Family::Stm32) if name != "Wire" => p.line(format!("inline TwoWire {name};")),
            (Kind::Spi, Family::Stm32) if name != "SPI" => p.line(format!("inline SPIClass {name};")),
            (Kind::Spi, Family::Esp(_)) if name != "SPI" => p.line(format!("inline SPIClass {name}(HSPI);")),
            _ => {}
        }
    }
    for u in &plan.uses {
        if let Job::Pixels { count, is_red_first } = u.job {
            match plan.brain.family.is_esp() {
                true => {
                    let colours = if is_red_first { "r, g, b" } else { "g, r, b" };
                    p.line(format!("// Every colour lamp at {} gets these colours, each from 0 to 255.", u.name));
                    p.block(format!("inline void set{}(uint8_t r, uint8_t g, uint8_t b)", camel(&u.name)), |p| {
                        p.line(format!("rmt_data_t bits[{}];", count * 24));
                        p.line(format!("const uint8_t colours[] = {{{colours}}};"));
                        p.block(format!("for (int k = 0; k < {}; k++)", count * 24), |p| {
                            p.line("bool isOne = colours[k / 8 % 3] & (0x80 >> k % 8);");
                            p.line("bits[k].level0 = 1;");
                            p.line("bits[k].duration0 = isOne ? 8 : 4;  // tenths of a microsecond");
                            p.line("bits[k].level1 = 0;");
                            p.line("bits[k].duration1 = isOne ? 4 : 8;");
                        });
                        p.line(format!("static bool isReady = rmtInit(pins::{}, RMT_TX_MODE, RMT_MEM_NUM_BLOCKS_1, 10000000);", u.name));
                        p.line(format!("if (isReady) rmtWrite(pins::{}, bits, {}, RMT_WAIT_FOR_EVER);", u.name, count * 24));
                    });
                }
                false => {
                    let order = if is_red_first { "NEO_RGB" } else { "NEO_GRB" };
                    p.line(format!("inline Adafruit_NeoPixel pixels{}({count}, pins::{}_PIN, {order} + NEO_KHZ800);", camel(&u.name), u.name));
                    p.block(format!("inline void set{}(uint8_t r, uint8_t g, uint8_t b)", camel(&u.name)), |p| {
                        let own = format!("pixels{}", camel(&u.name));
                        p.line(format!("{own}.fill({own}.Color(r, g, b));"));
                        p.line(format!("{own}.show();"));
                    });
                }
            }
            p.line("");
        }
    }
}

/// `LedRed` of `LED_RED`
fn camel(name: &str) -> String {
    name.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| f.to_string() + &c.as_str().to_lowercase())
        })
        .collect()
}

/// Whether messages go over USB, or the port that this Arduino calls `Serial`.
fn has_serial(plan: &Plan) -> bool {
    match plan.brain.family {
        Family::Stm32 => plan.console().is_none(),
        _ => true,
    }
}

fn consoles(plan: &Plan) -> Vec<String> {
    let own = plan.console().filter(|b| !plan.brain.family.is_esp() && call(plan, b) != "Serial");
    has_serial(plan).then(|| "Serial".to_owned()).into_iter().chain(own.map(|b| call(plan, b))).collect()
}

/// A pin with nothing on it, for a chip that wants one.
fn spare(plan: &Plan) -> u16 {
    [22, 24, 32, 33, 34, 35, 36].into_iter().find(|n| plan.uses.iter().all(|u| u.pin != Pin(*n))).unwrap_or(24)
}

fn begin(p: &mut Pen, plan: &Plan) {
    let consoles = consoles(plan);
    p.line("// Sends a line to the computer.");
    p.block("inline void say(const String &text)", |p| consoles.iter().for_each(|c| p.line(format!("{c}.println(text);"))));
    p.line("");
    p.line("// Gets every pin and bus ready. Belongs into setup().");
    p.block("inline void beginPins()", |p| {
        for u in &plan.uses {
            let n = format!("pins::{}", u.name);
            let mode = |pull: Pull| match pull {
                Pull::None => "INPUT",
                Pull::Up => "INPUT_PULLUP",
                Pull::Down => "INPUT_PULLDOWN",
            };
            match u.job {
                Job::Light { .. } => {
                    // Before it is an output, so that it doesn't flash.
                    p.line(format!("{n}.off();"));
                    p.line(format!("pinMode({n}.pin, OUTPUT);"));
                    p.line(format!("{n}.off();"));
                }
                Job::Button { pull, .. } => p.line(format!("pinMode({n}.pin, {});", mode(pull))),
                Job::Input { pull } => p.line(format!("pinMode({n}, {});", mode(pull))),
                Job::Output { is_high } => {
                    p.line(format!("pinMode({n}, OUTPUT);"));
                    p.line(format!("digitalWrite({n}, {});", if is_high { "HIGH" } else { "LOW" }));
                }
                Job::Pixels { .. } if !plan.brain.family.is_esp() => p.line(format!("pixels{}.begin();", camel(&u.name))),
                _ => {}
            }
        }
        let has_analog = plan.uses.iter().any(|u| matches!(u.job, Job::Voltage { .. }));
        if has_analog && plan.brain.family != Family::Atmega328 {
            p.line("analogReadResolution(12);");
        }
        for b in &plan.buses {
            let name = call(plan, b);
            let of = |l| line(plan, b, l);
            let each = |p: &mut Pen, all: &[(&str, Line)]| {
                for (word, l) in all {
                    of(*l).iter().for_each(|n| p.line(format!("{name}.{word}({n});")));
                }
            };
            match (b.kind, plan.brain.family) {
                (Kind::I2c, family) => {
                    let [Some(data), Some(clock)] = [of(Line::Data), of(Line::Clock)] else { continue };
                    match family {
                        Family::Rp { .. } | Family::Stm32 => each(p, &[("setSDA", Line::Data), ("setSCL", Line::Clock)]),
                        Family::Nrf { .. } => p.line(format!("{name}.setPins({data}, {clock});")),
                        _ => {}
                    }
                    match family {
                        Family::Esp(_) => p.line(format!("{name}.begin({data}, {clock});")),
                        _ => p.line(format!("{name}.begin();")),
                    }
                }
                (Kind::Spi, family) => {
                    match family {
                        Family::Rp { .. } => each(p, &[("setSCK", Line::Clock), ("setTX", Line::Mosi), ("setRX", Line::Miso)]),
                        Family::Stm32 => {
                            each(p, &[("setSCLK", Line::Clock), ("setMOSI", Line::Mosi), ("setMISO", Line::Miso)]);
                            // It does nothing at all without both of them.
                            let taken: Vec<Pin> = plan.uses.iter().filter(|u| u.job != Job::Free).map(|u| u.pin).collect();
                            for (word, l) in [("setMOSI", Line::Mosi), ("setMISO", Line::Miso)].into_iter().filter(|x| of(x.1).is_none()) {
                                match plan.brain.spare(&b.which, Kind::Spi, l, &taken) {
                                    Some(n) => p.line(format!("{name}.{word}({});  // has nothing on it, but Arduino needs one", plan.brain.call(n))),
                                    None => p.line(format!("#error \"Arduino needs {name}.{word}() of {}, and no pin is left for it.\"", b.which)),
                                }
                            }
                        }
                        Family::Nrf { .. } => {
                            let or = |l| of(l).unwrap_or_else(|| spare(plan).to_string());
                            p.line(format!("{name}.setPins({}, {}, {});", or(Line::Miso), or(Line::Clock), or(Line::Mosi)));
                        }
                        _ => {}
                    }
                    let or = |l| of(l).unwrap_or("-1".to_owned());
                    match family {
                        Family::Esp(_) => p.line(format!("{name}.begin({}, {}, {}, -1);", or(Line::Clock), or(Line::Miso), or(Line::Mosi))),
                        _ => p.line(format!("{name}.begin();")),
                    }
                }
                (Kind::Uart, family) if !consoles.contains(&"Serial".to_owned()) || name != "Serial" => {
                    let or = |l| of(l).unwrap_or("-1".to_owned());
                    match family {
                        Family::Rp { .. } => each(p, &[("setTX", Line::Tx), ("setRX", Line::Rx)]),
                        Family::Nrf { .. } => p.line(format!("{name}.setPins({}, {});", or(Line::Rx), or(Line::Tx))),
                        _ => {}
                    }
                    // What goes out over the usual port already needs no second one.
                    match family {
                        Family::Esp(_) if plan.console() == Some(b) => {}
                        Family::Esp(_) => p.line(format!("{name}.begin(115200, SERIAL_8N1, {}, {});", or(Line::Rx), or(Line::Tx))),
                        _ => p.line(format!("{name}.begin(115200);")),
                    }
                }
                _ => {}
            }
        }
        for d in &plan.devices {
            for (k, level) in [(d.select, "HIGH"), (d.which, "LOW"), (d.reset, "HIGH"), (d.light, "HIGH")] {
                if let Some(n) = place(plan, k) {
                    p.line(format!("pinMode({n}, OUTPUT);"));
                    p.line(format!("digitalWrite({n}, {level});"));
                }
            }
        }
        if has_serial(plan) {
            let is_small = plan.brain.family == Family::Nrf { is_large: false };
            let console = plan.console().filter(|_| plan.brain.family.is_esp() || is_small);
            match console.and_then(|b| Some((line(plan, b, Line::Rx)?, line(plan, b, Line::Tx)?))) {
                Some((rx, tx)) if is_small => {
                    p.line(format!("Serial.setPins({rx}, {tx});"));
                    p.line("Serial.begin(115200);");
                }
                Some((rx, tx)) if !plan.has_usb => p.line(format!("Serial.begin(115200, SERIAL_8N1, {rx}, {tx});")),
                _ => p.line("Serial.begin(115200);"),
            }
        }
        p.line("delay(200);");
    });
    p.line("");
}

fn i2c(p: &mut Pen, plan: &Plan, b: &Bus) {
    let bus = call(plan, b);
    p.line("// Writes bytes to a chip on I2C, and says whether it took them.");
    p.block(format!("inline bool writeTo{bus}(int address, const uint8_t *bytes, int count, bool isEnd = true)"), |p| {
        p.line(format!("{bus}.beginTransmission(address);"));
        p.line(format!("{bus}.write(bytes, count);"));
        p.line(format!("return {bus}.endTransmission(isEnd) == 0;"));
    });
    p.line("");
    p.line("// Reads bytes from it, and says whether all came.");
    p.block(format!("inline bool readFrom{bus}(int address, uint8_t *bytes, int count)"), |p| {
        p.line(format!("if ({bus}.requestFrom(address, count) != count) return false;"));
        p.line(format!("for (int k = 0; k < count; k++) bytes[k] = {bus}.read();"));
        p.line("return true;");
    });
    p.line("");
}

fn count(part: &Part) -> usize {
    values(part).len()
}

const SPEED: &str = "SPISettings(8000000, MSBFIRST, SPI_MODE";

fn read(p: &mut Pen, plan: &Plan, d: &Device) {
    let Some(part) = d.part else { return };
    let (own, bus) = (own(d), call(plan, plan.bus(d)));
    let at = d.address.map(|a| format!("0x{a:02X}"));
    let bits = part.over_spi.unwrap_or(0);
    let swap = |p: &mut Pen, name: &str, out: &[u8], skip: usize| {
        let count = out.len();
        p.line(format!("uint8_t {name}_[] = {{{}}};", hex(out)));
        let select = place(plan, d.select).unwrap_or_default();
        p.line(format!("digitalWrite({select}, LOW);"));
        p.line(format!("for (int k = 0; k < {count}; k++) {name}_[k] = {bus}.transfer({name}_[k]);"));
        p.line(format!("digitalWrite({select}, HIGH);"));
        p.line(format!("const uint8_t *{name} = {name}_{};", if skip > 0 { " + 1" } else { "" }));
    };
    let there = at.as_ref().map_or(String::new(), |a| format!(" at {a}"));
    p.line(format!("// {}{there}: {}. Says whether it answers.", d.value, list(part)));
    p.block(format!("inline bool read{own}(double (&found)[{}])", count(part)), |p| {
        if at.is_none() {
            p.line(format!("{bus}.beginTransaction({SPEED}{}));", part.mode));
        }
        let mut shown = 0;
        for (k, step) in part.steps.iter().enumerate() {
            match (step, &at) {
                (Step::Send(b), Some(a)) => {
                    p.line(format!("const uint8_t send{k}[] = {{{}}};", hex(b)));
                    p.line(format!("if (!writeTo{bus}({a}, send{k}, {})) return false;", b.len()));
                }
                (Step::Send(b), None) => {
                    swap(p, &format!("send{k}"), &[&[b[0] & !bits], &b[1..]].concat(), 0);
                    p.line(format!("(void)send{k};"));
                }
                (Step::Wait(ms), _) => p.line(format!("delay({ms});")),
                (Step::Get { register, count, name }, Some(a)) => {
                    p.line(format!("const uint8_t from{k} = 0x{register:02X};"));
                    p.line(format!("uint8_t {name}[{count}];"));
                    p.line(format!("if (!writeTo{bus}({a}, &from{k}, 1, false) || !readFrom{bus}({a}, {name}, {count})) return false;"));
                }
                (Step::Get { register, count, name }, None) => {
                    let mut all = vec![0; count + 1];
                    all[0] = register | bits;
                    swap(p, name, &all, 1);
                }
                (Step::Take { count, name }, Some(a)) => {
                    p.line(format!("uint8_t {name}[{count}];"));
                    p.line(format!("if (!readFrom{bus}({a}, {name}, {count})) return false;"));
                }
                (Step::Take { .. }, None) => {}
                (Step::Swap { bytes, name }, _) => swap(p, name, bytes, 0),
                (Step::Let(name, f), _) => p.line(format!("double {name} = {};", f.write(Language::Arduino))),
                (Step::Show { value, .. }, _) => {
                    p.line(format!("found[{shown}] = {};", value.write(Language::Arduino)));
                    shown += 1;
                }
            }
        }
        if at.is_none() {
            p.line(format!("{bus}.endTransaction();"));
        }
        p.line("return true;");
    });
    p.line("");
}

fn draw(p: &mut Pen, plan: &Plan, d: &Device, display: &Display, size: [usize; 2]) {
    let (own, bus) = (own(d), call(plan, plan.bus(d)));
    let [width, height] = size;
    let address = d.address.filter(|_| plan.bus(d).kind == Kind::I2c);
    let which = place(plan, d.which).unwrap_or_default();
    let select = place(plan, d.select);
    for (word, first, level) in [("command", 0x00, "LOW"), ("data", 0x40, "HIGH")] {
        p.block(format!("inline bool {word}{own}(const uint8_t *bytes, int count)"), |p| match address {
            Some(a) => {
                p.line("// Not every chip can send more at once.");
                p.block("for (int k = 0; k < count; k += 16)", |p| {
                    p.line(format!("{bus}.beginTransmission(0x{a:02X});"));
                    p.line(format!("{bus}.write((uint8_t)0x{first:02X});"));
                    p.line(format!("{bus}.write(bytes + k, min(16, count - k));"));
                    p.line(format!("if ({bus}.endTransmission() != 0) return false;"));
                });
                p.line("return true;");
            }
            None => {
                p.line(format!("{bus}.beginTransaction({SPEED}0));"));
                p.line(format!("digitalWrite({which}, {level});"));
                select.iter().for_each(|s| p.line(format!("digitalWrite({s}, LOW);")));
                p.line(format!("for (int k = 0; k < count; k++) {bus}.transfer(bytes[k]);"));
                select.iter().for_each(|s| p.line(format!("digitalWrite({s}, HIGH);")));
                p.line(format!("{bus}.endTransaction();"));
                p.line("return true;");
            }
        });
        p.line("");
    }
    p.line(format!("// Switches the display {} on, {width} x {height} dots. Says whether it answers.", d.value));
    p.block(format!("inline bool start{own}()"), |p| {
        if let Some(r) = place(plan, d.reset) {
            p.line(format!("digitalWrite({r}, LOW);"));
            p.line("delay(10);");
            p.line(format!("digitalWrite({r}, HIGH);"));
            p.line("delay(120);");
        }
        match display {
            Display::Mono { start: own_start, .. } => {
                let all = start(own_start, height);
                p.line(format!("const uint8_t start[] = {{{}}};", hex(&all)));
                p.line(format!("return command{own}(start, {});", all.len()));
            }
            Display::Colour { start, .. } => {
                p.line("uint8_t bytes[4];");
                for (command, data, wait) in start {
                    p.line(format!("bytes[0] = 0x{command:02X};"));
                    p.line(format!("command{own}(bytes, 1);"));
                    if !data.is_empty() {
                        data.iter().enumerate().for_each(|(k, b)| p.line(format!("bytes[{k}] = 0x{b:02X};")));
                        p.line(format!("data{own}(bytes, {});", data.len()));
                    }
                    if *wait > 0 {
                        p.line(format!("delay({wait});"));
                    }
                }
                p.line("return true;");
            }
        }
    });
    p.line("");
    match display {
        Display::Mono { from, .. } => {
            p.line(format!("// Shows a row of {width} bytes, each of them eight dots from top to bottom. There are {} rows.", height / 8));
            p.block(format!("inline bool show{own}(int row, const uint8_t *bytes)"), |p| {
                p.line(format!("const uint8_t to[] = {{(uint8_t)(0xB0 + row), 0x{:02X}, 0x{:02X}, 0xAF}};", from % 16, 0x10 + from / 16));
                p.line(format!("return command{own}(to, 4) && data{own}(bytes, {width});"));
            });
            p.line("");
            p.block(format!("inline bool try{own}()"), |p| {
                p.line(format!("if (!start{own}()) return false;"));
                p.line(format!("uint8_t stripes[{width}];"));
                p.line(format!("for (int x = 0; x < {width}; x++) stripes[x] = x / 8 % 2 ? 0x00 : 0xFF;"));
                p.block(format!("for (int row = 0; row < {}; row++)", height / 8), |p| {
                    p.line(format!("if (!show{own}(row, stripes)) return false;"));
                });
                p.line("return true;");
            });
        }
        Display::Colour { size: [w, h], dot: count, .. } => {
            p.line(format!("// What data{own} gets next are the dots of this place, {count} bytes for each."));
            p.block(format!("inline void window{own}(int x, int y, int width, int height)"), |p| {
                p.line("int x2 = x + width - 1, y2 = y + height - 1;");
                p.line("const uint8_t commands[] = {0x2A, 0x2B, 0x2C};");
                p.line("const uint8_t columns[] = {(uint8_t)(x >> 8), (uint8_t)x, (uint8_t)(x2 >> 8), (uint8_t)x2};");
                p.line("const uint8_t rows[] = {(uint8_t)(y >> 8), (uint8_t)y, (uint8_t)(y2 >> 8), (uint8_t)y2};");
                p.line(format!("command{own}(commands, 1);"));
                p.line(format!("data{own}(columns, 4);"));
                p.line(format!("command{own}(commands + 1, 1);"));
                p.line(format!("data{own}(rows, 4);"));
                p.line(format!("command{own}(commands + 2, 1);"));
            });
            p.line("");
            p.block(format!("inline bool try{own}()"), |p| {
                p.line(format!("start{own}();"));
                let colours: Vec<String> = COLOURS.iter().map(|c| format!("{{{}}}", hex(&dot(*c, *count)))).collect();
                p.line(format!("const uint8_t colours[8][{count}] = {{{}}};", colours.join(", ")));
                p.line(format!("window{own}(0, 0, {w}, {h});"));
                p.line(format!("uint8_t part[{}];", 8 * count));
                p.block(format!("for (long k = 0; k < {}; k++)", w * h / 8), |p| {
                    p.line(format!("for (int i = 0; i < {}; i++) part[i] = colours[k % {} * 64 / {w}][i % {count}];", 8 * count, w / 8));
                    p.line(format!("data{own}(part, {});", 8 * count));
                });
                p.line("return true;");
            });
        }
    }
    p.line("");
}

fn try_all(p: &mut Pen, plan: &Plan, name: &str) {
    p.line("// Tries every part once.");
    p.block("inline void tryAll()", |p| {
        p.line(format!("say(\"{name}: trying every part\");"));
        for u in &plan.uses {
            let n = &u.name;
            match &u.job {
                Job::Light { .. } => {
                    p.line(format!("say(\"{n}: on\");"));
                    p.line(format!("pins::{n}.on();"));
                    p.line("delay(300);");
                    p.line(format!("pins::{n}.off();"));
                }
                Job::Pixels { .. } => {
                    p.line(format!("say(\"{n}: red, green, blue\");"));
                    for colour in ["40, 0, 0", "0, 40, 0", "0, 0, 40", "0, 0, 0"] {
                        p.line(format!("set{}({colour});", camel(n)));
                        p.line("delay(200);");
                    }
                }
                Job::Button { .. } => p.line(format!("say(String(\"{n}: \") + (pins::{n}.isPressed() ? \"pressed\" : \"not pressed\"));")),
                Job::Input { .. } => p.line(format!("say(String(\"{n}: \") + (digitalRead(pins::{n}) ? \"high\" : \"low\"));")),
                Job::Voltage { .. } => p.line(format!("say(\"{n}: \" + String(pins::{n}.volts(), 2) + \" V\");")),
                Job::Output { .. } => p.line(format!("say(\"{n}: left off, as it {}\");", u.to.split(',').next().unwrap_or(""))),
                Job::Line | Job::Free => {}
            }
        }
        for d in &plan.devices {
            tell(p, plan, d);
        }
        p.line("say(\"Every part tried\");");
    });
    p.line("");
}

fn tell(p: &mut Pen, plan: &Plan, d: &Device) {
    let (own, title) = (own(d), format!("{} {}", d.reference, d.value));
    let bus = call(plan, plan.bus(d));
    if can_read(plan, d) {
        let all = d.part.map(values).unwrap_or_default();
        p.line(format!("double found{own}[{}];", all.len()));
        p.block(format!("if (read{own}(found{own}))"), |p| {
            p.line(format!("String text = \"{title}: \";"));
            for (k, (name, unit, digits)) in all.iter().enumerate() {
                let comma = if k > 0 { ", " } else { "" };
                p.line(format!("text += \"{comma}{name} \" + String(found{own}[{k}], {digits}) + \" {unit}\";"));
            }
            p.line("say(text);");
        });
        p.text.truncate(p.text.len() - 1);
        p.text.push_str(" else {\n");
        p.into(|p| p.line(format!("say(\"{title}: no answer\");")));
        p.line("}");
    } else if screen(plan, d).is_some() {
        p.line(format!("say(try{own}() ? \"{title}: shows stripes\" : \"{title}: no answer\");"));
    } else if plan.bus(d).kind == Kind::I2c {
        match d.address {
            Some(a) => {
                p.line(format!("{bus}.beginTransmission(0x{a:02X});"));
                p.line(format!("say({bus}.endTransmission() == 0 ? \"{title}: answers\" : \"{title}: no answer\");"));
            }
            None => {
                p.block("for (int a = 8; a < 120; a++)", |p| {
                    p.line(format!("{bus}.beginTransmission(a);"));
                    p.line(format!("if ({bus}.endTransmission() == 0) say(\"{title}: maybe at 0x\" + String(a, HEX));"));
                });
            }
        }
    } else {
        p.line(format!("say(\"{title}: not tried, as it isn't known here\");"));
    }
}

fn watch(p: &mut Pen, plan: &Plan) {
    let light = plan.uses.iter().find(|u| matches!(u.job, Job::Light { .. }));
    p.line("// Says when a button is pressed, and switches the light with it. Belongs into loop().");
    p.block("inline void watch()", |p| {
        for u in plan.uses.iter().filter(|u| matches!(u.job, Job::Button { .. })) {
            let (n, before) = (&u.name, format!("was{}", camel(&u.name)));
            p.line(format!("static bool {before} = false;"));
            p.block(format!("if (pins::{n}.isPressed() != {before})"), |p| {
                p.line(format!("{before} = !{before};"));
                p.line(format!("say({before} ? \"{n}: pressed\" : \"{n}: let go\");"));
                if let Some(l) = light {
                    p.line(format!("pins::{}.set({before});", l.name));
                }
            });
        }
    });
}

/// The sketch, which is written once.
pub fn main(name: &str) -> String {
    format!(
        "// The program of {name}. This file is yours: Falkonda writes it once and never again.
// The pins, and what is connected to them, are in pins.h.
#include \"pins.h\"

void setup() {{
    beginPins();
    tryAll();
}}

void loop() {{
    // Your program goes here. Until then, a button switches the light.
    watch();
    delay(20);
}}
"
    )
}

/// How Arduino calls the board, or one that is built like it, and where that is loaded from.
pub fn board(plan: &Plan) -> (String, Option<&'static str>) {
    let name = plan.brain.name.as_str();
    let has = |w: &str| name.contains(w) || plan.brain.chip.contains(w);
    match plan.brain.family {
        Family::Rp { is_new } => {
            let board = match (name.contains("PICO") || plan.brain.made.is_some(), is_new) {
                (true, false) => "rpipico",
                (true, true) => "rpipico2",
                (false, false) => "generic",
                (false, true) => "generic_rp2350",
            };
            (
                format!("rp2040:rp2040:{board}"),
                Some("https://github.com/earlephilhower/arduino-pico/releases/download/global/package_rp2040_index.json"),
            )
        }
        Family::Stm32 => {
            // `STM32F411CEUx`: the family, the kind, its pins, its size and its package.
            let chip = &plan.brain.chip;
            let group = chip.get(5..7).unwrap_or("F4");
            let mut part: String = chip.chars().skip(5).collect::<String>().to_uppercase();
            part = part.trim_end_matches('X').to_owned();
            let part = if part.len() < 7 { format!("{part}TX").chars().take(8).collect() } else { format!("{part}X") };
            let usb = if plan.console().is_none() && plan.has_usb { ",usb=CDCgen" } else { "" };
            (
                format!("STMicroelectronics:stm32:Gen{group}:pnum=GENERIC_{part}{usb}"),
                Some("https://github.com/stm32duino/BoardManagerFiles/raw/main/package_stmicroelectronics_index.json"),
            )
        }
        Family::Esp(kind) => {
            let board = match kind {
                Esp::First => "esp32",
                Esp::S2 => "esp32s2",
                Esp::S3 => "esp32s3",
                Esp::C2 => "esp32c2",
                Esp::C3 => "esp32c3",
                Esp::C6 => "esp32c6",
                Esp::H2 => "esp32h2",
            };
            let usb = if plan.has_usb && !matches!(kind, Esp::First | Esp::C2) { ":CDCOnBoot=cdc" } else { "" };
            (
                format!("esp32:esp32:{board}{usb}"),
                Some("https://espressif.github.io/arduino-esp32/package_esp32_index.json"),
            )
        }
        Family::Nrf { is_large } => (
            format!("adafruit:nrf52:{}", if is_large { "pca10056" } else { "feather52832" }),
            Some("https://adafruit.github.io/arduino-board-index/package_adafruit_index.json"),
        ),
        Family::Atmega328 if has("NANO") => ("arduino:avr:nano".to_owned(), None),
        Family::Atmega328 => ("arduino:avr:uno".to_owned(), None),
    }
}

/// The colour lamps need a library, except on an ESP32, which can do it by itself.
pub fn needs_pixels(plan: &Plan) -> bool {
    !plan.brain.family.is_esp() && plan.uses.iter().any(|u| matches!(u.job, Job::Pixels { .. }))
}

/// `sketch.yaml`, by which `arduino-cli` finds the board and loads what it needs, in the versions that were tried.
pub fn project(plan: &Plan) -> String {
    let (board, index) = board(plan);
    let core = board.splitn(3, ':').take(2).collect::<Vec<_>>().join(":");
    let version = match plan.brain.family {
        Family::Rp { .. } => "6.5.0",
        Family::Stm32 => "3.1.0",
        Family::Esp(_) => "4.0.0",
        Family::Nrf { .. } => "1.7.0",
        Family::Atmega328 => "1.8.8",
    };
    let index = index.map(|i| format!("        platform_index_url: {i}\n")).unwrap_or_default();
    let library = if needs_pixels(plan) { "    libraries:\n      - Adafruit NeoPixel (1.16.0)\n" } else { "" };
    format!(
        "# The board, for the Arduino IDE and arduino-cli. `arduino-cli compile --profile board` loads all that is needed by itself.
default_fqbn: {board}
profiles:
  board:
    fqbn: {board}
    platforms:
      - platform: {core} ({version})
{index}{library}"
    )
}

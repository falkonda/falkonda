//! The pins and a first program in MicroPython.

use crate::brain::{Esp, Family};
use crate::formula::Language;
use crate::known::{Display, Step};
use crate::pen::{COLOURS, NOTE, Pen, about, can_read, dot, list, screen, small, start, values};
use crate::plan::{Bus, Device, Job, Plan, Pull, Use};
use ecad_helper::join::{Bus as Kind, Line};

/// `b"\x24\x00"`
fn bytes(all: &[u8]) -> String {
    format!("b\"{}\"", all.iter().map(|b| format!("\\x{b:02x}")).collect::<String>())
}

fn pin(plan: &Plan, u: &Use) -> String {
    let n = u.pin.0;
    match plan.brain.family {
        Family::Stm32 => format!("\"{}\"", &plan.brain.call(u.pin)[1..]),
        _ => n.to_string(),
    }
}

/// `i2c0`, `spi`, `uart1`
fn call(bus: &Bus) -> String {
    let which = bus.which.to_lowercase().replace("usart", "uart");
    if which.is_empty() { bus.kind.word().to_lowercase() } else { which }
}

fn number(bus: &Bus) -> String {
    bus.which.chars().filter(char::is_ascii_digit).skip(usize::from(bus.kind == Kind::I2c)).collect()
}

const SIGNAL: &str = r#"

class Signal:
    """A pin that is on or off, also where low means on."""

    def __init__(self, pin, invert=False):
        self.pin = pin
        self.invert = invert

    def value(self, to=None):
        if to is None:
            return self.pin.value() ^ self.invert
        self.pin.value(bool(to) ^ self.invert)

    def on(self):
        self.value(1)

    def off(self):
        self.value(0)

"#;

fn is_messages_already(plan: &Plan) -> bool {
    // What the usual firmware for this chip talks over already.
    matches!(plan.brain.family, Family::Nrf { .. })
}

/// `pins.py`
pub fn pins(plan: &Plan, name: &str) -> String {
    let mut p = Pen::default();
    p.line(format!("# {name}: the pins of {} ({}) and what is connected to them.", plan.brain.reference, plan.brain.name));
    p.line(format!("# {}", NOTE[0]));
    p.line(format!("# {} main.py.", NOTE[1]));
    p.line("");
    let mut from = vec!["Pin"];
    let has = |f: &dyn Fn(&Job) -> bool| plan.uses.iter().any(|u| f(&u.job));
    if has(&|j| matches!(j, Job::Voltage { .. })) {
        from.push("ADC");
    }
    let has_signals = has(&|j| matches!(j, Job::Light { .. } | Job::Button { .. }));
    // That of the usual firmware for nRF52 falls over its own feet.
    let is_own = has_signals && matches!(plan.brain.family, Family::Nrf { .. });
    if has_signals && !is_own {
        from.push("Signal");
    }
    if plan.buses.iter().any(|b| b.kind == Kind::I2c) {
        from.push(if is_soft(plan) { "SoftI2C" } else { "I2C" });
    }
    if plan.buses.iter().any(|b| b.kind == Kind::Spi) {
        from.push("SPI");
    }
    if plan.buses.iter().any(|b| b.kind == Kind::Uart) && !is_messages_already(plan) {
        from.push("UART");
    }
    from.sort_unstable();
    p.line(format!("from machine import {}", from.join(", ")));
    p.line("import time");
    if has(&|j| matches!(j, Job::Pixels { .. })) {
        p.line("from neopixel import NeoPixel");
    }
    if is_own {
        p.text.push_str(SIGNAL);
    }
    p.line("");
    for u in &plan.uses {
        one(&mut p, plan, u);
    }
    p.line("");
    for b in &plan.buses {
        bus(&mut p, plan, b);
    }
    messages(&mut p, plan);
    numbers(&mut p);
    for u in plan.uses.iter().filter(|u| matches!(u.job, Job::Voltage { .. })) {
        voltage(&mut p, plan, u);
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

/// Whether the bus is made by the program, as this MicroPython leads the real ones only to certain pins.
fn is_soft(plan: &Plan) -> bool {
    plan.brain.family == Family::Stm32
}

fn one(p: &mut Pen, plan: &Plan, u: &Use) {
    let (name, n) = (&u.name, pin(plan, u));
    let pull = |pull: Pull| match pull {
        Pull::None => "",
        Pull::Up => ", Pin.PULL_UP",
        Pull::Down => ", Pin.PULL_DOWN",
    };
    let made = match &u.job {
        Job::Light { is_low } => match is_low {
            true => format!("Signal(Pin({n}, Pin.OUT, value=1), invert=True)"),
            false => format!("Signal(Pin({n}, Pin.OUT, value=0))"),
        },
        Job::Button { is_low, pull: own } => match is_low {
            true => format!("Signal(Pin({n}, Pin.IN{}), invert=True)", pull(*own)),
            false => format!("Signal(Pin({n}, Pin.IN{}))", pull(*own)),
        },
        Job::Input { pull: own } => format!("Pin({n}, Pin.IN{})", pull(*own)),
        Job::Output { is_high } => format!("Pin({n}, Pin.OUT, value={})", u8::from(*is_high)),
        Job::Voltage { channel, .. } => match plan.brain.family {
            Family::Esp(_) => format!("ADC(Pin({n}), atten=ADC.ATTN_11DB)"),
            Family::Nrf { .. } => format!("ADC({channel})"),
            _ => format!("ADC(Pin({n}))"),
        },
        Job::Pixels { count, .. } => format!("NeoPixel(Pin({n}), {count})"),
        Job::Line | Job::Free => format!("Pin({n})"),
    };
    p.line(format!("{name} = {made}  # {}", about(plan, u)));
}

fn bus(p: &mut Pen, plan: &Plan, b: &Bus) {
    let own = |line| plan.line(b, line).map(|u| u.name.clone());
    let name = call(b);
    match b.kind {
        Kind::I2c => {
            let [Some(data), Some(clock)] = [own(Line::Data), own(Line::Clock)] else { return };
            let made = match plan.brain.family {
                _ if is_soft(plan) => format!("SoftI2C(scl={clock}, sda={data}, freq=100000)"),
                _ => {
                    let which = number(b);
                    let which = if which.is_empty() { "0" } else { &which };
                    format!("I2C({which}, scl={clock}, sda={data}, freq=100000)")
                }
            };
            p.line(format!("{name} = {made}"));
        }
        Kind::Spi => {
            let pins: Vec<String> = [("sck", Line::Clock), ("mosi", Line::Mosi), ("miso", Line::Miso)]
                .iter()
                .filter_map(|(word, l)| Some(format!(", {word}={}", own(*l)?)))
                .collect();
            let made = match plan.brain.family {
                Family::Stm32 => format!("SPI({}, baudrate=8000000)", number(b)),
                Family::Esp(Esp::First | Esp::S2 | Esp::S3) => format!("SPI(2, baudrate=8000000{})", pins.concat()),
                Family::Esp(_) => format!("SPI(1, baudrate=8000000{})", pins.concat()),
                _ => {
                    let which = number(b);
                    format!("SPI({}, baudrate=8000000{})", if which.is_empty() { "0" } else { &which }, pins.concat())
                }
            };
            p.line(format!("{name} = {made}"));
        }
        Kind::Uart if !is_messages_already(plan) => {
            let made = match plan.brain.family {
                Family::Stm32 => format!("UART({}, 115200)", number(b)),
                _ => {
                    let pins = [("tx", Line::Tx), ("rx", Line::Rx)];
                    let pins: Vec<_> = pins.iter().filter_map(|(word, l)| Some(format!(", {word}={}", own(*l)?))).collect();
                    let which = number(b);
                    format!("UART({}, 115200{})", if which.is_empty() { "1" } else { &which }, pins.concat())
                }
            };
            p.line(format!("{name} = {made}"));
        }
        _ => {}
    }
}

fn messages(p: &mut Pen, plan: &Plan) {
    p.line("");
    p.line("");
    p.line("def say(text):");
    p.into(|p| {
        let console = plan.console().filter(|_| !is_messages_already(plan) && !plan.brain.family.is_esp());
        match console {
            Some(b) => {
                p.line("\"\"\"Sends a line to the computer, over USB and the serial plug.\"\"\"");
                p.line("print(text)");
                p.line(format!("{}.write(text + \"\\r\\n\")", call(b)));
            }
            None => {
                p.line("\"\"\"Sends a line to the computer.\"\"\"");
                p.line("print(text)");
            }
        }
    });
}

fn numbers(p: &mut Pen) {
    // Only what is there is written: a small chip has little room.
    p.text.push_str(
        r#"

def u8(b, k):
    return b[k]


def s8(b, k):
    return b[k] - ((b[k] & 0x80) << 1)


def u16(b, k):
    return b[k] << 8 | b[k + 1]


def s16(b, k):
    return u16(b, k) - ((b[k] & 0x80) << 9)


def l16(b, k):
    return b[k + 1] << 8 | b[k]


def sl16(b, k):
    return l16(b, k) - ((b[k + 1] & 0x80) << 9)


def u24(b, k):
    return b[k] << 16 | b[k + 1] << 8 | b[k + 2]
"#,
    );
}

fn voltage(p: &mut Pen, plan: &Plan, u: &Use) {
    let Job::Voltage { times, .. } = u.job else { return };
    p.line("");
    p.line("");
    p.line(format!("def volts_{}():", u.name.to_lowercase()));
    let times = if times == 1.0 { String::new() } else { format!(" * {}", (times * 1e4).round() / 1e4) };
    p.into(|p| {
        p.line(format!("\"\"\"{}\"\"\"", upper(&u.to)));
        match plan.brain.family {
            Family::Esp(_) => p.line(format!("return {}.read_uv() / 1000000{times}", u.name)),
            _ => p.line(format!("return {}.read_u16() / 65535 * {}{times}", u.name, plan.volts)),
        }
    });
}

fn upper(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

fn place(plan: &Plan, k: Option<usize>) -> Option<&str> {
    k.map(|k| plan.uses[k].name.as_str())
}

fn read(p: &mut Pen, plan: &Plan, d: &Device) {
    let Some(part) = d.part else { return };
    let (own, bus) = (small(d), call(plan.bus(d)));
    let at = d.address.map(|a| format!("0x{a:02X}"));
    let bits = part.over_spi.unwrap_or(0);
    if at.is_none() {
        let select = place(plan, d.select).unwrap_or("None");
        p.line("");
        p.line("");
        p.line(format!("{select}.init(Pin.OUT, value=1)"));
        p.line("");
        p.line("");
        p.line(format!("def swap_{own}(out):"));
        p.into(|p| {
            p.line("\"\"\"Sends bytes, and gives those that come back meanwhile.\"\"\"");
            p.line("back = bytearray(len(out))");
            p.line(format!("{select}(0)"));
            p.line(format!("{bus}.write_readinto(out, back)"));
            p.line(format!("{select}(1)"));
            p.line("return back");
        });
    }
    p.line("");
    p.line("");
    p.line(format!("def read_{own}():"));
    p.into(|p| {
        let there = at.as_ref().map_or(String::new(), |a| format!(" at {a}"));
        p.line(format!("\"\"\"{}{there}: {}\"\"\"", d.value, list(part)));
        let mut out = Vec::new();
        for step in &part.steps {
            match (step, &at) {
                (Step::Send(b), Some(a)) => p.line(format!("{bus}.writeto({a}, {})", bytes(b))),
                (Step::Send(b), None) => p.line(format!("swap_{own}({})", bytes(&[&[b[0] & !bits], &b[1..]].concat()))),
                (Step::Wait(ms), _) => p.line(format!("time.sleep_ms({ms})")),
                (Step::Get { register, count, name }, Some(a)) => {
                    p.line(format!("{name} = {bus}.readfrom_mem({a}, 0x{register:02X}, {count})"));
                }
                (Step::Get { register, count, name }, None) => {
                    let mut all = vec![0; count + 1];
                    all[0] = register | bits;
                    p.line(format!("{name} = swap_{own}({})[1:]", bytes(&all)));
                }
                (Step::Take { count, name }, Some(a)) => p.line(format!("{name} = {bus}.readfrom({a}, {count})")),
                (Step::Take { .. }, None) => {}
                (Step::Swap { bytes: b, name }, _) => p.line(format!("{name} = swap_{own}({})", bytes(b))),
                (Step::Let(name, f), _) => p.line(format!("{name} = {}", f.write(Language::Python))),
                (Step::Show { value, .. }, _) => out.push(value.write(Language::Python)),
            }
        }
        let comma = if out.len() == 1 { "," } else { "" };
        p.line(format!("return ({}{comma})", out.join(", ")));
    });
}

fn draw(p: &mut Pen, plan: &Plan, d: &Device, display: &Display, size: [usize; 2]) {
    let (own, bus) = (small(d), call(plan.bus(d)));
    let [width, height] = size;
    let is_i2c = plan.bus(d).kind == Kind::I2c;
    let which = place(plan, d.which).unwrap_or("None");
    let select = place(plan, d.select);
    p.line("");
    p.line("");
    for (k, level) in [(d.select, 1), (d.which.filter(|_| !is_i2c), 0), (d.reset, 1), (d.light, 1)] {
        if let Some(name) = place(plan, k) {
            p.line(format!("{name}.init(Pin.OUT, value={level})"));
        }
    }
    let send = |p: &mut Pen, word: &str, first: &str, level: u8| {
        p.line("");
        p.line("");
        p.line(format!("def {word}_{own}(out):"));
        p.into(|p| match d.address.filter(|_| is_i2c) {
            Some(a) => p.line(format!("{bus}.writeto(0x{a:02X}, {first} + out)")),
            None => {
                p.line(format!("{which}({level})"));
                select.iter().for_each(|s| p.line(format!("{s}(0)")));
                p.line(format!("{bus}.write(out)"));
                select.iter().for_each(|s| p.line(format!("{s}(1)")));
            }
        });
    };
    send(p, "command", "b\"\\x00\"", 0);
    send(p, "data", "b\"\\x40\"", 1);
    p.line("");
    p.line("");
    p.line(format!("def start_{own}():"));
    p.into(|p| {
        p.line(format!("\"\"\"Switches the display {} on, {width} x {height} dots.\"\"\"", d.value));
        if let Some(r) = place(plan, d.reset) {
            p.line(format!("{r}(0)"));
            p.line("time.sleep_ms(10)");
            p.line(format!("{r}(1)"));
            p.line("time.sleep_ms(120)");
        }
        match display {
            Display::Mono { start: own_start, .. } => p.line(format!("command_{own}({})", bytes(&start(own_start, height)))),
            Display::Colour { start, .. } => {
                for (command, data, wait) in start {
                    p.line(format!("command_{own}({})", bytes(&[*command])));
                    if !data.is_empty() {
                        p.line(format!("data_{own}({})", bytes(data)));
                    }
                    if *wait > 0 {
                        p.line(format!("time.sleep_ms({wait})"));
                    }
                }
            }
        }
    });
    p.line("");
    p.line("");
    match display {
        Display::Mono { from, .. } => {
            p.line(format!("def show_{own}(picture):"));
            p.into(|p| {
                p.line(format!("\"\"\"Shows a picture: framebuf.FrameBuffer(picture, {width}, {height}, framebuf.MONO_VLSB) draws in it.\"\"\""));
                p.line(format!("for row in range({}):", height / 8));
                p.into(|p| {
                    p.line(format!("command_{own}(bytes((0xB0 + row, 0x{:02X}, 0x{:02X})))", from % 16, 0x10 + from / 16));
                    p.line(format!("data_{own}(picture[row * {width}:(row + 1) * {width}])"));
                });
                p.line(format!("command_{own}(b\"\\xaf\")"));
            });
            p.line("");
            p.line("");
            p.line(format!("def try_{own}():"));
            p.into(|p| {
                p.line(format!("start_{own}()"));
                p.line(format!("show_{own}((b\"\\xff\" * 8 + bytes(8)) * {})", width * height / 8 / 16));
            });
        }
        Display::Colour { size: [w, h], dot: count, .. } => {
            p.line(format!("def window_{own}(x, y, width, height):"));
            p.into(|p| {
                p.line(format!("\"\"\"What data_{own} gets next are the dots of this place, {count} bytes for each.\"\"\""));
                p.line("x2, y2 = x + width - 1, y + height - 1");
                p.line(format!("command_{own}(b\"\\x2a\")"));
                p.line(format!("data_{own}(bytes((x >> 8, x & 255, x2 >> 8, x2 & 255)))"));
                p.line(format!("command_{own}(b\"\\x2b\")"));
                p.line(format!("data_{own}(bytes((y >> 8, y & 255, y2 >> 8, y2 & 255)))"));
                p.line(format!("command_{own}(b\"\\x2c\")"));
            });
            p.line("");
            p.line("");
            p.line(format!("def try_{own}():"));
            p.into(|p| {
                p.line(format!("start_{own}()"));
                p.line(format!("window_{own}(0, 0, {w}, {h})"));
                let colours: Vec<String> = COLOURS.iter().map(|c| format!("{} * {}", bytes(&dot(*c, *count)), w / 8)).collect();
                p.line(format!("line = {}", colours.join(" + ")));
                p.line(format!("for _ in range({h}):"));
                p.into(|p| p.line(format!("data_{own}(line)")));
            });
        }
    }
}

fn try_all(p: &mut Pen, plan: &Plan, name: &str) {
    p.line("");
    p.line("");
    p.line("def show_values(name, read, values):");
    p.into(|p| {
        p.line("\"\"\"Says what a chip measures.\"\"\"");
        p.line("try:");
        p.into(|p| {
            p.line("found = zip(values, read())");
            p.line("say(name + \": \" + \", \".join(\"%s %.*f %s\" % (v[0], v[2], x, v[1]) for v, x in found))");
        });
        p.line("except OSError:");
        p.into(|p| p.line("say(name + \": no answer\")"));
    });
    p.line("");
    p.line("");
    p.line("def try_all():");
    p.into(|p| {
        p.line("\"\"\"Tries every part once.\"\"\"");
        p.line("time.sleep_ms(200)");
        p.line(format!("say(\"{name}: trying every part\")"));
        for u in &plan.uses {
            let n = &u.name;
            match &u.job {
                Job::Light { .. } => {
                    p.line(format!("say(\"{n}: on\")"));
                    p.line(format!("{n}.on()"));
                    p.line("time.sleep_ms(300)");
                    p.line(format!("{n}.off()"));
                }
                Job::Pixels { is_red_first, .. } => {
                    p.line(format!("say(\"{n}: red, green, blue\")"));
                    p.line("for colour in ((40, 0, 0), (0, 40, 0), (0, 0, 40), (0, 0, 0)):");
                    p.into(|p| {
                        let order = if *is_red_first { "(colour[1], colour[0], colour[2])" } else { "colour" };
                        p.line(format!("{n}.fill({order})"));
                        p.line(format!("{n}.write()"));
                        p.line("time.sleep_ms(200)");
                    });
                }
                Job::Button { .. } => p.line(format!("say(\"{n}: \" + (\"pressed\" if {n}.value() else \"not pressed\"))")),
                Job::Input { .. } => p.line(format!("say(\"{n}: \" + (\"high\" if {n}.value() else \"low\"))")),
                Job::Voltage { .. } => p.line(format!("say(\"{n}: %.2f V\" % volts_{}())", n.to_lowercase())),
                Job::Output { .. } => p.line(format!("say(\"{n}: left off, as it {}\")", u.to.split(',').next().unwrap_or(""))),
                Job::Line | Job::Free => {}
            }
        }
        for d in &plan.devices {
            tell(p, plan, d);
        }
        p.line("say(\"Every part tried\")");
    });
}

fn tell(p: &mut Pen, plan: &Plan, d: &Device) {
    let own = small(d);
    let title = format!("{} {}", d.reference, d.value);
    let bus = call(plan.bus(d));
    if can_read(plan, d) {
        let all: Vec<String> = d.part.map(values).unwrap_or_default().iter().map(|(n, u, k)| format!("(\"{n}\", \"{u}\", {k})")).collect();
        p.line(format!("show_values(\"{title}\", read_{own}, ({},))", all.join(", ")));
    } else if screen(plan, d).is_some() {
        p.line("try:");
        p.into(|p| {
            p.line(format!("try_{own}()"));
            p.line(format!("say(\"{title}: shows stripes\")"));
        });
        p.line("except OSError:");
        p.into(|p| p.line(format!("say(\"{title}: no answer\")")));
    } else if plan.bus(d).kind == Kind::I2c {
        match d.address {
            Some(a) => p.line(format!("say(\"{title}: \" + (\"answers\" if 0x{a:02X} in {bus}.scan() else \"no answer\"))")),
            None => p.line(format!("say(\"{title}: one of \" + \", \".join(\"0x%02X\" % a for a in {bus}.scan()))")),
        }
    } else {
        p.line(format!("say(\"{title}: not tried, as it isn't known here\")"));
    }
}

fn watch(p: &mut Pen, plan: &Plan) {
    let buttons: Vec<&Use> = plan.uses.iter().filter(|u| matches!(u.job, Job::Button { .. })).collect();
    let light = plan.uses.iter().find(|u| matches!(u.job, Job::Light { .. }));
    p.line("");
    p.line("");
    p.line("_before = {}");
    p.line("");
    p.line("");
    p.line("def watch():");
    p.into(|p| {
        p.line("\"\"\"Says when a button is pressed, and switches the light with it.\"\"\"");
        let all: Vec<String> = buttons.iter().map(|b| format!("(\"{}\", {})", b.name, b.name)).collect();
        p.line(format!("for name, button in ({}):", all.iter().map(|a| format!("{a}, ")).collect::<String>().trim_end()));
        p.into(|p| {
            p.line("now = button.value()");
            p.line("if now != _before.get(name, 0):");
            p.into(|p| {
                p.line("_before[name] = now");
                p.line("say(name + (\": pressed\" if now else \": let go\"))");
                if let Some(l) = light {
                    p.line(format!("{}.value(now)", l.name));
                }
            });
        });
    });
}

/// `main.py`, which is written once.
pub fn main(name: &str) -> String {
    format!(
        "# The program of {name}. This file is yours: Falkonda writes it once and never again.
# The pins, and what is connected to them, are in pins.py.
import time
from pins import *

try_all()

while True:
    # Your program goes here. Until then, a button switches the light.
    watch()
    time.sleep_ms(20)
"
    )
}

/// The build of MicroPython for the processor, as micropython.org/download calls it. For an STM32 it is one for a
/// board with the same chip, as its pins can all be used by their names.
pub fn build(plan: &Plan) -> Option<&'static str> {
    const STM32: &[(&str, &str)] = &[
        ("F411", "WEACT_F411_BLACKPILL"),
        ("F401", "NUCLEO_F401RE"),
        ("F405", "ADAFRUIT_F405_EXPRESS"),
        ("F407", "STM32F4DISC"),
        ("F412", "NUCLEO_F412ZG"),
        ("F429", "NUCLEO_F429ZI"),
        ("F446", "NUCLEO_F446RE"),
        ("F746", "NUCLEO_F746ZG"),
        ("F767", "NUCLEO_F767ZI"),
        ("G0B1", "NUCLEO_G0B1RE"),
        ("G474", "NUCLEO_G474RE"),
        ("H563", "NUCLEO_H563ZI"),
        ("H743", "NUCLEO_H743ZI"),
        ("L073", "NUCLEO_L073RZ"),
        ("L432", "NUCLEO_L432KC"),
        ("L452", "NUCLEO_L452RE"),
        ("L476", "NUCLEO_L476RG"),
        ("WB55", "NUCLEO_WB55"),
        ("WL55", "NUCLEO_WL55"),
    ];
    Some(match plan.brain.family {
        Family::Rp { is_new: false } => "RPI_PICO",
        Family::Rp { .. } => "RPI_PICO2",
        Family::Esp(kind) => match kind {
            Esp::First => "ESP32_GENERIC",
            Esp::S2 => "ESP32_GENERIC_S2",
            Esp::S3 => "ESP32_GENERIC_S3",
            Esp::C2 => "ESP32_GENERIC_C2",
            Esp::C3 => "ESP32_GENERIC_C3",
            Esp::C6 => "ESP32_GENERIC_C6",
            Esp::H2 => "ESP32_GENERIC_H2",
        },
        Family::Nrf { is_large: true } => "PCA10056",
        Family::Nrf { .. } => "PCA10040",
        Family::Stm32 => STM32.iter().find(|s| plan.brain.chip.get(5..).is_some_and(|c| c.starts_with(s.0)))?.1,
        Family::Atmega328 => return None,
    })
}

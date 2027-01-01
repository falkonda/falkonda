//! A first program for the board, so that everything on it can be tried at once. It is for MicroPython, as that runs on all
//! processors of the list without anything to install but the chip's own start file, and in our simulation as it is.

use super::{Drawn, List};
use std::fmt::Write;

const SHT40: &str = r#"
def air():
    """Temperature in degrees and humidity in percent, from the SHT40."""
    i2c.writeto(0x44, b"\xfd")
    time.sleep_ms(10)
    d = i2c.readfrom(0x44, 6)
    return -45 + 175 * (d[0] << 8 | d[1]) / 65535, max(0, min(100, -6 + 125 * (d[3] << 8 | d[4]) / 65535))
"#;

const BME280: &str = r#"
def pressure():
    """Temperature in degrees and air pressure in hPa, from the BME280 (its data sheet, chapter 4.2.3)."""
    i2c.writeto_mem(0x76, 0xF4, b"\x25")
    time.sleep_ms(20)
    t1, t2, t3, p1, p2, p3, p4, p5, p6, p7, p8, p9 = struct.unpack("<HhhHhhhhhhhh", i2c.readfrom_mem(0x76, 0x88, 24))
    d = i2c.readfrom_mem(0x76, 0xF7, 6)
    p, t = d[0] << 12 | d[1] << 4 | d[2] >> 4, d[3] << 12 | d[4] << 4 | d[5] >> 4
    a = (t / 16384 - t1 / 1024) * t2
    b = (t / 131072 - t1 / 8192) ** 2 * t3
    fine = a + b
    v1 = fine / 2 - 64000
    v2 = v1 * v1 * p6 / 32768 + v1 * p5 * 2
    v2 = v2 / 4 + p4 * 65536
    v1 = (1 + (p3 * v1 * v1 / 524288 + p2 * v1) / 524288 / 32768) * p1
    x = (1048576 - p - v2 / 4096) * 6250 / v1
    x += (p9 * x * x / 2147483648 + x * p8 / 32768 + p7) / 16
    return fine / 5120, x / 100
"#;

const DISPLAY: &str = r#"
class Display(framebuf.FrameBuffer):
    """The display with its SSD1306: 128 x 32 dots."""
    def __init__(self):
        self.dots = bytearray(512)
        super().__init__(self.dots, 128, 32, framebuf.MONO_VLSB)
        for c in (0xAE, 0x20, 0, 0x40, 0xA1, 0xA8, 31, 0xC8, 0xD3, 0, 0xDA, 2, 0xD5, 0x80, 0xD9, 0xF1, 0xDB, 0x30, 0x81, 0x8F, 0xA4, 0xA6, 0x8D, 0x14, 0xAF):
            i2c.writeto(0x3C, bytes((0x80, c)))

    def show(self):
        for c in (0x21, 0, 127, 0x22, 0, 3):
            i2c.writeto(0x3C, bytes((0x80, c)))
        i2c.writeto(0x3C, b"\x40" + self.dots)
"#;

/// The text of `main.py` for a board from a list.
pub fn program(list: &List, drawn: &Drawn) -> String {
    let pin = |net: &str| drawn.pins.iter().find(|p| p.net == net).map_or(0, |p| p.gpio);
    let named = |name: &str| drawn.pins.iter().filter(|p| p.net.starts_with(name)).map(|p| p.gpio.to_string()).collect::<Vec<_>>().join(", ");
    let mut s = String::from("# A first program for this board, for MicroPython: it tries everything that is on it.\n");
    s.push_str("# Change it as you like. The numbers are those of the pins in the schematic.\n");
    s.push_str("import time, struct\nfrom machine import Pin");
    for (keys, name) in [(&["temperature", "weather", "display", "socket"][..], "I2C"), (&["battery", "light", "knob"], "ADC"), (&["buzzer", "servos"], "PWM"), (&["card"], "SPI")] {
        if keys.iter().any(|k| list.has(k)) {
            let _ = write!(s, ", {name}");
        }
    }
    s.push('\n');
    if list.has("display") {
        s.push_str("import framebuf\n");
    }
    if list.has("pixels") {
        s.push_str("import neopixel\n");
    }
    s.push('\n');
    let is_pico = drawn.processor == "RP2040";
    if list.uses_i2c() {
        let _ = writeln!(s, "i2c = I2C(0, sda=Pin({}), scl=Pin({}), freq=400000)", pin("SDA"), pin("SCL"));
    }
    let measure = |name: &str, net: &str| {
        let more = if is_pico { "" } else { ", atten=ADC.ATTN_11DB" };
        format!("{name} = ADC(Pin({}){more})\n", pin(net))
    };
    for (key, net) in [("battery", "BATTERY"), ("light", "LIGHT"), ("knob", "KNOB")] {
        if list.has(key) {
            s.push_str(&measure(key, net));
        }
    }
    if list.has("buttons") {
        let _ = writeln!(s, "buttons = [Pin(n, Pin.IN, Pin.PULL_UP) for n in ({},)]  # 0 while pressed", named("BUTTON"));
    }
    if list.has("dial") {
        let _ = writeln!(s, "turn_a, turn_b, turn_press = Pin({}, Pin.IN), Pin({}, Pin.IN), Pin({}, Pin.IN, Pin.PULL_UP)", pin("TURN_A"), pin("TURN_B"), pin("TURN_PRESS"));
    }
    if list.has("lamps") {
        let _ = writeln!(s, "lamps = [Pin(n, Pin.OUT, value=0) for n in ({},)]", named("LAMP"));
    }
    if list.has("pixels") {
        let _ = writeln!(s, "pixels = neopixel.NeoPixel(Pin({}), {})", pin("PIXELS"), list.count("pixels"));
    }
    if list.has("switches") {
        let _ = writeln!(s, "switches = [Pin(n, Pin.OUT, value=0) for n in ({},)]  # all off; switches[0].on() turns the first one on", named("SWITCH"));
    }
    if list.has("servos") {
        let _ = writeln!(s, "servos = [PWM(Pin(n), freq=50, duty_ns=1500000) for n in ({},)]  # all in the middle; 1000000 to 2000000 turns them", named("SERVO"));
    }
    if list.has("card") {
        // The first SPI of the ESP32 for programs is number 1 or 2, that of the RP2040 with these pins is 0.
        let which = if is_pico { 0 } else { 1 };
        let _ = writeln!(
            s,
            "spi = SPI({which}, baudrate=400000, sck=Pin({}), mosi=Pin({}), miso=Pin({}))\ncard = Pin({}, Pin.OUT, value=1)  # the module sdcard of MicroPython takes these two",
            pin("SCK"), pin("MOSI"), pin("MISO"), pin("CARD_CS")
        );
    }
    for (key, text) in [("temperature", SHT40), ("weather", BME280), ("display", DISPLAY)] {
        if list.has(key) {
            s.push_str(text);
        }
    }
    s.push('\n');
    if list.has("display") {
        s.push_str("display = Display()\n");
    }
    if list.uses_i2c() {
        s.push_str("print(\"on I2C:\", [hex(a) for a in i2c.scan()])\n");
    }
    if list.has("buzzer") {
        let _ = writeln!(s, "beep = PWM(Pin({}), freq=4000, duty_u16=32768)\ntime.sleep_ms(100)\nbeep.deinit()", pin("BUZZER"));
    }
    s.push_str("print(\"the board runs\")\ncount = 0\n");
    if list.has("dial") {
        s.push_str("last, place = turn_a.value(), 0\n");
    }
    s.push_str("while True:\n    lines = []\n");
    if list.has("temperature") {
        s.push_str("    t, h = air()\n    lines.append(\"%.1f C  %.0f %%\" % (t, h))\n");
    }
    if list.has("weather") {
        s.push_str("    t, p = pressure()\n    lines.append(\"%.1f C %.0f hPa\" % (t, p))\n");
    }
    if list.has("battery") {
        s.push_str("    lines.append(\"battery %.2f V\" % (battery.read_u16() / 65535 * ");
        // Two resistors halve it.
        s.push_str(if is_pico { "6.6))\n" } else { "0))\n" });
        if !is_pico {
            // Its own correction is in this function.
            let from = s.rfind("(battery.read_u16()").unwrap_or(0);
            s.truncate(from);
            s.push_str("(battery.read_uv() * 2 / 1000000))\n");
        }
    }
    for key in ["light", "knob"] {
        if list.has(key) {
            let _ = writeln!(s, "    lines.append(\"{key} %d %%\" % ({key}.read_u16() * 100 // 65535))");
        }
    }
    if list.has("buttons") {
        s.push_str("    lines.append(\"buttons \" + \"\".join(\"-X\"[1 - b.value()] for b in buttons))\n");
    }
    if list.has("dial") {
        s.push_str("    lines.append(\"dial %d\" % place)\n");
    }
    s.push_str("    lines.append(\"%d s\" % (count // 10))\n");
    if list.has("lamps") {
        s.push_str("    for i, lamp in enumerate(lamps):\n        lamp.value(count // 10 % len(lamps) == i if len(lamps) > 1 else count // 10 % 2)\n");
    }
    if list.has("pixels") {
        s.push_str("    for i in range(len(pixels)):\n        pixels[i] = ((40, 0, 0), (0, 40, 0), (0, 0, 40))[(count // 10 + i) % 3]\n    pixels.write()\n");
    }
    if list.has("display") {
        s.push_str("    display.fill(0)\n    for i, line in enumerate(lines[:4]):\n        display.text(line, 0, 8 * i)\n    display.show()\n");
    }
    s.push_str("    print(\", \".join(lines))\n");
    if list.has("dial") {
        s.push_str("    for i in range(100):\n        if turn_a.value() != last:\n            last = turn_a.value()\n            if not last:\n                place += 1 if turn_b.value() else -1\n        time.sleep_ms(5)\n    count += 5\n");
    } else {
        s.push_str("    time.sleep_ms(500)\n    count += 5\n");
    }
    s
}

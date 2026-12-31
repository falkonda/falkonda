//! One program on every kind of ESP32 without a board. `programs/esp` is its source, `c3.elf` and the others are
//! what is built from it. It makes a wave of 1 kHz, a quarter of it high, and answers the letters that it hears.

use ecad_mcu::{Chip, Core, Pin, Source, Stop, read};

mod sensor;
use sensor::Sensor;

const MARK: usize = 5;

struct Kind {
    name: &'static str,
    program: &'static [u8],
    hears: usize,
    button: usize,
    /// Its wires for sensors: the data and the clock.
    wires: [usize; 2],
    wave: usize,
    lamp: usize,
    /// The channel of the converter for the voltage.
    channel: u8,
    /// How exact the times of the colour lamp are.
    steps: f64,
    /// What the converter of voltages compares with.
    reference: f64,
}

const FIRST: Kind =
    Kind { name: "ESP32-WROOM-32E", program: include_bytes!("esp32.elf"), hears: 3, button: 13, wires: [21, 22], wave: 15, lamp: 27, channel: 6, steps: 0.01, reference: 1.1 };
const C3: Kind =
    Kind { name: "ESP32-C3", program: include_bytes!("c3.elf"), hears: 20, button: 9, wires: [3, 4], wave: 8, lamp: 10, channel: 2, steps: 0.01, reference: 1.1 };
const C6: Kind =
    Kind { name: "ESP32-C6", program: include_bytes!("c6.elf"), hears: 17, button: 9, wires: [3, 4], wave: 15, lamp: 8, channel: 2, steps: 0.01, reference: 1.1 };
const H2: Kind =
    Kind { name: "ESP32-H2", program: include_bytes!("h2.elf"), hears: 23, button: 9, wires: [3, 4], wave: 13, lamp: 8, channel: 1, steps: 0.08, reference: 1.1 };
const S2: Kind =
    Kind { name: "ESP32-S2", program: include_bytes!("s2.elf"), hears: 44, button: 9, wires: [3, 4], wave: 15, lamp: 21, channel: 1, steps: 0.01, reference: 1.1 };
const S3: Kind =
    Kind { name: "ESP32-S3", program: include_bytes!("s3.elf"), hears: 44, button: 9, wires: [3, 4], wave: 15, lamp: 48, channel: 1, steps: 0.01, reference: 1.1 };

struct Table {
    kind: Kind,
    core: Core,
    sensor: Option<Sensor>,
    /// Where it is.
    wires: [usize; 2],
    seen: Vec<(f64, usize, Pin)>,
    pins: Vec<Pin>,
    volts: f64,
    /// Whole bytes that it sent.
    sent: Vec<u8>,
}

impl Table {
    /// Up to where it answers.
    fn ready(kind: Kind) -> Table {
        let core = Chip::of(kind.name).unwrap().start(&read(kind.program).unwrap(), None).unwrap();
        let (seen, sent) = (Vec::new(), Vec::new());
        let wires = kind.wires;
        let mut t = Table { kind, core, sensor: None, wires, seen, pins: vec![Pin::Free; 49], volts: 0.0, sent };
        for pin in [0, 5, 15, t.kind.hears, t.kind.button, wires[0], wires[1]] {
            t.core.set_level(pin, true);
        }
        if t.kind.name == H2.name {
            t.core.set_level(12, true);
            t.core.set_level(22, true);
        }
        t.core.watch((1 << 49) - 1);
        t.run(0.3);
        let said = t.said();
        assert!(said.ends_with("ready Some(1)\r\n"), "{said}");
        t.seen.clear();
        t
    }

    fn run(&mut self, seconds: f64) {
        let end = self.core.now() + seconds;
        loop {
            match self.core.run(end) {
                Stop::Time => return,
                Stop::Sample(source, _) => {
                    let volts = if source == Source::Pin(self.kind.channel) { self.volts } else { 0.0 };
                    self.core.give(volts / self.kind.reference);
                }
                Stop::Pins => {
                    for (k, old) in self.pins.iter_mut().enumerate() {
                        let new = self.core.pin(k);
                        if new != std::mem::replace(old, new) {
                            self.seen.push((self.core.changed(), k, new));
                        }
                    }
                    self.see_wire();
                }
                Stop::Bytes => {
                    let message = self.core.message().unwrap();
                    self.core.reply(&vec![None; message.bytes.len()]);
                    self.sent.extend(message.bytes);
                }
                _ => {}
            }
        }
    }

    fn see_wire(&mut self) {
        let [sda, scl] = self.wires;
        let mut pulls = self.sensor.as_ref().is_some_and(|s| s.pulls);
        for _ in 0..2 {
            let [clock, line] = [scl, sda].map(|p| self.core.pin(p) != Pin::Low);
            let line = line && !pulls;
            if let Some(sensor) = &mut self.sensor {
                pulls = sensor.see(clock, line);
            }
            self.core.set_level(scl, clock);
            self.core.set_level(sda, line && !pulls);
        }
    }

    fn times(&self, pin: usize, does: Pin) -> Vec<f64> {
        self.seen.iter().filter(|s| (s.1, s.2) == (pin, does)).map(|s| s.0).collect()
    }

    fn said(&mut self) -> String {
        String::from_utf8_lossy(&self.core.said()).into_owned()
    }

    fn ask(&mut self, letter: &str) -> String {
        self.core.hear(letter.as_bytes());
        self.run(0.02);
        self.said().trim_end().to_owned()
    }
}

fn close(a: f64, b: f64, by: f64) {
    assert!((a / b - 1.0).abs() < by, "{a} is not {b}");
}

fn works(kind: Kind) {
    let mut t = Table::ready(kind);
    assert_eq!(t.ask("0"), "49");
    // A wave by the part for lamps.
    t.run(0.1);
    let (up, down) = (t.times(t.kind.wave, Pin::High), t.times(t.kind.wave, Pin::Low));
    close((up[60] - up[10]) / 50.0, 1e-3, 1e-5);
    let first = down.iter().find(|d| **d > up[10]).unwrap();
    close(first - up[10], 0.25e-3, 1e-2);
    // Millivolts, with what each chip has burnt in to correct them.
    for volts in [0.3, 1.0, 2.0] {
        t.volts = volts;
        let mut got: f64 = t.ask("a").parse().unwrap();
        if t.kind.name == FIRST.name {
            // It says the number itself, so this is the line of Espressif for its converter.
            got = got * 1100.0 * 196602.0 / 4095.0 / 65536.0 + 142.0;
        } else if t.kind.name == S2.name {
            // Here too: a line through what the factory measured at two voltages.
            got = 250.0 + (got - 701.0) * 1750.0 / (6209.0 - 701.0);
        }
        assert!((got - 1e3 * volts).abs() < 12.0, "{got} at {volts} V");
    }
    t.sensor = Some(Sensor::new());
    assert_eq!(t.ask("i"), "true [30, 30] true");
    if t.kind.name == H2.name {
        // It has a second bus of that kind.
        t.wires = [12, 22];
        t.sensor = Some(Sensor::new());
        assert_eq!(t.ask("j"), "true [30, 30] true");
    }
    if [S3.name, FIRST.name].contains(&t.kind.name) {
        // Its two processors, each a thousand times.
        assert_eq!(t.ask("c"), "2000");
    }
    assert_eq!(t.ask("s"), "sent");
    assert_eq!(t.sent, [0xA5, 0x3C, 0x01]);
    // The first example of FIPS 197 and the first of FIPS 180-2.
    assert_eq!(t.ask("e"), "69c4e0d86a7b0430d8cdb78070b4c55a");
    assert_eq!(t.ask("h"), "ba7816bf");
    let chance = [t.ask("r"), t.ask("r")];
    assert_ne!(chance[0], chance[1]);
    // 24 bits for a colour lamp, of which the middle eight are long.
    t.seen.clear();
    assert_eq!(t.ask("p"), "red");
    let (up, down) = (t.times(t.kind.lamp, Pin::High), t.times(t.kind.lamp, Pin::Low));
    let long: Vec<f64> = up.iter().map(|u| down.iter().find(|d| *d > u).unwrap() - u).collect();
    assert_eq!(long.len(), 24);
    for (k, high) in long.iter().enumerate() {
        // The clock of the ESP32-H2 only has steps of 31 ns.
        close(*high, if (8..16).contains(&k) { 0.8e-6 } else { 0.4e-6 }, t.kind.steps);
    }
    // It waits for a button.
    assert_eq!(t.ask("b"), "");
    t.core.set_level(t.kind.button, false);
    t.run(0.01);
    assert_eq!(t.said(), "pressed\r\n");
    assert_eq!(t.core.trouble(), None);
    assert_eq!(t.core.misses(), Vec::<&str>::new());
}

fn sleeps(kind: Kind) {
    let mut t = Table::ready(kind);
    assert_eq!(t.ask("z"), "slept");
    let slept = t.times(MARK, Pin::Low).last().unwrap() - t.times(MARK, Pin::High).last().unwrap();
    assert!((0.0099..0.0115).contains(&slept), "{slept}");
    assert_eq!(t.ask("d"), "");
    assert!(t.core.sleeps());
    t.run(0.3);
    let said = t.said();
    assert!(said.contains("rst:0x5") && said.ends_with("ready Some(5)\r\n"), "{said}");
}

#[test]
fn the_first_one_does_its_work() {
    works(FIRST);
}

/// These two have pins that give any voltage.
#[test]
fn two_of_them_give_a_voltage() {
    for (kind, pin) in [(FIRST, 25), (S2, 17)] {
        let mut t = Table::ready(kind);
        assert_eq!(t.ask("v"), "given");
        assert_eq!(t.core.pin(pin), Pin::Part(100));
    }
}

#[test]
fn the_first_one_sleeps_and_wakes() {
    sleeps(FIRST);
}

#[test]
fn the_c3_does_its_work() {
    works(C3);
}

#[test]
fn the_c3_sleeps_and_wakes() {
    sleeps(C3);
}

#[test]
fn the_c6_does_its_work() {
    works(C6);
}

#[test]
fn the_c6_sleeps_and_wakes() {
    sleeps(C6);
}

#[test]
fn the_h2_does_its_work() {
    works(H2);
}

#[test]
fn the_h2_sleeps_and_wakes() {
    sleeps(H2);
}

#[test]
fn the_s2_does_its_work() {
    works(S2);
}

#[test]
fn the_s2_sleeps_and_wakes() {
    sleeps(S2);
}

#[test]
fn the_s3_does_its_work() {
    works(S3);
}

#[test]
fn the_s3_sleeps_and_wakes() {
    sleeps(S3);
}

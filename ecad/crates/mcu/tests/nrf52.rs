//! A program on an nRF52840 without a board. `programs/nrf52` is its source, `nrf52.bin` what is in the flash.
//! It makes a wave of 1 kHz, a quarter of it high, at P0.13, and changes P0.14 at every 33rd beat of its slow
//! clock. It answers the letters that come in at P0.08.

use ecad_mcu::{Chip, Core, Pin, Reference, Source, Stop, read};

mod sensor;
use sensor::Sensor;

const PROGRAM: &[u8] = include_bytes!("nrf52.bin");
const HEARS: usize = 8;
const BUTTON: usize = 11;
const WAVE: usize = 13;
const BEAT: usize = 14;
const MARK: usize = 15;
const JOINED: usize = 16;
const STEPS: usize = 17;
const SDA: usize = 26;
const SCL: usize = 27;

struct Table {
    core: Core,
    sensor: Option<Sensor>,
    seen: Vec<(f64, usize, Pin)>,
    pins: Vec<Pin>,
    volts: [f64; 8],
}

impl Table {
    fn new() -> Table {
        let core = Chip::of("NRF52840-QIAA").unwrap().start(&read(PROGRAM).unwrap(), Some(32e6)).unwrap();
        let mut t = Table { core, sensor: None, seen: Vec::new(), pins: vec![Pin::Free; 48], volts: [0.0; 8] };
        for pin in [HEARS, BUTTON, SDA, SCL] {
            t.core.set_level(pin, true);
        }
        t.core.watch((1 << 48) - 1);
        t
    }

    /// Up to where it answers. The first time it sets its settings and begins again by itself.
    fn ready() -> Table {
        let mut t = Table::new();
        t.run(0.01);
        assert_eq!(t.said(), "ready 4\r\n");
        t.seen.clear();
        t
    }

    fn run(&mut self, seconds: f64) {
        let end = self.core.now() + seconds;
        loop {
            match self.core.run(end) {
                Stop::Time => return,
                Stop::Sample(source, reference) => {
                    assert_eq!(reference, Reference::Band);
                    let volts = match source {
                        Source::Pin(k) => self.volts[usize::from(k)],
                        Source::Supply => 3.3,
                        other => panic!("{other:?}"),
                    };
                    self.core.give(volts / 0.6);
                }
                Stop::Pins => {
                    for (k, old) in self.pins.iter_mut().enumerate() {
                        let new = self.core.pin(k);
                        if new != std::mem::replace(old, new) {
                            self.seen.push((self.core.changed(), k, new));
                        }
                    }
                    self.see_wire();
                    // What it sends over SPI comes back to it.
                    self.core.set_level(21, self.core.pin(20) == Pin::High);
                }
                _ => {}
            }
        }
    }

    fn see_wire(&mut self) {
        let mut pulls = self.sensor.as_ref().is_some_and(|s| s.pulls);
        for _ in 0..2 {
            let [clock, line] = [SCL, SDA].map(|p| self.core.pin(p) != Pin::Low);
            let line = line && !pulls;
            if let Some(sensor) = &mut self.sensor {
                pulls = sensor.see(clock, line);
            }
            self.core.set_level(SCL, clock);
            self.core.set_level(SDA, line && !pulls);
        }
    }

    fn times(&self, pin: usize, does: Pin) -> Vec<f64> {
        self.seen.iter().filter(|s| (s.1, s.2) == (pin, does)).map(|s| s.0).collect()
    }

    fn said(&mut self) -> String {
        String::from_utf8(self.core.said()).unwrap()
    }

    fn ask(&mut self, letter: &str) -> String {
        self.core.hear(letter.as_bytes());
        // To clear a page of the flash takes 85 ms.
        self.run(if letter == "F" { 0.12 } else { 0.02 });
        self.said().trim_end().to_owned()
    }
}

fn close(a: f64, b: f64, by: f64) {
    assert!((a / b - 1.0).abs() < by, "{a} is not {b}");
}

#[test]
fn waves_and_beats_are_on_time() {
    let mut t = Table::ready();
    t.run(0.2);
    let (up, down) = (t.times(WAVE, Pin::High), t.times(WAVE, Pin::Low));
    close((up[60] - up[10]) / 50.0, 1e-3, 1e-9);
    let first = down.iter().find(|d| **d > up[10]).unwrap();
    close(first - up[10], 0.25e-3, 1e-6);
    let beats = t.times(BEAT, Pin::High);
    close((beats[50] - beats[10]) / 40.0, 66.0 / 32768.0, 1e-3);
    assert_eq!(t.core.trouble(), None);
    assert_eq!(t.core.misses(), Vec::<&str>::new());
}

#[test]
fn it_answers_and_sleeps() {
    let mut t = Table::ready();
    assert_eq!(t.ask("A").split_once('[').map(|a| a.0), Some(""));
    assert_eq!(t.ask("0"), "49");
    t.seen.clear();
    let ticks: u32 = t.ask("z").parse().unwrap();
    // 10 ms are 327.68 beats, and it never wakes too early.
    assert!((328..=331).contains(&ticks), "{ticks}");
    let (up, down) = (t.times(MARK, Pin::High), t.times(MARK, Pin::Low));
    close(down[0] - up[0], 10e-3, 0.02);
    assert!(t.core.sleeps());
}

#[test]
fn it_measures() {
    let mut t = Table::ready();
    for volts in [0.0, 0.7, 1.65, 3.29] {
        t.volts[0] = volts;
        (t.volts[2], t.volts[3]) = (1.0, 1.5);
        let said = t.ask("a");
        let got: Vec<f64> = said.split(' ').map(|w| w.parse().unwrap()).collect();
        // 12 bits for 3.6 V, and one bit less between two pins.
        assert!((got[0] - volts / 3.6 * 4096.0).abs() <= 1.0, "{said}");
        assert!((got[1] - 3.3 / 3.6 * 4096.0).abs() <= 1.0, "{said}");
        assert!((got[2] + 0.5 / 3.6 * 2048.0).abs() <= 1.0, "{said}");
    }
}

/// A timer begins each measurement, and each full list the next one, all by joins (PPI).
#[test]
fn it_measures_by_itself() {
    let mut t = Table::ready();
    t.volts[0] = 1.8;
    assert_eq!(t.ask("A"), format!("{:?}", [2048; 12]));
}

#[test]
fn it_reads_a_sensor() {
    let mut t = Table::ready();
    assert_eq!(t.ask("i"), "false [0, 0] true", "nobody is there");
    t.sensor = Some(Sensor::new());
    t.seen.clear();
    let said = t.ask("i");
    assert!(said.starts_with("true [30, "), "{said}");
    let ups = t.times(SCL, Pin::Up);
    let shortest = ups.windows(2).map(|w| w[1] - w[0]).fold(1.0, f64::min);
    assert!((2.4e-6..2.6e-6).contains(&shortest), "{shortest}");
}

#[test]
fn bytes_go_round() {
    let mut t = Table::ready();
    assert_eq!(t.ask("s"), "[165, 60, 1]");
    let ups = t.times(19, Pin::High);
    assert_eq!(ups.len(), 24);
    close(ups[7] - ups[0], 7.0 / 4e6, 1e-6);
    assert_eq!(t.ask("S"), "sent");
    let ups = t.times(22, Pin::High);
    assert_eq!(ups.len(), 512);
    close((ups[511] - ups[0]) / 511.0, 1.0 / 32e6, 1e-6);
}

#[test]
fn small_parts_answer() {
    let mut t = Table::ready();
    assert_eq!(t.ask("t"), "100", "25 °C in quarters");
    assert_ne!(t.ask("r"), t.ask("r"));
    assert_eq!(t.ask("e"), "69c4e0d86a7b0430d8cdb78070b4c55a", "as FIPS 197 has it");
}

/// Four widths, twice, from memory: 20 steps of 1/16 µs for each period.
#[test]
fn a_wave_plays_its_steps() {
    let mut t = Table::ready();
    assert_eq!(t.ask("q"), "steps");
    let (up, down) = (t.times(STEPS, Pin::High), t.times(STEPS, Pin::Low));
    let long: Vec<f64> = up.iter().filter_map(|u| down.iter().find(|d| *d > u).map(|d| ((d - u) * 16e6).round())).collect();
    assert_eq!(long, [5.0, 15.0, 10.0, 5.0, 15.0, 10.0]);
    close(up[3] - up[0], 80.0 / 16e6, 1e-6);
}

#[test]
fn a_button_wakes_it() {
    let mut t = Table::ready();
    assert_eq!(t.ask("b"), "");
    assert_eq!(t.core.pin(MARK), Pin::High);
    t.core.set_level(BUTTON, false);
    t.run(0.002);
    assert_eq!((t.said().as_str(), t.core.pin(MARK)), ("pressed\r\n", Pin::Low));
}

#[test]
fn it_is_off_until_a_button_is_pressed() {
    let mut t = Table::ready();
    assert_eq!(t.ask("o"), "off");
    t.seen.clear();
    t.run(0.05);
    assert!(t.seen.is_empty(), "nothing goes on");
    assert!(t.core.charge().1 < 1e-6);
    t.core.set_level(BUTTON, false);
    t.run(0.01);
    assert_eq!(t.said(), "ready 10000\r\n", "it began again because of a pin");
}

#[test]
fn the_watchdog_bites() {
    let mut t = Table::ready();
    assert_eq!(t.ask("w"), "waits");
    t.run(0.015);
    assert_eq!(t.said(), "ready 2\r\n", "it began again because of the watchdog");
}

#[test]
fn it_writes_its_flash() {
    let mut t = Table::ready();
    let empty = [255; 4];
    assert_eq!(t.ask("F"), format!("{empty:?} {empty:?} [1, 2, 3, 4]"));
    // The flash keeps it without power.
    t.core.reset(true);
    t.run(0.01);
    assert_eq!(t.said(), "ready 0\r\n");
    assert_eq!(t.ask("F"), format!("[1, 2, 3, 4] {empty:?} [1, 2, 3, 4]"));
    // It clears the same page each time, and that is counted over a reset.
    assert_eq!((t.core.worn().most(), t.core.worn().places()), (2, 1));
}

#[test]
fn it_talks_over_usb() {
    let mut t = Table::ready();
    assert_eq!(t.ask("u"), "usb");
    // A computer needs some time until it has found it.
    t.run(0.3);
    assert_eq!(t.said(), "hello\r\n");
    assert_eq!(t.ask("so many words that they don't fit into one packet of 64 bytes, which is all"),
        "SO MANY WORDS THAT THEY DON'T FIT INTO ONE PACKET OF 64 BYTES, WHICH IS ALL");
    let ups = t.times(JOINED, Pin::High);
    close((ups[100] - ups[0]) / 100.0, 100e-6, 1e-9);
    let said = t.ask("bye.");
    assert!(said.contains("BYE.") && said.contains("over"), "{said}");
}

/// A board goes back a little in time when one of its parts changes its mind.
#[test]
fn it_goes_back() {
    let mut t = Table::ready();
    let kept = t.core.keep();
    let all = ["F", "a", "z", "s", "r"];
    let first = all.map(|l| t.ask(l));
    let worn = t.core.worn().most();
    let (seen, end) = (std::mem::take(&mut t.seen), t.core.now());
    t.core.go_back(&kept);
    t.pins = (0..48).map(|k| t.core.pin(k)).collect();
    assert_eq!(all.map(|l| t.ask(l)), first);
    assert_eq!((t.core.now(), t.seen.len()), (end, seen.len()));
    assert!(t.seen == seen);
    assert_eq!(t.core.worn().most(), worn, "what was taken back wears nothing");
}

#[test]
fn a_mistake_is_told() {
    let mut t = Table::ready();
    assert_eq!(t.ask("x"), "breaks");
    assert!(t.core.trouble().is_some(), "{:?}", t.core.trouble());
    assert_eq!(t.ask("0"), "", "it never comes back from there");
}

#[test]
fn other_files_are_refused() {
    let chip = Chip::of("NRF52832").unwrap();
    assert!(chip.start(&read(&[0xFF; 512]).unwrap(), None).is_err());
    let small = Chip::of("NRF52810").unwrap();
    let big = vec![0; 300_000];
    assert!(small.start(&read(&big).unwrap(), None).is_err_and(|e| e.contains("holds")));
}

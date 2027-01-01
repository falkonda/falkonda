//! Real programs on the two usual boards with an STM32F4, without the boards. `programs/f4` is their source:
//! `f4-pill.bin` for an STM32F411CE with a quartz of 25 MHz and its serial port over USB, `f4-nucleo.bin` for an
//! STM32F446RE with 8 MHz from outside and a serial port at PA2 and PA3. The lamp changes each millisecond, and PB6 is
//! high for a quarter of each. They answer the letters that come in.

use ecad_mcu::{Chip, Core, Kept, Pin, Reference, Source, Stop, read};

mod sensor;
use sensor::Sensor;

const WAVE: usize = 22;
const SCL: usize = 24;
const SDA: usize = 25;
const CLOCK: usize = 29;
const IN: usize = 30;
const OUT: usize = 31;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Board {
    Pill,
    Nucleo,
}
use Board::{Nucleo, Pill};

impl Board {
    fn start(self, quartz: Option<f64>) -> Core {
        let (chip, bytes) = match self {
            Pill => ("STM32F411CEU6", &include_bytes!("f4-pill.bin")[..]),
            Nucleo => ("STM32F446RET6", &include_bytes!("f4-nucleo.bin")[..]),
        };
        Chip::of(chip).unwrap().start(&read(bytes).unwrap(), quartz).unwrap()
    }

    fn quartz(self) -> f64 {
        if self == Pill { 25e6 } else { 8e6 }
    }

    fn hz(self) -> f64 {
        if self == Pill { 96e6 } else { 180e6 }
    }

    fn lamp(self) -> usize {
        if self == Pill { 45 } else { 5 }
    }

    fn button(self) -> usize {
        if self == Pill { 0 } else { 45 }
    }
}

struct Table {
    core: Core,
    sensor: Option<Sensor>,
    seen: Vec<(f64, usize, Pin)>,
    pins: Vec<Pin>,
    volts: f64,
}

impl Table {
    fn new(board: Board) -> Table {
        let core = board.start(Some(board.quartz()));
        let mut t = Table { core, sensor: None, seen: Vec::new(), pins: vec![Pin::Free; 48], volts: 0.0 };
        for pin in [3, SCL, SDA, board.button()] {
            t.core.set_level(pin, true);
        }
        t.core.watch((1 << 48) - 1);
        t
    }

    /// Up to where it answers. A computer takes a tenth of a second until it has found what was plugged in.
    fn ready(board: Board) -> Table {
        let mut t = Table::new(board);
        t.run(0.15);
        assert_eq!(t.said(), format!("ready e at {} MHz", board.hz() / 1e6));
        t.seen.clear();
        t
    }

    fn run(&mut self, seconds: f64) {
        let end = self.core.now() + seconds;
        loop {
            match self.core.run(end) {
                Stop::Time => return,
                Stop::Sample(source, reference) => {
                    assert_eq!(reference, Reference::Supply);
                    let volts = match source {
                        Source::Pin(1) => self.volts,
                        Source::Band => 1.21,
                        Source::Warmth => 0.76,
                        other => panic!("It asks for {other:?}."),
                    };
                    self.core.give(volts / 3.3);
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
                    self.core.set_level(IN, self.core.pin(OUT) == Pin::High);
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
        String::from_utf8(self.core.said()).unwrap().trim_end().to_owned()
    }

    fn ask(&mut self, letter: &str, seconds: f64) -> String {
        self.core.hear(letter.as_bytes());
        self.run(seconds);
        self.said()
    }
}

fn close(a: f64, b: f64, by: f64) {
    assert!((a / b - 1.0).abs() < by, "{a} is not {b}");
}

fn period(ups: &[f64]) -> f64 {
    (ups[ups.len() - 1] - ups[0]) / (ups.len() - 1) as f64
}

#[test]
fn they_blink_write_and_measure() {
    for board in [Pill, Nucleo] {
        let mut t = Table::ready(board);
        assert_eq!(t.core.hz(), board.hz());
        t.run(0.02);
        // An interrupt of the USB port may come between, so one edge is a few cycles late.
        close(period(&t.times(board.lamp(), Pin::High)), 2e-3, 1e-4);
        let (up, down) = (t.times(WAVE, Pin::High), t.times(WAVE, Pin::Low));
        close(period(&up), 1e-3, 1e-9);
        close(down.iter().find(|d| **d > up[2]).unwrap() - up[2], 250e-6, 1e-3);
        assert_eq!(t.ask("AB", 0.005), "B\nC");
        for volts in [0.0, 0.7, 1.65, 3.29] {
            t.volts = volts;
            let steps = |v: f64| (v / 3.3 * 4096.0) as u32;
            assert_eq!(t.ask("?", 0.005), format!("{} {} {}", steps(volts), steps(1.21), steps(0.76)));
        }
        // The unit for numbers with a point, and what is built on whole ones.
        assert_eq!(t.ask("f", 0.005), "1.4142135 0.53333336 0.909297");
        assert_eq!(t.core.trouble(), None);
        assert!(t.core.misses().is_empty(), "{:?}", t.core.misses());
    }
}

#[test]
fn they_speak_to_other_chips() {
    for board in [Pill, Nucleo] {
        let mut t = Table::ready(board);
        assert_eq!(t.ask("i", 0.005), "NoAcknowledge(Address)");
        t.sensor = Some(Sensor::new());
        t.seen.clear();
        assert_eq!(t.ask("i", 0.005), "1e");
        let ups = t.times(SCL, Pin::Free);
        let shortest = ups.windows(2).map(|w| w[1] - w[0]).fold(1.0, f64::min);
        assert!((2.4e-6..2.7e-6).contains(&shortest), "400 kHz, or a little less: {shortest}");
        t.seen.clear();
        assert_eq!(t.ask("s", 0.005), "a5 3c");
        assert_eq!(t.times(CLOCK, Pin::High).len(), 16);
    }
}

#[test]
fn a_button_interrupts() {
    for board in [Pill, Nucleo] {
        let mut t = Table::ready(board);
        assert_eq!(t.ask("b", 0.005), "0");
        for level in [false, true, false] {
            t.core.set_level(board.button(), level);
            t.run(0.001);
        }
        assert_eq!(t.ask("b", 0.005), "2", "only when it falls");
    }
}

/// The sheets give two seconds for 128 KB, as the program clears them eight bits at a time.
/// While a sector is cleared the flash gives no instructions, so the program stands, and its interrupts with it.
#[test]
fn a_program_writes_to_its_own_flash() {
    for board in [Pill, Nucleo] {
        let mut t = Table::ready(board);
        let before: u32 = t.ask("n", 0.005).parse().unwrap();
        let begun = t.core.now();
        let said = t.ask("e", 2.2);
        assert_eq!(said, "true 1 kept, too ff");
        let after: u32 = t.ask("n", 0.005).parse().unwrap();
        let stood = (t.core.now() - begun) - f64::from(after - before) * 1e-3;
        close(stood, 2.0, 0.05);
    }
}

#[test]
fn a_calendar_goes_into_the_next_year() {
    let mut t = Table::ready(Nucleo);
    assert!(t.ask("y", 1.2).starts_with("2027-01-01 0:00:00."));
}

#[test]
fn it_sleeps_deeply_until_its_calendar_wakes_it() {
    let mut t = Table::ready(Nucleo);
    t.run(0.01);
    let (_, works) = t.core.charge();
    assert!((20e-3..80e-3).contains(&works), "{works}");
    let begun = t.core.now();
    t.core.hear(b"z");
    t.run(0.02);
    let (_, sleeps) = t.core.charge();
    assert!(t.core.sleeps() && sleeps < 1e-3, "{sleeps}");
    t.seen.clear();
    t.run(0.02);
    assert!(t.seen.is_empty(), "its clock stands still, so nothing changes");
    t.run(0.03);
    // From its own clock again, and nothing was counted.
    assert_eq!(t.said(), "woke 0 0");
    assert!(t.core.now() - begun > 0.05);
}

#[test]
fn the_watchdog_bites() {
    let mut t = Table::ready(Nucleo);
    t.ask("w", 0.005);
    t.run(0.06);
    assert_eq!(t.said(), "ready 24 at 180 MHz");
}

#[test]
fn a_wrong_quartz_shows() {
    let mut core = Nucleo.start(Some(4e6));
    let _ = core.run(0.05);
    assert_eq!(core.hz(), 90e6);
    // Without one it waits for it for ever.
    let mut core = Nucleo.start(None);
    let _ = core.run(0.05);
    assert_eq!(core.hz(), 16e6);
}

#[test]
fn it_goes_back_in_time() {
    for board in [Pill, Nucleo] {
        let mut t = Table::ready(board);
        let kept: Kept = t.core.keep();
        let first = [t.ask("n", 0.0104), t.ask("e", 2.2)];
        t.core.go_back(&kept);
        assert_eq!([t.ask("n", 0.0104), t.ask("e", 2.2)], first);
    }
}

/// Without a computer at its USB port the program waits for one, and says nothing.
#[test]
fn nobody_is_at_the_usb_port() {
    let mut t = Table::new(Pill);
    t.core.plug(false);
    t.run(0.3);
    assert_eq!(t.said(), "");
    t.core.plug(true);
    t.run(0.15);
    assert_eq!(t.said(), "ready e at 96 MHz");
}

#[test]
fn a_mistake_is_told() {
    let mut t = Table::ready(Nucleo);
    assert_eq!(t.ask("x", 0.005), "");
    assert!(t.core.trouble().is_some_and(|w| w.contains("0x60000000")), "{:?}", t.core.trouble());
}

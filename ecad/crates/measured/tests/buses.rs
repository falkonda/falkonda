//! What lines say is read out of nothing but the lines.

use ecad_measured::bus::{Bus, Kind, Logic, find};
use ecad_measured::{Curve, Times};
use std::fmt::Write as _;

/// Lines that are moved step by step.
struct Wires {
    now: f64,
    lines: Vec<(&'static str, Vec<f64>, Vec<f32>)>,
}

impl Wires {
    fn new(names: &[(&'static str, bool)]) -> Wires {
        Wires { now: 1e-4, lines: names.iter().map(|(n, v)| (*n, vec![0.0], vec![f32::from(u8::from(*v))])).collect() }
    }

    fn set(&mut self, line: usize, v: bool) {
        let v = f32::from(u8::from(v));
        let own = &mut self.lines[line];
        if own.2.last() != Some(&v) {
            own.1.push(self.now);
            own.2.push(v);
        }
    }

    fn wait(&mut self, t: f64) {
        self.now += t;
    }

    fn logic(&self) -> Vec<Logic> {
        let of = |(name, times, values): &(&str, Vec<f64>, Vec<f32>)| {
            let times = times.iter().copied().chain([self.now + 1e-4]).collect();
            let values = values.iter().chain(values.last()).copied().collect();
            Logic::of(name, &Curve { times: Times::At(times), values, holds: true })
        };
        self.lines.iter().map(of).collect()
    }

    /// For other programs, if `BUSES` names a folder.
    fn save(&self, name: &str) {
        let Ok(folder) = std::env::var("BUSES") else { return };
        let mut out = "$timescale 10 ns $end\n".to_owned();
        self.lines.iter().enumerate().for_each(|(i, l)| { let _ = writeln!(out, "$var wire 1 {} {} $end", (b'!' + i as u8) as char, l.0); });
        out += "$enddefinitions $end\n";
        let mut all: Vec<(u64, usize, f32)> = Vec::new();
        for (i, l) in self.lines.iter().enumerate() {
            all.extend(l.1.iter().zip(&l.2).map(|(t, v)| ((t * 1e8).round() as u64, i, *v)));
        }
        all.sort_by_key(|a| a.0);
        all.iter().for_each(|(t, i, v)| { let _ = write!(out, "#{t} {v}{}\n", (b'!' + *i as u8) as char); });
        let _ = writeln!(out, "#{}", ((self.now + 1e-4) * 1e8) as u64);
        std::fs::write(format!("{folder}/{name}.vcd"), out).unwrap();
    }
}

fn texts(bus: &Bus) -> Vec<String> {
    bus.told().into_iter().map(|t| t.1).collect()
}

fn i2c_byte(w: &mut Wires, scl: usize, sda: usize, byte: u8, is_answered: bool) {
    let q = 2.5e-6 / 4.0;
    for i in 0..9 {
        w.set(sda, if i < 8 { byte >> (7 - i) & 1 == 1 } else { !is_answered });
        w.wait(q);
        w.set(scl, true);
        w.wait(2.0 * q);
        w.set(scl, false);
        w.wait(q);
    }
}

fn i2c(w: &mut Wires, all: &[&[u8]], is_answered: bool) {
    let q = 1e-6;
    for bytes in all {
        w.set(1, true);
        w.wait(q);
        w.set(0, true);
        w.wait(q);
        w.set(1, false);
        w.wait(q);
        w.set(0, false);
        w.wait(q);
        bytes.iter().enumerate().for_each(|(i, b)| i2c_byte(w, 0, 1, *b, is_answered && !(bytes[0] & 1 == 1 && i + 1 == bytes.len() && i > 0)));
    }
    w.set(1, false);
    w.wait(q);
    w.set(0, true);
    w.wait(q);
    w.set(1, true);
    w.wait(5e-5);
}

/// Nothing but noise, with an edge at nearly every sample, is no bus and takes no time.
#[test]
fn noise_is_read_quickly() {
    let mut seed = 1u32;
    let volts: Vec<f64> = (0..400_000).map(|_| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        if seed >> 31 == 1 { 0.16 } else { -0.08 }
    }).collect();
    let line = Logic::of("CH2", &Curve::of((0..400_000).map(|i| 1e-9 * f64::from(i)).collect(), &volts));
    assert!(line.edges().len() > 100_000);
    let begun = std::time::Instant::now();
    assert!(find(&[line]).is_empty());
    assert!(begun.elapsed().as_secs() < 5, "{:?}", begun.elapsed());
}

#[test]
fn a_two_wire_bus_is_read() {
    for names in [[("SCL", true), ("SDA", true)], [("D0", true), ("D1", true)]] {
        let mut w = Wires::new(&names);
        i2c(&mut w, &[&[0x76 << 1, 0xd0], &[0x76 << 1 | 1, 0x58]], true);
        i2c(&mut w, &[&[0x3c << 1, 0x00, 0xae, 0xff]], true);
        i2c(&mut w, &[&[0x50 << 1]], false);
        w.save("i2c");
        let found = find(&w.logic());
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].kind, &found[0].lines[..], found[0].says.english()), (Kind::I2c, &[0, 1][..], "400 kHz"));
        assert_eq!(texts(&found[0]), ["write 0x76: D0, read 0x76: 58", "write 0x3C: 00 AE FF", "write 0x50, nobody answers"]);
    }
}

fn spi(mode: u8, names: [(&'static str, bool); 4], all: &[(&[u8], &[u8])]) -> Wires {
    let (rests_high, reads_second) = (mode & 2 == 2, mode & 1 == 1);
    let mut w = Wires::new(&names);
    w.lines[0].2[0] = f32::from(u8::from(rests_high));
    let half = 1e-7;
    for (out, back) in all {
        w.set(3, false);
        w.wait(half);
        for (a, b) in out.iter().zip(*back) {
            for i in (0..8).rev() {
                let put = |w: &mut Wires| { w.set(1, a >> i & 1 == 1); w.set(2, b >> i & 1 == 1); };
                if !reads_second {
                    put(&mut w);
                    w.wait(half);
                    w.set(0, !rests_high);
                    w.wait(half);
                    w.set(0, rests_high);
                } else {
                    w.set(0, !rests_high);
                    put(&mut w);
                    w.wait(half);
                    w.set(0, rests_high);
                    w.wait(half);
                }
            }
        }
        w.wait(half);
        w.set(3, true);
        w.wait(3e-6);
    }
    w
}

#[test]
fn a_bus_with_a_clock_is_read_in_all_four_modes() {
    let all: [(&[u8], &[u8]); 3] = [(&[0x9f, 0, 0, 0], &[0xff, 0xef, 0x40, 0x18]), (&[0x03, 0x12, 0x34], &[0, 0x55, 0xaa]), (&[0xc7], &[0x81])];
    for mode in 0..4 {
        let w = spi(mode, [("SCK", false), ("MOSI", false), ("MISO", false), ("CS", true)], &all);
        w.save(&format!("spi{mode}"));
        let found = find(&w.logic());
        assert_eq!(found.len(), 1, "{mode}: {found:?}");
        assert_eq!((found[0].kind, &found[0].lines[..]), (Kind::Spi, &[0, 1, 2, 3][..]), "{mode}");
        assert_eq!(texts(&found[0]), ["MOSI 9F 00 00 00, MISO FF EF 40 18", "MOSI 03 12 34, MISO 00 55 AA", "MOSI C7, MISO 81"], "{mode}");
    }
}

fn serial(pace: f64, text: &[u8], parity: Option<bool>) -> Wires {
    let mut w = Wires::new(&[("CH1", true)]);
    for (i, b) in text.iter().enumerate() {
        w.set(0, false);
        w.wait(1.0 / pace);
        (0..8).for_each(|i| { w.set(0, b >> i & 1 == 1); w.wait(1.0 / pace); });
        if let Some(odd) = parity {
            w.set(0, (b.count_ones() % 2 == 1) != odd);
            w.wait(1.0 / pace);
        }
        w.set(0, true);
        w.wait(if i % 7 == 6 { 3.5 } else { 1.0 } / pace);
    }
    w
}

#[test]
fn a_serial_port_is_read_at_any_pace() {
    let text = b"T=21.5 C\r\nReady for the next one\r\n";
    for (pace, parity, says) in [(9600.0, None, "9600 baud, 8 bits, no parity"), (115_200.0, None, "115200 baud, 8 bits, no parity"), (1e6 / 1.02, None, "1000000 baud, 8 bits, no parity"),
        (19200.0, Some(false), "19200 baud, 8 bits, even parity"), (57600.0, Some(true), "57600 baud, 8 bits, odd parity")] {
        let w = serial(pace, text, parity);
        w.save(&format!("serial{pace:.0}"));
        let found = find(&w.logic());
        assert_eq!(found.len(), 1, "{pace}: {found:?}");
        assert_eq!(found[0].says, says);
        assert_eq!(texts(&found[0]), ["\"T=21.5 C\"", "\"Ready for the next one\""]);
    }
}

/// A signal that dims a lamp says nothing.
#[test]
fn what_only_repeats_is_no_bus() {
    let mut w = Wires::new(&[("PWM", true), ("CLK", false)]);
    for _ in 0..300 {
        for (i, v) in [(0, false), (1, true), (0, true), (1, false)] {
            w.set(i, v);
            w.wait(25e-6);
        }
    }
    assert!(find(&w.logic()).is_empty(), "{:?}", find(&w.logic()));
}

//! Curves that were moved, scaled and made noisy on purpose are found again.

use ecad_measured::line_up::{Fit, Simulated, line_up};
use ecad_measured::{Channel, Curve, Measured, Times, Unit};

/// Numbers that look like chance and are the same each time.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    /// As noise is, with a width of one.
    fn noise(&mut self) -> f64 {
        (-2.0 * self.next().max(1e-300).ln()).sqrt() * (std::f64::consts::TAU * self.next()).cos()
    }
}

/// A serial line with letters, whose edges are rounded, from 0 to `long`.
fn serial(text: &[u8], bit: f64, begin: f64, long: f64, tau: f64) -> Curve {
    let mut bits = Vec::new();
    for b in text {
        bits.push(false);
        (0..8).for_each(|i| bits.push(b >> i & 1 == 1));
        bits.extend([true; 3]);
    }
    let count = (long / bit * 40.0) as usize;
    let step = long / count as f64;
    let (mut times, mut values, mut v) = (Vec::new(), Vec::new(), 3.3);
    for i in 0..count {
        let t = i as f64 * step;
        let place = (t - begin) / bit;
        let is_high = place < 0.0 || bits.get(place as usize).copied().unwrap_or(true);
        v += (if is_high { 3.3 } else { 0.0 } - v) * (step / tau).min(1.0);
        times.push(t);
        values.push(v);
    }
    Curve::of(times, &values)
}

fn decay(volts: f64, tau: f64, hertz: f64, long: f64) -> Curve {
    let count = 20_000;
    let times: Vec<f64> = (0..count).map(|i| long * f64::from(i) / f64::from(count)).collect();
    let of = |t: &f64| if *t < 0.1 * long { 0.0 } else { volts * (1.0 - (-(t - 0.1 * long) / tau).exp() * (std::f64::consts::TAU * hertz * (t - 0.1 * long)).cos()) };
    let values: Vec<f64> = times.iter().map(of).collect();
    Curve::of(times, &values)
}

struct Made {
    shift: f64,
    pace: f64,
    gain: f64,
    offset: f64,
    noise: f64,
}

/// What an instrument would see from `from` to `to` of its own time.
fn seen(curve: &Curve, made: &Made, from: f64, to: f64, count: usize, dice: &mut Dice) -> Curve {
    let step = (to - from) / count as f64;
    let at = |i: usize| made.gain * curve.at(made.shift + made.pace * (from + step * i as f64)) + made.offset;
    let values = (0..count).map(|i| (at(i) + made.noise * dice.noise()) as f32).collect();
    Curve { times: Times::Even { start: from, step }, values, holds: false }
}

fn volts(name: &str, curve: Curve) -> Channel {
    Channel { name: name.into(), unit: Unit::Volts, curve }
}

/// Everything within 1 %. The shift is judged by the time that is seen, which is the least that anybody sees.
fn check(fit: &Fit, made: &Made, signal: usize, detail: f64) {
    let p = &fit.pairs[0];
    let near = |a: f64, b: f64, what: &str| assert!((a / b - 1.0).abs() < 0.01, "{what}: {a} instead of {b}, {fit:?}");
    assert_eq!(p.signal, signal, "{fit:?}");
    near(p.gain, made.gain, "gain");
    near(fit.pace, made.pace, "pace");
    assert!((fit.shift - made.shift).abs() < 0.01 * detail, "shift {} instead of {}, {fit:?}", fit.shift, made.shift);
    near(p.noise, made.noise, "noise");
    assert!((p.offset - made.offset).abs() < 0.01 * 3.3, "offset {} instead of {}", p.offset, made.offset);
}

/// A bus that says something is found among others without names.
#[test]
fn a_serial_line_is_found_with_its_shift_scale_and_noise() {
    let bit = 1.0 / 115_200.0;
    let long = 5e-3;
    let texts: [&[u8]; 3] = [b"Hello, world 0123456789", b"T=21.5 C, 1013 hPa", b"\x01\x80\xff\x00abc"];
    let signals: Vec<Simulated> = texts.iter().enumerate().map(|(i, t)| {
        Simulated { name: format!("/N{i}"), curve: serial(t, bit, 4e-4 * (1 + i) as f64, long, 3e-7) }
    }).collect();
    let mut dice = Dice(7);
    for (i, (gain, offset, noise, shift)) in [(1.0, 0.0, 0.03, 2.1234e-3), (0.8, 0.2, 0.05, 1.5e-3), (0.1, 0.0, 0.004, 2.9e-3), (1.25, -0.3, 0.2, 2.5e-3)].into_iter().enumerate() {
        let made = Made { shift, pace: 1.0, gain, offset, noise };
        let own = seen(&signals[i % 3].curve, &made, -1.5e-3, 1.5e-3, 60_000, &mut dice);
        let measured = Measured { channels: vec![volts("CH1", own)], ..Measured::default() };
        check(&line_up(&measured, &signals, &[]).unwrap(), &made, i % 3, bit);
    }
}

/// The clock of a cheap board is off by up to some percent.
#[test]
fn another_pace_is_found() {
    let bit = 1.0 / 9600.0;
    let signals = [Simulated { name: "/TX".into(), curve: serial(b"The quick brown fox jumps over the lazy dog", bit, 3e-3, 60e-3, 1e-6) }];
    for pace in [1.0004, 0.985, 1.03] {
        let made = Made { shift: 20e-3, pace, gain: 1.0, offset: 0.0, noise: 0.02 };
        let own = seen(&signals[0].curve, &made, -15e-3, 30e-3, 50_000, &mut Dice(3));
        let measured = Measured { channels: vec![volts("CH1", own)], ..Measured::default() };
        let fit = line_up(&measured, &signals, &[]).unwrap();
        check(&fit, &made, 0, bit);
        assert!((fit.pace - pace).abs() < 2e-5, "{} instead of {pace}", fit.pace);
    }
}

/// A supply that rings when it comes up.
#[test]
fn a_single_step_is_found() {
    let signals = [
        Simulated { name: "V(/OUT)".into(), curve: decay(5.0, 2e-5, 6e4, 1e-3) },
        Simulated { name: "V(/IN)".into(), curve: decay(12.0, 1e-6, 0.0, 1e-3) },
    ];
    let made = Made { shift: 1.3e-4, pace: 1.0, gain: 0.95, offset: 0.02, noise: 0.03 };
    let own = seen(&signals[0].curve, &made, -1e-4, 2e-4, 50_000, &mut Dice(11));
    let measured = Measured { channels: vec![volts("CH1", own)], ..Measured::default() };
    check(&line_up(&measured, &signals, &[]).unwrap(), &made, 0, 1.0 / 6e4);
}

/// What stands still is compared if its name says what it is, and otherwise left out.
#[test]
fn a_steady_supply_needs_a_name() {
    let flat = |v: f64| Curve::of(vec![0.0, 1.0], &[v, v]);
    let signals = [Simulated { name: "+3V3".into(), curve: flat(3.3) }];
    let of = |name: &str| Measured { channels: vec![volts(name, flat(3.21))], ..Measured::default() };
    let fit = line_up(&of("+3v3"), &signals, &[]).unwrap();
    assert!((fit.pairs[0].offset + 0.09).abs() < 1e-4 && fit.pairs[0].alike.is_none());
    assert!(line_up(&of("CH1"), &signals, &[]).unwrap_err().contains("CH1=/OUT"));
    assert_eq!(line_up(&of("CH1"), &signals, &[(0, 0)]).unwrap().pairs.len(), 1);
}

/// What has nothing to do with the board isn't laid over it.
#[test]
fn something_else_is_not_taken_for_it() {
    let bit = 1.0 / 115_200.0;
    let signals = [Simulated { name: "/TX".into(), curve: serial(b"Hello, world 0123456789", bit, 4e-4, 5e-3, 3e-7) }];
    let made = Made { shift: 0.0, pace: 1.0, gain: 1.0, offset: 0.0, noise: 0.05 };
    let other = seen(&decay(3.0, 1e-3, 300.0, 5e-3), &made, 0.0, 5e-3, 50_000, &mut Dice(5));
    let measured = Measured { channels: vec![volts("CH1", other)], ..Measured::default() };
    assert!(line_up(&measured, &signals, &[]).is_err());
}

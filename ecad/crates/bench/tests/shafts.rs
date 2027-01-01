//! Motors that move something outside of the board, against what mechanics says.

mod common;
#[path = "common/table.rs"]
mod table;

use common::{part, two};
use ecad_bench::{Burden, Shaft, Sort, Told, Touch};
use std::f64::consts::PI;
use table::{Table, close, plug};

/// A chip by its pins, as `1 VM=+12V`.
fn chip(name: &str, value: &str, pins: &str) -> String {
    let pin = |p: &'static str| p;
    let pads: Vec<_> = pins
        .split(',')
        .map(|p| {
            let (number, rest) = p.trim().split_once(' ').unwrap();
            let (pin, net) = rest.split_once('=').unwrap();
            let is_supply = net.starts_with('+') || net == "GND";
            (number, net, pin, if is_supply { "power_in" } else { "bidirectional" })
        })
        .collect();
    part(pin("Package_SO:SOIC"), name, value, &pads)
}

fn header(nets: &[&str]) -> String {
    let numbers: Vec<String> = (1..=nets.len()).map(|k| k.to_string()).collect();
    let pads: Vec<_> = numbers.iter().zip(nets).map(|(k, n)| (k.as_str(), *n, "", "passive")).collect();
    part("Connector_PinHeader_2.54mm:PinHeader", "J3", "Header", &pads)
}

fn knob(name: &str, net: &str) -> String {
    let pads = [("1", "GND", "1", "passive"), ("2", net, "2", "passive"), ("3", "+5V", "3", "passive")];
    part("Potentiometer_THT:Potentiometer", name, "1k", &pads)
}

fn logic_plug() -> String {
    two("Connector_BarrelJack:BarrelJack", "J2", "5V", "+5V", "GND")
}

const DRV8833: &str = "1 ~{SLEEP}=+5V,2 AOUT1=/A,3 AISEN=GND,4 AOUT2=/B,5 BOUT2=/D,6 BISEN=GND,7 BOUT1=/C,\
    9 BIN1=/Z,10 BIN2=/W,13 GND=GND,12 VM=+12V,16 AIN1=/X,15 AIN2=/Y";

/// The usual motor for 12 V: 1.8 A when it stands and 200 turns a minute, behind a bridge.
fn plain() -> Table {
    let parts = [
        plug("12V"), logic_plug(), chip("U1", "DRV8833PW", DRV8833), header(&["/A", "/B"]),
        knob("RV1", "/X"), knob("RV2", "/Y"),
    ];
    Table::joined(&parts, &["J3"])
}

const TOP: f64 = 200.0 * PI / 30.0;
/// Volts for a radian a second, and Nm for an ampere.
const K: f64 = 12.0 * 0.92 / TOP;
const MOST: f64 = 1.8 * K;
const DRY: f64 = 0.08 * MOST;
/// Its own mass, from the 30 ms in which it comes to speed.
const OWN: f64 = 0.03 / (12.0 / 1.8) * K * K;

impl Table {
    fn drive(&mut self, to: [f64; 2]) {
        let is_knob = |h: &ecad_bench::Hand| h.touch == Touch::Knob;
        let all: Vec<usize> = (0..).zip(self.live.hands()).filter(|h| is_knob(&h.1)).map(|h| h.0).collect();
        all.into_iter().zip(to).for_each(|(hand, to)| self.live.set(hand, to));
    }

    fn shaft(&self) -> Shaft {
        let all = self.live.shafts();
        assert_eq!(all.len(), 1, "{all:?}");
        all[0]
    }

    fn bears(&mut self, burden: Burden) {
        let part = self.shaft().part;
        assert!(self.live.burden(part, burden));
    }

    fn amps(&mut self) -> f64 {
        self.run(0.02);
        self.live.motors()[0].amps
    }
}

#[test]
fn a_shaft_without_a_burden_turns_as_any_motor() {
    let mut t = plain();
    let shaft = t.shaft();
    assert_eq!((shaft.sort, shaft.angle), (Sort::Plain, 0.0));
    close(shaft.most, MOST, 1e-6);
    t.drive([1.0, 0.0]);
    t.run(0.4);
    let speed = t.shaft().speed;
    close(speed, TOP * (12.0 - 0.08 * 1.8 * (12.0 / 1.8 + 0.36)) / (12.0 * 0.92), 0.01);
    let before = t.shaft().angle;
    t.run(0.1);
    close(t.shaft().angle - before, 0.1 * speed, 0.01);
}

/// What pulls at it is a torque, and the same current makes it in either way.
#[test]
fn a_weight_takes_current_and_gives_it_back() {
    let mut t = plain();
    let pull = 0.4 * MOST;
    t.bears(Burden { torque: -pull, ..Burden::default() });
    t.drive([1.0, 0.0]);
    t.run(0.5);
    let (up, speed) = (t.amps(), t.shaft().speed);
    close(up, (pull + DRY) / K, 0.01);
    // What comes in goes into warmth, the weight and what brakes.
    let volts = t.volts("/A") - t.volts("/B");
    close(volts * up, up * up * 12.0 / 1.8 + (pull + DRY) * speed, 0.02);
    t.drive([0.0, 1.0]);
    t.run(0.5);
    close(t.amps(), (pull - DRY) / K, 0.02);
    assert!(t.shaft().speed < -speed);
}

#[test]
fn friction_holds_what_stands_and_no_more() {
    // Without current through its coils, as its plug is pulled.
    let rest = |torque: f64, friction: f64, seconds: f64| {
        let mut t = plain();
        let hands = t.live.hands();
        let own = hands.iter().rposition(|h| h.touch == Touch::Plug && h.part == Some(t.shaft().part)).unwrap();
        t.live.set(own, 0.0);
        t.bears(Burden { torque, friction, ..Burden::default() });
        t.run(seconds);
        t.shaft()
    };
    for torque in [0.95 * DRY, -0.95 * DRY] {
        let held = rest(torque, 0.0, 10.0);
        assert!(held.angle.abs() < 0.1 && held.speed.abs() < 1e-3, "{held:?}");
    }
    // More of it: it falls as a mass does, and with a brake it stands.
    let fall = rest(3.0 * DRY, 0.0, 0.3);
    close(fall.speed, 2.0 * DRY / OWN * 0.3, 0.05);
    let held = rest(3.0 * DRY, 2.2 * DRY, 5.0);
    assert!(held.angle.abs() < 0.2 && held.speed.abs() < 1e-3, "{held:?}");
}

#[test]
fn a_mass_takes_its_time() {
    let ohms = 12.0 / 1.8 + 0.36;
    for times in [0.0, 1.0, 9.0] {
        let mut t = plain();
        t.bears(Burden { inertia: times * OWN, ..Burden::default() });
        t.drive([1.0, 0.0]);
        // 63 % of its speed after the time in which the coil brings all of it there.
        let slow = (1.0 + times) * OWN * ohms / (K * K);
        t.run(slow);
        let part = t.shaft().speed;
        t.run(8.0 * slow);
        close(part / t.shaft().speed, 1.0 - (-1.0_f64).exp(), 0.03);
    }
}

#[test]
fn at_an_end_it_stands_and_goes_back_at_once() {
    let mut t = plain();
    t.drive([1.0, 0.0]);
    t.run(0.4);
    t.bears(Burden { ends: [false, true], ..Burden::default() });
    let at = t.shaft().angle;
    t.run(0.1);
    let shaft = t.shaft();
    assert!(shaft.speed.abs() < 1e-3 * TOP && (shaft.angle - at).abs() < 0.05, "{shaft:?}, was at {at}");
    // It takes the most, as when it is stuck.
    close(t.amps(), 12.0 / (12.0 / 1.8 + 0.36), 0.02);
    t.run(5.0);
    assert!((t.shaft().angle - at).abs() < 0.05);
    t.drive([0.0, 1.0]);
    t.run(0.4);
    assert!(t.shaft().speed < -0.9 * TOP, "{:?}", t.shaft());
}

/// A servo is slower with a load, and stands with one that it can't move.
#[test]
fn a_servo_lifts_what_it_can() {
    let parts = [
        logic_plug(), chip("U1", "PIC16F18446", "1 VDD=+5V,20 VSS=GND,2 RA5=/S"),
        part("Connector_PinHeader_2.54mm:PinHeader", "J3", "Servo MG996R", &[
            ("1", "/S", "", "passive"), ("2", "+5V", "", "passive"), ("3", "GND", "", "passive"),
        ]),
    ];
    let goes = |torque: f64, ends: [bool; 2]| {
        let mut t = Table::new(&parts);
        t.run(0.05);
        assert_eq!((t.shaft().sort, t.shaft().most), (Sort::Servo, 0.92));
        t.bears(Burden { torque, ends, ..Burden::default() });
        t.live.tell(0, Told::Blinks { hertz: 50.0, high: 0.12 });
        t.run(0.1);
        let from = t.shaft();
        // whatever hangs on it, the pulses ask for the same
        close(from.asked, PI, 1e-3);
        t.run(0.02);
        ((t.shaft().angle - from.angle) / 0.02 * 180.0 / PI, t.live.motors()[0].amps)
    };
    close(goes(0.0, [false; 2]).0, 600.0, 0.01);
    close(goes(-0.46, [false; 2]).0, 300.0, 0.01);
    close(goes(0.46, [false; 2]).0, 600.0, 0.01);
    assert_eq!(goes(-1.0, [false; 2]), (0.0, 0.7));
    assert_eq!(goes(0.0, [false, true]), (0.0, 0.7));
}

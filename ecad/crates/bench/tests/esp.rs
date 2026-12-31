//! Ready boards with an ESP32. The program is that of the tests of `ecad-mcu`: a wave of 1 kHz, a quarter of it high,
//! a colour lamp, and answers to the letters that it hears.

mod common;
#[path = "common/table.rs"]
mod table;

use common::part;
use ecad_bench::read_firmware;
use table::{Table, close, period, resistor};

const C3: &[u8] = include_bytes!("../../mcu/tests/c3.elf");
const C6: &[u8] = include_bytes!("../../mcu/tests/c6.elf");
const H2: &[u8] = include_bytes!("../../mcu/tests/h2.elf");
const FIRST: &[u8] = include_bytes!("../../mcu/tests/esp32.elf");
const S2: &[u8] = include_bytes!("../../mcu/tests/s2.elf");
const S3: &[u8] = include_bytes!("../../mcu/tests/s3.elf");

/// A board with these pins on another one, half a supply at one of them and its wave at another.
fn table(value: &str, program: &[u8], pins: &[(&str, &str)]) -> Table {
    let own = |name: &str| pins.iter().find(|p| p.0 == name).map_or("", |p| p.1);
    let names = ["5V", "GND", "3V3", "D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "D10", "10", "15", "2", "13", "34", "25", "17"];
    let numbers: Vec<String> = (1..=names.len()).map(|n| n.to_string()).collect();
    let pads: Vec<_> =
        numbers.iter().zip(names).map(|(number, name)| (&**number, own(name), name, "passive")).collect();
    let mut t = Table::new(&[
        part("Module:Board", "U1", value, &pads),
        resistor("R1", "10k", "/HALF", "+3.3V"),
        resistor("R2", "10k", "/HALF", "GND"),
        resistor("R3", "100k", "/WAVE", "GND"),
        resistor("R4", "100k", "/ANY", "GND"),
    ]);
    let part = t.live.processors()[0].part;
    t.live.load(part, &read_firmware(program).unwrap()).unwrap();
    t.run(0.4);
    assert!(said(&mut t).ends_with("ready Some(1)\r\n"));
    t
}

fn said(t: &mut Table) -> String {
    let part = t.live.processors()[0].part;
    String::from_utf8_lossy(&t.live.said(part)).into_owned()
}

fn ask(t: &mut Table, letter: &[u8]) -> String {
    let part = t.live.processors()[0].part;
    t.live.say(part, letter);
    t.run(0.01);
    said(t).trim_end().to_owned()
}

fn waves_and_reads(t: &mut Table) {
    waves_and_says(t, |n| n);
}

/// `turn` makes millivolts of what the program says.
fn waves_and_says(t: &mut Table, turn: fn(f64) -> f64) {
    close(t.volts("+3.3V"), 3.3, 0.01);
    let [up, _] = t.edges("/WAVE", 1.6, 0.01);
    close(period(&up), 1e-3, 1e-4);
    let got = turn(ask(t, b"a").parse().unwrap());
    assert!((got - 1e3 * t.volts("/HALF")).abs() < 15.0, "{got}");
}

/// The lamp of a XIAO ESP32-C6 shines while GPIO15 is low, a quarter of the time not. Nothing of that pin comes out.
#[test]
fn a_small_board_blinks_and_reads() {
    let pins = [("GND", "GND"), ("3V3", "+3.3V"), ("D2", "/HALF"), ("D10", "/WAVE")];
    let mut t = table("XIAO-ESP32-C6", C6, &pins);
    let got: f64 = ask(&mut t, b"a").parse().unwrap();
    assert!((got - 1e3 * t.volts("/HALF")).abs() < 15.0, "{got}");
    t.run(0.02);
    let own = t.live.lights()[0];
    // Three quarters of the time 1.3 V over a thousand ohms.
    assert!((0.8e-3..1.1e-3).contains(&own.amps), "{}", own.amps);
}

/// With names that are only numbers, and a lamp for all colours at GPIO10, which comes out as well. On this board it
/// is told red first, and the program says green first, as most lamps need it: so what it calls red is green.
#[test]
fn a_colour_lamp_on_a_board_shines() {
    let pins = [("GND", "GND"), ("3V3", "+3.3V"), ("D2", "/HALF"), ("D8", "/WAVE")];
    let mut t = table("ESP32-C3-Zero", C3, &pins);
    let light = |t: &Table| (t.live.lights()[0].amps, t.live.lights()[0].colour);
    assert_eq!(light(&t).0, 0.0);
    assert_eq!(ask(&mut t, b"p"), "red");
    t.run(0.01);
    let (amps, colour) = light(&t);
    assert!(amps > 1e-3 && colour == [0, 255, 0], "{amps} {colour:?}");
}

/// By the names of the board: D0 of a XIAO ESP32-C3 is GPIO2.
#[test]
fn names_of_the_board_lead_to_its_pins() {
    let pins = [("GND", "GND"), ("3V3", "+3.3V"), ("D0", "/HALF"), ("D8", "/WAVE")];
    waves_and_reads(&mut table("XIAO_ESP32C3", C3, &pins));
}

/// A board with an ESP32-H2: its pins are plain numbers, and its colour lamp is at GPIO8.
#[test]
fn a_board_with_an_h2_blinks_and_reads() {
    let pins = [("GND", "GND"), ("3V3", "+3.3V"), ("2", "/HALF"), ("13", "/WAVE")];
    let mut t = table("ESP32-H2-DevKitM-1", H2, &pins);
    waves_and_reads(&mut t);
    assert_eq!(ask(&mut t, b"p"), "red");
    t.run(0.01);
    assert_eq!(t.live.lights()[0].colour, [255, 0, 0]);
}

/// Boards with an ESP32-S3: D1 of a XIAO is GPIO2, and one with plain numbers and a colour lamp at GPIO48.
#[test]
fn boards_with_an_s3_blink_and_read() {
    let mut t = table("XIAO_ESP32S3", S3, &[("GND", "GND"), ("3V3", "+3.3V"), ("D1", "/HALF")]);
    let got: f64 = ask(&mut t, b"a").parse().unwrap();
    assert!((got - 1e3 * t.volts("/HALF")).abs() < 15.0, "{got}");
    let pins = [("GND", "GND"), ("3V3", "+3.3V"), ("2", "/HALF"), ("15", "/WAVE")];
    let mut t = table("ESP32-S3-DevKitC-1", S3, &pins);
    waves_and_reads(&mut t);
    assert_eq!(ask(&mut t, b"p"), "red");
    t.run(0.01);
    assert_eq!(t.live.lights()[0].colour, [255, 0, 0]);
}

/// Boards with a first ESP32: one says `D2` for GPIO2, where its blue lamp is, and the kit of Espressif for GPIO9. The
/// pin at GPIO25 gives any voltage.
#[test]
fn boards_with_a_first_esp32_blink_read_and_give_a_voltage() {
    let pins = [("GND", "GND"), ("3V3", "+3.3V"), ("34", "/HALF"), ("15", "/WAVE"), ("25", "/ANY")];
    // The program says the number itself, so this is the line of Espressif for its converter.
    let turn = |n: f64| n * 1100.0 * 196602.0 / 4095.0 / 65536.0 + 142.0;
    for name in ["ESP32-DevKit-V1", "ESP32-DevKitC-32E"] {
        let mut t = table(name, FIRST, &pins);
        waves_and_says(&mut t, turn);
        assert!(t.volts("/ANY") < 0.05);
        assert_eq!(ask(&mut t, b"v"), "given");
        close(t.volts("/ANY"), 3.3 * 100.0 / 255.0, 0.01);
    }
}

/// A LOLIN S2 mini shines by a high GPIO15, and a kit of Espressif has its colour lamp at GPIO18, where the program sends
/// nothing. The pin at GPIO17 gives any voltage.
#[test]
fn boards_with_an_s2_blink_read_and_give_a_voltage() {
    // The typical numbers at 250 mV and at 2 V.
    let turn = |n: f64| 250.0 + (n - 701.0) * 1750.0 / (6209.0 - 701.0);
    let pins = [("GND", "GND"), ("3V3", "+3.3V"), ("2", "/HALF"), ("15", "/WAVE"), ("17", "/ANY")];
    let mut t = table("LOLIN_S2_Mini", S2, &pins);
    waves_and_says(&mut t, turn);
    assert_eq!(ask(&mut t, b"v"), "given");
    close(t.volts("/ANY"), 3.3 * 100.0 / 255.0, 0.01);
    t.run(0.02);
    // A quarter of the time 0.5 V over a thousand ohms.
    let own = t.live.lights()[0].amps;
    assert!((0.05e-3..0.3e-3).contains(&own), "{own}");
    let mut t = table("ESP32-S2-DevKitC-1", S2, &pins);
    waves_and_says(&mut t, turn);
    assert_eq!(t.live.lights()[0].amps, 0.0);
}

/// Two boards on one, of which one looks for the other over Bluetooth. The programs are Espressif's examples Client and
/// Server for the Arduino core, which aren't in the repository: `ECAD_CLIENT` and `ECAD_SERVER` say where they are,
/// for the ESP32-C6, and `ECAD_SERVER_H2` for the ESP32-H2.
#[test]
#[ignore = "needs three programs that aren't in the repository"]
fn two_chips_find_each_other() {
    finds("XIAO-ESP32-C6", "ECAD_SERVER");
    finds("ESP32-H2-DevKitM-1", "ECAD_SERVER_H2");
}

fn finds(other: &str, server: &str) {
    let program = |name: &str| read_firmware(&std::fs::read(std::env::var(name).unwrap()).unwrap()).unwrap();
    let names = ["5V", "GND", "3V3", "D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "D10"];
    let numbers: Vec<String> = (1..=names.len()).map(|n| n.to_string()).collect();
    let net = |name: &str| match name {
        "GND" => "GND",
        "3V3" => "+3.3V",
        _ => "",
    };
    let pads: Vec<_> = numbers.iter().zip(names).map(|(n, name)| (&**n, net(name), name, "passive")).collect();
    let [a, b] = [("U1", "XIAO-ESP32-C6"), ("U2", other)].map(|(name, board)| part("Module:Board", name, board, &pads));
    let mut t = Table::new(&[a, b, resistor("R1", "10k", "+3.3V", "GND")]);
    let parts: Vec<u32> = t.live.processors().iter().map(|p| p.part).collect();
    t.live.load(parts[0], &program("ECAD_CLIENT")).unwrap();
    t.live.load(parts[1], &program(server)).unwrap();
    t.run(6.0);
    let said = |t: &mut Table, k: usize| String::from_utf8_lossy(&t.live.said(parts[k])).into_owned();
    let client = said(&mut t, 0);
    println!("{client}\n{}", said(&mut t, 1));
    assert!(client.contains("Connected"), "{other}");
    assert_eq!(t.live.joined_chips(), [(parts[0], parts[1])]);
    assert!(!t.live.sensors()[0].is_near);
}

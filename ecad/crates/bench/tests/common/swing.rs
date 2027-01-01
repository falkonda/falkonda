//! Ready boards with a program for a debugger: one pin loads a capacitor, another one looks at it. See
//! `crates/mcu/tests/programs/debug`.
#![allow(dead_code)]

use super::common::part;
use super::table::{Table, capacitor, resistor};
use ecad_bench::read_firmware;

pub const ARM: &[u8] = include_bytes!("../../../mcu/tests/swing-arm.elf");
pub const RISC: &[u8] = include_bytes!("../../../mcu/tests/swing-risc.elf");

/// Where the program keeps what it saw: how often, all times in one number, the last four, and milliseconds.
pub const SEEN: [u32; 2] = [0x2000_0000, 0x3FC9_1000];
/// The function that writes there, and the loop that waits for the pin.
pub const ADD: [u32; 2] = [0x0800_0044, 0x4038_0008];

/// A Blue Pill, or an ESP32-C3, with the program in it. `/OUT` is the pin that switches, `/RC` the one that looks.
pub fn swing(is_risc: bool) -> Table {
    // As they are printed on the boards. On the second one D2 is GPIO4 and D3 is GPIO5.
    let (value, program, names) = match is_risc {
        false => (
            "BluePill",
            ARM,
            "B12 B13 B14 B15 A8 A9 A10 A11 A12 A15 B3 B4 B5 B6 B7 B8 B9 5V GND 3.3V VBAT C13 C14 C15 A0 A1 A2 A3 A4 A5 A6 \
             A7 B0 B1 B10 B11 R 3.3V GND GND",
        ),
        true => ("XIAO_ESP32C3", RISC, "5V GND 3V3 D0 D1 D2 D3 D4 D5 D6 D7 D8 D9 D10"),
    };
    let names: Vec<&str> = names.split_whitespace().collect();
    let numbers: Vec<String> = (1..=names.len()).map(|n| n.to_string()).collect();
    let net = |name: &str| match name {
        "GND" => "GND",
        "3.3V" | "3V3" => "+3.3V",
        "A1" | "D2" => "/OUT",
        "A0" | "D3" => "/RC",
        _ => "",
    };
    let pads: Vec<_> = numbers.iter().zip(&names).map(|(k, name)| (&**k, net(name), *name, "passive")).collect();
    let mut t = Table::new(&[
        part("Module:Board", "U1", value, &pads),
        resistor("R1", "10k", "/OUT", "/RC"),
        capacitor("C1", "100n", "/RC"),
        resistor("R2", "10k", "+3.3V", "GND"),
    ]);
    let part = t.live.processors()[0].part;
    t.live.load(part, &read_firmware(program).unwrap()).unwrap();
    t
}

/// All that a run leaves behind, to the last bit.
#[derive(PartialEq, Debug)]
pub struct Left {
    pub time: u64,
    pub seen: Vec<u32>,
    pub registers: Vec<u64>,
    pub volts: Vec<u64>,
}

pub fn left(t: &mut Table, is_risc: bool) -> Left {
    let part = t.live.processors()[0].part;
    let volts = ["/OUT", "/RC", "+3.3V"].map(|n| t.volts(n).to_bits()).to_vec();
    let time = t.live.time().to_bits();
    let core = t.live.core(part).unwrap();
    let bytes = core.peek(0, SEEN[usize::from(is_risc)], 28).unwrap();
    let seen = bytes.chunks(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    let registers = core.registers(0).iter().map(|r| r.value).collect();
    Left { time, seen, registers, volts }
}

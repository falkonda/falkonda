//! A design of our own, whose levels Icarus Verilog has worked out with Yosys' own cells: `small/levels.gz` holds one byte
//! for each clock. It was made by Yosys, nextpnr and icepack out of `small/small.v`, and by the example `against`.

use ecad_fpga::design::{Clock, Design, Edge, Flip, HIGH, LOW, Net, Pad, Reset};
use ecad_fpga::ice40::{self, Chip};
use ecad_fpga::run::Machine;
use std::io::Read;

/// The pads of a byte, its highest bit first. The last two are inputs.
const PINS: [&str; 8] = ["41", "40", "39", "37", "11", "9", "6", "10"];
const CLOCK: &str = "35";

fn unpacked(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes).read_to_end(&mut out).unwrap();
    out
}

#[test]
fn a_design_does_what_yosys_says() {
    let ice40::bits::Read::Done(bits) = ice40::bits::read(&unpacked(include_bytes!("small/small.bin.gz"))) else {
        panic!("no design")
    };
    let chip = Chip::of(bits.die);
    let design = ice40::build(chip, &bits);
    assert!(!design.clocks.iter().any(|c| matches!(c, Clock::Own { .. })), "only the clock from outside");
    let places = chip.list("pins sg48");
    let pad = |pin: &str| {
        let r = places.iter().find(|r| r[0] == pin).unwrap();
        let at = ice40::pad(chip, r[1].parse().unwrap(), r[2].parse().unwrap(), r[3].parse().unwrap());
        design.pads.iter().find(|p| p.pad == at).unwrap().clone()
    };
    let clock = pad(CLOCK).level.unwrap();
    let pads = PINS.map(pad);
    let keep: Vec<Net> = pads.iter().flat_map(|p| [p.out, p.drives]).chain([clock]).collect();
    let mut machine = Machine::new(design.clone(), &keep);
    let levels = unpacked(include_bytes!("small/levels.gz"));
    assert_eq!(levels.len(), 40_000);
    for (at, want) in levels.iter().enumerate() {
        let high = |k: usize| want >> (7 - k) & 1 != 0;
        machine.set([6, 7].map(|k| (pads[k].level.unwrap(), high(k))));
        for (k, pad) in pads.iter().enumerate().filter(|(_, p)| p.drives != LOW || p.sinks.is_some()) {
            let drives = machine.level(pad.drives);
            // The pins for colour lamps pull down or do nothing.
            let is = if pad.sinks.is_some() { !drives } else { machine.level(pad.out) };
            assert_eq!(is, high(k), "pin {} at clock {at}", PINS[k]);
        }
        machine.set([(clock, true)]);
        machine.set([(clock, false)]);
    }
}

/// A clock that is high already is no edge: else the first one would see everything else as it was before.
#[test]
fn levels_from_before_the_start_are_no_edges() {
    let [clock, data, out] = [2, 3, 4];
    let flip = Flip { edge: Edge { clock, falls: false }, from: data, enable: HIGH, reset: LOW, how: Reset::Clocked, sets: false, starts: false, to: out };
    let pad = |net| Pad { pad: net as usize, level: Some(net), against: None, out: LOW, drives: LOW, pulls_up: None, pulls_down: None, is_open: false, sinks: None };
    let design = Design { nets: 5, flips: vec![flip], pads: vec![pad(clock), pad(data)], ..Design::default() };
    let mut machine = Machine::new(design, &[out]);
    machine.begin([(clock, true), (data, true)]);
    assert!(!machine.level(out), "nothing has clocked it");
    machine.set([(clock, false)]);
    machine.set([(clock, true)]);
    assert!(machine.level(out));
}

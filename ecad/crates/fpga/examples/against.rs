//! Compares a design with the simulation of its cells by Yosys' own models:
//!
//! `against bench ONE.bin PACKAGE ONE.pcf TOP CLOCK CLOCKS [MORE.v] > bench.v` writes what Icarus Verilog runs together with
//! the cells that Yosys made and its `cells_sim.v`; that puts a line for each clock out, with the levels of all pins. MORE.v is for
//! what stands beside the chip.
//! `against check ONE.bin PACKAGE ONE.pcf CLOCK LINES` runs the bitstream with the same inputs and compares, and
//! then measures how quickly it goes on by itself.
//!
//! Loops and oscillators are left out on both sides: their outputs are the clock.

use ecad_fpga::design::*;
use ecad_fpga::{ecp5, ice40};
use ecad_fpga::run::{Machine, SECOND};
use std::collections::BTreeMap;
use std::io::{BufRead, Write};

struct Pin {
    name: String,
    pad: Pad,
}

/// The pins that the design uses, by the names of its author, and the design without its loops.
fn load(file: &str, package: &str, names: &str, clock: &str) -> (Design, Vec<Pin>, Net) {
    let bytes = std::fs::read(file).expect("a bitstream");
    let (mut design, places): (Design, BTreeMap<&str, usize>) = match ice40::bits::begin(&bytes) {
        Some(_) => {
            let ice40::bits::Read::Done(bits) = ice40::bits::read(&bytes) else { panic!("{file} is no bitstream") };
            let chip = ice40::Chip::of(bits.die);
            let places = chip.list(&format!("pins {package}"));
            let number = |r: &[String], k: usize| r[k].parse().unwrap();
            let places = places.iter().map(|r| (r[0].as_str(), ice40::pad(chip, number(r, 1), number(r, 2), number(r, 3))));
            (ice40::build(chip, &bits), places.collect())
        }
        None => {
            let all_pads = std::env::var("PADS").is_ok();
            let bits = match ecp5::bits::read(&bytes) {
                ecp5::bits::Read::Done(bits) => bits,
                other => panic!("{file} is no bitstream: {other:?}"),
            };
            let chip = ecp5::Chip::of(bits.die);
            let begin = std::time::Instant::now();
            let design = ecp5::build(chip, &bits);
            println!("// built in {:.1?}, lacks {:?}", begin.elapsed(), design.lacks);
            design.clocks.iter().for_each(|c| println!("// {c:?}"));
            design.pads.iter().filter(|p| all_pads && p.drives != LOW).for_each(|p| println!("// {p:?}"));
            let places = &chip.package(package).expect("a package").1;
            (design, places.iter().map(|(n, s)| (n.as_str(), *s)).collect())
        }
    };
    let mut pins = Vec::new();
    for line in std::fs::read_to_string(names).expect("names of pins").lines() {
        let words: Vec<&str> = line.split('#').next().unwrap().split([' ', '\t', '"', ';']).filter(|w| !w.is_empty() && !w.starts_with('-')).collect();
        if let ["set_io", name, pin] | ["LOCATE", "COMP", name, "SITE", pin] = words[..] {
            let at = *places.get(pin).unwrap_or_else(|| panic!("no pin {pin}"));
            let pad = design.pads.iter().find(|p| p.pad == at).expect("a pad").clone();
            if pad.level.is_some() || pad.drives != LOW {
                pins.push(Pin { name: name.to_string(), pad });
            }
        }
    }
    let mut net = pins.iter().find(|p| p.name == clock).and_then(|p| p.pad.level);
    for own in std::mem::take(&mut design.clocks) {
        match own {
            Clock::Own { to, .. } => {
                net.get_or_insert(to);
                // It has to have something that drives it.
                design.pads.push(Pad { pad: usize::MAX, level: Some(to), against: None, out: LOW, drives: LOW, pulls_up: None, pulls_down: None, is_open: false, sinks: None });
            }
            Clock::Loop(own) => {
                let to = own.to.iter().map(|t| Lut { from: [own.reference, LOW, LOW, LOW], table: 0xAAAA, to: t.0 });
                design.luts.extend(to);
                design.luts.extend(own.locked.map(|to| Lut { from: [LOW; 4], table: 0xFFFF, to }));
            }
        }
    }
    (design, pins, net.expect("a clock"))
}

fn main() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    match all[..] {
        ["bench", file, package, names, top, clock, count, ref more @ ..] => {
            let more = more.first().map(|m| std::fs::read_to_string(m).expect("more of it")).unwrap_or_default();
            bench(file, package, names, top, clock, count, &more)
        }
        ["check", file, package, names, clock, lines] => check(file, package, names, clock, lines),
        _ => eprintln!("against bench|check …"),
    }
}

fn bench(file: &str, package: &str, names: &str, top: &str, clock: &str, count: &str, more: &str) {
    let (_, pins, _) = load(file, package, names, clock);
    let mut ports: BTreeMap<&str, usize> = BTreeMap::new();
    let split = |name: &str| -> (usize, usize) {
        let at = name.find('[').unwrap_or(name.len());
        (at, name[at..].trim_matches(['[', ']']).parse().unwrap_or(0))
    };
    for pin in &pins {
        let (at, k) = split(&pin.name);
        let width = ports.entry(&pin.name[..at]).or_default();
        *width = (*width).max(if at < pin.name.len() { k + 1 } else { 0 });
    }
    let out = &mut std::io::stdout().lock();
    let mut put = |text: String| writeln!(out, "{text}").unwrap();
    put("`timescale 1ns/1ps\nmodule bench;\n  reg bench_clk = 0; integer n, file, seed = 1; reg [63:0] in = 0;".into());
    for (name, width) in &ports {
        let size = if *width > 0 { format!("[{}:0] ", width - 1) } else { String::new() };
        put(format!("  wire {size}{name};"));
    }
    let inputs: Vec<&Pin> = pins.iter().filter(|p| p.pad.level.is_some() && p.name != clock).collect();
    for (k, pin) in inputs.iter().enumerate() {
        // A weak one, so that the design can drive its pin too.
        put(format!("  assign (weak1, weak0) {} = in[{k}];", pin.name));
    }
    if ports.contains_key(clock) {
        put(format!("  assign {clock} = bench_clk;"));
    }
    let joined: Vec<String> = ports.keys().map(|n| format!(".{n}({n})")).collect();
    put(format!("  {top} dut({});", joined.join(", ")));
    put(more.into());
    let shown: Vec<&str> = pins.iter().rev().filter(|p| p.name != clock).map(|p| p.name.as_str()).collect();
    put(format!(
        "  initial begin\n    file = $fopen(\"lines.txt\", \"w\");\n    for (n = 0; n < {count}; n = n + 1) begin\n      \
         #1 if ($random(seed) % 8 == 0) in = {{$random(seed), $random(seed)}} & {{$random(seed), $random(seed)}};\n      \
         #4 $fwrite(file, \"%b %h\\n\", {{{}}}, in);\n      bench_clk = 1; #5 bench_clk = 0;\n    end\n    $fclose(file); $finish;\n  end\nendmodule",
        shown.join(", ")
    ));
}

fn check(file: &str, package: &str, names: &str, clock: &str, lines: &str) {
    let (design, pins, clock_net) = load(file, package, names, clock);
    let keep: Vec<Net> = pins.iter().flat_map(|p| [p.pad.out, p.pad.drives]).chain([clock_net]).collect();
    let begin = std::time::Instant::now();
    let mut machine = Machine::new(design, &keep);
    println!("{file}: ready after {:.1?}; {}", begin.elapsed(), machine.plan().tell());
    let fresh = machine.clone();
    let shown: Vec<&Pin> = pins.iter().rev().filter(|p| p.name != clock).collect();
    let inputs: Vec<(usize, Net)> = shown.iter().enumerate().filter_map(|(k, p)| Some((k, p.pad.level?))).collect();
    // With something beside the chip only the lines say what it drives.
    let more_is_known = !std::path::Path::new("more.v").exists();
    let (mut same, mut wrong, mut unknown, mut count) = (0u64, 0u64, 0u64, 0u64);
    let mut last = Vec::new();
    let mut by_pin: BTreeMap<&str, u64> = BTreeMap::new();
    for line in std::io::BufReader::new(std::fs::File::open(lines).expect("lines")).lines() {
        let line = line.expect("a line");
        let (line, given) = line.split_once(' ').unwrap_or((&line, "0"));
        let want = line.as_bytes();
        let given = u64::from_str_radix(given, 16).expect("what is given to the inputs");
        let levels: Vec<(Net, bool)> = inputs.iter().map(|(k, n)| (*n, want[*k] == b'1')).collect();
        if levels != last {
            machine.set(levels.iter().copied());
            last = levels;
        }
        for (pin, want) in shown.iter().zip(line.chars()) {
            let pad = &pin.pad;
            let drives = machine.level(pad.drives);
            let is = match pad.sinks {
                Some(_) => if drives { '0' } else { '1' },
                None if !drives => continue,
                None => if machine.level(pad.out) { '1' } else { '0' },
            };
            if want == 'x' {
                unknown += 1;
            } else if want == is {
                same += 1;
            } else {
                wrong += 1;
                *by_pin.entry(&pin.name).or_default() += 1;
                if wrong <= 10 {
                    println!("  clock {count}: {} is {is}, not {want}", pin.name);
                }
            }
        }
        for level in [true, false] {
            machine.set([(clock_net, level)]);
            // A pin that drives sees itself; one that has just stopped sees what it is given.
            let own = inputs.iter().rev().enumerate().filter_map(|(bit, (k, n))| {
                let pad = &shown[*k].pad;
                match (machine.level(pad.drives), want[*k]) {
                    (true, _) => Some((*n, machine.level(pad.out))),
                    (false, _) if pad.drives != LOW && more_is_known => Some((*n, given >> bit & 1 != 0)),
                    _ => None,
                }
            });
            let own: Vec<(Net, bool)> = own.collect();
            if !own.is_empty() {
                machine.set(own);
                last.clear();
            }
        }
        count += 1;
    }
    println!("  {count} clocks: {same} levels the same, {wrong} wrong, {unknown} that the other one doesn't know; {:.1} steps a clock", machine.worked() as f64 / count as f64);

    if wrong > 0 {
        println!("  wrong by pin: {by_pin:?}");
    }

    // By itself, with the inputs low.
    let mut machine = fresh;
    machine.clock(clock_net, Some(12e6), 0);
    let begin = std::time::Instant::now();
    let mut seconds = 0.0;
    while begin.elapsed().as_secs_f64() < 1.0 && seconds < 20.0 {
        seconds += 0.002;
        machine.run((seconds * SECOND) as u64, false);
    }
    let took = begin.elapsed().as_secs_f64();
    println!("  by itself {:.2} million clocks a second, {:.1} steps a clock", seconds * 12.0 / took, machine.worked() as f64 / seconds / 12e6);
}

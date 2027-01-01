//! How quickly a bitstream runs by itself: `quick ONE.bin MILLION-CLOCKS`, on the clock that most flip-flops take.

use ecad_fpga::design::*;
use ecad_fpga::ice40;
use ecad_fpga::run::{Machine, SECOND};

fn main() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let ice40::bits::Read::Done(bits) = ice40::bits::read(&std::fs::read(&all[0]).expect("a bitstream")) else { panic!("no bitstream") };
    let clocks: f64 = all[1].parse().expect("a number");
    let design = ice40::build(ice40::Chip::of(bits.die), &bits);
    let mut machine = Machine::new(design, &[]);
    let pads: Vec<Net> = machine.design().pads.iter().filter_map(|p| p.level).collect();
    // Clocks come in on pins of their own; the first pin that makes anything happen is the one.
    let mut best = (0, LOW);
    for net in pads {
        let mut other = machine.clone();
        other.clock(net, Some(12e6), 0);
        other.run((1e-4 * SECOND) as u64, false);
        best = best.max((other.worked() - machine.worked(), net));
    }
    if best.1 != LOW {
        machine.clock(best.1, Some(12e6), 0);
    }
    let begin = std::time::Instant::now();
    let steps = machine.worked();
    machine.run((clocks * 1e6 / 12e6 * SECOND) as u64, false);
    println!("{}: {:.2} million clocks a second, {:.1} steps a clock", all[0], clocks / begin.elapsed().as_secs_f64(), (machine.worked() - steps) as f64 / clocks / 1e6);
}

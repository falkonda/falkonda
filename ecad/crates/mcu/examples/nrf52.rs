//! Runs a program on an nRF52 alone, to look for mistakes: what it says, its pins, its speed.
//!
//! `cargo run --release -p ecad-mcu --example nrf52 -- FILE SECONDS ["what to type"]`, with `CHIP=nRF52832` for another
//! one and `PINS=1` to see its pins.

use ecad_mcu::{Chip, Core, Stop, open};
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = args.first().expect("a file");
    let last: f64 = args.get(1).map_or(1.0, |s| s.parse().expect("seconds"));
    let mut types = args.get(2).map(|t| t.replace("\\n", "\r\n").replace("\\x04", "\x04"));
    let firmware = open(file.as_ref()).unwrap_or_else(|e| panic!("{e}"));
    let name = std::env::var("CHIP").unwrap_or("nRF52840".to_owned()).to_uppercase();
    let chip = Chip::of(&name).expect("a chip");
    let mut core = chip.start(&firmware, Some(32e6)).unwrap_or_else(|e| panic!("{}", e.english()));
    let shows = std::env::var("PINS").is_ok();
    core.watch(if shows { (1 << 48) - 1 } else { 0 });
    // Places at which it tells of the first registers: `AT=1a9c0,1a990`.
    let places = std::env::var("AT").unwrap_or_default();
    let places: Vec<u32> = places.split(',').filter_map(|p| u32::from_str_radix(p, 16).ok()).collect();
    while !places.is_empty() && core.now() < last {
        let next = core.now() + 1.0 / core.hz();
        if let Stop::Sample(..) = core.run(next) {
            core.give(0.5);
        }
        let Core::Arm(p) = &core else { return };
        if places.contains(&p.place()) {
            let r = [0, 1, 2, 3, 14].map(|k| format!("{:x}", p.register(k)));
            println!("{:.7} {:x}: {}", p.now(), p.place(), r.join(" "));
        }
    }
    let begun = std::time::Instant::now();
    let mut old = [None; 48];
    let (mut at, mut stops) = (0.0, 0u64);
    while at < last {
        at += 1e-3;
        loop {
            match core.run(at) {
                Stop::Time => break,
                Stop::Sample(..) => core.give(0.5),
                Stop::Pins if shows => {
                    for (k, was) in old.iter_mut().enumerate() {
                        let now = Some(core.pin(k));
                        if now != *was {
                            println!("{:.9} {k} {:?}", core.changed(), core.pin(k));
                            *was = now;
                        }
                    }
                }
                _ => {}
            }
            stops += 1;
        }
        std::io::stdout().write_all(&core.said()).expect("a place to write");
        if at > last / 2.0
            && let Some(text) = types.take()
        {
            core.hear(text.as_bytes());
        }
    }
    let Core::Arm(p) = &mut core else { return };
    let took = begun.elapsed().as_secs_f64();
    println!("\n{:.3} s in {took:.2} s, {stops} stops, {:.0} MHz, charge {:?}", p.now(), p.hz() / 1e6, p.charge());
    println!("{:?} {:?} at {:#x}, asleep: {}", p.trouble, p.misses(), p.place(), p.sleeps());
}

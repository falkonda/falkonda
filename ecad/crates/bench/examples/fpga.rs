//! Runs a board with an FPGA on it: `fpga BOARD BITSTREAM SECONDS [say=TEXT] [SW1=1@0.1]...`. Prints what its lamps do,
//! what it says over its serial line, and how long that took.

use ecad_bench::{Bench, Settings, Work, all_pins, drawn_beside};
use ecad_board::Board;
use ecad_intent::Intent;
use ecad_mcu::open;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};
use std::path::Path;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, design, seconds, rest_of @ ..] = &args[..] else { return Err("fpga BOARD BITSTREAM SECONDS [NAME=VALUE@TIME]...".into()) };
    let seconds: f64 = seconds.parse()?;
    let board = Board::open(file.as_ref())?;
    let drawn = drawn_beside(&board, Path::new(file));
    let roles = Roles::with_pins(&board, &Drawn::default(), &all_pins(&board, drawn.as_ref()));
    let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
    let bench = Bench::new(&board, &roles, &intent, &Settings::default());
    let (rest, most) = (bench.run(Work::Normal)?, bench.run(Work::Most)?);
    let mut live = bench.live(&rest, &most, bench.story(&rest, &most).ok().as_ref())?;
    let own = live.processors();
    let own = own.first().ok_or("no processor")?;
    println!("{} at {} MHz", own.name, own.hertz / 1e6);
    let show = std::env::var("NETS").unwrap_or_default();
    live.load(own.part, &open(Path::new(design))?)?;
    let name = |part: u32| roles.parts[part as usize].reference.clone();
    let mut hands = Vec::new();
    for word in rest_of {
        let (what, value) = word.split_once('=').ok_or("NAME=VALUE@TIME")?;
        let (value, at) = value.rsplit_once('@').unwrap_or((value, "0"));
        hands.push((at.parse::<f64>()?, what.to_owned(), value.to_owned()));
    }
    hands.sort_by(|a, b| b.0.total_cmp(&a.0));
    let begun = Instant::now();
    let step = seconds / 20.0;
    for _ in 0..20 {
        while let Some((_, what, value)) = hands.pop_if(|h| h.0 <= live.time()) {
            match what.as_str() {
                "say" => live.say(own.part, value.as_bytes()),
                _ => {
                    let all = live.hands();
                    let hand = all.iter().position(|h| h.part.is_some_and(|p| name(p) == what)).ok_or("nothing to press is called so")?;
                    live.set(hand, value.parse()?);
                }
            }
        }
        live.run(step)?;
        let lights: Vec<String> = live.lights().iter().map(|l| format!("{} {:.2}", name(l.part), l.amps * 1e3)).collect();
        for net in show.split(',').filter(|n| !n.is_empty()) {
            let at = board.nets.iter().position(|n| n == net).ok_or("no such net")?;
            print!("{net} {:?} ", live.volts(ecad_board::NetId(at as u32)));
        }
        let said = live.said(own.part);
        let said = if said.is_empty() { String::new() } else { format!("  says {:?}", String::from_utf8_lossy(&said)) };
        println!("{:7.1} ms  {:?}  mA: {}{said}", live.time() * 1e3, live.processors()[0].does, lights.join(", "));
    }
    let took = begun.elapsed().as_secs_f64();
    println!("{:.3} s took {took:.2} s, {:.2} of real time, {} rounds", live.time(), live.time() / took, live.rounds());
    for mark in live.marks().iter().filter(|m| m.part == own.part) {
        println!("{:?} {}", mark.like, mark.says);
    }
    Ok(())
}

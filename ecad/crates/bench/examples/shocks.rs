//! Sends sparks into the plugs and buttons of boards, and switches their coils off.
//!
//! `cargo run --release -p ecad-bench --example shocks -- [--kv 8] BOARD...`

use ecad_bench::{Bench, Settings, USUAL, Work};
use ecad_board::Board;
use ecad_intent::Intent;
use ecad_roles::Roles;
use ecad_rules::{NoShapes, Rules};
use std::time::Instant;

fn main() {
    let mut kilovolts = USUAL;
    let mut files: Vec<String> = std::env::args().skip(1).collect();
    if let Some(at) = files.iter().position(|f| f == "--kv") {
        kilovolts = files[at + 1].parse().expect("kilovolts");
        files.drain(at..at + 2);
    }
    for file in files {
        let board = match Board::open(file.as_ref()) {
            Ok(board) => board,
            Err(why) => {
                println!("== {file}: {why}");
                continue;
            }
        };
        let roles = Roles::of(&board);
        let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
        let bench = Bench::new(&board, &roles, &intent, &Settings::default());
        let rest = match bench.run(Work::Normal) {
            Ok(rest) => rest,
            Err(why) => {
                println!("== {file}: {}", why.english());
                continue;
            }
        };
        let name = |part: u32| roles.parts[part as usize].reference.clone();
        let dump = std::env::var("DUMP").ok();
        let wanted = std::env::var("NETLIST").ok();
        let start = Instant::now();
        let sparks = bench.sparks(&rest, kilovolts);
        let bad = sparks.all.iter().filter(|s| s.fails.is_some()).count();
        println!("== {file}: {} pins, {bad} bad, {} left out, {:.2} s", sparks.all.len(), sparks.left_out.len(), start.elapsed().as_secs_f64());
        for s in &sparks.all {
            if wanted.as_ref().is_some_and(|w| *w == format!("{}.{}", name(s.pad.part), roles.pad(s.pad).number)) {
                println!("{}", bench.spark_as_spice(&rest, s, kilovolts));
            }
            if let Some(dir) = &dump {
                let name = format!("{dir}/spark-{}-{}.cir", name(s.pad.part), roles.pad(s.pad).number);
                std::fs::write(name, bench.spark_as_spice(&rest, s, kilovolts)).expect("written");
            }
            let hit = s.hits.first().map(|h| format!("{}.{} {:.1} V {:.2} A {:.0} %", name(h.pad.part), roles.pad(h.pad).number, h.volts, h.amps, 100.0 * h.share));
            let guards: Vec<String> = s.guards.iter().map(|g| format!("{} {:.1} mm {:.1} nH", name(g.part), g.mm, g.henries * 1e9)).collect();
            println!(
                "{:?} {}.{} {}: {:.1} kV {} [{}] {} {}",
                s.reach, name(s.pad.part), roles.pad(s.pad).number, board.nets[s.net.0 as usize], s.bears,
                hit.unwrap_or_default(), guards.join(", "), s.fails.map_or(String::new(), |f| format!("{f:?}")),
                s.shield.as_ref().map_or(String::new(), |c| format!("{} {} {:?} -> {:.1} kV", c.moves.map_or(String::new(), |p| format!("move {}", name(p))), if c.is_new { "add" } else { "" }, c.ohms, c.bears)),
            );
        }
        for (pad, why) in &sparks.left_out {
            println!("left out {}.{}: {}", name(pad.part), roles.pad(*pad).number, why.english());
        }
        let start = Instant::now();
        let kicks = bench.kicks(&rest);
        println!("-- {} coils, {:.2} s", kicks.all.len(), start.elapsed().as_secs_f64());
        for (i, k) in kicks.all.iter().enumerate() {
            if let Some((dir, text)) = dump.as_ref().zip(bench.kick_as_spice(&rest, k)) {
                std::fs::write(format!("{dir}/kick-{}-{i}.cir", name(k.part)), text).expect("written");
            }
            let by: Vec<String> = k.by.iter().map(|b| format!("{} {:.1} mm", name(b.0), b.1)).collect();
            println!(
                "{:?} {} by {}: {:.1} V {:.0} mA {:.1} mH, alone {:.0} V, peak {:.1?} of {:.0} V{}, {:.1} uJ, {:.2} ms [{}] {:?} {:?}",
                k.load, name(k.part), name(k.switch), k.volts, k.amps * 1e3, k.henries * 1e3, k.alone, k.peak, k.rated,
                if k.is_told { "" } else { "?" }, k.joules * 1e6, k.goes_on * 1e3, by.join(", "), k.fault, k.cure,
            );
        }
        for b in &kicks.bare {
            println!("bare {}.{} by {}", name(b.pad.part), roles.pad(b.pad).number, name(b.switch));
        }
        for (part, why) in &kicks.left_out {
            println!("left out {}: {}", name(*part), why.english());
        }
    }
}

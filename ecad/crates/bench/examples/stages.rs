//! How long each stage takes, first with an empty memory and then with all of it known: `cargo run --release
//! -p ecad-bench --example stages -- BOARD...`
use ecad_bench::*;
use ecad_board::{Board, Layer};
use ecad_heat::Body;
use ecad_intent::Intent;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for file in std::env::args().skip(1) {
        let t = Instant::now();
        let mut last = t;
        let mut lap = |name: &str| {
            print!("  {name} {:.0}", last.elapsed().as_secs_f64() * 1e3);
            last = Instant::now();
        };
        let board = Board::open(file.as_ref())?;
        println!("== {file} {} parts {} nets", board.footprints.len(), board.nets.len());
        let memory = std::sync::Arc::new(Memory::default());
        for _ in 0..2 {
            memory.next();
            let t = Instant::now();
            lap("open");
            let board = Board::clone(&board);
            lap("clone");
            let board = filled(board).map_err(String::from)?;
            lap("fill");
            let pins = all_pins(&board, None);
            lap("pins");
            let roles = Roles::with_pins(&board, &Drawn::default(), &pins);
            lap("roles");
            let rules = Rules::load(&board, &NoShapes);
            lap("rules");
            let intent = Intent::of(&board, &roles, &rules);
            lap("intent");
            let bench = Bench::new(&board, &roles, &intent, &Settings::default()).with_memory(memory.clone());
            lap("bench");
            let Some(body) = Body::with(&board, memory.clone()) else { println!("  no outline"); continue };
            lap("body");
            if bench.inputs.is_empty() { println!("  no supply"); continue }
            let mut copper = bench.copper();
            let (mut normal, _) = bench.run_in_copper(&mut copper, Work::Normal)?;
            lap("normal");
            let (most, losses, warmth) = bench.run_warm(&mut copper, &body, Work::Most)?;
            lap("run_warm");
            let _ = &losses;
            bench.warm(&body, &mut normal, None);
            lap("warm");
            let mut charging = bench.charging(&normal).map_err(String::from)?;
            lap("charging");
            if let Some(c) = &mut charging { bench.warm(&body, c, None); lap("warm"); }
            bench.extremes(&normal).map_err(String::from)?;
            lap("extremes");
            bench.spreads(&normal, 120).map_err(String::from)?;
            lap("spreads");
            let _ = bench.story(&normal, &most);
            lap("story");
            bench.noise(&most);
            lap("noise");
            let _ = [Layer::F_CU, Layer::B_CU].map(|l| warmth.warmest(&body, l));
            drop((copper, warmth));
            lap("drop");
            println!("\n  sum {:.0}, {} kept", t.elapsed().as_secs_f64() * 1e3, memory.len());
        }
        let own = Board::clone(&board);
        let t = Instant::now();
        let r = Report::of(own, None, &Settings::default());
        println!("  report {:.0} {:?}", t.elapsed().as_secs_f64() * 1e3, r.err());
    }
    Ok(())
}

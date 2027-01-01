//! What people do at the plugs of boards, and how it ends.
//!
//! `cargo run --release -p ecad-bench --example misuse -- [--short] BOARD...`

use ecad_bench::{Ending, Misuses, Settings, Tries};
use ecad_board::Board;
use std::time::Instant;

fn main() {
    let mut files: Vec<String> = std::env::args().skip(1).collect();
    let is_short = files.first().is_some_and(|f| f == "--short");
    for file in files.drain(usize::from(is_short)..) {
        let Ok(board) = Board::open(file.as_ref()) else { continue };
        let start = Instant::now();
        let name = |p: u32| board.footprints[p as usize].reference();
        let all = match Misuses::of(board.clone(), None, &Settings::default(), &Tries::default(), &|_, _| true) {
            Ok(all) => all,
            Err(why) => {
                println!("== {file}: {why}");
                continue;
            }
        };
        let counts: Vec<String> = Ending::ALL.iter().map(|f| format!("{} {}", all.count(*f), f.says())).collect();
        println!("== {file}: {} plugs, {} mishaps: {}; {:.1} s", all.plugs.len(), all.all.len(), counts.join(", "), start.elapsed().as_secs_f64());
        if is_short {
            continue;
        }
        for (i, p) in all.plugs.iter().enumerate().filter(|(i, _)| all.at(*i).next().is_some()) {
            println!("{} {} ({}), bears {:?} V", name(p.part), board.footprints[p.part as usize].value(), p.sort.says(), all.bears[i]);
            for (_, m) in all.at(i) {
                println!("    {:?}: {}: {}", m.fate, m.what, m.happens);
                for o in &m.saves {
                    println!("        {} {:.0} ct: {}", if all.offers[*o].is_best { "*" } else { "-" }, all.offers[*o].fix.cents(), all.offers[*o].fix.says());
                }
            }
        }
    }
}

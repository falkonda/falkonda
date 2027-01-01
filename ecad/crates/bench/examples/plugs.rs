//! All connectors of boards, with what they are for.
//!
//! `cargo run --release -p ecad-bench --example plugs -- BOARD...`

use ecad_bench::{Bench, Role, Settings};
use ecad_board::Board;
use ecad_intent::Intent;
use ecad_roles::Roles;
use ecad_rules::{NoShapes, Rules};

fn main() {
    for file in std::env::args().skip(1) {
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
        let plugs = bench.plugs();
        println!("== {file}: {}", plugs.len());
        for p in plugs {
            let f = &board.footprints[p.part as usize];
            println!("{} | {} | {} | {:?} {:?} [{}]", f.reference(), f.value(), f.lib_id, p.sort, p.who, p.family);
            let says = p.contacts.iter().map(|c| match c.role {
                Role::Brings(v) => format!("{}:IN{v:.1}", c.number),
                Role::Gives(v) => format!("{}:out{}", c.number, v.map_or("?".into(), |v| format!("{v:.1}"))),
                Role::Ground => format!("{}:gnd", c.number),
                Role::Signal => format!("{}:{}", c.number, board.nets[c.net.0 as usize]),
                Role::Shell => format!("{}:shell", c.number),
                Role::Free => format!("{}:-", c.number),
            });
            println!("    {}", says.collect::<Vec<_>>().join(" "));
        }
    }
}

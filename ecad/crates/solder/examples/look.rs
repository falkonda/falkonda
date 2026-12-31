//! `look BOARD...`: how many small parts would not stay where they are.
use ecad_board::Board;
use ecad_solder::{Kind, Look, Memory, Oven};
use std::time::Instant;

fn main() {
    let words = std::env::var("WORDS").is_ok();
    for path in std::env::args().skip(1) {
        let Ok(board) = Board::open(std::path::Path::new(&path)) else { continue };
        let memory = Memory::default();
        let run = |ramp| {
            let start = Instant::now();
            let look = Look::of(&board, &Oven { ramp, ..Oven::default() }, &memory);
            (look, start.elapsed().as_secs_f64())
        };
        let (look, first) = run(3.0);
        let (_, again) = run(3.0);
        if look.parts.is_empty() {
            continue;
        }
        let count = |k: Kind| look.faults.iter().filter(|f| f.kind == k).count();
        let name = path.rsplit('/').next().unwrap();
        println!(
            "{name}: {} parts, {} stand, {} paste, {} hole, safe to {:.1}; {first:.2} s, again {again:.2} s",
            look.parts.len(), count(Kind::Stands), count(Kind::Paste), look.holes.len(), look.fastest().unwrap()
        );
        for f in look.faults.iter().filter(|_| words) {
            println!("  {}: {}", board.footprints[f.small.part as usize].reference(), f.text.english());
        }
    }
}

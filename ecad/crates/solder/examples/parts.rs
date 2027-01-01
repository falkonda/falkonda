//! Looks at all small parts of boards in the oven and says how long it took, with a number that changes if anything that
//! comes out does. For work on the speed of it: the number has to stay.
//!
//! `cargo run --release -p ecad-solder --example parts -- BOARDS`

use ecad_board::Board;
use ecad_solder::{Look, Memory, Oven};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

fn main() {
    for path in std::env::args().skip(1) {
        let board = match Board::open(path.as_ref()) {
            Ok(board) => board,
            Err(e) => {
                println!("{path}: {e}");
                continue;
            }
        };
        let start = Instant::now();
        let look = Look::of(&board, &Oven::default(), &Memory::default());
        let took = start.elapsed().as_secs_f64();
        let mut sum = DefaultHasher::new();
        for p in &look.parts {
            p.small.part.hash(&mut sum);
            [p.ends.lead[0], p.ends.lead[1], p.fastest].map(f64::to_bits).hash(&mut sum);
        }
        println!("{:016x} {took:7.2} s {:5} parts  {path}", sum.finish(), look.parts.len());
    }
}

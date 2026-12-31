//! `grain BOARD STEP GROWS GOOD`: how far off a coarser look is.
use ecad_board::Board;
use ecad_solder::{Bed, Grain, Oven, Small};
use rayon::prelude::*;
use std::time::Instant;

fn main() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let board = Board::open(std::path::Path::new(&all[0])).unwrap();
    let at = |i: usize| all[i].parse::<f64>().unwrap();
    let bed = Bed::new(&board, None).unwrap();
    let small: Vec<Small> = Small::all(&board).into_iter().take(150).collect();
    let run = |g| {
        let start = Instant::now();
        let v: Vec<f64> = small.par_iter().map(|s| bed.ends(s, &Oven::default(), g).apart()).collect();
        (v, start.elapsed())
    };
    let (fine, long) = run(Grain::FINE);
    for i in (1..all.len()).step_by(3) {
        let (now, short) = run(Grain { step: at(i) as usize, grows: at(i + 1), good: at(i + 2) });
        let off: Vec<f64> = fine.iter().zip(&now).map(|(a, b)| a - b).collect();
        let most = off.iter().copied().fold(0.0, f64::max);
        let least = off.iter().copied().fold(0.0, f64::min);
        let mean = off.iter().map(|o| o.abs()).sum::<f64>() / off.len() as f64;
        println!("{:?}: too small by {most:.2}, too large by {:.2}, mean {mean:.2}; {short:?}, fine {long:?}", &all[i..i + 3], -least);
    }
}

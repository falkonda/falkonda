//! `parts BOARD [RAMP]`: how far the ends of all small parts are apart.
use ecad_board::Board;
use ecad_solder::{Bed, Oven, Small};
use rayon::prelude::*;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a board");
    let mut oven = Oven::default();
    if let Some(r) = args.next() {
        oven.ramp = r.parse().unwrap();
    }
    if let Some(r) = args.next() {
        oven.wind = r.parse().unwrap();
    }
    let board = Board::open(std::path::Path::new(&path)).unwrap();
    let start = std::time::Instant::now();
    let bed = Bed::new(&board, None).unwrap();
    let made = start.elapsed();
    let small = Small::all(&board);
    let mut all: Vec<_> = small.par_iter().map(|s| (s, bed.ends(s, &oven, ecad_solder::Grain::FINE))).collect();
    all.sort_by(|a, b| b.1.apart().total_cmp(&a.1.apart()));
    let mut over = 0;
    for (s, e) in &all {
        let over_it = e.apart() > s.size.limit();
        over += usize::from(over_it);
        if over_it || std::env::var("ALL").is_ok() {
            println!("{} {} {:?} {:.2} {:.2} -> {:.2}", board.footprints[s.part as usize].reference(), s.size.name(), s.made, e.lead[0], e.lead[1], e.apart());
        }
    }
    let at = |p: f64| all.get((all.len() as f64 * p) as usize).map_or(0.0, |a| a.1.apart());
    println!("{path}: {} parts, {over} over; most {:.2}, tenth {:.2}, half {:.2}; {:?} + {:?}", all.len(), at(0.0), at(0.1), at(0.5), made, start.elapsed() - made);
}

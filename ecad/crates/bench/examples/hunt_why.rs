use ecad_bench::{Hunt, Settings};
use ecad_board::Board;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let board = Board::open(a[1].as_ref()).unwrap();
    let hunt = Hunt::of(board.clone(), None, &Settings::default(), &|_, _| true).unwrap();
    let o = hunt.judge(&[], &[], &[]);
    for (i, e) in hunt.entries.iter().enumerate().filter(|e| e.1.says.contains(&a[2])) {
        let share = o.suspects.iter().find(|s| s.entry == i).map(|s| s.share);
        println!("{i} {share:?} unseen {} {:?} {}", e.is_unseen, e.wrong, e.says);
        for p in 0..hunt.places.len() {
            let (g, w) = (hunt.range(p), hunt.range_with(p, i, &[], &[]));
            if g != w { println!("     {}: {g:?} -> {w:?}", hunt.places[p].title); }
        }
    }
}

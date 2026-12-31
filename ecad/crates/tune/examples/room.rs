//! Gives a routed board its lengths as after routing, and says what is still off: BOARD [OUT].
use ecad_board::Board;
use ecad_connect::settle_nets;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut board = Board::open(args[1].as_ref()).unwrap();
    settle_nets(&mut board);
    let nets = board.tracks.iter().map(|t| t.net).collect();
    let start = std::time::Instant::now();
    let (right, all) = ecad_tune::tune_new(&mut board, nets).unwrap();
    println!("{right} of {all} are right after {:.1} s", start.elapsed().as_secs_f64());
    for w in ecad_tune::wants(&board, &ecad_tune::Ask::Rules).iter().filter(|w| !w.is_good()) {
        println!("  {}: {:.3} mm, {:.3} to {:.3}{}", board.nets[w.nets[0].0 as usize], w.length as f64 / 1e6, w.least as f64 / 1e6, w.most as f64 / 1e6, if w.is_open { ", open" } else { "" });
    }
    if let Some(out) = args.get(2) {
        std::fs::write(out, board.doc.write(Default::default())).unwrap();
    }
}

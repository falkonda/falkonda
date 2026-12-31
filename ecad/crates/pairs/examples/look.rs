//! Prints what is found on some boards.
use ecad_pairs::*;
fn main() {
    for path in std::env::args().skip(1) {
        let mut board = ecad_board::Board::open(std::path::Path::new(&path)).unwrap();
        ecad_connect_settle(&mut board);
        let rules = ecad_rules::Rules::load(&board, &ecad_shape::Places::new(&board));
        let advisor = ecad_advice::Advisor::new(&board, &rules);
        let begun = std::time::Instant::now();
        let all = pairs(&advisor, &board);
        let found: Vec<Along> = all.iter().filter_map(|&n| Along::of(&advisor, &board, n, None)).collect();
        println!("{path}: {} of {} pairs followed, {:?}", found.len(), all.len(), begun.elapsed());
        let begun = std::time::Instant::now();
        let glass = Glass::new(&advisor, None, &found);
        println!("glass {:?} {:?}", glass.known, begun.elapsed());
        for a in &found {
            let w = glass.weave(a, 0.0);
            let t = glass.weave(a, 10.0);
            println!("{:30} {:6.1} mm end {:6.2} worst {:6.2} at {:5.1}, allowed {:.2}, late {:?} together {:.0} %; glass {:.2} worst {:.2} turned {:.2}", board.nets[a.nets[0][0].0 as usize], a.length[0], a.end, a.worst().0, a.worst().1, a.needs.lag, a.late(), a.together() * 100.0, w.usual, w.worst, t.usual);
            for j in &a.jumps {
                println!("      {:?} {:.2} ps at {:.1} mm", j.cause, j.lag, j.way);
            }
        }
        println!("{:?}", begun.elapsed());
    }
}
fn ecad_connect_settle(_: &mut ecad_board::Board) {}

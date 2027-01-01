//! Lays what is open on a board on aluminium with bridges of 0 ohm: `jumpers IN OUT`. With `anew` as a third word it
//! begins without the tracks that are there.

use ecad_autoroute::{route_soon, wishes::Wishes};
use ecad_board::Board;
use ecad_compute::{Compute, Watch};
use ecad_rules::Rules;
use ecad_shape::Places;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut board = Board::parse(std::fs::read_to_string(&args[0]).unwrap()).unwrap();
    let watch = Watch::default();
    let compute = Compute::new(Default::default());
    let tracks: Vec<_> = board.tracks.iter().map(|t| t.node).collect();
    if args.get(2).is_some() {
        board.edit("Remove tracks", |e| e.delete(&tracks)).unwrap();
    }
    let wishes = Wishes { no_ground_vias: true, ..Wishes::of(&board).0 };
    let routed = route_soon(&board, &Rules::load(&board, &Places::new(&board)), &wishes, &compute, &watch);
    routed.copper.add_to(&mut board).unwrap();
    let begin = std::time::Instant::now();
    let left = ecad_finish::bridge(&mut board, &routed.open, &Default::default(), &compute, &watch).unwrap();
    println!("{} were open, {} are, {} bridges, {:.1} s", routed.open.len(), left.len(), ecad_finish::jumpers(&board).len(), begin.elapsed().as_secs_f64());
    std::fs::write(&args[1], board.doc.write(Default::default())).unwrap();
}

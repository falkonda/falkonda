//! Lists where fast signals have a bad way back: `ways BOARD...`
use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_rules::Rules;
use ecad_shape::Places;

fn main() {
    for path in std::env::args().skip(1) {
        let mut board = Board::open(path.as_ref()).unwrap();
        ecad_fill::refill(board.clone()).show(&mut board);
        let rules = Rules::load(&board, &Places::new(&board));
        let advisor = Advisor::new(&board, &rules);
        for n in (1..board.nets.len() as u32).map(NetId).filter(|&n| advisor.intent.net(n).bus.is_fast()) {
            for t in advisor.troubles(n).iter().filter(|t| t.is_flaw()) {
                println!("{:.1} at {:.2}, {:.2}: {} | {} | {}", t.part / t.bearable, t.at.x as f64 / 1e6, t.at.y as f64 / 1e6, t.title, t.marks.iter().filter_map(|m| m.layer).map(|l| l.name()).collect::<Vec<_>>().join(" over "), t.cause.clone().unwrap_or_default());
            }
        }
    }
}

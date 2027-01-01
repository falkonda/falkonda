//! The stretches of a net as they are worked out: `stretches BOARD NET`.
use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_rules::Rules;
use ecad_shape::Places;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let board = Board::open(words[0].as_ref())?;
    let advisor = Advisor::new(&board, &Rules::load(&board, &Places::new(&board)));
    for (i, name) in board.nets.iter().enumerate().filter(|(_, n)| n.ends_with(&*words[1])) {
        println!("{name}");
        for s in advisor.wiring(&board, &[NetId(i as u32)]).stretches {
            let [a, b] = s.points[0].map(|p| (f64::from(p.x) * 1e-6, f64::from(p.y) * 1e-6));
            let layer = |l: Option<ecad_board::Layer>| l.map_or("-".to_owned(), |l| l.name().to_string());
            println!("{:6.2} mm {:7} front {:7} back {:7} beside {:?} detour {:.2} nH sizes {:?} {a:.2?} {b:.2?}", s.length, s.place.layer.name(), layer(s.place.front), layer(s.place.back), s.place.beside, s.detour, s.sizes);
        }
    }
    Ok(())
}

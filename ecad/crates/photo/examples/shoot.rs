//! Photos of a board that is known: `shoot BOARD FOLDER [scan] [green|blue|red|black|white|purple] [gold]`.

use ecad_photo::studio::{Dye, Metal, Shot, photo, subject};
use std::path::Path;

fn main() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let board = ecad_board::Board::open(Path::new(&all[0])).expect("a board");
    let set = ecad_gerber::compare::of_board(&board, "board");
    let has = |w: &str| all.iter().any(|a| a == w);
    let mut shot = if has("scan") { Shot::scan() } else { Shot::default() };
    for (name, dye) in [("blue", Dye::Blue), ("red", Dye::Red), ("black", Dye::Black), ("white", Dye::White), ("purple", Dye::Purple)] {
        if has(name) {
            shot.dye = dye;
        }
    }
    if has("gold") {
        shot.metal = Metal::Gold;
    }
    std::fs::create_dir_all(&all[1]).expect("a folder");
    for (back, name) in [(false, "front"), (true, "back")] {
        let own = shot.varied(if back { 12 } else { 11 });
        let (picture, corners) = photo(&subject(&set, back, 40.0, &own), &own);
        std::fs::write(Path::new(&all[1]).join(format!("{name}.jpg")), picture.jpeg(own.quality)).expect("a file");
        println!("{name}: {corners:?}");
    }
}

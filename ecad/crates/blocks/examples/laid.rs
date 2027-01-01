//! Lays out the supplies that are offered for some words, each on a board of its own.
//! `cargo run --release -p ecad-blocks --example laid -- FOLDER "12V battery, 5V at 3A, quiet"`

use ecad_blocks::Layouts;
use ecad_blocks::ready::{add, offers, read};
use ecad_board::{BLANK, Board};
use ecad_library::Libraries;
use ecad_schematic::{Audience, Design, Nets, Page};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let folder = Path::new(&words[0]);
    std::fs::create_dir_all(folder)?;
    for (i, words) in words[1..].iter().enumerate() {
        let (ask, wish) = read(words).unwrap_or(Err("not about a supply".to_owned().into())).map_err(String::from)?;
        for o in offers(ask, wish).map_err(String::from)? {
            let begin = std::time::Instant::now();
            let mut design = Design::new(&folder.join("a.kicad_sch"), Page::parse(ecad_schematic::BLANK)?);
            add(&mut design, 0, &o.ready, None)?;
            let place = folder.join(format!("{i}-{}.kicad_pcb", o.chip));
            let mut board = Board::open_as(&place, BLANK)?;
            let libraries = Libraries::for_project(folder);
            let components = design.components(&Nets::new(&design), Audience::Board);
            let update = ecad_update::apply(&mut board, &components, &design.variants(), &libraries, &ecad_update::Options::default())?;
            let fresh = Layouts::of(&design, &place, None).lay_out(&mut board, &update.added.iter().copied().collect(), ecad_repeat::Wish::Beside)?;
            let poured = ecad_fill::refill(board.clone());
            board.edit("Fill zones", |e| poured.store(e))?;
            let nets = ecad_connect::anchors(&board, 5_000, None);
            let open: usize = nets.values().map(|all| ecad_connect::missing(&all.iter().map(|a| a.place()).collect::<Vec<_>>()).len()).sum();
            println!(
                "{words}: {} with {} parts, {} tracks, {} vias, {} areas, {open} open, {} ms{}",
                o.chip,
                board.footprints.len(),
                board.tracks.len(),
                board.vias.len(),
                board.zones.len(),
                begin.elapsed().as_millis(),
                fresh.iter().map(|f| format!("; {}", f.text().english())).collect::<String>()
            );
            std::fs::write(&place, board.doc.write(ecad_sexpr::Style::Normal))?;
        }
    }
    Ok(())
}

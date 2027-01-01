//! Places the parts of a board again, all but those that another board already has: the parts that came from the
//! schematic, as `ecad make` does it.
//!
//!     again BOARD GIVEN OUT [SEED [EFFORT]]

use ecad_arrange::{Options, arrange};
use ecad_autoroute::strip;
use ecad_board::Board;
use ecad_roles::Roles;
use std::collections::HashSet;
use std::path::Path;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [from, given, to, rest @ ..] = &words[..] else { return Err("again BOARD GIVEN OUT [SEED]".into()) };
    let (mut board, given) = (Board::open(Path::new(from))?, Board::open(Path::new(given))?);
    let there: HashSet<&str> = given.footprints.iter().map(|f| f.reference()).collect();
    let new = board.footprints.iter().filter(|f| !there.contains(f.reference())).map(|f| f.node).collect();
    strip(&mut board)?;
    let seed = rest.first().map_or(Ok(1), |s| s.parse())?;
    let effort = rest.get(1).map_or(Ok(1.0), |s| s.parse())?;
    let start = Instant::now();
    let options = Options { only: Some(new), count: 1, seed, effort, ..Options::default() };
    let best = arrange(&board, Roles::of(&board), &options, &|_| true).into_iter().next().ok_or("no layout")?;
    println!("{to}: seed {seed}, {:.0} s, {} without room, {:?}", start.elapsed().as_secs_f64(), best.no_room.len(), best.report);
    board.edit("Place", |e| best.apply(e))?;
    std::fs::write(to, board.doc.write(Default::default()))?;
    for kind in ["kicad_pro", "kicad_dru"] {
        let file = Path::new(from).with_extension(kind);
        if file.exists() {
            std::fs::copy(file, Path::new(to).with_extension(kind))?;
        }
    }
    Ok(())
}

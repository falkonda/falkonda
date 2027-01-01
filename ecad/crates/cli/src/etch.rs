//! `ecad etch`: the copper on paper or film, for a board that is etched at home.

use ecad_board::Board;
use ecad_paper::{Etching, etching, etching_page};
use std::path::Path;

/// `ecad etch BOARD OUT.pdf|OUT.svg [--negative] [--drill MM | --real-holes]`
pub fn run(file: &str, out: &str, words: &[&str]) -> crate::Outcome {
    let board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let (mut how, mut words) = (Etching::default(), words.iter().copied());
    while let Some(word) = words.next() {
        match word {
            "--negative" => how.is_negative = true,
            "--real-holes" => how.mark = None,
            "--drill" => {
                let mm = words.next().and_then(|w| w.parse::<f64>().ok()).filter(|v| (0.05..=3.0).contains(v));
                how.mark = Some(ecad_geom::round(mm.ok_or("expected 0.05 to 3 mm after --drill")? * 1e6));
            }
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    let inner = board.layers.iter().filter(|l| l.layer.is_copper()).count().saturating_sub(2);
    if inner > 0 {
        return Err(format!("this board has {inner} inner layers of copper, and those can't be etched at home").into());
    }
    let sides = etching(&board, how);
    let done = crate::print::write(out, sides.iter().map(|s| etching_page(s, how)).collect())?;
    println!("Print it in true size, 100 %, and measure the line of 50 mm. The printed side goes onto the copper");
    let wires = ecad_mill::wires(&board);
    if wires > 0 {
        println!("Nothing plates the holes: {wires} vias need a wire, soldered on both sides");
    }
    Ok(done)
}

//! Which of our models a board gets, and how: `fits BOARD.kicad_pcb [all]`. Only those found by their pads, or all.

use ecad_board::Board;
use ecad_library::Places;
use ecad_space::{Finder, Source, Space};
use std::collections::BTreeMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("BOARD.kicad_pcb")?;
    let board = Board::parse(std::fs::read_to_string(path)?)?;
    let start = std::time::Instant::now();
    let space = Space::new(&board, &mut Finder::new(Places::default()));
    let time = start.elapsed();
    let mut kinds: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut count = BTreeMap::new();
    for p in &space.parts {
        let (how, model) = match &p.source {
            Some(Source::Dress(..)) => continue,
            Some(Source::Fits(i, turns, _)) => ("by its pads", format!("{} {turns}", ecad_models::own().names().nth(*i).unwrap_or(""))),
            Some(Source::Own(i)) => ("by its name", ecad_models::own().names().nth(*i).unwrap_or("").to_owned()),
            Some(Source::BuiltIn(_)) => ("of KiCad", String::new()),
            Some(Source::Made(..)) => ("made", String::new()),
            Some(_) => ("a file", String::new()),
            None => ("none", String::new()),
        };
        *count.entry(how).or_insert(0) += 1;
        let f = &board.footprints[p.footprint as usize];
        let name = format!("{how:12} {} -> {model}", f.lib_id.rsplit(':').next().unwrap_or(""));
        let slot = kinds.entry(name).or_insert((0, f.reference().to_owned()));
        slot.0 += 1;
    }
    for (name, (n, first)) in kinds {
        println!("{n:4} {first:6} {name}");
    }
    println!("{count:?} in {} ms", time.as_millis());
    Ok(())
}

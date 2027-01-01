//! How long it takes to work out a board again after a change, and whether the same comes out as if all were
//! new: `cargo run --release -p ecad-bench --example again -- BOARD...`

use ecad_bench::{Memory, Report, Settings};
use ecad_board::{Board, Edit, EditError, Layer};
use ecad_geom::{MM, pt};
use std::sync::Arc;
use std::time::Instant;

/// The changes that people make, on parts and tracks in the middle of the lists.
type Change = fn(&mut Edit, &Board) -> Result<(), EditError>;
const CHANGES: [(&str, Change); 6] = [
    ("nothing", |_, _| Ok(())),
    ("another value of a resistor", |e, b| {
        let is_one = |f: &&ecad_board::Footprint| f.reference().starts_with('R') && f.value().contains(['0', 'K', 'k']);
        let all: Vec<_> = b.footprints.iter().filter(is_one).collect();
        let Some(f) = all.get(all.len() / 2) else { return Ok(()) };
        let text = f.texts.iter().find(|t| t.field.as_deref() == Some("Value"));
        text.map_or(Ok(()), |t| e.set_text(t.node, "1.21k"))
    }),
    ("a printed name moved", |e, b| {
        let f = &b.footprints[b.footprints.len() / 2];
        f.texts.first().map_or(Ok(()), |t| e.translate(&[t.node], pt(MM, 0)))
    }),
    ("a track moved a bit", |e, b| match b.tracks.get(b.tracks.len() / 2) {
        Some(t) => e.translate(&[t.node], pt(20_000, 0)),
        None => Ok(()),
    }),
    ("a part moved a bit", |e, b| {
        let f = &b.footprints[b.footprints.len() / 2];
        e.translate(&[f.node], pt(50_000, 50_000))
    }),
    ("a wide track of ground gone, or any", |e, b| {
        let ground = |t: &&ecad_board::Track| b.nets[t.net.0 as usize].contains("GND") && t.layer == Layer::F_CU;
        let widest = b.tracks.iter().filter(ground).max_by_key(|t| t.width);
        widest.or(b.tracks.last()).map_or(Ok(()), |t| e.delete(&[t.node]))
    }),
];

fn main() -> Result<(), String> {
    let mut is_good = true;
    for file in std::env::args().skip(1) {
        let mut board = Board::open(file.as_ref()).map_err(|e| e.to_string())?;
        println!("{file}");
        let know = Settings::default();
        let memory = Arc::new(Memory::default());
        let run = |board: &Board, memory: &Arc<Memory>| {
            let start = Instant::now();
            let report = Report::again(board.clone(), None, &know, memory);
            let time = start.elapsed().as_millis();
            (report.map(|r| format!("{r:?}")), time)
        };
        let (first, time) = run(&board, &memory);
        println!("  {time:6} ms at first");
        if let Err(why) = first {
            println!("  {}", why.english());
            continue;
        }
        // What only parts of the board need has to be there after many other changes too.
        for _ in 0..4 {
            let _ = run(&board, &memory);
        }
        for (name, change) in CHANGES {
            let before = board.clone();
            board.edit(name, |e| change(e, &before)).map_err(|e| e.to_string())?;
            let (own, time) = run(&board, &memory);
            let (full, all) = run(&board, &Arc::default());
            let is_same = own == full;
            is_good &= is_same;
            println!("  {time:6} ms instead of {all:6}, {}: {name}", if is_same { "the same" } else { "NOT THE SAME" });
        }
    }
    if is_good { Ok(()) } else { Err("something else came out".to_owned()) }
}

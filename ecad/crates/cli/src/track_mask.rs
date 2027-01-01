//! `ecad track-mask`: the solder mask over tracks, open or closed.

use ecad_board::{Board, Layer};
use ecad_sexpr::NodeId;
use std::collections::HashSet;
use std::path::Path;
use std::process::ExitCode;

/// `ecad track-mask BOARD [open|closed NET|X,Y|all...] [-o OUT]`
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let is_bare = match words.first() {
        None => {
            let open = board.tracks.iter().filter(|t| t.mask_opening).count();
            println!("the solder mask is open over {open} of {} tracks", board.tracks.len());
            return Ok(ExitCode::SUCCESS);
        }
        Some(&"open") => true,
        Some(&"closed") => false,
        Some(other) => return Err(format!("the solder mask is open or closed, not {other}").into()),
    };
    let (mut out, mut tracks) = (file, HashSet::new());
    let mut words = words[1..].iter().copied();
    while let Some(word) = words.next() {
        match word {
            "-o" => out = words.next().ok_or("expected something after -o")?,
            "all" => tracks.extend(board.tracks.iter().map(|t| t.node)),
            _ if word.starts_with('-') => return Err(format!("what is {word}?").into()),
            _ => tracks.extend(crate::track_ends::named(&board, word)?),
        }
    }
    if tracks.is_empty() {
        return Err("name nets, places on tracks such as 100.5,80, or all".into());
    }
    let all: Vec<(NodeId, Layer)> = board.tracks.iter().filter(|t| tracks.contains(&t.node) && t.layer.is_outer_copper()).map(|t| (t.node, t.layer)).collect();
    let inside = tracks.len() - all.len();
    board.edit("Solder mask over tracks", |e| all.iter().try_for_each(|(n, l)| e.set_track_layer(*n, *l, is_bare)))?;
    println!("{} tracks are {} now", all.len(), if is_bare { "bare copper" } else { "covered" });
    if inside > 0 {
        println!("{inside} lie inside the board, where there is no solder mask");
    }
    if all.is_empty() { Ok(ExitCode::SUCCESS) } else { crate::track::save(&mut board, out) }
}

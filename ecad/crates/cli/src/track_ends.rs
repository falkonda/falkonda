//! `ecad track-ends`: tracks that end square instead of round.

use ecad_board::Board;
use ecad_draft::{make_round, make_square, square_ends};
use ecad_sexpr::NodeId;
use std::collections::HashSet;
use std::path::Path;
use std::process::ExitCode;

/// `ecad track-ends BOARD [square|round NET|X,Y|all...] [-o OUT]`
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let is_square = match words.first() {
        None => {
            let all = board.tracks.iter().map(|t| t.node).collect();
            let (done, free) = square_ends(&board, &all);
            println!("{done} ends are square, {} could be", free - done);
            return Ok(ExitCode::SUCCESS);
        }
        Some(&"square") => true,
        Some(&"round") => false,
        Some(other) => return Err(format!("track ends are square or round, not {other}").into()),
    };
    let (mut out, mut tracks) = (file, HashSet::new());
    let mut words = words[1..].iter().copied();
    while let Some(word) = words.next() {
        match word {
            "-o" => out = words.next().ok_or("expected something after -o")?,
            "all" => tracks.extend(board.tracks.iter().map(|t| t.node)),
            _ if word.starts_with('-') => return Err(format!("what is {word}?").into()),
            _ => tracks.extend(named(&board, word)?),
        }
    }
    if tracks.is_empty() {
        return Err("name nets, places on tracks such as 100.5,80, or all".into());
    }
    let change = if is_square { make_square(&board, &tracks) } else { make_round(&board, &tracks) };
    let count = change.len();
    board.edit("Track ends", |e| change.apply(e))?;
    println!("{count} ends are {} now", if is_square { "square" } else { "round" });
    if count == 0 {
        println!("Only an end where no track, via or wider pad goes on can be square");
        return Ok(ExitCode::SUCCESS);
    }
    crate::track::save(&mut board, out)
}

/// The tracks of a net, or those at a place.
pub fn named(board: &Board, word: &str) -> Result<Vec<NodeId>, String> {
    let found: Vec<NodeId> = match crate::track::place(word) {
        Some(p) => {
            let is_at = |t: &&ecad_board::Track| {
                t.mid.is_none() && (ecad_shape::Shape::track(t.start, t.end, t.width).contains(p))
            };
            board.tracks.iter().filter(is_at).map(|t| t.node).collect()
        }
        None => board.tracks.iter().filter(|t| board.nets[t.net.0 as usize] == word).map(|t| t.node).collect(),
    };
    if found.is_empty() { Err(format!("there is no track at {word}, and no net of that name with one")) } else { Ok(found) }
}

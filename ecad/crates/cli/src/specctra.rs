//! `ecad dsn` and `ecad ses`: another autorouter does the tracks.

use ecad_board::Board;
use ecad_rules::Rules;
use ecad_shape::Places;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// `ecad dsn BOARD [OUT.dsn]`
pub fn out(file: &str, words: &[&str]) -> crate::Outcome {
    let board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let to = match words {
        [] => Path::new(file).with_extension("dsn"),
        [to] if !to.starts_with('-') => PathBuf::from(to),
        _ => return Err("ecad dsn BOARD [OUT.dsn]".into()),
    };
    let rules = Rules::load(&board, &Places::new(&board));
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    let design = ecad_specctra::design(&board, &rules, &name)?;
    ecad_save::write(&to, design.text.as_bytes())?;
    println!("{} is written: open it in Freerouting or another router, and bring its session back with `ecad ses`", to.display());
    design.says.iter().for_each(|s| println!("  {s}"));
    Ok(ExitCode::SUCCESS)
}

/// `ecad ses BOARD FILE.ses [-o OUT]`
pub fn back(file: &str, words: &[&str]) -> crate::Outcome {
    let (session, to) = match words {
        [s] => (*s, file),
        [s, "-o", to] => (*s, *to),
        _ => return Err("ecad ses BOARD FILE.ses [-o OUT]".into()),
    };
    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let text = std::fs::read(session).map_err(|e| format!("{session}: {e}"))?;
    let read = ecad_specctra::session(&board, &Rules::load(&board, &Places::new(&board)), &String::from_utf8_lossy(&text)).map_err(|e| format!("{session}: {e}"))?;
    let before = board.clone();
    let old = ecad_autoroute::loose_copper(&before).len();
    board.edit("Tracks of another router", |e| read.put(e, &before))?;
    println!("{} tracks and {} vias are on the board, in the place of {old}", read.copper.tracks.len(), read.copper.vias.len());
    read.says.iter().for_each(|s| println!("  {s}"));
    println!("Check it now with `ecad drc`");
    crate::track::save(&mut board, to)
}

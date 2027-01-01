//! `ecad board-view`: the board for programs that help with repairs.

use ecad_board::Board;
use std::path::Path;
use std::process::ExitCode;

/// `ecad board-view BOARD OUT.brd`
pub fn run(file: &str, out: &str) -> crate::Outcome {
    let board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let (text, parts) = ecad_fab::board_view(&board);
    if parts == 0 {
        return Err("there are no parts with pins on this board".into());
    }
    ecad_save::write(Path::new(out), text)?;
    println!("{out}: {parts} parts with their pins and nets. Tracks are not in such files");
    Ok(ExitCode::SUCCESS)
}

//! A design as a page to look around in, for whoever has no program for boards: `ecad web`.

use crate::Outcome;
use ecad_show::Show;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// `ecad web FILE [OUT.html] [--only] [--variant NAME]`
pub fn run(file: &str, words: &[&str]) -> Outcome {
    let (variant, words) = crate::variants::taken(words)?;
    let (mut out, mut only) = (None, false);
    for word in words {
        match word {
            "--only" => only = true,
            _ if word.starts_with("--") => return Err(format!("unknown option {word}").into()),
            _ if out.is_none() && word.to_lowercase().ends_with(".html") => out = Some(PathBuf::from(word)),
            _ => return Err("the file to write has to end in .html".into()),
        }
    }
    let path = Path::new(file);
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let is_board = file.ends_with(".kicad_pcb");
    let halves = [path.with_extension("kicad_sch"), path.with_extension("kicad_pcb")];
    let wanted = |half: usize| halves[half].exists() && (!only || (half == 1) == is_board);
    let design = if !is_board && !file.ends_with(".kicad_pro") {
        Some(crate::variants::design(file, variant)?)
    } else if wanted(0) {
        Some(crate::variants::design(&halves[0].to_string_lossy(), variant)?)
    } else {
        None
    };
    let mut board = if is_board {
        Some(crate::variants::board(path, variant)?)
    } else if wanted(1) {
        Some(crate::variants::board(&halves[1], variant)?)
    } else {
        None
    };
    if design.is_none() && board.is_none() {
        return Err(format!("beside {file} there is neither a schematic nor a board").into());
    }
    if let Some(board) = &mut board {
        ecad_connect::settle_nets(board);
    }
    let out = out.unwrap_or_else(|| path.with_file_name(format!("{name} design.html")));
    let is_other = |text: String| !text.contains(ecad_show::MARK);
    if out.exists() && std::fs::read_to_string(&out).map_or(true, is_other) {
        return Err(format!("{} is from somebody else, so it stays. Say another name", out.display()).into());
    }
    let show = Show::new(design.as_ref(), board.as_ref(), &name, &ecad_fab::Stamp::now().time[..10]);
    let page = ecad_show::write(&show);
    ecad_save::write(&out, &page)?;
    let sheets = show.views.iter().filter(|v| !v.is_board).count();
    let with = match (sheets, board.is_some()) {
        (0, _) => "the board".to_owned(),
        (1, false) => "the schematic".to_owned(),
        (1, true) => "the schematic and the board".to_owned(),
        (n, false) => format!("{n} sheets"),
        (n, true) => format!("{n} sheets and the board"),
    };
    println!("wrote {}: {with}, {} parts, {:.1} MB", out.display(), show.parts.len(), page.len() as f64 / 1e6);
    println!("  Send it, or put it on a web server. It opens in any browser and needs no network");
    Ok(ExitCode::SUCCESS)
}

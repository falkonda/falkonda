// Else a black window for text opens too.
#![cfg_attr(windows, windows_subsystem = "windows")]

use falkonda::board::Boards;
use ecad_app::{newer, start};
use falkonda::{WHO, install, renew};
use std::path::Path;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    // so that About and what is told after a crash name this program, not only the board app in it
    ecad_app::part_of(env!("CARGO_PKG_VERSION"));
    let mut args = std::env::args_os();
    // under the name of the command for circuit boards it is that command, without a window
    if args.next().is_some_and(|n| ecad_app::install::is_command(Path::new(&n))) {
        return falkonda::command(args.map(|a| a.to_string_lossy().into_owned()).collect());
    }
    let first = args.next().map(|a| a.to_string_lossy().into_owned());
    let by_name = first.is_none() && std::env::current_exe().is_ok_and(|p| install::is_installer(&p));
    let done = match first.as_deref() {
        Some("--install") => put(false),
        None if by_name => put(true),
        Some("--remove") => install::remove().map(|()| println!("Falkonda is gone from the menu. If other programs of ours were there before, they are back. Projects and settings stay.")),
        // these end without a window, and `film` has a word of its own that means something else there
        Some(w) if w == "skill" || app::SCRIPTS.contains(&w) => return falkonda::command(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect()),
        _ => window(),
    };
    match done { Ok(()) => ExitCode::SUCCESS, Err(e) => { start::report(&e); ExitCode::FAILURE } }
}
/// The window, in a program of its own: what breaks there is told here, and other ways to draw are tried if it never shows a picture.
fn window() -> Result<(), String> {
    let mut words: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if !words.iter().any(|w| NO_WINDOW.contains(&w.as_str())) {
        let all: Vec<_> = std::env::args_os().skip(1).collect();
        // a new version that never showed a window goes, and the one before opens
        if let Some(end) = start::watch(&all) { return newer::settle(renew::installed().as_ref(), end, &all).map_err(|e| e.to_string()); }
        if start::wants_small_card() { words.push("--thrifty".into()); }
    }
    // of a board, as in the app for circuit boards alone
    let all = words.len();
    words.retain(|w| w != "--look");
    app::run(WHO, Some(Box::new(Boards::new(words.len() < all))), words)
}
/// Words after the command that end without a window.
const NO_WINDOW: [&str; 5] = ["--do", "--shot", "--help", "-h", "--version"];
fn put(open: bool) -> Result<(), String> {
    let p = install::install()?;
    println!("Falkonda is in the menu now. `ecad help` shows the commands for circuit boards.");
    if open { Command::new(p).spawn().map_err(|e| e.to_string())?; }
    Ok(())
}

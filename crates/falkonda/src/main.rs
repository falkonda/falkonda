// Else a black window for text opens too.
#![cfg_attr(windows, windows_subsystem = "windows")]

use falkonda::board::Boards;
use ecad_app::{newer, start};
use falkonda::{WHO, install, renew};
use std::ffi::OsString;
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
        // AI programs that were connected in the window start it so, as `aide::server` of the board app says
        Some("serve") => return falkonda::command(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect()),
        None if by_name => put(true),
        Some("--remove") => install::remove().map(|()| println!("Falkonda is gone from the menu. If other programs of ours were there before, they are back. Projects and settings stay.")),
        _ => window(),
    };
    match done { Ok(()) => ExitCode::SUCCESS, Err(e) => { if is_quiet() { eprintln!("error: {e}"); } else { start::report(&e); } ExitCode::FAILURE } }
}
/// The window, in a program of its own: what breaks there is told here, and other ways to draw are tried if it never shows a picture.
fn window() -> Result<(), String> {
    let mut words: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if !is_quiet() {
        let all: Vec<_> = std::env::args_os().skip(1).collect();
        // a new version that never showed a window goes, and the one before opens
        if let Some(end) = start::watch(&all) { return ended(end, &all).map_err(|e| e.to_string()); }
        if start::wants_small_card() { words.push("--thrifty".into()); }
    }
    // of a board, as in the app for circuit boards alone
    let all = words.len();
    words.retain(|w| w != "--look");
    app::run(WHO, Some(Box::new(Boards::new(words.len() < all))), words)
}
fn ended(end: Result<(), ecad_app::window::Error>, all: &[OsString]) -> Result<(), ecad_app::window::Error> {
    // the first start after the app for circuit boards alone has fetched this one: that one comes back in the same way
    let Some(old) = install::just_replaced() else { return newer::settle(renew::installed().as_ref(), end, all) };
    let failed = end.is_err();
    newer::settle(Some(&old), end, all)?;
    if failed { let _ = install::remove(); }
    Ok(())
}
/// Words after the command that end without a window.
const NO_WINDOW: [&str; 6] = ["--do", "--shot", "--test", "--help", "-h", "--version"];
/// Whoever calls it so reads what it prints. A message on the screen would wait for a click that never comes.
fn is_quiet() -> bool {
    let words: Vec<_> = std::env::args_os().skip(1).collect();
    words.first().is_some_and(|w| w == "run" || w == "film") || words.iter().any(|w| w.to_str().is_some_and(|w| NO_WINDOW.contains(&w)))
}
fn put(open: bool) -> Result<(), String> {
    let p = install::install()?;
    println!("Falkonda is in the menu now. `ecad help` shows the commands for circuit boards.");
    if open { Command::new(p).spawn().map_err(|e| e.to_string())?; }
    Ok(())
}

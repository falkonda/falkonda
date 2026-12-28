//! Falkonda: circuit boards and the parts around them in one window.
//!
//! The window and everything about parts is the CAD app (`cad/`). A circuit board stands in it as a tab and is the
//! board app (`ecad-app`). Neither of them knows the other one; this is where they meet.
pub mod board;
pub mod install;
pub mod renew;

/// What this program is called. The CAD app shows it wherever it shows its own name.
pub const WHO: app::Who = app::Who { name: "Falkonda", version: env!("CARGO_PKG_VERSION"), id: "falkonda" };

/// The command `ecad` for circuit boards, without a window. It reads its words itself; `words` only say if it is about new versions.
pub fn command(words: Vec<String>) -> std::process::ExitCode {
    use std::process::ExitCode;
    // the board app alone has other versions than this program
    if words.first().is_none_or(|w| w != "upgrade") { return ecad_cli::run(); }
    let rest: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    match renew::command(&rest) { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("error: {e}"); ExitCode::FAILURE } }
}

//! Falkonda: circuit boards and the parts around them in one window.
//!
//! The window and everything about parts is the CAD app (`cad/`). A circuit board stands in it as a tab and is the
//! board app (`ecad-app`). Neither of them knows the other one; this is where they meet.
pub mod board;
pub mod install;
pub mod renew;
pub mod skill;

/// What this program is called. The CAD app shows it wherever it shows its own name.
pub const WHO: app::Who = app::Who { name: "Falkonda", version: env!("CARGO_PKG_VERSION"), id: "falkonda" };

/// The command `ecad`, without a window. For circuit boards it reads its words itself; `words` only say if it is about new
/// versions, parts, or the window used by words, which the board app does not know. So one command is enough for everything.
pub fn command(words: Vec<String>) -> std::process::ExitCode {
    use std::process::ExitCode;
    let rest = || words[1..].iter().map(String::as_str).collect::<Vec<_>>();
    // the board app alone has other versions than this program, and knows only its own skill
    let done = match words.first().map(String::as_str) {
        Some("upgrade") => renew::command(&rest()),
        Some("skill") => skill::command(&rest()),
        Some(w) if app::SCRIPTS.contains(&w) => app_film::command::command(w == "film", words[1..].iter().cloned()).and_then(|made| if made { Ok(()) } else { Err("Nothing was made".into()) }),
        // the window by words, which shows none
        Some(w) if w.starts_with("--") && words.iter().any(|w| ["--do", "--shot"].contains(&w.as_str())) => {
            ecad_app::part_of(env!("CARGO_PKG_VERSION"));
            app::run(WHO, Some(Box::new(board::Boards::new(false))), words)
        }
        _ => return ecad_cli::run(),
    };
    match done { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("error: {e}"); ExitCode::FAILURE } }
}

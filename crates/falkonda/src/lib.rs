//! Falkonda: circuit boards and the parts around them in one window.
//!
//! The window and everything about parts is the CAD app (`cad/`). A circuit board stands in it as a tab and is the
//! board app (`ecad-app`). Neither of them knows the other one; this is where they meet.
pub mod board;
pub mod chosen;
pub mod install;
pub mod renew;

/// What this program is called. The CAD app shows it wherever it shows its own name.
pub const WHO: app::Who = app::Who { name: "Falkonda", version: env!("CARGO_PKG_VERSION"), id: "falkonda" };

/// The command `ecad` for circuit boards, without a window. It reads its words itself; `words` only say if it is about
/// new versions, or about pictures and films of parts, which the board app does not know.
pub fn command(words: Vec<String>) -> std::process::ExitCode {
    use std::process::ExitCode;
    // the board app alone has other versions than this program
    let done = match words.first().map(String::as_str) {
        Some("upgrade") => renew::command(&words[1..].iter().map(String::as_str).collect::<Vec<_>>()),
        Some("film") => app_film::command::command(words.into_iter().skip(1)).and_then(|made| if made { Ok(()) } else { Err("Nothing was made".into()) }),
        _ => return ecad_app::speed::or_command(),
    };
    match done { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("error: {e}"); ExitCode::FAILURE } }
}

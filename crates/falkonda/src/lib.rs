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

/// First words that the CAD app does without a window, if something follows them.
const COMMANDS: [&str; 10] = ["run", "film", "robot", "cable", "sizes", "howto", "page", "stack", "diff", "merge"];
/// Words anywhere that end without a window.
const NO_WINDOW: [&str; 17] = [
    "--do", "--shot", "--test", "--help", "-h", "--version", "--lighter", "--make", "--flatten", "--print", "--mill", "--machine", "--cuts",
    "--cut-list", "--gcode", "--nest", "--mould",
];
/// Whether a window comes from these words, which then is watched over.
pub fn opens_a_window(words: &[String]) -> bool {
    !(words.first().is_some_and(|w| COMMANDS.contains(&w.as_str())) || words.iter().any(|w| NO_WINDOW.contains(&w.as_str())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The CAD app gets new ones now and then. Each one it knows has to be known here too.
    #[test]
    fn what_needs_no_window_gets_none() {
        let theirs = include_str!("../../../cad/crates/app/src/lib.rs");
        let list = theirs.lines().find(|l| l.contains("a != \"film\"")).expect("the list of the CAD app stands elsewhere now");
        let words: Vec<&str> = list.split("a != \"").skip(1).filter_map(|w| w.split('"').next()).collect();
        assert!(words.len() > 15, "{words:?}");
        for w in words { assert!(!opens_a_window(&[w.to_owned(), "file.cad".to_owned()]), "{w} would open a window"); }
        assert!(opens_a_window(&[]) && opens_a_window(&["merge.cad".to_owned()]));
    }
}

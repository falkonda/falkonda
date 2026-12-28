//! The command on its own, without the window around it: quick to build.
fn main() -> std::process::ExitCode {
    match app_film::command::command(std::env::args().skip(1)) { Ok(true) => 0.into(), Ok(false) => 1.into(), Err(e) => { eprintln!("{e}"); 2.into() } }
}

//! The command for circuit boards on Windows. There a program with a window cannot write into a terminal, so the command is a program
//! of its own. On Linux the one program answers to both names.
fn main() -> std::process::ExitCode { falkonda::command(std::env::args().skip(1).collect()) }

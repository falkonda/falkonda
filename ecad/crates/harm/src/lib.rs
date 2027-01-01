//! Damages real files in many ways and looks whether a reader falls over: a panic, a full stack, too much memory, or no
//! end. No file may bring the program down. How to use it: `docs/notes/damaged-files.md`.

pub mod cover;
pub mod damage;
pub mod readers;
pub mod watch;

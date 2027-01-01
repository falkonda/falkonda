//! Debuggers join the programs on a running board as they join a real board with a probe: gdb, and all that talks its
//! language, such as VS Code. While a program stands, the time of the whole board stands.
//!
//! [`Debugger`] listens, on this computer alone. [`Eyes`] lets the board stand still by itself when a voltage does
//! something. [`Lines`] tells which line of a program an instruction belongs to.

mod eyes;
mod lines;
mod server;
mod session;

pub use eyes::{Eyes, Wanted};
pub use lines::{Lines, Place};
pub use server::{Debugger, FIRST, Port};

//! Puts the program that runs on the simulated board onto the real one: through a probe (SWD, JTAG), the serial port or
//! USB. What was on the chip can be read and kept before. Each thing that can go wrong has a sentence of its own.
//!
//! It was only tried with stand-ins, [`stand`], which follow the published protocols and have the simulated chip behind
//! them. Nobody here had a real board on the table.

mod chips;
mod link;
mod load;
mod probe;
pub mod serial;
pub mod stand;
mod trouble;
pub mod usb;

pub use link::{Found, Link, Look, Piece, Step, Tell};
pub use load::{Load, kept, save};
pub use probe::Arm;
pub use serial::{Esp, Line, Port, Real, Stk, Stm, ports};
pub use usb::{Dfu, Drive, Pico, Plug, Risc};
pub use trouble::{Done, Trouble};

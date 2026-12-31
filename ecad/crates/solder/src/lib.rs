//! Finds small parts that would stand up or sit crooked in the oven.
//!
//! A chip resistor or capacitor stands up when the solder melts at one end first and pulls. That
//! happens where one pad hangs on much more copper than the other, as that pad stays behind while
//! the board heats up.

mod dots;
mod look;
mod oven;
mod paste;
mod small;

pub use look::{Fault, Hangs, Kind, Look, Memory, Seen, ends};
pub use oven::{Bed, Ends, Grain, Oven};
pub use small::{Made, Size, Small};

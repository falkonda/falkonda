//! What makes a board and its assembly dearer than they need to be, in plain words, and what a change would save.
//!
//! [`look`] only looks. [`prove`] makes one change on a copy, then runs all checks and the simulation again, and gives
//! the board only if nothing got worse. Steps and amounts are from the pages of factories, with the day on which they
//! were read, or typed in by the person. Nothing is fetched.

mod look;
mod price;
mod prove;
mod values;

pub use look::{Found, Hint, Kind, Stage, Step, look};
pub use price::{Prices, What};
pub use prove::{Done, No, prove};
pub use values::Join;

/// What a change is called where one can take it back.
pub const LABEL: &str = ecad_say::word!("Make it cheaper");

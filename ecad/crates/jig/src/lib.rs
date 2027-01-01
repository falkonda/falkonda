//! A frame that tests finished boards: needles touch all nets at once, a lid presses the board down on them, and a
//! small controller board measures whether all voltages are as they should be.
//!
//! Heights count from the lower side of the board when it is pressed down, in millimetres.

mod bumps;
mod frame;
mod stack;

pub use frame::{Ask, Frame, Held, Needle, Needles, Stands};
pub use stack::{Printed, Slab};

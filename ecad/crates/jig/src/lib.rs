//! A frame that tests finished boards: needles touch all nets at once, a lid presses the board down on them, and a
//! small controller board measures whether all voltages are as they should be.
//!
//! Heights count from the lower side of the board when it is pressed down, in millimetres.

mod bumps;
mod frame;
#[allow(dead_code)]
mod judge;
mod stack;
mod tester;
mod whole;

pub use frame::{Ask, Frame, Held, Needle, Needles, Stands};
pub use stack::{Printed, Slab};
pub use tester::{Channel, Divider, Seen, Tester, Wants, reference};
pub use whole::{Made, make};

//! Pairs as exact as signals of 10 Gbit/s and more want them.
//!
//! Two lines of a pair have to be equally long, but that is not all. One that falls behind in a bend and catches up
//! at the other end of the board was behind all the way, and what it was behind turned into noise. [`Along`] shows
//! where that happens, [`mend`] evens it right there, and [`Glass`] tells what the threads in the board add to it.

mod along;
mod glass;
mod mend;
mod words;

pub use along::{Along, Cause, EXACT, Jump, Mark, Need, nets_of, pairs};
pub use glass::{BEARABLE, Glass, Known, Weave};
pub use words::{Behind, HARM, behind, ps};
pub use mend::{ANGLE, How, Mended, Put, RULED, Woven, mend, weave, zigzag};

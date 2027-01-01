//! Lattice iCE40, by what Project IceStorm found out.

pub mod bits;
mod chip;
mod fabric;
mod part;

pub use bits::{Bits, Die};
pub use chip::Chip;
pub use fabric::{build, pad};
pub use part::{Loads, Part, Use};

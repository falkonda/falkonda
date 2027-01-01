//! Lattice iCE40, by what Project IceStorm found out.

pub mod bits;
mod chip;
mod fabric;

pub use bits::{Bits, Die};
pub use chip::Chip;
pub use fabric::{build, pad};

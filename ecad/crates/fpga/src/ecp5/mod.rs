//! Lattice ECP5, by what Project Trellis found out.

pub mod bits;
mod blocks;
mod chip;
mod fabric;
mod pins;

pub use bits::{Bits, Die};
pub use chip::Chip;
pub use fabric::build;
pub use pins::FLASH_CLOCK;

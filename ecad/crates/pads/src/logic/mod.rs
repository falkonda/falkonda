//! Schematics of PADS Logic, once called PowerLogic.

pub mod binary;
mod convert;
pub mod design;
pub(crate) mod library;
mod mend;
mod nets;
pub(crate) mod symbol;
pub mod text;

pub use convert::convert;

use design::Design;

/// Whether a file that begins like this is a schematic.
pub fn is_one(head: &[u8]) -> bool {
    text::is_schematic(head) || binary::is_schematic(head)
}

/// A schematic of any kind. `None` if the file is something else.
pub fn read(data: &[u8]) -> Option<Design> {
    text::read(data).or_else(|| binary::read(data))
}

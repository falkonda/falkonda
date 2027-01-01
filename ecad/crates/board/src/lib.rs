//! The board data model and its reader.
//!
//! ```no_run
//! let text = std::fs::read_to_string("board.kicad_pcb")?;
//! let board = ecad_board::Board::parse(text)?;
//! println!("{} footprints", board.footprints.len());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod annotate;
mod clip;
mod convert;
mod edit;
mod items;
mod layer;
mod model;
mod motion;
mod place;
mod read;
mod stackup;
mod variants;

pub use clip::Pasted;
pub use convert::net_tie_groups;
pub use ecad_edit::EditError;
pub use edit::Edit;
pub use layer::{Layer, LayerSet};
pub use model::*;
pub use ecad_project::{Setting, Variant, Vary};
pub use read::{BLANK, ReadError};
pub use stackup::{BEHIND_METAL, METAL_EDGE, METAL_HEADS, METAL_HOLE, conducts, has_chosen_stack, is_aluminium, is_on_metal, metal_hole_room, set_mask_color, set_stackup, sheets, stack_word};
pub use variants::{Difference, differences};

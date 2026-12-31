//! How warm each place of a board gets.
//!
//! The board is cut into cells, on each copper layer and between layers that lie far apart. How
//! well a cell passes heat on follows from the copper in it, seen in a picture with much smaller
//! dots. Vias and plated holes join the layers. Air takes heat away on both sides and at the
//! edges, by its own flow and by radiation. Parts bring heat in through their pads.

mod air;
mod body;
pub mod dots;
mod map;
mod package;
mod picture;
pub mod shell;
mod warmth;

pub use air::{Air, Flow};
pub use body::{Body, Passes, Sheet, insulation};
pub use map::Map;
pub use package::Paths;
pub use dots::{Dots, Field};
pub use picture::{Picture, Shown, color, steps};
pub use shell::{Around, Enclose, Shell};
pub use warmth::{Source, Spot, Warmth};

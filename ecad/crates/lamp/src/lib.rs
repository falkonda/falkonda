//! Boards full of lights, laid out the way people draw them: each string has an equal sector or row of its own, what drives
//! it stands at the end of it at the same place in each, and tracks are true arcs and straight lines. The copper areas
//! that take the heat away follow the tracks, so their gaps are round and straight as well.
//!
//! [`companions`] finds places for all parts that are no lights. [`lay_lights`] lays the tracks of a board whose parts have
//! their places. Both say so if a board is not that simple, and leave it to the placer and the router then.

mod bands;
mod body;
mod grid;
mod lay;
mod maze;
mod plan;
mod scene;

pub use bands::{Bands, Shared};
pub use body::between;
pub use lay::{Laid, lay_lights};
pub use plan::{Companions, companions};

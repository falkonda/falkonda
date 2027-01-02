//! Air and water around and through bodies.
//!
//! [`grid`] lays a grid whose planes follow the flat faces of the bodies, [`cut`] finds where their surfaces cut its lines and how much
//! of every side of a cell is open. [`flow`] marches speed and pressure through time on it until they settle or their mean does,
//! [`warm`] does the same for heat in the fluid and in the bodies at once. `tests/known.rs` compares all of it with published answers.
//! Lengths are metres, everything else follows from that.
// numbers of directions, cells and lines are clearer than iterators in these sums
#![allow(clippy::needless_range_loop, clippy::type_complexity, clippy::too_many_arguments)]
pub mod cut;
pub mod flow;
pub mod grid;
pub mod many;
pub mod run;
pub mod seven;
pub mod warm;

pub type P = [f64; 3];

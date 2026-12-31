//! How currents spread over the copper of a board, and what they lose on the way.

mod loops;
pub mod memory;
pub mod mesh;
mod net;
pub mod pieces;
mod plates;
pub mod solve;

pub use loops::{Grounds, Loops};
pub use ecad_poly::PolySet;
pub use plates::Plate;
pub use net::{Flow, Hole, Net, Picture, Sheet, describe_all};

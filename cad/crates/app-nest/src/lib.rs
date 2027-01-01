//! Many flat parts on few sheets, and the way of the cutter through them.
pub mod cut;
pub mod file;
pub mod nest;
pub mod ring;
mod search;
mod world;
pub use nest::{Ask, Laid, Nest, Part, Spot, Stock, Turn, Watch, Wrong, nest, wrong};
pub use ring::{Box2, Pose, Ring, Way};

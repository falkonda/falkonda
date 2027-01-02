//! Strength and heat of bodies.
//!
//! [`strength::solve`] and [`heat::solve`] are the two sums. The bodies lie on a grid of quadratic cells that their surface cuts
//! exactly ([`cells`]), so no mesh has to be made. `tests/known.rs` compares both with published answers.
// numbers of directions, nodes and points are clearer than iterators in these sums
#![allow(clippy::needless_range_loop, clippy::type_complexity, clippy::too_many_arguments)]
pub mod blocks;
pub mod cells;
pub mod eigen;
pub mod heat;
pub mod meet;
pub mod shape;
pub mod strength;
pub mod sway;
pub mod system;

/// Bodies that are no further apart than this touch, mm.
pub const NEAR: f64 = 0.02;

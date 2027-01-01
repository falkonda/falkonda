//! Joins, cuts and grows polygons.
//!
//! This is clipper2-rust 2.0.0 by Lars Brubaker (<https://github.com/larsbrubaker/clipper2-rust>), a port of Clipper2
//! by Angus Johnson, under the Boost licence beside this file. That version is the Clipper2 3.0.0 that KiCad 11
//! carries, and later ones give other points, so it stays as it is but for its speed: every change here has to give
//! the same points in the same order. Only the files that `ecad-poly` needs are here. What was changed is marked with
//! "Falkonda".

#![forbid(unsafe_code)]
#![allow(clippy::all, dead_code)]

pub mod core;
pub mod engine;
mod engine_fns;
pub mod engine_public;
pub mod offset;
mod offset_orientation;
mod stripe_index;

pub use crate::core::*;
pub use engine_fns::path2_contains_path1;

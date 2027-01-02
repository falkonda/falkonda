//! Shafts, rolling bearings, bolted joints and springs from load, speed and life: how big they have to be, and whether they hold.
//! Without a screen and without a kernel: numbers in, numbers out. Lengths in mm, forces in N, twists in Nmm, stresses in N/mm², speeds in turns a
//! minute, times in hours. Each sum says where it comes from; what was checked against published examples is in `tests/published.rs`.
#![allow(clippy::too_many_arguments)]

pub mod bearing;
pub mod bolt;
pub mod catalog;
pub mod fit;
pub mod line;
pub mod notch;
pub mod shaft;
pub mod spring;
pub mod stuff;

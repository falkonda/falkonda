//! The path tracing kernel of Cycles (`src/kernel`), ported to Rust.
//!
//! One file per C++ file, with the names of the original. `docs/KERNEL.md` tells how C++ things look here.

#![cfg_attr(target_arch = "nvptx64", no_std)]
#![deny(unsafe_code)]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types)]
#![allow(clippy::too_many_arguments, clippy::excessive_precision, clippy::approx_constant)]
/* Until the last function that only says `unimplemented!` is written. */
#![allow(unused_variables, unused_imports)]

#[macro_use]
pub mod pod;

pub mod bake;
pub mod bvh;
pub mod camera;
pub mod closure;
pub mod constants;
pub mod data_arrays;
pub mod data_template;
pub mod device;
pub mod features;
pub mod film;
pub mod generic;
pub mod geom;
pub mod globals;
pub mod integrator;
pub mod light;
pub mod sample;
pub mod support;
pub mod svm;
pub mod tables;
pub mod types;
pub mod types_image;
pub mod util;

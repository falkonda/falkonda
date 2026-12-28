//! Scene, shader graph, BVH building and XML reader of Cycles (src/scene, src/graph, src/bvh), ported to Rust.
//!
//! The folders are those of the original: `scene`, `graph`, `bvh`, `app` (the XML reader), `sky` (third_party/sky) and
//! `util` for what `render-math` does not have.

/* Names and lengths of argument lists are the original's, so that both can be read side by side. */
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types)]
#![allow(clippy::too_many_arguments, clippy::excessive_precision, clippy::approx_constant, clippy::needless_range_loop)]

pub mod app;
pub mod bvh;
pub mod graph;
pub mod pass;
pub mod scene;
pub mod sky;
pub mod util;

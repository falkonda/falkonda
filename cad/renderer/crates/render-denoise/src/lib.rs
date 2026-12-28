//! Noise removal for rendered pictures: the networks and weights of Open Image Denoise 2.5 (Intel, Apache License 2.0),
//! computed in Rust. Written new; how the library calculates was found out from its weights, from its answers and from its
//! machine code. On a processor with AVX2 the results have the same bits as the library's on such a processor.
//!
//! - `filter`: the way in. Picks the weights, cuts large pictures into tiles, runs everything.
//! - `network`: the steps and numbers of the networks, without a word on how they are computed.
//! - `weights`, `tza`: the files with the numbers.
//! - `transfer`, `exposure`: how brightness goes into the network and out again.
//! - `cpu`: the computation on the processor.
//! - `engine`: what a graphics card has to offer to do it instead.

#![allow(clippy::excessive_precision)]

pub mod cpu;
pub mod engine;
pub mod exposure;
pub mod filter;
pub mod lanes;
pub mod network;
pub mod transfer;
pub mod tza;
pub mod weights;

pub use filter::{Error, Filter, Image, Images, Main, Quality};

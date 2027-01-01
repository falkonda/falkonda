//! FPGAs that run their real bitstream: what the bits join becomes a list of cells ([`design`]), and [`run`] works
//! them out, whole words of 64 at once and only where something has changed. Nothing in here knows of circuits.

pub mod design;
pub mod ecp5;
pub mod ice40;
pub mod part;
pub mod run;
pub mod simplify;
pub mod words;

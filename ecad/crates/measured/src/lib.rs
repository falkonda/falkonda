//! What was really measured, beside what the simulation says: files of oscilloscopes and logic analysers are read
//! ([`open`]), lined up with simulated curves by themselves ([`line_up`]), compared in numbers ([`shape`]), and the
//! likely reason for a difference is told ([`why`]). Buses are read out as text ([`bus`]).

pub mod beside;
pub mod bus;
pub mod cause;
mod curve;
pub mod line_up;
mod open;
pub mod shape;
mod sigrok;
mod sound;
mod table;
mod vcd;
pub mod why;
mod words;

pub use curve::{Channel, Curve, Measured, Times, Unit};
pub use open::{ENDINGS, Settings, is_one, open, read};

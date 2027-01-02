//! Does it still fit when every part is a bit off? Between two faces of an assembly lies a chain of sizes, and each of them has a tolerance.
//!
//! - [`find`](find::find) finds the chain: through which parts it runs, which sizes of them count, and where a pin has play in its hole.
//!   Where joints turn because of the sizes, as in a crank or a clutch, the joints are closed anew for each size ([`turn::Turned`]).
//! - [`Chain`] adds it up: the smallest and the largest gap there can be, where nearly all of them lie, how many do not fit, and which
//!   size matters most.
//! - [`Chain::mend`] looks for the cheapest tighter tolerances with which it fits, and says by how much a size would have to be another one.
//!
//! Lengths are in mm. Nothing in here knows a shape, a drawing or a screen: who asks tells what faces there are and how far a size may be off.
#![deny(unsafe_code)]
#![allow(clippy::neg_cmp_op_on_partial_ord)] // !(a > b) is on purpose: it also catches what is no number

pub mod find;
mod law;
mod mend;
mod sum;
pub mod turn;

pub use mend::{Mend, Tighter, cost, grade, rounded};
pub use sum::{Bent, Chain, Lies, Link, Play, Rule, Spread, Want};

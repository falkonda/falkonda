//! A whole product in one simulation: the program on the processor of its board turns a motor, the joints of the assembly move with it,
//! and what they press, turn, weigh and run against acts back on the board.
//!
//! [`Machine`] is the assembly as something heavy, [`Weight`] what is heavy in it.
#![deny(unsafe_code)]
#![allow(clippy::neg_cmp_op_on_partial_ord)] // !(a > b) is on purpose: it also catches what is no number

mod machine;
mod run;
mod weight;

pub use machine::{EARTH, Felt, LOOSE, Machine};
pub use run::{Act, Burden, Does, Drive, Port, Power, Run, Shaft};
pub use weight::Weight;

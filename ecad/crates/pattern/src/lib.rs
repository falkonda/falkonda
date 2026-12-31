//! Spreads equal parts evenly over a board: the LEDs of a lamp in rings, in a grid, along the edge or in a row, turned so
//! that each string runs from one to the next without crossing another.
//!
//! [`groups`] finds what belongs together, on its own if a board is a lamp or because the field [`FIELD`] says so. [`lay`]
//! works out the places. It is all calculated, so the same board gets the same places, and one can say why. [`Even`] and
//! [`Beam`] say in numbers how even that is.

mod even;
mod spots;
mod strings;
mod words;

pub use even::{Beam, Even, nearest};
pub use spots::{Ask, Laid, Spot, circle, crossings, lay, round, size};
pub use strings::{Group, group, groups};
pub use words::{FIELD, Kind, Pattern};

#[cfg(test)]
mod tests;

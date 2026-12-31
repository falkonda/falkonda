//! What two versions of a board do differently. Each is powered up in simulation and its fast signals are looked
//! at, and then the numbers are compared: `U1 is 8 °C cooler`, `+3V3 starts 2 ms later`.
//!
//! Both versions go through the same models, so what those get wrong is mostly wrong on both sides, and a difference
//! is surer than the numbers it is made of. What the calculation itself can't tell apart is no difference: see
//! [`Least`].

mod behaviour;
mod least;
mod pace;
mod shifts;

pub use behaviour::{Behaviour, Edge, Way};
pub use least::Least;
pub use pace::{Beat, Pace, Shine};
pub use shifts::{Kind, Shift, Turn, headline, shifts};

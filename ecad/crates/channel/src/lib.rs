//! The way of a signal over a board, from chip to chip: what its tracks, holes, pads and small parts
//! do to it.

mod channel;
mod choices;
mod eye;
mod flow;
mod makers;
mod models;
mod pins;
mod step;
mod traffic;
mod why;

pub use channel::{Channel, End, Held, INSIDE, Without, branch, is_small};
pub use choices::{Choices, ENDING as CHOICES_ENDING, Takes, corner_of, word_of};
pub use eye::{Circuit, Eyes, Sight, usual};
pub use flow::{Flow, Mode, Talk};
pub use ecad_ibis::{Corner, Side};
pub use models::{Because, Chip, Group, Fit, Found, Models, PinModel, Taken, Why};
pub use pins::{Named, in_words};
pub use step::{Drive, Real, Shape, Step, calming, calming_with, steps, steps_with};
pub use traffic::{Limit, Traffic};
pub use why::{Change, is_worth};

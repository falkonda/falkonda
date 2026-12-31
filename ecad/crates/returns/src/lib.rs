//! Where the current of a fast signal comes back. It flows through the ground and supply areas near the track,
//! right below it if they let it, and around their gaps if not. The larger the loop that both make, the more the
//! signal sends into the air and picks up.

mod back;
pub mod field;
mod paths;
pub mod sheet;
pub mod solve;
mod wave;
mod way;
mod words;

pub use back::{Back, Fault, Flat, Jump, Spread, harm, nets_of};
pub use paths::Dot;
pub use way::{Of, Step, Way};
pub use words::{Words, bears};

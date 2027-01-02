//! Two versions of a project: what differs, in words, and how the changes of two people come together without losing one.
//!
//! [`compare`] lists what is different, [`summary`] says it in one line. Nothing of the window is known here.
mod known;
mod compare;
mod duties;
mod gears;
mod merge;
mod node;
mod rows;
mod shape;
mod take;
mod team;
mod words;

pub use compare::{At, Change, Did, Kind, compare, summary};
pub use merge::{Clash, Has, Merged, Winner, merge};
pub use shape::{FaceAt, Shapes, Solid, Spot, Sums, shapes, sums, way_words};
pub use team::note_on;
pub use take::{Also, take};

pub(crate) fn words_upper(s: &str) -> String { let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }

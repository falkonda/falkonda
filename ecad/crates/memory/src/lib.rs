//! The time that each line of a memory has to spare.
//!
//! A memory reads its lines at one moment, and each of them has to be there some time before it and stay some time after
//! it. Chips take most of that time. The board takes the rest: ways that are not equally long, echoes, neighbours and
//! the noise of the reference. What nobody takes is left over, and below zero the line is read wrongly. Equal lengths
//! are only one of these shares, so this tells more than a table of lengths, and allows more too.
//!
//! The sum is the one that Micron shows in TN-41-13, table 6, and nothing in it has to be typed in.

mod budget;
mod case;
mod numbers;
mod repair;
mod speed;
mod supply;
mod words;

pub use budget::{Aim, Bus, Line, Options, Share, aims, check, traffic};
pub use case::{Given, give, lengths};
pub use numbers::{Level, Numbers, Takes, numbers};
pub use repair::{Repaired, repair};
pub use speed::{Because, Controller, Own, Speed, grade, speed};
pub use supply::Feed;

//! Films, pictures and sound of others: opens their files and gives them picture by picture and as samples.
//! Knows neither the document nor the window. Files come from anywhere, so nothing in them is believed: what does not fit is said, never a panic.
pub mod heard;
pub mod mov;
pub mod seen;

pub use heard::{Aac, Pcm, RATE, aac};
pub use mov::Movie;
pub use seen::{Pixels, Reader, scaled};

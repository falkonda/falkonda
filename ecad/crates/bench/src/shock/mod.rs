//! What is over in an instant: sparks from hands and cables, and the kick of coils.

mod circuit;
mod clamp;
mod gun;
mod kick;
mod spark;
mod words;
mod zone;

pub use gun::standard;
pub use kick::{Bare, Catcher, Jump, Kick, KickFault, Kicks, Load};
pub use words::{NO_LAB, Pins, Says};
pub use spark::{Fails, Flash, Hit, MOST, Near, Reach, Shield, Spark, Sparks, USUAL};

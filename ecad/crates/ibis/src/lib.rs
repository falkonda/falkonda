//! What chip makers say about the pins of their chips, in files of the kind IBIS (`.ibs`): how hard a pin drives, how
//! it takes a signal, what its package adds, and which settings it has.
//!
//! [`File::read`] keeps what the file says, [`Buffer`] is one pin with one setting that works, and [`Meeting`] lets
//! such pins send to each other over a network of lines. Knows nothing of boards.

mod buffer;
mod curve;
mod file;
mod meet;
mod number;
mod open;
mod read;
mod spice;

pub use buffer::{Buffer, Flaw, Side};
pub use curve::Curve;
pub use file::*;
pub use meet::{Fault, Meeting, Play, Seat};
pub use number::number;
pub use open::{Opened, is_inside, open, open_bytes};

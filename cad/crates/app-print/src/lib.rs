//! 3D printing: see `Cargo.toml`.
//!
//! ```text
//! let print = slice(shape, None, &Settings::default(), &Watch::default());
//! ```
pub mod area;
#[doc(hidden)]
pub mod back;
mod below;
mod check;
mod fill;
mod gcode;
mod machines;
mod motion;
mod near;
mod notes;
mod section;
mod settings;
mod sides;
mod skin;
mod spine;
mod walls;
mod weave;
mod work;

pub use check::{Also, Check, Fix, Grade, checks, grams, hours, num, patch, roomier, tip};
pub use gcode::gcode;
pub use machines::{FILAMENTS, Filament, Hurdle, PRINTERS, Printer, Speaks, filament, hurdle, printer};
pub use motion::Corner;
pub use notes::Note;
pub use settings::{Kind, Pattern, Settings, Speed, bead, pitch};
pub use sides::{Side, around, few, guess, laid, rank, turns, weigh, why};
pub use skin::{AS_DRAWN, Place, Shape, Skin, placed};
pub use walls::Run;
pub use weave::{Braid, FIRST, Tip, Weave, weave};
pub use work::{Layer, Print, SLOWEST, Step, Sum, Watch, slice};

#[cfg(test)]
mod tests;

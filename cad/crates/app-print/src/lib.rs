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
mod plan;
mod row;
mod section;
mod settings;
mod sides;
mod skin;
mod spine;
mod tower;
mod tree;
mod trial;
mod walls;
mod weave;
mod work;

pub use check::{Also, Check, Fix, Grade, checks, grams, hours, num, patch, roomier, tip};
pub use gcode::{NEW, gcode, gcode_of};
pub use machines::{FILAMENTS, Filament, Hurdle, PRINTERS, Printer, Speaks, filament, hurdle, printer};
pub use motion::Corner;
pub use notes::Note;
pub use row::{beside, most};
pub use settings::{Band, Does, Kind, Pattern, Prop, Seam, Settings, Speed, Swap, Tune, Zone, bead, pitch};
pub use sides::{giant, Side, around, few, guess, laid, rank, turns, weigh, why};
pub use skin::{AS_DRAWN, Place, Shape, Skin, placed};
pub use trial::{Learned, Tower, Trial, learn, trial};
pub use walls::Run;
pub use weave::{Braid, FIRST, LOOKS_EACH, Tip, Weave, weave};
pub use work::{Layer, Part, Print, SLOWEST, Step, Sum, Watch, slice, slice_all};

#[cfg(test)]
mod tests;

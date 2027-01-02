//! Curved skins laid flat.
pub mod cut;
pub mod lay;
pub mod relax;
pub mod skin;
mod sparse;
pub use cut::{Cut, Piece, Rim, pieces};
pub use lay::{Laid, Strain, Stuff, Thread, lay};
pub use relax::Law;
pub use skin::{Edge, Input, Is, Skin};
pub mod pattern;
pub mod propose;
pub use pattern::{Cloth, Seam, Sewing, Sewn, Side, Word, sew};
pub use propose::{Proposal, Wish, propose};
pub mod file;
pub use file::Paper;
pub mod whole;
pub use whole::{KINDS, Kind, Order, Pattern, kind, pattern, stuff};

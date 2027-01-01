//! A board in its real case.
//!
//! The case comes as a STEP file from whatever program drew it. [`Case`] reads it, [`seat`] finds where the board stands
//! in it, [`meetings`] says whether plugs, buttons, lamps and screens meet their openings, and [`Inside`] gives the way
//! of the warmth from the board through the air and the walls to the outside.
//!
//! All coordinates are millimetres.

mod cable;
mod case;
mod clash;
mod fitted;
mod grid;
mod guest;
mod inside;
mod look;
mod matter;
mod meet;
mod packed;
mod risks;
mod seat;
mod setup;
mod several;
mod shared;
mod tree;
mod want;
mod warm;

pub use cable::Run;
pub use case::{Case, Piece};
pub use clash::{Clash, clashes};
pub use fitted::{Fitted, PartBody, ScrewHole, Seat, Solids};
pub use inside::{Inside, Use};
pub use look::{About, Finding, Look, of_heat, turned};
pub use matter::{ALL as MATTERS, Matter, PLASTIC};
pub use meet::{Level, Meeting, meetings};
pub use packed::{Packed, Told};
pub use seat::{Found, How, seats};
pub use setup::{ENDING, Setup};
pub use several::Put;
pub use shared::{Feed, Shared, Works};
pub use tree::{P, Room, Tree, Triangle, middle, size};
pub use want::{Outline, Plug, Want, What, mm, wants};
pub use warm::Warm;

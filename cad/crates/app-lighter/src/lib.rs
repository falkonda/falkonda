//! Makes a part lighter by itself: see `Cargo.toml`.
/// For the one who works on this: `LIGHTER=1` tells what it does, `LIGHTER=2` also draws what stays.
fn talks(much: u8) -> bool { std::env::var("LIGHTER").is_ok_and(|v| v.parse().unwrap_or(1) >= much) }
macro_rules! note { ($t:expr) => { if crate::talks(1) { eprintln!("{}", $t); } } }
mod alike;
pub mod grow;
pub mod line;
pub mod multi;
pub mod plan;
pub mod stiff;
mod steps;
mod search;

pub use search::{Found, Offer, Told, lighter, once};

use app_doc::Face;

/// How it is made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Made { /** Every flat wall is cut straight through its thickness. */ #[default] Cut, /** From all sides on which there is a flat face. */ Sides }

/// What is wanted.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub made: Made,
    /// Only cuts along this axis.
    pub axis: Option<usize>,
    /// How many times over it has to hold.
    pub want: f64,
    /// How far it may move at most, mm.
    pub most: Option<f64>,
    /// The thinnest bar, and the smallest round of a corner, mm. Chosen by the size of the part if nobody says it.
    pub wall: Option<f64>, pub corner: Option<f64>,
    /// Faces that stay beside those that are held and pushed.
    pub keep: Vec<Face>,
    /// All round holes stay. The outline stays.
    pub holes: bool, pub outline: bool,
}
impl Default for Wish { fn default() -> Self { Wish { made: Made::Cut, axis: None, want: 2.0, most: None, wall: None, corner: None, keep: vec![], holes: true, outline: false } } }

/// Why there is no lighter part.
#[derive(Clone, Debug, PartialEq)]
pub enum No {
    /// The question itself is not complete.
    Lacks(app_trial::Lack),
    Nothing,
    /// Several bodies: one at a time.
    Many,
    /// No flat wall that could be cut.
    Flat,
    /// It does not hold even as it is: how many times over, or how far it moves.
    Weak(f64),
    /// Something thin in it buckles already at so many times the load.
    Thin(f64),
    /// Nothing can go: all of it has to stay, or it needs all of it.
    Needed,
    /// The part itself cannot be built.
    Broken(ecad_say::Said),
    Stopped,
}

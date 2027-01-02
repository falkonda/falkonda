//! How a part is printed: what with, how strong, and which side is down. Kept in the part, so that it comes out the same next time.
use crate::names::Body;
use crate::{choice, record};

choice! {
    /// What the inside is filled with.
    #[derive(Copy, Eq, Hash, Default)]
    pub enum Inside { #[default] Gyroid = "gyroid", Lines = "lines", Triangles = "triangles" }
}
choice! {
    /// How support is built. The best of the two is found by trying both.
    #[derive(Copy, Eq, Hash, Default)]
    pub enum Hold { #[default] Best = "best", Trees = "trees", Pillars = "pillars" }
}
choice! {
    /// Where the loops of the walls begin.
    #[derive(Copy, Eq, Hash, Default)]
    pub enum Seam { #[default] Hidden = "hidden", Back = "back", Scattered = "scattered" }
}
choice! {
    /// What is different at one place of the part.
    #[derive(Copy, Eq, Hash, Default)]
    pub enum Here { #[default] Fill = "fill", Support = "support", Free = "free", Seam = "seam" }
}
record! {
    /// A ball in the part in which something is printed in another way. mm, and percent.
    pub struct Spot { pub at: [f64; 3] = [0.0; 3], pub r: f64 = 8.0, pub does: Here = Here::Fill, pub fill: f64 = 60.0 }
}
record! {
    /// Another height of the layers between two heights above the plate, mm.
    pub struct Band { pub from: f64 = 0.0, pub to: f64 = 5.0, pub layer: f64 = 0.1 }
}
record! {
    /// From this height on with another colour: its name, or `#rrggbb`.
    pub struct Change { pub at: f64 = 0.0, pub color: String = String::new() }
}
record! {
    /// Another body on the same plate. No colour: as it looks in the part.
    pub struct Mate { pub body: Body = Body { step: 0, piece: 0 }, pub color: String = String::new() }
}
record! {
    pub struct Print {
        /** Empty: the one that was used last. */ pub printer: String = String::new(), pub filament: String = String::new(),
        /** mm */ pub layer: f64 = 0.2, pub width: f64 = 0.45,
        pub walls: u32 = 3, /** Closed layers. */ pub top: u32 = 5, pub bottom: u32 = 4,
        /** Percent. */ pub infill: f64 = 18.0, pub inside: Inside = Inside::Gyroid,
        pub support: bool = true, /** Degrees from upright. */ pub angle: f64 = 45.0,
        /** mm, 0: none. */ pub brim: f64 = 0.0,
        /** Holes are made wider, by so many mm. Less than 0: as much as the printer needs. */ pub holes: bool = false, pub grow: f64 = -1.0,
        /** Three rows of a matrix that lays the chosen side down. Empty: the best side. */ pub lay: Vec<f64> = vec![],
        /** Degrees around upright. */ pub turn: f64 = 0.0,
        /** Of several bodies the one that is printed. */ pub body: Option<Body> = None,
        pub hold: Hold = Hold::Best, /** Thin layers where the part leans, thick ones where it is upright. */ pub vary: bool = false, pub bands: Vec<Band> = vec![],
        pub spots: Vec<Spot> = vec![], pub seam: Seam = Seam::Hidden, /** The hot nozzle smooths the tops. */ pub iron: bool = false,
        /** Bodies that are printed along, and whether each lies by itself instead of where it is in the part. */ pub mates: Vec<Mate> = vec![], pub apart: bool = false, pub copies: u32 = 1,
        /** Colours: of the first body, from some heights on, and whether the printer changes the filament by itself. */ pub color: String = String::new(), pub changes: Vec<Change> = vec![], pub swaps: bool = false,
    }
}
impl Print {
    /// Whether it says something that older versions of the program do not know.
    pub fn newest(&self) -> bool { let d = Self::default(); (self.hold, self.seam, self.vary, self.iron, self.apart, self.copies, self.swaps) != (d.hold, d.seam, d.vary, d.iron, d.apart, d.copies, d.swaps) || !(self.bands.is_empty() && self.spots.is_empty() && self.mates.is_empty() && self.changes.is_empty() && self.color.is_empty()) }
    /// The settings as at the start. What lies on the plate, and in which colours, stays.
    pub fn start(&self) -> Self { let q = self.clone(); Self { printer: q.printer, filament: q.filament, lay: q.lay, body: q.body, mates: q.mates, apart: q.apart, copies: q.copies, color: q.color, changes: q.changes, swaps: q.swaps, ..Self::default() } }
    /// The way of turning it that was chosen, if it can be one.
    pub fn laid(&self) -> Option<[f64; 9]> { turn(&self.lay) }
}
/// Nine numbers as a turn, if they are one.
pub(crate) fn turn(l: &[f64]) -> Option<[f64; 9]> {
    let m: [f64; 9] = l.try_into().ok()?;
    let dot = |a: usize, b: usize| (0..3).map(|k| m[a * 3 + k] * m[b * 3 + k]).sum::<f64>();
    (0..3).all(|a| (0..3).all(|b| (dot(a, b) - f64::from(u8::from(a == b))).abs() < 1e-4)).then_some(m)
}

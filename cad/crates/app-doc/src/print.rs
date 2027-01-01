//! How a part is printed: what with, how strong, and which side is down. Kept in the part, so that it comes out the same next time.
use crate::names::Body;
use crate::{choice, record};

choice! {
    /// What the inside is filled with.
    #[derive(Copy, Eq, Hash, Default)]
    pub enum Inside { #[default] Gyroid = "gyroid", Lines = "lines", Triangles = "triangles" }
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
    }
}
impl Print {
    /// The way of turning it that was chosen, if it can be one.
    pub fn laid(&self) -> Option<[f64; 9]> { turn(&self.lay) }
}
/// Nine numbers as a turn, if they are one.
pub(crate) fn turn(l: &[f64]) -> Option<[f64; 9]> {
    let m: [f64; 9] = l.try_into().ok()?;
    let dot = |a: usize, b: usize| (0..3).map(|k| m[a * 3 + k] * m[b * 3 + k]).sum::<f64>();
    (0..3).all(|a| (0..3).all(|b| (dot(a, b) - f64::from(u8::from(a == b))).abs() < 1e-4)).then_some(m)
}

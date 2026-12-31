//! What a print is made with.
use crate::motion::Corner;
use std::f64::consts::PI;

/// What a strand is there for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind { Outer, Inner, Solid, Infill, Support, Brim }
impl Kind { pub const ALL: [Self; 6] = [Self::Outer, Self::Inner, Self::Solid, Self::Infill, Self::Support, Self::Brim]; }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Pattern { #[default] Gyroid, Lines, Triangles }

/// Top speeds in mm/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speed { pub outer: f64, pub inner: f64, pub infill: f64, pub solid: f64, pub support: f64, pub brim: f64, pub bridge: f64, pub travel: f64, pub first: f64 }

/// Everything the slicer needs to know. Lengths in mm.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub layer: f64, pub first: f64, pub width: f64, pub walls: usize, pub top: usize, pub bottom: usize,
    /// 0 to 1.
    pub infill: f64, pub pattern: Pattern,
    pub support: bool, /** What leans out further than this from upright gets support, in degrees. */ pub angle: f64,
    pub brim: f64,
    /// How much wider upright round holes are made, across. 0 = as drawn.
    pub hole: f64,
    /// How far the outline of the first layer is drawn in: it is squeezed onto the plate and spreads.
    pub foot: f64,
    /// mm/s², on the first layer at most `ACCEL_FIRST`, for what is seen at most `ACCEL_OUTER`.
    pub accel: f64, pub corner: Corner, pub speed: Speed,
    /// How much plastic the nozzle can melt, mm³/s.
    pub flow: f64,
    /// Seconds a layer takes at least, so that it can cool.
    pub least: f64,
    /// The filament: mm across, g/cm³, money for a kilogram.
    pub strand: f64, pub rho: f64, pub price: f64,
    /// How far it is pulled back before a move, and how fast.
    pub pull: f64, pub pull_speed: f64,
    pub plate: [f64; 3], /** The corner at the front left that has to stay free. */ pub keep: [f64; 2],
}
pub const ACCEL_FIRST: f64 = 1000.0;
pub const ACCEL_OUTER: f64 = 5000.0;

impl Default for Settings {
    fn default() -> Self {
        Self {
            layer: 0.2, first: 0.25, width: 0.45, walls: 3, top: 5, bottom: 4, infill: 0.18, pattern: Pattern::Gyroid, support: true, angle: 45.0, brim: 0.0, hole: 0.0, foot: 0.15,
            accel: 5000.0, corner: Corner::Jump(8.0), speed: Speed { outer: 90.0, inner: 150.0, infill: 180.0, solid: 150.0, support: 150.0, brim: 50.0, bridge: 35.0, travel: 400.0, first: 45.0 },
            flow: 14.0, least: 6.0, strand: 1.75, rho: 1.27, price: 22.0, pull: 0.8, pull_speed: 40.0, plate: [256.0, 256.0, 256.0], keep: [0.0, 0.0],
        }
    }
}
impl Settings {
    /// The same with every number inside its limits.
    pub fn sound(&self) -> Self {
        let f = |v: f64, a: f64, b: f64, d: f64| if v.is_finite() { v.clamp(a, b) } else { d };
        let mut s = self.clone();
        s.layer = f(s.layer, 0.04, 0.6, 0.2);
        s.first = f(s.first, 0.05, 0.6, s.layer);
        s.width = f(s.width, s.layer.max(s.first) * 1.1, 2.0, 0.45);
        s.walls = s.walls.clamp(1, 20);
        s.top = s.top.min(99);
        s.bottom = s.bottom.min(99);
        s.infill = f(s.infill, 0.0, 1.0, 0.18);
        s.angle = f(s.angle, 5.0, 85.0, 45.0);
        s.brim = f(s.brim, 0.0, 40.0, 0.0);
        s.hole = f(s.hole, 0.0, 2.0, 0.0);
        s.foot = f(s.foot, 0.0, 0.5, 0.0);
        s
    }
    pub fn thick(&self, first: bool) -> f64 { if first { self.first } else { self.layer } }
    pub fn speed_of(&self, k: Kind, first: bool) -> f64 {
        let s = &self.speed;
        let v = match k { Kind::Outer => s.outer, Kind::Inner => s.inner, Kind::Solid => s.solid, Kind::Infill => s.infill, Kind::Support => s.support, Kind::Brim => s.brim };
        if first { v.min(s.first) } else { v }
    }
    pub fn accel_of(&self, k: Kind, first: bool) -> f64 { if first { self.accel.min(ACCEL_FIRST) } else if k == Kind::Outer { self.accel.min(ACCEL_OUTER) } else { self.accel } }
    /// mm³ of plastic to a gram, and mm³ to a metre of filament.
    pub fn grams(&self, vol: f64) -> f64 { vol * self.rho / 1000.0 }
    pub fn metres(&self, vol: f64) -> f64 { vol / (PI * self.strand * self.strand / 4.0) / 1000.0 }
}

const ROUND: f64 = 1.0 - PI / 4.0;
/// The cut through a strand, mm²: flat with round sides.
pub fn bead(w: f64, h: f64) -> f64 { h * (w.max(h) - h * ROUND) }
/// How far apart strands lie so that the gaps between their round sides close.
pub fn pitch(w: f64, h: f64) -> f64 { w - h * ROUND }

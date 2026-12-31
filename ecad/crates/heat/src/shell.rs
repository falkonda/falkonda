//! A case around a board: how warmth gets from the board through the air inside and the walls to the outside.
//!
//! What a case looks like is found out elsewhere, see [`Enclose`]. Here it is only lumps that pass warmth on, faces that
//! air and glow take warmth from, and openings that air goes through.
//!
//! Warmth has three ways from the board to a wall. Through air that stands, which counts where the wall is near. By the
//! glow. And through air that moves: it warms up at the board and cools down at all walls, so all air of the case is
//! one place. Close walls hold it still. That standing and moving air add up is how P. Teertstra, M. Yovanovich and J.
//! Culham describe it (Modeling of natural convection in electronic enclosures, 2006).

use crate::Air;
use crate::air::{RADIATION, ZERO};
use crate::body::Body;
use ecad_geom::Pt;

/// Describes the case around a board that was cut into cells.
pub trait Enclose: Send + Sync + std::fmt::Debug {
    fn shell(&self, body: &Body) -> Shell;
}

/// Two are the same only if they are one: what is known about a case is looked up once and shared.
impl PartialEq for dyn Enclose {
    fn eq(&self, other: &dyn Enclose) -> bool {
        std::ptr::addr_eq(self, other)
    }
}

pub const NONE: u32 = u32::MAX;

/// What one cell of a board has before it, on one side.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Face {
    /// Air as thick as this, in millimetres. Endless if there is nothing near.
    pub gap: f64,
    /// The lump behind that air, or [`NONE`].
    pub to: u32,
    /// The lumps that its glow falls on. [`NONE`] for the world outside.
    pub sees: [u32; 4],
    /// How much what it sees glows itself, compared with a black body.
    pub glows: f64,
    /// It is not in the case at all: the air there is that outside.
    pub is_out: bool,
}

/// A piece of the surface of the case.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Skin {
    pub lump: u32,
    /// In square millimetres.
    pub area: f64,
    /// 1 if it looks up, 0 if it stands and -1 if it looks down.
    pub up: f64,
    /// Air before it, in millimetres.
    pub gap: f64,
    pub glows: f64,
    /// Watts for each degree from the middle of the lump to here.
    pub passes: f64,
    /// How long the whole face is that it belongs to, in metres, along the way of the air.
    pub long: f64,
    /// Other lumps that its glow falls on, for faces inside.
    pub sees: [u32; 4],
    /// Outside: nothing takes warmth here, as it lies on a table.
    pub is_shut: bool,
    /// It belongs to another board in the case, so nobody counts it as the outside of the case.
    pub is_other: bool,
    /// The lump on the other side of the air before it, if one of the two belongs to another board. [`NONE`] between walls
    /// of the case, which are as warm as each other.
    pub near: u32,
}

/// Openings at one height.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Vent {
    /// What is open of it, in square millimetres.
    pub area: f64,
    /// How high it is, in millimetres.
    pub high: f64,
    /// How wide one hole is and how thick the wall, in millimetres.
    pub hole: f64,
    pub thick: f64,
    /// The part of the wall that is open around it: small for one hole alone, about a half for a grille.
    pub open: f64,
}

/// A case, cut into lumps.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Shell {
    pub count: usize,
    /// Between lumps, in watts for each degree.
    pub links: Vec<(u32, u32, f64)>,
    /// The front and the back of the board, for each numbered cell.
    pub faces: [Vec<Face>; 2],
    pub inner: Vec<Skin>,
    pub outer: Vec<Skin>,
    pub vents: Vec<Vent>,
    /// Cubic metres a second that a fan brings in.
    pub fan: f64,
    /// How fast the air of the fan goes along the board, in metres a second.
    pub blows: f64,
    /// Metal from a place of the board to a lump: screws.
    pub bridges: Vec<(Pt, u32, f64)>,
    /// From a part to a lump: pads that pass warmth on.
    pub pads: Vec<(u32, u32, f64)>,
    /// 1 if the front of the board looks up, 0 if the board stands.
    pub front: f64,
    /// How high the board is if it stands, in metres.
    pub stands: f64,
    /// Watts that something else makes in lumps, such as another board in the same case.
    pub heats: Vec<(u32, f64)>,
}

/// What became of a case.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Around {
    /// The air inside, in °C.
    pub air: f64,
    /// Each lump of the case.
    pub lumps: Vec<f64>,
    /// The warmest place outside, where people touch it, and its lump.
    pub touch: f64,
    pub touch_lump: u32,
    /// Litres a minute that go through the openings.
    pub flow: f64,
    /// Watts that leave with the air, and through the walls.
    pub by_air: f64,
    pub by_walls: f64,
}

/// In watts for each metre and degree, at 40 °C.
const AIR: f64 = 0.0272;
/// No two faces touch better than through so much air, in millimetres, unless there is a pad between them.
const ROUGH: f64 = 0.05;
/// Density by heat, in joules for each cubic metre and degree, and how thick air flows, in square metres a second.
const HOLDS: f64 = 1130.0;
const THICK: f64 = 1.7e-5;
const FALLS: f64 = 9.81;
/// Air at the upper openings is so much warmer than that in the middle of a case. (M. Ishizuka, Y. Miyazaki, T. Sasaki,
/// Natural convection air cooling of electronic equipment in ventilated casings, 1986.)
const LAYERS: f64 = 1.3;

/// What moving air takes from a face, in watts for each square metre and degree. (J. P. Holman, Heat transfer: the
/// simplified equations for air.) `up` is as in [`Skin`], and below zero `warmer` turns it around.
pub(crate) fn moves(up: f64, warmer: f64, long: f64) -> f64 {
    let up = if warmer < 0.0 { -up } else { up };
    let other = if up > 0.0 { 1.32 } else { 0.59 };
    let own = 1.42 + (other - 1.42) * up.abs();
    own * (warmer.abs().max(0.1) / long.max(5e-3)).powf(0.25)
}

/// How much of that is left in a gap, between 0 and 1. Air between a warm floor and a cold ceiling begins to turn at a
/// Rayleigh number of 1708, and turns freely from about ten times that on. `gap` is in millimetres.
fn turns(gap: f64, warmer: f64) -> f64 {
    if gap > 100.0 {
        return 1.0;
    }
    let g = gap * 1e-3;
    let number = FALLS / 313.0 * warmer.abs().max(0.1) * g * g * g / (THICK * 2.4e-5);
    number / (number + 3400.0)
}

/// Two faces that glow at each other, together.
fn glow(a: f64, b: f64) -> f64 {
    1.0 / (1.0 / a.max(0.01) + 1.0 / b.max(0.01) - 1.0)
}

/// Watts for each square metre and degree between two temperatures in °C, for black faces.
fn shines(a: f64, b: f64) -> f64 {
    let (a, b) = (a + ZERO, b + ZERO);
    RADIATION * (a * a + b * b) * (a + b)
}

/// How many cubic metres a second go through openings if the air inside is so much warmer: in at the lower ones and
/// out at the upper ones. (M. Ishizuka and others measured how much holes hold back air that moves by its own warmth:
/// far more than a fan would feel. M. Ishizuka and T. Hatakeyama: K = 40 (Re β² / (1 - β))^-0.63, here for the speed
/// in the holes.)
pub fn flows(vents: &[Vent], warmer: f64) -> f64 {
    if warmer < 0.01 || vents.len() < 2 {
        return 0.0;
    }
    let low = vents.iter().map(|v| v.high).fold(f64::INFINITY, f64::min);
    let high = vents.iter().map(|v| v.high).fold(f64::NEG_INFINITY, f64::max);
    if high - low < 0.1 {
        return 0.0;
    }
    // Below zero into the case. `at` is where nothing goes either way.
    let through = |v: &Vent, at: f64| {
        let lift = FALLS * warmer / 313.0 * (v.high - at) * 1e-3;
        let mut speed = (2.0 * lift.abs() / 2.5).sqrt();
        for _ in 0..12 {
            let shut = 1.0 - v.open.clamp(0.0, 0.8);
            let number = (speed * v.hole * 1e-3 / THICK).max(0.05);
            let holds = (40.0 * v.open.clamp(0.05, 0.8).powf(0.11) * (shut / number).powf(0.63)).max(2.5 * shut) * (0.33 * (v.thick / v.hole.max(0.1)).min(6.0) + 0.835);
            speed = (speed + (2.0 * lift.abs() / holds).sqrt()) / 2.0;
        }
        lift.signum() * speed * v.area * 1e-6
    };
    let (mut a, mut b) = (low, high);
    for _ in 0..40 {
        let half = (a + b) / 2.0;
        // More comes out than goes in as long as `half` is too low.
        if vents.iter().map(|v| through(v, half)).sum::<f64>() > 0.0 { a = half } else { b = half }
    }
    vents.iter().map(|v| through(v, (a + b) / 2.0)).filter(|v| *v > 0.0).sum()
}

/// The web that a case adds to that of the board, for temperatures of the last round.
pub(crate) struct Joined {
    pub links: Vec<(u32, u32, f64)>,
    pub ground: Vec<f64>,
    /// Watts for each degree that leave through each outer skin.
    skins: Vec<f64>,
    /// The same for the air through the openings, and how much air that is.
    by_air: f64,
    flow: f64,
}

/// Where the nodes of a case begin: those of the board come first, then parts, lumps and the air.
#[derive(Clone, Copy)]
pub(crate) struct Numbers {
    pub board: usize,
    pub parts: usize,
    pub lumps: usize,
}

impl Numbers {
    pub fn air(&self) -> usize {
        self.board + self.parts + self.lumps
    }

    pub fn all(&self) -> usize {
        self.air() + 1
    }

    fn lump(&self, i: u32) -> usize {
        self.board + self.parts + i as usize
    }
}

impl Shell {
    /// `rise` is how much warmer each node is than the air outside. `open` is what each part gives to the air.
    pub(crate) fn join(&self, body: &Body, air: Air, n: Numbers, rise: &[f64], open: &[f64]) -> Joined {
        let floors = body.floors.len();
        let inside = n.air();
        let mut out = Joined { links: Vec::new(), ground: vec![0.0; n.all()], skins: Vec::new(), by_air: 0.0, flow: 0.0 };
        let celsius = |node: usize| air.celsius + rise[node];
        let area: f64 = body.areas.iter().map(|a| a.0).sum::<f64>() * 1e-6;
        let edge: f64 = body.areas.iter().map(|a| a.1).sum::<f64>() * 1e-3;
        let flat = 4.0 * area / edge.max(1e-3);
        let long = if self.front.abs() > 0.7 { flat } else { self.stands.max(0.01) };
        let blown = |long: f64, speed: f64| if speed > 0.0 { 3.9 * (speed / long.max(1e-3)).sqrt() } else { 0.0 };
        let together = |a: f64, b: f64| (a.powi(3) + b.powi(3)).cbrt();

        for (side, faces) in self.faces.iter().enumerate() {
            let floor = if side == 0 { 0 } else { floors - 1 };
            let up = if side == 0 { self.front } else { -self.front };
            let own: Vec<f64> = (0..body.areas.len()).map(|i| rise[i * floors + floor]).collect();
            let mean = own.iter().zip(&body.areas).map(|(r, a)| r * a.0).sum::<f64>() * 1e-6 / area;
            let free = moves(up, mean - rise[inside], long);
            let outside = moves(up, mean, long);
            for (i, face) in faces.iter().enumerate() {
                let node = i * floors + floor;
                let a = body.areas[i].0 * 1e-6;
                if face.is_out {
                    out.ground[node] += a * (outside + 0.9 * shines(celsius(node), air.celsius));
                    continue;
                }
                let near = if face.to == NONE { 0.0 } else { rise[n.lump(face.to)] };
                let own = together(free * turns(face.gap, rise[node] - near), blown(long, self.blows));
                out.links.push((node as u32, inside as u32, a * own));
                if face.to != NONE && face.gap < 100.0 {
                    out.links.push((node as u32, n.lump(face.to) as u32, a * AIR / (face.gap.max(ROUGH) * 1e-3)));
                }
                let both = glow(0.9, face.glows);
                for &s in &face.sees {
                    let part = a / face.sees.len() as f64;
                    if s == NONE {
                        out.ground[node] += part * 0.9 * shines(celsius(node), air.celsius);
                    } else {
                        let to = n.lump(s);
                        out.links.push((node as u32, to as u32, part * both * shines(celsius(node), celsius(to))));
                    }
                }
            }
        }
        // The edge of the board is small, so it only gives to the air.
        for (i, &(_, edge)) in body.areas.iter().enumerate().filter(|(_, a)| a.1 > 0.0) {
            for (floor, f) in body.floors.iter().enumerate() {
                out.links.push(((i * floors + floor) as u32, inside as u32, edge * f.height * 1e-6 * 5.0));
            }
        }
        for (i, own) in open.iter().enumerate().filter(|o| *o.1 > 0.0) {
            out.links.push(((n.board + i) as u32, inside as u32, *own));
        }

        let start = n.lump(0) as u32;
        out.links.extend(self.links.iter().map(|&(a, b, g)| (a + start, b + start, g)));
        for s in &self.inner {
            let node = n.lump(s.lump);
            let a = s.area * 1e-6;
            let warmer = rise[node] - rise[inside];
            let own = together(moves(s.up, warmer, s.long) * turns(s.gap, warmer), blown(s.long, self.blows));
            out.links.push((node as u32, inside as u32, row(a * own, s.passes)));
            if s.near != NONE && s.gap < 100.0 {
                // Still air passes warmth on as well. The face on the other side counts it too, so each has half.
                let through = 0.5 * a * AIR / (s.gap.max(ROUGH) * 1e-3);
                out.links.push((node as u32, n.lump(s.near) as u32, row(through, s.passes)));
            }
            for &to in s.sees.iter().filter(|t| **t != NONE && **t != s.lump) {
                // Both ends of a ray count it, so each has half.
                let to = n.lump(to);
                let g = a / 4.0 / 2.0 * glow(s.glows, s.glows) * shines(celsius(node), celsius(to));
                out.links.push((node as u32, to as u32, g));
            }
        }
        let wind = match air.flow {
            crate::Flow::Wind(speed) => speed,
            _ => 0.0,
        };
        for s in &self.outer {
            let node = n.lump(s.lump);
            let a = s.area * 1e-6;
            let own = match air.flow {
                crate::Flow::Given(all) => all,
                _ => together(moves(s.up, rise[node], s.long), blown(s.long, wind)) + s.glows * shines(celsius(node), air.celsius),
            };
            let g = if s.is_shut { 0.0 } else { row(a * own, s.passes) };
            out.ground[node] += g;
            out.skins.push(g);
        }
        for &(at, lump, g) in &self.bridges {
            if let Some(place) = body.place(at) {
                for floor in [0, floors - 1] {
                    out.links.push((body.node(place, floor), n.lump(lump) as u32, g / 2.0));
                }
            }
        }
        out.flow = flows(&self.vents, rise[inside]) + self.fan;
        // A fan mixes the air, so that it leaves as warm as it is everywhere.
        let layers = if self.fan > 0.0 { 1.0 } else { LAYERS };
        out.by_air = out.flow * HOLDS * layers;
        out.ground[inside] += out.by_air;
        out
    }

    /// Where pads join parts to the case: the place among `parts`, the lump and the way.
    pub(crate) fn pads<'a>(&'a self, parts: &'a [crate::Source]) -> impl Iterator<Item = (usize, u32, f64)> + 'a {
        self.pads.iter().filter_map(|&(part, lump, g)| Some((parts.iter().position(|p| p.part == part)?, lump, g)))
    }

    /// A first guess of how much warmer everything is, for this many watts.
    pub(crate) fn guess(&self, watts: f64) -> f64 {
        let watts = watts + self.heats.iter().map(|h| h.1).sum::<f64>();
        let area = self.outer.iter().filter(|s| !s.is_shut).map(|s| s.area).sum::<f64>() * 1e-6;
        watts / (10.0 * area.max(1e-4))
    }

    pub(crate) fn around(&self, air: Air, n: Numbers, rise: &[f64], joined: &Joined) -> Around {
        let lumps: Vec<f64> = (0..n.lumps).map(|i| air.celsius + rise[n.lump(i as u32)]).collect();
        let mut out = Around { air: air.celsius + rise[n.air()], touch: air.celsius, flow: joined.flow * 6e4, by_air: joined.by_air * rise[n.air()], touch_lump: NONE, ..Around::default() };
        for (s, g) in self.outer.iter().zip(&joined.skins) {
            let inner = lumps[s.lump as usize] - air.celsius;
            let watts = g * inner;
            out.by_walls += watts;
            let face = air.celsius + inner - if s.passes > 0.0 { watts / s.passes } else { 0.0 };
            if face > out.touch && !s.is_other {
                (out.touch, out.touch_lump) = (face, s.lump);
            }
        }
        out.lumps = lumps;
        out
    }
}

/// Two ways one behind the other.
fn row(a: f64, b: f64) -> f64 {
    if b > 0.0 { a * b / (a + b).max(1e-30) } else { a }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_gaps_hold_air_still() {
        // Two plates 60 mm wide with 20 K between them, against the formula of K. Hollands and others (1976) for a warm
        // floor: Nu = 1 + 1.44 (1 - 1708 / Ra) + ((Ra / 5830)^(1/3) - 1).
        for gap in [3.0, 6.0, 10.0, 15.0, 25.0, 40.0] {
            let g = gap * 1e-3;
            let ra = FALLS / 313.0 * 20.0 * g * g * g / (THICK * 2.4e-5);
            let nu = 1.0 + 1.44 * (1.0 - 1708.0 / ra).max(0.0) + ((ra / 5830.0).cbrt() - 1.0).max(0.0);
            // Up from the floor into the air, and from the air to the ceiling.
            let one = moves(1.0, 10.0, 0.06) * turns(gap, 20.0);
            let ours = AIR / g + one / 2.0;
            let theirs = nu * AIR / g;
            println!("{gap} mm: {ours:.2} {theirs:.2} W/m²K");
            assert!((ours / theirs - 1.0).abs() < 0.35, "{gap} mm: {ours:.2} instead of {theirs:.2}");
        }
    }

    #[test]
    fn air_goes_in_below_and_out_above() {
        let vent = |high: f64, area: f64| Vent { area, high, hole: 1000.0, thick: 0.0, open: 0.0 };
        // Two large openings: v = sqrt(2 g dT/T h/2 / K), with K = 2.5 · 0.835.
        let v = flows(&[vent(0.0, 1000.0), vent(200.0, 1000.0)], 30.0);
        let speed = (2.0 * FALLS * 30.0 / 313.0 * 0.1 / (2.5 * 0.835)).sqrt();
        assert!((v / (speed * 1e-3) - 1.0).abs() < 0.01);
        // Openings at one height give nothing, and small holes less than large ones.
        assert_eq!(flows(&[vent(50.0, 1000.0), vent(50.0, 1000.0)], 30.0), 0.0);
        let small = |high: f64| Vent { hole: 2.0, ..vent(high, 1000.0) };
        let few = flows(&[small(0.0), small(200.0)], 30.0);
        assert!(few < 0.9 * v && few > 0.1 * v, "{few} {v}");
    }

    /// The example of M. Ishizuka, A practical formula for air cooled boards in ventilated enclosures (1997), whose formula
    /// goes by his measurements: 10 W leave with the air, which is 30 K warmer than outside in the middle, 0.2 m from the
    /// lower openings to the upper ones, round holes of 5 mm. He gets 643 mm² for each side.
    #[test]
    fn vents_are_as_large_as_ishizuka_says() {
        let watts = |area: f64| {
            let vent = |high: f64| Vent { area, high, hole: 5.0, thick: 1.0, open: 0.4 };
            flows(&[vent(0.0), vent(200.0)], 30.0) * HOLDS * LAYERS * 30.0
        };
        let ours = 643.0 * 10.0 / watts(643.0);
        println!("{ours:.0} mm²");
        assert!((ours / 643.0 - 1.0).abs() < 0.2, "{ours}");
    }
}

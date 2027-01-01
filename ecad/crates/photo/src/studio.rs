//! Takes photos of boards that nobody made: what a camera would see of a board that is known, with tilt,
//! shadow, blur and noise. With them one can count how much of a board comes back.

use crate::pic::{Gray, Mask, Pic};
use crate::plane::{Plane, Spot};
use ecad_geom::{Nm, Pt, Rect};
use ecad_gerber::edge;
use ecad_gerber::model::Plot;
use ecad_gerber::names::{Level, Role};
use ecad_gerber::set::{Set, middle};
use ecad_poly::PolySet;
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dye {
    Green,
    Blue,
    Red,
    Black,
    White,
    Purple,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metal {
    Tin,
    Gold,
}

/// How a photo is taken.
#[derive(Clone, Debug)]
pub struct Shot {
    pub dye: Dye,
    pub metal: Metal,
    /// Degrees away from straight above, sideways and up.
    pub tilt: (f64, f64),
    /// Degrees that the board lies askew.
    pub turn: f64,
    /// How dark a shadow across the board is, 0 for none.
    pub shadow: f64,
    pub noise: f64,
    /// Blur in points of the photo.
    pub blur: f64,
    /// Points of the photo along its long side.
    pub size: usize,
    /// How much of the photo the board fills.
    pub fill: f64,
    /// How much the lens bends straight lines, at the corners of the photo.
    pub bend: f64,
    pub quality: u8,
    pub ground: [f32; 3],
    pub seed: u64,
}

impl Default for Shot {
    fn default() -> Shot {
        Shot {
            dye: Dye::Green,
            metal: Metal::Tin,
            tilt: (5.0, -4.0),
            turn: 3.0,
            shadow: 0.35,
            noise: 0.02,
            blur: 0.8,
            size: 4000,
            fill: 0.85,
            bend: 0.0,
            quality: 88,
            ground: [0.62, 0.58, 0.55],
            seed: 1,
        }
    }
}

impl Shot {
    /// As a scanner sees it: straight, with even light.
    pub fn scan() -> Shot {
        Shot { tilt: (0.0, 0.0), turn: 0.6, shadow: 0.0, noise: 0.008, blur: 0.6, bend: 0.0, ground: [0.93, 0.93, 0.92], ..Shot::default() }
    }

    /// Another photo of the same kind: other angles, light and noise.
    pub fn varied(&self, seed: u64) -> Shot {
        let r = |i: u64| f64::from(dice(seed, i, 77)) * 2.0 - 1.0;
        Shot {
            tilt: (self.tilt.0.abs() * r(1), self.tilt.1.abs() * r(2)),
            turn: self.turn.abs() * r(3),
            shadow: self.shadow * (0.7 + 0.3 * r(4)),
            seed,
            ..self.clone()
        }
    }
}

/// Evenly from 0 to 1, always the same for the same numbers.
fn dice(a: u64, b: u64, c: u64) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.wrapping_mul(0xc2b2_ae3d_27d4_eb4f) ^ c.wrapping_mul(0x1656_67b1_9e37_79f9);
    h = (h ^ (h >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 32)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((h ^ (h >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

fn bell(a: u64, b: u64, c: u64) -> f32 {
    let (u, v) = (dice(a, b, c).max(1e-7), dice(a, b, c ^ 0xffff));
    (-2.0 * u.ln()).sqrt() * (std::f32::consts::TAU * v).cos()
}

/// Soft clouds, about as large as `size`, from 0 to 1.
fn cloud(seed: u64, x: f64, y: f64, size: f64) -> f32 {
    let (x, y) = (x / size + 1000.0, y / size + 1000.0);
    let (i, j) = (x.floor(), y.floor());
    let soft = |t: f64| (t * t * (3.0 - 2.0 * t)) as f32;
    let (fx, fy) = (soft(x - i), soft(y - j));
    let p = |a: f64, b: f64| dice(seed, (i + a) as u64, (j + b) as u64);
    (p(0.0, 0.0) * (1.0 - fx) + p(1.0, 0.0) * fx) * (1.0 - fy) + (p(0.0, 1.0) * (1.0 - fx) + p(1.0, 1.0) * fx) * fy
}

/// The board as a sheet of points.
pub struct Sheet {
    pub from: Pt,
    pub per_mm: f64,
    pub w: usize,
    pub h: usize,
}

impl Sheet {
    pub fn of(area: Rect, per_mm: f64) -> Sheet {
        let (w, h) = area.size();
        let count = |n: i64| (n as f64 / 1e6 * per_mm).ceil() as usize + 1;
        Sheet { from: area.min, per_mm, w: count(w), h: count(h) }
    }

    fn x(&self, n: Nm) -> f64 {
        f64::from(n - self.from.x) / 1e6 * self.per_mm
    }

    fn y(&self, n: Nm) -> f64 {
        f64::from(n - self.from.y) / 1e6 * self.per_mm
    }

    /// The points whose middle lies in one of the polygons.
    pub fn fill(&self, all: &PolySet) -> Mask {
        let mut out = Mask::new(self.w, self.h);
        let mut meets: Vec<Vec<f64>> = vec![Vec::new(); self.h];
        for p in &all.polygons {
            for ring in p.rings() {
                for i in 0..ring.len() {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    let ((ax, ay), (bx, by)) = ((self.x(a.x), self.y(a.y)), (self.x(b.x), self.y(b.y)));
                    if ay == by {
                        continue;
                    }
                    let (low, high) = (ay.min(by), ay.max(by));
                    let first = (low - 0.5).ceil().max(0.0) as usize;
                    for y in first..self.h {
                        let at = y as f64 + 0.5;
                        if at >= high {
                            break;
                        }
                        meets[y].push(ax + (at - ay) / (by - ay) * (bx - ax));
                    }
                }
            }
        }
        out.v.par_chunks_mut(self.w).zip(meets.par_iter_mut()).for_each(|(row, meets)| {
            meets.sort_by(f64::total_cmp);
            for pair in meets.chunks_exact(2) {
                let from = (pair[0] - 0.5).ceil().max(0.0) as usize;
                let to = ((pair[1] - 0.5).ceil().max(0.0) as usize).min(self.w);
                if from < to {
                    row[from..to].fill(true);
                }
            }
        });
        out
    }
}

fn picture(set: &Set, role: Role) -> PolySet {
    let mut all = PolySet::new();
    set.sheets.iter().filter(|s| s.role == Some(role)).for_each(|s| all.append(Plot::picture(&s.plot)));
    all.simplify();
    all
}

/// The board as it is, seen from above with even light. The back is seen from behind.
pub struct Subject {
    pub sheet: Sheet,
    pub look: Pic,
    /// How high it is there; edges of copper catch light.
    height: Gray,
    area: Mask,
    drilled: Mask,
    metal: Mask,
}

fn colors(dye: Dye) -> ([f32; 3], [f32; 3], [f32; 3]) {
    match dye {
        Dye::Green => ([0.13, 0.43, 0.22], [0.06, 0.29, 0.15], [0.90, 0.92, 0.88]),
        Dye::Blue => ([0.09, 0.27, 0.60], [0.05, 0.16, 0.40], [0.90, 0.91, 0.93]),
        Dye::Red => ([0.68, 0.13, 0.13], [0.47, 0.07, 0.08], [0.93, 0.90, 0.89]),
        Dye::Black => ([0.17, 0.17, 0.18], [0.10, 0.10, 0.11], [0.88, 0.88, 0.88]),
        Dye::White => ([0.86, 0.86, 0.84], [0.76, 0.76, 0.73], [0.12, 0.12, 0.13]),
        Dye::Purple => ([0.36, 0.14, 0.47], [0.23, 0.08, 0.31], [0.91, 0.89, 0.92]),
    }
}

pub fn subject(set: &Set, back: bool, per_mm: f64, shot: &Shot) -> Subject {
    let holes: Vec<Pt> = set.bores.iter().flat_map(|b| &b.drills.holes).map(middle).collect();
    let edge = edge::find(set, (!holes.is_empty()).then(|| Rect::of(holes)));
    let sheet = Sheet::of(edge.area.bounds(), per_mm);
    let mut drills = PolySet::new();
    for h in set.bores.iter().flat_map(|b| &b.drills.holes) {
        let path = h.way.clone().unwrap_or(ecad_gerber::model::Path { start: h.at, steps: Vec::new() });
        drills.append(ecad_gerber::model::What::Line(h.size, path).area());
    }
    drills.simplify();
    let level = if back { Level::Back } else { Level::Front };
    let side = |p: PolySet| {
        let mut m = sheet.fill(&p);
        if back {
            m.v.chunks_mut(m.w).for_each(|r| r.reverse());
        }
        m
    };
    let copper = side(picture(set, Role::Copper(level)));
    let open = side(picture(set, Role::Mask(back)));
    let silk = side(picture(set, Role::Silk(back)));
    let drilled = side(drills);
    let area = side(edge.area);
    let metal = open.with(&copper, |a, b| a && b);
    let (over, bare, ink) = colors(shot.dye);
    let shine = match shot.metal {
        Metal::Tin => [0.74, 0.74, 0.73],
        Metal::Gold => [0.86, 0.70, 0.38],
    };
    let seed = shot.seed ^ u64::from(back) << 9;
    let mut look = Pic::new(sheet.w, sheet.h);
    look.px.par_chunks_mut(sheet.w).enumerate().for_each(|(y, row)| {
        for (x, p) in row.iter_mut().enumerate() {
            let i = y * sheet.w + x;
            let (mx, my) = (x as f64 / per_mm, y as f64 / per_mm);
            *p = if metal.v[i] {
                // Tin is wavy, gold is flat.
                let wave = cloud(seed, mx, my, 0.35) - 0.5;
                let much = if shot.metal == Metal::Tin { 0.30 } else { 0.10 };
                shine.map(|c| c + wave * much)
            } else if silk.v[i] && !open.v[i] {
                ink
            } else if open.v[i] {
                [0.66, 0.60, 0.40].map(|c| c + (cloud(seed ^ 5, mx, my, 0.25) - 0.5) * 0.08)
            } else {
                let c = if copper.v[i] { over } else { bare };
                // The glass shines through where no copper is.
                let glass = ((mx * 9.0).sin() * (my * 9.0).sin()) as f32 * if copper.v[i] { 0.0 } else { 0.012 };
                c.map(|c| c * (1.0 + glass * 4.0) + (cloud(seed ^ 9, mx, my, 1.7) - 0.5) * 0.012)
            };
        }
    });
    let height = copper.gray().blurred(per_mm * 0.035);
    Subject { sheet, look, height, area, drilled, metal }
}

/// About 60 degrees along the long side.
const LENS: f64 = 0.87;

/// How far away the camera is, and where the corners of the board are in the photo.
fn placed(bw: f64, bh: f64, shot: &Shot) -> (f64, [Spot; 4]) {
    let (w, h) = if bw >= bh { (shot.size, shot.size * 3 / 4) } else { (shot.size * 3 / 4, shot.size) };
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    // A lens that sees about 60 degrees along the long side.
    let f = shot.size as f64 * LENS;
    let (ay, ax) = (shot.tilt.0.to_radians(), shot.tilt.1.to_radians());
    let (st, ct) = shot.turn.to_radians().sin_cos();
    let room = |far: f64| {
        let see = |x: f64, y: f64| {
            let (x, y) = (x - bw / 2.0, y - bh / 2.0);
            let (x, y) = (x * ct - y * st, x * st + y * ct);
            let (y, z) = (y * ax.cos(), y * ax.sin());
            let (x, z) = (x * ay.cos() + z * ay.sin(), z * ay.cos() - x * ay.sin());
            (cx + f * x / (z + far), cy + f * y / (z + far))
        };
        [see(0.0, 0.0), see(bw, 0.0), see(bw, bh), see(0.0, bh)]
    };
    let fits = |far: f64| {
        let m = (1.0 - shot.fill) / 2.0;
        room(far).iter().all(|p| p.0 > w as f64 * m && p.1 > h as f64 * m && p.0 < w as f64 * (1.0 - m) && p.1 < h as f64 * (1.0 - m))
    };
    let mut far = bw.max(bh) * 0.6;
    while !fits(far) && far < bw.max(bh) * 50.0 {
        far *= 1.01;
    }
    (far, room(far))
}

/// Where the corners of a board's box will be in a photo, without taking it.
pub fn corners(set: &Set, per_mm: f64, shot: &Shot) -> [Spot; 4] {
    let holes: Vec<Pt> = set.bores.iter().flat_map(|b| &b.drills.holes).map(middle).collect();
    let edge = edge::find(set, (!holes.is_empty()).then(|| Rect::of(holes)));
    let sheet = Sheet::of(edge.area.bounds(), per_mm);
    placed(sheet.w as f64, sheet.h as f64, shot).1
}

/// A photo, and where the corners of the board's box are in it: top left, top right, bottom right,
/// bottom left as one sees it.
pub fn photo(s: &Subject, shot: &Shot) -> (Pic, [Spot; 4]) {
    let (bw, bh) = (s.sheet.w as f64, s.sheet.h as f64);
    let (w, h) = if bw >= bh { (shot.size, shot.size * 3 / 4) } else { (shot.size * 3 / 4, shot.size) };
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let f = shot.size as f64 * LENS;
    let (far, corners) = placed(bw, bh, shot);
    let plane = Plane::corners(corners, [(0.0, 0.0), (bw, 0.0), (bw, bh), (0.0, bh)]).unwrap_or_default();
    let scale = far / f;
    let look = if scale > 1.3 { s.look.blurred((scale * scale - 1.0).sqrt() * 0.45) } else { s.look.clone() };
    let radius = cx.hypot(cy);
    let straight = |x: f64, y: f64| {
        let (dx, dy) = (x - cx, y - cy);
        let r = dx.hypot(dy) / radius;
        let k = 1.0 + shot.bend * r * r;
        (cx + dx * k, cy + dy * k)
    };
    let mut out = Pic::new(w, h);
    let seed = shot.seed;
    out.px.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, p) in row.iter_mut().enumerate() {
            let (fx, fy) = straight(x as f64 + 0.5, y as f64 + 0.5);
            let (bx, by) = plane.at((fx, fy));
            let (ix, iy) = (bx.floor() as isize, by.floor() as isize);
            let inside = s.area.is(ix, iy);
            let ground = shot.ground.map(|g| g + (cloud(seed ^ 21, fx, fy, 60.0) - 0.5) * 0.05 + (cloud(seed ^ 22, fx, fy, 6.0) - 0.5) * 0.02);
            let mut c = match s.drilled.is(ix, iy) {
                _ if !inside => {
                    // The board throws a small shadow of its own.
                    let near = s.area.is(ix - (s.sheet.per_mm * 0.8) as isize, iy - (s.sheet.per_mm * 0.8) as isize);
                    ground.map(|g| if near { g * 0.55 } else { g })
                }
                true => ground.map(|g| g * 0.28),
                false => look.at(bx, by).unwrap_or(ground),
            };
            if inside && !s.metal.is(ix, iy) {
                let e = (s.height.at(ix + 1, iy + 1) - s.height.at(ix - 1, iy - 1)).clamp(-1.0, 1.0);
                c = c.map(|c| c * (1.0 + e * 0.25));
            }
            // Light from one side, the shadow of a hand, and darker corners.
            let (u, v) = (fx / w as f64, fy / h as f64);
            let slope = 1.08 - 0.22 * u - 0.10 * v;
            let along = (u * 1.3 + v * 0.9 - 0.75 + 0.18 * (f64::from(cloud(seed ^ 31, u, v, 0.3)) - 0.5)) / 0.12;
            let dark = 1.0 - shot.shadow / (1.0 + (-along).exp());
            let r = (u - 0.5).hypot(v - 0.5);
            let light = (if shot.shadow > 0.0 { slope } else { 1.0 }) * dark * (1.0 - 0.25 * r * r);
            // The shadow is a little bluer than the light.
            let tint = [1.0, 1.0, 1.0 + 0.05 * (1.0 - dark as f32)];
            *p = [0, 1, 2].map(|k| c[k] * (light as f32).powf(0.75) * tint[k]);
        }
    });
    let mut out = out.blurred(shot.blur);
    let noise = shot.noise as f32;
    out.px.par_iter_mut().enumerate().for_each(|(i, p)| {
        let grain = bell(seed, i as u64, 3);
        for (k, c) in p.iter_mut().enumerate() {
            let own = bell(seed, i as u64, 100 + k as u64);
            *c += noise * (0.4 + 0.6 * c.max(0.0).sqrt()) * (0.7 * grain + 0.6 * own);
        }
    });
    (out, corners)
}

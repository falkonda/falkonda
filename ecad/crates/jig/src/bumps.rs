//! What stands out of the board at both sides: bodies of parts, their pins, what hangs over the edge.

use ecad_board::{Board, Layer};
use ecad_geom::{Nm, Pt, pt};
use ecad_poly::{PolySet, Ring, ring_area};
use ecad_solid::Solid;
use ecad_space::{Shelf, Space, made_body};
use std::collections::HashMap;

/// Less than this is a film of solder or print.
const FLAT: f32 = 0.08;
const CELL: f32 = 0.4;

/// A triangle where the board lies in the frame.
pub(crate) type Triangle = [[f32; 3]; 3];

pub(crate) struct Body {
    pub part: usize,
    pub triangles: Vec<Triangle>,
}

/// Something of a part that stands out at one side.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Bump {
    /// Everything around it, without notches.
    pub area: PolySet,
    /// How far it stands out, in millimetres.
    pub tall: f64,
}

/// From the board to the frame: x to the right, y up, z up, the side of the needles below.
pub(crate) struct View {
    origin: Pt,
    is_front: bool,
    thickness: f32,
}

impl View {
    pub fn new(space: &Space, side: Layer) -> View {
        View { origin: space.origin, is_front: side == Layer::F_CU, thickness: space.stack.thickness }
    }

    pub fn flat(&self, p: Pt) -> Pt {
        let p = pt(p.x - self.origin.x, self.origin.y - p.y);
        if self.is_front { pt(-p.x, p.y) } else { p }
    }

    pub fn point(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let half = self.thickness / 2.0;
        if self.is_front { [-x, y, half - z] } else { [x, y, half + z] }
    }

    /// From the frame back into the space of the board, for a picture or a file of both.
    pub fn back(&self, solid: &mut Solid) {
        let half = self.thickness / 2.0;
        for p in solid.pieces.iter_mut().flat_map(|p| p.points.iter_mut().chain(&mut p.normals)) {
            if self.is_front {
                (p[0], p[2]) = (-p[0], -p[2]);
            }
        }
        for p in solid.pieces.iter_mut().flat_map(|p| &mut p.points) {
            p[2] += if self.is_front { half } else { -half };
        }
    }
}

pub(crate) fn bodies(board: &Board, space: &Space, shelf: &Shelf, view: &View) -> Vec<Body> {
    let mut out: Vec<Body> = Vec::new();
    for p in space.parts.iter().filter(|p| !p.is_left_out) {
        let own = p.source.as_ref().and_then(|s| shelf.get(s)).flatten();
        let made = if own.is_none() { made_body(board, p.footprint as usize, space.stack.thickness) } else { None };
        // A body that is made stands on the footprint itself.
        let (solid, place) = match (&own, &made) {
            (Some(s), _) => (&***s, p.place),
            (None, Some(s)) => (s, p.room.place),
            _ => continue,
        };
        let triangles = solid.pieces.iter().flat_map(|q| {
            q.triangles.iter().map(|t| t.map(|i| view.point(place.point(q.points[i as usize]))))
        });
        let triangles: Vec<Triangle> = triangles.collect();
        match out.iter_mut().find(|b| b.part == p.footprint as usize) {
            Some(b) => b.triangles.extend(triangles),
            None => out.push(Body { part: p.footprint as usize, triangles }),
        }
    }
    out
}

/// The part of a triangle between two heights.
pub(crate) fn between(t: &Triangle, low: f32, high: f32) -> Vec<[f32; 3]> {
    let mut all = t.to_vec();
    for (limit, sign) in [(low, 1.0), (high, -1.0)] {
        let mut kept = Vec::new();
        for (i, a) in all.iter().enumerate() {
            let b = &all[(i + 1) % all.len()];
            let (da, db) = ((a[2] - limit) * sign, (b[2] - limit) * sign);
            if da >= 0.0 {
                kept.push(*a);
            }
            if da * db < 0.0 {
                let k = da / (da - db);
                kept.push(std::array::from_fn(|c| a[c] + k * (b[c] - a[c])));
            }
        }
        all = kept;
    }
    all
}

pub(crate) fn nm(v: f32) -> Nm {
    (f64::from(v) * 1e6).round() as Nm
}

/// What of a body lies between two heights, each piece that stands alone as one: pins don't become a wall.
/// `tall` is how far the lowest or the highest point is from `from`.
pub(crate) fn bumps(body: &Body, low: f32, high: f32, from: f32) -> Vec<Bump> {
    let mut cells: HashMap<[i32; 2], usize> = HashMap::new();
    let mut groups: Vec<usize> = Vec::new();
    let mut points: Vec<(usize, [f32; 3])> = Vec::new();
    fn root(groups: &mut [usize], mut i: usize) -> usize {
        while groups[i] != i {
            groups[i] = groups[groups[i]];
            i = groups[i];
        }
        i
    }
    for t in &body.triangles {
        let part = between(t, low, high);
        if part.is_empty() {
            continue;
        }
        let own = groups.len();
        groups.push(own);
        let ends = |k: usize| part.iter().fold((f32::MAX, f32::MIN), |r, p| (r.0.min(p[k]), r.1.max(p[k])));
        let [(ax, bx), (ay, by)] = [ends(0), ends(1)];
        let cell = |v: f32| (v / CELL).floor() as i32;
        for x in cell(ax)..=cell(bx) {
            for y in cell(ay)..=cell(by) {
                match cells.get(&[x, y]) {
                    Some(&other) => {
                        let (a, b) = (root(&mut groups, other), root(&mut groups, own));
                        groups[b] = a;
                    }
                    None => _ = cells.insert([x, y], own),
                }
            }
        }
        points.extend(part.into_iter().map(|p| (own, p)));
    }
    let mut all: HashMap<usize, (Ring, f64)> = HashMap::new();
    for (group, p) in points {
        let one = all.entry(root(&mut groups, group)).or_default();
        one.0.push(pt(nm(p[0]), nm(p[1])));
        one.1 = one.1.max(f64::from((p[2] - from).abs()));
    }
    let mut out: Vec<Bump> = Vec::new();
    for (ring, tall) in all.into_values() {
        let area = PolySet::from(ring).hull();
        if tall > f64::from(FLAT) && area.rings().any(|r| ring_area(r).abs() > 1e6) {
            out.push(Bump { area, tall });
        }
    }
    out.sort_by_key(|b| (b.area.bounds().min.x, b.area.bounds().min.y));
    out
}

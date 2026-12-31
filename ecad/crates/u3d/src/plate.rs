//! The board itself: its body, and on each face the copper, what lies open and the print, cut out of the same shapes
//! that go into the Gerber files.

use crate::file::{Model, Paint, Skin, What};
use earcut::Earcut;
use ecad_board::{Board, Layer};
use ecad_fab::gerber::seen::{Object, Path, Shape, What as Drawn, drawn};
use ecad_geom::{Nm, Pt, pt};
use ecad_poly::{self as shapes, Fit, PolySet, Polygon, Ring, angle};
use ecad_space::{Hole, Look, Mesh, Place, Space};
use rayon::prelude::*;
use std::collections::BTreeMap;

/// Straight pieces stay this close to curves. Nobody sees more in such a file.
const ERROR: Nm = 10_000;
/// So far each thing lies above the board, in mm. Real copper is 0.035 thick.
const COPPER: f32 = 0.02;
const OPEN: f32 = 0.025;
const PRINT: f32 = 0.035;
/// Smaller pieces, in nm², come from rounding.
const NOTHING: f64 = 1e8;

/// The shapes on every layer that is seen somewhere.
pub struct Layers(BTreeMap<Layer, PolySet>);

impl Layers {
    pub fn of<'a>(board: &Board, spaces: impl Iterator<Item = &'a Space>) -> Layers {
        let mut wanted: Vec<Layer> = spaces.flat_map(|s| s.layers).flat_map(|side| side.into_iter().take(3).flatten()).collect();
        wanted.sort();
        wanted.dedup();
        let all = drawn(board, &wanted);
        let sets: Vec<PolySet> = all.par_iter().map(|o| together(o)).collect();
        Layers(wanted.iter().map(|l| *l).zip(sets).collect())
    }

    fn on(&self, layer: Option<Layer>) -> PolySet {
        layer.and_then(|l| self.0.get(&l)).cloned().unwrap_or_default()
    }
}

fn path(p: &Path) -> Vec<Pt> {
    let mut out = vec![p.start];
    for s in &p.steps {
        let from = out[out.len() - 1];
        match s.arc {
            Some((center, clockwise)) => out.extend(curve(from, s.to, center, clockwise)),
            None => out.push(s.to),
        }
    }
    out
}

/// The points of an arc after its first. y goes down in the file, so clockwise there means that angles grow.
fn curve(from: Pt, to: Pt, center: Pt, clockwise: bool) -> Vec<Pt> {
    let (a, b) = (from.vec() - center.vec(), to.vec() - center.vec());
    let (first, last) = (a.y.atan2(a.x), b.y.atan2(b.x));
    let around = std::f64::consts::TAU;
    let sweep = if clockwise { (last - first).rem_euclid(around) } else { -(first - last).rem_euclid(around) };
    let sweep = if from == to { around.copysign(if clockwise { 1.0 } else { -1.0 }) } else { sweep };
    let radius = a.length();
    let count = shapes::segments_for(ecad_geom::round(radius), ERROR, sweep.abs().to_degrees()).max(1);
    let on = |i: i32| {
        let (sin, cos) = (first + sweep * f64::from(i) / f64::from(count)).sin_cos();
        pt(ecad_geom::round(f64::from(center.x) + radius * cos), ecad_geom::round(f64::from(center.y) + radius * sin))
    };
    (1..count).map(on).chain([to]).collect()
}

fn together(objects: &[Object]) -> PolySet {
    let mut out = PolySet::new();
    // Rings that run against each other would cancel out.
    let mut add = |mut ring: Ring| {
        if ring.len() > 2 {
            if shapes::ring_area(&ring) < 0.0 {
                ring.reverse();
            }
            out.push(ring);
        }
    };
    for o in objects {
        match &o.what {
            Drawn::Area(p) => add(path(p)),
            Drawn::Line(width, p) => {
                let points = path(p);
                if points.len() == 1 {
                    add(shapes::circle(points[0], width / 2, ERROR, Fit::Outside));
                }
                for s in points.windows(2) {
                    if s[0] == s[1] {
                        add(shapes::circle(s[0], width / 2, ERROR, Fit::Outside));
                    } else {
                        shapes::oval(s[0], s[1], *width, ERROR, Fit::Outside).polygons.into_iter().for_each(|p| add(p.outline));
                    }
                }
            }
            Drawn::Flash(f) => {
                let half = |v: Pt| pt(v.x / 2, v.y / 2);
                let box_of = |size: Pt, radius| shapes::round_rect(pt(0, 0) - half(size), size, radius, ERROR);
                let ring = match &f.shape {
                    Shape::Circle(d) => shapes::circle(pt(0, 0), d / 2, ERROR, Fit::Outside),
                    Shape::Diamond(d) => vec![pt(d / 2, 0), pt(0, d / 2), pt(-d / 2, 0), pt(0, -d / 2)],
                    Shape::Rect(size) => box_of(*size, 0),
                    Shape::Oval(size) => box_of(*size, size.x.min(size.y) / 2),
                    Shape::RoundRect(size, radius) => box_of(*size, *radius),
                    Shape::Outline(ring) => ring.clone(),
                };
                add(ring.into_iter().map(|p| angle::rotated(p, f.turn) + f.at).collect());
            }
        }
    }
    out.simplify();
    out
}

/// A hole as a closed line on the board.
fn ring(h: &Hole, origin: Pt) -> Ring {
    let nm = |v: f32| ecad_geom::round(f64::from(v) * 1e6);
    let middle = pt(origin.x + nm(h.middle[0]), origin.y - nm(h.middle[1]));
    let length = h.along[0].hypot(h.along[1]);
    let radius = nm(h.radius);
    if length - h.radius < 1e-4 {
        return shapes::circle(middle, radius, ERROR / 2, Fit::Outside);
    }
    let arm = h.along.map(|v| v * (1.0 - h.radius / length));
    let arm = pt(nm(arm[0]), -nm(arm[1]));
    let mut slot = shapes::oval(middle - arm, middle + arm, 2 * radius, ERROR / 2, Fit::Outside);
    slot.polygons.pop().map(|p| p.outline).unwrap_or_default()
}

/// Lays an area flat at a height, seen from the front or from the back.
fn flat(area: &PolySet, space: &Space, z: f32, is_back: bool, paint: Paint) -> Option<Skin> {
    let up = if is_back { -1.0 } else { 1.0 };
    let cut = |p: &Polygon| {
        let (mut points, mut holes) = (Vec::new(), Vec::new());
        for (i, ring) in p.rings().enumerate() {
            if i > 0 {
                holes.push(points.len() as u32);
            }
            points.extend(ring.iter().map(|p| space.at(*p)));
        }
        let mut out: Vec<u32> = Vec::new();
        Earcut::new().earcut(points.iter().map(|p| p.map(f64::from)), &holes, &mut out);
        (points, out)
    };
    let pieces: Vec<_> = area.polygons.par_iter().filter(|p| p.area().abs() > NOTHING).map(cut).collect();
    let mut skin = Skin { paint, points: Vec::new(), normals: Vec::new(), triangles: Vec::new() };
    for (points, triangles) in pieces {
        let first = skin.points.len() as u32;
        for t in triangles.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| points[i as usize]);
            let turn = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            let [a, b, c] = t.map(|i| first + i);
            skin.triangles.push(if (turn > 0.0) == is_back { [a, c, b] } else { [a, b, c] });
        }
        skin.points.extend(points.iter().map(|p| [p[0], p[1], z * up]));
    }
    skin.normals = vec![[0.0, 0.0, up]; skin.points.len()];
    (!skin.triangles.is_empty()).then_some(skin)
}

fn wall(m: &Mesh, paint: Paint) -> Option<Skin> {
    let skin = || Skin { paint, points: m.points.clone(), normals: m.normals.clone(), triangles: m.triangles.clone() };
    (!m.triangles.is_empty()).then(skin)
}

fn chalk(color: [f32; 3]) -> Paint {
    Paint { color, opacity: 1.0, shine: 0.1, is_metal: false }
}

fn metal([r, g, b, _]: [f32; 4]) -> Paint {
    Paint { color: [r, g, b], opacity: 1.0, shine: 0.8, is_metal: true }
}

fn plain([r, g, b, _]: [f32; 4]) -> Paint {
    chalk([r, g, b])
}

/// What is seen of something through the solder mask, as in the 3D view.
fn coated(look: &Look, side: usize, is_copper: bool) -> Paint {
    let light = |c: f32| c.powf(2.2);
    let mask = look.mask[side];
    let bright = mask[..3].iter().map(|c| light(*c)).fold(0.25, f32::max);
    let color = std::array::from_fn(|i| {
        let own = light(mask[i]);
        let below = if is_copper { light(look.copper[i]) * 1.6 + 0.12 } else { light(look.body[i]) * 0.8 };
        let c = own * if is_copper { 1.15 } else { 0.75 } * mask[3] + below * own / bright * (1.0 - mask[3]);
        c.clamp(0.0, 1.0).powf(1.0 / 2.2)
    });
    Paint { color, opacity: 1.0, shine: 0.5, is_metal: false }
}

/// Puts in one flat piece of the board, as it lies in the file, at its place.
pub fn add(model: &mut Model, parent: Option<usize>, name: &str, space: &Space, layers: &Layers, place: Place) {
    let (body, look) = (&space.body, &space.look);
    let half = body.thickness / 2.0;
    let holes = |side: usize| {
        let mut out = PolySet::new();
        let open = body.holes.iter().filter(|h| h.opens[side] && !h.in_outline);
        open.for_each(|h| out.push(ring(h, space.origin)));
        out.simplify();
        out
    };
    let group = model.group(name, parent);
    let mut shape = |name: &str, skins: Vec<Skin>| {
        if !skins.is_empty() {
            model.shapes.push(skins);
            model.add(name, Some(group), place, What::Shape(model.shapes.len() - 1), false);
        }
    };
    let sides: Vec<_> = [0, 1].into_par_iter().map(|side| {
        let mut area = body.area.clone();
        area.subtract(&holes(side));
        let [copper, open, print, _] = space.layers[side];
        let within = |mut set: PolySet| {
            set.intersect(&area);
            set
        };
        let copper = within(layers.on(copper));
        let has_mask = look.has_mask[side];
        let open = if has_mask { within(layers.on(open)) } else { area.clone() };
        let mut print = within(layers.on(print));
        if has_mask {
            print.subtract(&open);
        }
        let (mut covered, mut bare, mut ground) = (copper.clone(), copper, open.clone());
        covered.subtract(&open);
        bare.intersect(&open);
        ground.subtract(&bare);
        let base = if has_mask { coated(look, side, false) } else { plain(look.body) };
        let flat = |set: &PolySet, up: f32, paint| flat(set, space, half + up, side == 1, paint);
        [
            flat(&area, 0.0, base),
            flat(&covered, COPPER, coated(look, side, true)),
            // Laminate that lies open. Without a mask the base shows it.
            if has_mask { flat(&ground, OPEN, plain(look.body)) } else { None },
            flat(&bare, OPEN, metal(look.finish)),
            flat(&print, PRINT, plain(look.silk[side])),
        ]
    }).collect();
    let mut sides = sides.into_iter();
    let (Some(front), Some(back)) = (sides.next(), sides.next()) else { return };
    let ([a, front @ ..], [b, back @ ..]) = (front, back);
    shape("Bare board", [a, b, wall(&body.walls, plain(look.body)), wall(&body.plating, metal(look.finish))].into_iter().flatten().collect());
    for (side, [covered, ground, bare, print]) in [("front", front), ("back", back)] {
        shape(&format!("Copper on the {side}"), covered.into_iter().collect());
        shape(&format!("Pads on the {side}"), [ground, bare].into_iter().flatten().collect());
        shape(&format!("Print on the {side}"), print.into_iter().collect());
    }
}

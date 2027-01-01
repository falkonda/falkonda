//! Cuts models into bodies, such as single pins, and finds those that are the same.

use ecad_solid::Piece;
use std::collections::HashMap;

/// Steps per millimetre. 2 µm is far less than can be seen.
pub(crate) const STEPS: f64 = 500.0;
/// Most sizes are round numbers, and half of one would fall right between two steps. There the
/// smallest error decides, and equal pins would differ. So steps begin at an odd place.
const ODD: f64 = 0.637;

/// A body with its lowest corner at 0, in whole steps.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) struct Shape {
    pub points: Vec<[u32; 3]>,
    pub normals: Vec<[u8; 2]>,
    pub triangles: Vec<[u32; 3]>,
}

/// Where a shape stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Placed {
    pub shape: usize,
    /// Quarters of a turn to the left, before it is moved.
    pub turn: u8,
    pub at: [i32; 3],
}

pub(crate) fn turned([x, y, z]: [f32; 3], quarters: u8) -> [f32; 3] {
    match quarters {
        0 => [x, y, z],
        1 => [-y, x, z],
        2 => [-x, -y, z],
        _ => [y, -x, z],
    }
}

/// A direction as a place on an octahedron that is folded flat.
pub(crate) fn fold([x, y, z]: [f32; 3]) -> [u8; 2] {
    let sum = (x.abs() + y.abs() + z.abs()).max(1e-9);
    let (mut a, mut b) = (x / sum, y / sum);
    if z < 0.0 {
        (a, b) = ((1.0 - b.abs()).copysign(a), (1.0 - a.abs()).copysign(b));
    }
    [a, b].map(|c| (c * 127.0 + 127.0 + ODD as f32).floor().clamp(0.0, 254.0) as u8)
}

pub(crate) fn unfold(folded: [u8; 2]) -> [f32; 3] {
    let [mut a, mut b] = folded.map(|c| c.min(254) as f32 / 127.0 - 1.0);
    let z = 1.0 - a.abs() - b.abs();
    if z < 0.0 {
        (a, b) = ((1.0 - b.abs()).copysign(a), (1.0 - a.abs()).copysign(b));
    }
    let length = (a * a + b * b + z * z).sqrt();
    [a / length, b / length, z / length]
}

/// The bodies of a piece: triangles that touch each other belong together. Or its faces: those that share corners with the same normal.
fn bodies(piece: &Piece, faces: bool) -> Vec<Piece> {
    let mut group: Vec<usize> = (0..piece.points.len()).collect();
    fn first(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    let mut join = |a: usize, b: usize| {
        let (a, b) = (first(&mut group, a), first(&mut group, b));
        let (low, high) = (a.min(b), a.max(b));
        group[high] = low;
    };
    let mut at: HashMap<[i64; 3], usize> = HashMap::new();
    for (i, p) in piece.points.iter().enumerate().filter(|_| !faces) {
        join(*at.entry(p.map(|c| (c as f64 * 1000.0).round() as i64)).or_insert(i), i);
    }
    for t in &piece.triangles {
        join(t[0] as usize, t[1] as usize);
        join(t[0] as usize, t[2] as usize);
    }
    let mut out: Vec<Piece> = Vec::new();
    let mut of: HashMap<usize, usize> = HashMap::new();
    let mut new = vec![u32::MAX; piece.points.len()];
    for t in &piece.triangles {
        let body = *of.entry(first(&mut group, t[0] as usize)).or_insert_with(|| {
            out.push(Piece { material: piece.material, ..Piece::default() });
            out.len() - 1
        });
        let body = &mut out[body];
        body.triangles.push(t.map(|i| {
            let i = i as usize;
            if new[i] == u32::MAX {
                new[i] = body.points.len() as u32;
                body.points.push(piece.points[i]);
                body.normals.push(piece.normals[i]);
            }
            new[i]
        }));
    }
    out
}

/// The shape of a body that is turned, and the place of its corner.
fn shape(body: &Piece, quarters: u8) -> (Shape, [f64; 3]) {
    let points: Vec<[f32; 3]> = body.points.iter().map(|p| turned(*p, quarters)).collect();
    let low: [f64; 3] =
        std::array::from_fn(|i| points.iter().map(|p| p[i] as f64).fold(f64::INFINITY, f64::min));
    let step = |p: &[f32; 3]| {
        std::array::from_fn(|i| ((p[i] as f64 - low[i]) * STEPS + ODD).floor() as u32)
    };
    let corners: Vec<([u32; 3], [u8; 2])> = points
        .iter()
        .zip(&body.normals)
        .map(|(p, n)| (step(p), fold(turned(*n, quarters))))
        .collect();
    // Equal points become one, in the order in which triangles use them.
    let mut known: HashMap<([u32; 3], [u8; 2]), u32> = HashMap::new();
    let mut out = Shape::default();
    for t in &body.triangles {
        let t = t.map(|i| corners[i as usize]);
        // Some have no area any more.
        if t[0].0 == t[1].0 || t[1].0 == t[2].0 || t[0].0 == t[2].0 {
            continue;
        }
        out.triangles.push(t.map(|corner| {
            *known.entry(corner).or_insert_with(|| {
                out.points.push(corner.0);
                out.normals.push(corner.1);
                out.points.len() as u32 - 1
            })
        }));
    }
    (out, low)
}

/// The same for equal shapes, in whatever order their triangles come.
fn sorted(shape: &Shape) -> Vec<[([u32; 3], [u8; 2]); 3]> {
    let corner = |i: u32| (shape.points[i as usize], shape.normals[i as usize]);
    let mut all: Vec<_> = shape
        .triangles
        .iter()
        .map(|t| {
            let mut t = t.map(corner);
            let first = (0..3).min_by_key(|&i| t[i]).unwrap_or(0);
            t.rotate_left(first);
            t
        })
        .collect();
    all.sort_unstable();
    all
}

/// All shapes that were found so far.
#[derive(Default)]
pub(crate) struct Shapes {
    pub all: Vec<Shape>,
    known: HashMap<Vec<[([u32; 3], [u8; 2]); 3]>, usize>,
}

/// A piece cut into bodies, before they are compared with others.
pub(crate) struct Cut {
    /// What repeats in the body, such as the openings of a socket, and the rest of it. Empty if that takes no less room.
    split: Vec<Cut>,
    key: Vec<[([u32; 3], [u8; 2]); 3]>,
    shape: Shape,
    turn: u8,
    at: [i32; 3],
}

fn one(body: &Piece) -> Option<Cut> {
    let turns = (0..4).map(|q| {
        let (shape, low) = shape(body, q);
        (sorted(&shape), shape, q, low)
    });
    // Whichever way round a pin stands, the same one is taken.
    let (key, shape, q, low) = turns.min_by(|a, b| a.0.cmp(&b.0))?;
    if key.is_empty() {
        return None;
    }
    let at = low.map(|c| (c * STEPS).round() as i32);
    Some(Cut { key, shape, turn: (4 - q) % 4, at, split: Vec::new() })
}

pub(crate) fn cut(piece: &Piece) -> Vec<Cut> {
    let bodies = bodies(piece, false);
    let mut cuts: Vec<Option<Cut>> = bodies.iter().map(one).collect();
    let once: Vec<bool> = once(&cuts);
    for ((cut, body), once) in cuts.iter_mut().zip(&bodies).zip(once) {
        // What is there several times as a whole stays whole.
        if let Some(cut) = cut
            && once
            && cut.key.len() >= 100
        {
            cut.split = split(body, cut.key.len());
        }
    }
    cuts.into_iter().flatten().collect()
}

/// Which of them have no equal here.
fn once(cuts: &[Option<Cut>]) -> Vec<bool> {
    let mut count: HashMap<&[_], usize> = HashMap::new();
    for cut in cuts.iter().flatten() {
        *count.entry(&cut.key[..]).or_default() += 1;
    }
    cuts.iter().map(|c| c.as_ref().is_none_or(|c| count[&c.key[..]] == 1)).collect()
}

fn add(to: &mut Piece, from: &Piece) {
    let first = to.points.len() as u32;
    to.points.extend(&from.points);
    to.normals.extend(&from.normals);
    to.triangles.extend(from.triangles.iter().map(|t| t.map(|i| i + first)));
}

/// Takes out of a body what repeats in it, where that makes it a lot smaller.
fn split(body: &Piece, whole: usize) -> Vec<Cut> {
    let faces = bodies(body, true);
    let cuts: Vec<Option<Cut>> = faces.iter().map(one).collect();
    let (mut rest, mut again) = (Piece { material: body.material, ..Piece::default() }, Piece { material: body.material, ..Piece::default() });
    for (face, once) in faces.iter().zip(once(&cuts)) {
        add(if once { &mut rest } else { &mut again }, face);
    }
    // Faces that repeat and touch each other are one thing, such as an opening.
    let groups = bodies(&again, false);
    let cuts: Vec<Option<Cut>> = groups.iter().map(one).collect();
    let alone = once(&cuts);
    let mut out = Vec::new();
    for ((group, cut), once) in groups.iter().zip(cuts).zip(alone) {
        if !once && group.triangles.len() >= 4 {
            out.extend(cut);
            continue;
        }
        let faces = bodies(group, true);
        let cuts: Vec<Option<Cut>> = faces.iter().map(one).collect();
        let alone = self::once(&cuts);
        for ((face, cut), once) in faces.iter().zip(cuts).zip(alone) {
            if !once && face.triangles.len() >= 8 {
                out.extend(cut);
            } else {
                add(&mut rest, face);
            }
        }
    }
    out.extend(one(&rest));
    // A triangle takes about as much room as the place of a part.
    let mut different: Vec<_> = out.iter().map(|c| &c.key).collect();
    different.sort_unstable();
    different.dedup();
    let now = out.len() + different.iter().map(|k| k.len()).sum::<usize>();
    if now * 10 < whole * 7 { out } else { Vec::new() }
}

impl Shapes {
    /// The body as a whole if it is known, else what it was split into.
    pub fn add(&mut self, cut: Cut) -> Vec<Placed> {
        if !cut.split.is_empty() && !self.known.contains_key(&cut.key) {
            return cut.split.into_iter().map(|c| self.add_whole(c)).collect();
        }
        vec![self.add_whole(cut)]
    }

    fn add_whole(&mut self, cut: Cut) -> Placed {
        let shape = *self.known.entry(cut.key).or_insert_with(|| {
            self.all.push(cut.shape);
            self.all.len() - 1
        });
        Placed { shape, turn: cut.turn, at: cut.at }
    }
}

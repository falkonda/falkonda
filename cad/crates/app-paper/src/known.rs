//! Bodies made ready: which triangles are neighbours, on which side of an edge a face lies, which faces are hollow.
//! All views share this, so it is worked out once for as long as the bodies stay as they are.

use crate::solid::{Bend, Body, Curve, Face, Sits, Thread};
use crate::space::Space;
use crate::tools::{Map, spread};
use ecad_say::{Said, say};
use kern_math::{Aabb3, Vec3};
use std::ops::Range;

pub(crate) const NONE: u32 = u32::MAX;

pub(crate) struct Tri {
    pub p: [u32; 3],
    pub face: u32,
    /// The triangle across the side that begins at this corner.
    pub next: [u32; 3],
    /// The round edge a side cuts short, as its number in [`Solid::rims`].
    pub rim: [u32; 3],
    /// The edge of the body that runs along a side.
    pub edge: [u32; 3],
}

/// A circle at the border of a flat face, where straight sides of triangles are not good enough.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rim { pub o: Vec3, pub r: f64, /** The material lies inside of the circle. */ pub inside: bool }

pub(crate) struct Skin {
    pub id: u64,
    pub sits: Sits,
    /// The material lies outside of the round shape, as around a hole.
    pub hollow: bool,
    pub thread: Option<Thread>,
    pub tris: Range<usize>,
    /// How far the triangles are off the real face.
    pub sag: f64,
    /// Only for a face that lies on nothing known: what leads out at the corners of its triangles.
    pub out: Vec<[Vec3; 3]>,
    pub edges: Vec<u32>,
    pub bounds: Aabb3,
    pub area: f64,
    /// The middle of its area. It need not lie on the face.
    pub mid: Vec3,
}

pub(crate) struct Line {
    pub id: u64,
    pub curve: Curve,
    pub space: Space,
    pub faces: [u32; 2],
    pub bend: Bend,
    /// It ends the sheet: there is no face on the other side.
    pub rim: bool,
    /// 1 where the face lies to the left of the edge seen from outside, -1 to the right, 0 if nobody knows.
    pub side: [f64; 2],
    /// For faces that lie on nothing known: what leads out at every point, and at the far corner of the triangle beside every piece.
    pub out: [Option<(Vec<Vec3>, Vec<Vec3>)>; 2],
    pub bounds: Aabb3,
    /// The middle of a full circle, else half way along.
    pub mid: Vec3,
}

impl Solid {
    /// Whether a section seen from there leaves it whole.
    pub(crate) fn stays(&self, l: &crate::space::Look) -> bool { self.whole == Some(true) && self.axis.is_none_or(|a| a.cross(l.to).norm() > 1e-6) }
}
/// A body made ready.
pub(crate) struct Solid {
    pub id: u64,
    pub part: u64,
    pub piece: Option<u64>,
    pub name: String,
    pub material: String,
    pub mass: Option<f64>,
    /// How long it is cut, and its ends.
    pub cut: Option<(f64, String)>,
    pub whole: Option<bool>,
    /// It is not cut along this axis, but across it is.
    pub axis: Option<Vec3>,
    pub at: Vec<Vec3>,
    pub tri: Vec<Tri>,
    pub rims: Vec<Rim>,
    pub faces: Vec<Skin>,
    pub edges: Vec<Line>,
    pub bounds: Aabb3,
    /// It has an open side, as a sheet has.
    pub open: bool,
}

/// What of a normal is left when the surface is only known by its triangles.
fn along(l: &[Vec3], t: f64) -> Vec3 {
    let n = l.len();
    if n < 2 { return l.first().copied().unwrap_or(Vec3::ZERO); }
    let x = t.clamp(0.0, 1.0) * (n - 1) as f64;
    let i = (x as usize).min(n - 2);
    let m = l[i].lerp(l[i + 1], x - i as f64);
    m.normalized().unwrap_or(m)
}

impl Skin {
    pub(crate) fn sign(&self) -> f64 { if self.hollow { -1.0 } else { 1.0 } }
    /// What leads out of the material at a point of a face that is known.
    pub(crate) fn normal(&self, p: Vec3) -> Vec3 { self.sits.away(p) * self.sign() }
}

impl Line {
    /// What leads out of the material beside the edge.
    pub(crate) fn normal(&self, s: &Solid, k: usize, t: f64, p: Vec3) -> Vec3 {
        match &self.out[k] { Some((at, _)) => along(at, t), None => s.faces.get(self.faces[k] as usize).map_or(Vec3::ZERO, |f| f.normal(p)) }
    }
    /// The same a little further inside of the face; `into` leads there.
    pub(crate) fn deeper(&self, s: &Solid, k: usize, t: f64, p: Vec3, into: Vec3) -> Vec3 {
        if let Some((_, far)) = &self.out[k] { return far.get(((t * far.len() as f64) as usize).min(far.len().saturating_sub(1))).copied().unwrap_or(Vec3::ZERO); }
        let Some(f) = s.faces.get(self.faces[k] as usize) else { return Vec3::ZERO };
        let r = f.sits.bow();
        f.normal(p + into * (1e-3 * if r.is_finite() { r } else { 1.0 }))
    }
}

/// Points that are the same get the same number.
struct Weld { by: Map<[i64; 3], u32>, more: Vec<u32>, at: Vec<Vec3>, tol: f64 }

impl Weld {
    fn new(tol: f64, n: usize) -> Self { Self { by: Map::with_capacity_and_hasher(n, Default::default()), more: Vec::with_capacity(n), at: Vec::with_capacity(n), tol } }
    fn cell(&self, x: f64) -> (i64, i64) {
        // most points lie in the middle of a cell, so that one look is enough
        let v = x / (self.tol * 64.0) + 0.317_428_1;
        let (i, f) = (v.floor(), v - v.floor());
        let e = 1.0 / 60.0;
        (i as i64, if f < e { -1 } else if f > 1.0 - e { 1 } else { 0 })
    }
    fn find(&self, p: Vec3) -> Option<u32> {
        let c = [self.cell(p.x), self.cell(p.y), self.cell(p.z)];
        for k in 0..8 {
            if (0..3).any(|i| k >> i & 1 == 1 && c[i].1 == 0) { continue; }
            let key = [0, 1, 2].map(|i| c[i].0 + if k >> i & 1 == 1 { c[i].1 } else { 0 });
            let mut j = self.by.get(&key).copied().unwrap_or(NONE);
            while j != NONE { if self.at[j as usize].dist(p) <= self.tol { return Some(j); } j = self.more[j as usize]; }
        }
        None
    }
    fn put(&mut self, p: Vec3) -> u32 {
        if let Some(i) = self.find(p) { return i; }
        let i = self.at.len() as u32;
        let key = [p.x, p.y, p.z].map(|x| self.cell(x).0);
        self.at.push(p);
        self.more.push(self.by.insert(key, i).unwrap_or(NONE));
        i
    }
}

fn pair(a: u32, b: u32) -> u64 { if a < b { (a as u64) << 32 | b as u64 } else { (b as u64) << 32 | a as u64 } }

impl Solid {
    /// Makes a body ready. What is broken in it is left out and told in `faults`.
    pub(crate) fn new(b: &Body, faults: &mut Vec<Said>) -> Self {
        let name = if b.name.is_empty() { say!("A body") } else { Said::name(b.name.clone()) };
        let place = b.place.filter(|t| !(t.point(Vec3::ZERO).dist(Vec3::ZERO) == 0.0 && t.direction(Vec3::X) == Vec3::X && t.direction(Vec3::Y) == Vec3::Y && t.scale() == 1.0 && !t.is_mirrored()));
        let put = |p: Vec3| place.map_or(p, |t| t.point(p));
        let mirrored = place.is_some_and(|t| t.is_mirrored());
        let good = |p: Vec3| p.is_finite() && p.x.abs().max(p.y.abs()).max(p.z.abs()) < 1e9;
        let raw: Vec<Vec3> = b.at.iter().map(|p| put(*p)).collect();
        let bounds = Aabb3::from_points(b.tri.iter().flatten().filter_map(|i| raw.get(*i as usize).copied()).chain(b.edges.iter().flat_map(|e| e.pts.iter().map(|p| put(*p)))).filter(|p| good(*p)));
        let size = if bounds.is_empty() { 1.0 } else { bounds.size().norm().max(1e-6) };
        let mut weld = Weld::new((2e-8 * size).max(1e-9), raw.len() / 2);
        let no: Vec<u32> = raw.iter().map(|p| if good(*p) { weld.put(*p) } else { NONE }).collect();

        let mut faces: Vec<Face> = b.faces.iter().map(|f| Face { sits: place.map_or(f.sits, |t| f.sits.moved(&t)).sound(), ..f.clone() }).collect();
        // triangles in the order of their faces
        let (mut list, mut bad, mut lost): (Vec<(u32, [u32; 3], u32)>, _, _) = (Vec::with_capacity(b.tri.len()), 0, false);
        for (i, t) in b.tri.iter().enumerate() {
            let p = t.map(|i| no.get(i as usize).copied().unwrap_or(NONE));
            if p.contains(&NONE) { bad += 1; continue; }
            if p[0] == p[1] || p[1] == p[2] || p[2] == p[0] { continue; }
            let mut f = b.face.get(t[0] as usize).copied().unwrap_or(NONE);
            if f as usize >= b.faces.len() { f = b.faces.len() as u32; lost = true; }
            list.push((f, if mirrored { [p[0], p[2], p[1]] } else { p }, i as u32));
        }
        if lost { faces.push(Face::default()); }
        if bad > 0 { faults.push(say!("{name} has {n} broken triangle. It is left out.|{name} has {n} broken triangles. They are left out.", n = bad)); }
        list.sort_by_key(|t| t.0);
        let mut ranges = vec![0..0; faces.len()];
        let mut i = 0;
        while i < list.len() { let f = list[i].0; let from = i; while i < list.len() && list[i].0 == f { i += 1; } ranges[f as usize] = from..i; }

        let at = &weld.at;
        let corner = |t: &(u32, [u32; 3], u32)| -> [Vec3; 3] {
            let i = b.tri[t.2 as usize];
            let mut n = i.map(|i| b.out.get(i as usize).copied().filter(|v| v.is_finite()).map_or(Vec3::ZERO, |v| place.map_or(v, |p| p.direction(v))));
            if mirrored { n.swap(1, 2); }
            let [a, b, c] = t.1.map(|i| at[i as usize]);
            let flat = (b - a).cross(c - a).normalized().unwrap_or(Vec3::ZERO);
            n.map(|v| v.normalized().unwrap_or(flat))
        };
        let skins = spread(faces.len(), 64, |f| {
            let (face, tris) = (&faces[f], ranges[f].clone());
            let mine = &list[tris.clone()];
            let mut s = Skin { id: face.id, sits: face.sits, hollow: false, thread: face.thread.clone(), tris, sag: 0.0, out: vec![], edges: vec![], bounds: Aabb3::EMPTY, area: 0.0, mid: Vec3::ZERO };
            let (mut turned, mut worst) = (0.0, 0f64);
            for t in mine {
                let [a, b, c] = t.1.map(|i| at[i as usize]);
                let n = (b - a).cross(c - a);
                for p in [a, b, c] { s.bounds = s.bounds.include(p); worst = worst.max(s.sits.off(p).abs()); }
                s.area += 0.5 * n.norm();
                s.mid += (a + b + c) * (n.norm() / 6.0);
                turned += n.dot(s.sits.away((a + b + c) / 3.0));
                for (p, q) in [(a, b), (b, c), (c, a)] { s.sag = s.sag.max(s.sits.off(p.lerp(q, 0.5)).abs()); }
            }
            s.mid = if s.area > 0.0 { s.mid / s.area } else if s.bounds.is_empty() { Vec3::ZERO } else { s.bounds.center() };
            // what it is said to be has to fit what it looks like
            if s.sits.known() && worst > 1e-4 * size { s.sits = Sits::Other; s.sag = -1.0; }
            s.hollow = turned < 0.0;
            if let (Sits::Plane { o, n }, true) = (s.sits, s.hollow) { s.sits = Sits::Plane { o, n: -n }; s.hollow = false; }
            if !s.sits.known() {
                let lied = s.sag < 0.0;
                s.out = mine.iter().map(corner).collect();
                s.sag = mine.iter().zip(&s.out).map(|(t, n)| { let p = t.1.map(|i| at[i as usize]); (0..3).map(|i| { let j = (i + 1) % 3; ((n[i] - n[j]).dot(p[i] - p[j]) / 8.0).abs() }).fold(0.0, f64::max) }).fold(0.0, f64::max);
                return (s, lied);
            }
            (s, false)
        });
        if skins.iter().any(|s| s.1) { faults.push(say!("{name} has a face that is not what it is said to be. It is drawn as its triangles show it.")); }
        let mut faces: Vec<Skin> = skins.into_iter().map(|s| s.0).collect();

        // who is beside whom
        let mut tri: Vec<Tri> = list.iter().map(|t| Tri { p: t.1, face: t.0, next: [NONE; 3], rim: [NONE; 3], edge: [NONE; 3] }).collect();
        let mut sides: Vec<(u64, u32)> = tri.iter().enumerate().flat_map(|(i, t)| (0..3).map(move |k| (pair(t.p[k], t.p[(k + 1) % 3]), (i * 3 + k) as u32))).collect();
        sides.sort_unstable();
        let mut open = tri.is_empty();
        let mut i = 0;
        while i < sides.len() {
            let mut j = i + 1;
            while j < sides.len() && sides[j].0 == sides[i].0 { j += 1; }
            match j - i {
                1 => open = true,
                2 => { let (a, b) = (sides[i].1, sides[i + 1].1); tri[a as usize / 3].next[a as usize % 3] = b / 3; tri[b as usize / 3].next[b as usize % 3] = a / 3; }
                // more than two meet where bodies only touch in a line: those of one face, or of two that go around differently, belong together
                _ => {
                    let mut left: Vec<u32> = sides[i..j].iter().map(|s| s.1).collect();
                    while let Some(a) = left.pop() {
                        let (t, k) = (a as usize / 3, a as usize % 3);
                        let fits = |b: &u32| tri[*b as usize / 3].p[*b as usize % 3] != tri[t].p[k];
                        let Some(n) = left.iter().position(|b| fits(b) && tri[*b as usize / 3].face == tri[t].face).or_else(|| left.iter().position(fits)) else { open = true; continue };
                        let b = left.swap_remove(n);
                        tri[t].next[k] = b / 3;
                        tri[b as usize / 3].next[b as usize % 3] = a / 3;
                    }
                }
            }
            i = j;
        }

        let (fits, fine) = (1e-6 * size + 1e-6, 2e-5 * size);
        let out_of = |code: u32, p: u32| -> Vec3 { let (t, f) = (&tri[code as usize / 3], tri[code as usize / 3].face as usize); let n = &faces[f].out[code as usize / 3 - faces[f].tris.start]; (0..3).find(|k| t.p[*k] == p).map_or(Vec3::ZERO, |k| n[k]) };
        let made = spread(b.edges.len(), 64, |e| {
            let e = &b.edges[e];
            let pts: Vec<Vec3> = e.pts.iter().map(|p| put(*p)).collect();
            if pts.len() < 2 || pts.iter().any(|p| !good(*p)) { return None; }
            let f = e.faces.map(|f| if f < faces.len() { f as u32 } else { NONE });
            let on = f.map(|f| faces.get(f as usize).map_or(Sits::Other, |f| f.sits));
            let curve = match (e.curve, place) {
                (Curve::Circle { o, axis, r }, Some(t)) => Curve::Circle { o: t.point(o), axis: t.direction(axis), r: r * t.scale() },
                (Curve::Ellipse { o, p, q }, Some(t)) => Curve::Ellipse { o: t.point(o), p: t.vector(p), q: t.vector(q) },
                (c, _) => c,
            };
            let (space, curve) = Space::of(&pts, curve, on, fits, fine)?;
            let no: Vec<Option<u32>> = pts.iter().map(|p| weld.find(*p)).collect();
            // the sides of triangles along it, for both faces
            let (mut beside, mut most) = ([vec![NONE; pts.len() - 1], vec![NONE; pts.len() - 1]], 0);
            for (i, w) in no.windows(2).enumerate() {
                let (Some(a), Some(b)) = (w[0], w[1]) else { continue };
                let key = pair(a, b);
                let from = sides.partition_point(|s| s.0 < key);
                let here = sides[from..].iter().take_while(|s| s.0 == key).map(|s| s.1);
                most = most.max(here.clone().count());
                for code in here {
                    let g = tri[code as usize / 3].face;
                    let k = if g == f[0] && beside[0][i] == NONE { 0 } else if g == f[1] && beside[1][i] == NONE { 1 } else { continue };
                    beside[k][i] = code;
                }
            }
            let side = [0, 1].map(|k| beside[k].iter().enumerate().find(|(_, c)| **c != NONE).map_or(0.0, |(i, c)| if Some(tri[*c as usize / 3].p[*c as usize % 3]) == no[i] { 1.0 } else { -1.0 }));
            let rim = f[0] == f[1] && e.bend != Bend::Seam && most <= 1;
            let out = [0, 1].map(|k| {
                if on[k].known() || f[k] == NONE { return None; }
                let known = beside[k].iter().position(|c| *c != NONE)?;
                let at: Vec<Vec3> = (0..pts.len()).map(|i| {
                    let j = if i < beside[k].len() && beside[k][i] != NONE { i } else if i > 0 && beside[k][i - 1] != NONE { i - 1 } else { known };
                    let c = beside[k][j];
                    no[i].map(|p| out_of(c, p)).filter(|n| *n != Vec3::ZERO).unwrap_or_else(|| out_of(c, tri[c as usize / 3].p[c as usize % 3]))
                }).collect();
                let far = beside[k].iter().map(|c| { let c = if *c == NONE { beside[k][known] } else { *c }; out_of(c, tri[c as usize / 3].p[(c as usize + 2 - c as usize / 3 * 3) % 3]) }).collect();
                Some((at, far))
            });
            // round borders of flat faces
            let mut rims = vec![];
            if let Curve::Circle { o, r, .. } = curve {
                for k in 0..2 { if on[k].is_plane() {
                    let n = faces[f[k] as usize].normal(o);
                    let (m, d) = (space.at(0.5), space.speed(0.5));
                    let inside = n.cross(d).dot(o - m) * side[k] > 0.0;
                    let codes: Vec<u32> = beside[k].iter().copied().filter(|c| *c != NONE).collect();
                    if side[k] != 0.0 && !codes.is_empty() { rims.push((Rim { o, r, inside }, codes)); }
                } }
            }
            let bounds = Aabb3::from_points(pts.iter().copied());
            let mid = match curve { Curve::Circle { o, .. } | Curve::Ellipse { o, .. } if space.is_closed() => o, _ => space.at(0.5) };
            let along: Vec<u32> = beside.into_iter().flatten().filter(|c| *c != NONE).collect();
            Some((Line { id: e.id, curve, space, faces: f, bend: e.bend, rim, side, out, bounds, mid }, rims, along))
        });
        let broken = made.iter().filter(|m| m.is_none()).count();
        if broken > 0 { faults.push(say!("{name} has {n} broken edge. It is left out.|{name} has {n} broken edges. They are left out.", n = broken)); }
        // the numbers of the edges stay those of the body, so that a broken one leaves a gap
        let (mut edges, mut rims) = (Vec::with_capacity(made.len()), vec![]);
        for (i, m) in made.into_iter().enumerate() {
            let Some((l, r, along)) = m else {
                edges.push(Line { id: b.edges[i].id, curve: Curve::Other, space: Space::Line { a: Vec3::ZERO, b: Vec3::ZERO }, faces: [NONE; 2], bend: Bend::Seam, rim: false, side: [0.0; 2], out: [None, None], bounds: Aabb3::EMPTY, mid: Vec3::ZERO });
                continue;
            };
            for c in along { tri[c as usize / 3].edge[c as usize % 3] = i as u32; }
            for (r, codes) in r { for c in codes { tri[c as usize / 3].rim[c as usize % 3] = rims.len() as u32; } rims.push(r); }
            for (k, f) in l.faces.iter().enumerate() { if (*f as usize) < faces.len() && (k == 0 || l.faces[0] != *f) { faces[*f as usize].edges.push(i as u32); } }
            edges.push(l);
        }
        Solid { id: b.id, part: b.part, piece: b.piece, name: b.name.clone(), material: b.material.clone(), mass: b.mass.filter(|m| m.is_finite()), cut: b.cut.clone().filter(|c| c.0.is_finite()), whole: b.whole, axis: None, at: weld.at, tri, rims, faces, edges, bounds, open }
    }
}

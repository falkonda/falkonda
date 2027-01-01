//! The other hand of a part. Most parts are their own mirror image: turned the right way they are what stands in the mirror, and nobody
//! has to make a second one. That is found out here from the shape itself. A part of which that is not true is mirrored for real.
use crate::store::Mix;
use crate::{Fine, Seen, Solid};
use app_doc::names::Face;
use kern_math::{Transform, Vec3};
use kern_occt::Occt;
use kern_script::kernel::{Cancel, Ctx, EdgeKind, FaceKind, KResult, Kernel};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// A body that is looked at, with how it is seen on the stage, and what must be alike besides the shape: a number for its material and
/// colour, and one for each of its faces that looks different.
pub struct Look<'a> { pub solid: &'a Solid, pub seen: &'a Seen, pub fine: Fine, pub all: u64, pub faces: &'a dyn Fn(usize) -> u64 }

/// A thing on the part that has to be found again on the other side.
struct Mark { p: Vec3, /** Its direction, whichever way round. */ d: Option<Vec3>, /** Things with other numbers can not stand for each other. */ kind: (u64, u64, u64), len: f64, /** So exactly is its place known. */ off: f64 }

fn nearly(v: f64) -> u64 { (v.abs() * 200.0).round() as u64 }
/// The way along a line that is made of short ones: its middle by length, and how long it is.
fn middle(pts: &[Vec3]) -> Option<Vec3> {
    let (mut m, mut l) = (Vec3::ZERO, 0.0);
    for w in pts.windows(2) { let k = w[0].dist(w[1]); m += (w[0] + w[1]) * (k / 2.0); l += k; }
    (l > 0.0).then(|| m / l)
}

fn marks(l: &[Look<'_>]) -> Option<(Vec<Mark>, Vec3, f64, Vec<Vec3>)> {
    let (mut out, mut mid, mut all, mut size, mut axes) = (vec![], Vec3::ZERO, 0.0, 0.0f64, vec![]);
    for b in l {
        let (body, m) = (&b.solid.body, b.solid.body.mass().ok()?);
        let w = if body.sheet { m.area } else { m.volume };
        (mid, all) = (mid + m.center * w, all + w);
        let s = body.reach().size();
        size = size.max(s.norm());
        let faces = body.faces().ok()?;
        // what a face is, with nothing that depends on how it lies
        let of = |i: usize| -> u64 {
            let (k, a, c) = match faces[i].kind { FaceKind::Flat { .. } => (1, 0.0, 0.0), FaceKind::Cylinder { r, .. } => (2, r, 0.0), FaceKind::Cone { half_angle, .. } => (3, half_angle * 10.0, 0.0), FaceKind::Sphere { r } => (4, r, 0.0), FaceKind::Torus { major, minor } => (5, major, minor), FaceKind::Other => (6, 0.0, 0.0) };
            [nearly(a), nearly(c), u64::from(faces[i].convex.unwrap_or(false)), (b.faces)(i), b.all].into_iter().fold(k, |h: u64, v| (h.rotate_left(7) ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15))
        };
        let kinds: Vec<u64> = (0..faces.len()).map(of).collect();
        for f in faces { match f.kind { FaceKind::Cylinder { axis, .. } | FaceKind::Cone { axis, .. } if axes.len() < 6 && !axes.iter().any(|a: &Vec3| a.cross(axis).norm() < 1e-6) => axes.push(axis), _ => {} } }
        for (i, e) in body.edges().ok()?.iter().enumerate() {
            // where a round face closes there is no edge to see
            if e.faces[0] == e.faces[1] { continue; }
            let (a, c) = (kinds[e.faces[0]], kinds[e.faces[1]]);
            let bend = e.bend as u64;
            let (p, d, k, off) = match e.kind {
                EdgeKind::Line { dir } => (e.mid, Some(dir), 1, 0.0),
                EdgeKind::Circle { axis, r, .. } => (e.mid, Some(axis), 2 + nearly(r), 0.0),
                // where it begins is chance, so the middle of it is told by all of it
                EdgeKind::Other => (middle(&b.seen.mesh.edges.get(i)?.pts)?, None, 0, 4.0 * b.fine.chord),
            };
            out.push(Mark { p, d, kind: (a.min(c), a.max(c), k * 4 + bend), len: e.len, off });
        }
        // a face without any edge, such as a ball
        for (i, f) in faces.iter().enumerate() { if !body.edges().ok()?.iter().any(|e| e.faces[0] != e.faces[1] && e.faces.contains(&i)) { out.push(Mark { p: f.mid, d: None, kind: (kinds[i], kinds[i], 3), len: f.area, off: 0.0 }); } }
    }
    (all > 0.0).then(|| (out, mid / all, size, axes))
}

/// Finds each mark on the other side.
struct Net<'a> { all: &'a [Mark], cell: f64, tol: f64, by: HashMap<(i64, i64, i64), Vec<usize>> }
impl<'a> Net<'a> {
    fn new(all: &'a [Mark], size: f64) -> Self {
        let tol = 1e-5 * size.max(1.0);
        let cell = all.iter().fold(tol, |m, a| m.max(a.off)) * 4.0;
        let mut n = Self { all, cell, tol, by: HashMap::new() };
        for (i, m) in all.iter().enumerate() { n.by.entry(n.at(m.p)).or_default().push(i); }
        n
    }
    fn at(&self, p: Vec3) -> (i64, i64, i64) { let f = |v: f64| (v / self.cell).floor() as i64; (f(p.x), f(p.y), f(p.z)) }
    fn holds(&self, t: &Transform) -> bool {
        self.all.iter().all(|m| {
            let (p, d) = (t.point(m.p), m.d.map(|d| t.direction(d)));
            let (x, y, z) = self.at(p);
            (-1..=1).flat_map(|i| (-1..=1).flat_map(move |j| (-1..=1).map(move |k| (x + i, y + j, z + k)))).filter_map(|c| self.by.get(&c)).flatten().any(|i| {
                let o = &self.all[*i];
                o.kind == m.kind && (o.len - m.len).abs() <= self.tol * 10.0 + 1e-6 * m.len + m.off && o.p.dist(p) <= self.tol + m.off && match (d, o.d) { (Some(a), Some(b)) => a.cross(b).norm() < 1e-5, _ => true }
            })
        })
    }
}

/// Points on surfaces and lines that no few numbers describe, such as a cut thread. Their middles can be right where they are not: a
/// right-hand thread and a left-hand one have the same.
struct Free { pts: Vec<Vec3>, tri: Vec<[Vec3; 3]>, off: f64 }
impl Free {
    fn new(l: &[Look<'_>]) -> Self {
        let mut f = Self { pts: vec![], tri: vec![], off: 0.0 };
        for b in l {
            let Ok(faces) = b.solid.body.faces() else { continue };
            f.off = f.off.max(4.0 * b.fine.chord);
            for (i, _) in faces.iter().enumerate().filter(|q| q.1.kind == FaceKind::Other) { f.tri.extend(b.seen.mesh.triangles_of(i as u32)); }
        }
        let step = f.tri.len().div_ceil(240).max(1);
        f.pts = f.tri.iter().step_by(step).map(|t| (t[0] + t[1] + t[2]) / 3.0).collect();
        f
    }
    fn holds(&self, t: &Transform) -> bool { self.pts.par_iter().all(|p| { let p = t.point(*p); self.tri.iter().any(|q| from_triangle(p, q) <= self.off) }) }
}
/// How far a point is from a triangle.
fn from_triangle(p: Vec3, [a, b, c]: &[Vec3; 3]) -> f64 {
    let n = (*b - *a).cross(*c - *a);
    if let Some(u) = n.normalized() && [(a, b), (b, c), (c, a)].iter().all(|(x, y)| (**y - **x).cross(p - **x).dot(n) >= 0.0) { return (p - *a).dot(u).abs(); }
    [(a, b), (b, c), (c, a)].iter().map(|(x, y)| { let d = **y - **x; let k = ((p - **x).dot(d) / d.dot(d).max(1e-30)).clamp(0.0, 1.0); p.dist(**x + d * k) }).fold(f64::INFINITY, f64::min)
}

/// The mirror in which these bodies together look as they are, or nothing if there is none.
pub fn even(l: &[Look<'_>]) -> Option<Transform> {
    let (marks, c, size, axes) = marks(l)?;
    if marks.is_empty() { return None; }
    let net = Net::new(&marks, size);
    let free = Free::new(l);
    let holds = |t: &Transform| net.holds(t) && free.holds(t);
    let mut tried: Vec<Vec3> = vec![];
    let mut test = |n: Vec3| -> Option<Transform> {
        let n = n.normalized()?;
        if tried.len() > 400 || tried.iter().any(|t| t.cross(n).norm() < 1e-7) { return None; }
        tried.push(n);
        Transform::mirror(c, n).filter(&holds)
    };
    // left to right first, as the part was drawn
    for n in [Vec3::X, Vec3::Y, Vec3::Z] { if let Some(t) = test(n) { return Some(t); } }
    for a in &axes { for n in [a.any_perp().unwrap_or(Vec3::X), *a] { if let Some(t) = test(n) { return Some(t); } } }
    // Whatever the mirror is, it goes through the middle and brings each mark to one like it. The rarest kind leaves the fewest ways.
    let mut kinds: BTreeMap<(u64, u64, u64, u64), Vec<&Mark>> = BTreeMap::new();
    for m in &marks { if m.p.dist(c) > net.tol * 100.0 { kinds.entry((m.kind.0, m.kind.1, m.kind.2, nearly(m.len) / 4)).or_default().push(m); } }
    let mut kinds: Vec<Vec<&Mark>> = kinds.into_values().collect();
    kinds.sort_by_key(Vec::len);
    let first = kinds.first()?[0];
    let others = |m: &Mark| -> Vec<Vec3> { marks.iter().filter(|o| o.kind == m.kind && (o.len - m.len).abs() < 1e-3 * m.len.max(1.0) && (o.p.dist(c) - m.p.dist(c)).abs() < net.tol * 10.0 + m.off && o.p.dist(m.p) > net.tol * 100.0).map(|o| o.p - m.p).collect() };
    for n in others(first) { if let Some(t) = test(n) { return Some(t); } }
    // or it lies in the mirror itself, and then another one tells
    if let Some(second) = kinds.iter().flatten().find(|m| (m.p - c).cross(first.p - c).norm() > net.tol * 100.0 * size) {
        if let Some(t) = test((second.p - c).cross(first.p - c)) { return Some(t); }
        for n in others(second) { if let Some(t) = test(n) { return Some(t); } }
    }
    // through a point instead of a plane, as a letter S on both sides
    let t = Transform::mirror(c, Vec3::X)?.then(&Transform::mirror(c, Vec3::Y)?).then(&Transform::mirror(c, Vec3::Z)?);
    holds(&t).then_some(t)
}

/// The same bodies as the mirror shows them. Faces keep their names.
pub fn mirrored(l: &[Solid], t: &Transform) -> KResult<Vec<Solid>> {
    l.par_iter().map(|s| {
        let mut tags: Vec<u32> = s.body.face_tags.iter().chain(&s.body.edge_tags).flatten().copied().collect();
        tags.sort_unstable();
        tags.dedup();
        let body = Occt.transform(&Ctx::new(0, Cancel::default()), &s.body, t, &tags.into_iter().map(|x| (x, x)).collect::<Vec<_>>())?;
        let near = |f: &Face| Face { near: crate::place::pos(t.point(Vec3::new(f.near[0], f.near[1], f.near[2]))), ..*f };
        let key = Mix::new("mirror").key(s.key).vec(t.point(Vec3::ZERO)).vec(t.vector(Vec3::X)).vec(t.vector(Vec3::Y)).vec(t.vector(Vec3::Z)).done();
        Ok(Solid { id: s.id, body, key, faces: Arc::new(s.faces.iter().map(near).collect()) })
    }).collect()
}

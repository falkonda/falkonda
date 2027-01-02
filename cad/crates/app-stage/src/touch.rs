//! Whether two solids run into each other, how deep, and how far apart they are if they do not.
//!
//! It looks at the triangles, but it knows the true surface behind them: a shaft of 10 mm in a hole of 10 mm touches and does not collide,
//! although the corners of its triangles cut into those of the hole.
use crate::mesh::{Bough, Mesh, Ray};
use kern_math::{Point3, Transform, Vec3};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Less than this is contact, not a collision, in mm.
pub const SLACK: f64 = 0.02;

/// The true surface of a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Under { Flat, Cylinder { o: Point3, axis: Vec3, r: f64 }, Cone { tip: Point3, axis: Vec3, half: f64 }, Ball { o: Point3, r: f64 }, Ring { o: Point3, axis: Vec3, major: f64, minor: f64 }, /** Only its triangles are known. */ Free }

impl Under {
    /// How far a point is from the surface, above zero on the side away from its axis, and the direction there.
    fn off(&self, p: Point3) -> Option<(f64, Vec3)> {
        let round = |o: Point3, axis: Vec3| { let v = p - o; let h = v.dot(axis); let q = v - axis * h; q.normalized().map(|d| (q.norm(), h, d)) };
        match *self {
            Self::Flat | Self::Free => None,
            Self::Cylinder { o, axis, r } => round(o, axis).map(|(q, _, d)| (q - r, d)),
            Self::Cone { tip, axis, half } => round(tip, axis).map(|(q, h, d)| { let (s, c) = half.sin_cos(); (q * c - h * s, d * c - axis * s) }),
            Self::Ball { o, r } => { let v = p - o; v.normalized().map(|d| (v.norm() - r, d)) }
            Self::Ring { o, axis, major, minor } => round(o, axis).and_then(|(q, h, d)| { let v = d * (q - major) + axis * h; v.normalized().map(|n| (v.norm() - minor, n)) }),
        }
    }
}

/// A solid that can be asked whether another one runs into it.
#[derive(Clone, Debug)]
pub struct Skin { pub mesh: Arc<Mesh>, /** For every face what lies under it, and whether it is hollow like the wall of a hole. */ pub under: Arc<Vec<(Under, bool)>>, /** How far its triangles are from the true surface at most. */ pub chord: f64 }

/// Two solids that run into each other: how deep, where, and which faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch { pub depth: f64, pub at: Point3, pub faces: [u32; 2] }

/// The shortest way between two solids.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap { pub mm: f64, pub from: Point3, pub to: Point3 }

/// A box with its middle and half its size.
#[derive(Clone, Copy)]
struct Room { c: Vec3, h: Vec3 }
fn room(b: &Bough) -> Room { let (lo, hi) = (Vec3::new(b.lo[0] as f64, b.lo[1] as f64, b.lo[2] as f64), Vec3::new(b.hi[0] as f64, b.hi[1] as f64, b.hi[2] as f64)); Room { c: (lo + hi) * 0.5, h: (hi - lo) * 0.5 } }
impl Room {
    fn moved(&self, t: &Transform) -> Self {
        let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|v| t.vector(v));
        let (a, h) = (|v: Vec3| Vec3::new(v.x.abs(), v.y.abs(), v.z.abs()), self.h);
        Self { c: t.point(self.c), h: a(x) * h.x + a(y) * h.y + a(z) * h.z }
    }
    /// How far two boxes are apart, 0 if they meet.
    fn apart(&self, o: &Self) -> f64 { let d = self.c - o.c; let g = |d: f64, a: f64, b: f64| (d.abs() - a - b).max(0.0); Vec3::new(g(d.x, self.h.x, o.h.x), g(d.y, self.h.y, o.h.y), g(d.z, self.h.z, o.h.z)).norm() }
    fn from(&self, p: Point3) -> f64 { self.apart(&Room { c: p, h: Vec3::ZERO }) }
    fn size(&self) -> f64 { self.h.x + self.h.y + self.h.z }
}

type Tri = [Point3; 3];
fn tri(m: &Mesh, t: u32) -> Tri { m.tri[t as usize].map(|i| m.at(i)) }

/// The place of a triangle that is nearest to a point, and whether it lies inside and not on its rim.
fn nearest_on([a, b, c]: Tri, p: Point3) -> (Point3, bool) {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 { return (a, false); }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 { return (b, false); }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { return (a + ab * (d1 / (d1 - d3).max(1e-300)), false); }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 { return (c, false); }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { return (a + ac * (d2 / (d2 - d6).max(1e-300)), false); }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 { return (b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-300)), false); }
    let k = 1.0 / (va + vb + vc);
    (a + ab * (vb * k) + ac * (vc * k), true)
}

/// The nearest places of two straight pieces.
fn between(p: [Point3; 2], q: [Point3; 2]) -> (Point3, Point3) {
    let (d1, d2, r) = (p[1] - p[0], q[1] - q[0], p[0] - q[0]);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let (c, b) = (d1.dot(r), d1.dot(d2));
    let den = a * e - b * b;
    let mut s = if den > 1e-12 * a * e { ((b * f - c * e) / den).clamp(0.0, 1.0) } else { 0.0 };
    let mut t = if e > 0.0 { (b * s + f) / e } else { 0.0 };
    if t < 0.0 { t = 0.0; s = if a > 0.0 { (-c / a).clamp(0.0, 1.0) } else { 0.0 }; } else if t > 1.0 { t = 1.0; s = if a > 0.0 { ((b - c) / a).clamp(0.0, 1.0) } else { 0.0 }; }
    (p[0] + d1 * s, q[0] + d2 * t)
}

/// Where a straight piece goes through a triangle, from 0 at its beginning to 1 at its end.
fn through(p: Point3, d: Vec3, [a, b, c]: Tri) -> Option<f64> {
    let (e1, e2) = (b - a, c - a);
    let h = d.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-14 { return None; }
    let s = p - a;
    let u = s.dot(h) / det;
    let q = s.cross(e1);
    let v = d.dot(q) / det;
    if u < -1e-9 || v < -1e-9 || u + v > 1.0 + 1e-9 { return None; }
    let t = e2.dot(q) / det;
    (0.0..=1.0).contains(&t).then_some(t)
}

/// A place where two triangles go through each other.
fn crossing(p: Tri, q: Tri) -> Option<Point3> {
    let one = |a: Tri, b: Tri| (0..3).find_map(|k| { let d = a[(k + 1) % 3] - a[k]; through(a[k], d, b).map(|t| a[k] + d * t) });
    one(p, q).or_else(|| one(q, p))
}
/// Closer than this is no difference for the shortest way between two solids, in mm.
const SAME: f64 = 1e-5;

impl Skin {
    fn free(&self, face: u32) -> bool { self.under.get(face as usize).is_none_or(|u| u.0 == Under::Free) }
    /// How far a triangle may be from the surface it stands for, where nothing better is known: as far as the directions at its corners say
    /// that the surface bulges between them. The mesher does not always keep to what it was asked for, above all on twisted walls.
    fn wrong(&self, t: u32) -> f64 {
        let c = self.mesh.tri[t as usize].map(|i| { let n = self.mesh.v[i as usize]; (self.mesh.at(i), Vec3::new(n[3] as f64, n[4] as f64, n[5] as f64)) });
        let bulge = (0..3).map(|k| { let ((p, m), (q, n)) = (c[k], c[(k + 1) % 3]); (q - p).dot(n - m).abs() / 8.0 }).fold(0.0, f64::max);
        self.chord.max(bulge * 4.0 / 3.0)
    }

    /// Pairs of triangles whose boxes meet. `t` brings `o` to where this one is.
    fn pairs(&self, o: &Self, t: &Transform) -> Vec<(u32, u32)> {
        let (a, b) = (&self.mesh, &o.mesh);
        let mut out = vec![];
        if a.tree.is_empty() || b.tree.is_empty() { return out; }
        let mut open = vec![(0u32, 0u32)];
        while let Some((i, j)) = open.pop() {
            let (x, y) = (&a.tree[i as usize], &b.tree[j as usize]);
            let (r, s) = (room(x), room(y).moved(t));
            if r.apart(&s) > 1e-6 { continue; }
            match (x.n, y.n) {
                (0, 0) => if r.size() > s.size() { open.extend([(x.at, j), (x.at + 1, j)]); } else { open.extend([(i, y.at), (i, y.at + 1)]); },
                (0, _) => open.extend([(x.at, j), (x.at + 1, j)]),
                (_, 0) => open.extend([(i, y.at), (i, y.at + 1)]),
                _ => for p in &a.order[x.at as usize..(x.at + x.n) as usize] { out.extend(b.order[y.at as usize..(y.at + y.n) as usize].iter().map(|q| (*p, *q))); },
            }
        }
        out
    }

    /// The nearest place of its triangles: how far, which triangle, where, and whether that is inside of the triangle.
    fn near(&self, p: Point3) -> Option<(f64, u32, Point3, bool)> {
        let m = &self.mesh;
        if m.tree.is_empty() { return None; }
        let mut best: Option<(f64, u32, Point3, bool)> = None;
        let mut open = vec![(room(&m.tree[0]).from(p), 0u32)];
        while let Some((d, i)) = open.pop() {
            if best.is_some_and(|b| d >= b.0) { continue; }
            let b = &m.tree[i as usize];
            if b.n == 0 {
                let mut kids = [b.at, b.at + 1].map(|k| (room(&m.tree[k as usize]).from(p), k));
                if kids[0].0 < kids[1].0 { kids.swap(0, 1); }
                open.extend(kids);
                continue;
            }
            for t in &m.order[b.at as usize..(b.at + b.n) as usize] {
                let (q, inner) = nearest_on(tri(m, *t), p);
                let d = (p - q).norm();
                if best.is_none_or(|b| d < b.0 - 1e-9 || (d < b.0 + 1e-9 && inner && !b.3)) { best = Some((d, *t, q, inner)); }
            }
        }
        best
    }

    /// Whether a point lies in the material. Three looks in odd directions, because one alone may graze an edge.
    pub fn inside(&self, p: Point3) -> bool {
        [Vec3::new(0.5377, 0.2931, 0.7906), Vec3::new(-0.6172, 0.7411, -0.2643), Vec3::new(0.1289, -0.8537, 0.5046)].into_iter()
            .filter(|d| self.mesh.ray(Ray { o: p, d: *d }, None).is_some_and(|h| h.normal.dot(*d) > 0.0)).count() >= 2
    }

    /// What of its surface is nearer to a point than `most`, the nearest first: how far, below zero inside of the material, the way out, and
    /// the face. In a corner that is one for each wall. A shape without an inside, a `sheet`, is never below zero.
    pub fn walls(&self, p: Point3, most: f64, sheet: bool, out: &mut Vec<(f64, Vec3, u32)>) {
        let (m, from) = (&self.mesh, out.len());
        if m.tree.is_empty() { return; }
        let mut best: Option<(f64, u32, Point3, bool)> = None;
        let mut open = vec![0u32];
        while let Some(i) = open.pop() {
            let b = &m.tree[i as usize];
            if room(b).from(p) > most { continue; }
            if b.n == 0 { open.extend([b.at, b.at + 1]); continue; }
            for t in &m.order[b.at as usize..(b.at + b.n) as usize] {
                let c = tri(m, *t);
                let (q, inner) = nearest_on(c, p);
                let d = (p - q).norm();
                if d > most { continue; }
                if best.is_none_or(|b| d < b.0 - 1e-9 || (d < b.0 + 1e-9 && inner && !b.3)) { best = Some((d, *t, q, inner)); }
                // seen straight from the front
                if inner && d > 1e-9 && let Some(n) = (c[1] - c[0]).cross(c[2] - c[0]).normalized() && n.dot(p - q) > 0.0 {
                    match out[from..].iter_mut().find(|o| o.1.dot(n) > 0.8) { Some(o) => if d < o.0 { *o = (d, n, m.face_of(*t as usize)); }, None => out.push((d, n, m.face_of(*t as usize))) }
                }
            }
        }
        let Some((d, t, q, inner)) = best else { return };
        let [a, b, c] = tri(m, t);
        let up = (b - a).cross(c - a).normalized().unwrap_or(Vec3::Z);
        let to = (p - q).normalized().filter(|_| d > 1e-9);
        let inside = !sheet && match to { None => false, Some(to) if inner => to.dot(up) < 0.0, Some(_) => self.inside(p) };
        let f = m.face_of(t as usize);
        // deep in the material only the way out counts
        if inside { out.truncate(from); out.push((-d, -to.unwrap_or(-up), f)); return; }
        let n = to.unwrap_or(up);
        out.retain({ let mut i = 0; move |o| { i += 1; i <= from || o.1.dot(n) <= 0.8 } });
        out.insert(from, (d, n, f));
    }
    /// The nearest of [`Skin::walls`].
    pub fn away(&self, p: Point3, most: f64, sheet: bool) -> Option<(f64, Vec3, u32)> { let mut v = vec![]; self.walls(p, most, sheet, &mut v); v.first().copied() }
    /// The box around it.
    pub fn bounds(&self) -> kern_math::Aabb3 { self.mesh.bounds }

    /// Every curved face that comes nearer to a point than `most`.
    fn round_by(&self, p: Point3, most: f64) -> Vec<u32> {
        let (m, mut out) = (&self.mesh, vec![]);
        let mut open = if m.tree.is_empty() { vec![] } else { vec![0u32] };
        while let Some(i) = open.pop() {
            let b = &m.tree[i as usize];
            if room(b).from(p) > most { continue; }
            if b.n == 0 { open.extend([b.at, b.at + 1]); continue; }
            for t in &m.order[b.at as usize..(b.at + b.n) as usize] {
                let f = m.face_of(*t as usize);
                if !out.contains(&f) && self.under.get(f as usize).is_some_and(|u| !matches!(u.0, Under::Flat | Under::Free)) && (nearest_on(tri(m, *t), p).0 - p).norm() <= most { out.push(f); }
            }
        }
        out
    }

    /// How deep a point of another solid lies in this one, and in which face. The other one's own error comes on top of the slack.
    fn deep(&self, p: Point3, more: f64) -> Option<(f64, u32)> {
        let (d, t, q, inner) = self.near(p)?;
        let f = self.mesh.face_of(t as usize);
        let [a, b, c] = tri(&self.mesh, t);
        let within = if inner && d > 1e-9 { (p - q).dot((b - a).cross(c - a)) < 0.0 } else { self.inside(p) };
        let mut best = (if within { d } else { -d }, f);
        // near a curved face its triangles do not count, but what they stand for. Seen from the material the wall of a hole is the other way round
        let near = |f: u32| self.under.get(f as usize).and_then(|(u, hollow)| u.off(p).map(|(off, _)| (if *hollow { off } else { -off }, f))).filter(|(o, _)| (o.abs() - d).abs() < 3.0 * self.chord + 1e-6);
        if let Some(b) = near(f) { best = b; }
        for b in self.round_by(p, d + 2.0 * self.chord).into_iter().filter_map(near) { if b.0 < best.0 { best = b; } }
        let free = self.free(best.1);
        Some((best.0 - more - if free { self.wrong(t) } else { 0.0 }, best.1))
    }
    /// A point of one of its triangles brought onto the true surface, and by how much it may still be wrong.
    fn true_point(&self, p: Point3, face: u32, t: u32) -> (Point3, f64) {
        let free = if self.free(face) { self.wrong(t) } else { 0.0 };
        // where a flat face ends at a round one, its rim is an arc too
        let round = |f: u32| self.under.get(f as usize).and_then(|u| u.0.off(p)).filter(|(off, _)| off.abs() < 1.5 * self.chord + 1e-6);
        match round(face).or_else(|| self.round_by(p, 1e-6 + 0.1 * self.chord).into_iter().find_map(round)) { Some((off, n)) => (p - n * off, 0.0), None => (p, free) }
    }

    /// Whether two solids run into each other deeper than [`SLACK`]. `t` brings `o` to where this one is; the answer is seen from this one.
    /// With `first` it stops at the first place, which is enough to know that they do.
    pub fn touch(&self, o: &Self, t: &Transform, first: bool) -> Option<Touch> { self.touch_until(o, t, |_| first) }
    /// The same, but it stops at the first place that is enough for whoever asks. If none is, the deepest comes back.
    pub fn touch_until(&self, o: &Self, t: &Transform, enough: impl Fn(&Touch) -> bool) -> Option<Touch> {
        let back = t.inverse();
        let pairs = self.pairs(o, t);
        let mut best: Option<Touch> = None;
        for (own, one, two, to, home) in [(true, self, o, &back, &Transform::IDENTITY), (false, o, self, t, t)] {
            // every edge of a triangle of `one`, and where it goes through triangles of `two`
            let mut cuts: BTreeMap<(u32, u32), (u32, Vec<f64>)> = BTreeMap::new();
            for (i, j) in &pairs {
                let (i, j) = if own { (*i, *j) } else { (*j, *i) };
                let (c, other) = (one.mesh.tri[i as usize], tri(&two.mesh, j));
                for k in 0..3 {
                    let (x, y) = (c[k], c[(k + 1) % 3]);
                    let (p, q) = (to.point(one.mesh.at(x)), to.point(one.mesh.at(y)));
                    if let Some(s) = through(p, q - p, other) { cuts.entry((x.min(y), x.max(y))).or_insert((i, vec![])).1.push(if x < y { s } else { 1.0 - s }); }
                }
            }
            let mut look = |p: Point3, face: u32, t: u32| -> bool {
                let (p, more) = one.true_point(p, face, t);
                if let Some((d, f)) = two.deep(to.point(p), more) && d > SLACK {
                    let new = Touch { depth: d, at: home.point(p), faces: if own { [face, f] } else { [f, face] } };
                    let over = enough(&new);
                    if over || best.is_none_or(|b| d > b.depth) { best = Some(new); }
                    return over;
                }
                false
            };
            for ((x, y), (t, mut s)) in cuts {
                let (p, q) = (one.mesh.at(x), one.mesh.at(y));
                s.extend([0.0, 1.0]);
                s.sort_by(f64::total_cmp);
                for w in s.windows(2) {
                    if (w[1] - w[0]) * (q - p).norm() < 1e-3 { continue; }
                    if look(p + (q - p) * ((w[0] + w[1]) / 2.0), one.mesh.face_of(t as usize), t) { return best; }
                }
            }
            // one may also lie in the other without their surfaces meeting: one corner of every face tells
            if !pairs.is_empty() || room_in(one, two, to) {
                let mut seen = vec![false; one.mesh.faces];
                for (i, c) in one.mesh.tri.iter().enumerate() {
                    let f = one.mesh.face_of(i);
                    if std::mem::replace(&mut seen[f as usize], true) { continue; }
                    let p = c.iter().fold(Vec3::ZERO, |s, i| s + one.mesh.at(*i)) * (1.0 / 3.0);
                    if !two.mesh.tree.is_empty() && room(&two.mesh.tree[0]).from(to.point(p)) > 0.0 { continue; }
                    if look(p, f, i as u32) { return best; }
                }
            }
        }
        if best.is_none() && !pairs.is_empty() {
            // two in the very same place only touch, everywhere: then the middle of the material tells
            let m = &self.mesh;
            let mut seen = vec![false; m.faces];
            for (i, c) in m.tri.iter().enumerate() {
                let f = m.face_of(i);
                if std::mem::replace(&mut seen[f as usize], true) { continue; }
                let [a, b, c] = c.map(|i| m.at(i));
                let (p, Some(n)) = ((a + b + c) * (1.0 / 3.0), (b - a).cross(c - a).normalized()) else { continue };
                let Some(h) = m.ray(Ray { o: p - n * 1e-3, d: -n }, None) else { continue };
                let mid = (p + h.p) * 0.5;
                let half = (p - h.p).norm() * 0.5;
                if let (Some((x, _)), Some((y, g))) = (self.deep(mid, 0.0), o.deep(back.point(mid), 0.0)) && x > SLACK && y > SLACK && best.is_none_or(|b| b.depth < y.min(half)) {
                    best = Some(Touch { depth: y.min(half), at: mid, faces: [f, g] });
                    if best.as_ref().is_some_and(&enough) { return best; }
                }
            }
        }
        best
    }

    /// The shortest way to another solid, seen from this one. Longer ones than `most` are not looked for.
    pub fn gap(&self, o: &Self, t: &Transform, most: f64) -> Option<Gap> {
        let (a, b) = (&self.mesh, &o.mesh);
        if a.tree.is_empty() || b.tree.is_empty() { return None; }
        let mut best = Gap { mm: most, from: Vec3::ZERO, to: Vec3::ZERO };
        let mut found = false;
        let far = |i: u32, j: u32| room(&a.tree[i as usize]).apart(&room(&b.tree[j as usize]).moved(t));
        let mut open = vec![(far(0, 0), 0u32, 0u32)];
        while let Some((d, i, j)) = open.pop() {
            // two that touch: nothing is nearer. Faces that lie on each other would have every piece of one looked at with every piece of the other
            if best.mm < SAME { break; }
            if d + SAME >= best.mm { continue; }
            let (x, y) = (&a.tree[i as usize], &b.tree[j as usize]);
            if x.n > 0 && y.n > 0 {
                for p in &a.order[x.at as usize..(x.at + x.n) as usize] {
                    let p = tri(a, *p);
                    for q in &b.order[y.at as usize..(y.at + y.n) as usize] {
                        let q = tri(b, *q).map(|c| t.point(c));
                        // where they run into each other there is nothing between them
                        if d == 0.0 && let Some(x) = crossing(p, q) { return Some(Gap { mm: 0.0, from: x, to: x }); }
                        let mut take = |x: Point3, y: Point3| { let d = (x - y).norm(); if d < best.mm { best = Gap { mm: d, from: x, to: y }; found = true; } };
                        for k in 0..3 {
                            take(p[k], nearest_on(q, p[k]).0);
                            take(nearest_on(p, q[k]).0, q[k]);
                            for l in 0..3 { let (x, y) = between([p[k], p[(k + 1) % 3]], [q[l], q[(l + 1) % 3]]); take(x, y); }
                        }
                    }
                }
                continue;
            }
            let first = y.n > 0 || (x.n == 0 && room(x).size() > room(y).size());
            let mut kids = if first { [(x.at, j), (x.at + 1, j)] } else { [(i, y.at), (i, y.at + 1)] }.map(|(i, j)| (far(i, j), i, j));
            if kids[0].0 < kids[1].0 { kids.swap(0, 1); }
            open.extend(kids);
        }
        found.then_some(best)
    }
}

/// Whether the boxes around two solids meet at all.
fn room_in(one: &Skin, two: &Skin, to: &Transform) -> bool { !one.mesh.tree.is_empty() && !two.mesh.tree.is_empty() && room(&one.mesh.tree[0]).moved(to).apart(&room(&two.mesh.tree[0])) == 0.0 }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::corner;
    use crate::mesh::tests::block;

    fn cube(w: f64, d: f64, h: f64) -> Skin { let m = block(w, d, h); Skin { under: Arc::new(vec![(Under::Flat, false); m.faces]), mesh: Arc::new(m), chord: 0.0 } }
    /// A round bar along z from the origin, or the wall of a hole in a round plate, in `n` pieces.
    fn bar(r: f64, h: f64, n: u32) -> Skin { round(&[(r, 0.0), (r, h)], n) }
    fn tube(inner: f64, outer: f64, h: f64, n: u32) -> Skin { round(&[(outer, 0.0), (outer, h), (inner, h), (inner, 0.0)], n) }
    /// Turned about z: a closed row of (radius, height), without holes along the axis if it has only two.
    fn round(line: &[(f64, f64)], n: u32) -> Skin {
        let (mut v, mut t, mut under) = (vec![], vec![], vec![]);
        let full = line.len() == 2;
        let mut rows: Vec<[(f64, f64); 2]> = (0..line.len()).filter(|i| !full || *i == 0).map(|i| [line[i], line[(i + 1) % line.len()]]).collect();
        if full { rows.extend([[line[1], (0.0, line[1].1)], [(0.0, line[0].1), line[0]]]); }
        for (f, [(r1, z1), (r2, z2)]) in rows.into_iter().enumerate() {
            let hollow = r1 == r2 && z2 < z1;
            under.push(if r1 == r2 { (Under::Cylinder { o: Vec3::ZERO, axis: Vec3::Z, r: r1 }, hollow) } else { (Under::Flat, false) });
            for i in 0..n {
                let at = |r: f64, z: f64, i: u32| { let a = std::f64::consts::TAU * f64::from(i % n) / f64::from(n); Vec3::new(r * a.cos(), r * a.sin(), z) };
                let [a, b, c, d] = [at(r1, z1, i), at(r1, z1, i + 1), at(r2, z2, i + 1), at(r2, z2, i)];
                for [a, b, c] in [[a, b, c], [a, c, d]] {
                    if let Some(m) = (b - a).cross(c - a).normalized() { let k = v.len() as u32; v.extend([a, b, c].map(|p| corner(p, m, f as u32))); t.push([k, k + 1, k + 2]); }
                }
            }
        }
        let r = line.iter().map(|l| l.0).fold(0.0, f64::max);
        Skin { mesh: Arc::new(Mesh::new(v, t, under.len(), vec![])), under: Arc::new(under), chord: r * (1.0 - (std::f64::consts::PI / f64::from(n)).cos()) }
    }
    fn at(x: f64, y: f64, z: f64) -> Transform { Transform::translation(Vec3::new(x, y, z)) }
    fn deep(a: &Skin, b: &Skin, t: Transform) -> f64 {
        let d = a.touch(b, &t, false).map_or(0.0, |t| t.depth);
        // the other way round it is the same, and the quick answer agrees
        let e = b.touch(a, &t.inverse(), false).map_or(0.0, |t| t.depth);
        assert!((d - e).abs() < 1e-6, "{d} {e}");
        assert_eq!(a.touch(b, &t, true).is_some(), d > 0.0);
        d
    }

    #[test]
    fn boxes() {
        let (a, b) = (cube(10.0, 10.0, 10.0), cube(4.0, 4.0, 30.0));
        assert_eq!(deep(&a, &a, at(10.0, 0.0, 0.0)), 0.0, "face on face is contact");
        assert_eq!(deep(&a, &a, at(9.99, 0.0, 0.0)), 0.0);
        assert!((deep(&a, &a, at(9.5, 3.0, 2.0)) - 0.5).abs() < 0.01);
        assert!((deep(&a, &b, at(3.0, 3.0, -10.0)) - 3.0).abs() < 1.1, "a post goes through without a corner in the block");
        assert!(deep(&a, &cube(2.0, 2.0, 2.0), at(4.0, 4.0, 4.0)) > 3.9, "one inside the other");
        assert!(deep(&a, &a, at(0.0, 0.0, 0.0)) > 1.0, "the same place twice");
        assert_eq!(deep(&a, &a, at(30.0, 0.0, 0.0)), 0.0);
    }

    #[test]
    fn a_shaft_in_its_hole() {
        // coarse and with a different number of corners, so that the triangles do cut into each other
        let hole = tube(5.0, 12.0, 8.0, 31);
        for (r, want) in [(4.9, 0.0), (5.0, 0.0), (5.01, 0.0), (5.1, 0.1), (5.3, 0.3)] {
            let d = deep(&hole, &bar(r, 30.0, 24), at(0.0, 0.0, -10.0));
            assert!((d - want).abs() < 1e-3, "r {r}: {d}");
            let d = deep(&hole, &bar(r, 4.0, 24), at(0.0, 0.0, 2.0));
            assert!((d - want).abs() < 1e-3, "short, r {r}: {d}");
        }
        // off its middle it runs into the wall
        assert!((deep(&hole, &bar(4.9, 30.0, 64), at(0.4, 0.0, -10.0)) - 0.3).abs() < 0.02);
    }

    #[test]
    fn the_shortest_way() {
        let a = cube(10.0, 10.0, 10.0);
        let g = a.gap(&a, &at(13.0, 14.0, 0.0), f64::INFINITY).unwrap();
        assert!((g.mm - 5.0).abs() < 1e-9 && (g.from.x - 10.0).abs() < 1e-9 && (g.to.y - 14.0).abs() < 1e-9, "{g:?}");
        assert!(a.gap(&a, &at(13.0, 14.0, 0.0), 4.0).is_none());
        let g = tube(5.0, 12.0, 8.0, 180).gap(&bar(4.0, 30.0, 180), &at(0.0, 0.0, -10.0), f64::INFINITY).unwrap();
        assert!((g.mm - 1.0).abs() < 0.01, "{g:?}");
    }

    /// One lies flat on the other, or they run into each other: a lot of pieces of both are 0 apart, and it still takes no time.
    #[test]
    fn no_way_at_all() {
        let (a, b) = (bar(40.0, 5.0, 4000), bar(30.0, 5.0, 4000));
        let t = std::time::Instant::now();
        let turned = Transform::rotation(Vec3::ZERO, Vec3::Z, 0.7).unwrap().then(&at(0.3, 0.1, 5.0));
        assert!(a.gap(&b, &turned, f64::INFINITY).unwrap().mm < 1e-4);
        assert!(a.gap(&b, &at(50.0, 0.0, 1.0), f64::INFINITY).unwrap().mm < 1e-4);
        assert!(t.elapsed().as_secs_f64() < 3.0, "{:?}", t.elapsed());
    }
}

//! Two shapes compared face by face, whoever made them: surfaces are compared, not how a program cut them into faces.
//!
//! Faces that lie on one surface and touch count as one, so seams and splits make no difference. What lies on the same surface
//! in both is the same or only reaches further; what lies on none of the other is gone or new. Free surfaces are compared by
//! their distance.
use crate::Did;
use app_doc::sums::number;
use kern_math::{Aabb3, Transform, Vec3};
use kern_occt::Body;
use kern_occt::show::{Fine, Shown, Sits, show};
use kern_script::kernel::KernelError;
use rayon::prelude::*;
use std::collections::BTreeMap;
use ecad_say::{Said, say, word};
use std::f64::consts::TAU;

/// One body of a version.
#[derive(Clone)]
pub struct Solid { pub name: String, pub body: Body, /** In g/cm³, if it is known. */ pub density: Option<f64> }

/// A face: the number of the body in its version, and of the face in the body.
pub type FaceAt = (usize, usize);

/// One place where the shape differs.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub did: Did, pub name: Said, pub words: Said,
    /// The faces that are gone, and those that are new.
    pub old: Vec<FaceAt>, pub new: Vec<FaceAt>,
    /// Where it is, around all of it, in the version where it is there.
    pub reach: Aabb3,
}

/// What can be counted of a version.
#[derive(Clone, Debug, PartialEq)]
pub struct Sums { pub size: Vec3, pub volume: f64, pub area: f64, /** In grams, if every material is known. */ pub weight: Option<f64>, pub bodies: usize }

#[derive(Clone, Debug)]
pub struct Shapes {
    pub spots: Vec<Spot>,
    pub before: Sums, pub after: Sums,
    /// The newer one stands elsewhere: the way from the older one to it. The places in `spots` are found as if it did not.
    pub moved: Option<Transform>,
}

/// As exact as files of other programs are.
fn tolerance(size: f64) -> f64 { (size * 2e-6).clamp(1e-4, 0.01) }

/// Faces of one body that lie on one surface and touch.
struct Patch { body: usize, faces: Vec<usize>, sits: Sits, hollow: bool, area: f64, mid: Vec3, out: Vec3, bounds: Aabb3, pts: Vec<(Vec3, Vec3)>, smooth: usize, near: Vec<usize> }

struct Side { shown: Vec<Shown>, patches: Vec<Patch>, sums: Sums, reach: Aabb3, blank: usize }

fn join(up: &mut [usize], a: usize, b: usize) { let (a, b) = (root(up, a), root(up, b)); up[a.max(b)] = a.min(b); }
fn root(up: &mut [usize], mut i: usize) -> usize { while up[i] != i { up[i] = up[up[i]]; i = up[i]; } i }

/// How far a point is from a surface.
fn off(s: &Sits, p: Vec3) -> f64 {
    match *s {
        Sits::Plane { o, n } => (p - o).dot(n).abs(),
        Sits::Cylinder { o, axis, r } => ((p - o).cross(axis).norm() - r).abs(),
        Sits::Cone { tip, axis, half } => { let d = p - tip; (d.cross(axis).norm() * half.cos() - d.dot(axis) * half.sin()).abs() }
        Sits::Sphere { o, r } => (p.dist(o) - r).abs(),
        Sits::Torus { o, axis, major, minor } => { let d = p - o; let h = d.dot(axis); ((d.cross(axis).norm() - major).hypot(h) - minor).abs() }
        Sits::Other => f64::INFINITY,
    }
}
fn kind(s: &Sits) -> u8 { match s { Sits::Plane { .. } => 0, Sits::Cylinder { .. } => 1, Sits::Cone { .. } => 2, Sits::Sphere { .. } => 3, Sits::Torus { .. } => 4, Sits::Other => 5 } }

/// Both lie on one surface and look to the same side.
fn same_surface(a: &Patch, b: &Patch, tol: f64) -> bool {
    if kind(&a.sits) != kind(&b.sits) || matches!(a.sits, Sits::Other) || a.hollow != b.hollow { return false; }
    if let (Sits::Plane { n, .. }, Sits::Plane { n: m, .. }) = (&a.sits, &b.sits) && n.dot(*m) < 0.99 { return false; }
    lies_on(a, &b.sits, tol) && lies_on(b, &a.sits, tol)
}
/// All points but a few, which an edge that was made roughly moved a little.
fn lies_on(a: &Patch, s: &Sits, tol: f64) -> bool {
    let mut bad = 0;
    for (p, _) in &a.pts { let d = off(s, *p); if d > 20.0 * tol { return false; } if d > tol { bad += 1; if bad * 10 > a.pts.len() { return false; } } }
    !a.pts.is_empty()
}

impl Side {
    fn of(all: &[Solid], by: Option<&Transform>) -> Result<Self, KernelError> {
        let (mut reach, mut volume, mut area, mut weight) = (Aabb3::EMPTY, 0.0, 0.0, Some(0.0));
        for s in all {
            let m = s.body.mass()?;
            reach = reach.union(s.body.bounds()?);
            (volume, area) = (volume + m.volume, area + m.area);
            weight = weight.zip(s.density).map(|(w, d)| w + m.volume * d / 1000.0);
        }
        let size = if all.is_empty() { Vec3::ZERO } else { reach.size() };
        let sums = Sums { size, volume, area, weight: weight.filter(|_| !all.is_empty()), bodies: all.len() };
        let long = size.norm();
        let chord = (long / 8000.0).clamp(0.001, 0.05);
        let mut shown: Vec<Shown> = all.par_iter().map(|s| show(&s.body, Fine { chord, turn: 0.15, small: chord })).collect::<Result<_, _>>()?;
        if let Some(t) = by { for s in &mut shown { s.at.iter_mut().for_each(|p| *p = t.point(*p)); s.out.iter_mut().for_each(|p| *p = t.direction(*p)); for f in &mut s.faces { f.sits = placed(f.sits, t); f.spot = t.point(f.spot); f.out = t.direction(f.out); } } reach = shown.iter().flat_map(|s| &s.at).fold(Aabb3::EMPTY, |b, p| b.include(*p)); }
        let blank = shown.iter().map(|s| s.blank).sum();
        let tol = tolerance(long);
        let per: Vec<Vec<Patch>> = shown.par_iter().zip(all).enumerate().map(|(i, (s, b))| Ok(patches(i, s, b.body.faces()?, by.is_none(), tol))).collect::<Result<_, KernelError>>()?;
        let mut patches: Vec<Patch> = vec![];
        for mut l in per { let from = patches.len(); for p in &mut l { p.near.iter_mut().for_each(|n| *n += from); } patches.extend(l); }
        Ok(Self { shown, patches, sums, reach, blank })
    }
    fn faces(&self, l: impl IntoIterator<Item = usize>) -> Vec<FaceAt> { let mut v: Vec<FaceAt> = l.into_iter().flat_map(|p| { let p = &self.patches[p]; p.faces.iter().map(move |f| (p.body, *f)) }).collect(); v.sort_unstable(); v.dedup(); v }
}

fn placed(s: Sits, t: &Transform) -> Sits {
    let (p, d) = (|v: Vec3| t.point(v), |v: Vec3| t.direction(v));
    match s {
        Sits::Plane { o, n } => Sits::Plane { o: p(o), n: d(n) },
        Sits::Cylinder { o, axis, r } => Sits::Cylinder { o: p(o), axis: d(axis), r },
        Sits::Cone { tip, axis, half } => Sits::Cone { tip: p(tip), axis: d(axis), half },
        Sits::Sphere { o, r } => Sits::Sphere { o: p(o), r },
        Sits::Torus { o, axis, major, minor } => Sits::Torus { o: p(o), axis: d(axis), major, minor },
        Sits::Other => Sits::Other,
    }
}

fn patches(body: usize, s: &Shown, info: &[kern_script::kernel::FaceInfo], here: bool, tol: f64) -> Vec<Patch> {
    let mut each: Vec<Patch> = s.faces.iter().enumerate().map(|(i, f)| Patch { body, faces: vec![i], sits: f.sits, hollow: f.hollow, area: info.get(i).map_or(0.0, |f| f.area), mid: Vec3::ZERO, out: Vec3::ZERO, bounds: Aabb3::EMPTY, pts: vec![], smooth: 0, near: vec![] }).collect();
    let mut whole = vec![0.0; each.len()];
    for (i, p) in s.at.iter().enumerate() { let e = &mut each[s.face[i] as usize]; e.pts.push((*p, s.out[i])); e.bounds = e.bounds.include(*p); }
    for t in &s.tri {
        let [a, b, c] = t.map(|i| s.at[i as usize]);
        let n = (b - a).cross(c - a) * 0.5;
        let (k, w) = (s.face[t[0] as usize] as usize, n.norm());
        each[k].mid = each[k].mid + (a + b + c) * (w / 3.0);
        each[k].out = each[k].out + n;
        whole[k] += w;
    }
    // the box around the points of a round face is a little small; the real one is known where the body stands
    if here { for (e, f) in each.iter_mut().zip(info) { e.bounds = f.bounds; } }
    for (e, w) in each.iter_mut().zip(&whole) { e.mid = if *w > 0.0 { e.mid / *w } else { e.pts.first().map_or(Vec3::ZERO, |p| p.0) }; }
    let mut up: Vec<usize> = (0..each.len()).collect();
    for e in &s.edges { let [a, b] = e.faces; if a != b && same_surface(&each[a], &each[b], tol) { join(&mut up, a, b); } }
    let mut at: BTreeMap<usize, usize> = BTreeMap::new();
    let mut out: Vec<Patch> = vec![];
    for (i, e) in each.into_iter().enumerate() {
        let r = root(&mut up, i);
        match at.get(&r) {
            Some(k) => { let o = &mut out[*k]; let all = (o.area + e.area).max(1e-300); o.mid = (o.mid * o.area + e.mid * e.area) / all; o.area += e.area; o.out = o.out + e.out; o.bounds = o.bounds.union(e.bounds); o.pts.extend(e.pts); o.faces.extend(e.faces); }
            None => { at.insert(r, out.len()); out.push(e); }
        }
    }
    for p in &mut out { let n = p.pts.len().div_ceil(160); if n > 1 { p.pts = std::mem::take(&mut p.pts).into_iter().step_by(n).collect(); } }
    for e in &s.edges {
        let [a, b] = e.faces.map(|f| at[&root(&mut up, f)]);
        if a == b { continue; }
        for (a, b) in [(a, b), (b, a)] { if !out[a].near.contains(&b) { out[a].near.push(b); } if !e.sharp { out[a].smooth += 1; } }
    }
    out
}

/// Triangles to ask how far away they are. Between their corners they are bent the way the surface is.
struct Skin { tri: Vec<[(Vec3, Vec3); 3]>, boxes: Vec<Aabb3>, nodes: Vec<(Aabb3, usize, usize)>, of: Vec<usize> }
impl Skin {
    fn new(s: &Side, want: impl Fn(usize) -> bool) -> Self {
        let mut of_face: BTreeMap<FaceAt, usize> = BTreeMap::new();
        for (k, p) in s.patches.iter().enumerate() { if want(k) { for f in &p.faces { of_face.insert((p.body, *f), k); } } }
        let mut all: Vec<([(Vec3, Vec3); 3], usize)> = vec![];
        for (b, s) in s.shown.iter().enumerate() { for t in &s.tri { if let Some(k) = of_face.get(&(b, s.face[t[0] as usize] as usize)) { all.push((t.map(|i| (s.at[i as usize], s.out[i as usize])), *k)); } } }
        let mut me = Self { tri: vec![], boxes: vec![], nodes: vec![], of: vec![] };
        if all.is_empty() { return me; }
        let n = all.len();
        // a tree in the order of its leaves: a node is its box, and either its two children or its triangles
        fn build(all: &mut [([(Vec3, Vec3); 3], usize)], from: usize, nodes: &mut Vec<(Aabb3, usize, usize)>) -> usize {
            let b = all.iter().flat_map(|t| &t.0).fold(Aabb3::EMPTY, |b, p| b.include(p.0));
            let me = nodes.len();
            nodes.push((b, from, from + all.len()));
            if all.len() > 4 {
                let s = b.size();
                let i = if s.x >= s.y && s.x >= s.z { 0 } else if s.y >= s.z { 1 } else { 2 };
                let m = all.len() / 2;
                all.select_nth_unstable_by(m, |a, b| { let c = |t: &[(Vec3, Vec3); 3]| t.iter().map(|p| [p.0.x, p.0.y, p.0.z][i]).sum::<f64>(); c(&a.0).total_cmp(&c(&b.0)) });
                let (l, r) = all.split_at_mut(m);
                let a = build(l, from, nodes);
                let b = build(r, from + m, nodes);
                (nodes[me].1, nodes[me].2) = (usize::MAX - a, b);
            }
            me
        }
        me.nodes.reserve(n);
        build(&mut all, 0, &mut me.nodes);
        for (t, k) in all { me.boxes.push(t.iter().fold(Aabb3::EMPTY, |b, p| b.include(p.0))); me.tri.push(t); me.of.push(k); }
        me
    }
    /// The patch nearest to a point among those that look the same way there, if one is not further than `most`.
    fn nearest(&self, p: Vec3, out: Vec3, most: f64) -> Option<(f64, usize)> {
        let (mut best, mut open) = ((most, usize::MAX), vec![0]);
        // flat triangles may be a little further away than what they stand for
        let more = 1.0;
        while let Some(n) = open.pop() {
            let Some((b, x, y)) = self.nodes.get(n) else { continue };
            if gap(b, p) > best.0 * 2.0 + more * most { continue; }
            if *x > usize::MAX / 2 { open.extend([usize::MAX - x, *y]); continue; }
            for i in *x..*y { if gap(&self.boxes[i], p) <= best.0 * 2.0 + more * most { let t = &self.tri[i]; if (t[0].1 + t[1].1 + t[2].1).dot(out) > 0.0 { let d = bent(t, p); if d <= best.0 { best = (d, self.of[i]); } } } }
        }
        (best.1 != usize::MAX).then_some(best)
    }
}
fn gap(b: &Aabb3, p: Vec3) -> f64 { let d = |lo: f64, hi: f64, v: f64| (lo - v).max(v - hi).max(0.0); Vec3::new(d(b.min.x, b.max.x, p.x), d(b.min.y, b.max.y, p.y), d(b.min.z, b.max.z, p.z)).norm() }

/// The distance from a triangle whose corners know which way the surface looks there.
fn bent(t: &[(Vec3, Vec3); 3], p: Vec3) -> f64 {
    let (a, b, c) = (t[0].0, t[1].0, t[2].0);
    let w = weights(a, b, c, p);
    let q = a * w[0] + b * w[1] + c * w[2];
    // half the way to the planes of the corners is where a surface with this bend is
    let mut lift = Vec3::ZERO;
    for i in 0..3 { let (v, n) = t[i]; lift = lift - n * ((q - v).dot(n) * w[i] * 0.5); }
    let r = q + lift;
    let flat = (b - a).cross(c - a);
    let inside = w.iter().all(|w| *w > 1e-9);
    match flat.normalized() { Some(n) if inside => (p - r).dot(n).abs(), _ => { let d = p - r; let n = (t[0].1 * w[0] + t[1].1 * w[1] + t[2].1 * w[2]).normalized().unwrap_or(Vec3::Z); let up = d.dot(n); let side = (d - n * up).norm(); up.abs().max(if side < lift.norm() + 1e-9 { 0.0 } else { side }) } }
}
fn weights(a: Vec3, b: Vec3, c: Vec3, p: Vec3) -> [f64; 3] {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 { return [1.0, 0.0, 0.0]; }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 { return [0.0, 1.0, 0.0]; }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { let v = d1 / (d1 - d3).max(1e-300); return [1.0 - v, v, 0.0]; }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 { return [0.0, 0.0, 1.0]; }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { let w = d2 / (d2 - d6).max(1e-300); return [1.0 - w, 0.0, w]; }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 { let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-300); return [0.0, 1.0 - w, w]; }
    let s = 1.0 / (va + vb + vc);
    [1.0 - vb * s - vc * s, vb * s, vc * s]
}

/// How the patches of two sides belong together.
#[derive(Default)]
struct Met { /** The same in both, and on the same surface. */ same: f64, cut_area: f64, /** On the same surface, reaching differently far. */ cut: Vec<(Vec<usize>, Vec<usize>)>, gone: Vec<usize>, new: Vec<usize> }

fn close(a: &Aabb3, b: &Aabb3, tol: f64) -> bool { a.min.dist(b.min) <= tol && a.max.dist(b.max) <= tol }
fn meet(a: &Aabb3, b: &Aabb3, tol: f64) -> bool { a.min.x <= b.max.x - tol && b.min.x <= a.max.x - tol && a.min.y <= b.max.y + tol && b.min.y <= a.max.y + tol && a.min.z <= b.max.z + tol && b.min.z <= a.max.z + tol || { let t = -tol; a.min.x <= b.max.x + tol && b.min.x <= a.max.x + tol && (a.min.y <= b.max.y + t && b.min.y <= a.max.y + t || a.min.z <= b.max.z + t && b.min.z <= a.max.z + t) && a.min.y <= b.max.y + tol && b.min.y <= a.max.y + tol && a.min.z <= b.max.z + tol && b.min.z <= a.max.z + tol } }

fn alike(x: f64, y: f64, long: f64, tol: f64) -> bool { (x - y).abs() <= 1e-5 * x.max(y) + 4.0 * tol * long }

fn met(a: &Side, b: &Side, tol: f64) -> Met {
    let (n, m) = (a.patches.len(), b.patches.len());
    let mut m_ = Met::default();
    // equal ones first: same surface, same reach, same area
    let twin = |x: &Patch, y: &Patch| x.hollow == y.hollow && close(&x.bounds, &y.bounds, 20.0 * tol + if matches!((&x.sits, &y.sits), (Sits::Plane { .. }, Sits::Plane { .. })) { 0.0 } else { 0.1 }) && alike(x.area, y.area, x.bounds.size().norm(), tol);
    let pairs: Vec<Vec<usize>> = a.patches.par_iter().map(|x| b.patches.iter().enumerate().filter(|(_, y)| twin(x, y) && same_surface(x, y, tol)).map(|y| y.0).collect()).collect();
    let (mut done_a, mut done_b) = (vec![false; n], vec![false; m]);
    for (i, l) in pairs.iter().enumerate() { if let Some(j) = l.iter().find(|j| !done_b[**j]) { (done_a[i], done_b[*j]) = (true, true); m_.same += a.patches[i].area; } }
    // the rest: which lie on one surface and over each other, and which of the free ones are near each other
    let mut up: Vec<usize> = (0..n + m).collect();
    let (mut hit_a, mut hit_b) = (vec![false; n], vec![false; m]);
    let left: Vec<(usize, usize)> = (0..n).into_par_iter().filter(|i| !done_a[*i]).flat_map_iter(|i| { let x = &a.patches[i]; let done_b = &done_b; b.patches.iter().enumerate().filter(move |(j, y)| !done_b[*j] && meet(&x.bounds, &y.bounds, tol) && same_surface(x, y, tol)).map(move |(j, _)| (i, j)) }).collect();
    for (i, j) in left { join(&mut up, i, n + j); (hit_a[i], hit_b[j]) = (true, true); }
    let free = |s: &Side, done: &[bool], hit: &[bool]| s.patches.iter().enumerate().any(|(i, p)| !done[i] && !hit[i] && matches!(p.sits, Sits::Other));
    let (fa, fb) = (free(a, &done_a, &hit_a), free(b, &done_b, &hit_b));
    if fa || fb {
        // one of a pair has to be a free surface; two of a known kind were told apart exactly
        let (sa, sb) = (Skin::new(a, |i| !done_a[i]), Skin::new(b, |i| !done_b[i]));
        let on = |x: &Patch, skin: &Skin, other: &Side| -> Vec<usize> {
            let most = (8.0 * tol).max(x.bounds.size().norm().max(1.0) * 1e-5);
            let all: Vec<Option<usize>> = x.pts.iter().map(|(p, o)| skin.nearest(*p, *o, most).map(|h| h.1).filter(|k| matches!(x.sits, Sits::Other) || matches!(other.patches[*k].sits, Sits::Other))).collect();
            let n = all.iter().flatten().count();
            if n * 10 < all.len() * 9 { return vec![]; }
            let mut v: Vec<usize> = all.into_iter().flatten().collect();
            v.sort_unstable(); v.dedup(); v
        };
        let ab: Vec<(usize, Vec<usize>)> = (0..n).into_par_iter().filter(|i| !done_a[*i] && !hit_a[*i]).map(|i| (i, on(&a.patches[i], &sb, b))).collect();
        let ba: Vec<(usize, Vec<usize>)> = (0..m).into_par_iter().filter(|i| !done_b[*i] && !hit_b[*i]).map(|i| (i, on(&b.patches[i], &sa, a))).collect();
        for (i, l) in ab { for j in l { join(&mut up, i, n + j); (hit_a[i], hit_b[j]) = (true, true); } }
        for (j, l) in ba { for i in l { join(&mut up, i, n + j); (hit_a[i], hit_b[j]) = (true, true); } }
    }
    let mut groups: BTreeMap<usize, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for i in 0..n { if hit_a[i] { let r = root(&mut up, i); groups.entry(r).or_default().0.push(i); } else if !done_a[i] { m_.gone.push(i); } }
    for j in 0..m { if hit_b[j] { let r = root(&mut up, n + j); groups.entry(r).or_default().1.push(j); } else if !done_b[j] { m_.new.push(j); } }
    for (_, (x, y)) in groups {
        let sum = |s: &Side, l: &[usize]| l.iter().fold((0.0, Aabb3::EMPTY), |(w, b), i| (w + s.patches[*i].area, b.union(s.patches[*i].bounds)));
        let (p, q) = (sum(a, &x), sum(b, &y));
        let other = x.iter().any(|i| matches!(a.patches[*i].sits, Sits::Other)) || y.iter().any(|i| matches!(b.patches[*i].sits, Sits::Other));
        // free surfaces are weighed less exactly, and the box around them is one of points
        if close(&p.1, &q.1, 20.0 * tol + if other { 0.1 } else { 0.02 }) && ((p.0 - q.0).abs() <= if other { 1e-3 } else { 1e-5 } * p.0.max(q.0) + 4.0 * tol * p.1.size().norm()) { m_.same += p.0; } else { m_.cut_area += p.0.min(q.0); m_.cut.push((x, y)); }
    }
    m_
}

/// The way from one to the other if they are much the same in different places: two faces of each that are alike tell it, and the
/// one that brings most together wins.
fn way(a: &Side, b: &Side, tol: f64) -> Option<Transform> {
    let axis = |p: &Patch| match p.sits { Sits::Plane { n, .. } => Some(n), Sits::Cylinder { axis, .. } | Sits::Cone { axis, .. } | Sits::Torus { axis, .. } => Some(axis), _ => None };
    let size = |p: &Patch| match p.sits { Sits::Cylinder { r, .. } | Sits::Sphere { r, .. } => r, Sits::Cone { half, .. } => half, Sits::Torus { major, minor, .. } => major + 3.0 * minor, _ => 0.0 };
    let same = |x: &Patch, y: &Patch| kind(&x.sits) == kind(&y.sits) && x.hollow == y.hollow && (size(x) - size(y)).abs() < 1e-4 && (x.area - y.area).abs() <= 2e-5 * x.area.max(y.area) + 1e-3;
    // the largest of those that have few twins
    let mut few: Vec<(usize, Vec<usize>)> = a.patches.iter().enumerate().filter(|(_, p)| axis(p).is_some()).map(|(i, p)| (i, b.patches.iter().enumerate().filter(|(_, q)| axis(q).is_some() && same(p, q)).map(|q| q.0).collect::<Vec<_>>())).filter(|p| !p.1.is_empty() && p.1.len() <= 8).collect();
    few.sort_by(|x, y| (x.1.len() as f64 / a.patches[x.0].area).total_cmp(&(y.1.len() as f64 / a.patches[y.0].area)));
    few.truncate(10);
    let frame = |o: Vec3, n: Vec3, m: Vec3| kern_math::Frame::new(o, n, (m - n * m.dot(n)).normalized()?);
    let all: f64 = a.patches.iter().map(|p| p.area).sum::<f64>();
    let mut tries: Vec<Transform> = vec![];
    for (k, (i, l)) in few.iter().enumerate() { for (i2, l2) in &few[k + 1..] {
        let (p, q) = (&a.patches[*i], &a.patches[*i2]);
        let (Some(n), Some(m)) = (axis(p), axis(q)) else { continue };
        if n.cross(m).norm() < 0.1 || tries.len() > 600 { continue; }
        for j in l { for j2 in l2 {
            let (r, s) = (&b.patches[*j], &b.patches[*j2]);
            let (Some(u), Some(v)) = (axis(r), axis(s)) else { continue };
            // an axis has no front
            for (fu, fv) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                if fu < 0.0 && matches!(p.sits, Sits::Plane { .. }) || fv < 0.0 && matches!(q.sits, Sits::Plane { .. }) { continue; }
                let (u, v) = (u * fu, v * fv);
                if (u.dot(v) - n.dot(m)).abs() > 1e-5 { continue; }
                let (Some(f), Some(g)) = (frame(p.mid, n, m), frame(r.mid, u, v)) else { continue };
                let t = Transform::from_frame(&f).inverse().then(&Transform::from_frame(&g));
                if t.point(q.mid).dist(s.mid) < 1e-2 + 1e-4 * p.mid.dist(q.mid) { tries.push(t); }
            }
        } }
    } }
    if tries.is_empty() { // only parallel faces or a turned part: a shift alone
        for (i, l) in &few { for j in l { tries.push(Transform::translation(b.patches[*j].mid - a.patches[*i].mid)); } }
    }
    let score = |t: &Transform| -> f64 { a.patches.iter().filter(|p| { let (q, n) = (t.point(p.mid), axis(p).map(|n| t.direction(n))); b.patches.iter().any(|o| o.mid.dist(q) < 0.5 * p.bounds.size().norm() && kind(&p.sits) == kind(&o.sits) && p.hollow == o.hollow && (size(p) - size(o)).abs() < 1e-4 && (if matches!(p.sits, Sits::Plane { .. }) { off(&o.sits, q) < 0.02 } else { o.mid.dist(q) < 0.02 }) && match (n, axis(o)) { (Some(n), Some(m)) => if matches!(p.sits, Sits::Plane { .. }) { n.dot(m) > 1.0 - 1e-6 } else { n.cross(m).norm() < 1e-3 }, _ => true }) }).map(|p| p.area).sum() };
    let best = tries.par_iter().map(|t| (score(t), t)).reduce_with(|a, b| if b.0 > a.0 * (1.0 + 1e-9) { b } else { a })?;
    let _ = tol;
    (best.0 > 0.6 * all).then(|| *best.1)
}

fn mm(v: f64) -> String { number((v * 1000.0).round() / 1000.0) }
fn axis_name(d: Vec3) -> Option<&'static str> { [(Vec3::X, "X"), (Vec3::Y, "Y"), (Vec3::Z, "Z")].into_iter().find(|(a, _)| d.dot(*a).abs() > d.norm() * (1.0 - 1e-9)).map(|a| a.1) }
/// "moved 3 mm in X and −2 mm in Y"
fn shifted(d: Vec3) -> Said {
    let l: Vec<Said> = [(d.x, "X"), (d.y, "Y"), (d.z, "Z")].iter().filter(|(v, _)| v.abs() >= 5e-4).map(|(v, n)| say!("{way} mm in {n}", way = Said::measure(mm(*v).replace('-', "−")))).collect();
    match &l[..] {
        [] => say!("moved"),
        [z] => say!("moved {z}"),
        [a, z] => say!("moved {a} and {z}"),
        [a, b, z, ..] => say!("moved {a}, {b} and {z}"),
    }
}
fn tilted(v: f64) -> Said { let v = Said::measure(mm(v)); say!("tilted {v}°") }
/// How a version stands from the other, in words.
pub fn way_words(t: &Transform, around: Vec3) -> Said {
    let (x, y, z) = (t.direction(Vec3::X), t.direction(Vec3::Y), t.direction(Vec3::Z));
    let c = ((x.x + y.y + z.z - 1.0) * 0.5).clamp(-1.0, 1.0);
    let angle = c.acos().to_degrees();
    let d = t.point(around) - around;
    let turned = (angle > 1e-3).then(|| {
        let n = Vec3::new(y.z - z.y, z.x - x.z, x.y - y.x).normalized().filter(|_| angle < 179.9).unwrap_or_else(|| { let s = [x + Vec3::X, y + Vec3::Y, z + Vec3::Z]; s.into_iter().max_by(|a, b| a.norm().total_cmp(&b.norm())).and_then(|v| v.normalized()).unwrap_or(Vec3::Z) });
        let sign = if n.x + n.y + n.z < 0.0 { -1.0 } else { 1.0 };
        match axis_name(n) { Some(a) => say!("turned {v}° about {a}", v = Said::measure(mm(angle * sign))), None => say!("turned {v}°", v = Said::measure(mm(angle))) }
    });
    match turned { None => shifted(d), Some(t) if d.norm() > 1e-3 => say!("{t} and {moved}", moved = shifted(d)), Some(t) => t }
}

/// Something round that goes at least most of the way around.
fn full(p: &Patch) -> bool { match p.sits { Sits::Cylinder { r, axis, .. } => { let h = length(p, axis); p.area > 0.6 * TAU * r * h } Sits::Cone { .. } => p.smooth == 0, _ => false } }
fn length(p: &Patch, axis: Vec3) -> f64 { let (lo, hi) = p.pts.iter().fold((f64::MAX, f64::MIN), |(l, h), q| { let t = q.0.dot(axis); (l.min(t), h.max(t)) }); (hi - lo).max(1e-9) }

/// What a face is called: the word, its size, and how telling it is.
fn called(p: &Patch) -> (&'static str, String, u8) {
    match p.sits {
        Sits::Cylinder { r, .. } if full(p) => (if p.hollow { word!("Hole") } else { word!("Round face") }, format!("⌀{}", mm(2.0 * r)), if p.hollow { 0 } else { 1 }),
        Sits::Cylinder { r, .. } if p.smooth >= 2 => (word!("Rounded edge"), format!("R{}", mm(r)), 4),
        Sits::Cylinder { r, .. } => (word!("Curved face"), format!("R{}", mm(r)), 2),
        Sits::Cone { half, .. } => (if p.hollow { word!("Countersink") } else { word!("Cone") }, format!("{}°", mm(2.0 * half.to_degrees())), 2),
        Sits::Sphere { r, .. } => if p.smooth >= 2 { (word!("Rounded corner"), format!("R{}", mm(r)), 6) } else { (word!("Ball face"), format!("⌀{}", mm(2.0 * r)), 2) },
        Sits::Torus { major, minor, .. } => if p.smooth >= 1 || minor < 0.2 * major { (word!("Rounded edge"), format!("R{}", mm(minor)), 5) } else { (word!("Ring face"), format!("⌀{}", mm(2.0 * major)), 2) },
        Sits::Plane { .. } => (word!("Flat face"), String::new(), 3),
        Sits::Other => (word!("Free-form face"), String::new(), 3),
    }
}

/// What became of a face, if the two may be one and the same: the words, and how far apart they are.
fn became(a: &Patch, b: &Patch, long: f64) -> Option<(Said, f64, Vec3)> {
    let d = b.mid - a.mid;
    let near = a.bounds.size().norm().max(b.bounds.size().norm());
    let (x, y) = (called(a), called(b));
    let size = |x: &str, y: &str| if x == y { None } else { Some(Said::measure(format!("{x} → {y}"))) };
    match (&a.sits, &b.sits) {
        (Sits::Plane { n, o }, Sits::Plane { n: m, o: p }) => {
            let c = n.dot(*m);
            if c > 1.0 - 1e-9 {
                let s = (*p - *o).dot(*n);
                let side = (d - *n * d.dot(*n)).norm();
                if side > 0.75 * near { return None; }
                return Some(({ let v = Said::measure(mm(s.abs())); if s > 0.0 { say!("moved {v} mm out") } else { say!("moved {v} mm in") } }, s.abs() + 0.5 * side + 0.05 * near * (a.area / b.area.max(1e-9)).ln().abs(), *n * s));
            }
            if c < 0.5 || d.norm() > 0.5 * near { return None; }
            Some((tilted(c.min(1.0).acos().to_degrees()), d.norm() + (1.0 - c) * near + 0.05 * near, Vec3::ZERO))
        }
        (Sits::Cylinder { o, axis, r }, Sits::Cylinder { o: p, axis: u, r: s }) => {
            if a.hollow != b.hollow || axis.dot(*u).abs() < 0.9 || full(a) != full(b) { return None; }
            let tilt = axis.cross(*u).norm();
            let side = { let e = *p - *o; e - *axis * e.dot(*axis) };
            let same = (r - s).abs() < 1e-4;
            if !same && side.norm() > 1e-3 && side.norm() > 0.6 * near.max(2.0 * r) { return None; }
            if same && side.norm() > 0.5 * long { return None; }
            let along = { let e = d.dot(*axis); *axis * e };
            let w = size(&x.1, &y.1);
            if let Some(w) = w.clone().filter(|_| !full(a) && !same && a.smooth >= 2) { return Some((w, (r - s).abs() + side.norm() * 0.2 + along.norm() * 0.5, Vec3::ZERO)); } // the axis of a rounded edge follows its size
            let add = |w: Option<Said>, n: Said| Some(match w { None => n, Some(w) => w.then(n, ", ") });
            let w = if tilt > 1e-6 { add(w, tilted(tilt.asin().to_degrees())) } else { w };
            let w = if side.norm() > 1e-3 { add(w, shifted(side)) } else if w.is_none() { add(w, shifted(along)) } else { w };
            let by = if same && tilt <= 1e-6 { if side.norm() > 1e-3 { side } else { along } } else { Vec3::ZERO };
            Some((w?, side.norm() + 2.0 * (r - s).abs() + tilt * near + 0.3 * along.norm(), by))
        }
        (Sits::Other, Sits::Other) => (a.hollow == b.hollow && d.norm() < 0.4 * near && (a.area / b.area.max(1e-9)).ln().abs() < 0.7).then(|| (say!("another shape"), d.norm() + 0.2 * near, Vec3::ZERO)),
        (p, q) if kind(p) == kind(q) && a.hollow == b.hollow && !matches!(p, Sits::Other) => {
            if d.norm() > near.max(0.5) && !(x.1 == y.1 && d.norm() < 0.3 * long) { return None; }
            let w = size(&x.1, &y.1).unwrap_or_else(|| if d.norm() > 1e-3 { shifted(d) } else { say!("another size") });
            Some((w, d.norm() + if x.1 == y.1 { 0.0 } else { 0.2 * near }, if x.1 == y.1 { d } else { Vec3::ZERO }))
        }
        _ => None,
    }
}

/// A name of [`called`] with its size, as "Hole ⌀6".
fn named_as(key: &str, size: &str) -> Said {
    let n = match key {
        "Hole" => say!("Hole"), "Round face" => say!("Round face"), "Rounded edge" => say!("Rounded edge"), "Curved face" => say!("Curved face"), "Countersink" => say!("Countersink"), "Cone" => say!("Cone"), "Rounded corner" => say!("Rounded corner"),
        "Ball face" => say!("Ball face"), "Ring face" => say!("Ring face"), "Flat face" => say!("Flat face"), "Free-form face" => say!("Free-form face"), "Rounded edges" => say!("Rounded edges"), k => Said::known(k.to_string()),
    };
    n.then(Said::measure(size.to_string()), " ")
}
/// "4 holes ⌀6", and "hole ⌀6" for one.
fn more(n: usize, name: &Said) -> Said {
    let name = name.english();
    let at = name.char_indices().find(|(i, c)| *c == ' ' && name[i + 1..].starts_with(|c: char| c == '⌀' || c == 'R' || c.is_ascii_digit())).map_or(name.len(), |c| c.0);
    let of = match &name[..at] {
        "Hole" => say!("hole|{n} holes"), "Round face" => say!("round face|{n} round faces"), "Rounded edge" => say!("rounded edge|{n} rounded edges"), "Curved face" => say!("curved face|{n} curved faces"), "Countersink" => say!("countersink|{n} countersinks"), "Cone" => say!("cone|{n} cones"),
        "Rounded corner" => say!("rounded corner|{n} rounded corners"), "Ball face" => say!("ball face|{n} ball faces"), "Ring face" => say!("ring face|{n} ring faces"), "Flat face" => say!("flat face|{n} flat faces"), "Free-form face" => say!("free-form face|{n} free-form faces"),
        "Rounded edges" => say!("rounded edges|{n} times rounded edges"), "Recess" => say!("recess|{n} recesses"), "Raised part" => say!("raised part|{n} raised parts"), "Body" => say!("body|{n} bodies"), _ => say!("face|{n} faces"),
    };
    of.then(Said::measure(name[at..].trim().to_string()), " ")
}
/// "3 × 4 × 5 mm"
fn box_of(s: Vec3) -> Said { Said::measure(format!("{} × {} × {} mm", mm(s.x), mm(s.y), mm(s.z))) }

/// Compares what two versions look like. The bodies may come from anywhere.
pub fn shapes(old: &[Solid], new: &[Solid]) -> Result<Shapes, KernelError> {
    let (a, mut b) = (Side::of(old, None)?, Side::of(new, None)?);
    let (before, after) = (a.sums.clone(), b.sums.clone());
    let long = a.sums.size.norm().max(b.sums.size.norm());
    let tol = tolerance(long);
    let mut m = met(&a, &b, tol);
    let mut moved = None;
    if m.same + m.cut_area < 0.3 * before.area.min(after.area) && !old.is_empty() && !new.is_empty() && let Some(t) = way(&a, &b, tol) {
        let c = Side::of(new, Some(&t.inverse()))?;
        let n = met(&a, &c, tol);
        if n.same + n.cut_area > (m.same + m.cut_area).max(0.3 * before.area.min(after.area)) { (b, m, moved) = (c, n, Some(t)); }
    }
    let mut spots = named(&a, &b, &m, long, tol);
    // nothing may pass in silence: what was weighed differs, and no face says why
    if spots.is_empty() && (a.blank + b.blank > 0 || (before.volume - after.volume).abs() > 1e-4 * before.volume.max(after.volume) + tol * before.area) {
        spots.push(Spot { did: Did::Changed, name: say!("Shape"), words: say!("Volume {a} → {b} cm³, no single face says why", a = Said::measure(mm(before.volume / 1000.0)), b = Said::measure(mm(after.volume / 1000.0))), old: vec![], new: vec![], reach: a.reach.union(b.reach) });
    }
    Ok(Shapes { spots, before, after, moved })
}

fn named(a: &Side, b: &Side, m: &Met, long: f64, tol: f64) -> Vec<Spot> {
    let (gone, new) = (&m.gone, &m.new);
    // which of them are one and the same that changed
    let mut pairs: Vec<(f64, usize, usize, (Said, Vec3))> = gone.par_iter().flat_map_iter(|i| new.iter().filter_map(move |j| became(&a.patches[*i], &b.patches[*j], long).map(|(w, d, v)| (d, *i, *j, (w, v))))).collect();
    pairs.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    let (mut of_a, mut of_b): (BTreeMap<usize, (usize, (Said, Vec3))>, BTreeMap<usize, usize>) = Default::default();
    for (_, i, j, w) in pairs { if !of_a.contains_key(&i) && !of_b.contains_key(&j) { of_a.insert(i, (j, w)); of_b.insert(j, i); } }
    // what touches is one place
    let n = a.patches.len();
    let mut up: Vec<usize> = (0..n + b.patches.len()).collect();
    let (is_gone, is_new) = { let (mut g, mut w) = (vec![false; n], vec![false; b.patches.len()]); gone.iter().for_each(|i| g[*i] = true); new.iter().for_each(|i| w[*i] = true); (g, w) };
    for i in gone { for k in &a.patches[*i].near { if is_gone[*k] { join(&mut up, *i, *k); } } }
    for j in new { for k in &b.patches[*j].near { if is_new[*k] { join(&mut up, n + *j, n + *k); } } }
    for (i, (j, _)) in &of_a { join(&mut up, *i, n + *j); }
    // what moved the same way moved together, as the walls of a recess do
    let by: Vec<(usize, Vec3)> = of_a.iter().filter(|(_, (_, (_, v)))| v.norm() > 1e-3).map(|(i, (_, (_, v)))| (*i, *v)).collect();
    for (k, (i, v)) in by.iter().enumerate() { if let Some((o, _)) = by[..k].iter().find(|(_, w)| w.dist(*v) < 1e-3) { join(&mut up, *i, *o); } }
    let mut places: BTreeMap<usize, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for i in gone { let r = root(&mut up, *i); places.entry(r).or_default().0.push(*i); }
    for j in new { let r = root(&mut up, n + *j); places.entry(r).or_default().1.push(*j); }
    let mut out: Vec<(Spot, Option<(Vec3, Said)>)> = vec![];
    for (x, y) in places.into_values() {
        // all of it went the same way
        let way = x.first().and_then(|i| of_a.get(i)).map(|q| q.1.1).filter(|v| v.norm() > 1e-3 && x.len() == y.len() && x.iter().all(|i| of_a.get(i).is_some_and(|q| q.1.1.dist(*v) < 1e-3)));
        let (s, told) = place(a, b, &x, &y, &of_a, &of_b);
        // what stands behind "moved so far", if that is what was said of it
        out.push((s, way.and_then(|v| told.filter(|t| t.0 == shifted(v)).map(|t| (v, t.1)))));
    }
    // faces that reach differently far without anything beside them that says why
    for (x, y) in &m.cut {
        let told = x.iter().any(|i| a.patches[*i].near.iter().any(|k| is_gone[*k])) || y.iter().any(|j| b.patches[*j].near.iter().any(|k| is_new[*k]));
        if told { continue; }
        let sum = |s: &Side, l: &[usize]| l.iter().map(|i| s.patches[*i].area).sum::<f64>();
        let (p, q) = (sum(a, x), sum(b, y));
        let Some(first) = x.first() else { continue };
        let c = called(&a.patches[*first]);
        let words = if (p - q).abs() <= 1e-4 * p.max(q) { say!("Another outline") } else { Said::measure(format!("{} → {} mm²", mm(p), mm(q))) };
        out.push((Spot { did: Did::Changed, name: named_as(c.0, &c.1), words, old: a.faces(x.iter().copied()), new: b.faces(y.iter().copied()), reach: reach(b, y) }, None));
    }
    // equal words in several places are one line
    let mut all: Vec<(Spot, usize)> = vec![];
    for s in rings(out) {
        match all.iter_mut().find(|(t, _)| t.did == s.did && t.name == s.name && t.words == s.words) { Some((t, k)) => { *k += 1; t.old.extend(s.old); t.new.extend(s.new); t.reach = t.reach.union(s.reach); } None => all.push((s, 1)) }
    }
    let _ = tol;
    let mut v: Vec<(f64, Spot)> = all.into_iter().map(|(mut s, k)| {
        if k > 1 { s.name = more(k, &s.name); }
        (s.reach.size().norm(), s)
    }).collect();
    v.sort_by(|x, y| y.0.total_cmp(&x.0));
    v.into_iter().map(|v| v.1).collect()
}
/// Places that moved away from one middle, or towards it, as the holes of a bolt circle do: one place.
fn rings(l: Vec<(Spot, Option<(Vec3, Said)>)>) -> Vec<Spot> {
    let mut groups: Vec<((Said, Said), f64, Vec<(Spot, Vec3)>)> = vec![];
    let mut out = vec![];
    for (s, v) in l {
        let Some((v, rest)) = v else { out.push(s); continue };
        let key = (s.name.clone(), rest);
        match groups.iter_mut().find(|g| g.0 == key && (g.1 - v.norm()).abs() < 1e-3) { Some(g) => g.2.push((s, v)), None => groups.push((key, v.norm(), vec![(s, v)])) }
    }
    for ((_, rest), d, g) in groups {
        let mid = g.iter().fold(Vec3::ZERO, |m, (s, _)| m + s.reach.center()) * (1.0 / g.len() as f64);
        // the middle of both places, before and after
        let r = g[0].0.reach.center().dist(mid);
        let way = |s: &Spot, v: Vec3| (s.reach.center() - mid).dot(v) / (r * d).max(1e-12);
        let side = way(&g[0].0, g[0].1).signum();
        let ring = g.len() > 2 && r > d && g.iter().all(|(s, v)| (s.reach.center().dist(mid) - r).abs() < 2e-3 && way(s, *v) * side > 0.9999);
        if !ring { out.extend(g.into_iter().map(|g| g.0)); continue; }
        let n = g.len();
        let mut g = g.into_iter();
        let Some((mut one, _)) = g.next() else { continue };
        for (s, _) in g { one.old.extend(s.old); one.new.extend(s.new); one.reach = one.reach.union(s.reach); }
        one.name = more(n, &one.name);
        one.words = say!("On a circle {sizes}", sizes = Said::measure(format!("⌀{} → ⌀{}", mm(2.0 * r - side * d), mm(2.0 * r + side * d)))).then(rest, ", ");
        out.push(one);
    }
    out
}
fn reach(s: &Side, l: &[usize]) -> Aabb3 { l.iter().fold(Aabb3::EMPTY, |b, i| b.union(s.patches[*i].bounds)) }

/// What one place is called, and what became of it. Also the first of its words and those behind them, where it changed.
fn place(a: &Side, b: &Side, x: &[usize], y: &[usize], of_a: &BTreeMap<usize, (usize, (Said, Vec3))>, of_b: &BTreeMap<usize, usize>) -> (Spot, Option<(Said, Said)>) {
    let (old, new) = (a.faces(x.iter().copied()), b.faces(y.iter().copied()));
    if x.is_empty() || y.is_empty() {
        let (s, l, did) = if x.is_empty() { (b, y, Did::Added) } else { (a, x, Did::Removed) };
        // a whole body of its own?
        let first = s.patches[l[0]].body;
        if s.sums.bodies > 1 && l.len() == s.patches.iter().filter(|p| p.body == first).count() && l.iter().all(|i| s.patches[*i].body == first) {
            let r = reach(s, l).size();
            return (Spot { did, name: say!("Body"), words: box_of(r), old, new, reach: reach(s, l) }, None);
        }
        let (name, words) = thing(s, l);
        return (Spot { did, name, words, old, new, reach: reach(s, l) }, None);
    }
    // (rank, words, count) of every pair, and what has no partner
    let mut l: Vec<(u8, Said, Said, usize)> = vec![];
    let mut put = |rank: u8, name: Said, words: Said| match l.iter_mut().find(|q| q.1 == name && q.2 == words) { Some(q) => q.3 += 1, None => l.push((rank, name, words, 1)) };
    // walls that look at each other and moved together went out and in
    let both = |v: Vec3| { let n: Vec<f64> = x.iter().filter_map(|i| match (of_a.get(i), &a.patches[*i].sits) { (Some((_, (_, w))), Sits::Plane { n, .. }) if w.dist(v) < 1e-3 => Some(n.dot(v)), _ => None }).collect(); n.iter().any(|n| *n > 0.0) && n.iter().any(|n| *n < 0.0) };
    for i in x { if let Some((_, (w, v))) = of_a.get(i) { let w = if matches!(a.patches[*i].sits, Sits::Plane { .. }) && v.norm() > 1e-3 && both(*v) { shifted(*v) } else { w.clone() }; let c = called(&a.patches[*i]); put(c.2, named_as(c.0, if w.english().contains('→') { "" } else { &c.1 }), w); } }
    let lone = |s: &Side, l: &[usize], other: &dyn Fn(usize) -> bool| l.iter().copied().filter(|i| !other(*i)).map(|i| called(&s.patches[i])).collect::<Vec<_>>();
    for c in lone(a, x, &|i| of_a.contains_key(&i)) { put(c.2 + 10, named_as(c.0, &c.1), say!("gone")); }
    for c in lone(b, y, &|j| of_b.contains_key(&j)) { put(c.2 + 10, named_as(c.0, &c.1), say!("new", as "change")); }
    l.sort_by_key(|q| q.0);
    let (rank, name, words, n) = l.remove(0);
    let _ = rank;
    // what went the same way along with it needs the words only once
    let along: Vec<(u8, Said, Said, usize)> = l.extract_if(.., |q| q.2 == words).collect();
    let with: Vec<Said> = along.iter().take(3).map(|q| more(q.3, &q.1)).collect();
    let mut w = if with.is_empty() { vec![] } else { vec![say!("with {}", Said::join(with, ", "))] };
    let rest: usize = l.iter().skip(2).chain(along.iter().skip(3)).map(|q| q.3).sum();
    for (_, n, t, k) in l.iter().take(2) { w.push(say!("{thing} {change}", thing = more(*k, n), change = t)); }
    if rest > 0 { w.push(say!("{n} face more|{n} faces more", n = rest)); }
    let rest = Said::join(w, ", ");
    let name = if n > 1 { more(n, &name) } else { name };
    (Spot { did: Did::Changed, name, words: words.clone().then(rest.clone(), ", ").large(), old, new, reach: reach(b, y).union(reach(a, x)) }, Some((words, rest)))
}

/// Faces that came or went together: a hole, a pocket, something that stands out.
fn thing(s: &Side, l: &[usize]) -> (Said, Said) {
    let r = reach(s, l).size();
    let first = l.iter().map(|i| &s.patches[*i]).min_by_key(|p| called(p).2);
    let Some(first) = first else { return (say!("Face"), Said::default()) };
    let c = called(first);
    if l.len() == 1 || c.2 == 0 {
        let deep = match first.sits { Sits::Cylinder { axis, .. } if c.2 <= 1 => { let v = Said::measure(mm(length(first, axis))); if first.hollow { say!("{v} mm deep") } else { say!("{v} mm long") } } _ => Said::default() };
        let mut rest: Vec<Said> = vec![];
        for i in l { let q = called(&s.patches[*i]); if !std::ptr::eq(&s.patches[*i], first) && q.2 <= 2 { let w = more(1, &named_as(q.0, &q.1)); if !rest.contains(&w) { rest.push(w); } } }
        rest.truncate(3);
        let with = if rest.is_empty() { Said::default() } else { say!("with {}", Said::join(rest, ", ")) };
        return (named_as(c.0, &c.1), deep.then(with, ", "));
    }
    // faces that look at each other are around something missing
    let all: f64 = l.iter().map(|i| s.patches[*i].area).sum::<f64>().max(1e-300);
    let mid = l.iter().fold(Vec3::ZERO, |m, i| m + s.patches[*i].mid * (s.patches[*i].area / all));
    let away: f64 = l.iter().map(|i| { let p = &s.patches[*i]; match p.sits { Sits::Plane { .. } => p.out.dot(p.mid - mid), Sits::Other => 0.0, _ => p.area * if p.hollow { -1.0 } else { 1.0 } } }).sum();
    let round = l.iter().all(|i| matches!(called(&s.patches[*i]).0, "Rounded edge" | "Rounded corner"));
    let name = if round { named_as(word!("Rounded edges"), &c.1) } else if away < 0.0 { say!("Recess") } else { say!("Raised part") };
    (name, box_of(r))
}

/// The numbers of both, in words, as far as they differ: what it is, before and after.
pub fn sums(a: &Sums, b: &Sums) -> Vec<(Said, Said, Said)> {
    let mut l = vec![];
    let size = |s: &Sums| box_of(s.size);
    let gram = |w: f64| Said::measure(if w >= 1000.0 { format!("{} kg", number((w / 10.0).round() / 100.0)) } else { format!("{} g", number(round_to(w, 4))) });
    let cubic = |v: f64| Said::measure(format!("{} cm³", number(round_to(v / 1000.0, 5))));
    if a.size.dist(b.size) > 2e-3 { l.push((say!("Size"), size(a), size(b))); }
    if let (Some(x), Some(y)) = (a.weight, b.weight) && gram(x) != gram(y) && (x - y).abs() > 1e-5 * x.max(y) { l.push((say!("Weight"), gram(x), gram(y))); }
    if (a.volume - b.volume).abs() > 1e-5 * a.volume.max(b.volume) && cubic(a.volume) != cubic(b.volume) { l.push((say!("Volume"), cubic(a.volume), cubic(b.volume))); }
    if a.bodies != b.bodies { l.push((say!("Bodies"), Said::measure(a.bodies.to_string()), Said::measure(b.bodies.to_string()))); }
    l
}
fn round_to(v: f64, digits: i32) -> f64 { if v.abs() < 1e-12 { return 0.0; } let k = 10f64.powi(digits - 1 - v.abs().log10().floor() as i32); (v * k).round() / k }

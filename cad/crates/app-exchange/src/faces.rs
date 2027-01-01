//! Which face of a solid here is which face of the file. That is mostly plain from their order, but solids are put right, moved, and built
//! anew from steps, and then faces change places, fall apart or grow together.
use cadmpeg_ir::brep::Topology;
use cadmpeg_ir::geometry::SolvedSurfaceGeometry as Rule;
use cadmpeg_ir::ids::FaceId;
use kern_math::{Aabb3, Vec3};
use kern_script::kernel::{FaceInfo, FaceKind};
use std::collections::HashMap;

/// What faces of the file have, given to the faces here: which one gets what, and how many of the file found no place.
type Given<W> = (Vec<(usize, W)>, usize);

fn at(p: kern_math::Point3) -> Vec3 { Vec3::new(p.x, p.y, p.z) }
/// Whether one box lies in another.
fn within(a: &Aabb3, b: &Aabb3, near: f64) -> bool {
    let (l, h, m, n) = (at(a.min), at(a.max), at(b.min), at(b.max));
    l.x > m.x - near && l.y > m.y - near && l.z > m.z - near && h.x < n.x + near && h.y < n.y + near && h.z < n.z + near
}

/// Settles which of `n` faces became which of `m`, if `fits` tells the pairs that are possible. They mostly lie in the same order. Else what fits on
/// one alone goes there, and what lies between two that are certain does so in order. Of those that stay open it only counts what they have: where
/// all that could be meant have the same, that is certain too. What was given, and which faces on both sides are done.
fn settle<W: Copy + PartialEq>(m: usize, has: &[Option<W>], fits: impl Fn(usize, usize) -> bool) -> (Vec<(usize, W)>, Vec<bool>, Vec<bool>) {
    let n = has.len();
    let give = |l: &[Option<usize>]| l.iter().enumerate().filter_map(|(i, k)| Some(((*k)?, has[i]?))).collect::<Vec<_>>();
    if n == m && (0..n).all(|i| fits(i, i)) { return (give(&(0..n).map(Some).collect::<Vec<_>>()), vec![true; n], vec![true; m]); }
    let mut can: Vec<Vec<usize>> = (0..n).map(|i| (0..m).filter(|k| fits(i, *k)).collect()).collect();
    let (mut is, mut taken): (Vec<Option<usize>>, Vec<bool>) = (vec![None; n], vec![false; m]);
    loop {
        let mut more = false;
        for i in 0..n {
            if is[i].is_some() { continue; }
            can[i].retain(|k| !taken[*k]);
            if let [k] = can[i][..] { (is[i], taken[k], more) = (Some(k), true, true); }
        }
        if more { continue; }
        // from one that is certain to the next (before the first and behind the last there is a wall)
        let mut from = (0, 0);
        for i in 0..=n {
            let Some(k) = (if i == n { Some(m) } else { is[i] }) else { continue };
            if i > from.0 && k > from.1 && i - from.0 == k - from.1 && (0..i - from.0).all(|d| can[from.0 + d].contains(&(from.1 + d))) {
                for d in 0..i - from.0 { (is[from.0 + d], taken[from.1 + d], more) = (Some(from.1 + d), true, true); }
            }
            from = (i + 1, k + 1);
        }
        if !more { break; }
    }
    let mut given = give(&is);
    let mut done: Vec<bool> = is.iter().map(Option::is_some).collect();
    let mut meant: Vec<Vec<usize>> = vec![vec![]; m];
    for i in (0..n).filter(|i| is[*i].is_none()) { for k in &can[i] { meant[*k].push(i); } }
    let mut seen = vec![false; n];
    for first in 0..n {
        if seen[first] || is[first].is_some() || can[first].is_empty() { continue; }
        // all that could change places with it, and the places
        seen[first] = true;
        let (mut l, mut own, mut next) = (vec![first], vec![], 0);
        while let Some(i) = l.get(next).copied() {
            next += 1;
            for k in &can[i] {
                if own.contains(k) { continue; }
                own.push(*k);
                for j in &meant[*k] { if !seen[*j] { seen[*j] = true; l.push(*j); } }
            }
        }
        // (more places than faces: one of them is something else)
        if own.len() > l.len() || l.iter().any(|i| has[*i] != has[first]) { continue; }
        for i in l { done[i] = true; }
        for k in own { taken[k] = true; if let Some(w) = has[first] { given.push((k, w)); } }
    }
    (given, done, taken)
}

/// What the faces of the file have, for the faces of the solid that was made of them. `has` goes with `faces`.
pub fn became<W: Copy + PartialEq>(t: &Topology, faces: &[&FaceId], here: &[FaceInfo], size: f64, has: &[Option<W>]) -> Given<W> {
    let points: HashMap<_, _> = t.points.iter().map(|p| (&p.id, p.position())).collect();
    // (where the file puts the whole body)
    let put = faces.first().and_then(|f| {
        let shell = &t.faces.iter().find(|x| x.id == **f)?.shell;
        let region = &t.shells.iter().find(|s| s.id == *shell)?.region;
        let body = &t.regions.iter().find(|r| r.id == *region)?.body;
        t.bodies.iter().find(|b| b.id == *body)?.transform
    });
    let moved = |p: cadmpeg_ir::scalar::FinitePoint3| put.and_then(|m| m.apply_point(p.get())).unwrap_or(p);
    let corners: HashMap<_, _> = t.vertices.iter().filter_map(|v| Some((&v.id, moved(*points.get(&v.point)?)))).collect();
    let edges: HashMap<_, _> = t.edges.iter().map(|e| (&e.id, e)).collect();
    let uses: HashMap<_, _> = t.coedges.iter().map(|c| (&c.id, &c.edge)).collect();
    let mut loops: HashMap<&FaceId, Vec<_>> = HashMap::new();
    for l in &t.loops { loops.entry(&l.face).or_default().push(l); }
    let all: HashMap<_, _> = t.faces.iter().map(|f| (&f.id, f)).collect();
    let rules: HashMap<_, _> = t.surfaces.iter().map(|s| (&s.id, s)).collect();
    // the box around the corners of each
    let boxes: Vec<Option<Aabb3>> = faces.iter().map(|f| {
        let mut l = loops.get(f).into_iter().flatten().flat_map(|l| l.coedges()).filter_map(|c| edges.get(*uses.get(c)?)?.ends.as_ref()).flat_map(|n| [&n.start, &n.end]).filter_map(|v| corners.get(v)).map(|p| kern_math::Point3::new(p.x, p.y, p.z)).peekable();
        l.peek().is_some().then(|| Aabb3::from_points(l))
    }).collect();
    let near = 1e-3 + 1e-5 * size;
    let same = |a: f64, b: f64| (a.abs() - b.abs()).abs() < near;
    let kind = |f: &FaceId, h: &FaceInfo| match (all.get(f).and_then(|f| rules.get(&f.surface)).and_then(|s| s.geometry.solved()), &h.kind) {
        (Some(Rule::Plane(_)), k) => matches!(k, FaceKind::Flat { .. }),
        (Some(Rule::Cylinder(c)), FaceKind::Cylinder { r, .. }) => same(c.radius().get(), *r),
        (Some(Rule::Sphere(c)), FaceKind::Sphere { r }) => same(c.radius().get(), *r),
        (Some(Rule::Torus(c)), FaceKind::Torus { major, minor }) => same(c.major_radius().get(), *major) && same(c.minor_radius().get(), *minor),
        // (a face that was spanned between its edges is of no kind)
        (Some(Rule::Cylinder(_) | Rule::Sphere(_) | Rule::Torus(_)), k) => matches!(k, FaceKind::Other),
        _ => true,
    };
    let (given, done, _) = settle(here.len(), has, |i, k| boxes[i].as_ref().is_none_or(|b| within(b, &here[k].bounds, near)) && kind(faces[i], &here[k]));
    (given, (0..has.len()).filter(|i| !done[*i] && has[*i].is_some()).count())
}

/// Whether two faces lie on the same surface, as far as that can be told, and in the same direction.
fn along(f: &FaceInfo, g: &FaceInfo, near: f64) -> bool {
    match (&f.kind, &g.kind) {
        (FaceKind::Flat { normal: p }, FaceKind::Flat { normal: q }) => p.dot(*q) > 0.999 && (at(f.mid) - at(g.mid)).dot(*p).abs() < near,
        (FaceKind::Cylinder { axis: a, r }, FaceKind::Cylinder { axis: b, r: s }) => a.dot(*b).abs() > 0.999 && (r - s).abs() < near && f.convex == g.convex,
        (FaceKind::Cone { axis: a, half_angle: h }, FaceKind::Cone { axis: b, half_angle: j }) => a.dot(*b).abs() > 0.999 && (h.abs() - j.abs()).abs() < 1e-3 && f.convex == g.convex,
        (FaceKind::Sphere { r }, FaceKind::Sphere { r: s }) => (r - s).abs() < near,
        (FaceKind::Torus { major: a, minor: b }, FaceKind::Torus { major: c, minor: d }) => (a - c).abs() < near && (b - d).abs() < near,
        _ => false,
    }
}

/// What the faces of one body have, for the faces of another of the same shape that was built in another way. `has` goes with `from`.
pub fn carried<W: Copy + PartialEq>(from: &[FaceInfo], to: &[FaceInfo], size: f64, has: &[Option<W>]) -> Given<W> {
    let near = 1e-4 * size;
    let is = |f: &FaceInfo, g: &FaceInfo| std::mem::discriminant(&f.kind) == std::mem::discriminant(&g.kind) && (f.area - g.area).abs() < 1e-3 * f.area.max(1e-6) && at(f.mid).dist(at(g.mid)) < near && (f.bounds.size().norm() - g.bounds.size().norm()).abs() < 1e-3 * size
        && match (&f.kind, &g.kind) { (FaceKind::Flat { normal: p }, FaceKind::Flat { normal: q }) => p.dot(*q) > 0.999, _ => true };
    let (mut given, mut done, taken) = settle(to.len(), has, |i, k| is(&from[i], &to[k]));
    // One face there can be several here, and the other way round: then it lies in the other, on the same surface.
    let open: Vec<usize> = (0..from.len()).filter(|i| !done[*i]).collect();
    for (k, g) in to.iter().enumerate().filter(|(k, _)| !taken[*k]) {
        let of = |inside: bool| open.iter().copied().filter(|i| { let (a, b) = if inside { (&from[*i], g) } else { (g, &from[*i]) }; along(&from[*i], g, near) && within(&a.bounds, &b.bounds, near) && a.area < b.area * 1.001 }).collect::<Vec<_>>();
        let (part, whole) = (of(true), of(false));
        let l = if part.iter().map(|i| from[*i].area).sum::<f64>() > 0.99 * g.area { part } else { whole };
        let Some(w) = l.first().map(|i| has[*i]) else { continue };
        if l.iter().any(|i| has[*i] != w) { continue; }
        for i in l { done[i] = true; }
        if let Some(w) = w { given.push((k, w)); }
    }
    (given, (0..has.len()).filter(|i| !done[*i] && has[*i].is_some()).count())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sorted(mut l: Vec<(usize, char)>) -> Vec<(usize, char)> { l.sort_unstable(); l }
    #[test]
    fn faces_find_their_place() {
        let has = [Some('a'), Some('b'), None, Some('c')];
        // the same order, also where a pair could be either
        assert_eq!(settle(4, &has, |_, _| true).0, [(0, 'a'), (1, 'b'), (3, 'c')]);
        // one was turned to the front
        let now = [3, 0, 1, 2];
        assert_eq!(sorted(settle(4, &has, |i, k| now[k] == i).0), [(0, 'c'), (1, 'a'), (2, 'b')]);
        // one fell away behind the first, and the two halves after it lie in order between two that are certain
        let has = [Some('a'), Some('x'), Some('b'), Some('c'), Some('d')];
        let (g, done, _) = settle(4, &has, |i, k| match i { 0 => k == 0, 1 => false, 2 | 3 => k == 1 || k == 2, _ => k == 3 });
        assert_eq!(sorted(g), [(0, 'a'), (3, 'd')]);
        assert_eq!(done, [true, false, false, false, true]);
        // the two are alike in what they have, so it does not matter which is which
        let has = [Some('a'), Some('x'), Some('b'), Some('b'), Some('d')];
        let (g, done, _) = settle(4, &has, |i, k| match i { 0 => k == 0, 1 => false, 2 | 3 => k == 1 || k == 2, _ => k == 3 });
        assert_eq!((sorted(g), done), (vec![(0, 'a'), (1, 'b'), (2, 'b'), (3, 'd')], vec![true, false, true, true, true]));
        // three places for two: one of them is something else
        let (g, done, _) = settle(3, &[Some('b'), Some('b')], |_, _| true);
        assert_eq!((g, done), (vec![], vec![false, false]));
    }

    fn flat(x: [f64; 2], y: [f64; 2], z: f64) -> FaceInfo {
        let p = |x, y| kern_math::Point3::new(x, y, z);
        FaceInfo { kind: FaceKind::Flat { normal: Vec3::Z }, bounds: Aabb3::from_points([p(x[0], y[0]), p(x[1], y[1])]), mid: p(f64::midpoint(x[0], x[1]), f64::midpoint(y[0], y[1])), area: (x[1] - x[0]) * (y[1] - y[0]), convex: None, origin: Default::default(), also: vec![] }
    }
    #[test]
    fn a_face_can_fall_apart_and_grow_together() {
        let (whole, left, right) = (flat([0.0, 10.0], [0.0, 5.0], 0.0), flat([0.0, 4.0], [0.0, 5.0], 0.0), flat([4.0, 10.0], [0.0, 5.0], 0.0));
        let above = flat([0.0, 10.0], [0.0, 5.0], 3.0);
        let two = [left, right, above.clone()];
        assert_eq!(carried(&[above.clone(), whole.clone()], &two, 12.0, &[None, Some('r')]), (vec![(0, 'r'), (1, 'r')], 0));
        assert_eq!(carried(&two, &[whole.clone(), above.clone()], 12.0, &[Some('r'), Some('r'), None]), (vec![(0, 'r')], 0));
        // half of it red is not all of it red
        assert_eq!(carried(&two, &[whole.clone(), above.clone()], 12.0, &[Some('r'), None, None]), (vec![], 1));
        assert_eq!(carried(&two[..1], &[whole, above], 12.0, &[Some('r')]), (vec![], 1));
    }
}

//! Outlines of round faces: the lines along which they turn away from the eye.

use crate::known::{NONE, Skin, Solid};
use crate::solid::Sits;
use crate::space::{Look, On, Space};
use crate::tools::{Map, root, tidy, wrap};
use kern_math::Vec3;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// A face that leans less than this against the line of sight is seen edge-on.
pub(crate) const FLAT: f64 = 1e-7;

/// Two directions at right angles to an axis.
pub(crate) fn across(axis: Vec3) -> (Vec3, Vec3) { let e = axis.any_perp().unwrap_or(Vec3::X); (e, axis.cross(e)) }

/// Whether a point of the exact surface lies on the face, as its triangles tell. On its border either answer may come.
pub(crate) fn holds(s: &Solid, f: &Skin, p: Vec3) -> bool {
    // every corner is told by two angles or an angle and a length, with the point in the middle
    let any = |to: &dyn Fn(Vec3) -> Option<[f64; 2]>, back: &dyn Fn(Vec3) -> bool, tip: Option<Vec3>, two: bool| {
        let e = 1e-7;
        s.tri[f.tris.clone()].iter().any(|t| {
            let at = t.p.map(|i| s.at[i as usize]);
            if at.iter().all(|p| back(*p)) { return false; }
            let mut q = at.map(to);
            let inside = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
                // it lies on the far side of a full turn
                let wide = |k: usize| a[k].max(b[k]).max(c[k]) - a[k].min(b[k]).min(c[k]);
                if wide(0) > PI || (two && wide(1) > PI) { return false; }
                let side = |a: [f64; 2], b: [f64; 2]| { let d = [b[0] - a[0], b[1] - a[1]]; (a[0] * d[1] - a[1] * d[0]) / (d[0].hypot(d[1])).max(1e-300) };
                let (x, y, z) = (side(a, b), side(b, c), side(c, a));
                (x >= -e && y >= -e && z >= -e) || (x <= e && y <= e && z <= e)
            };
            // the tip of a cone has no angle: there it is as wide as the side across from it
            if let (Some(tip), Some(k)) = (tip, q.iter().position(|q| q.is_none())) {
                let h = to(tip).map_or(0.0, |q| q[1]);
                let (Some(a), Some(b)) = (q[(k + 1) % 3], q[(k + 2) % 3]) else { return false };
                return inside([a[0], h], a, b) || inside([a[0], h], b, [b[0], h]);
            }
            let (Some(a), Some(b), Some(c)) = (q[0].take(), q[1].take(), q[2].take()) else { return false };
            inside(a, b, c)
        })
    };
    let around = |o: Vec3, axis: Vec3| { let y = p - o; let e = (y - axis * y.dot(axis)).normalized().unwrap_or(across(axis).0); (e, axis.cross(e), y.dot(axis)) };
    match f.sits {
        Sits::Plane { .. } | Sits::Other => false,
        Sits::Cylinder { o, axis, r } => {
            let (e, t, h) = around(o, axis);
            any(&|x| { let y = x - o; Some([y.dot(t).atan2(y.dot(e)), (y.dot(axis) - h) / r]) }, &|x| (x - o).dot(e) < -0.2 * r, None, false)
        }
        Sits::Cone { tip, axis, .. } => {
            let (e, t, h) = around(tip, axis);
            let k = h.abs().max(1e-9);
            any(&|x| { let y = x - tip; let (a, b) = (y.dot(t), y.dot(e)); if a.hypot(b) < 1e-9 * k && x != tip { None } else if x == tip { Some([0.0, -h / k]) } else { Some([a.atan2(b), (y.dot(axis) - h) / k]) } }, &|x| { let y = x - tip; y.dot(e) < -0.2 * (y - axis * y.dot(axis)).norm() && y.dot(axis).abs() > 1e-9 * k }, Some(tip), false)
        }
        Sits::Sphere { o, r } => {
            let d = (p - o) / r;
            s.tri[f.tris.clone()].iter().any(|t| {
                let [a, b, c] = t.p.map(|i| (s.at[i as usize] - o) / r);
                if a.dot(d) < 0.0 && b.dot(d) < 0.0 && c.dot(d) < 0.0 { return false; }
                let side = |a: Vec3, b: Vec3| { let n = a.cross(b); n.dot(d) / n.norm().max(1e-300) };
                let (x, y, z) = (side(a, b), side(b, c), side(c, a));
                (x >= -1e-7 && y >= -1e-7 && z >= -1e-7) || (x <= 1e-7 && y <= 1e-7 && z <= 1e-7)
            })
        }
        Sits::Torus { o, axis, major, .. } => {
            let (e, t, h) = around(o, axis);
            let w = h.atan2((p - o).dot(e) - major);
            any(&|x| { let y = x - o; let c = y.dot(axis).atan2((y - axis * y.dot(axis)).norm() - major) - w; Some([y.dot(t).atan2(y.dot(e)), (c + PI).rem_euclid(TAU) - PI]) }, &|_| false, None, true)
        }
    }
}

/// The outline of a face, and for every piece whether the face itself leaves it in sight. `marks` are the places on its border where it
/// turns away.
pub(crate) fn outlines(s: &Solid, f: usize, marks: &[Vec3], l: &Look, fine: f64) -> Vec<(Space, bool)> {
    let face = &s.faces[f];
    let near = !face.hollow;
    let (mut out, tol) = (vec![], 1e-9 * (1.0 + face.bounds.size().norm()));
    // straight lines on a cylinder or a cone, from `o` in direction `g`
    let straight = |o: Vec3, g: Vec3, more: Option<f64>, out: &mut Vec<(Space, bool)>| {
        let r = face.sits.bow().min(face.bounds.size().norm());
        let mut k: Vec<f64> = marks.iter().filter(|m| { let y = **m - o; (y - g * y.dot(g)).norm() < 1e-3 * r }).map(|m| (*m - o).dot(g)).chain(more).collect();
        tidy(&mut k, tol);
        let mut last: Option<(f64, f64)> = None;
        for w in k.windows(2) {
            if !holds(s, face, o + g * (w[0] + 0.47 * (w[1] - w[0]))) { continue; }
            match &mut last { Some(p) if p.1 == w[0] => p.1 = w[1], _ => { if let Some((a, b)) = last { out.push((Space::Line { a: o + g * a, b: o + g * b }, near)); } last = Some((w[0], w[1])); } }
        }
        if let Some((a, b)) = last { out.push((Space::Line { a: o + g * a, b: o + g * b }, near)); }
    };
    // a full circle, cut at the marks and where it changes sides
    let circle = |o: Vec3, p: Vec3, q: Vec3, more: &[f64], near: &dyn Fn(f64) -> bool, out: &mut Vec<(Space, bool)>| {
        let r = p.norm();
        let mut k: Vec<f64> = marks.iter().filter(|m| { let y = **m - o; (y.norm() - r).abs() < 1e-3 * r && y.dot(p.cross(q)).abs() < 1e-3 * r * r * r }).map(|m| wrap((*m - o).dot(q).atan2((*m - o).dot(p)))).chain(more.iter().copied()).collect();
        tidy(&mut k, 1e-9);
        let at = |t: f64| o + p * t.cos() + q * t.sin();
        if k.is_empty() { if holds(s, face, at(0.7)) { out.push((Space::Round { o, p, q, from: 0.0, sweep: TAU }, near(0.7))); } return; }
        k.push(k[0] + TAU);
        for w in k.windows(2) { let m = w[0] + 0.47 * (w[1] - w[0]); if w[1] - w[0] > 1e-9 && holds(s, face, at(m)) { out.push((Space::Round { o, p, q, from: w[0], sweep: w[1] - w[0] }, near(m))); } }
    };
    match face.sits {
        Sits::Plane { .. } => {}
        Sits::Cylinder { o, axis, r } => {
            let Some(e) = axis.cross(l.to).normalized().filter(|_| axis.cross(l.to).norm() > FLAT) else { return out };
            for e in [e, -e] { straight(o + e * r, axis, None, &mut out); }
        }
        Sits::Cone { tip, axis, half } => {
            let d = l.to - axis * l.to.dot(axis);
            let Some(u) = d.normalized().filter(|_| d.norm() > FLAT) else { return out };
            let c = half.tan() * axis.dot(l.to) / d.norm();
            if c.abs() >= 1.0 - 1e-12 { return out; }
            let (v, w) = (axis.cross(u), c.acos());
            let at_tip = s.tri[face.tris.clone()].iter().flat_map(|t| t.p).any(|i| s.at[i as usize].dist(tip) < tol * 100.0);
            for w in [w, -w] { straight(tip, axis * half.cos() + (u * w.cos() + v * w.sin()) * half.sin(), at_tip.then_some(0.0), &mut out); }
        }
        Sits::Sphere { o, r } => circle(o, l.right * r, l.up * r, &[], &|_| near, &mut out),
        Sits::Torus { o, axis, major, minor } => {
            let dz = l.to.dot(axis);
            let flat = l.to - axis * dz;
            if dz.abs() <= FLAT {
                let Some(e) = axis.cross(l.to).normalized() else { return out };
                // the inner half of a ring bends towards the line of sight
                for e in [e, -e] { circle(o + e * major, e * minor, axis * minor, &[FRAC_PI_2, 3.0 * FRAC_PI_2], &|t| (t.cos() > 0.0) == near, &mut out); }
                let u = axis.cross(e);
                for k in [minor, -minor] { circle(o + axis * k, e * major, u * major, &[], &|_| near, &mut out); }
                return out;
            }
            let Some(u) = flat.normalized().filter(|_| flat.norm() > FLAT) else {
                let (e, t) = across(axis);
                for r in [major + minor, major - minor] { if r > 0.0 { circle(o, e * r, t * r, &[], &|_| near, &mut out); } }
                return out;
            };
            let (v, h) = (axis.cross(u), flat.norm());
            for turn in [1.0, -1.0] {
                let psi = |t: f64| (-h * t.cos() * turn).atan2(dz * turn);
                let at = |t: f64| { let (e, w) = (u * t.cos() + v * t.sin(), psi(t)); o + e * (major + minor * w.cos()) + axis * (minor * w.sin()) };
                // below zero where it bends towards the line of sight
                let bow = |t: f64| { let (e, g, w) = (u * t.cos() + v * t.sin(), v * t.cos() - u * t.sin(), psi(t)); let (a, b) = (l.to.dot(axis * w.cos() - e * w.sin()), l.to.dot(g)); a * a / minor + b * b * w.cos() / (major + minor * w.cos()) };
                let mut k: Vec<f64> = marks.iter().filter_map(|m| { let y = *m - o; let t = wrap(y.dot(v).atan2(y.dot(u))); (at(t).dist(*m) < 1e-3 * minor).then_some(t) }).collect();
                let n = 96;
                for i in 0..n { let (a, b) = (TAU * i as f64 / n as f64, TAU * (i + 1) as f64 / n as f64); if (bow(a) > 0.0) != (bow(b) > 0.0) { k.push(root(a, b, bow)); } }
                tidy(&mut k, 1e-9);
                let full = k.is_empty();
                if full { k.push(0.0); }
                k.push(k[0] + TAU);
                for w in k.windows(2) {
                    let m = w[0] + 0.47 * (w[1] - w[0]);
                    if w[1] - w[0] < 1e-9 || !holds(s, face, at(m)) { continue; }
                    let n = ((w[1] - w[0]) / 0.13).ceil().max(2.0) as usize;
                    let mut pts = vec![at(w[0])];
                    for i in 0..n { bend(&at, w[0] + (w[1] - w[0]) * i as f64 / n as f64, w[0] + (w[1] - w[0]) * (i + 1) as f64 / n as f64, fine, 12, &mut pts); }
                    if full { let end = pts.len() - 1; pts[end] = pts[0]; }
                    out.push((Space::Run { pts: pts.into(), on: Some(On::Turn { o, axis, major, minor, to: l.to }) }, (bow(m) > 0.0) == near));
                }
            }
        }
        Sits::Other => turned(s, face, marks, l, &mut out),
    }
    out
}

/// Adds the points of a curve after `a` up to `b`, close enough that a chord is never further off than `fine`.
fn bend(at: &dyn Fn(f64) -> Vec3, a: f64, b: f64, fine: f64, deep: u32, out: &mut Vec<Vec3>) {
    let (p, q, m) = (at(a), at(b), 0.5 * (a + b));
    if deep > 0 && at(m).dist(p.lerp(q, 0.5)) > fine { bend(at, a, m, fine, deep - 1, out); bend(at, m, b, fine, deep - 1, out); } else { out.push(q); }
}

/// The outline of a face that is only known by its triangles and what leads out at their corners.
fn turned(s: &Solid, face: &Skin, marks: &[Vec3], l: &Look, out: &mut Vec<(Space, bool)>) {
    // by the side of a triangle on which the line enters and leaves it
    let mut pieces: Vec<([u64; 2], [Vec3; 2], bool)> = vec![];
    let mut ends: Map<u64, [u32; 2]> = Map::default();
    let key = |a: u32, b: u32| if a < b { (a as u64) << 32 | b as u64 } else { (b as u64) << 32 | a as u64 };
    for (i, t) in face.tris.clone().zip(&face.out) {
        let g = t.map(|n| n.dot(l.to));
        let front = g.map(|g| g > FLAT);
        if front == [true; 3] || front == [false; 3] { continue; }
        let (tri, mut cross) = (&s.tri[i], vec![]);
        for k in 0..3 {
            let j = (k + 1) % 3;
            if front[k] == front[j] { continue; }
            // always from the smaller corner, so that both neighbours find the same place
            let (a, b) = if tri.p[k] < tri.p[j] { (k, j) } else { (j, k) };
            let w = (g[a] / (g[a] - g[b])).clamp(0.0, 1.0);
            cross.push((key(tri.p[a], tri.p[b]), s.at[tri.p[a] as usize].lerp(s.at[tri.p[b] as usize], w), if front[k] { j } else { k }));
        }
        let [a, b] = &cross[..] else { continue };
        // along its border the edge itself is the outline
        if a.2 != b.2 && g[a.2].abs() <= FLAT && g[b.2].abs() <= FLAT {
            let k = if (a.2 + 1) % 3 == b.2 { a.2 } else { b.2 };
            if tri.next[k] == NONE || s.tri[tri.next[k] as usize].face != tri.face { continue; }
        }
        if a.1 == b.1 { continue; }
        // whether the side that faces the eye is also nearer to it
        let (p, mut lean) = (tri.p.map(|i| s.at[i as usize]), Vec3::ZERO);
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        for k in 0..3 { lean += n.cross(p[(k + 2) % 3] - p[(k + 1) % 3]) * g[k]; }
        let no = pieces.len() as u32;
        pieces.push(([a.0, b.0], [a.1, b.1], lean.dot(l.to) > 0.0));
        for e in [a.0, b.0] { let v = ends.entry(e).or_insert([NONE; 2]); if v[0] == NONE { v[0] = no } else { v[1] = no } }
    }
    let mut used = vec![false; pieces.len()];
    for first in 0..pieces.len() {
        if used[first] { continue; }
        used[first] = true;
        let mut run = std::collections::VecDeque::from([(pieces[first].1[0], pieces[first].2), (pieces[first].1[1], pieces[first].2)]);
        for back in [false, true] {
            let (mut at, mut edge) = (first as u32, pieces[first].0[if back { 0 } else { 1 }]);
            while let Some(next) = ends.get(&edge).map(|e| if e[0] == at { e[1] } else { e[0] }).filter(|n| *n != NONE && !used[*n as usize]) {
                let q = &pieces[next as usize];
                used[next as usize] = true;
                let k = if q.0[0] == edge { 1 } else { 0 };
                if back { run.push_front((q.1[k], q.2)); } else { run.push_back((q.1[k], q.2)); }
                (at, edge) = (next, q.0[k]);
            }
        }
        // every piece keeps what its triangle says; a change of it cuts the line. A single odd one is noise.
        let mut pts: Vec<Vec3> = run.iter().map(|r| r.0).collect();
        let mut near: Vec<bool> = (0..pts.len() - 1).map(|i| if i < run.len() / 2 { run[i].1 } else { run[i + 1].1 }).collect();
        for i in 1..near.len().saturating_sub(1) { if near[i - 1] == near[i + 1] { near[i] = near[i - 1]; } }
        let reach = face.sag * 4.0 + 0.02 * pts.windows(2).map(|w| w[0].dist(w[1])).fold(0.0, f64::max);
        let n = pts.len() - 1;
        if pts[0] != pts[n] { for k in [0, n] { if let Some(m) = marks.iter().min_by(|a, b| a.dist(pts[k]).total_cmp(&b.dist(pts[k]))).filter(|m| m.dist(pts[k]) < reach) { pts[k] = *m; } } }
        let mut from = 0;
        for i in 1..=near.len() {
            if i < near.len() && near[i] == near[from] { continue; }
            out.push((Space::Run { pts: pts[from..=i].into(), on: None }, near[from]));
            from = i;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_are_followed_closely() {
        let at = |t: f64| Vec3::new(10.0 * t.cos(), 10.0 * t.sin(), t);
        let mut pts = vec![at(0.0)];
        bend(&at, 0.0, 3.0, 1e-3, 12, &mut pts);
        assert!(pts.len() > 30 && pts.windows(2).all(|w| (w[0].lerp(w[1], 0.5).z - 0.5 * (w[0].z + w[1].z)).abs() < 1e-9));
    }
}

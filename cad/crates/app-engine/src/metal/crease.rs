//! Bends without a radius: two flat pieces that meet in a line on both sides of the sheet. Parts from elsewhere are often drawn like that.
use super::forms::See;
use super::*;

/// A sharp bend at an edge between two flat faces.
#[derive(Clone, Copy, Debug)]
pub(super) struct Crease { pub f: usize, pub g: usize, /** How far it is bent, and how much of both faces belongs to the bend: nothing on its inner side. */ pub th: f64, pub trim: f64, /** Where it begins in the flat sheet, the way along it, and the way across. */ pub p: Point2, pub x: Vec2, pub y: Vec2 }

/// By how much the sheet is bent at an edge, if both its sides are. `true` if this is the inner side of it.
pub(super) fn turns(s: &See, e: usize) -> Option<(f64, bool)> {
    let q = &s.edges[e];
    let (EdgeKind::Line { dir }, Sits::Plane { n, .. }, Sits::Plane { n: m, .. }) = (&q.kind, s.all.get(q.faces[0])?.sits, s.all.get(q.faces[1])?.sits) else { return None };
    if q.bend == Joint::Smooth || q.faces[0] == q.faces[1] { return None; }
    let (inside, th) = (q.bend == Joint::Concave, n.dot(m).clamp(-1.0, 1.0).acos());
    if !(1e-4..3.1).contains(&th) { return None; }
    // where the other side has to have its edge
    let at = q.mid - (n + m).normalized()? * (s.t / (0.5 * th).cos());
    let on = |k: usize, want: Vec3| matches!(s.all[k].sits, Sits::Plane { n, .. } if n.dot(want) > 1.0 - 1e-9);
    let line = |k: usize| matches!(s.edges[k].kind, EdgeKind::Line { dir: d } if d.cross(*dir).norm() < 1e-6) && { let p = trace(s.b, k); p.len() == 2 && { let d = p[1] - p[0]; let w = ((at - p[0]).dot(d) / d.norm2()).clamp(0.0, 1.0); (p[0] + d * w).dist(at) < 1e-4 + 2.0 * s.t * f64::from(u8::from((p[0] - at).cross(*dir).norm() < 1e-4)) } };
    let sharp = s.edges.iter().enumerate().any(|(k, o)| o.bend == (if inside { Joint::Convex } else { Joint::Concave }) && (on(o.faces[0], -n) && on(o.faces[1], -m) || on(o.faces[0], -m) && on(o.faces[1], -n)) && line(k));
    // sharp inside and round outside, as many draw it
    let round = || inside && s.all.iter().any(|l| matches!(l.sits, Sits::Cylinder { o, axis, r } if !l.hollow && (r - s.t).abs() < 1e-5 && axis.cross(*dir).norm() < 1e-6 && (o - q.mid).cross(*dir).norm() < 1e-5));
    (sharp || round()).then_some((th, inside))
}

/// Takes from a border what belongs to its sharp bends: their lines go inwards, and what stands beside them goes with them.
pub(super) fn trimmed(ring: Vec<(usize, Bit)>, by: &dyn Fn(usize) -> f64) -> Vec<(usize, Bit)> {
    let n = ring.len();
    let d: Vec<f64> = ring.iter().map(|b| by(b.0)).collect();
    if d.iter().all(|d| *d < 1e-9) { return ring; }
    let way = |b: &Bit| (b.end() - b.start()).normalized().unwrap_or(Vec2::ZERO);
    let shifted = |i: usize| -> Option<(Point2, Vec2)> { let (_, b) = &ring[i]; let w = way(b); matches!(b, Bit::One(Piece::Line { .. })).then(|| (b.start() + w.perp() * d[i], w)) };
    let mut out: Vec<(usize, Bit)> = ring.clone();
    let mut gaps: Vec<(usize, Bit)> = vec![];
    for i in 0..n {
        let j = (i + 1) % n;
        if d[i] < 1e-9 && d[j] < 1e-9 { continue; }
        let was = ring[i].1.end();
        let (a, b) = match (shifted(i), shifted(j)) {
            (Some((p, u)), Some((q, v))) => {
                let c = u.cross(v);
                if c.abs() > 1e-6 { let m = p + u * ((q - p).cross(v) / c); (m, m) } else { let (a, b) = (was + u.perp() * d[i], was + v.perp() * d[j]); if a.dist(b) > 1e-7 { gaps.push((i, Bit::One(Piece::Line { a, b }))); } (a, b) }
            }
            (Some((p, u)), None) => { let m = cut(&mut out[j].1, p, u, true); (m, m) }
            (None, Some((q, v))) => { let m = cut(&mut out[i].1, q, v, false); (m, m) }
            _ => (was, was),
        };
        end(&mut out[i].1, a, false);
        end(&mut out[j].1, b, true);
    }
    for (k, (i, b)) in gaps.into_iter().enumerate() { out.insert(i + 1 + k, (usize::MAX, b)); }
    out
}
fn end(b: &mut Bit, p: Point2, first: bool) {
    match b {
        Bit::One(Piece::Line { a, b } | Piece::Arc { a, b, .. }) => if first { *a = p } else { *b = p },
        Bit::Run(l) => { let n = l.len(); if first { l[0] = p } else { l[n - 1] = p } }
        _ => {}
    }
}
/// Where a curve meets a line near one of its ends; what lies beyond is taken off.
fn cut(b: &mut Bit, p: Point2, u: Vec2, first: bool) -> Point2 {
    let was = if first { b.start() } else { b.end() };
    match b {
        Bit::One(Piece::Arc { c, r, .. }) => { let m = p + u * (*c - p).dot(u); let h = (*r * *r - c.dist(m).powi(2)).max(0.0).sqrt(); let (x, y) = (m + u * h, m - u * h); if x.dist(was) < y.dist(was) { x } else { y } }
        Bit::Run(l) => {
            if !first { l.reverse(); }
            let side = |q: Point2| u.cross(q - p);
            let from = side(l[0]);
            let at = match l.iter().position(|q| side(*q) * from <= 0.0) { Some(i) if i > 0 => { let (a, b) = (l[i - 1], l[i]); let m = a + (b - a) * (side(a) / (side(a) - side(b))); l.drain(..i - 1); l[0] = m; if l.len() > 2 && l[0].dist(l[1]) < 1e-9 { l.remove(0); } m } _ => p + u * (was - p).dot(u) };
            if !first { l.reverse(); }
            at
        }
        _ => p + u * (was - p).dot(u),
    }
}

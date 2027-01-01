//! A view filled as light falls on it: flat faces as a whole and round ones as triangles, from the furthest to the nearest, in an order
//! in which none covers what is in front of it.

use crate::solid::Sits;
use crate::solids::Solids;
use crate::space::Look;
use crate::tools::{Map, spread};
use crate::trace::{Rect, Trace, area};
use kern_math::{Aabb3, Vec2, Vec3};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// A triangle of a view: its corners, its depth as `w + g · p`, how bright it is, and which triangles are painted together with it.
struct Tile { p: [Vec2; 3], w: f64, g: Vec2, light: f64, with: u32 }

/// Something to fill, and how bright it is between 0 and 1.
pub(crate) struct Paint { pub edge: Vec<Vec2>, pub light: f64 }

/// One line around a face and all of its holes: from the border to each hole and back again.
fn around(mut loops: Vec<Vec<Trace>>, tol: f64) -> Vec<Vec2> {
    loops.sort_by(|a, b| area(b).abs().total_cmp(&area(a).abs()));
    let mut out: Vec<Vec2> = vec![];
    for (i, l) in loops.iter().enumerate() {
        let mut p: Vec<Vec2> = vec![];
        for t in l { p.pop(); p.extend(t.points(tol)); }
        if (area(l) > 0.0) != (i == 0) { p.reverse(); }
        out.extend(p);
        if i > 0 { out.push(out[0]); }
    }
    out
}
impl Tile { fn depth(&self, q: Vec2) -> f64 { self.w + self.g.dot(q) } }

/// The middle of what two triangles have in common, if that is more than a line.
fn common(a: &[Vec2; 3], b: &[Vec2; 3], least: f64) -> Option<Vec2> {
    let mut p: Vec<Vec2> = a.to_vec();
    for i in 0..3 {
        let (u, v) = (b[i], b[(i + 1) % 3]);
        let side = |q: Vec2| (v - u).cross(q - u);
        let mut out = Vec::with_capacity(p.len() + 1);
        for j in 0..p.len() {
            let (x, y) = (p[j], p[(j + 1) % p.len()]);
            let (s, t) = (side(x), side(y));
            if s >= 0.0 { out.push(x); }
            if (s > 0.0 && t < 0.0) || (s < 0.0 && t > 0.0) { out.push(x.lerp(y, s / (s - t))); }
        }
        p = out;
        if p.len() < 3 { return None; }
    }
    let (mut area, mut mid) = (0.0, Vec2::ZERO);
    for i in 1..p.len() - 1 { let k = (p[i] - p[0]).cross(p[i + 1] - p[0]); area += k; mid = mid + (p[0] + p[i] + p[i + 1]) * (k / 3.0); }
    (area > least).then(|| mid * (1.0 / area))
}

/// `tol` is how far the border of a flat face may be off.
pub(crate) fn paints(all: &Solids, l: &Look, tol: f64) -> Vec<Paint> {
    let (mut t, whole) = tiles(all, l);
    if t.len() > MANY { t = shown(t, whole.len(), 5.0 * tol); }
    let mut done = vec![false; whole.len()];
    order(t, whole.len()).into_iter().filter_map(|t| match whole.get(t.with as usize) {
        None => Some(Paint { edge: t.p.to_vec(), light: t.light }),
        Some((b, f)) => (!std::mem::replace(&mut done[t.with as usize], true)).then(|| crate::flat::rings(&all.all[*b], *f, l).ok().map(|r| Paint { edge: around(r, tol), light: t.light }))?,
    }).filter(|p| p.edge.len() > 2).collect()
}

/// With more triangles than this, those that nobody can see are left out before the rest is put in order.
const MANY: usize = 40_000;

/// Only what is in front somewhere, looked up at places `step` apart. On the paper that is a tenth of a millimetre: less than any line is thick.
fn shown(t: Vec<Tile>, whole: usize, step: f64) -> Vec<Tile> {
    let on = Rect::of(t.iter().flat_map(|t| t.p));
    let step = step.max((on.w() * on.h() / 3e7).sqrt()).max(1e-12);
    let (nx, ny) = ((on.w() / step).ceil() as usize + 1, (on.h() / step).ceil() as usize + 1);
    // every band of rows by itself
    const ROWS: usize = 64;
    let bands = ny.div_ceil(ROWS);
    let mut of: Vec<Vec<u32>> = vec![vec![]; bands];
    let row = |y: f64| ((y - on.min.y) / step).clamp(0.0, ny as f64 - 1.0) as usize;
    for (i, t) in t.iter().enumerate() { let b = Rect::of(t.p); for l in &mut of[row(b.min.y) / ROWS..=row(b.max.y) / ROWS] { l.push(i as u32); } }
    let found = spread(bands, 1, |b| {
        let mut near = vec![(f64::NEG_INFINITY, u32::MAX); nx * ROWS];
        for &i in &of[b] {
            let t = &t[i as usize];
            let on_y = |p: f64| on.min.y + p * step;
            let r = Rect::of(t.p);
            for y in (row(r.min.y)).max(b * ROWS)..=(row(r.max.y)).min((b + 1) * ROWS - 1) {
                let v = on_y(y as f64);
                // where the row crosses the triangle
                let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                for j in 0..3 {
                    let (p, q) = (t.p[j], t.p[(j + 1) % 3]);
                    if (p.y <= v) != (q.y <= v) { let x = p.x + (q.x - p.x) * ((v - p.y) / (q.y - p.y)); lo = lo.min(x); hi = hi.max(x); }
                }
                if lo > hi { continue; }
                let (a, z) = (((lo - on.min.x) / step).ceil().max(0.0) as usize, ((hi - on.min.x) / step).floor());
                if z < 0.0 { continue; }
                for x in a..=(z as usize).min(nx - 1) {
                    let d = t.depth(Vec2::new(on.min.x + x as f64 * step, v));
                    let n = &mut near[(y - b * ROWS) * nx + x];
                    if d > n.0 { *n = (d, i); }
                }
            }
        }
        let mut l: Vec<u32> = near.into_iter().map(|n| n.1).filter(|i| *i != u32::MAX).collect();
        l.sort_unstable();
        l.dedup();
        l
    });
    let mut keep = vec![false; t.len()];
    let mut face = vec![false; whole];
    for i in found.into_iter().flatten() { keep[i as usize] = true; if let Some(f) = face.get_mut(t[i as usize].with as usize) { *f = true; } }
    t.into_iter().zip(keep).filter(|(t, k)| *k || face.get(t.with as usize) == Some(&true)).map(|x| x.0).collect()
}

/// A flat face that parts of other bodies may stick through: a place on it, what leads out of it, and the box around it.
type Blade = (Vec3, Vec3, Aabb3);
/// The pieces of a triangle on both sides of every flat face it runs through. A painter cannot put one piece both before and behind.
fn split(t: [Vec3; 3], by: &[&Blade], eps: f64) -> Vec<[Vec3; 3]> {
    let mut l = vec![t];
    for (o, n, on) in by {
        let mut out = Vec::with_capacity(l.len());
        for t in l {
            let d = t.map(|p| (p - *o).dot(*n));
            if !(d.iter().any(|d| *d > eps) && d.iter().any(|d| *d < -eps)) || !Aabb3::from_points(t).intersects(&on.inflate(eps)) { out.push(t); continue; }
            for s in [1.0, -1.0] {
                let mut p: Vec<Vec3> = vec![];
                for i in 0..3 {
                    let j = (i + 1) % 3;
                    if d[i] * s >= 0.0 { p.push(t[i]); }
                    if d[i] * d[j] < 0.0 { p.push(t[i].lerp(t[j], d[i] / (d[i] - d[j]))); }
                }
                for i in 2..p.len() { out.push([p[0], p[i - 1], p[i]]); }
            }
        }
        l = out;
    }
    l
}

/// All triangles that look at the eye, and the flat faces that are painted in one piece, by body and face.
fn tiles(all: &Solids, l: &Look) -> (Vec<Tile>, Vec<(usize, usize)>) {
    let light = Vec3::new(-0.45, 0.65, 0.75).normalized().unwrap_or(Vec3::Z);
    let (mut out, mut whole): (Vec<Tile>, Vec<(usize, usize)>) = (vec![], vec![]);
    let eps = 1e-7 * all.bounds().size().norm() + 1e-9;
    let blades: Vec<Vec<Blade>> = if all.len() < 2 { vec![vec![]] } else { all.all.iter().map(|s| s.faces.iter().filter_map(|f| if let Sits::Plane { o, n } = f.sits && n.dot(l.to) > 1e-6 && !f.tris.is_empty() { Some((o, n, f.bounds)) } else { None }).collect()).collect() };
    for (b, s) in all.all.iter().enumerate() {
        let by: Vec<&Blade> = blades.iter().enumerate().filter(|(o, _)| *o != b && all.all[*o].bounds.intersects(&s.bounds.inflate(eps))).flat_map(|q| q.1).filter(|q| q.2.intersects(&s.bounds.inflate(eps))).collect();
        let runs = |t: &[Vec3; 3]| by.iter().any(|q| { let d = t.map(|p| (p - q.0).dot(q.1)); d.iter().any(|d| *d > eps) && d.iter().any(|d| *d < -eps) && Aabb3::from_points(*t).intersects(&q.2.inflate(eps)) });
        let mut no = vec![u32::MAX; s.faces.len()];
        for (i, f) in s.faces.iter().enumerate() { if f.sits.is_plane() && !f.tris.is_empty() && !s.open && !(!by.is_empty() && s.tri[f.tris.clone()].iter().any(|t| runs(&t.p.map(|i| s.at[i as usize])))) && crate::flat::rings(s, i, l).is_ok_and(|r| !r.is_empty()) { no[i] = whole.len() as u32; whole.push((b, i)); } }
        let made = spread(s.tri.len(), 4096, |i| {
            let [a, b, c] = s.tri[i].p.map(|i| s.at[i as usize]);
            let n = (b - a).cross(c - a).normalized()?;
            let lean = n.dot(l.to);
            let two = lean < 0.0 && s.open;
            // from its side nothing shows, and what is left of its border by rounding can be anything
            if lean.abs() < 1e-4 || (lean < 0.0 && !two) { return None; }
            let n = if two { -n } else { n };
            let (x, y, z) = (n.dot(l.right), n.dot(l.up), n.dot(l.to));
            let g = Vec2::new(-x / z, -y / z);
            let light = (x * light.x + y * light.y + z * light.z).max(0.0);
            Some(split([a, b, c], &by, eps).into_iter().map(|t| {
                let p = t.map(|p| l.at(p));
                let p = if two { [p[0], p[2], p[1]] } else { p };
                Tile { w: l.near(a) - g.dot(l.at(a)), p, g, light, with: no[s.tri[i].face as usize] }
            }).collect::<Vec<_>>())
        });
        out.extend(made.into_iter().flatten().flatten());
    }
    (out, whole)
}

/// From back to front. Triangles that are painted together count as one, and only the last of them is given back.
fn order(t: Vec<Tile>, whole: usize) -> Vec<Tile> {
    let n = t.len();
    // the number of what is painted: whole faces first, then single triangles
    let of: Vec<u32> = t.iter().enumerate().map(|(i, t)| if t.with == u32::MAX { (whole + i) as u32 } else { t.with }).collect();
    let many = whole + n;
    if n < 2 { return t; }
    let boxes: Vec<Rect> = t.iter().map(|t| Rect::of(t.p)).collect();
    let all = boxes.iter().fold(Rect::EMPTY, |a, b| a.with(b));
    let k = ((n as f64).sqrt().ceil() as usize).clamp(1, 512);
    let (w, h) = (all.w().max(1e-9) / k as f64, all.h().max(1e-9) / k as f64);
    let cell = |p: Vec2| (((p.x - all.min.x) / w).clamp(0.0, k as f64 - 1.0) as usize, ((p.y - all.min.y) / h).clamp(0.0, k as f64 - 1.0) as usize);
    let mut cells: Vec<Vec<u32>> = vec![vec![]; k * k];
    for (i, b) in boxes.iter().enumerate() { let (a, c) = (cell(b.min), cell(b.max)); for y in a.1..=c.1 { for x in a.0..=c.0 { cells[y * k + x].push(i as u32); } } }
    let least = 1e-9 * all.w() * all.h();
    // which one has to come before which
    let pairs = spread(cells.len(), 64, |c| {
        let mut out: Vec<(u32, u32)> = vec![];
        for (i, a) in cells[c].iter().enumerate() { for b in &cells[c][i + 1..] {
            let (p, q) = (&boxes[*a as usize], &boxes[*b as usize]);
            if !p.meets(q) { continue; }
            // only in the cell where what they share begins, so that no pair comes twice
            let from = cell(p.min.max(q.min));
            if from.1 * k + from.0 != c { continue; }
            let (x, y) = (&t[*a as usize], &t[*b as usize]);
            if of[*a as usize] == of[*b as usize] { continue; }
            let Some(m) = common(&x.p, &y.p, least) else { continue };
            if x.depth(m) < y.depth(m) { out.push((*a, *b)); } else { out.push((*b, *a)); }
        } }
        out
    });
    let (mut after, mut before): (Map<u32, Vec<u32>>, Vec<u32>) = (Map::default(), vec![0; many]);
    let mut pairs: Vec<(u32, u32)> = pairs.into_iter().flatten().map(|(a, b)| (of[a as usize], of[b as usize])).collect();
    pairs.sort_unstable();
    pairs.dedup();
    for (a, b) in pairs { after.entry(a).or_default().push(b); before[b as usize] += 1; }
    let (mut deep, mut there) = (vec![f64::INFINITY; many], vec![false; many]);
    for (t, o) in t.iter().zip(&of) { let d = &mut deep[*o as usize]; *d = d.min(t.depth((t.p[0] + t.p[1] + t.p[2]) * (1.0 / 3.0))); there[*o as usize] = true; }
    let key = |i: u32| Reverse(((deep[i as usize] * 1e6) as i64, i));
    let mut free: BinaryHeap<Reverse<(i64, u32)>> = (0..many as u32).filter(|i| there[*i as usize] && before[*i as usize] == 0).map(key).collect();
    let mut rest: BinaryHeap<Reverse<(i64, u32)>> = (0..many as u32).filter(|i| there[*i as usize]).map(key).collect();
    let mut done = vec![false; many];
    let mut out = Vec::with_capacity(n);
    loop {
        // three triangles can cover each other in a ring: then the furthest goes first
        let Some(Reverse((_, i))) = free.pop().or_else(|| rest.pop()) else { break };
        if std::mem::replace(&mut done[i as usize], true) { continue; }
        out.push(i);
        for j in after.get(&i).into_iter().flatten() { let b = &mut before[*j as usize]; *b = b.saturating_sub(1); if *b == 0 && !done[*j as usize] { free.push(key(*j)); } }
    }
    let mut by: Vec<Option<Tile>> = (0..many).map(|_| None).collect();
    for (t, o) in t.into_iter().zip(of) { by[o as usize] = Some(t); }
    out.into_iter().filter_map(|i| by[i as usize].take()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::*;

    #[test]
    fn what_is_left_out_is_not_seen() {
        let mut rnd = Rnd(9);
        for (name, b) in zoo() {
            let all = Solids::new(std::slice::from_ref(&b));
            let l = rnd.look();
            let (t, whole) = tiles(&all, &l);
            let on = Rect::of(t.iter().flat_map(|t| t.p));
            let step = on.w().max(on.h()) / 800.0;
            let few = shown(tiles(&all, &l).0, whole.len(), step);
            assert!(!few.is_empty() && few.len() <= t.len(), "{name}");
            let near = |l: &[Tile], q: Vec2| l.iter().filter(|t| (0..3).all(|i| (t.p[(i + 1) % 3] - t.p[i]).cross(q - t.p[i]) >= 0.0)).map(|t| t.depth(q)).fold(f64::NEG_INFINITY, f64::max);
            let mut off = 0;
            for _ in 0..500 {
                let q = v2(rnd.between(on.min.x, on.max.x), rnd.between(on.min.y, on.max.y));
                let (a, b) = (near(&t, q), near(&few, q));
                if a.is_finite() && !(a - b).abs().le(&1e-6) { off += 1; }
            }
            // only slivers thinner than a step may go
            assert!(off <= 10, "{name}: {off} of 500 places changed");
        }
    }

    #[test]
    fn nothing_covers_what_is_in_front_of_it() {
        let mut rnd = Rnd(5);
        for (name, b) in zoo() {
            let all = Solids::new(std::slice::from_ref(&b));
            let l = rnd.look();
            let (t, whole) = tiles(&all, &l);
            assert!(!t.is_empty(), "{name}");
            assert!(paints(&all, &l, 0.01).len() <= t.len());
            // at every place the last one that is painted is the nearest one
            let parts = tiles(&all, &l).0;
            let t: Vec<Tile> = order(t, whole.len()).into_iter().flat_map(|t| if t.with == u32::MAX { vec![t] } else { parts.iter().filter(|p| p.with == t.with).map(|p| Tile { ..*p }).collect() }).collect();
            let on = Rect::of(t.iter().flat_map(|t| t.p));
            for _ in 0..400 {
                let q = v2(rnd.between(on.min.x, on.max.x), rnd.between(on.min.y, on.max.y));
                let here: Vec<&Tile> = t.iter().filter(|t| (0..3).all(|i| (t.p[(i + 1) % 3] - t.p[i]).cross(q - t.p[i]) > 0.0)).collect();
                let Some(last) = here.last() else { continue };
                let best = here.iter().map(|t| t.depth(q)).fold(f64::NEG_INFINITY, f64::max);
                assert!(best - last.depth(q) < 1e-3, "{name}: {best} {}", last.depth(q));
            }
        }
    }
}

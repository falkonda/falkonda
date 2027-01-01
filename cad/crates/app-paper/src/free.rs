//! Pulled apart, a part can still stand behind another one. Here it goes further out until it is seen from the usual corner.

use crate::solids::Solids;
use crate::space::Look;
use crate::tools::spread;
use kern_math::{Vec2, Vec3};

/// So many squares the longer side of the picture has.
const FINE: f64 = 700.0;
/// So much of a part has to show, of what would show if it stood alone.
const SHOWS: f64 = 0.6;

/// A coarse picture that knows for every square how near to the eye something is.
struct Near { w: usize, h: usize, o: Vec2, k: f64, z: Vec<f64> }
impl Near {
    /// Goes through the squares a body covers, moved by `by`. What lies off the picture is left out.
    fn walk(&self, tris: &[[(Vec2, f64); 3]], by: (Vec2, f64), mut f: impl FnMut(usize, f64)) {
        for t in tris {
            let [a, b, c] = t.map(|(p, z)| ((p + by.0 - self.o) * self.k, z + by.1));
            let turn = (b.0 - a.0).cross(c.0 - a.0);
            // only what looks at the eye
            if !(turn > 1e-12) { continue; }
            let span = |x: [f64; 3], n: usize| { let (lo, hi) = (x[0].min(x[1]).min(x[2]), x[0].max(x[1]).max(x[2])); ((lo - 0.5).ceil().max(0.0) as usize, ((hi - 0.5).floor() + 1.0).clamp(0.0, n as f64) as usize) };
            let (x, y) = (span([a.0.x, b.0.x, c.0.x], self.w), span([a.0.y, b.0.y, c.0.y], self.h));
            for j in y.0..y.1 { for i in x.0..x.1 {
                let q = Vec2::new(i as f64 + 0.5, j as f64 + 0.5);
                let (u, v) = ((q - a.0).cross(c.0 - a.0) / turn, (b.0 - a.0).cross(q - a.0) / turn);
                if u >= 0.0 && v >= 0.0 && u + v <= 1.0 { f(j * self.w + i, a.1 + (b.1 - a.1) * u + (c.1 - a.1) * v); }
            } }
        }
    }
}

/// How far bodies have to go beyond where they stand, by their place in the list, so that every part is seen from the usual corner.
pub(crate) fn further(far: &Solids, went: &[Vec3]) -> Vec<(usize, Vec3)> {
    let look = Look::iso();
    let seen = far.fronts(&look);
    let mut lost: Vec<u64> = vec![];
    for s in &far.all { if !lost.contains(&s.part) && !seen.iter().any(|x| x.0 == s.part) { lost.push(s.part); } }
    if lost.is_empty() { return vec![]; }
    let tris: Vec<Vec<[(Vec2, f64); 3]>> = spread(far.all.len(), 1, |b| { let s = &far.all[b]; s.tri.iter().map(|t| t.p.map(|i| { let p = s.at[i as usize]; (look.at(p), look.near(p)) })).collect() });
    let size = far.bounds().size().norm();
    let on = crate::trace::Rect::of(tris.iter().flatten().flatten().map(|p| p.0));
    // room around it for what goes further out
    let on = on.grown(0.3 * on.w().max(on.h()));
    let k = FINE / on.w().max(on.h()).max(1e-9);
    let mut out: Vec<(usize, Vec3)> = vec![];
    for part in lost {
        // bodies that are one piece go together; where a part is there several times, the one that comes free most easily goes
        let mut pieces: Vec<Vec<usize>> = vec![];
        for (i, s) in far.all.iter().enumerate().filter(|(_, s)| s.part == part) {
            match pieces.iter_mut().find(|l| s.piece.is_some() && far.all[l[0]].piece == s.piece) { Some(l) => l.push(i), None => pieces.push(vec![i]) }
        }
        let best = spread(pieces.len(), 1, |n| {
            let own = &pieces[n];
            let mut near = Near { w: (on.w() * k).ceil() as usize + 1, h: (on.h() * k).ceil() as usize + 1, o: on.min, k, z: vec![] };
            let mut z = vec![f64::NEG_INFINITY; near.w * near.h];
            for (b, t) in tris.iter().enumerate().filter(|(b, _)| !own.contains(b)) {
                let by = out.iter().find(|x| x.0 == b).map_or(Vec3::ZERO, |x| x.1);
                near.walk(t, (look.at(by), look.near(by)), |i, d| z[i] = z[i].max(d));
            }
            near.z = z;
            let way = went[own[0]].normalized();
            let mut dirs: Vec<(Vec3, f64)> = way.map(|d| (d, 0.0)).into_iter().collect();
            // another way than its own only where that is much shorter
            dirs.extend([Vec3::Z, -Vec3::Z, Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y].map(|d| (d, 0.3)));
            let mut best: Option<(f64, Vec3)> = None;
            for (d, more) in dirs { for step in 1..=16 {
                let far = 0.025 * step as f64;
                let cost = far + more;
                if best.is_some_and(|b| b.0 <= cost) { break; }
                let v = d * (far * size);
                let by = (look.at(v), look.near(v));
                let mut on = std::collections::HashMap::new();
                for b in own { near.walk(&tris[*b], by, |i, d| { let e = on.entry(i).or_insert(d); *e = e.max(d); }); }
                let (all, free) = (on.len(), on.iter().filter(|(i, d)| **d >= near.z[**i]).count());
                let covers = on.iter().filter(|(i, d)| near.z[**i].is_finite() && **d >= near.z[**i]).count();
                if all == 0 || (free as f64) < SHOWS * all as f64 { continue; }
                // it should not stand in front of others now
                let cost = cost + 0.5 * covers as f64 / all as f64;
                if best.is_none_or(|b| cost < b.0) { best = Some((cost, v)); }
            } }
            best.map(|b| (b.0, own.clone(), b.1))
        });
        if let Some((_, own, v)) = best.into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0)) { out.extend(own.into_iter().map(|i| (i, v))); }
    }
    out
}

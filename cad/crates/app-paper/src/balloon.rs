//! The numbers of the parts, in circles around a view, each with a line to its part.

use crate::figure::Slab;
use crate::room::{Room, crossing};
use crate::solids::Solids;
use crate::space::Look;
use crate::tools::spread;
use crate::trace::{Rect, polar};
use kern_math::Vec2;
use std::f64::consts::TAU;
use std::sync::Arc;

/// A number, counted from 0: where its circle stands, and the place on the part its line leads to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Balloon { pub no: usize, pub at: Vec2, pub spot: Vec2 }

/// How large the circles are, for lines of 0.5 mm.
pub(crate) const RADIUS: f64 = 5.0;
const STEP: f64 = 13.0;

impl Balloon {
    /// The line from the circle to the part.
    pub(crate) fn line(&self, k: f64) -> (Vec2, Vec2) { let d = (self.spot - self.at).normalized().unwrap_or(Vec2::new(0.0, 1.0)); (self.at + d * (RADIUS * k), self.spot) }
    pub(crate) fn slab(&self, k: f64) -> Slab { slab(self.at, k) }
}
fn slab(c: Vec2, k: f64) -> Slab { let r = (RADIUS + 0.6) * k; Slab { c, w: r, h: r, turn: 0.0 } }

impl Solids {
    /// A place on every part, by its number, where one sees that part from the front. A part that is hidden has none.
    pub(crate) fn fronts(&self, l: &Look) -> Arc<Vec<(u64, Vec2)>> {
        let lock = || self.seats.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = lock().iter().find(|x| x.0 == *l) { return f.1.clone(); }
        let flat: Vec<Vec<(Vec2, f64)>> = self.all.iter().map(|s| spread(s.at.len(), 8192, |i| (l.at(s.at[i]), l.near(s.at[i])))).collect();
        // the depth of a triangle at a place inside of it
        let deep = |b: usize, i: usize, q: Vec2| -> Option<f64> {
            let [x, y, z] = self.all[b].tri[i].p.map(|i| flat[b][i as usize]);
            let turn = (y.0 - x.0).cross(z.0 - x.0);
            if turn.abs() < 1e-12 { return None; }
            let (u, v) = ((q - x.0).cross(z.0 - x.0) / turn, (y.0 - x.0).cross(q - x.0) / turn);
            (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| x.1 + (y.1 - x.1) * u + (z.1 - x.1) * v)
        };
        let mut parts: Vec<u64> = vec![];
        for s in &self.all { if !parts.contains(&s.part) { parts.push(s.part); } }
        let size = self.bounds().size().norm();
        let on: Vec<Rect> = flat.iter().map(|f| Rect::of(f.iter().map(|p| p.0))).collect();
        let found = spread(parts.len(), 1, |n| {
            // the middles of the largest triangles that look at the eye, until one of them has nothing in front
            let mut best: Vec<(f64, usize, usize)> = vec![];
            for (b, s) in self.all.iter().enumerate().filter(|(_, s)| s.part == parts[n]) {
                for (i, t) in s.tri.iter().enumerate() {
                    let [x, y, z] = t.p.map(|i| flat[b][i as usize].0);
                    let area = (y - x).cross(z - x);
                    // a face seen from its side has an area only by rounding
                    if !(area > 1e-9 * size * size) || (best.len() >= 24 && area <= best[23].0) { continue; }
                    let at = best.partition_point(|o| o.0 >= area);
                    best.insert(at, (area, b, i));
                    best.truncate(24);
                }
            }
            best.into_iter().find_map(|(_, b, i)| {
                let [x, y, z] = self.all[b].tri[i].p.map(|i| flat[b][i as usize]);
                let (q, w) = ((x.0 + y.0 + z.0) * (1.0 / 3.0), (x.1 + y.1 + z.1) / 3.0);
                let free = self.all.iter().enumerate().filter(|(o, _)| on[*o].has(q)).all(|(o, s)| (0..s.tri.len()).all(|j| deep(o, j, q).is_none_or(|d| d <= w + 1e-6 * size)));
                free.then_some(q)
            })
        });
        let out = Arc::new(parts.into_iter().zip(found).filter_map(|(p, q)| Some((p, q?))).collect::<Vec<_>>());
        let mut all = lock();
        if all.len() >= 8 { all.remove(0); }
        all.push((*l, out.clone()));
        out
    }
}

/// Pushes numbers that stand in order apart until none is closer than `least` to the next one.
fn apart(t: &mut [f64], least: f64, round: Option<f64>) {
    let n = t.len();
    for _ in 0..400 {
        let mut moved = false;
        for i in 0..n {
            let j = (i + 1) % n;
            if j == 0 && (round.is_none() || n < 2) { continue; }
            let d = t[j] - t[i] + if j == 0 { round.unwrap_or(0.0) } else { 0.0 };
            if d < least - 1e-6 { let x = 0.5 * (least - d) + 1e-6; t[i] -= x; t[j] += x; moved = true; }
        }
        if !moved { return; }
    }
}

/// Where the circles go: in a row above or below the view or beside it, else around it. No line crosses another one.
pub(crate) fn balloons(mut spots: Vec<(usize, Vec2)>, on: &Rect, k: f64, room: &Room) -> Vec<Balloon> {
    let n = spots.len();
    if n == 0 { return vec![]; }
    let m = on.mid();
    let mut ways: Vec<Vec<Balloon>> = vec![];
    for level in [true, false] {
        let (along, across): (fn(Vec2) -> f64, fn(f64, f64) -> Vec2) = if level { (|p| p.x, |u, t| Vec2::new(u, t)) } else { (|p| p.y, |u, t| Vec2::new(t, u)) };
        let long = if level { on.w() } else { on.h() };
        if (n - 1) as f64 * STEP * k > long + 40.0 * k { continue; }
        spots.sort_by(|a, b| along(a.1).total_cmp(&along(b.1)));
        // a little aside, so that no line runs upright beside those of the part
        let mut u: Vec<f64> = spots.iter().map(|s| { let x = along(s.1); x + if x < along(m) - 1e-6 { -8.0 } else { 8.0 } * k }).collect();
        apart(&mut u, STEP * k, None);
        let (lo, hi) = if level { (on.min.y, on.max.y) } else { (on.min.x, on.max.x) };
        for far in [16.0, 26.0] { for t in if level { [lo - far * k, hi + far * k] } else { [hi + far * k, lo - far * k] } { ways.push(spots.iter().zip(&u).map(|(s, u)| Balloon { no: s.0, at: across(*u, t), spot: s.1 }).collect()); } }
    }
    let r = Vec2::new(0.5 * on.w() + 14.0 * k, 0.5 * on.h() + 14.0 * k);
    let turn = |p: Vec2| ((p.y - m.y) / r.y).atan2((p.x - m.x) / r.x);
    spots.sort_by(|a, b| turn(a.1).total_cmp(&turn(b.1)));
    let mut t: Vec<f64> = spots.iter().map(|s| turn(s.1)).collect();
    apart(&mut t, (STEP * k / r.x.min(r.y)).min(TAU / n as f64), Some(TAU));
    // beside the corners the oval runs through the view, so there it goes around the corner
    let (w, h) = (0.5 * on.w() + 10.0 * k, 0.5 * on.h() + 10.0 * k);
    let out = |t: f64| { let d = Vec2::new(r.x * polar(1.0, t).x, r.y * polar(1.0, t).y); d * (w / d.x.abs()).min(h / d.y.abs()).max(1.0) };
    ways.push(spots.iter().zip(t).map(|(s, t)| Balloon { no: s.0, at: m + out(t), spot: s.1 }).collect());
    // many of them go around at the same distance from each other
    if n > 12 {
        let (w, h) = (on.w() + 30.0 * k, on.h() + 30.0 * k);
        let long = 2.0 * (w + h);
        let o = m - Vec2::new(0.5 * w, 0.5 * h);
        // where the line from the middle through a place meets the box, as a way along it from the upper left corner on
        let way = |p: Vec2| {
            let d = p - m;
            let q = d * (0.5 * w / d.x.abs().max(1e-9)).min(0.5 * h / d.y.abs().max(1e-9)) + Vec2::new(0.5 * w, 0.5 * h);
            if q.y < 1e-6 * h { q.x } else if q.x > w * (1.0 - 1e-6) { w + q.y } else if q.y > h * (1.0 - 1e-6) { w + h + w - q.x } else { 2.0 * w + h + h - q.y }
        };
        let on = |u: f64| { let u = u.rem_euclid(long); o + if u < w { Vec2::new(u, 0.0) } else if u < w + h { Vec2::new(w, u - w) } else if u < 2.0 * w + h { Vec2::new(w - (u - w - h), h) } else { Vec2::new(0.0, h - (u - 2.0 * w - h)) } };
        let mut l: Vec<(usize, Vec2, f64)> = spots.iter().map(|s| (s.0, s.1, way(s.1))).collect();
        l.sort_by(|a, b| a.2.total_cmp(&b.2));
        let mut u: Vec<f64> = l.iter().map(|s| s.2).collect();
        // a little more than needed, as two of them are closer around a corner
        apart(&mut u, (1.25 * STEP * k).min(long / n as f64), Some(long));
        ways.push(l.iter().zip(u).map(|(s, u)| Balloon { no: s.0, at: on(u), spot: s.1 }).collect());
    }
    for w in &mut ways {
        // two lines that cross change their circles; that makes both shorter together, so it comes to an end
        for _ in 0..n * n {
            let hit = (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j))).find(|(i, j)| { let ((a, b), (c, d)) = (w[*i].line(k), w[*j].line(k)); crossing(a, b, c, d) });
            let Some((i, j)) = hit else { break };
            (w[i].at, w[j].at) = (w[j].at, w[i].at);
        }
    }
    let cost = |i: usize| { let w = &ways[i]; w.iter().map(|b| { let (p, q) = b.line(k); room.letter(&b.slab(k)) + 0.05 * p.dist(q) / k }).sum::<f64>() + 0.4 * i as f64 };
    let best = (0..ways.len()).min_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap_or(0);
    ways.swap_remove(best)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::*;
    use kern_math::Transform;

    #[test]
    fn every_part_that_is_seen_has_a_place() {
        // a pin in a plate, and a small ball inside of the plate that nobody sees
        let l = [placed(block(60.0, 40.0, 20.0), 1, Transform::IDENTITY), placed(rod(4.0, 30.0), 2, Transform::translation(v3(10.0, 20.0, 20.0))), placed(ball(3.0), 3, Transform::translation(v3(40.0, 20.0, 10.0)))];
        let s = Solids::new(&l);
        for look in [Look::FRONT, Look::ABOVE, Look::iso()] {
            let f = s.fronts(&look);
            assert_eq!(f.iter().map(|p| p.0).collect::<Vec<_>>(), [1, 2], "{look:?}");
        }
        // the pin is seen above the plate, away from its borders
        let q = s.fronts(&Look::FRONT)[1].1;
        assert!((q.x - 10.0).abs() < 3.0 && q.y > 21.0 && q.y < 49.0, "{q:?}");
    }

    #[test]
    fn no_line_crosses_another_one() {
        let mut rnd = Rnd(11);
        let on = Rect::new(100.0, 100.0, 120.0, 60.0);
        for n in [1, 2, 5, 9, 25] { for _ in 0..20 {
            let spots: Vec<(usize, Vec2)> = (0..n).map(|i| (i, v2(rnd.between(100.0, 220.0), rnd.between(100.0, 160.0)))).collect();
            let mut room = Room::new(v2(420.0, 297.0), Rect::new(20.0, 10.0, 390.0, 277.0), vec![], 1.0);
            room.word(Slab { c: v2(160.0, 85.0), w: 60.0, h: 5.0, turn: 0.0 });
            let l = balloons(spots.clone(), &on, 1.0, &room);
            assert_eq!(l.len(), n);
            for (i, a) in l.iter().enumerate() {
                assert!(spots.iter().any(|s| s.0 == a.no && s.1 == a.spot) && !on.has(a.at));
                assert!(n > 9 || room.letter(&a.slab(1.0)) == 0.0);
                for b in &l[i + 1..] { let ((p, q), (r, s)) = (a.line(1.0), b.line(1.0)); assert!(!crossing(p, q, r, s) && a.at.dist(b.at) > 10.0, "{n}: {a:?} {b:?}"); }
            }
        } }
    }
}

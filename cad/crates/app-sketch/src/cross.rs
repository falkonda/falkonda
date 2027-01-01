//! Where two free curves meet: all crossings, and where they only touch.
//!
//! Both go into beads. A bead lies in the triangle between its ends and the directions there, so beads far from each other are told
//! apart at once. The others are halved until they either cut each other for certain or are so short that only a touch is left.

use crate::curve::{Bead, Curve, Shape};
use kern_math::{Point2, Vec2};
use std::f64::consts::{PI, TAU};

/// Where two curves meet: how far along each one, and the place.
#[derive(Clone, Copy, Debug)]
pub struct Meeting { pub t: f64, pub s: f64, pub p: Point2 }

/// A bead with the directions at its ends.
#[derive(Clone, Copy)]
struct Leg { a: f64, b: f64, p: Point2, q: Point2, u: Vec2, v: Vec2, off: f64 }

impl Leg {
    fn new(c: &Curve, a: f64, b: f64, p: Point2, q: Point2) -> Self {
        // the directions a hair inside: at the end itself there can be a corner
        let h = 1e-9 * (b - a);
        Self::with(a, b, p, q, c.way(a + h), c.way(b - h))
    }
    fn with(a: f64, b: f64, p: Point2, q: Point2, u: Vec2, v: Vec2) -> Self {
        let l = p.dist(q);
        let e = if l > 0.0 { (q - p) / l } else { u };
        // the tip of the triangle over the line between the ends
        let (x, y) = (e.cross(u).abs(), e.cross(v).abs());
        let sum = u.cross(v).abs().max(x.max(y));
        Self { a, b, p, q, u, v, off: if sum > 0.0 { l * x * y / sum * 1.1 } else { 0.0 } }
    }
    fn halves(&self, c: &Curve) -> [Self; 2] {
        let m = (self.a + self.b) / 2.0;
        let (p, w) = (c.at(m), c.way(m));
        [Self::with(self.a, m, self.p, p, self.u, w), Self::with(m, self.b, p, self.q, w, self.v)]
    }
    fn long(&self) -> f64 { self.p.dist(self.q) }
}

fn legs(c: &Curve, l: Vec<Bead>) -> Vec<Leg> { l.into_iter().filter(|g| g.t[1] > g.t[0]).map(|g| Leg::new(c, g.t[0], g.t[1], g.a, g.b)).collect() }

/// Whether two of them are certainly further apart than `tol`.
fn apart(g: &Leg, h: &Leg, tol: f64) -> bool {
    let (r, s) = (g.off + tol, h.off + tol);
    if g.p.x.min(g.q.x) - r > h.p.x.max(h.q.x) + s || h.p.x.min(h.q.x) - s > g.p.x.max(g.q.x) + r || g.p.y.min(g.q.y) - r > h.p.y.max(h.q.y) + s || h.p.y.min(h.q.y) - s > g.p.y.max(g.q.y) + r { return true; }
    // both ends of one on the same side of the other
    let beside = |g: &Leg, h: &Leg| {
        let l = g.long();
        if !(l > 0.0) { return false; }
        let n = (g.q - g.p).perp() / l;
        let (a, b) = ((h.p - g.p).dot(n), (h.q - g.p).dot(n));
        a.min(b) > r + s || a.max(b) < -r - s
    };
    beside(g, h) || beside(h, g)
}

/// A way to a crossing from near by: both curves as straight lines, again and again.
fn cut(c: &Curve, d: &Curve, mut t: f64, mut s: f64, [a, b]: [f64; 2], [e, f]: [f64; 2]) -> Option<Meeting> {
    let mut last = f64::INFINITY;
    for _ in 0..50 {
        let ([p, u, _], [q, v, _]) = (c.eval(t), d.eval(s));
        let (w, k) = (q - p, u.cross(v));
        let far = w.norm();
        if far == 0.0 { return Some(Meeting { t, s, p }); }
        if !(k.abs() > 1e-14 * u.norm() * v.norm()) { return None; }
        let (x, y) = ((t + w.cross(v) / k).clamp(a, b), (s + w.cross(u) / k).clamp(e, f));
        if (x - t).abs() <= 1e-15 * (b - a) && (y - s).abs() <= 1e-15 * (f - e) || far >= last && far < 1e-12 * (1.0 + p.norm()) { return Some(Meeting { t, s, p: p + w / 2.0 }); }
        (t, s, last) = (x, y, far);
    }
    let (p, q) = (c.at(t), d.at(s));
    Some(Meeting { t, s, p: p.lerp(q, 0.5) })
}

/// Where two short parts are nearest to each other.
fn touch(c: &Curve, d: &Curve, g: &Leg, h: &Leg) -> Meeting {
    let mut t = (g.a + g.b) / 2.0;
    let mut s = d.nearest(c.at(t), h.a, h.b);
    for _ in 0..12 {
        let n = c.nearest(d.at(s), g.a, g.b);
        let m = d.nearest(c.at(n), h.a, h.b);
        let done = (n - t).abs() <= 1e-9 * (g.b - g.a) && (m - s).abs() <= 1e-9 * (h.b - h.a);
        (t, s) = (n, m);
        if done { break; }
    }
    Meeting { t, s, p: c.at(t).lerp(d.at(s), 0.5) }
}

/// A straight line and an ellipse: there a formula says it at once. Halving takes very long where the ellipse is nearly as flat as the line.
fn straight(c: &Curve, [a, b]: [f64; 2], d: &Curve, [e, f]: [f64; 2], tol: f64) -> Option<Vec<Meeting>> {
    let (Shape::Spline { degree: 1, poles, weights, .. }, &Shape::Ellipse { c: o, u, v }) = (&c.shape, &d.shape) else { return None };
    if poles.len() != 2 || !weights.is_empty() { return None; }
    let (p, q) = (c.at(a), c.at(b));
    let l = p.dist(q);
    if !(l > 0.0) { return None; }
    let w = (q - p) / l;
    // how far the ellipse is from the line, at `t`: `r·cos(t - lean) - k`
    let (x, y, k) = (w.cross(u), w.cross(v), w.cross(p - o));
    let (r, lean) = (x.hypot(y), y.atan2(x));
    // it lies on the line all along
    if r + k.abs() <= tol { return Some(vec![]); }
    let low = r - k.abs();
    if low < -tol { return Some(vec![]); }
    let at = if low <= tol { vec![if k < 0.0 { lean + PI } else { lean }] } else { let h = (k / r).acos(); vec![lean - h, lean + h] };
    let mut out: Vec<Meeting> = at.into_iter().filter_map(|s| {
        // on the round that is asked for, or a hair beside an end
        let s = e + (s - e).rem_euclid(TAU);
        let s = [s, e, f].into_iter().find(|k| (e..=f).contains(k) && d.at(*k).dist(d.at(s)) <= tol)?;
        let g = (d.at(s) - p).dot(w);
        let m = Meeting { t: a + (b - a) * (g / l).clamp(0.0, 1.0), s, p: d.at(s) };
        (c.at(m.t).dist(m.p) <= tol).then_some(m)
    }).collect();
    out.sort_by(|m, n| m.t.total_cmp(&n.t));
    Some(out)
}

/// All places where `c` between `a` and `b` meets `d` between `e` and `f`, in the order `c` runs. Touching counts once. How near counts as
/// touching is `tol`. Where they lie on each other for a while there is no single place, and none is given.
pub fn meetings(c: &Curve, [a, b]: [f64; 2], d: &Curve, [e, f]: [f64; 2], tol: f64) -> Vec<Meeting> {
    if c.shape == d.shape { return vec![]; }
    if let Some(l) = straight(c, [a, b], d, [e, f], tol) { return l; }
    if let Some(mut l) = straight(d, [e, f], c, [a, b], tol) {
        for m in &mut l { (m.t, m.s) = (m.s, m.t); }
        l.sort_by(|m, n| m.t.total_cmp(&n.t));
        return l;
    }
    let (gs, hs) = (legs(c, c.beads_in(a, b)), legs(d, d.beads_in(e, f)));
    let todo: Vec<(Leg, Leg)> = gs.iter().flat_map(|g| hs.iter().filter(|h| !apart(g, h, tol)).map(|h| (*g, *h))).collect();
    settle(c, [a, b], d, [e, f], todo, tol)
}

/// Where a curve crosses itself between `a` and `b`. The ends of a closed one are no crossing.
pub fn own(c: &Curve, [a, b]: [f64; 2], tol: f64) -> Vec<Meeting> {
    let l = legs(c, c.beads_in(a, b));
    let ring = c.at(a).dist(c.at(b)) <= tol;
    // neighbours only share an end: they hardly bend. What lies between them can be next to nothing
    let long: Vec<f64> = std::iter::once(0.0).chain(l.iter().scan(0.0, |s, g| { *s += g.long(); Some(*s) })).collect();
    let all = long[l.len()];
    let far = |i: usize, j: usize| j > i && long[j] - long[i + 1] > 4.0 * tol && !(ring && long[i] + all - long[j + 1] <= 4.0 * tol);
    let todo: Vec<(Leg, Leg)> = (0..l.len()).flat_map(|i| (0..l.len()).map(move |j| (i, j))).filter(|&(i, j)| far(i, j) && !apart(&l[i], &l[j], tol)).map(|(i, j)| (l[i], l[j])).collect();
    if todo.is_empty() { return vec![]; }
    settle(c, [a, b], c, [a, b], todo, tol)
}

/// Halves pairs of beads until all is clear.
fn settle(c: &Curve, [a, b]: [f64; 2], d: &Curve, [e, f]: [f64; 2], mut todo: Vec<(Leg, Leg)>, tol: f64) -> Vec<Meeting> {
    let mut out: Vec<Meeting> = vec![];
    let mut work = 0;
    // a long piece that lies on the other curve all along: only its ends are of use, to join it to its neighbours
    let big = 0.02 * c.reach().min(d.reach());
    let least = big.min(4e3 * tol);
    let lies = |c: &Curve, g: &Leg, d: &Curve, h: &Leg| g.long() > least && [0.0, 0.5, 1.0, 0.27, 0.81].into_iter().all(|k| { let p = c.at(g.a + (g.b - g.a) * k); p.dist(d.at(d.nearest(p, h.a, h.b))) <= 0.1 * tol });
    while let Some((g, h)) = todo.pop() {
        work += 1;
        if work > 20_000 { break; }
        if apart(&g, &h, tol) { continue; }
        if lies(c, &g, d, &h) || lies(d, &h, c, &g) {
            let short = |t: f64, s: f64| Meeting { t, s, p: c.at(t) };
            if g.long() <= h.long() { out.extend([g.a, g.b].map(|t| short(t, d.nearest(c.at(t), h.a, h.b)))); } else { out.extend([h.a, h.b].map(|s| short(c.nearest(d.at(s), g.a, g.b), s))); }
            // a short one can still be a very flat touch
            if g.long().min(h.long()) < big { out.push(touch(c, d, &g, &h)); }
            continue;
        }
        // no direction of one is found in the other: they cross once at most
        let k = [g.u.cross(h.u), g.u.cross(h.v), g.v.cross(h.u), g.v.cross(h.v)];
        if (k.iter().all(|&k| k > 1e-4) || k.iter().all(|&k| k < -1e-4)) && g.u.dot(g.v) > 0.5 && h.u.dot(h.v) > 0.5 {
            let (u, v, w) = (g.q - g.p, h.q - h.p, h.p - g.p);
            let z = u.cross(v);
            let (x, y) = if z == 0.0 { (0.5, 0.5) } else { ((w.cross(v) / z).clamp(0.0, 1.0), (w.cross(u) / z).clamp(0.0, 1.0)) };
            if let Some(m) = cut(c, d, g.a + (g.b - g.a) * x, h.a + (h.b - h.a) * y, [g.a, g.b], [h.a, h.b]) {
                if c.at(m.t).dist(d.at(m.s)) <= tol { out.push(m); }
                continue;
            }
        }
        if g.off.max(h.off) < 0.05 * tol && g.long().max(h.long()) < (1e3 * tol).max(1e-9 * (g.p.norm() + g.long())) {
            let m = touch(c, d, &g, &h);
            if c.at(m.t).dist(d.at(m.s)) <= tol { out.push(m); }
            continue;
        }
        if g.long() >= h.long() { for g in g.halves(c) { if !apart(&g, &h, tol) { todo.push((g, h)); } } } else { for h in h.halves(d) { if !apart(&g, &h, tol) { todo.push((g, h)); } } }
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    // what lies on the other one all the way between two of them is one touch
    let own = std::ptr::eq(c, d);
    let same = |m: &Meeting, n: &Meeting| m.p.dist(n.p) <= 2.0 * tol && (m.s - n.s).abs() < 0.5 * (f - e) || {
        // a curve always lies on itself: what counts is the other part of it that runs along there
        let [e, f] = if own { [m.s.min(n.s), m.s.max(n.s)] } else { [e, f] };
        let near = |k: f64| { let p = c.at(m.t + (n.t - m.t) * k); p.dist(d.at(d.nearest(p, e, f))) <= tol };
        !(own && e < n.t && f > m.t) && [0.25, 0.5, 0.75].into_iter().all(near)
    };
    let mut runs: Vec<Vec<Meeting>> = vec![];
    for m in out {
        match runs.iter_mut().rev().take(4).find(|r| r.last().is_some_and(|n| same(n, &m))) { Some(r) => r.push(m), None => runs.push(vec![m]) }
    }
    // round over the seam of a closed curve
    if c.round().is_some_and(|w| b - a > w * (1.0 - 1e-9)) && runs.len() > 1 && let Some(l) = runs.last() && runs[0].iter().any(|m| l.iter().any(|n| m.p.dist(n.p) <= 20.0 * tol)) {
        let l = runs.pop().unwrap_or_default();
        runs[0].splice(0..0, l);
    }
    let size = c.reach().min(d.reach());
    runs.into_iter().filter_map(|r| {
        let first = r.first()?;
        if r.iter().any(|m| m.p.dist(first.p) > 0.05 * size.max(1e3 * tol)) { return None; }
        r.iter().copied().min_by(|m, n| c.at(m.t).dist(d.at(m.s)).total_cmp(&c.at(n.t).dist(d.at(n.s))))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Recipe;

    fn oval(x: f64, y: f64, u: (f64, f64), v: (f64, f64)) -> Curve { Curve::new(Shape::Ellipse { c: Point2::new(x, y), u: Vec2::new(u.0, u.1), v: Vec2::new(v.0, v.1) }) }
    fn all(c: &Curve, d: &Curve) -> Vec<Meeting> { meetings(c, c.domain(), d, d.domain(), 1e-6) }

    #[test]
    fn ellipses_cross_and_touch() {
        let (c, d) = (oval(0.0, 0.0, (30.0, 0.0), (0.0, 10.0)), oval(0.0, 0.0, (10.0, 0.0), (0.0, 30.0)));
        let l = all(&c, &d);
        assert_eq!(l.len(), 4);
        for m in l { assert!((m.p.x.abs() - 90f64.sqrt()).abs() < 1e-9 && (m.p.y.abs() - 90f64.sqrt()).abs() < 1e-9); }
        // from inside at both ends of the short axis, from outside once, and just not
        assert_eq!(all(&c, &oval(0.0, 0.0, (10.0, 0.0), (0.0, 10.0))).len(), 2);
        assert_eq!(all(&c, &oval(40.0, 0.0, (10.0, 0.0), (0.0, 10.0))).len(), 1);
        assert_eq!(all(&c, &oval(40.0001, 0.0, (10.0, 0.0), (0.0, 10.0))).len(), 0);
        assert_eq!(all(&c, &oval(39.99, 0.0, (10.0, 0.0), (0.0, 10.0))).len(), 2);
        // the circle that hugs its end meets it nowhere else
        assert_eq!(all(&c, &oval(30.0 - 10.0 / 3.0, 0.0, (10.0 / 3.0, 0.0), (0.0, 10.0 / 3.0))).len(), 1);
    }

    fn line(a: (f64, f64), b: (f64, f64)) -> Curve { Curve::new(Shape::Spline { degree: 1, knots: vec![0.0, 0.0, 1.0, 1.0], poles: vec![Point2::new(a.0, a.1), Point2::new(b.0, b.1)], weights: vec![] }) }
    /// The formula for a line finds what halving finds, and is at once there where the ellipse is as flat as the line.
    #[test]
    fn a_line_and_an_ellipse() {
        let mut seed = 0x1234_5678_9abc_def1_u64;
        let mut dice = |s: f64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; s * ((seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5) };
        let mut some = 0;
        for _ in 0..3000 {
            let (c, turn) = (line((dice(80.0), dice(80.0)), (dice(80.0), dice(80.0))), dice(6.0));
            let (x, y) = (dice(50.0), dice(50.0));
            let d = oval(dice(20.0), dice(20.0), (x * turn.cos(), x * turn.sin()), (-y * turn.sin(), y * turn.cos()));
            let from = dice(6.0);
            let [e, f] = [from, from + 3.2 + dice(6.0)];
            let (g, h) = (legs(&c, c.beads_in(0.0, 1.0)), legs(&d, d.beads_in(e, f)));
            let old = settle(&c, [0.0, 1.0], &d, [e, f], g.iter().flat_map(|g| h.iter().map(|h| (*g, *h))).collect(), 1e-6);
            for (new, t) in [(meetings(&c, [0.0, 1.0], &d, [e, f], 1e-6), true), (meetings(&d, [e, f], &c, [0.0, 1.0], 1e-6), false)] {
                assert_eq!(new.len(), old.len(), "{c:?} {d:?} {e} {f}");
                for m in &new { assert!(old.iter().any(|n| n.p.dist(m.p) < 2e-6)); let (t, s) = if t { (m.t, m.s) } else { (m.s, m.t) }; assert!(c.at(t).dist(d.at(s)) < 1e-6 && (e..=f).contains(&s)); }
                some += new.len();
            }
        }
        assert!(some > 1000, "{some}");
        let c = oval(0.0, 0.0, (20.0, 0.0), (0.0, 0.001));
        let n = |y: f64| all(&line((-41.0, y), (41.0, y)), &c).len();
        assert_eq!([n(0.0), n(0.0005), n(0.001), n(0.002)], [2, 2, 1, 0]);
    }

    /// The same found by walking: sign changes of the distance.
    #[test]
    fn finds_every_crossing_of_wild_splines() {
        let mut seed = 0x1234_5678_9abc_def1_u64;
        let mut dice = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as f64 / (1u64 << 53) as f64 };
        let mut some = 0;
        for i in 0..60 {
            let mut wild = |n: usize| { let p: Vec<Point2> = (0..n).map(|_| Point2::new(dice() * 100.0, dice() * 100.0)).collect(); Recipe::Through { n, handle: vec![None; n], bend: [None; 2], closed: i % 2 == 0 }.curve(&p) };
            let (c, d) = (wild(3 + i % 5), wild(3 + i % 4));
            let l = all(&c, &d);
            let poly = |c: &Curve| { let [a, b] = c.domain(); (0..=3000).map(|i| c.at(a + (b - a) * f64::from(i) / 3000.0)).collect::<Vec<_>>() };
            let (p, q) = (poly(&c), poly(&d));
            let mut n = 0;
            for w in p.windows(2) { for v in q.windows(2) {
                let side = |a: Point2, b: Point2, c: Point2| (b - a).cross(c - a) > 0.0;
                if side(w[0], w[1], v[0]) != side(w[0], w[1], v[1]) && side(v[0], v[1], w[0]) != side(v[0], v[1], w[1]) { n += 1; }
            } }
            assert_eq!(l.len(), n, "pair {i}");
            for m in &l { assert!(c.at(m.t).dist(d.at(m.s)) < 1e-9); }
            some += n;
        }
        assert!(some > 200);
    }

    #[test]
    fn a_loop_crosses_itself() {
        let p = [(0.0, 0.0), (30.0, 20.0), (15.0, 35.0), (0.0, 20.0), (30.0, 0.0)].map(|(x, y)| Point2::new(x, y));
        let c = Recipe::Through { n: 5, handle: vec![None; 5], bend: [None; 2], closed: false }.curve(&p);
        let l = own(&c, c.domain(), 1e-6);
        assert_eq!(l.len(), 1);
        assert!(c.at(l[0].t).dist(c.at(l[0].s)) < 1e-9 && l[0].s - l[0].t > 10.0 && (l[0].p.x - 15.0).abs() < 1e-9);
        let ring = Recipe::Through { n: 4, handle: vec![None; 4], bend: [None; 2], closed: true };
        assert!({ let c = ring.curve(&p[..4]); own(&c, c.domain(), 1e-6) }.is_empty());
        // a waist that is too narrow: both sides cross each other twice
        let waist = [[0.0, 0.0], [30.0, 21.0], [60.0, 0.0], [80.0, 20.0], [60.0, 40.0], [30.0, 19.0], [0.0, 40.0], [-20.0, 20.0]].map(|[x, y]| Point2::new(x, y));
        assert_eq!({ let c = Recipe::Through { n: 8, handle: vec![None; 8], bend: [None; 2], closed: true }.curve(&waist); own(&c, c.domain(), 1e-6).len() }, 2);
        let eight = [p[0], p[2], Point2::new(30.0, 0.0), Point2::new(0.0, 35.0)];
        assert_eq!({ let c = ring.curve(&eight); own(&c, c.domain(), 1e-6).len() }, 1);
    }

    #[test]
    fn on_each_other_is_no_crossing() {
        let c = oval(0.0, 0.0, (30.0, 0.0), (0.0, 10.0));
        let d = oval(0.0, 0.0, (0.0, 10.0), (-30.0, 0.0));
        let t = std::time::Instant::now();
        assert!(all(&c, &d).is_empty());
        assert!(t.elapsed().as_secs_f64() < 3.0);
        assert!(meetings(&c, [0.0, 1.0], &c, [2.0, TAU], 1e-6).is_empty());
    }
}

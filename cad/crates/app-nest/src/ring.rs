//! Lines of straight pieces and arcs, as machines know them: places, each with how much the way to the next one bends. The number is the
//! tangent of a quarter of the angle, above zero to the left, as in DXF.
use kern_math::Vec2;
use std::f64::consts::PI;

/// A closed line. `(place, bend to the next place)`; the last one leads back to the first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ring(pub Vec<(Vec2, f64)>);
/// An open line, or one that ends where it began. The bend of the last place says nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way(pub Vec<(Vec2, f64)>);

/// One piece: straight if `k` is 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece { pub a: Vec2, pub b: Vec2, pub k: f64 }
impl Piece {
    /// Middle and radius of an arc.
    pub fn round(&self) -> Option<(Vec2, f64)> {
        if self.k.abs() < 1e-9 { return None; }
        let d = self.b - self.a;
        let c = (self.a + self.b) * 0.5 + d.perp() * ((1.0 - self.k * self.k) / (4.0 * self.k));
        Some((c, c.dist(self.a)))
    }
    pub fn sweep(&self) -> f64 { 4.0 * self.k.atan() }
    pub fn long(&self) -> f64 { self.round().map_or(self.a.dist(self.b), |(_, r)| r * self.sweep().abs()) }
    pub fn at(&self, t: f64) -> Vec2 {
        match self.round() { None => self.a.lerp(self.b, t), Some((c, _)) => c + turned(self.a - c, self.sweep() * t) }
    }
    /// The way it goes there, one long.
    pub fn along(&self, t: f64) -> Vec2 {
        let d = match self.round() { None => self.b - self.a, Some((c, _)) => (self.at(t) - c).perp() * self.k.signum() };
        d.normalized().unwrap_or(Vec2::new(1.0, 0.0))
    }
    /// The part of it between two places.
    pub fn part(&self, s: f64, t: f64) -> Self { Self { a: self.at(s), b: self.at(t), k: if self.k == 0.0 { 0.0 } else { (self.sweep() * (t - s) / 4.0).tan() } } }
    pub fn back(&self) -> Self { Self { a: self.b, b: self.a, k: -self.k } }
    /// Places along it after the first, none of the ways between them further off than `tol`. With `out` they lie outside of the bend, so
    /// that the ways between them touch it.
    fn points(&self, tol: f64, out: bool, l: &mut Vec<Vec2>) {
        let Some((c, r)) = self.round() else { l.push(self.b); return };
        let step = if out { 2.0 * (1.0 / (1.0 + tol / r)).acos() } else { 2.0 * (1.0 - (tol / r).min(0.5)).acos() }.clamp(1e-3, PI / 4.0);
        let n = (self.sweep().abs() / step).ceil().max(2.0);
        if out {
            let (part, far) = (self.sweep() / n, 1.0 / (0.5 * self.sweep() / n).cos());
            for i in 0..n as usize { l.push(c + turned(self.a - c, part * (i as f64 + 0.5)) * far); }
        } else { for i in 1..n as usize { l.push(self.at(i as f64 / n)); } }
        l.push(self.b);
    }
    /// How far a place is from it.
    pub fn far(&self, p: Vec2) -> f64 {
        match self.round() {
            None => { let d = self.b - self.a; let t = if d.norm2() > 0.0 { ((p - self.a).dot(d) / d.norm2()).clamp(0.0, 1.0) } else { 0.0 }; p.dist(self.a + d * t) }
            Some((c, r)) => {
                let (x, y) = (self.a - c, p - c);
                let w = x.cross(y).atan2(x.dot(y));
                let w = if self.k > 0.0 { w.rem_euclid(2.0 * PI) } else { (-w).rem_euclid(2.0 * PI) };
                if w <= self.sweep().abs() { (y.norm() - r).abs() } else { p.dist(self.a).min(p.dist(self.b)) }
            }
        }
    }
}
pub fn turned(v: Vec2, w: f64) -> Vec2 { let (s, c) = w.sin_cos(); Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c) }

/// The smallest and the largest place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box2 { pub lo: Vec2, pub hi: Vec2 }
impl Box2 {
    pub const NONE: Self = Self { lo: Vec2::new(f64::INFINITY, f64::INFINITY), hi: Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY) };
    pub fn of(l: impl IntoIterator<Item = Vec2>) -> Self { l.into_iter().fold(Self::NONE, |b, p| Self { lo: b.lo.min(p), hi: b.hi.max(p) }) }
    pub fn with(self, o: Self) -> Self { Self { lo: self.lo.min(o.lo), hi: self.hi.max(o.hi) } }
    pub fn size(&self) -> Vec2 { self.hi - self.lo }
    pub fn mid(&self) -> Vec2 { (self.lo + self.hi) * 0.5 }
    pub fn grown(self, d: f64) -> Self { Self { lo: self.lo - Vec2::new(d, d), hi: self.hi + Vec2::new(d, d) } }
    pub fn holds(&self, p: Vec2) -> bool { p.x >= self.lo.x && p.x <= self.hi.x && p.y >= self.lo.y && p.y <= self.hi.y }
    pub fn meets(&self, o: &Self) -> bool { self.lo.x <= o.hi.x && o.lo.x <= self.hi.x && self.lo.y <= o.hi.y && o.lo.y <= self.hi.y }
}

/// Where a part lies: turned over first if it is, then turned, then moved.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pose { pub over: bool, pub turn: f64, pub to: Vec2 }
impl Pose {
    /// Turned over it is mirrored up and down.
    pub fn put(&self, p: Vec2) -> Vec2 { self.to + turned(if self.over { Vec2::new(p.x, -p.y) } else { p }, self.turn) }
    /// First `self`, then `o`.
    pub fn then(&self, o: &Self) -> Self { Self { over: self.over != o.over, turn: o.turn + if o.over { -self.turn } else { self.turn }, to: o.put(self.to) } }
    pub fn back(&self) -> Self { let i = Self { over: self.over, turn: if self.over { self.turn } else { -self.turn }, to: Vec2::ZERO }; Self { to: -i.put(self.to), ..i } }
}

fn pieces(l: &[(Vec2, f64)], closed: bool) -> impl DoubleEndedIterator<Item = Piece> + '_ {
    let n = if closed { l.len() } else { l.len().saturating_sub(1) };
    (0..n).map(move |i| Piece { a: l[i].0, b: l[(i + 1) % l.len()].0, k: l[i].1 })
}

impl Ring {
    pub fn rect(w: f64, h: f64) -> Self { Self([(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| (Vec2::new(x, y), 0.0)).to_vec()) }
    pub fn circle(c: Vec2, r: f64) -> Self { let d = Vec2::new(r, 0.0); Self(vec![(c + d, 1.0), (c - d, 1.0)]) }
    pub fn corners(l: &[Vec2]) -> Self { Self(l.iter().map(|p| (*p, 0.0)).collect()) }
    pub fn pieces(&self) -> impl DoubleEndedIterator<Item = Piece> + '_ { pieces(&self.0, true) }
    /// Above zero if it runs anticlockwise.
    pub fn area(&self) -> f64 {
        self.pieces().map(|p| { let s = p.sweep(); p.a.cross(p.b) / 2.0 + p.round().map_or(0.0, |(_, r)| r * r * (s - s.sin()) / 2.0) }).sum()
    }
    pub fn long(&self) -> f64 { self.pieces().map(|p| p.long()).sum() }
    pub fn turned_round(&self) -> Self { Self(self.pieces().rev().map(|p| (p.b, -p.k)).collect()) }
    /// Anticlockwise, or clockwise.
    pub fn runs(self, left: bool) -> Self { if (self.area() > 0.0) == left { self } else { self.turned_round() } }
    pub fn put(&self, at: &Pose) -> Self { let s = if at.over { -1.0 } else { 1.0 }; Self(self.0.iter().map(|(p, k)| (at.put(*p), k * s)).collect()) }
    /// Places all around it, no way between them further off than `tol`. `side`: 1 for all outside of it or on it, -1 for inside, 0 for on it.
    pub fn points(&self, tol: f64, side: i8) -> Vec<Vec2> {
        let left = self.area() > 0.0;
        let mut l = vec![];
        for p in self.pieces() { p.points(tol, side != 0 && ((p.k > 0.0) == left) == (side > 0), &mut l); }
        l
    }
    /// The box around it, exact.
    pub fn bounds(&self) -> Box2 { bounds(self.pieces()) }
    pub fn holds(&self, p: Vec2) -> bool {
        // how often a line to the right meets it, arcs as arcs
        let mut n = false;
        for q in self.pieces() {
            // always seen from its lower end, so that two pieces with one chord say the same; a place on it counts as right of it, or above
            let up = q.a.y < q.b.y || q.a.y == q.b.y && q.a.x > q.b.x;
            let (lo, hi) = if up { (q.a, q.b) } else { (q.b, q.a) };
            let left = (hi - lo).cross(p - lo) > 0.0;
            if left && lo.y <= p.y && p.y < hi.y { n = !n; }
            // the piece between chord and arc
            if let Some((c, r)) = q.round() && p.dist(c) < r && (left == up) != (q.k > 0.0) { n = !n; }
        }
        n
    }
    /// How far a place is from the line itself.
    pub fn far(&self, p: Vec2) -> f64 { self.pieces().map(|q| q.far(p)).fold(f64::INFINITY, f64::min) }
    /// The same line with every place further out by `d`, or further in below zero. It may fall into several, or into none.
    pub fn grown(&self, d: f64) -> Vec<Self> {
        use cavalier_contours::polyline::{PlineOffsetOptions, PlineSource, PlineSourceMut, Polyline};
        if d == 0.0 { return vec![self.clone()]; }
        let left = self.area() > 0.0;
        let mut l = Polyline::<f64>::new_closed();
        for (p, k) in &self.0 { l.add(p.x, p.y, *k); }
        let l = l.remove_repeat_pos(1e-7).unwrap_or(l);
        let o = PlineOffsetOptions { handle_self_intersects: true, ..Default::default() };
        // there a positive distance goes to the left
        l.parallel_offset_opt(if left { -d } else { d }, &o).into_iter().map(|q| Self(q.iter_vertexes().map(|v| (Vec2::new(v.x, v.y), v.bulge)).collect())).filter(|r: &Self| r.0.len() > 1 && (r.area() > 0.0) == left && r.area().abs() > 1e-9).collect()
    }
    /// The way around, beginning at piece `i`, a part `t` along it.
    pub fn from(&self, i: usize, t: f64) -> Way {
        let l: Vec<Piece> = self.pieces().collect();
        let mut out = vec![];
        let first = l[i].part(t, 1.0);
        if t < 1.0 - 1e-9 { out.push((first.a, first.k)); }
        for j in 1..l.len() { let p = l[(i + j) % l.len()]; out.push((p.a, p.k)); }
        let last = l[i].part(0.0, t);
        if t > 1e-9 { out.push((last.a, last.k)); }
        out.push((last.b, 0.0));
        Way(out)
    }
}
fn bounds(l: impl Iterator<Item = Piece>) -> Box2 {
    l.fold(Box2::NONE, |b, p| {
        let mut b = b.with(Box2::of([p.a, p.b]));
        if let Some((c, r)) = p.round() { for d in [Vec2::new(r, 0.0), Vec2::new(0.0, r), Vec2::new(-r, 0.0), Vec2::new(0.0, -r)] { if p.far(c + d) < 1e-9 * r.max(1.0) { b = b.with(Box2::of([c + d])); } } }
        b
    })
}
impl Way {
    pub fn pieces(&self) -> impl DoubleEndedIterator<Item = Piece> + '_ { pieces(&self.0, false) }
    pub fn long(&self) -> f64 { self.pieces().map(|p| p.long()).sum() }
    pub fn start(&self) -> Option<Vec2> { self.0.first().map(|p| p.0) }
    pub fn end(&self) -> Option<Vec2> { self.0.last().map(|p| p.0) }
    pub fn bounds(&self) -> Box2 { bounds(self.pieces()) }
    pub fn put(&self, at: &Pose) -> Self { let s = if at.over { -1.0 } else { 1.0 }; Self(self.0.iter().map(|(p, k)| (at.put(*p), k * s)).collect()) }
    pub fn back(&self) -> Self { let mut l: Vec<(Vec2, f64)> = self.pieces().rev().map(|p| (p.b, -p.k)).collect(); if let Some(p) = self.0.first() { l.push((p.0, 0.0)); } Self(l) }
    pub fn points(&self, tol: f64) -> Vec<Vec2> { let mut l: Vec<Vec2> = self.start().into_iter().collect(); for p in self.pieces() { p.points(tol, false, &mut l); } l }
    /// What lies between two lengths along it.
    pub fn part(&self, from: f64, to: f64) -> Self {
        let (mut out, mut s) = (vec![], 0.0);
        let mut last = None;
        for p in self.pieces() {
            let l = p.long();
            let (a, b) = (from.max(s) - s, to.min(s + l) - s);
            if b - a > 1e-9 { let q = p.part(a / l, b / l); out.push((q.a, q.k)); last = Some(q.b); }
            s += l;
        }
        if let Some(b) = last { out.push((b, 0.0)); }
        Self(out)
    }
}

/// How near two closed lines come to each other, not further looked for than `most`; 0 where they cross.
pub fn apart(a: &Ring, b: &Ring, most: f64) -> f64 {
    let mut best = most;
    let q: Vec<(Piece, Box2)> = b.pieces().map(|p| (p, bounds(std::iter::once(p)))).collect();
    for p in a.pieces() {
        let near = bounds(std::iter::once(p));
        for (r, bb) in &q { if near.grown(best).meets(bb) { best = best.min(between(&p, r)); if best <= 0.0 { return 0.0; } } }
    }
    best
}
/// The distance of two pieces.
pub(crate) fn between(p: &Piece, q: &Piece) -> f64 {
    if cross(p, q) { return 0.0; }
    let mut d = [q.far(p.a), q.far(p.b), p.far(q.a), p.far(q.b)].into_iter().fold(f64::INFINITY, f64::min);
    // the places where the line between them stands square on both
    match (p.round(), q.round()) {
        (None, None) => {}
        (Some((c, r)), None) | (None, Some((c, r))) => {
            let (l, arc) = if p.round().is_none() { (p, q) } else { (q, p) };
            let u = l.b - l.a;
            let t = (c - l.a).dot(u) / u.norm2().max(1e-300);
            if (0.0..=1.0).contains(&t) && let Some(n) = (l.a + u * t - c).normalized() { for s in [r, -r] { let e = c + n * s; if arc.far(e) < 1e-7 { d = d.min(l.far(e)); } } }
        }
        (Some((c, r)), Some((e, s))) => if let Some(n) = (e - c).normalized() {
            for x in [c + n * r, c - n * r] { if p.far(x) < 1e-7 { for y in [e + n * s, e - n * s] { if q.far(y) < 1e-7 { d = d.min(x.dist(y)); } } } }
        },
    }
    d
}
fn cross(p: &Piece, q: &Piece) -> bool {
    let on = |x: Vec2| p.far(x) < 1e-9 && q.far(x) < 1e-9;
    match (p.round(), q.round()) {
        (None, None) => { let s = |a: Vec2, b: Vec2, c: Vec2| (b - a).cross(c - a); s(p.a, p.b, q.a) * s(p.a, p.b, q.b) < 0.0 && s(q.a, q.b, p.a) * s(q.a, q.b, p.b) < 0.0 }
        (Some((c, r)), None) | (None, Some((c, r))) => {
            let l = if p.round().is_none() { p } else { q };
            let Some(u) = (l.b - l.a).normalized() else { return false };
            let m = l.a + u * (c - l.a).dot(u);
            let h = r * r - (c - m).norm2();
            h > 0.0 && [h.sqrt(), -h.sqrt()].iter().any(|k| on(m + u * *k))
        }
        (Some((c, r)), Some((e, s))) => {
            let d = c.dist(e);
            if d < 1e-12 || d > r + s || d < (r - s).abs() { return false; }
            let x = (d * d + r * r - s * s) / (2.0 * d);
            let (u, h) = ((e - c) / d, (r * r - x * x).max(0.0).sqrt());
            on(c + u * x + u.perp() * h) || on(c + u * x - u.perp() * h)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(x: f64, y: f64) -> Vec2 { Vec2::new(x, y) }

    #[test]
    fn circles_and_slots_have_their_true_size() {
        let c = Ring::circle(v(3.0, 4.0), 5.0);
        assert!((c.area() - 25.0 * PI).abs() < 1e-9 && (c.long() - 10.0 * PI).abs() < 1e-9);
        assert!((c.turned_round().area() + 25.0 * PI).abs() < 1e-9);
        let b = c.bounds();
        assert!(b.lo.dist(v(-2.0, -1.0)) < 1e-9 && b.hi.dist(v(8.0, 9.0)) < 1e-9, "{b:?}");
        // a slot 30 long between its middles
        let s = Ring(vec![(v(0.0, -5.0), 0.0), (v(30.0, -5.0), 1.0), (v(30.0, 5.0), 0.0), (v(0.0, 5.0), 1.0)]);
        assert!((s.area() - 300.0 - 25.0 * PI).abs() < 1e-9);
        assert!(s.holds(v(-4.0, 0.0)) && s.holds(v(34.0, 1.0)) && !s.holds(v(-5.1, 0.0)) && !s.holds(v(34.0, 4.0)));
    }
    #[test]
    fn a_place_on_a_chord_is_inside_too() {
        for i in 0..720 {
            let at = Pose { over: false, turn: i as f64 * 0.0087266, to: v(311.7, 94.3) };
            let c = Ring::circle(v(12.0, 12.0), 5.0).put(&at);
            let (a, b) = (c.0[0].0, c.0[1].0);
            for t in [0.03, 0.2, 0.5, 0.97] { assert!(c.holds(a.lerp(b, t)), "{i} {t}"); }
            assert!(!c.holds(a.lerp(b, 1.03)) && !c.holds(a.lerp(b, -0.03)));
        }
    }
    #[test]
    fn points_lie_on_the_side_they_were_asked_for() {
        let s = Ring(vec![(v(0.0, 0.0), 0.0), (v(40.0, 0.0), -0.4), (v(40.0, 30.0), 1.4), (v(0.0, 30.0), 0.0)]);
        for (side, sign) in [(1, 1.0), (-1, -1.0)] {
            let p = s.points(0.05, side);
            let a = Ring::corners(&p).area();
            assert!((a - s.area()) * sign > 0.0 && (a - s.area()).abs() < 0.05 * s.long());
            for i in 0..p.len() { for k in 0..5 { let q = p[i].lerp(p[(i + 1) % p.len()], f64::from(k) / 5.0); assert!(s.far(q) < 0.0501 && (s.far(q) < 1e-7 || s.holds(q) == (side < 0)), "{q:?} {}", s.far(q)); } }
        }
    }
    #[test]
    fn a_place_is_inside_whatever_the_arcs_are() {
        // many places against a fine polygon
        let s = Ring(vec![(v(0.0, 0.0), 0.7), (v(40.0, 0.0), -0.9), (v(50.0, 30.0), 2.2), (v(0.0, 30.0), -0.3)]);
        let p = Ring::corners(&s.points(1e-4, 0));
        for i in 0..90 { for j in 0..120 { let q = v(f64::from(i) - 25.03, f64::from(j) - 40.07); if s.far(q) > 1e-3 { assert_eq!(s.holds(q), p.holds(q), "{q:?}"); } } }
    }
    #[test]
    fn distances_are_exact() {
        let (a, b) = (Ring::circle(v(0.0, 0.0), 10.0), Ring::circle(v(25.0, 0.0), 5.0));
        assert!((apart(&a, &b, 100.0) - 10.0).abs() < 1e-9);
        assert_eq!(apart(&a, &Ring::circle(v(14.0, 0.0), 5.0), 100.0), 0.0);
        assert!((apart(&a, &Ring::rect(5.0, 5.0).put(&Pose { over: false, turn: 0.3, to: v(12.0, 0.0) }), 100.0) - 0.7).abs() < 0.9);
        // a square inside a ring
        assert!((apart(&Ring::circle(v(0.0, 0.0), 10.0), &Ring::rect(8.0, 8.0).put(&Pose { to: v(-4.0, -4.0), ..Default::default() }), 100.0) - (10.0 - 32f64.sqrt())).abs() < 1e-9);
    }
    #[test]
    fn grown_lines_keep_their_distance() {
        let l = Ring(vec![(v(0.0, 0.0), 0.0), (v(60.0, 0.0), 0.0), (v(60.0, 20.0), 0.0), (v(20.0, 20.0), 0.4), (v(20.0, 50.0), 0.0), (v(0.0, 50.0), 0.0)]);
        for d in [0.1, 2.0, -0.1, -2.0] {
            let g = l.grown(d);
            assert_eq!(g.len(), 1);
            assert!((g[0].area() > l.area()) == (d > 0.0));
            for q in g[0].points(0.01, 0) { assert!((l.far(q) - d.abs()).abs() < 1e-6, "{d} {}", l.far(q)); }
        }
        assert!(l.grown(-30.0).is_empty());
    }
    #[test]
    fn poses_go_one_after_the_other() {
        let (a, b) = (Pose { over: true, turn: 0.4, to: v(3.0, 5.0) }, Pose { over: true, turn: 1.1, to: v(-7.0, 2.0) });
        let p = v(11.0, 13.0);
        assert!(a.then(&b).put(p).dist(b.put(a.put(p))) < 1e-9);
        assert!(a.back().put(a.put(p)).dist(p) < 1e-9);
        let r = Ring(vec![(v(0.0, 0.0), 0.7), (v(40.0, 0.0), -0.9), (v(50.0, 30.0), 0.0)]);
        assert!((r.put(&a).area() + r.area()).abs() < 1e-9);
    }
    #[test]
    fn a_way_is_cut_by_its_length() {
        let c = Ring::circle(v(0.0, 0.0), 10.0);
        let w = c.from(1, 0.25);
        assert!((w.long() - c.long()).abs() < 1e-9 && w.start().unwrap().dist(w.end().unwrap()) < 1e-9);
        let q = w.part(5.0, 40.0);
        assert!((q.long() - 35.0).abs() < 1e-9 && q.back().start().unwrap().dist(q.end().unwrap()) < 1e-12);
    }
}

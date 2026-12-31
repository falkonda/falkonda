//! Walls: what drawn lines become when they are given a thickness.
//!
//! Every piece moves to its left and to its right, corners go on until the moved pieces meet, and open ends are cut off square. All of
//! these cut each other into areas, and those that lie within the wall are merged. So walls may cross, branch, touch themselves, and be
//! thicker than a curve is round.

use crate::curve::{Curve, Shape, span_of};
use crate::geom::{Free, Piece, inside, meet};
use crate::regions::{Region, Regions};
use kern_math::{Point2, Vec2};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// Where on a wall a side of it lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Flank { Left, Right, Start, End }

/// The number of a side of a wall: that of the line, and which side of it. Lines have numbers below [`Flank::MOST`].
impl Flank {
    pub const MOST: u32 = 1 << 28;
    pub fn of(self, line: u32) -> u32 { line % Self::MOST + (self as u32 + 1) * Self::MOST }
    /// The line and the side a number stands for. `None` for a line itself.
    pub fn read(n: u32) -> Option<(u32, Self)> { Some((n % Self::MOST, match n / Self::MOST { 1 => Self::Left, 2 => Self::Right, 3 => Self::Start, 4 => Self::End, _ => return None })) }
}

/// A sharp corner reaches at most this many times as far out as the wall is thick there. Beyond that it becomes round.
const SHARPEST: f64 = 10.0;

/// One end of a piece at a place where some meet.
struct Leg { of: usize, last: bool, way: Vec2, angle: f64, left: f64, right: f64 }

/// The areas of a wall that reaches `left` and `right` from the lines, seen the way each of them runs. `None` where a free curve cannot
/// be followed.
pub fn wall(lines: &[(u32, Piece)], left: f64, right: f64) -> Option<Vec<Region>> {
    let size = { let (a, b) = lines.iter().map(|l| l.1.bounds()).reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))?; a.dist(b).max(left + right) };
    let tiny = 1e-6 * size.max(1.0);
    let mut edges: Vec<(u32, Piece)> = vec![];
    let mut fill: Vec<Vec<Piece>> = vec![];
    for (n, p) in lines {
        for (d, flank) in [(left, Flank::Left), (-right, Flank::Right)] { for q in beside(p, d, 1e-9 * size)? { edges.push((flank.of(*n), q)); } }
    }
    // where ends meet
    let mut spots: Vec<(Point2, Vec<Leg>)> = vec![];
    for (i, (_, p)) in lines.iter().enumerate().filter(|l| !l.1.1.is_full()) {
        for last in [false, true] {
            let (at, u) = if last { (p.end(), -p.at(1.0).1) } else { (p.start(), p.at(0.0).1) };
            let leg = Leg { of: i, last, way: u, angle: u.y.atan2(u.x), left: if last { right } else { left }, right: if last { left } else { right } };
            match spots.iter_mut().find(|s| s.0.dist(at) < tiny) { Some(s) => s.1.push(leg), None => spots.push((at, vec![leg])) }
        }
    }
    for (at, legs) in &mut spots {
        legs.sort_by(|a, b| a.angle.total_cmp(&b.angle));
        let flank = |l: &Leg, on_left: bool| (if on_left != l.last { Flank::Left } else { Flank::Right }).of(lines[l.of].0);
        let cap = |l: &Leg| (if l.last { Flank::End } else { Flank::Start }).of(lines[l.of].0);
        for l in legs.iter() { edges.push((cap(l), Piece::Line { a: *at - l.way.perp() * l.right, b: *at + l.way.perp() * l.left })); }
        if legs.len() < 2 { continue; }
        for i in 0..legs.len() {
            let (g, h) = (&legs[i], &legs[(i + 1) % legs.len()]);
            let gap = { let w = h.angle - g.angle; if i + 1 == legs.len() { w + TAU } else { w } };
            // only an open side of more than half a turn leaves something out
            if gap <= PI { continue; }
            let (p, q) = (*at + g.way.perp() * g.left, *at - h.way.perp() * h.right);
            if p.dist(q) < tiny { continue; }
            // both go on backwards from the corner
            let along = |l: &Leg| { let p = &lines[l.of].1; let u = -l.way; match p { Piece::Arc { c, r, left, .. } => Piece::Arc { a: *at, b: *at - (*at - *c) * 2.0, c: *c, r: *r, left: *left == l.last, full: false }, _ => Piece::Line { a: *at, b: *at + u * size } } };
            let straight = |l: &Leg| Piece::Line { a: *at, b: *at - l.way * size };
            // both run away from the corner, so that what was left of the first is to its right now
            let joint = |a: &Piece, b: &Piece| -> Option<[Piece; 2]> {
                let m = meet(a, b, -g.left, h.right, p + q - *at)?;
                if m.dist(*at) > SHARPEST * g.left.max(h.right) { return None; }
                let go = |t: &Piece, from: Point2, d: f64| match t {
                    Piece::Arc { c, left, .. } => { let q = Piece::Arc { a: from, b: m, c: *c, r: from.dist(*c), left: *left, full: false }; (from.dist(*c) > tiny && q.sweep().abs() < PI && d.is_finite()).then_some(q) }
                    _ => ((m - from).dot(t.at(0.0).1) > 0.0).then_some(Piece::Line { a: from, b: m }),
                };
                Some([go(a, p, -g.left)?, go(b, q, h.right)?.flip()])
            };
            let ways = joint(&along(g), &along(h)).or_else(|| joint(&straight(g), &straight(h)));
            let row: Vec<(u32, Piece)> = match ways {
                Some([a, b]) => vec![(flank(g, true), a), (flank(h, false), b)],
                None if (g.left - h.right).abs() < tiny => vec![(flank(g, true), Piece::Arc { a: p, b: q, c: *at, r: g.left, left: true, full: false })],
                None => vec![(flank(g, true), Piece::Line { a: p, b: q })],
            };
            let mut round = vec![Piece::Line { a: *at, b: p }];
            round.extend(row.iter().map(|r| r.1.clone()));
            round.push(Piece::Line { a: q, b: *at });
            fill.push(round);
            edges.extend(row);
        }
    }
    let all = Regions::between(edges);
    let within = |x: Point2| lines.iter().any(|(_, p)| {
        let t = p.nearest(x);
        let (q, u) = p.at(t);
        let side = (x - q).dot(u.perp());
        // beyond an end it is not beside the piece any more
        let past = !p.is_full() && (t <= 0.0 && (x - q).dot(u) < 0.0 || t >= 1.0 && (x - q).dot(u) > 0.0);
        !past && side <= left && side >= -right && p.within(q, tiny)
    }) || fill.iter().any(|f| inside(f.iter(), x));
    let hit: Vec<usize> = (0..all.list.len()).filter(|i| within(all.list[*i].point_inside())).collect();
    Some(all.merge(&hit))
}

/// A piece moved to its left. Where a curve is rounder than it is moved, it has points: it falls into parts there.
fn beside(p: &Piece, d: f64, fine: f64) -> Option<Vec<Piece>> {
    if d == 0.0 { return Some(vec![p.clone()]); }
    Some(match p {
        Piece::Line { a, b } => { let n = (*b - *a).normalized()?.perp() * d; vec![Piece::Line { a: *a + n, b: *b + n }] }
        Piece::Arc { a, b, c, r, left, full } => {
            let far = if *left { r - d } else { r + d };
            if far < 1e-6 * r { return Some(vec![]); }
            let to = |q: Point2| *c + (q - *c) * (far / r);
            vec![Piece::Arc { a: to(*a), b: to(*b), c: *c, r: far, left: *left, full: *full }]
        }
        Piece::Free(f) => {
            let out = along(f, if f.to < f.from { -d } else { d }, fine)?;
            if f.to < f.from { out.iter().rev().map(Piece::flip).collect() } else { out }
        }
    })
}

/// The points at the distance `d` to the left of a free curve, the way its numbers rise.
pub(crate) fn along(f: &Free, d: f64, fine: f64) -> Option<Vec<Piece>> {
    let (lo, hi) = (f.from.min(f.to), f.from.max(f.to));
    let c = &*f.curve;
    // between these numbers it is one polynomial
    let mut knots: Vec<f64> = vec![lo, hi];
    match &c.shape {
        Shape::Ellipse { .. } => {}
        Shape::Spline { knots: k, .. } => { let [a, b] = c.domain(); for turn in [0.0, b - a] { knots.extend(k.iter().map(|k| k + turn).filter(|k| *k > lo + 1e-9 * (hi - lo) && *k < hi - 1e-9 * (hi - lo))); } }
    }
    knots.sort_by(f64::total_cmp);
    knots.dedup_by(|a, b| (*a - *b).abs() < 1e-9 * (hi - lo));
    let mut parts: Vec<Vec<Cell>> = vec![vec![]];
    for w in knots.windows(2) {
        let bow = Bow { c, d, lo: w[0], hi: w[1] };
        // where it stands still and turns back
        let slow = |t: f64| 1.0 - d * c.bend(t);
        let n = 64;
        let at = |i: usize| w[0] + (w[1] - w[0]) * (1e-9 + (1.0 - 2e-9) * i as f64 / n as f64);
        let mut cuts = vec![w[0]];
        for i in 0..n {
            let (mut a, mut b) = (at(i), at(i + 1));
            let low = slow(a) > 0.0;
            if (slow(b) > 0.0) == low { continue; }
            for _ in 0..80 { let m = (a + b) / 2.0; if (slow(m) > 0.0) == low { a = m; } else { b = m; } }
            if a - w[0] > 1e-7 * (w[1] - w[0]) && w[1] - a > 1e-7 * (w[1] - w[0]) { cuts.push(a); }
        }
        cuts.push(w[1]);
        for (i, v) in cuts.windows(2).enumerate() {
            if i > 0 { parts.push(vec![]); }
            let row = parts.last_mut()?;
            if let Some(l) = row.last_mut() { l.smooth = false; }
            bow.fit(v[0], v[1], fine, 0, row)?;
        }
    }
    let whole = f.full && parts.len() == 1;
    Some(parts.into_iter().filter(|p| !p.is_empty()).map(|p| Piece::Free(joined(&p, whole))).collect())
}

/// A piece of a polynomial of the fifth degree: between which numbers, and its poles. `smooth` if the next goes on with the same bend.
struct Cell { t: [f64; 2], p: [Point2; 6], smooth: bool }

/// One polynomial of a curve, and how far beside it something runs.
struct Bow<'a> { c: &'a Curve, d: f64, lo: f64, hi: f64 }

impl Bow<'_> {
    /// Just within its own polynomial, so that a neighbour that bends otherwise has no say.
    fn eval(&self, t: f64) -> [Vec2; 3] { let e = 1e-12 * (self.hi - self.lo); self.c.eval(t.clamp(self.lo + e, self.hi - e)) }
    fn place(&self, t: f64) -> Option<Point2> { let [p, u, _] = self.eval(t); Some(p + u.normalized()?.perp() * self.d) }
    /// The place, and how it changes: once and twice.
    fn full(&self, t: f64) -> Option<[Vec2; 3]> {
        let [p, u, v] = self.eval(t);
        let h = 0.01 * (self.hi - self.lo);
        let s = |k: f64| self.eval(t + k * h)[2];
        let w = if matches!(self.c.shape, Shape::Ellipse { .. }) { -u }
            else if t - 2.0 * h >= self.lo && t + 2.0 * h <= self.hi { (s(-2.0) - s(2.0) + (s(1.0) - s(-1.0)) * 8.0) / (12.0 * h) }
            else { let g = if t - self.lo < self.hi - t { 1.0 } else { -1.0 }; (s(0.0) * -25.0 + s(g) * 48.0 - s(2.0 * g) * 36.0 + s(3.0 * g) * 16.0 - s(4.0 * g) * 3.0) / (12.0 * h * g) };
        let l = u.norm();
        if !(l > 0.0) { return None; }
        let bend = u.cross(v) / (l * l * l);
        let more = u.cross(w) / (l * l * l) - 3.0 * bend * u.dot(v) / (l * l);
        Some([p + u.perp() * (self.d / l), u * (1.0 - self.d * bend), v * (1.0 - self.d * bend) - u * (self.d * more)])
    }
    fn fit(&self, a: f64, b: f64, fine: f64, deep: u32, out: &mut Vec<Cell>) -> Option<()> {
        let (h, [p, u, v], [q, r, s]) = (b - a, self.full(a)?, self.full(b)?);
        let l = [p, p + u * (h / 5.0), p + u * (0.4 * h) + v * (h * h / 20.0), q - r * (0.4 * h) + s * (h * h / 20.0), q - r * (h / 5.0), q];
        let at = |f: f64| { let mut l = l; for n in (1..6).rev() { for i in 0..n { l[i] = l[i] * (1.0 - f) + l[i + 1] * f; } } l[0] };
        let good = [0.13, 0.3, 0.5, 0.7, 0.87].iter().all(|f| self.place(a + h * f).is_some_and(|p| at(*f).dist(p) < fine));
        if good { out.push(Cell { t: [a, b], p: l, smooth: true }); return Some(()); }
        if deep > 12 { return None; }
        let m = (a + b) / 2.0;
        self.fit(a, m, fine, deep + 1, out)?;
        self.fit(m, b, fine, deep + 1, out)
    }
}

/// Polynomials in a row as one spline that shows as few seams as it has.
fn joined(row: &[Cell], full: bool) -> Free {
    let (first, last) = (row[0].t[0], row[row.len() - 1].t[1]);
    let (mut rough, mut new, mut poles) = (vec![first; 6], vec![first; 6], vec![row[0].p[0]]);
    // where the drawn curve changes its bend at once, the moved one changes its speed at once
    let jumps = |i: usize| {
        let (c, d) = (&row[i], &row[i + 1]);
        let (u, v) = ((c.p[5] - c.p[4]) / (c.t[1] - c.t[0]), (d.p[1] - d.p[0]) / (d.t[1] - d.t[0]));
        (u - v).norm() > 1e-7 * u.norm().max(v.norm())
    };
    for (i, c) in row.iter().enumerate() {
        let end = i + 1 == row.len();
        poles.extend_from_slice(&c.p[1..]);
        rough.extend(vec![c.t[1]; if end { 6 } else { 5 }]);
        // where two polynomials of the drawn curve meet, the moved one keeps its direction but not how it changes
        new.extend(vec![c.t[1]; if end { 6 } else if c.smooth { 3 } else if jumps(i) { 5 } else { 4 }]);
    }
    let knots = &rough;
    let blossom = |i: usize, at: &dyn Fn(usize) -> f64| {
        let mut d: [Point2; 6] = std::array::from_fn(|j| poles[i - 5 + j]);
        for r in 1..=5 { for j in (r..=5).rev() { let (lo, hi) = (knots[i - 5 + j], knots[i + 1 + j - r]); let f = (at(r - 1) - lo) / (hi - lo); d[j] = d[j - 1] * (1.0 - f) + d[j] * f; } }
        d[5]
    };
    let mut out: Vec<Point2> = (0..new.len() - 6).map(|j| {
        let k = (j..=j + 5).max_by(|&k, &l| (new[k + 1] - new[k]).total_cmp(&(new[l + 1] - new[l]))).unwrap_or(j);
        blossom(span_of(5, knots, (new[k] + new[k + 1]) / 2.0), &|r| new[j + 1 + r])
    }).collect();
    let n = out.len() - 1;
    if full { out[n] = out[0]; }
    let (a, b) = (out[0], out[n]);
    Free { a, b, full, from: first, to: last, curve: Arc::new(Curve::new(Shape::Spline { degree: 5, knots: new, poles: out, weights: vec![] })) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Exact;

    fn p(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
    fn row(l: &[(f64, f64)]) -> Vec<(u32, Piece)> { l.windows(2).enumerate().map(|(i, w)| (i as u32 + 1, Piece::Line { a: p(w[0].0, w[0].1), b: p(w[1].0, w[1].1) })).collect() }
    fn area(l: &[(u32, Piece)], a: f64, b: f64) -> (usize, f64) {
        let w = wall(l, a, b).unwrap();
        for r in &w { for o in std::iter::once(&r.outline).chain(&r.holes) { for (s, t) in o.sides.iter().zip(o.sides.iter().cycle().skip(1)) { assert!(s.piece.end().dist(t.piece.start()) < 1e-9); } } }
        (w.len(), w.iter().map(|r| r.area).sum())
    }
    #[track_caller]
    fn is(l: &[(u32, Piece)], a: f64, b: f64, want: f64) { let (n, is) = area(l, a, b); assert_eq!(n, 1); assert!((is - want).abs() < 1e-7 * want, "{is} instead of {want}"); }

    #[test]
    fn numbers_say_which_side() {
        for f in [Flank::Left, Flank::Right, Flank::Start, Flank::End] { assert_eq!(Flank::read(f.of(77)), Some((77, f))); }
        assert_eq!(Flank::read(77), None);
    }

    #[test]
    fn straight_lines_and_their_corners() {
        is(&row(&[(0., 0.), (30., 0.)]), 1.0, 2.0, 90.0);
        // a right corner: the outside goes on to a point, the inside is cut
        is(&row(&[(0., 0.), (30., 0.), (30., 20.)]), 1.0, 1.0, 2.0 * 50.0);
        is(&row(&[(0., 0.), (30., 0.), (30., 20.)]), 2.0, 0.0, 2.0 * 50.0 - 4.0);
        is(&row(&[(0., 0.), (30., 0.), (30., 20.)]), 0.0, 2.0, 2.0 * 50.0 + 4.0);
        // closed all the way round
        let b = row(&[(0., 0.), (30., 0.), (30., 20.), (0., 20.), (0., 0.)]);
        is(&b, 1.0, 0.0, 600.0 - 28.0 * 18.0);
        is(&b, 0.0, 1.0, 32.0 * 22.0 - 600.0);
        // thicker than there is room inside
        is(&b, 11.0, 0.0, 600.0);
        // a point that would reach too far becomes round
        let s: f64 = 0.05;
        let l = row(&[(0., 0.), (30., 0.), (30. - 30. * s.cos(), 30. * s.sin())]);
        let (_, a) = area(&l, 0.0, 1.0);
        assert!(a > 0.0 && wall(&l, 0.0, 1.0).unwrap()[0].sides().any(|s| matches!(s.piece, Piece::Arc { .. })));
    }

    #[test]
    fn they_cross_and_branch() {
        let cross = [(1, Piece::Line { a: p(-10., 0.), b: p(10., 0.) }), (2, Piece::Line { a: p(0., -10.), b: p(0., 10.) })];
        is(&cross, 1.0, 1.0, 40.0 + 40.0 - 4.0);
        let tee = [(1, Piece::Line { a: p(-10., 0.), b: p(10., 0.) }), (2, Piece::Line { a: p(0., 0.), b: p(0., 10.) })];
        is(&tee, 1.0, 1.0, 40.0 + 18.0);
        // three at 120°: each loses a third of the triangle in the middle
        let star: Vec<_> = (0..3).map(|i| { let w = f64::from(i) * TAU / 3.0; (i as u32 + 1, Piece::Line { a: p(0., 0.), b: p(10. * w.cos(), 10. * w.sin()) }) }).collect();
        is(&star, 1.0, 1.0, 60.0 - 3.0f64.sqrt());
        // two that do not touch
        let two = [(1, Piece::Line { a: p(0., 0.), b: p(10., 0.) }), (2, Piece::Line { a: p(0., 5.), b: p(10., 5.) })];
        assert_eq!(area(&two, 1.0, 1.0), (2, 40.0));
        assert_eq!(area(&two, 3.0, 3.0).0, 1);
    }

    #[test]
    fn around_arcs() {
        let half = |r: f64| Piece::Arc { a: p(r, 0.), b: p(-r, 0.), c: p(0., 0.), r, left: true, full: false };
        is(&[(1, half(10.0))], 1.0, 1.0, PI / 2.0 * (121.0 - 81.0));
        is(&[(1, half(10.0))], 10.0, 0.0, PI / 2.0 * 100.0);
        // thicker than it is round
        is(&[(1, half(10.0))], 12.0, 0.0, PI / 2.0 * 100.0);
        is(&[(1, Piece::circle(p(3., 4.), 5.0))], 1.0, 1.0, PI * (36.0 - 16.0));
        is(&[(1, Piece::circle(p(3., 4.), 5.0))], 6.0, 1.0, PI * 36.0);
        // straight into an arc without a corner: the middle line is as long as ever
        is(&[(1, Piece::Line { a: p(10., -20.), b: p(10., 0.) }), (2, half(10.0))], 1.5, 1.5, 3.0 * (20.0 + PI * 10.0));
        // an arc and a line that meet at a right corner
        let l = [(1, half(10.0)), (2, Piece::Line { a: p(-10., 0.), b: p(-25., 0.) })];
        assert_eq!(area(&l, 1.0, 1.0).0, 1);
        for w in [0.5, 2.0, 5.0, 9.0] { let (n, a) = area(&l, w, w); assert!(n == 1 && a > 0.8 * 2.0 * w * (PI * 10.0 + 15.0 - w), "{w}: {a}"); }
    }

    #[test]
    fn beside_free_curves() {
        // Steiner: the area beside a closed curve is its length times the width, more or less a circle
        let oval = Exact::Ellipse { c: p(2., 1.), u: p(20., 0.), v: p(0., 12.), from: 0.0, to: TAU }.piece();
        let long = oval.length();
        is(&[(1, oval.clone())], 0.0, 3.0, long * 3.0 + PI * 9.0);
        is(&[(1, oval.clone())], 3.0, 0.0, long * 3.0 - PI * 9.0);
        is(&[(1, oval.clone())], 13.0, 0.0, PI * 240.0);
        // a wall that is thicker than the ends are round (12²/20 = 7.2): the inside gets points
        let (n, a) = area(&[(1, oval.clone())], 9.0, 0.0);
        assert!(n == 1 && (a - (long * 9.0 - PI * 81.0)).abs() < 1.0, "{a}");
        let wave = Piece::through(&[p(0., 0.), p(10., 8.), p(25., -3.), p(40., 5.), p(50., 0.)], false);
        is(&[(1, wave.clone())], 1.0, 1.0, wave.length() * 2.0);
        is(&[(1, wave.flip())], 1.0, 1.0, wave.length() * 2.0);
        // points are nowhere else than at that distance
        for q in beside(&wave, 1.25, 1e-8).unwrap() { for i in 0..=100 { let x = q.at(f64::from(i) / 100.0).0; assert!((wave.distance(x) - 1.25).abs() < 1e-7); } }
        // and a line that goes on from it
        let end = wave.at(1.0);
        is(&[(1, wave.clone()), (2, Piece::Line { a: wave.end(), b: wave.end() + end.1 * 10.0 })], 1.0, 1.0, (wave.length() + 10.0) * 2.0);
        let (n, a) = area(&[(1, wave.clone()), (2, Piece::Line { a: wave.end(), b: wave.end() + end.1.perp() * 10.0 })], 1.0, 1.0);
        assert!(n == 1 && (a - (wave.length() + 10.0) * 2.0).abs() < 0.05, "{a}");
    }
}

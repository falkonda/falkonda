//! Lines on the paper: straight ones, arcs, ellipses, and runs of points for everything else.

use crate::tools::{tidy, turns, wrap};
use kern_math::Vec2;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// A line on the paper or in a view. Places on it are told by a number between 0 at its start and 1 at its end.
#[derive(Clone, Debug, PartialEq)]
pub enum Trace {
    Line { a: Vec2, b: Vec2 },
    /// Part of a circle, from one angle over a sweep in radians. A full turn is a circle.
    Arc { c: Vec2, r: f64, from: f64, sweep: f64 },
    /// `c + p cos t + q sin t`; `p` and `q` are at right angles and `p` is the longer one.
    Ellipse { c: Vec2, p: Vec2, q: Vec2, from: f64, sweep: f64 },
    Run(Vec<Vec2>),
}

/// What a line can be cut at: all places with `p · n = at`, or a circle.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Border { Straight { n: Vec2, at: f64 }, Round { c: Vec2, r: f64 } }

/// An upright box on the paper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect { pub min: Vec2, pub max: Vec2 }

impl Rect {
    pub const EMPTY: Rect = Rect { min: Vec2::new(f64::INFINITY, f64::INFINITY), max: Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY) };
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self { Self { min: Vec2::new(x, y), max: Vec2::new(x + w, y + h) } }
    pub fn of(pts: impl IntoIterator<Item = Vec2>) -> Self { pts.into_iter().fold(Self::EMPTY, |b, p| Self { min: b.min.min(p), max: b.max.max(p) }) }
    pub fn is_empty(&self) -> bool { !(self.min.x <= self.max.x && self.min.y <= self.max.y) }
    pub fn with(&self, o: &Rect) -> Self { Self { min: self.min.min(o.min), max: self.max.max(o.max) } }
    pub fn grown(&self, d: f64) -> Self { Self { min: self.min - Vec2::new(d, d), max: self.max + Vec2::new(d, d) } }
    pub fn moved(&self, d: Vec2) -> Self { Self { min: self.min + d, max: self.max + d } }
    pub fn w(&self) -> f64 { (self.max.x - self.min.x).max(0.0) }
    pub fn h(&self) -> f64 { (self.max.y - self.min.y).max(0.0) }
    pub fn mid(&self) -> Vec2 { (self.min + self.max) * 0.5 }
    pub fn has(&self, p: Vec2) -> bool { p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y }
    pub fn meets(&self, o: &Rect) -> bool { self.min.x <= o.max.x && o.min.x <= self.max.x && self.min.y <= o.max.y && o.min.y <= self.max.y }
}

/// From one plane to another: grown, turned over if a side is below zero, and moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Put { pub o: Vec2, pub x: f64, pub y: f64 }

impl Put {
    /// A view on the paper: `scale` paper millimetres for one of the part, its origin at `o`. Up in the view is up on the paper, where y counts down.
    pub fn view(o: Vec2, scale: f64) -> Self { Self { o, x: scale, y: -scale } }
    pub fn at(&self, p: Vec2) -> Vec2 { Vec2::new(self.o.x + self.x * p.x, self.o.y + self.y * p.y) }
    pub fn dir(&self, p: Vec2) -> Vec2 { Vec2::new(self.x * p.x, self.y * p.y) }
    pub fn back(&self, p: Vec2) -> Vec2 { Vec2::new((p.x - self.o.x) / self.x, (p.y - self.o.y) / self.y) }
    fn turn(&self, t: f64) -> f64 { if self.x > 0.0 { if self.y > 0.0 { t } else { -t } } else if self.y > 0.0 { PI - t } else { t + PI } }
}

pub(crate) fn polar(r: f64, t: f64) -> Vec2 { Vec2::new(r * t.cos(), r * t.sin()) }

impl Trace {
    pub fn circle(c: Vec2, r: f64) -> Self { Trace::Arc { c, r, from: 0.0, sweep: TAU } }
    pub fn line(a: Vec2, b: Vec2) -> Self { Trace::Line { a, b } }

    pub fn at(&self, k: f64) -> Vec2 {
        match self {
            Trace::Line { a, b } => if k == 1.0 { *b } else { *a + (*b - *a) * k },
            Trace::Arc { c, r, from, sweep } => *c + polar(*r, from + sweep * k),
            Trace::Ellipse { c, p, q, from, sweep } => { let t = from + sweep * k; *c + *p * t.cos() + *q * t.sin() }
            Trace::Run(l) => {
                let Some(last) = l.len().checked_sub(1) else { return Vec2::ZERO };
                let x = k.clamp(0.0, 1.0) * last as f64;
                let i = (x as usize).min(last.saturating_sub(1));
                if last == 0 { l[0] } else { l[i].lerp(l[i + 1], x - i as f64) }
            }
        }
    }
    /// How the place changes with the number.
    pub fn speed(&self, k: f64) -> Vec2 {
        match self {
            Trace::Line { a, b } => *b - *a,
            Trace::Arc { r, from, sweep, .. } => polar(*r * sweep, from + sweep * k + FRAC_PI_2),
            Trace::Ellipse { p, q, from, sweep, .. } => { let t = from + sweep * k; (*q * t.cos() - *p * t.sin()) * *sweep }
            Trace::Run(l) => {
                if l.len() < 2 { return Vec2::ZERO; }
                let n = l.len() - 1;
                let i = ((k.clamp(0.0, 1.0) * n as f64) as usize).min(n - 1);
                (l[i + 1] - l[i]) * n as f64
            }
        }
    }
    pub fn ends(&self) -> [Vec2; 2] { [self.at(0.0), self.at(1.0)] }
    /// A full circle or ellipse, or a run that ends where it began.
    pub fn is_closed(&self) -> bool {
        match self { Trace::Line { .. } => false, Trace::Arc { sweep, .. } | Trace::Ellipse { sweep, .. } => sweep.abs() >= TAU - 1e-9, Trace::Run(l) => l.len() > 3 && l[0] == l[l.len() - 1] }
    }
    pub fn len(&self) -> f64 {
        match self {
            Trace::Line { a, b } => a.dist(*b),
            Trace::Arc { r, sweep, .. } => r * sweep.abs(),
            Trace::Ellipse { .. } => { let n = 64; (0..=n).map(|i| self.speed(i as f64 / n as f64).norm() * if i == 0 || i == n { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 }).sum::<f64>() / (3 * n) as f64 }
            Trace::Run(l) => l.windows(2).map(|w| w[0].dist(w[1])).sum(),
        }
    }
    pub fn is_empty(&self) -> bool { self.len() <= 0.0 }
    pub fn is_finite(&self) -> bool {
        match self {
            Trace::Line { a, b } => a.is_finite() && b.is_finite(),
            Trace::Arc { c, r, from, sweep } => c.is_finite() && (r + from + sweep).is_finite(),
            Trace::Ellipse { c, p, q, from, sweep } => c.is_finite() && p.is_finite() && q.is_finite() && (from + sweep).is_finite(),
            Trace::Run(l) => l.iter().all(|p| p.is_finite()),
        }
    }

    /// The piece between two numbers.
    pub fn part(&self, a: f64, b: f64) -> Trace {
        match self {
            Trace::Line { .. } => Trace::Line { a: self.at(a), b: self.at(b) },
            Trace::Arc { c, r, from, sweep } => Trace::Arc { c: *c, r: *r, from: from + sweep * a, sweep: sweep * (b - a) },
            Trace::Ellipse { c, p, q, from, sweep } => Trace::Ellipse { c: *c, p: *p, q: *q, from: from + sweep * a, sweep: sweep * (b - a) },
            Trace::Run(l) => {
                let n = l.len().saturating_sub(1) as f64;
                let mut out = vec![self.at(a)];
                let first = (a * n).floor() as usize + 1;
                for (i, p) in l.iter().enumerate().skip(first) { if i as f64 >= b * n { break; } if out[out.len() - 1] != *p { out.push(*p); } }
                let end = self.at(b);
                if out.len() < 2 || out[out.len() - 1] != end { out.push(end); }
                Trace::Run(out)
            }
        }
    }
    pub fn reversed(&self) -> Trace {
        match self {
            Trace::Line { a, b } => Trace::Line { a: *b, b: *a },
            Trace::Arc { c, r, from, sweep } => Trace::Arc { c: *c, r: *r, from: from + sweep, sweep: -sweep },
            Trace::Ellipse { c, p, q, from, sweep } => Trace::Ellipse { c: *c, p: *p, q: *q, from: from + sweep, sweep: -sweep },
            Trace::Run(l) => Trace::Run(l.iter().rev().copied().collect()),
        }
    }

    pub fn moved(&self, m: &Put) -> Trace {
        let s = m.x.abs();
        match self {
            Trace::Line { a, b } => Trace::Line { a: m.at(*a), b: m.at(*b) },
            Trace::Arc { c, r, from, sweep } => Trace::Arc { c: m.at(*c), r: r * s, from: m.turn(*from), sweep: if m.x * m.y > 0.0 { *sweep } else { -sweep } },
            Trace::Ellipse { c, p, q, from, sweep } => Trace::Ellipse { c: m.at(*c), p: m.dir(*p), q: m.dir(*q), from: *from, sweep: *sweep },
            Trace::Run(l) => Trace::Run(l.iter().map(|p| m.at(*p)).collect()),
        }
    }

    /// Numbers at which to place points so that straight pieces between them are never further off than `tol`.
    pub fn steps(&self, tol: f64) -> Vec<f64> {
        let round = |r: f64, sweep: f64| {
            let one = if r > tol { 2.0 * (1.0 - tol / r).clamp(-1.0, 1.0).acos() } else { FRAC_PI_2 };
            let n = (sweep.abs() / one.clamp(1e-3, FRAC_PI_2)).ceil().max(1.0) as usize;
            (0..=n).map(|i| i as f64 / n as f64).collect()
        };
        match self {
            Trace::Line { .. } => vec![0.0, 1.0],
            Trace::Arc { r, sweep, .. } => round(*r, *sweep),
            Trace::Ellipse { p, q, sweep, .. } => round(p.norm().max(q.norm()), *sweep),
            Trace::Run(l) => { let n = l.len().saturating_sub(1).max(1); (0..=n).map(|i| i as f64 / n as f64).collect() }
        }
    }
    /// The line as points, never further off than `tol`.
    pub fn points(&self, tol: f64) -> Vec<Vec2> {
        match self { Trace::Run(l) => l.clone(), _ => { let mut v: Vec<Vec2> = self.steps(tol).into_iter().map(|k| self.at(k)).collect(); if self.is_closed() { let n = v.len() - 1; v[n] = v[0]; } v } }
    }

    pub fn bounds(&self) -> Rect {
        match self {
            Trace::Line { a, b } => Rect::of([*a, *b]),
            Trace::Run(l) => Rect::of(l.iter().copied()),
            Trace::Arc { .. } | Trace::Ellipse { .. } => {
                let (c, p, q, from, sweep) = match self { Trace::Arc { c, r, from, sweep } => (*c, Vec2::new(*r, 0.0), Vec2::new(0.0, *r), *from, *sweep), Trace::Ellipse { c, p, q, from, sweep } => (*c, *p, *q, *from, *sweep), _ => return Rect::EMPTY };
                let mut b = Rect::of(self.ends());
                for t in [q.x.atan2(p.x), q.y.atan2(p.y)].into_iter().flat_map(|t| [t, t + PI]) {
                    let d = if sweep >= 0.0 { wrap(t - from) } else { wrap(from - t) };
                    if d <= sweep.abs() { b = b.with(&Rect::of([c + p * t.cos() + q * t.sin()])); }
                }
                b
            }
        }
    }

    /// The number of the place nearest to a point, and how far that is.
    pub fn nearest(&self, x: Vec2) -> (f64, f64) {
        let ends = || { let [a, b] = self.ends(); if a.dist(x) <= b.dist(x) { (0.0, a.dist(x)) } else { (1.0, b.dist(x)) } };
        match self {
            Trace::Line { a, b } => { let d = *b - *a; let k = if d.norm2() > 0.0 { ((x - *a).dot(d) / d.norm2()).clamp(0.0, 1.0) } else { 0.0 }; (k, self.at(k).dist(x)) }
            Trace::Arc { c, r, from, sweep } => {
                let y = x - *c;
                let d = if *sweep >= 0.0 { wrap(y.y.atan2(y.x) - from) } else { wrap(from - y.y.atan2(y.x)) };
                if d <= sweep.abs() { (d / sweep.abs(), (y.norm() - r).abs()) } else { ends() }
            }
            Trace::Ellipse { .. } => {
                let n = 48;
                let (mut k, _) = (0..=n).map(|i| { let k = i as f64 / n as f64; (k, self.at(k).dist(x)) }).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0.0, 0.0));
                // a full one goes on over its start
                let closed = self.is_closed();
                let (mut lo, mut hi) = (k - 1.0 / n as f64, k + 1.0 / n as f64);
                if !closed { (lo, hi) = (lo.max(0.0), hi.min(1.0)); }
                for _ in 0..50 { let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0); if self.at(a).dist(x) < self.at(b).dist(x) { hi = b } else { lo = a } }
                if self.at((lo + hi) / 2.0).dist(x) < self.at(k).dist(x) { k = (lo + hi) / 2.0; }
                (if closed { k.rem_euclid(1.0) } else { k }, self.at(k).dist(x))
            }
            Trace::Run(l) => {
                let n = l.len().saturating_sub(1).max(1) as f64;
                l.windows(2).enumerate().map(|(i, w)| { let (k, d) = Trace::Line { a: w[0], b: w[1] }.nearest(x); ((i as f64 + k) / n, d) }).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0.0, l.first().map_or(f64::INFINITY, |p| p.dist(x))))
            }
        }
    }

    /// The numbers at which it meets a border. Where it only touches one, none need be told.
    pub(crate) fn cuts(&self, border: &Border) -> Vec<f64> {
        let flat = |a: Vec2, z: Vec2| {
            let d = z - a;
            match *border {
                Border::Straight { n, at } => { let v = d.dot(n); [(v != 0.0).then(|| (at - a.dot(n)) / v), None] }
                Border::Round { c, r } => {
                    let (x, q) = (a - c, d.norm2());
                    let m = d.dot(x);
                    let w = m * m - q * (x.norm2() - r * r);
                    if w > 0.0 && q > 0.0 { [Some((-m - w.sqrt()) / q), Some((-m + w.sqrt()) / q)] } else { [None; 2] }
                }
            }
        };
        let on = |t: f64, from: f64, sweep: f64| if sweep >= 0.0 { wrap(t - from) / sweep } else { wrap(from - t) / -sweep };
        let mut out: Vec<f64> = match self {
            Trace::Line { a, b } => flat(*a, *b).into_iter().flatten().collect(),
            Trace::Run(l) => { let n = l.len().saturating_sub(1).max(1) as f64; l.windows(2).enumerate().flat_map(|(i, w)| flat(w[0], w[1]).into_iter().flatten().filter(|k| (0.0..=1.0).contains(k)).map(move |k| (i as f64 + k) / n).collect::<Vec<_>>()).collect() }
            Trace::Arc { c: o, r: q, from, sweep } => match *border {
                Border::Straight { n, at } => turns(q * n.x, q * n.y, at - o.dot(n)),
                // the angles at which a place on it is as far from the other middle as that circle is large
                Border::Round { c, r } => { let d = c - *o; turns(2.0 * q * d.x, 2.0 * q * d.y, q * q + d.norm2() - r * r) }
            }.into_iter().flatten().map(|t| on(t, *from, *sweep)).collect(),
            Trace::Ellipse { c: o, p, q, from, sweep } => match *border {
                Border::Straight { n, at } => turns(p.dot(n), q.dot(n), at - o.dot(n)).into_iter().flatten().map(|t| on(t, *from, *sweep)).collect(),
                Border::Round { c, r } => {
                    // up to four, and two of them may be close together: between three places the lowest or highest one is looked at too
                    let f = |k: f64| self.at(k).dist(c) - r;
                    let n = 64;
                    let l: Vec<(f64, f64)> = (0..=n).map(|i| { let k = i as f64 / n as f64; (k, f(k)) }).collect();
                    let mut k: Vec<(f64, f64)> = l.clone();
                    for w in l.windows(3) {
                        let up = if w[1].1 > 0.0 { 1.0 } else { -1.0 };
                        if up * w[1].1 > up * w[0].1 || up * w[1].1 > up * w[2].1 { continue; }
                        let (mut lo, mut hi) = (w[0].0, w[2].0);
                        for _ in 0..60 { let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0); if up * f(a) < up * f(b) { hi = b } else { lo = a } }
                        k.push((0.5 * (lo + hi), f(0.5 * (lo + hi))));
                    }
                    k.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                    k.windows(2).filter(|w| (w[0].1 > 0.0) != (w[1].1 > 0.0)).map(|w| crate::tools::root(w[0].0, w[1].0, f)).collect()
                }
            },
        };
        out.retain(|k| *k > 0.0 && *k < 1.0);
        out
    }

    /// The pieces for which `keep` holds, when that can only change at the borders.
    pub(crate) fn within(&self, borders: &[Border], keep: impl Fn(Vec2) -> bool) -> Vec<Trace> { self.pieces(borders.iter().flat_map(|b| self.cuts(b)).collect(), keep) }
    /// The same when it can only change at these numbers.
    pub(crate) fn pieces(&self, mut k: Vec<f64>, keep: impl Fn(Vec2) -> bool) -> Vec<Trace> {
        k.extend([0.0, 1.0]);
        tidy(&mut k, 1e-12);
        let mut out: Vec<(f64, f64)> = vec![];
        for w in k.windows(2) {
            if !keep(self.at(0.5 * (w[0] + w[1]))) { continue; }
            match out.last_mut() { Some(l) if l.1 == w[0] => l.1 = w[1], _ => out.push((w[0], w[1])) }
        }
        if out == [(0.0, 1.0)] { return vec![self.clone()]; }
        // a closed line that is kept across its start stays in one piece there
        if self.is_closed() && !matches!(self, Trace::Run(_)) && out.len() > 1 && out[0].0 == 0.0 && out[out.len() - 1].1 == 1.0 { let (a, _) = out.pop().unwrap_or_default(); out[0].0 = a - 1.0; }
        out.into_iter().map(|(a, b)| self.part(a, b)).collect()
    }
    /// The pieces inside of a box.
    pub(crate) fn inside(&self, on: &Rect) -> Vec<Trace> {
        let b = self.bounds();
        if !b.meets(on) { return vec![]; }
        if on.has(b.min) && on.has(b.max) { return vec![self.clone()]; }
        let (x, y) = (Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0));
        self.within(&[(x, on.min.x), (x, on.max.x), (y, on.min.y), (y, on.max.y)].map(|(n, at)| Border::Straight { n, at }), |p| on.has(p))
    }
}

/// The area inside closed lines, with those that go around the other way taken off: counter-clockwise counts up.
pub(crate) fn area(lines: &[Trace]) -> f64 {
    lines.iter().map(|t| match t {
        Trace::Line { a, b } => 0.5 * a.cross(*b),
        // from the centre, and the slice
        Trace::Arc { c, r, sweep, .. } => { let [a, b] = t.ends(); 0.5 * (r * r * sweep + c.cross(b - a)) }
        Trace::Ellipse { c, p, q, sweep, .. } => { let [a, b] = t.ends(); 0.5 * (p.cross(*q) * sweep + c.cross(b - a)) }
        Trace::Run(l) => l.windows(2).map(|w| 0.5 * w[0].cross(w[1])).sum(),
    }).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> Vec<Trace> {
        let v = Vec2::new;
        vec![
            Trace::line(v(1.0, 2.0), v(-3.0, 5.0)),
            Trace::Arc { c: v(1.0, 1.0), r: 5.0, from: 0.4, sweep: 2.0 },
            Trace::Arc { c: v(-1.0, 1.0), r: 2.0, from: 3.0, sweep: -4.5 },
            Trace::circle(v(2.0, 0.0), 3.0),
            Trace::Ellipse { c: v(0.0, 1.0), p: v(4.0, 3.0), q: v(-0.6, 0.8), from: 5.0, sweep: 3.0 },
            Trace::Ellipse { c: v(0.0, 1.0), p: v(4.0, 3.0), q: v(-1.2, 1.6), from: 0.0, sweep: TAU },
            Trace::Run(vec![v(0.0, 0.0), v(1.0, 0.0), v(1.0, 2.0), v(4.0, 2.0)]),
        ]
    }

    #[test]
    fn pieces_and_places_agree() {
        for t in some() {
            let p = t.part(0.25, 0.75);
            assert!(p.at(0.0).dist(t.at(0.25)) < 1e-12 && p.at(1.0).dist(t.at(0.75)) < 1e-12, "{t:?}");
            assert!(t.reversed().at(0.3).dist(t.at(0.7)) < 1e-12);
            let l: f64 = t.points(1e-7).windows(2).map(|w| w[0].dist(w[1])).sum();
            assert!((l - t.len()).abs() < 1e-5, "{t:?}: {l} {}", t.len());
            let (b, c) = (t.bounds(), Rect::of(t.points(1e-7)));
            assert!(b.min.dist(c.min) < 1e-3 && b.max.dist(c.max) < 1e-3, "{t:?}");
            for k in [0.1, 0.5, 0.9, 0.995] {
                let (x, y) = (t.at(k), t.speed(k).perp());
                let (near, d) = t.nearest(x + y * (0.01 / y.norm()));
                assert!((d - 0.01).abs() < 1e-6 && (near - k).abs() < 1e-3, "{t:?} {k} {near} {d}");
                let h = 1e-6;
                assert!(((t.at(k + h) - t.at(k - h)) * (0.5 / h)).dist(t.speed(k)) < 1e-3 || matches!(t, Trace::Run(_)));
            }
            for (x, y) in [(2.0, 2.0), (2.0, -2.0), (-2.0, 2.0), (-2.0, -2.0)] {
                let m = Put { o: Vec2::new(5.0, 7.0), x, y };
                for k in [0.0, 0.3, 1.0] { assert!(t.moved(&m).at(k).dist(m.at(t.at(k))) < 1e-9, "{t:?} {x} {y}"); }
                assert!(m.back(m.at(Vec2::new(3.0, 4.0))).dist(Vec2::new(3.0, 4.0)) < 1e-12);
            }
        }
    }

    #[test]
    fn areas_follow_the_formulas() {
        let v = Vec2::new;
        let half = [Trace::line(v(-2.0, 1.0), v(2.0, 1.0)), Trace::Arc { c: v(0.0, 1.0), r: 2.0, from: 0.0, sweep: PI }];
        assert!((area(&half) - TAU).abs() < 1e-12);
        assert!((area(&[Trace::circle(v(9.0, 4.0), 3.0)]) - 9.0 * PI).abs() < 1e-12);
        assert!((area(&[Trace::Ellipse { c: v(9.0, 4.0), p: v(3.0, 0.0), q: v(0.0, 2.0), from: 1.0, sweep: -TAU }]) + 6.0 * PI).abs() < 1e-12);
    }

    #[test]
    fn a_circle_cut_across_its_start_stays_in_one_piece() {
        let c = Trace::circle(Vec2::ZERO, 2.0);
        let l = c.within(&[Border::Straight { n: Vec2::new(1.0, 0.0), at: 1.0 }], |p| p.x > 1.0);
        assert_eq!(l.len(), 1);
        assert!((l[0].len() - 4.0 * PI / 3.0).abs() < 1e-9);
    }

    #[test]
    fn a_small_piece_of_a_long_line_is_found() {
        let v = Vec2::new;
        for t in some().into_iter().chain([Trace::line(v(-900.0, 3.0), v(700.0, 1.0)), Trace::Arc { c: v(0.0, -4000.0), r: 4000.0, from: 0.0, sweep: TAU }, Trace::Ellipse { c: v(0.0, -400.0), p: v(4000.0, 0.0), q: v(0.0, 400.0), from: 0.3, sweep: -5.0 }]) {
            for k in [0.013, 0.31, 0.5, 0.77] {
                // a small circle and a small box around one of its places, a little beside it
                let (m, r) = (t.at(k) + v(0.013, 0.02), 0.04);
                let l = t.within(&[Border::Round { c: m, r }], |p| p.dist(m) <= r);
                assert!(!l.is_empty() && l.iter().all(|t| (0..=10).all(|i| t.at(i as f64 / 10.0).dist(m) <= r + 1e-6)) && l.iter().any(|p| p.nearest(t.at(k)).1 < 1e-6), "{t:?} {k}: {l:?}");
                let ends = l.iter().flat_map(|p| p.ends()).filter(|p| (p.dist(m) - r).abs() < 1e-6).count();
                assert!(ends == 2 * l.len() || matches!(t, Trace::Run(_)), "{t:?} {k}: {l:?}");
                let on = Rect::of([m]).grown(r);
                let l = t.inside(&on);
                assert!(!l.is_empty() && l.iter().all(|t| (0..=10).all(|i| on.grown(1e-6).has(t.at(i as f64 / 10.0)))) && l.iter().any(|p| p.nearest(t.at(k)).1 < 1e-6), "{t:?} {k}: {l:?}");
            }
            assert!(t.inside(&Rect::new(1e5, 0.0, 1.0, 1.0)).is_empty() && t.inside(&t.bounds()) == [t]);
        }
    }
}

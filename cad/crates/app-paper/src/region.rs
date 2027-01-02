//! What a view is cut off by: a closed line on it, straight or wavy, and where that line runs over the part.

use crate::known::Solid;
use crate::solids::Solids;
use crate::space::Look;
use crate::tools::tidy;
use crate::trace::{Border, Rect, Trace};
use kern_math::Vec2;

/// An area inside of a closed line of straight pieces.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Region { pub line: Vec<Vec2>, pub on: Rect, /** It was drawn by hand, and is not straight with zigzags. */ pub wavy: bool }

impl Region {
    /// Nothing if it has no area.
    pub(crate) fn new(line: Vec<Vec2>) -> Option<Self> {
        if line.len() < 3 || line.iter().any(|p| !p.is_finite()) { return None; }
        let on = Rect::of(line.iter().copied());
        (on.w() > 1e-9 && on.h() > 1e-9).then_some(Self { line, on, wavy: false })
    }
    pub(crate) fn moved(&self, d: Vec2) -> Self { Self { line: self.line.iter().map(|p| *p + d).collect(), on: self.on.moved(d), wavy: self.wavy } }
    pub(crate) fn has(&self, p: Vec2) -> bool {
        if !self.on.has(p) { return false; }
        let mut inside = false;
        for (a, b) in self.sides() { if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) { inside = !inside; } }
        inside
    }
    pub(crate) fn sides(&self) -> impl Iterator<Item = (Vec2, Vec2)> + '_ { let n = self.line.len(); (0..n).map(move |i| (self.line[i], self.line[(i + 1) % n])) }
    /// The pieces of a line that lie inside.
    pub(crate) fn clip(&self, t: &Trace) -> Vec<Trace> {
        let b = t.bounds();
        if !b.meets(&self.on) { return vec![]; }
        let mut k = vec![];
        for (a, z) in self.sides() {
            if !Rect::of([a, z]).grown(1e-9).meets(&b) { continue; }
            let Some(d) = (z - a).normalized() else { continue };
            let (n, l) = (d.perp(), a.dist(z));
            k.extend(t.cuts(&Border::Straight { n, at: a.dot(n) }).into_iter().filter(|k| { let x = (t.at(*k) - a).dot(d); x > -1e-9 * (1.0 + l) && x < l * (1.0 + 1e-9) + 1e-9 }));
        }
        t.pieces(k, |p| self.has(p))
    }
}

/// A closed line through all places that bends softly.
pub(crate) fn wavy(p: &[Vec2]) -> Vec<Vec2> {
    let n = p.len();
    if n < 3 { return p.to_vec(); }
    let at = |i: usize| p[i % n];
    let mut out = Vec::with_capacity(8 * n);
    for i in 0..n {
        let [a, b, c, d] = [at(i + n - 1), at(i), at(i + 1), at(i + 2)];
        // never past its neighbours, however unlike the distances are
        let l = b.dist(c);
        let slope = |p: Vec2, q: Vec2| { let v = (q - p) * 0.5; let m = v.norm(); if m > l { v * (l / m) } else { v } };
        let (u, v) = (slope(a, c), slope(b, d));
        for k in 0..8 {
            let t = k as f64 / 8.0;
            let (t2, t3) = (t * t, t * t * t);
            out.push(b * (2.0 * t3 - 3.0 * t2 + 1.0) + u * (t3 - 2.0 * t2 + t) + c * (3.0 * t2 - 2.0 * t3) + v * (t3 - t2));
        }
    }
    out
}

/// The fewest of the places of a closed line that keep it where it is, no further off than `tol`.
pub(crate) fn fewer(p: &[Vec2], tol: f64) -> Vec<Vec2> {
    let mut p: Vec<Vec2> = p.iter().copied().filter(|p| p.is_finite()).collect();
    p.dedup_by(|a, b| a.dist(*b) < 1e-9);
    if p.len() > 1 && p[0].dist(p[p.len() - 1]) < 1e-9 { p.pop(); }
    if p.len() < 4 { return p; }
    // from one place to the one furthest from it, and back
    let far = (1..p.len()).max_by(|a, b| p[0].dist(p[*a]).total_cmp(&p[0].dist(p[*b]))).unwrap_or(0);
    let mut keep = vec![false; p.len() + 1];
    (keep[0], keep[far]) = (true, true);
    p.push(p[0]);
    let mut todo = vec![(0, far), (far, p.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let line = Trace::line(p[a], p[b]);
        let Some((d, i)) = (a + 1..b).map(|i| (line.nearest(p[i]).1, i)).max_by(|x, y| x.0.total_cmp(&y.0)) else { continue };
        if d > tol { keep[i] = true; todo.extend([(a, i), (i, b)]); }
    }
    p.pop();
    p.into_iter().zip(keep).filter(|x| x.1).map(|x| x.0).collect()
}

/// Whether there is anything of the bodies at a place of a view, no nearer to the eye than `near`.
pub(crate) fn covered(all: &Solids, l: &Look, near: f64, p: Vec2) -> bool {
    let reach = |s: &Solid| { let (c, h) = (s.bounds.center(), s.bounds.size() * 0.5); let one = |d: kern_math::Vec3| h.x * d.x.abs() + h.y * d.y.abs() + h.z * d.z.abs(); let m = l.at(c); (m.x - p.x).abs() <= one(l.right) + 1e-9 && (m.y - p.y).abs() <= one(l.up) + 1e-9 };
    all.all.iter().filter(|s| reach(s)).any(|s| s.tri.iter().any(|t| {
        let v = t.p.map(|i| s.at[i as usize]);
        let q = v.map(|v| l.at(v));
        let [a, b, c] = [0, 1, 2].map(|k| (q[(k + 2) % 3] - q[(k + 1) % 3]).cross(p - q[(k + 1) % 3]));
        let sum = a + b + c;
        if sum.abs() < 1e-12 || [a, b, c].iter().any(|x| x / sum < -1e-9) { return false; }
        (v[0] * a + v[1] * b + v[2] * c).dot(l.to) / sum <= near + 1e-6
    }))
}

/// Where the places of a line are at which others cross it, as numbers between 0 and 1.
pub(crate) fn crossings<'a>(on: &Trace, others: impl Iterator<Item = &'a Trace>) -> Vec<f64> {
    let Trace::Line { a, b } = *on else { return vec![] };
    let (Some(d), l, box2) = ((b - a).normalized(), a.dist(b), on.bounds().grown(1e-9)) else { return vec![] };
    let n = d.perp();
    let mut out = vec![];
    for t in others {
        if !t.bounds().meets(&box2) { continue; }
        out.extend(t.cuts(&Border::Straight { n, at: a.dot(n) }).into_iter().chain([0.0, 1.0]).map(|k| t.at(k)).filter(|p| (*p - a).dot(n).abs() < 1e-6).map(|p| (p - a).dot(d) / l).filter(|k| *k > 0.0 && *k < 1.0));
    }
    tidy(&mut out, 1e-12);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> Vec2 { Vec2::new(x, y) }

    #[test]
    fn lines_end_where_the_area_does() {
        // an arrow head, so with a corner that goes inwards
        let r = Region::new(vec![v(0.0, 0.0), v(10.0, 0.0), v(4.0, 4.0), v(0.0, 10.0)]).unwrap();
        let l = r.clip(&Trace::line(v(-5.0, 1.0), v(20.0, 1.0)));
        assert_eq!(l.len(), 1);
        assert!((l[0].len() - 8.5).abs() < 1e-9, "{}", l[0].len());
        // one that lies on its border, one outside, and a circle around a corner
        assert!(r.clip(&Trace::line(v(0.0, 20.0), v(20.0, 20.0))).is_empty());
        let c = r.clip(&Trace::circle(v(0.0, 0.0), 2.0));
        assert!((c.iter().map(Trace::len).sum::<f64>() - std::f64::consts::PI).abs() < 1e-9);
        // the same whatever a line is made of
        let run = Trace::circle(v(3.0, 3.0), 4.0);
        let (a, b): (f64, f64) = (r.clip(&run).iter().map(Trace::len).sum(), r.clip(&Trace::Run(run.points(1e-6))).iter().map(Trace::len).sum());
        assert!((a - b).abs() < 1e-3, "{a} {b}");
    }

    #[test]
    fn a_hand_needs_few_places() {
        let hand: Vec<Vec2> = (0..400).map(|i| { let t = i as f64 / 400.0 * std::f64::consts::TAU; v(50.0 * t.cos(), 30.0 * t.sin() + 2.0 * (5.0 * t).sin()) }).collect();
        let few = fewer(&hand, 0.8);
        assert!(few.len() < 40 && few.len() > 8, "{}", few.len());
        let soft = Region::new(wavy(&few)).unwrap();
        for p in &hand { assert!(soft.line.iter().chain([&soft.line[0]]).collect::<Vec<_>>().windows(2).map(|w| Trace::line(*w[0], *w[1]).nearest(*p).1).fold(f64::INFINITY, f64::min) < 1.6); }
        assert!(Region::new(vec![v(0.0, 0.0), v(1.0, 0.0), v(2.0, 0.0)]).is_none());
    }
}

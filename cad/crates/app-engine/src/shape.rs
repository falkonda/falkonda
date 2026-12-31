//! Closed flat shapes: from a sketch, or drawn by a step itself.
use crate::store::Mix;
use app_doc::steps::Region as Wanted;
use app_sketch::{Exact, Free, Piece, Point2, Region, Regions};
use kern_math::{Frame, Vec2, Vec3};
use kern_script::kernel::{Nurbs, Path, Profile, Seg2, Seg3};
use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_2;

/// A closed shape with holes. Every piece has the number of the line it lies on.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape { pub outer: Vec<(u32, Piece)>, pub holes: Vec<Vec<(u32, Piece)>> }

fn seg(p: &Piece) -> Seg2 {
    match *p {
        Piece::Line { a, b } => Seg2::Line { a, b },
        Piece::Arc { c, r, left, full: true, .. } => Seg2::Circle { center: c, r, ccw: left },
        Piece::Arc { a, b, c, left, .. } => Seg2::Arc { a, b, center: c, ccw: left },
        Piece::Free(ref f) => match f.exact() {
            Exact::Ellipse { c, u, v, .. } => if f.full { Seg2::Ellipse { center: c, a: u, b: v } } else { Seg2::EllipseArc { a: f.a, b: f.b, center: c, u, v } },
            Exact::Spline { degree, knots, poles, weights } => Seg2::Nurbs(Nurbs { degree, knots, poles, weights }),
        },
    }
}
/// A free curve by its poles, also a part of an ellipse.
fn nurbs(f: &Free) -> Nurbs<Point2> {
    let mut c = match f.exact() {
        Exact::Ellipse { c, u, v, from, to } => Nurbs::oval(c, u, v, from, to - from),
        Exact::Spline { degree, knots, poles, weights } => Nurbs { degree, knots, poles, weights },
    };
    let l = c.poles.len() - 1;
    (c.poles[0], c.poles[l]) = (f.a, f.b);
    c
}
/// All that makes a piece what it is.
fn mix(p: &Piece, m: Mix) -> Mix {
    match *p {
        Piece::Line { a, b } => m.nums([a.x, a.y, b.x, b.y]),
        Piece::Arc { a, b, c, r, left, full } => m.nums([a.x, a.y, b.x, b.y, c.x, c.y, r]).int(left as u32 + 2 * full as u32),
        Piece::Free(ref f) => { let c = nurbs(f); c.poles.iter().fold(m.text("free").int(c.degree as u32).int(c.poles.len() as u32), |m, p| m.nums([p.x, p.y])).nums(c.knots).nums(c.weights) }
    }
}

impl Shape {
    pub fn of(r: &Region) -> Self {
        let row = |o: &app_sketch::Outline| o.sides.iter().map(|s| (s.from.number(), s.piece.clone())).collect();
        Self { outer: row(&r.outline), holes: r.holes.iter().map(row).collect() }
    }
    pub fn all(&self) -> impl Iterator<Item = &(u32, Piece)> { self.outer.iter().chain(self.holes.iter().flatten()) }
    /// Stays the same as long as the lines around it do.
    pub fn number(&self) -> u32 { self.outer.iter().map(|p| p.0).min().unwrap_or(0) }
    pub fn profile(&self, frame: Frame) -> Profile { Profile { frame, outer: self.outer.iter().map(|p| seg(&p.1)).collect(), holes: self.holes.iter().map(|h| h.iter().map(|p| seg(&p.1)).collect()).collect() } }
    /// Its outline as a line in space.
    pub fn line(&self, frame: &Frame) -> Path { way(frame, &self.outer.iter().map(|p| p.1.clone()).collect::<Vec<_>>()) }
    pub fn mix(&self, m: Mix) -> Mix {
        [&self.outer].into_iter().chain(&self.holes).fold(m, |m, row| row.iter().fold(m.int(row.len() as u32), |m, (n, p)| {
            mix(p, m.int(*n))
        }))
    }

    /// The same shape in another place, turned as it may be, and `k` times as large. `to` says where each point goes.
    pub fn moved(&self, k: f64, to: impl Fn(Point2) -> Point2) -> Self {
        let row = |r: &Vec<(u32, Piece)>| -> Vec<(u32, Piece)> { r.iter().map(|(n, p)| (*n, p.moved(k, &to))).collect() };
        Self { outer: row(&self.outer), holes: self.holes.iter().map(row).collect() }
    }

    /// Lines 1 to 4 from the bottom round to the left, corners 5 to 8.
    pub fn rect(m: Point2, w: f64, l: f64, r: f64) -> Self {
        let p = |x: f64, y: f64| Point2::new(m.x + x, m.y + y);
        let (a, b) = (w / 2.0, l / 2.0);
        let r = r.min(a).min(b);
        let c = [p(-a, -b), p(a, -b), p(a, b), p(-a, b)];
        let mut outer = vec![];
        for i in 0..4 {
            let (q, s) = (c[i], c[(i + 1) % 4]);
            let d = (s - q) / s.dist(q);
            let (q, e) = (q + d * r, s - d * r);
            if q.dist(e) > 1e-9 { outer.push((i as u32 + 1, Piece::Line { a: q, b: e })); }
            if r > 1e-9 { outer.push((i as u32 + 5, Piece::Arc { a: e, b: s + d.perp() * r, c: e + d.perp() * r, r, left: true, full: false })); }
        }
        Self { outer, holes: vec![] }
    }
    pub fn circle(m: Point2, d: f64) -> Self { Self { outer: vec![(1, Piece::circle(m, d / 2.0))], holes: vec![] } }
    /// `l` lies between the middles of its round ends, along x.
    pub fn slot(m: Point2, l: f64, d: f64) -> Self {
        let (r, a, b) = (d / 2.0, Point2::new(m.x - l / 2.0, m.y), Point2::new(m.x + l / 2.0, m.y));
        if l < 1e-9 { return Self::circle(m, d); }
        let u = Vec2::new(0.0, r);
        Self { outer: vec![(1, Piece::Line { a: a - u, b: b - u }), (2, Piece::Arc { a: b - u, b: b + u, c: b, r, left: true, full: false }), (3, Piece::Line { a: b + u, b: a + u }), (4, Piece::Arc { a: a + u, b: a - u, c: a, r, left: true, full: false })], holes: vec![] }
    }
}

/// The box around flat shapes, exact.
pub fn extent(all: &[Shape]) -> (Point2, Point2) {
    let mut lo = Point2::new(f64::INFINITY, f64::INFINITY);
    let mut hi = -lo;
    for (_, p) in all.iter().flat_map(|s| &s.outer) {
        if p.is_free() { let (a, b) = p.bounds(); lo = lo.min(a); hi = hi.max(b); }
        for q in [p.start(), p.end()] { lo = lo.min(q); hi = hi.max(q); }
        if let Piece::Arc { c, r, .. } = p { for k in 0..4 { let w = k as f64 * FRAC_PI_2; let q = Point2::new(c.x + r * w.cos(), c.y + r * w.sin()); if p.distance(q) < 1e-9 * r.max(1.0) { lo = lo.min(q); hi = hi.max(q); } } }
    }
    (lo, hi)
}

/// The shapes a sketch gives when none was picked: what is inside of a shape is a hole in it, what is inside of the
/// hole is solid again.
pub fn usual(r: &Regions) -> Vec<Region> { r.merge(&even(r)) }
fn even(r: &Regions) -> Vec<usize> {
    let inside: Vec<Point2> = r.list.iter().map(Region::point_inside).collect();
    let depth = |i: usize| r.list.iter().enumerate().filter(|(j, q)| *j != i && q.outline.area > r.list[i].outline.area && q.outline.contains(inside[i]) && !q.contains(inside[i])).count();
    (0..r.list.len()).filter(|i| depth(*i) % 2 == 0).collect()
}
/// The same, as they are remembered. A text that is solid as a whole is one of them.
pub fn usual_marks(r: &Regions) -> Vec<Wanted> {
    let mut all = even(r);
    let sets: Vec<&(u32, Vec<usize>)> = r.sets.iter().filter(|s| !s.1.is_empty() && s.1.iter().all(|i| all.contains(i))).collect();
    all.retain(|i| !sets.iter().any(|s| s.1.contains(i)));
    r.merge(&all).iter().map(remember).chain(sets.into_iter().map(|s| set(s.0))).collect()
}
fn set(n: u32) -> Wanted { Wanted { lines: vec![n], at: [0.0; 2] } }
/// How the area at this place in the list is remembered. A letter stands for its whole text.
pub fn mark(r: &Regions, i: usize) -> Wanted { r.sets.iter().find(|s| s.1.contains(&i)).map_or_else(|| remember(&r.list[i]), |s| set(s.0)) }

/// Finds the picked shapes again after the sketch has changed: by the lines around them, and by the place where several
/// have the same lines. `None` when one of them is gone.
pub fn again(r: &Regions, wanted: &[Wanted]) -> Option<Vec<Region>> {
    let mut hit = vec![];
    for w in wanted {
        if let [n] = w.lines[..] && let Some(s) = r.sets.iter().find(|s| s.0 == n) { if s.1.is_empty() { return None; } hit.extend(&s.1); continue; }
        let want: BTreeSet<u32> = w.lines.iter().map(|n| crate::repeat::kin(*n)).collect();
        let at = Point2::new(w.at[0], w.at[1]);
        let score = |q: &Region| {
            let has: BTreeSet<u32> = q.ents.iter().map(|e| crate::repeat::kin(e.number())).collect();
            let both = want.intersection(&has).count() as f64;
            both / (want.len() as f64 + has.len() as f64 - both).max(1.0) + if q.contains(at) { 0.02 } else { 0.0 }
        };
        let best = r.list.iter().enumerate().map(|(i, q)| (i, score(q))).filter(|b| b.1 > 0.34).max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))?;
        hit.push(best.0);
    }
    hit.sort_unstable();
    hit.dedup();
    Some(r.merge(&hit))
}

/// The shapes a step works on: those that were picked for it, or the usual ones when none was. If the picked one is gone
/// and there is just one shape now, nothing else can be meant, unless it was a text.
pub fn chosen(r: &Regions, wanted: &[Wanted]) -> Option<Vec<Region>> {
    if wanted.is_empty() { return Some(usual(r)); }
    again(r, wanted).or_else(|| Some(usual(r)).filter(|u| u.len() == 1 && wanted.len() == 1 && !matches!(wanted[0].lines[..], [n] if crate::lettering::text_of(n).is_some_and(|t| n == crate::lettering::whole(t)))))
}

/// How a picked shape is remembered.
pub fn remember(r: &Region) -> Wanted { let p = r.point_inside(); Wanted { lines: r.ents.iter().map(|e| e.number()).collect(), at: [(p.x * 1e3).round() / 1e3, (p.y * 1e3).round() / 1e3] } }

/// Puts pieces in a row, the first one at an open end, or at the piece nearest to `from`. `None` where they do not form one way.
pub fn chain(pieces: &[Piece], from: impl Fn(Point2) -> f64) -> Option<Vec<Piece>> {
    let near = |p: Point2, q: Point2| p.dist(q) < 1e-6;
    if let [p] = pieces { return Some(vec![if !p.is_full() && from(p.end()) < from(p.start()) { p.flip() } else { p.clone() }]); }
    let ends = |p: Point2| pieces.iter().map(|q| usize::from(near(q.start(), p)) + usize::from(near(q.end(), p))).sum::<usize>();
    if pieces.iter().any(|p| p.is_full() || ends(p.start()) > 2 || ends(p.end()) > 2) { return None; }
    let open: Vec<Point2> = pieces.iter().flat_map(|p| [p.start(), p.end()]).filter(|p| ends(*p) == 1).collect();
    let all = if open.is_empty() { pieces.iter().map(Piece::start).collect() } else { open };
    let mut at = all.into_iter().min_by(|a, b| from(*a).total_cmp(&from(*b)))?;
    let (mut left, mut row): (Vec<Piece>, Vec<Piece>) = (pieces.to_vec(), vec![]);
    while !left.is_empty() {
        let i = left.iter().position(|p| near(p.start(), at) || near(p.end(), at))?;
        let p = left.remove(i);
        let p = if near(p.start(), at) { p } else { p.flip() };
        at = p.end();
        row.push(p);
    }
    Some(row)
}

/// Lines so that each runs on into the next: round a closed row with the inside to the left, along an open one the way its first line was
/// drawn. `None` where some branch.
pub fn rows(lines: &[(u32, Piece)]) -> Option<Vec<(u32, Piece)>> {
    let near = |p: Point2, q: Point2| p.dist(q) < 1e-6;
    let mut left: Vec<(u32, Piece)> = lines.to_vec();
    let mut out: Vec<(u32, Piece)> = vec![];
    while !left.is_empty() {
        let mut one = vec![left.remove(0)];
        while let Some(i) = left.iter().position(|l| !l.1.is_full() && one.iter().any(|o| !o.1.is_full() && [o.1.start(), o.1.end()].iter().any(|p| near(*p, l.1.start()) || near(*p, l.1.end())))) { one.push(left.remove(i)); }
        let pieces: Vec<Piece> = one.iter().map(|l| l.1.clone()).collect();
        let row = chain(&pieces, |_| 0.0)?;
        let first = one.iter().min_by_key(|l| l.0)?;
        let closed = near(row[0].start(), row[row.len() - 1].end());
        let back = if closed { app_sketch::area(row.iter()) < 0.0 } else { !row.contains(&first.1) };
        let row: Vec<Piece> = if back { row.iter().rev().map(Piece::flip).collect() } else { row };
        for p in row { let n = one.iter().find(|l| l.1 == p || l.1.flip() == p)?.0; out.push((n, p)); }
    }
    Some(out)
}

/// Pieces of a drawing as a way in space.
pub fn way(frame: &Frame, row: &[Piece]) -> Path {
    let up = |p: Point2| frame.to_world(Vec3::new(p.x, p.y, 0.0));
    Path { segs: row.iter().flat_map(|p| match p {
        Piece::Line { a, b } => vec![Seg3::Line { a: up(*a), b: up(*b) }],
        Piece::Free(f) => {
            let mut l = nurbs(f).smooth_parts();
            // all the way round in two halves, like a circle
            if let [c] = &l[..] && f.full { let (a, b) = c.domain(); let (a, b) = c.split((a + b) / 2.0); l = vec![a, b]; }
            l.into_iter().map(|c| Seg3::Nurbs(c.map(up))).collect()
        }
        p if p.is_full() => vec![Seg3::Arc { a: up(p.start()), mid: up(p.at(0.25).0), b: up(p.at(0.5).0) }, Seg3::Arc { a: up(p.at(0.5).0), mid: up(p.at(0.75).0), b: up(p.start()) }],
        p => vec![Seg3::Arc { a: up(p.start()), mid: up(p.at(0.5).0), b: up(p.end()) }],
    }).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_sketch::Sketch;

    fn p(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
    fn boxed(s: &mut Sketch, a: Point2, b: Point2) { for (q, r) in [(a, p(b.x, a.y)), (p(b.x, a.y), b), (b, p(a.x, b.y)), (p(a.x, b.y), a)] { s.line(q, r).unwrap(); } }

    #[test]
    fn a_ring_in_a_sketch_stays_a_hole() {
        let mut s = Sketch::new();
        boxed(&mut s, p(-20.0, -20.0), p(20.0, 20.0));
        s.circle(p(0.0, 0.0), 12.0).unwrap();
        s.circle(p(0.0, 0.0), 5.0).unwrap();
        let r = s.regions();
        assert_eq!(r.list.len(), 3);
        let u = usual(&r);
        assert_eq!(u.len(), 2);
        let area: f64 = u.iter().map(|r| r.area).sum();
        assert!((area - (1600.0 - std::f64::consts::PI * (144.0 - 25.0))).abs() < 1e-6, "{area}");
        // Picked shapes are found again when something moved.
        let ring = r.list.iter().find(|r| r.contains(p(8.0, 0.0))).unwrap();
        let w = remember(ring);
        let mut t = s.clone();
        let c = t.entities().iter().filter(|e| e.what.is_round()).map(|e| e.id).next().unwrap();
        t.set_radius(c, 14.0).unwrap();
        let g = again(&t.regions(), &[w]).unwrap();
        assert_eq!(g.len(), 1);
        assert!((g[0].area - std::f64::consts::PI * (196.0 - 25.0)).abs() < 1e-6);
        assert!(again(&Sketch::new().regions(), &[remember(ring)]).is_none());
    }

    #[test]
    fn shapes_of_a_step_go_round() {
        for (s, a) in [(Shape::rect(p(3.0, 4.0), 20.0, 10.0, 0.0), 200.0), (Shape::rect(p(3.0, 4.0), 20.0, 10.0, 2.0), 200.0 - 4.0 * (4.0 - std::f64::consts::PI)), (Shape::rect(p(0.0, 0.0), 20.0, 10.0, 9.0), 100.0 + std::f64::consts::PI * 25.0), (Shape::slot(p(1.0, 2.0), 20.0, 10.0), 200.0 + std::f64::consts::PI * 25.0)] {
            for (i, (_, q)) in s.outer.iter().enumerate() { assert!(q.end().dist(s.outer[(i + 1) % s.outer.len()].1.start()) < 1e-9); }
            let got: f64 = s.outer.iter().map(|(_, q)| q.start().cross(q.end()) / 2.0 + if let Piece::Arc { r, .. } = q { let w = q.length() / r; r * r * (w - w.sin()) / 2.0 } else { 0.0 }).sum();
            assert!((got - a).abs() < 1e-9, "{got} instead of {a}");
        }
    }

    #[test]
    fn pieces_make_a_way() {
        let (a, b, c) = (p(0.0, 0.0), p(10.0, 0.0), p(15.0, 5.0));
        let arc = Piece::Arc { a: b, b: c, c: p(10.0, 5.0), r: 5.0, left: true, full: false };
        let row = chain(&[arc.flip(), Piece::Line { a: b, b: a }], |q| q.dist(a)).unwrap();
        assert_eq!((row[0].start(), row[0].end(), row[1].end()), (a, b, c));
        assert!(chain(&[arc, Piece::Line { a: p(50.0, 0.0), b: p(60.0, 0.0) }], |q| q.dist(a)).is_none());
        assert_eq!(way(&Frame::WORLD, &[Piece::circle(a, 4.0)]).segs.len(), 2);
    }
}

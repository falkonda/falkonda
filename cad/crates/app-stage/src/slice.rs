//! Where a flat cut goes through a thing.
use crate::mesh::{Cut, Mesh};
use kern_math::{Point3, Vec2, Vec3};
use std::collections::HashMap;

/// A line around cut material. Seen from the side that is taken away, the material lies to its left.
#[derive(Clone, Debug, Default)]
pub struct Ring {
    pub pts: Vec<Point3>,
    /// The face that each piece belongs to: the piece from this corner to the next, the last one back to the first.
    pub face: Vec<u32>,
    /// It does not come back to where it began, since the thing has gaps. The last piece is none then.
    pub open: bool,
}

/// An edge of a triangle, told by its two places, the smaller one first.
type Side = [[u32; 3]; 2];

impl Mesh {
    /// The lines around the material where the plane goes through, as the side that stays sees it.
    ///
    /// They are followed from triangle to triangle over the edges these share, never by how near two places are, so a closed
    /// thing always gives closed lines, also where the plane goes exactly through corners.
    pub fn slice(&self, cut: Cut) -> Vec<Ring> {
        // -0 and 0 are one place
        let at = |i: u32| { let c = &self.v[i as usize]; [c[0] + 0.0, c[1] + 0.0, c[2] + 0.0] };
        let high = |p: [f32; 3]| cut.n.x * p[0] as f64 + cut.n.y * p[1] as f64 + cut.n.z * p[2] as f64 - cut.d;
        // the same two places give the same answer from both triangles
        let cross = |a: [f32; 3], b: [f32; 3]| -> (Side, Point3) {
            let (ka, kb) = (a.map(f32::to_bits), b.map(f32::to_bits));
            let (a, b, k) = if ka <= kb { (a, b, [ka, kb]) } else { (b, a, [kb, ka]) };
            let (p, q) = (Point3::new(a[0] as f64, a[1] as f64, a[2] as f64), Point3::new(b[0] as f64, b[1] as f64, b[2] as f64));
            let (h, g) = (high(a), high(b));
            (k, p.lerp(q, (h / (h - g)).clamp(0.0, 1.0)))
        };
        // every triangle the plane goes through has one side that leads down and one that leads up
        let mut list: Vec<(Side, Side, Point3, Point3, u32)> = vec![];
        for t in self.across(cut) {
            let c = self.tri[t as usize].map(at);
            let up = c.map(|p| high(p) >= 0.0);
            let Some(i) = (0..3).find(|i| up[*i] && !up[(*i + 1) % 3]) else { continue };
            let Some(j) = (0..3).find(|j| !up[*j] && up[(*j + 1) % 3]) else { continue };
            let ((k, p), (l, q)) = (cross(c[i], c[(i + 1) % 3]), cross(c[j], c[(j + 1) % 3]));
            list.push((k, l, p, q, self.face_of(t as usize)));
        }
        let mut from: HashMap<Side, Vec<usize>> = HashMap::with_capacity(list.len());
        let mut into: HashMap<Side, usize> = HashMap::with_capacity(list.len());
        for (i, s) in list.iter().enumerate() { from.entry(s.0).or_default().push(i); *into.entry(s.1).or_default() += 1; }
        // what has no beginning is followed first, so that a gap does not break a line in two
        let mut order: Vec<usize> = (0..list.len()).collect();
        order.sort_by_key(|i| into.contains_key(&list[*i].0));
        let mut used = vec![false; list.len()];
        let mut out = vec![];
        for i in order {
            if used[i] { continue; }
            let (mut r, mut k) = (Ring::default(), i);
            loop {
                used[k] = true;
                let s = &list[k];
                r.pts.push(s.2);
                r.face.push(s.4);
                if s.1 == list[i].0 { break; }
                match from.get(&s.1).and_then(|l| l.iter().find(|n| !used[**n])) { Some(n) => k = *n, None => { r.pts.push(s.3); r.face.push(s.4); r.open = true; break; } }
            }
            // pieces without a length say nothing
            let mut n = 0;
            for j in 0..r.pts.len() { if j + 1 == r.pts.len() && r.open || r.pts[j].dist(r.pts[(j + 1) % r.pts.len()]) > 1e-7 { (r.pts[n], r.face[n]) = (r.pts[j], r.face[j]); n += 1; } }
            r.pts.truncate(n);
            r.face.truncate(n);
            if n > if r.open { 1 } else { 2 } { out.push(r); }
        }
        out
    }
}

impl Mesh {
    /// Whether the triangles leave no gap: every side has its other half.
    pub fn closed(&self) -> bool {
        let at = |i: u32| { let c = &self.v[i as usize]; [c[0] + 0.0, c[1] + 0.0, c[2] + 0.0].map(f32::to_bits) };
        let mut n: HashMap<Side, i32> = HashMap::with_capacity(self.tri.len() * 2);
        for t in &self.tri { let c = t.map(at); for i in 0..3 { let (a, b) = (c[i], c[(i + 1) % 3]); if a != b { *n.entry(if a < b { [a, b] } else { [b, a] }).or_default() += if a < b { 1 } else { -1 }; } } }
        n.values().all(|n| *n == 0)
    }
}

/// Fills the closed lines of a cut, holes left out: triangles that look to the side that is taken away, each with the line
/// around it.
pub fn filled(rings: &[Ring], cut: Cut) -> Vec<(usize, [Point3; 3])> {
    let x = (if cut.n.z.abs() > 0.9 { Vec3::X } else { Vec3::Z }).cross(cut.n).normalized().unwrap_or(Vec3::X);
    let y = cut.n.cross(x);
    let flat = |r: &Ring| r.pts.iter().map(|p| Vec2::new(p.dot(x), p.dot(y))).collect::<Vec<_>>();
    let all: Vec<(usize, f64, Vec<Vec2>)> = rings.iter().enumerate().filter(|r| !r.1.open).map(|(i, r)| (i, r.area(cut), flat(r))).filter(|r| r.1.abs() > 1e-9).collect();
    // a thing whose triangles look inwards
    let turn = if all.iter().map(|r| r.1).sum::<f64>() < 0.0 { -1.0 } else { 1.0 };
    let mut outer: Vec<(&(usize, f64, Vec<Vec2>), Vec<Vec<Vec2>>)> = all.iter().filter(|r| r.1 * turn > 0.0).map(|r| (r, vec![])).collect();
    // a hole belongs to the smallest outline around it
    for h in all.iter().filter(|r| r.1 * turn < 0.0) {
        if let Some(o) = outer.iter_mut().filter(|o| o.0.1.abs() > h.1.abs() && around(&o.0.2, h.2[0])).min_by(|a, b| a.0.1.abs().total_cmp(&b.0.1.abs())) { o.1.push(h.2.clone()); }
    }
    let base = cut.n * cut.d;
    outer.iter().flat_map(|(r, holes)| crate::fill::triangles(&r.2, holes).into_iter().map(|t| (r.0, t.map(|p| base + x * p.x + y * p.y)))).collect()
}
/// Whether a line goes around a place.
fn around(l: &[Vec2], p: Vec2) -> bool {
    (0..l.len()).filter(|i| { let (a, b) = (l[*i], l[(i + 1) % l.len()]); (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) }).count() % 2 == 1
}

impl Ring {
    /// From corner `i` to the next one.
    pub fn piece(&self, i: usize) -> (Point3, Point3) { (self.pts[i], self.pts[(i + 1) % self.pts.len()]) }
    pub fn pieces(&self) -> usize { self.pts.len() - usize::from(self.open) }
    /// All the way around, the first place again at the end.
    pub fn around(&self) -> Vec<Point3> { let mut l = self.pts.clone(); if !self.open { l.extend(self.pts.first().copied()); } l }
    /// What it encloses, less than nothing for a hole.
    pub fn area(&self, cut: Cut) -> f64 {
        let Some(o) = self.pts.first().copied() else { return 0.0 };
        (0..self.pieces()).map(|i| { let (a, b) = self.piece(i); (a - o).cross(b - o).dot(cut.n) / 2.0 }).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::tests::{block, pipe};

    #[test]
    fn a_cut_block_has_one_line_around_it() {
        let m = block(10.0, 20.0, 5.0);
        for (n, d, want) in [(Vec3::X, 3.0, 100.0), (-Vec3::X, -3.0, 100.0), (Vec3::Y, 7.0, 50.0), (Vec3::Z, 1.25, 200.0)] {
            let c = Cut { n, d };
            let r = m.slice(c);
            assert_eq!(r.len(), 1);
            assert!(!r[0].open && (r[0].area(c) - want).abs() < 1e-6, "{n:?}: {}", r[0].area(c));
            assert!(r[0].pts.iter().all(|p| (p.dot(n) - d).abs() < 1e-6));
        }
        assert!(m.slice(Cut { n: Vec3::X, d: 11.0 }).is_empty() && m.slice(Cut { n: Vec3::X, d: -1.0 }).is_empty());
    }

    /// Exactly on a face it shows what the side that stays has there.
    #[test]
    fn a_cut_on_a_face_belongs_to_the_side_that_stays() {
        let m = block(10.0, 20.0, 5.0);
        let (top, under) = (Cut { n: Vec3::Z, d: 5.0 }, Cut { n: -Vec3::Z, d: -5.0 });
        assert!((m.slice(top)[0].area(top) - 200.0).abs() < 1e-9);
        assert!(m.slice(under).is_empty());
    }

    /// Through corners, along edges and askew: always closed lines, and holes count less than nothing.
    #[test]
    fn a_pipe_is_cut_anywhere() {
        let m = pipe(10.0, 6.0, 30.0, 48);
        let level = Cut { n: Vec3::Z, d: 12.0 };
        let r = m.slice(level);
        assert_eq!(r.len(), 2);
        let ring = |r: f64| 24.0 * r * r * (std::f64::consts::TAU / 48.0).sin();
        let area: f64 = r.iter().map(|r| r.area(level)).sum();
        assert!((area - (ring(10.0) - ring(6.0))).abs() < 1e-4, "{area}");
        assert_eq!(r.iter().filter(|r| r.area(level) < 0.0).count(), 1);
        // the middle plane goes through corners of all four walls
        let mid = Cut { n: Vec3::X, d: 0.0 };
        let r = m.slice(mid);
        assert_eq!(r.len(), 2);
        assert!((r.iter().map(|r| r.area(mid)).sum::<f64>() - 2.0 * 4.0 * 30.0).abs() < 1e-3);
        for k in 0..200 {
            let a = k as f64 * 0.7;
            let n = Vec3::new(a.cos(), a.sin(), (a * 1.7).sin()).normalized().unwrap();
            let c = Cut { n, d: (a * 3.1).sin() * 9.0 };
            for r in m.slice(c) { assert!(!r.open, "cut {k}"); }
        }
    }

    #[test]
    fn a_cut_is_filled_without_its_holes() {
        let m = pipe(10.0, 6.0, 30.0, 48);
        assert!(m.closed());
        for c in [Cut { n: Vec3::Z, d: 12.0 }, Cut { n: -Vec3::Z, d: -12.0 }, Cut { n: Vec3::X, d: 0.5 }, Cut { n: -Vec3::Y, d: 7.0 }] {
            let r = m.slice(c);
            let want: f64 = r.iter().map(|r| r.area(c)).sum();
            let t = filled(&r, c);
            let got: f64 = t.iter().map(|(_, t)| (t[1] - t[0]).cross(t[2] - t[0]).dot(c.n) / 2.0).sum();
            assert!(want > 1.0 && (got - want).abs() < 1e-3, "{got} instead of {want}");
            assert!(t.iter().all(|(_, t)| t.iter().all(|p| (p.dot(c.n) - c.d).abs() < 1e-6)));
        }
        let b = block(10.0, 20.0, 5.0);
        assert!(!Mesh::new(b.v.clone(), b.tri[2..].to_vec(), 6, vec![]).closed());
    }

    #[test]
    fn a_thing_with_a_gap_gives_an_open_line() {
        let mut m = block(10.0, 20.0, 5.0);
        // one side is missing
        m = Mesh::new(m.v.clone(), m.tri[2..].to_vec(), 6, vec![]);
        let c = Cut { n: Vec3::Z, d: 1.0 };
        let r = m.slice(c);
        assert_eq!(r.len(), 1);
        assert!(r[0].open && (0..r[0].pieces()).map(|i| { let (a, b) = r[0].piece(i); a.dist(b) }).sum::<f64>() > 39.9);
    }
}

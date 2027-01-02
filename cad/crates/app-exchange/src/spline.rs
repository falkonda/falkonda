//! Closed splines that begin somewhere else. A closed curve, or a surface that meets itself, has one place where its spline
//! begins. Here it is cut open and joined at another place. The shape stays exactly as it was.
use crate::sketch::point3;
use cadmpeg_ir::geometry::nurbs::{NurbsCurve, NurbsPoleGrid, NurbsSurface, NurbsSurfaceAxis, WeightedPole3};
use cadmpeg_ir::math::Point3;
use cadmpeg_ir::scalar::NonZeroReal;
use kern_math::Vec3;

pub const NEAR: f64 = 1e-5;
/// Edges of several pieces may run this far beside the surface that they bound.
pub const WIDE: f64 = 1e-3;

/// A spline of rows of poles: one row of a curve is one pole, one of a surface is as wide as the surface. Poles are kept times their weight.
#[derive(Clone)]
pub struct Rows { d: usize, k: Vec<f64>, p: Vec<Vec<(Vec3, f64)>> }
impl Rows {
    pub fn curve(c: &NurbsCurve) -> Option<Self> {
        let (l, w) = (c.pole_rows(), c.weights());
        let p = (0..c.knots().len().checked_sub(c.degree() as usize + 1)?).map(|i| { let w = w.as_ref().map_or(1.0, |w| w[i].get()); Some(vec![(point3(l.point_at(i)?) * w, w)]) }).collect::<Option<_>>()?;
        Some(Self { d: c.degree() as usize, k: c.knots().iter().copied().collect(), p })
    }
    /// A surface along its first direction, or along its second one.
    pub fn surface(s: &NurbsSurface, second: bool) -> Self {
        let grid = s.control_grid();
        let at = |u: usize, v: usize| { let w = s.weight(u, v).map_or(1.0, |w| w.get()); (point3(grid[u][v]) * w, w) };
        let (nu, nv) = (s.u_count(), s.v_count());
        if second { Self { d: s.v_degree() as usize, k: s.v_knots().iter().copied().collect(), p: (0..nv).map(|v| (0..nu).map(|u| at(u, v)).collect()).collect() } }
        else { Self { d: s.u_degree() as usize, k: s.u_knots().iter().copied().collect(), p: (0..nu).map(|u| (0..nv).map(|v| at(u, v)).collect()).collect() } }
    }
    /// The surface whose first direction this is.
    pub fn first(&self, other: &Self) -> Option<NurbsSurface> {
        let spot = |(p, w): (Vec3, f64)| { let p = p / w; Point3 { x: p.x, y: p.y, z: p.z } };
        let flat = self.p.iter().flatten().all(|p| p.1 == 1.0);
        let poles = if flat { NurbsPoleGrid::Polynomial { rows: self.p.iter().map(|r| r.iter().map(|p| spot(*p)).collect()).collect() } }
            else { NurbsPoleGrid::Rational { rows: self.p.iter().map(|r| r.iter().map(|p| Some(WeightedPole3 { point: spot(*p), weight: NonZeroReal::new(p.1)? })).collect::<Option<_>>()).collect::<Option<_>>()? } };
        NurbsSurface::new(NurbsSurfaceAxis::new(self.d as u32, self.k.clone(), false), NurbsSurfaceAxis::new(other.d as u32, other.k.clone(), false), poles, false).ok()
    }
    /// The curve pulled from one distance along `way` to another.
    pub fn pulled(&self, way: Vec3, from: f64, to: f64) -> Option<NurbsSurface> {
        let wide = Self { p: self.p.iter().map(|r| [from, to].map(|f| (r[0].0 + way * (f * r[0].1), r[0].1)).to_vec()).collect(), ..self.clone() };
        wide.first(&Self { d: 1, k: vec![0.0, 0.0, to - from, to - from], p: vec![] })
    }
    /// The same poles along the other direction, whose degree and knots `other` has.
    pub fn across(&self, other: &Self) -> Self { Self { d: other.d, k: other.k.clone(), p: (0..self.width()).map(|j| self.p.iter().map(|r| r[j]).collect()).collect() } }
    /// Whether it only goes straight from one row to another that is the same.
    pub fn straight(&self) -> bool {
        let [a, b] = &self.p[..] else { return false };
        let d = b[0].0 / b[0].1 - a[0].0 / a[0].1;
        self.d == 1 && a.iter().zip(b).all(|(x, y)| (y.0 / y.1 - x.0 / x.1).dist(d) < NEAR && (x.1 - y.1).abs() < 1e-9)
    }
    /// The direction from its first row to its last.
    pub fn way(&self) -> Option<Vec3> { let (a, b) = (self.p.first()?.first()?, self.p.last()?.first()?); (b.0 / b.1 - a.0 / a.1).normalized() }
    /// How far its poles reach along a direction.
    pub fn reach(&self, way: Vec3) -> [f64; 2] { self.p.iter().flatten().map(|p| (p.0 / p.1).dot(way)).fold([f64::MAX, f64::MIN], |r, x| [r[0].min(x), r[1].max(x)]) }
    pub fn rows(&self) -> usize { self.p.len() }
    /// Points of a lane, four in each stretch between its knots.
    pub fn points(&self, lane: usize) -> Vec<Vec3> {
        let mut k = self.k[self.d..=self.p.len()].to_vec();
        k.dedup();
        let each = if self.d == 1 { 1 } else { 4 };
        k.windows(2).flat_map(|w| (0..each).map(move |j| w[0] + (w[1] - w[0]) * f64::from(j) / f64::from(each))).chain(k.last().copied()).map(|t| self.at(t, lane)).collect()
    }
    pub fn width(&self) -> usize { self.p[0].len() }
    pub fn ends(&self) -> [f64; 2] { [self.k[self.d], self.k[self.p.len()]] }
    /// The row that belongs to these numbers: a point of the spline where all are the same, a pole of it where they are knots.
    fn bloom(&self, span: usize, at: &[f64]) -> Vec<(Vec3, f64)> {
        let mut l: Vec<Vec<(Vec3, f64)>> = self.p[span - self.d..=span].to_vec();
        for r in 1..=self.d {
            for j in (r..=self.d).rev() {
                let (a, b) = (self.k[j + span - self.d], self.k[j + 1 + span - r]);
                let f = if b > a { (at[r - 1] - a) / (b - a) } else { 0.0 };
                l[j] = l[j - 1].iter().zip(&l[j]).map(|(x, y)| (x.0 * (1.0 - f) + y.0 * f, x.1 * (1.0 - f) + y.1 * f)).collect();
            }
        }
        l.pop().unwrap_or_default()
    }
    /// Whether it begins and ends at poles.
    pub fn tight(&self) -> bool { let [a, b] = self.ends(); self.k[0] == a && self.k[self.k.len() - 1] == b }
    /// The part of the spline between two of its numbers, which then ends there.
    pub fn cut(&self, a: f64, b: f64) -> Self {
        let mut k = vec![a; self.d + 1];
        k.extend(self.k.iter().filter(|x| **x > a && **x < b));
        let n = k.len();
        k.extend(vec![b; self.d + 1]);
        let p = (0..n).map(|i| {
            // Any stretch on which this pole counts will do.
            let j = (i..=i + self.d).find(|j| k[j + 1] > k[*j]).unwrap_or(i);
            let half = 0.5 * (k[j] + k[j + 1]);
            let span = (self.d..self.p.len()).rev().find(|s| self.k[*s] <= half).unwrap_or(self.d);
            self.bloom(span, &k[i + 1..=i + self.d])
        }).collect();
        Self { d: self.d, k, p }
    }
    /// The line across the spline at one of its numbers, along the direction of `other`.
    pub fn line(&self, other: &Self, t: f64) -> Option<NurbsCurve> {
        let span = (self.d..self.p.len()).rev().find(|s| self.k[*s] <= t).unwrap_or(self.d);
        let [a, b] = other.ends();
        Self { p: self.bloom(span, &vec![t; self.d]).into_iter().map(|p| vec![p]).collect(), ..other.clone() }.cut(a, b).lane()
    }
    /// An arc of an ellipse from one angle to another, less than half a turn away. `x` and `y` are its half axes.
    pub fn arc(o: Vec3, x: Vec3, y: Vec3, from: f64, to: f64) -> Option<Self> {
        let (half, mid) = ((0.5 * (to - from)).cos(), 0.5 * (from + to));
        if half < 0.1 { return None; }
        let at = |a: f64| o + x * a.cos() + y * a.sin();
        Some(Self { d: 2, k: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], p: vec![vec![(at(from), 1.0)], vec![(o * half + x * mid.cos() + y * mid.sin(), half)], vec![(at(to), 1.0)]] })
    }
    /// Every pole at another place.
    pub fn moved(&self, to: &dyn Fn(Vec3) -> Vec3) -> Self { Self { p: self.p.iter().map(|r| r.iter().map(|p| (to(p.0 / p.1) * p.1, p.1)).collect()).collect(), ..self.clone() } }
    /// The other way round.
    pub fn back(&self) -> Self {
        let [a, b] = self.ends();
        Self { d: self.d, k: self.k.iter().rev().map(|k| a + b - k).collect(), p: self.p.iter().rev().cloned().collect() }
    }
    /// Its first lane turned once around an axis. The turn is the first direction: only there the kernel knows a side that is a point.
    pub fn around(&self, o: Vec3, axis: Vec3) -> Option<NurbsSurface> {
        const RING: [(f64, f64); 9] = [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0), (-1.0, 0.0), (-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (1.0, 0.0)];
        let p = self.p.iter().map(|r| {
            let (p, w) = (r[0].0 / r[0].1, r[0].1);
            let foot = o + axis * (p - o).dot(axis);
            let (x, y) = (p - foot, axis.cross(p - foot));
            RING.iter().enumerate().map(|(i, (c, s))| { let w = if i % 2 == 1 { w * std::f64::consts::FRAC_1_SQRT_2 } else { w }; ((foot + x * *c + y * *s) * w, w) }).collect()
        }).collect();
        Self { p, ..self.clone() }.across(&Self { d: 2, k: vec![0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0], p: vec![] }).first(self)
    }
    /// The curve of its first lane.
    pub fn lane(self) -> Option<NurbsCurve> {
        let l = self;
        NurbsCurve::from_lanes(l.d as u32, l.k, l.p.iter().map(|r| { let p = r[0].0 / r[0].1; Point3 { x: p.x, y: p.y, z: p.z } }).collect(), l.p.iter().any(|r| r[0].1 != 1.0).then(|| l.p.iter().map(|r| r[0].1).collect()), false).ok()
    }
    /// With its poles on its ends, if it is closed.
    pub fn closed(&self) -> Option<Self> {
        if self.d == 0 || self.k.len() != self.p.len() + self.d + 1 { return None; }
        let [a, b] = self.ends();
        let s = if self.tight() { self.clone() } else { self.cut(a, b) };
        s.p[0].iter().zip(&s.p[s.p.len() - 1]).all(|(x, y)| (x.0 / x.1).dist(y.0 / y.1) < NEAR && (x.1 - y.1).abs() < 1e-9).then_some(s)
    }
    /// A closed spline from another of its numbers on, once around.
    pub fn from(&self, at: f64) -> Self {
        let (n, [a, b]) = (self.p.len(), self.ends());
        if at <= a || at >= b { return self.clone(); }
        let mut k = self.k[..n].to_vec();
        k.extend(vec![b; self.d]);
        k.extend(self.k[self.d + 1..].iter().map(|x| x + b - a));
        let p = self.p.iter().chain(&self.p[1..]).cloned().collect();
        Self { d: self.d, k, p }.cut(at, at + b - a)
    }
    /// One of its knots if this number is meant to be one. Two knots that differ in the last digit are a corner that nobody wanted.
    pub fn snap(&self, t: f64) -> f64 { let [a, b] = self.ends(); self.k.iter().copied().find(|k| (k - t).abs() < 1e-9 * (b - a)).unwrap_or(t) }
    /// The numbers inside of it where the curve has a corner.
    pub fn corners(&self) -> Vec<f64> {
        let [a, b] = self.ends();
        let mut out = vec![];
        for i in self.d + 1..self.p.len() {
            let k = self.k[i];
            // as many equal numbers as its degree, seen from the first of them, let it turn at once
            if k <= a || k >= b || self.k[i - 1] == k || self.k[i..].iter().take_while(|x| **x == k).count() < self.d { continue; }
            let p = |j: usize| self.p[j][0].0 / self.p[j][0].1;
            // where it stands still for a while is an end too
            let still = |d: Vec3| if d.norm() < 1e-7 { None } else { d.normalized() };
            match (still(p(i - 1) - p(i - 2)), still(p(i) - p(i - 1))) { (Some(x), Some(y)) if x.dot(y) >= 1.0 - 1e-8 => {} (None, None) => {} _ => out.push(k) }
        }
        out
    }
    pub fn at(&self, t: f64, lane: usize) -> Vec3 {
        let one = Self { d: self.d, k: self.k.clone(), p: vec![] };
        let span = (self.d..self.p.len()).rev().find(|s| one.k[*s] <= t).unwrap_or(self.d);
        let lanes = Self { p: self.p[span - self.d..=span].iter().map(|r| vec![r[lane]]).collect(), k: self.k[span - self.d..=span + self.d + 1].to_vec(), d: self.d };
        lanes.bloom(self.d, &vec![t; self.d]).first().map_or(Vec3::ZERO, |p| p.0 / p.1)
    }
    /// Where a lane goes through a place, or past it along `way`.
    pub fn find(&self, q: Vec3, lane: usize, way: Option<Vec3>, near: f64) -> Option<f64> {
        let far = |t: f64| { let r = self.at(t, lane) - q; way.map_or(r, |w| r - w * r.dot(w)).norm() };
        let mut t: Vec<f64> = self.k[self.d..=self.p.len()].to_vec();
        t.dedup();
        // A knot is taken as it is.
        if let Some(k) = t.iter().find(|k| far(**k) < 1e-7) { return Some(*k); }
        let t: Vec<f64> = t.windows(2).flat_map(|w| (0..8).map(move |i| w[0] + (w[1] - w[0]) * f64::from(i) / 8.0)).chain(t.last().copied()).collect();
        let i = (0..t.len()).min_by(|a, b| far(t[*a]).total_cmp(&far(t[*b])))?;
        let (mut a, mut b) = (t[i.saturating_sub(1)], t[(i + 1).min(t.len() - 1)]);
        for _ in 0..80 {
            let (x, y) = (a + (b - a) * 0.382, a + (b - a) * 0.618);
            if far(x) < far(y) { b = y } else { a = x }
        }
        let t = 0.5 * (a + b);
        (far(t) < near).then_some(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A closed cubic of six poles whose knots go on beyond its ends, as SolidWorks writes them.
    #[test]
    fn begins_elsewhere_and_stays_the_same() {
        let ring = [(3.0, 0.0), (2.0, 2.0), (-1.0, 3.0), (-3.0, 0.0), (-1.0, -2.0), (2.0, -3.0)];
        let p = (0..9).map(|i| { let (x, y) = ring[i % 6]; [0.0, 4.0].map(|z| (Vec3::new(x, y, z), 1.0)).to_vec() }).collect();
        let loose = Rows { d: 3, k: (0..13).map(|i| f64::from(i) - 3.0).collect(), p };
        let s = loose.closed().unwrap();
        assert!(s.p[0][0].0.dist(s.at(0.0, 0)) < 1e-12 && s.at(2.3, 1).dist(loose.at(2.3, 1)) < 1e-12);
        let q = s.at(2.3, 0);
        let u = s.find(q, 0, None, NEAR).unwrap();
        assert!((u - 2.3).abs() < 1e-6 && s.find(q + Vec3::Z * 9.0, 0, Some(Vec3::Z), NEAR).is_some_and(|x| (x - u).abs() < 1e-6) && s.find(q + Vec3::Z, 0, None, NEAR).is_none());
        let t = s.from(u);
        assert!(t.p[0][0].0.dist(q) < 1e-5 && t.closed().is_some());
        for i in 0..60 { let x = f64::from(i) / 10.0; assert!(t.at(if x < u { x + 6.0 } else { x }, 1).dist(s.at(x, 1)) < 1e-12, "{x}"); }
    }
}

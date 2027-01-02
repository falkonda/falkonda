//! Outlines of wheels as few exact curves, for a kernel that makes solids of them. The middle of the first tooth looks along x, and the way
//! goes counter-clockwise.

use ecad_say::{Said, say};
use crate::tooth::{Spot, Wheel};
use crate::worm::Worm;
use std::f64::consts::{PI, TAU};

/// A piece of an outline: around the middle from one angle to another, or a smooth curve through places.
#[derive(Clone, Debug, PartialEq)]
pub enum Bit { Round { r: f64, from: f64, to: f64 }, Curve(Vec<[f64; 2]>), Line([f64; 2], [f64; 2]) }
pub fn at(r: f64, a: f64) -> [f64; 2] { [r * a.cos(), r * a.sin()] }
impl Bit {
    pub fn ends(&self) -> [[f64; 2]; 2] { match self { Bit::Round { r, from, to } => [at(*r, *from), at(*r, *to)], Bit::Curve(l) => [l[0], l[l.len() - 1]], Bit::Line(a, b) => [*a, *b] } }
}

/// A spline of degree three through places, as even as it can be: its knots and its poles.
pub fn spline(p: &[[f64; 2]]) -> (Vec<f64>, Vec<[f64; 2]>) {
    let n = p.len();
    assert!(n > 1, "a curve needs two places");
    let mut t = vec![0.0; n];
    for i in 1..n { t[i] = t[i - 1] + (p[i][0] - p[i - 1][0]).hypot(p[i][1] - p[i - 1][1]).max(1e-12); }
    let long = t[n - 1];
    for v in &mut t { *v /= long; }
    let sub = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
    // the direction at each end, from the parabola through the three places there
    let end = |a: usize, b: usize, c: usize| -> [f64; 2] {
        if n == 2 { let d = sub(p[1], p[0]); return d; }
        let (h1, h2) = (t[b] - t[a], t[c] - t[a]);
        let (d1, d2) = (sub(p[b], p[a]), sub(p[c], p[a]));
        [0, 1].map(|i| (d1[i] / h1 * h2 - d2[i] / h2 * h1) / (h2 - h1))
    };
    let (first, last) = (end(0, 1, 2.min(n - 1)), end(n - 1, n.saturating_sub(2), n.saturating_sub(3)));
    // the directions in between, so that it bends evenly through every place
    let h: Vec<f64> = (1..n).map(|i| t[i] - t[i - 1]).collect();
    let mut m = vec![[0.0; 2]; n];
    (m[0], m[n - 1]) = (first, last);
    if n > 2 {
        let (mut c, mut d) = (vec![0.0; n], vec![[0.0; 2]; n]);
        d[0] = first;
        for i in 1..n - 1 {
            let (a, b, e) = (h[i], 2.0 * (h[i - 1] + h[i]), h[i - 1]);
            let (s0, s1) = (sub(p[i], p[i - 1]).map(|v| v / h[i - 1]), sub(p[i + 1], p[i]).map(|v| v / h[i]));
            let r = [0, 1].map(|k| 3.0 * (h[i] * s0[k] + h[i - 1] * s1[k]));
            let q = b - a * c[i - 1];
            c[i] = e / q;
            d[i] = [0, 1].map(|k| (r[k] - a * d[i - 1][k]) / q);
        }
        for i in (1..n - 1).rev() { m[i] = [0, 1].map(|k| d[i][k] - c[i] * m[i + 1][k]); }
    }
    // the same with single knots: the poles of a spline whose pieces are known
    let mut knots = vec![0.0; 4];
    knots.extend(&t[1..n - 1]);
    knots.extend([1.0; 4]);
    let mut poles = vec![p[0], [0, 1].map(|k| p[0][k] + m[0][k] * h[0] / 3.0)];
    for i in 1..n - 1 {
        // what the piece before gives for the three knots around the place
        let second = [0, 1].map(|k| (6.0 * (p[i - 1][k] - p[i][k]) / h[i - 1] + 2.0 * m[i - 1][k] + 4.0 * m[i][k]) / h[i - 1]);
        let (u, w) = (-h[i - 1], h[i]);
        poles.push([0, 1].map(|k| p[i][k] + m[i][k] * (u + w) / 3.0 + second[k] / 2.0 * (u * w) / 3.0));
    }
    poles.push([0, 1].map(|k| p[n - 1][k] - m[n - 1][k] * h[n - 2] / 3.0));
    poles.push(p[n - 1]);
    (knots, poles)
}

/// All teeth of one wheel from half a tooth: its places from the ground up, in curves one after the other.
fn teeth(n: usize, half: &[Vec<Spot>]) -> Vec<Bit> {
    let (ground, top) = (half[0][0], *half[half.len() - 1].last().expect("a curve has places"));
    let step = TAU / n as f64;
    let mut out = vec![];
    for i in 0..n {
        let mid = step * i as f64;
        if step / 2.0 - ground.1 > 1e-7 { out.push(Bit::Round { r: ground.0, from: mid - step + ground.1, to: mid - ground.1 }); }
        for c in half { out.push(Bit::Curve(c.iter().map(|(r, a)| at(*r, mid - a)).collect())); }
        out.push(Bit::Round { r: top.0, from: mid - top.1, to: mid + top.1 });
        for c in half.iter().rev() { out.push(Bit::Curve(c.iter().rev().map(|(r, a)| at(*r, mid + a)).collect())); }
    }
    join(&mut out);
    out
}
/// The ends of neighbours are one place.
fn join(l: &mut [Bit]) {
    for i in 0..l.len() {
        let next = (i + 1) % l.len();
        let p = l[i].ends()[1];
        match &mut l[next] { Bit::Curve(c) => c[0] = p, Bit::Line(a, _) => *a = p, Bit::Round { .. } => { let q = l[next].ends()[0]; match &mut l[i] { Bit::Curve(c) => { let k = c.len() - 1; c[k] = q; } Bit::Line(_, b) => *b = q, Bit::Round { .. } => {} } } }
    }
}

impl Wheel {
    /// The outline of all its teeth, seen along its axis. An error says what is wrong with them.
    pub fn outline(&self) -> Result<Vec<Bit>, Said> {
        let n = self.z.abs().round() as usize;
        if n < 4 { return Err(say!("It needs at least 4 teeth")); }
        let (v, from) = self.side(12, 12);
        let top = v[v.len() - 1];
        if top.1 * top.0 < 0.02 * self.m { return Err(say!("Its teeth run to a point below their tips. Less shift or more teeth help")); }
        let ring = self.is_ring();
        if !ring && top.0 <= from || ring && top.0 >= from { return Err(say!("Nothing is left of its flanks")); }
        if v[0].1 > PI / n as f64 + 1e-6 { return Err(say!("Its teeth grow into each other at the root")); }
        Ok(teeth(n, &[v[..13].to_vec(), v[12..].to_vec()]))
    }
    /// By how much it is turned at a height, in radians. Above zero: a right-hand thread, where `beta` is above zero.
    pub fn twist(&self, h: f64) -> f64 { h * self.beta.tan() / (self.d().abs() / 2.0) }
}

impl Worm {
    /// Half of a thread, seen along its axis, from the ground up.
    fn half(&self) -> Vec<Spot> {
        let (lo, hi) = (self.root() / 2.0, self.tip() / 2.0);
        let (p, t) = (self.m * self.z1 / 2.0, (PI * self.m / 2.0 - self.thin[0]) / 2.0);
        (0..=12).map(|i| { let r = lo + (hi - lo) * f64::from(i) / 12.0; (r, (t + self.side(r).0) / p) }).collect()
    }
    /// The outline of the worm, seen along its axis. It turns once on the way of `lead_height`.
    pub fn outline(&self) -> Result<Vec<Bit>, Said> {
        let h = self.half();
        if self.root() <= 0.0 { return Err(say!("It is too thin for its threads")); }
        if h[h.len() - 1].1 <= 0.0 || h[0].1 >= PI / self.z1 { return Err(say!("Its threads don't fit beside each other")); }
        Ok(teeth(self.z1.round() as usize, &[h]))
    }
    /// How far along its axis it turns once.
    pub fn rise(&self) -> f64 { PI * self.m * self.z1 }

    /// One side of a gap of the wheel in a plane `y` away from its middle: from outside to the ground, as the worm leaves it. `up`: which side.
    /// The gap's middle in the middle of the wheel looks along angle 0.
    fn gap(&self, y: f64, up: bool, outer: f64, n: usize) -> Result<Vec<Spot>, Said> {
        let (a, r2) = (self.apart(), self.d2() / 2.0);
        let zp = a - r2;
        let t = (PI * self.m / 2.0 + self.thin[1]) / 2.0;
        let p = self.m * self.z1 / 2.0;
        let k = if up { 1.0 } else { -1.0 };
        let tip = self.tip() / 2.0;
        let deep = (tip * tip - y * y).max(0.0).sqrt();
        let flank = |z: f64| -> Option<Spot> {
            let r = y.hypot(z);
            let (x, dx) = self.side(r);
            let (x, s) = (k * (t + x) + p * y.atan2(z), k * dx * z / r - p * y / (r * r));
            if s * k > -1e-6 { return None; }
            let c = (zp - z) / s;
            Some((c.hypot(a - z), c.atan2(a - z) - (c - x) / r2))
        };
        // where it leaves the wheel: the depth at which the flank is as far out as the wheel
        let (mut lo, mut hi) = (a - outer * 1.25, deep);
        let bad = || say!("The worm is too steep for a wheel {} mm wide", format!("{:.1}", self.width));
        if flank(hi).ok_or_else(bad)?.0 >= outer { return Err(say!("The worm does not reach into the wheel there")); }
        for _ in 0..60 { let m = (lo + hi) / 2.0; match flank(m) { Some(q) if q.0 < outer => hi = m, _ => lo = m } }
        let from = hi;
        let v: Vec<Spot> = (0..=n).map(|i| flank(from + (deep - from) * i as f64 / n as f64)).collect::<Option<_>>().ok_or_else(bad)?;
        if v.windows(2).any(|w| w[1].0 >= w[0].0 - 1e-9) { return Err(bad()); }
        Ok(v)
    }
    /// How far out its teeth are made before a turned blank gives them their edges: a little past the throat in the middle, where they would
    /// else run to a point, and a little past the rim at the sides. Smooth, so that a skin through many cuts is too.
    pub fn past(&self, y: f64) -> f64 {
        let (a, rk) = (self.apart(), self.apart() - self.tip2() / 2.0);
        let (p, q) = (a - (rk * rk - y * y).max(0.0).sqrt(), self.outer() / 2.0);
        0.25 * self.m + (p + q - (p - q).hypot(0.3 * self.m)) / 2.0
    }
    /// The wheel's outline in a plane `y` away from its middle, out to a round edge. The teeth stand as if the worm's thread stood in the gap at angle 0.
    pub fn wheel_cut(&self, y: f64, outer: f64) -> Result<Vec<Bit>, Said> {
        let n = self.z2.round() as usize;
        let (up, down) = (self.gap(y, true, outer, 6)?, self.gap(y, false, outer, 6)?);
        let (a, tip) = (self.apart(), self.tip() / 2.0 + 0.2 * self.m);
        let floor = a - (tip * tip - y * y).max(0.0).sqrt();
        let (u, d) = (up[6], down[6]);
        if u.1 <= d.1 || floor <= 0.0 { return Err(say!("The gaps of the wheel close at their ground")); }
        let step = TAU / n as f64;
        if up[0].1 - down[0].1 >= step { return Err(say!("Nothing is left of the wheel's teeth")); }
        let floor = floor.min(u.0.min(d.0) - 0.02 * self.m);
        let mut out = vec![];
        for i in 0..n {
            let m = step * i as f64;
            let line = |v: &[Spot]| v.iter().map(|(r, t)| at(*r, m + t)).collect::<Vec<_>>();
            out.push(Bit::Curve(line(&down)));
            out.push(Bit::Line(at(d.0, m + d.1), at(floor, m + d.1)));
            out.push(Bit::Round { r: floor, from: m + d.1, to: m + u.1 });
            out.push(Bit::Line(at(floor, m + u.1), at(u.0, m + u.1)));
            out.push(Bit::Curve(line(&up.iter().rev().copied().collect::<Vec<_>>())));
            out.push(Bit::Round { r: outer, from: m + up[0].1, to: m + step + down[0].1 });
        }
        join(&mut out);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn value(k: &[f64], p: &[[f64; 2]], u: f64) -> [f64; 2] {
        let i = (3..p.len()).find(|i| u < k[*i + 1]).unwrap_or(p.len() - 1);
        let mut d: Vec<[f64; 2]> = (0..4).map(|j| p[i - 3 + j]).collect();
        for r in 1..4 { for j in (r..4).rev() { let a = (u - k[i - 3 + j]) / (k[i + 1 + j - r] - k[i - 3 + j]); d[j] = [0, 1].map(|c| d[j - 1][c] * (1.0 - a) + d[j][c] * a); } }
        d[3]
    }
    fn closed(l: &[Bit]) { for i in 0..l.len() { let (a, b) = (l[i].ends()[1], l[(i + 1) % l.len()].ends()[0]); assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9, "{i}: {a:?} {b:?} {:?} {:?}", l[i], l[(i + 1) % l.len()]); } }
    #[test]
    fn a_curve_goes_through_its_places() {
        // a part of a circle: it stays on it between its places too
        let p: Vec<[f64; 2]> = (0..9).map(|i| at(10.0, f64::from(i) * 0.1)).collect();
        let (k, q) = spline(&p);
        assert_eq!(k.len(), q.len() + 4);
        for i in 0..=100 { let v = value(&k, &q, f64::from(i) / 100.0); assert!((v[0].hypot(v[1]) - 10.0).abs() < 1e-4, "{i}: {}", v[0].hypot(v[1])); }
        for (i, w) in p.iter().enumerate() { let v = value(&k, &q, i as f64 / 8.0); assert!((v[0] - w[0]).hypot(v[1] - w[1]) < 1e-9, "{i}"); }
    }
    #[test]
    fn flanks_are_exact() {
        for w in [Wheel::new(17.0, 2.0, 20.0, 0.0, 0.1, 10.0), Wheel::new(60.0, 1.0, 20.0, 20.0, 0.0, 10.0), Wheel::new(-50.0, 2.0, 20.0, 0.0, 0.0, 10.0), Wheel::new(9.0, 2.0, 20.0, 0.0, 0.0, 10.0)] {
            let l = w.outline().unwrap();
            closed(&l);
            let c = l.iter().filter_map(|b| if let Bit::Curve(c) = b { Some(c) } else { None }).nth(1).unwrap();
            let (k, q) = spline(c);
            let worst = (1..100).map(|i| { let v = value(&k, &q, f64::from(i) / 100.0); let (r, a) = (v[0].hypot(v[1]), v[1].atan2(v[0])); ((-a) - w.flank(r)).abs() * r }).fold(0.0f64, f64::max);
            assert!(worst < 2e-4 * w.m, "{}: {worst}", w.z);
        }
    }
    #[test]
    fn worm_wheels_close() {
        for (z1, z2, q) in [(1.0, 40.0, 14.0), (2.0, 41.0, 9.0), (4.0, 40.0, 10.0), (1.0, 30.0, 10.0)] {
            let w = Worm::new(2.0, z1, z2, q);
            closed(&w.outline().unwrap());
            for i in -4..=4 { closed(&w.wheel_cut(w.width / 8.0 * f64::from(i), w.outer() / 2.0).unwrap_or_else(|e| panic!("{z1} {z2} {i}: {}", e.english()))); }
        }
    }
}

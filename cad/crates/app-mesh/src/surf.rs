//! The surfaces that a turned, milled or drawn part is made of, and how they are fitted to points.
use kern_math::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surf {
    Plane { o: Vec3, n: Vec3 },
    /// Round an axis through `o`. `out` when the solid lies inside, as with a peg, and not when it lies around, as with a hole. So with all below.
    Cylinder { o: Vec3, d: Vec3, r: f64, out: bool },
    /// Its tip is at `o`, and from there it opens along `d`: at the height 1 it has the radius `t`.
    Cone { o: Vec3, d: Vec3, t: f64, out: bool },
    Ball { o: Vec3, r: f64, out: bool },
    /// A tube of the radius `r` bent to a ring of the radius `big`: the round between a boss and the face it stands on.
    Ring { o: Vec3, d: Vec3, big: f64, r: f64, out: bool },
}
use Surf::*;

/// Any direction square to this one.
pub fn square(d: Vec3) -> Vec3 { d.cross(if d.x.abs() < 0.9 { Vec3::X } else { Vec3::Y }).normalized().unwrap_or(Vec3::X) }

impl Surf {
    pub fn curved(&self) -> bool { !matches!(self, Plane { .. }) }
    /// The axis it goes round.
    pub fn axis(&self) -> Option<(Vec3, Vec3)> { match *self { Cylinder { o, d, .. } | Cone { o, d, .. } | Ring { o, d, .. } => Some((o, d)), _ => None } }
    /// How far a point is from it, more than nothing on the side away from the axis or the middle, or in front of the plane.
    pub fn off(&self, p: Vec3) -> f64 {
        match *self {
            Plane { o, n } => (p - o).dot(n),
            Cylinder { o, d, r, .. } => { let v = p - o; (v - d * v.dot(d)).norm() - r }
            Cone { o, d, t, .. } => { let v = p - o; let h = v.dot(d); ((v - d * h).norm() - h * t) / (1.0 + t * t).sqrt() }
            Ball { o, r, .. } => p.dist(o) - r,
            Ring { o, d, big, r, .. } => { let v = p - o; let h = v.dot(d); ((v - d * h).norm() - big).hypot(h) - r }
        }
    }
    /// The direction in which [`Surf::off`] grows.
    pub fn up(&self, p: Vec3) -> Vec3 {
        let unit = |v: Vec3| v.normalized().unwrap_or(Vec3::Z);
        match *self {
            Plane { n, .. } => n,
            Cylinder { o, d, .. } => { let v = p - o; unit(v - d * v.dot(d)) }
            Cone { o, d, t, .. } => { let v = p - o; unit(unit(v - d * v.dot(d)) - d * t) }
            Ball { o, .. } => unit(p - o),
            Ring { o, d, big, .. } => { let v = p - o; let e = unit(v - d * v.dot(d)); unit(v - e * big) }
        }
    }
    /// The direction out of the solid.
    pub fn outward(&self, p: Vec3) -> Vec3 { let u = self.up(p); if self.out() { u } else { u * -1.0 } }
    pub fn out(&self) -> bool { match *self { Plane { .. } => true, Cylinder { out, .. } | Cone { out, .. } | Ball { out, .. } | Ring { out, .. } => out } }
    pub fn turned(mut self, is: bool) -> Self { match &mut self { Plane { .. } => {} Cylinder { out, .. } | Cone { out, .. } | Ball { out, .. } | Ring { out, .. } => *out = is } self }

    /// In how many ways it can be moved, tilted or made larger.
    fn ways(&self) -> usize { match self { Plane { .. } => 3, Cylinder { .. } => 5, Cone { .. } => 6, Ball { .. } => 4, Ring { .. } => 7 } }
    /// Changed a little in all of these ways. `size` makes a tilt count like a move of what is that far away.
    fn moved(&self, by: &[f64], size: f64) -> Self {
        let tilt = |d: Vec3, a: f64, b: f64| { let x = square(d); (d + x * (a / size) + d.cross(x) * (b / size)).normalized().unwrap_or(d) };
        let aside = |o: Vec3, d: Vec3, a: f64, b: f64| { let x = square(d); o + x * a + d.cross(x) * b };
        match *self {
            Plane { o, n } => Plane { o: o + n * by[0], n: tilt(n, by[1], by[2]) },
            Cylinder { o, d, r, out } => Cylinder { o: aside(o, d, by[0], by[1]), d: tilt(d, by[2], by[3]), r: r + by[4], out },
            Cone { o, d, t, out } => Cone { o: aside(o, d, by[0], by[1]) + d * by[2], d: tilt(d, by[3], by[4]), t: t + by[5] / size, out },
            Ball { o, r, out } => Ball { o: o + Vec3::new(by[0], by[1], by[2]), r: r + by[3], out },
            Ring { o, d, big, r, out } => Ring { o: aside(o, d, by[0], by[1]) + d * by[2], d: tilt(d, by[3], by[4]), big: big + by[5], r: r + by[6], out },
        }
    }
    /// The one of its kind that comes nearest to these points, sought from here on. None if it runs away.
    pub fn fitted(self, p: &[Vec3]) -> Option<Self> {
        let n = self.ways();
        if p.len() < n { return None; }
        let step = p.len().div_ceil(600);
        let q: Vec<Vec3> = p.iter().step_by(step).copied().collect();
        let mid = q.iter().fold(Vec3::ZERO, |s, v| s + *v) * (1.0 / q.len() as f64);
        let size = q.iter().map(|v| v.dist(mid)).fold(0.0, f64::max).max(1e-9);
        // an axis is held in the middle of the points, or a tilt would also be a move
        let mut s = match self { Cylinder { o, d, r, out } => Cylinder { o: o + d * (mid - o).dot(d), d, r, out }, Plane { n, .. } => Plane { o: mid, n }, s => s };
        let bad = |s: &Self| q.iter().map(|v| s.off(*v).powi(2)).sum::<f64>();
        let (mut now, mut damp) = (bad(&s), 1e-6);
        let h = size * 1e-6;
        for _ in 0..40 {
            let slopes: Vec<Self> = (0..n).map(|k| { let mut b = [0.0; 7]; b[k] = h; s.moved(&b, size) }).collect();
            let mut m = [[0.0f64; 8]; 7];
            for v in &q {
                let f = s.off(*v);
                let j: Vec<f64> = slopes.iter().map(|x| (x.off(*v) - f) / h).collect();
                for a in 0..n { for b in 0..n { m[a][b] += j[a] * j[b]; } m[a][7] -= j[a] * f; }
            }
            let mut better = false;
            for _ in 0..8 {
                let mut t = m;
                for (a, r) in t.iter_mut().enumerate().take(n) { r[a] += damp * (r[a] + 1e-9); }
                let Some(by) = solve(&mut t, n) else { damp *= 10.0; continue };
                let new = s.moved(&by, size);
                let is = bad(&new);
                if is.is_finite() && is < now { let done = now - is < 1e-12 * now.max(1e-18); (s, now, better) = (new, is, !done); damp = (damp * 0.1).max(1e-12); break; }
                damp *= 10.0;
            }
            if !better { break; }
        }
        let fine = match s { Cylinder { r, .. } | Ball { r, .. } => r > 1e-6 && r < 1e4 * size, Cone { t, .. } => (1e-3..1e3).contains(&t), Ring { big, r, .. } => r > 1e-6 && big > 1e-6 && big < 1e4 * size, Plane { .. } => true };
        fine.then_some(s)
    }
}

/// Linear equations, with what they shall be in the last column.
fn solve(m: &mut [[f64; 8]; 7], n: usize) -> Option<[f64; 7]> {
    for i in 0..n {
        let k = (i..n).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))?;
        m.swap(i, k);
        let row = m[i];
        if row[i].abs() < 1e-300 { return None; }
        for (j, r) in m.iter_mut().enumerate().take(n) { if j != i { let t = r[i] / row[i]; for (a, b) in r.iter_mut().zip(row) { *a -= t * b; } } }
    }
    Some(std::array::from_fn(|i| if i < n { m[i][7] / m[i][i] } else { 0.0 }))
}

/// The place nearest to `p` that lies on all of these at once, as far as there is one. Where two of them only touch, as a round and the flat
/// end beside it do, the last digits of the file would move it far along both: it stays where it is then.
pub fn meet(p: Vec3, on: &[Surf]) -> Vec3 {
    let mut q = p;
    for _ in 0..6 {
        let mut m = [[0.0f64; 8]; 7];
        for s in on { let (f, u) = (s.off(q), s.up(q)); let u = [u.x, u.y, u.z]; for a in 0..3 { for b in 0..3 { m[a][b] += u[a] * u[b]; } m[a][7] -= u[a] * f; } }
        for (a, r) in m.iter_mut().enumerate().take(3) { r[a] += 1e-5; }
        let Some(d) = solve(&mut m, 3) else { return p };
        let d = Vec3::new(d[0], d[1], d[2]);
        q = q + d;
        if d.norm() < 1e-13 { break; }
    }
    if q.is_finite() { q } else { p }
}

/// The ball through these points, as a place to begin.
pub fn ball(p: &[Vec3]) -> Option<Surf> {
    let mid = p.iter().fold(Vec3::ZERO, |s, v| s + *v) * (1.0 / p.len().max(1) as f64);
    let mut m = [[0.0f64; 8]; 7];
    for v in p { let v = *v - mid; let h = [2.0 * v.x, 2.0 * v.y, 2.0 * v.z, 1.0]; for a in 0..4 { for b in 0..4 { m[a][b] += h[a] * h[b]; } m[a][7] += h[a] * v.norm2(); } }
    let s = solve(&mut m, 4)?;
    let c = Vec3::new(s[0], s[1], s[2]);
    let r2 = s[3] + c.norm2();
    (r2 > 0.0 && r2.is_finite()).then(|| Ball { o: mid + c, r: r2.sqrt(), out: true })
}
/// Where three planes meet.
pub fn tip(l: [(Vec3, Vec3); 3]) -> Option<Vec3> {
    let o = l[0].0;
    let mut m = [[0.0f64; 8]; 7];
    for (r, (p, n)) in m.iter_mut().zip(l) { (r[0], r[1], r[2], r[7]) = (n.x, n.y, n.z, (p - o).dot(n)); }
    let s = solve(&mut m, 3)?;
    Some(o + Vec3::new(s[0], s[1], s[2])).filter(|p| p.is_finite())
}
/// The circle through three places in a plane.
pub fn circle(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> Option<([f64; 2], f64)> {
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
    let k = 2.0 * (u[0] * v[1] - u[1] * v[0]);
    let (l, m) = (u[0] * u[0] + u[1] * u[1], v[0] * v[0] + v[1] * v[1]);
    if k.abs() < 1e-9 * l.max(m) { return None; }
    let e = [(l * v[1] - m * u[1]) / k, (m * u[0] - l * v[0]) / k];
    Some(([a[0] + e[0], a[1] + e[1]], e[0].hypot(e[1])))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_of_them_are_found_from_nearby() {
        let d = Vec3::new(0.3, -0.5, 0.8).normalized().unwrap();
        let o = Vec3::new(40.0, -7.0, 3.0);
        let (x, y) = (square(d), d.cross(square(d)));
        let all = [Cylinder { o, d, r: 6.0, out: true }, Cone { o, d, t: 0.7, out: true }, Ball { o, r: 9.0, out: true }, Ring { o, d, big: 20.0, r: 3.0, out: true }, Plane { o, n: d }];
        for s in all {
            // points anywhere near, dropped onto it, only on one half
            let p: Vec<Vec3> = (0..200).map(|i| { let (a, h) = (f64::from(i) * 0.7 % 3.0, 4.0 + f64::from(i % 13)); meet(o + (x * a.cos() + y * a.sin()) * 14.0 + d * h, &[s]) }).collect();
            assert!(p.iter().all(|p| s.off(*p).abs() < 1e-9), "{s:?}");
            let f = s.moved(&[0.1, -0.1, 0.12, 0.1, 0.1, -0.1, 0.1], 10.0).fitted(&p).unwrap();
            assert!(p.iter().all(|p| f.off(*p).abs() < 1e-7), "{s:?} became {f:?}");
        }
    }
}

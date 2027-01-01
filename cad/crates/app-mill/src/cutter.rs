//! The shape of a cutter below its shank, and the lowest place where it touches a triangle without cutting into it.

/// Turned around the axis of the spindle. The tip is at height 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cutter { /** Half of what it cuts, mm. */ pub r: f64, /** The round at its edge: 0 = flat, `r` = a ball. */ pub round: f64, /** For a pointed one: half its flat tip, and how fast it rises from there. */ pub cone: Option<(f64, f64)> }

pub type P3 = [f64; 3];
pub fn sub(a: P3, b: P3) -> P3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn cross(a: P3, b: P3) -> P3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
pub fn dot(a: P3, b: P3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn len(a: P3) -> f64 { dot(a, a).sqrt() }

impl Cutter {
    pub fn flat(d: f64) -> Self { Self { r: d / 2.0, round: 0.0, cone: None } }
    pub fn ball(d: f64) -> Self { Self { r: d / 2.0, round: d / 2.0, cone: None } }
    /// How high its edge is above the tip, `d` beside the axis.
    pub fn rise(&self, d: f64) -> f64 {
        if let Some((tip, k)) = self.cone { return (d - tip).max(0.0) * k; }
        let u = d - (self.r - self.round);
        if u <= 0.0 { 0.0 } else { self.round - (self.round * self.round - u * u).max(0.0).sqrt() }
    }
    /// How wide it cuts, from the axis, so far above its tip.
    pub fn wide(&self, up: f64) -> f64 {
        if let Some((tip, k)) = self.cone { return (tip + up.max(0.0) / k).min(self.r); }
        if up >= self.round { self.r } else { self.r - self.round + (self.round * self.round - (self.round - up.max(0.0)).powi(2)).max(0.0).sqrt() }
    }

    /// The height of the tip where this edge holds it, with the axis at the origin.
    fn on_edge(&self, a: P3, b: P3) -> f64 {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let at = |t: f64| { let d = (a[0] + dx * t).hypot(a[1] + dy * t); if d > self.r + 1e-9 { f64::NEG_INFINITY } else { a[2] + (b[2] - a[2]) * t - self.rise(d) } };
        if l2 < 1e-18 { return at(0.0).max(at(1.0)); }
        // the part of the edge that is below the cutter
        let (s, q2) = (-(a[0] * dx + a[1] * dy) / l2, { let c = a[0] * dy - a[1] * dx; c * c / l2 });
        let left = self.r * self.r - q2;
        if left < 0.0 { return f64::NEG_INFINITY; }
        let w = (left / l2).sqrt();
        let (lo, hi) = ((s - w).max(0.0), (s + w).min(1.0));
        if lo > hi { return f64::NEG_INFINITY; }
        let ends = at(lo + (hi - lo) * 1e-9).max(at(hi - (hi - lo) * 1e-9));
        if self.round == 0.0 && self.cone.is_none() { return ends; }
        if self.round == self.r && self.cone.is_none() {
            // a ball: the cut through it is a circle, which a leaning line touches beside its middle
            let l = l2.sqrt();
            let m = (b[2] - a[2]) / l;
            let t = s + left.sqrt() * m / (1.0 + m * m).sqrt() / l;
            return if t > lo && t < hi { ends.max(at(t)) } else { ends };
        }
        // the height over the edge bends one way only, so its highest place is found by narrowing down
        let (mut u, mut v) = (lo, hi);
        for _ in 0..44 { let (p, q) = (u + (v - u) * 0.382, u + (v - u) * 0.618); if at(p) < at(q) { u = p; } else { v = q; } }
        ends.max(at((u + v) / 2.0))
    }
    /// The same for the inside of a triangle whose normal `n` looks up.
    fn on_face(&self, t: &[P3; 3], n: P3) -> f64 {
        let f = n[0].hypot(n[1]);
        let z = |x: f64, y: f64| t[0][2] - ((x - t[0][0]) * n[0] + (y - t[0][1]) * n[1]) / n[2];
        let test = |x: f64, y: f64| {
            let side = |a: &P3, b: &P3| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
            (side(&t[0], &t[1]) >= -1e-9 && side(&t[1], &t[2]) >= -1e-9 && side(&t[2], &t[0]) >= -1e-9).then(|| z(x, y) - self.rise(x.hypot(y)))
        };
        if f < 1e-9 { return test(0.0, 0.0).unwrap_or(f64::NEG_INFINITY); }
        // the place on the cutter whose skin leans like the triangle; uphill of the axis
        let u = [-n[0] / f, -n[1] / f];
        let ds = if let Some((tip, _)) = self.cone { [tip, self.r] } else { let d = (self.r - self.round) + self.round * f; [d, d] };
        ds.iter().filter_map(|d| test(u[0] * d, u[1] * d)).fold(f64::NEG_INFINITY, f64::max)
    }
    /// How low the tip gets over `(x, y)` until it touches this triangle. `n` is its normal.
    pub fn drop(&self, x: f64, y: f64, t: &[P3; 3], n: P3) -> f64 {
        let t = t.map(|p| [p[0] - x, p[1] - y, p[2]]);
        let mut z = if n[2] > 1e-9 { self.on_face(&t, n) } else { f64::NEG_INFINITY };
        for i in 0..3 { z = z.max(self.on_edge(t[i], t[(i + 1) % 3])); }
        z
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rnd(s: &mut u64) -> f64 { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; (*s % 1_000_000) as f64 / 1e6 }

    /// Against looking at a great many places of the triangle.
    #[test]
    fn as_low_as_it_gets() {
        let mut s = 7u64;
        for c in [Cutter::flat(6.0), Cutter::ball(6.0), Cutter { r: 3.0, round: 1.0, cone: None }, Cutter { r: 3.0, round: 0.0, cone: Some((0.2, 1.0)) }] {
            for k in 0..200 {
                let mut p = || [rnd(&mut s) * 12.0 - 6.0, rnd(&mut s) * 12.0 - 6.0, rnd(&mut s) * 4.0];
                let mut t = [p(), p(), p()];
                let mut n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
                if n[2] < 0.0 { t.swap(1, 2); n = n.map(|v| -v); }
                if n[2] < 0.5 { continue; }
                let l = len(n);
                let got = c.drop(0.0, 0.0, &t, n.map(|v| v / l));
                let mut best = f64::NEG_INFINITY;
                const N: usize = 260;
                for i in 0..=N { for j in 0..=N - i {
                    let (a, b) = (i as f64 / N as f64, j as f64 / N as f64);
                    let q = [0, 1, 2].map(|k| t[0][k] * (1.0 - a - b) + t[1][k] * a + t[2][k] * b);
                    let d = q[0].hypot(q[1]);
                    if d <= c.r { best = best.max(q[2] - c.rise(d)); }
                } }
                if best == f64::NEG_INFINITY { continue; }
                assert!(got >= best - 1e-6, "{c:?} {k}: it cuts in, {got} {best}");
                // a coarse look misses the highest place by a little, most on steep triangles
                assert!(got - best < 0.35, "{c:?} {k}: too high, {got} {best}");
            }
        }
    }
    #[test]
    fn shapes() {
        let b = Cutter { r: 5.0, round: 2.0, cone: None };
        assert_eq!((b.rise(2.0), b.rise(5.0), b.wide(0.0), b.wide(2.0)), (0.0, 2.0, 3.0, 5.0));
        let v = Cutter { r: 3.0, round: 0.0, cone: Some((0.1, 1.0)) };
        assert!((v.rise(1.1) - 1.0).abs() < 1e-12 && (v.wide(1.0) - 1.1).abs() < 1e-12);
    }
}

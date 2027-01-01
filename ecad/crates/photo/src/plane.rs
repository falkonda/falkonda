//! From one flat thing to another as a camera sees it: four points on four others.

/// Three rows of three, the last number is mostly 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane(pub [f64; 9]);

pub type Spot = (f64, f64);

impl Default for Plane {
    fn default() -> Plane {
        Plane([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0])
    }
}

/// Solves equations that lie in rows with the answer behind them.
#[allow(clippy::needless_range_loop)]
pub fn solve<const N: usize>(mut a: [[f64; N]; N], mut b: [f64; N]) -> Option<[f64; N]> {
    for i in 0..N {
        let best = (i..N).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs()))?;
        if a[best][i].abs() < 1e-12 {
            return None;
        }
        a.swap(i, best);
        b.swap(i, best);
        for r in 0..N {
            if r != i {
                let f = a[r][i] / a[i][i];
                for c in i..N {
                    a[r][c] -= f * a[i][c];
                }
                b[r] -= f * b[i];
            }
        }
    }
    let mut out = [0.0; N];
    (0..N).for_each(|i| out[i] = b[i] / a[i][i]);
    out.iter().all(|v| v.is_finite()).then_some(out)
}

impl Plane {
    pub fn at(&self, (x, y): Spot) -> Spot {
        let m = &self.0;
        let w = m[6] * x + m[7] * y + m[8];
        ((m[0] * x + m[1] * y + m[2]) / w, (m[3] * x + m[4] * y + m[5]) / w)
    }

    pub fn then(&self, next: &Plane) -> Plane {
        let (a, b) = (&next.0, &self.0);
        let mut out = [0.0; 9];
        for r in 0..3 {
            for c in 0..3 {
                out[r * 3 + c] = (0..3).map(|k| a[r * 3 + k] * b[k * 3 + c]).sum();
            }
        }
        let last = out[8];
        Plane(out.map(|v| v / last))
    }

    pub fn back(&self) -> Option<Plane> {
        let [a, b, c, d, e, f, g, h, i] = self.0;
        let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
        if det.abs() < 1e-18 {
            return None;
        }
        let out = [
            e * i - f * h,
            c * h - b * i,
            b * f - c * e,
            f * g - d * i,
            a * i - c * g,
            c * d - a * f,
            d * h - e * g,
            b * g - a * h,
            a * e - b * d,
        ];
        let last = out[8];
        (last.abs() > 1e-18).then(|| Plane(out.map(|v| v / last)))
    }

    pub fn moved(x: f64, y: f64) -> Plane {
        Plane([1.0, 0.0, x, 0.0, 1.0, y, 0.0, 0.0, 1.0])
    }

    pub fn scaled(x: f64, y: f64) -> Plane {
        Plane([x, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 1.0])
    }

    /// Clockwise as one sees it, around 0, 0.
    pub fn turned(degrees: f64) -> Plane {
        let (s, c) = degrees.to_radians().sin_cos();
        Plane([c, -s, 0.0, s, c, 0.0, 0.0, 0.0, 1.0])
    }

    /// The best one for pairs of points, each with how much it counts. Needs four.
    pub fn fit(pairs: &[(Spot, Spot, f64)]) -> Option<Plane> {
        if pairs.len() < 4 {
            return None;
        }
        // Numbers around 1 keep the equations sound.
        let norm = |f: &dyn Fn(&(Spot, Spot, f64)) -> Spot| {
            let n = pairs.len() as f64;
            let (x, y) = pairs.iter().map(f).fold((0.0, 0.0), |a, b| (a.0 + b.0 / n, a.1 + b.1 / n));
            let far = pairs.iter().map(f).map(|p| (p.0 - x).hypot(p.1 - y)).sum::<f64>() / n;
            Plane::moved(-x, -y).then(&Plane::scaled(1.0 / far.max(1e-9), 1.0 / far.max(1e-9)))
        };
        let (from, to) = (norm(&|p| p.0), norm(&|p| p.1));
        let mut a = [[0.0; 8]; 8];
        let mut b = [0.0; 8];
        for (p, q, weight) in pairs {
            let ((x, y), (u, v)) = (from.at(*p), to.at(*q));
            for (row, want) in [
                ([x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y], u),
                ([0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y], v),
            ] {
                for i in 0..8 {
                    (0..8).for_each(|j| a[i][j] += weight * row[i] * row[j]);
                    b[i] += weight * row[i] * want;
                }
            }
        }
        let h = solve(a, b)?;
        let own = Plane([h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7], 1.0]);
        Some(from.then(&own).then(&to.back()?))
    }

    /// The best one without any tilt: moved, turned, scaled and leaning. Needs three.
    pub fn fit_flat(pairs: &[(Spot, Spot, f64)]) -> Option<Plane> {
        if pairs.len() < 3 {
            return None;
        }
        let mut a = [[0.0; 3]; 3];
        let (mut bx, mut by) = ([0.0; 3], [0.0; 3]);
        for ((x, y), (u, v), w) in pairs {
            let row = [*x, *y, 1.0];
            for i in 0..3 {
                (0..3).for_each(|j| a[i][j] += w * row[i] * row[j]);
                bx[i] += w * row[i] * u;
                by[i] += w * row[i] * v;
            }
        }
        let (h, k) = (solve(a, bx)?, solve(a, by)?);
        Some(Plane([h[0], h[1], h[2], k[0], k[1], k[2], 0.0, 0.0, 1.0]))
    }

    pub fn corners(from: [Spot; 4], to: [Spot; 4]) -> Option<Plane> {
        Plane::fit(&[0, 1, 2, 3].map(|i| (from[i], to[i], 1.0)))
    }
}

/// How wide a rectangle is against its height, by the picture that a camera without faults took of
/// it. The corners go round, the middle is where the camera looked at. Nothing if it was looked at
/// so straight that only the sides themselves tell.
pub fn aspect(c: [Spot; 4], middle: Spot) -> f64 {
    let p = c.map(|c| (c.0 - middle.0, c.1 - middle.1));
    let [a, b, d, e] = [p[0], p[1], p[2], p[3]];
    let side = |p: Spot, q: Spot| (p.0 - q.0).hypot(p.1 - q.1);
    let plain = (side(a, b) + side(e, d)) / (side(b, d) + side(a, e)).max(1e-9);
    // The way of both sides in space, from where parallel lines meet (Zhang and He, whiteboards).
    let Some(h) = Plane::corners([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)], [a, b, d, e]) else { return plain };
    let (u, v) = ([h.0[0], h.0[3], h.0[6]], [h.0[1], h.0[4], h.0[7]]);
    let size = side(a, d).max(side(b, e));
    let tilt = (u[2] * v[2]).abs();
    if tilt < 1e-3 {
        return plain;
    }
    let f2 = -(u[0] * v[0] + u[1] * v[1]) / (u[2] * v[2]);
    // Cameras see between 20 and 100 degrees.
    if f2 < (size * 0.4).powi(2) || f2 > (size * 6.0).powi(2) {
        return plain;
    }
    let long = |w: [f64; 3]| ((w[0] * w[0] + w[1] * w[1]) / f2 + w[2] * w[2]).sqrt();
    let found = long(u) / long(v).max(1e-9);
    if (0.8..1.25).contains(&(found / plain)) { found } else { plain }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_points_go_where_they_should() {
        let from = [(0.0, 0.0), (100.0, 0.0), (100.0, 60.0), (0.0, 60.0)];
        let to = [(12.0, 7.0), (830.0, 40.0), (800.0, 520.0), (30.0, 480.0)];
        let p = Plane::corners(from, to).unwrap();
        for (a, b) in from.iter().zip(to) {
            let q = p.at(*a);
            assert!((q.0 - b.0).abs() < 1e-6 && (q.1 - b.1).abs() < 1e-6);
        }
        let there = p.at((40.0, 20.0));
        let back = p.back().unwrap().at(there);
        assert!((back.0 - 40.0).abs() < 1e-6 && (back.1 - 20.0).abs() < 1e-6);
    }

    #[test]
    fn a_tilted_rectangle_keeps_its_sides() {
        // 80 x 50 in space, tilted both ways, a camera 200 away.
        let f = 3000.0;
        let (ax, ay) = (0.35f64, 0.3f64);
        let see = |x: f64, y: f64| {
            let (y, z) = (y * ax.cos(), y * ax.sin());
            let (x, z) = (x * ay.cos() + z * ay.sin(), z * ay.cos() - x * ay.sin());
            (f * x / (z + 200.0), f * y / (z + 200.0))
        };
        let c = [see(-40.0, -25.0), see(40.0, -25.0), see(40.0, 25.0), see(-40.0, 25.0)];
        assert!((aspect(c, (0.0, 0.0)) - 1.6).abs() < 0.01);
    }
}

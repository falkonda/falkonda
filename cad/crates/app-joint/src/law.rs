//! What a cam makes of its angle: where the follower stands, all the way round.

use std::sync::Arc;

/// Where a follower stands for every angle of its cam: a smooth curve through values that lie evenly on one full turn, the first at 0°.
/// It goes on for ever, turn after turn, and has no kink and no jump in how it speeds up.
#[derive(Clone, Debug)]
pub struct Law { at: Arc<Vec<f64>>, /** How it bends at each value, for steps of length one. */ bend: Arc<Vec<f64>> }
impl PartialEq for Law { fn eq(&self, o: &Self) -> bool { self.at == o.at } }

impl Law {
    /// At least 4 and at most 100,000 values, in mm or degrees. `None` if they are too few, too many, or no numbers.
    pub fn new(at: Vec<f64>) -> Option<Self> {
        let n = at.len();
        if !(4..=100_000).contains(&n) || at.iter().any(|v| !v.is_finite() || v.abs() > 1e3 * crate::model::FAR) { return None; }
        // b[i-1] + 4 b[i] + b[i+1] = 6 (second difference), all around. Each round halves what is wrong, as every row leans on its middle
        let d: Vec<f64> = (0..n).map(|i| 6.0 * (at[(i + 1) % n] - 2.0 * at[i] + at[(i + n - 1) % n])).collect();
        let mut b: Vec<f64> = d.iter().map(|d| d / 6.0).collect();
        for _ in 0..60 { for i in 0..n { b[i] = (d[i] - b[(i + 1) % n] - b[(i + n - 1) % n]) / 4.0; } }
        Some(Self { at: Arc::new(at), bend: Arc::new(b) })
    }
    pub fn values(&self) -> &[f64] { &self.at }
    /// The value at an angle in degrees, how much it changes with each degree, and how that changes.
    pub fn look(&self, degrees: f64) -> (f64, f64, f64) {
        let n = self.at.len();
        let k = n as f64 / 360.0;
        let x = (degrees * k).rem_euclid(n as f64);
        let i = (x.floor() as usize).min(n - 1);
        let (t, j) = (x - i as f64, (i + 1) % n);
        let (s, a, b, p, q) = (1.0 - t, self.at[i], self.at[j], self.bend[i], self.bend[j]);
        (s * a + t * b + ((s * s * s - s) * p + (t * t * t - t) * q) / 6.0, (b - a + ((3.0 * t * t - 1.0) * q - (3.0 * s * s - 1.0) * p) / 6.0) * k, (s * p + t * q) * k * k)
    }
    /// The lowest and the highest of its values.
    pub fn reach(&self) -> (f64, f64) { self.at.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_law_is_smooth_and_right_in_between() {
        let f = |d: f64| 20.0 + 3.0 * d.to_radians().sin() + 0.5 * (3.0 * d.to_radians()).cos();
        let l = Law::new((0..720).map(|i| f(f64::from(i) * 0.5)).collect()).unwrap();
        for i in -1000..1000 {
            let d = f64::from(i) * 0.7317;
            let (v, s, b) = l.look(d);
            assert!((v - f(d)).abs() < 1e-9, "{d}: {v} {}", f(d));
            let h = 1e-3;
            let (p, m) = (l.look(d + h), l.look(d - h));
            assert!(((p.0 - m.0) / (2.0 * h) - s).abs() < 1e-8 && ((p.1 - m.1) / (2.0 * h) - b).abs() < 1e-6, "{d}");
        }
        assert!(Law::new(vec![1.0; 3]).is_none() && Law::new(vec![f64::NAN; 9]).is_none());
    }
}

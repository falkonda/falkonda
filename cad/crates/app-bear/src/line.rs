//! Small sums the others need.
use std::f64::consts::PI;

pub fn disc(d: f64) -> f64 { PI / 4.0 * d * d }
pub fn ring(d: f64, hole: f64) -> f64 { disc(d) - disc(hole) }
/// How much a round bar resists bending: the area's second moment, and the same over the outer fibre.
pub fn second(d: f64, hole: f64) -> f64 { PI / 64.0 * (d.powi(4) - hole.powi(4)) }
pub fn resists(d: f64, hole: f64) -> f64 { 2.0 * second(d, hole) / d }

/// Solves a·x = b for a full matrix. None if something can move freely.
pub fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    let big = a.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
    for c in 0..n {
        let p = (c..n).max_by(|i, j| a[*i][c].abs().total_cmp(&a[*j][c].abs()))?;
        if a[p][c].abs() <= big * 1e-15 { return None; }
        a.swap(c, p);
        b.swap(c, p);
        let (up, low) = a.split_at_mut(c + 1);
        let top = &up[c];
        let of = b[c];
        for (row, r) in low.iter_mut().zip(&mut b[c + 1..]) {
            let f = row[c] / top[c];
            if f != 0.0 { for (x, t) in row[c..].iter_mut().zip(&top[c..]) { *x -= f * t; } *r -= f * of; }
        }
    }
    for c in (0..n).rev() {
        let s: f64 = (c + 1..n).map(|k| a[c][k] * b[k]).sum();
        b[c] = (b[c] - s) / a[c][c];
    }
    Some(b)
}
/// Where a rising or falling function crosses nought between two places.
pub fn cross(mut lo: f64, mut hi: f64, f: impl Fn(f64) -> f64) -> f64 {
    let up = f(hi) > 0.0;
    for _ in 0..80 { let m = 0.5 * (lo + hi); if (f(m) > 0.0) == up { hi = m } else { lo = m } }
    0.5 * (lo + hi)
}

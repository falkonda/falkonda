//! Quadratic functions on a cell, and sums over its points.
//!
//! A cell is the unit cube with 3 x 3 x 3 nodes. Everything is worked out for four cells at once.
use std::ops::{Add, AddAssign, Mul};

/// Points along one direction of a cut cell. Five are exact for everything that a quadratic cell needs.
pub const CUT: usize = 5;
/// Points along one direction of a full cell.
pub const FULL: usize = 3;

/// Four numbers side by side.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Four(pub [f64; 4]);
impl Add for Four { type Output = Four; #[inline(always)] fn add(self, o: Four) -> Four { Four([self.0[0] + o.0[0], self.0[1] + o.0[1], self.0[2] + o.0[2], self.0[3] + o.0[3]]) } }
impl Mul for Four { type Output = Four; #[inline(always)] fn mul(self, o: Four) -> Four { Four([self.0[0] * o.0[0], self.0[1] * o.0[1], self.0[2] * o.0[2], self.0[3] * o.0[3]]) } }
impl Mul<f64> for Four { type Output = Four; #[inline(always)] fn mul(self, o: f64) -> Four { Four([self.0[0] * o, self.0[1] * o, self.0[2] * o, self.0[3] * o]) } }
impl AddAssign for Four { #[inline(always)] fn add_assign(&mut self, o: Four) { *self = *self + o; } }

/// The three functions along one direction.
#[inline]
pub fn quad(x: f64) -> [f64; 3] { [(1.0 - x) * (1.0 - 2.0 * x), 4.0 * x * (1.0 - x), x * (2.0 * x - 1.0)] }
/// Their slopes.
#[inline]
pub fn slope(x: f64) -> [f64; 3] { [4.0 * x - 3.0, 4.0 - 8.0 * x, 4.0 * x - 1.0] }

/// Places and weights of Gauss on 0..1.
pub fn gauss(n: usize) -> Vec<(f64, f64)> {
    (0..n).map(|i| {
        let mut x = (std::f64::consts::PI * (i as f64 + 0.75) / (n as f64 + 0.5)).cos();
        let mut d = 0.0;
        for _ in 0..60 {
            let (mut a, mut b) = (1.0, x);
            for k in 2..=n { (a, b) = (b, ((2 * k - 1) as f64 * x * b - (k - 1) as f64 * a) / k as f64); }
            d = n as f64 * (x * b - a) / (x * x - 1.0);
            if n == 1 { d = 1.0; }
            let s = b / d;
            x -= s;
            if s.abs() < 1e-16 { break; }
        }
        (0.5 - 0.5 * x, 1.0 / ((1.0 - x * x) * d * d))
    }).collect()
}

/// The functions and their slopes at `N` points along one direction.
#[derive(Clone, Debug)]
pub struct Line<const N: usize> { pub at: [f64; N], pub weight: [f64; N], pub value: [[f64; 3]; N], pub slope: [[f64; 3]; N] }
impl<const N: usize> Line<N> {
    pub fn new() -> Line<N> {
        let g = gauss(N);
        let at = std::array::from_fn(|i| g[i].0);
        Line { at, weight: std::array::from_fn(|i| g[i].1), value: at.map(quad), slope: at.map(slope) }
    }
}
impl<const N: usize> Default for Line<N> { fn default() -> Self { Self::new() } }

/// The slopes of a field in the three directions at all points. Nodes and points count x first, then y, then z.
#[inline]
pub fn slopes<const N: usize>(l: &Line<N>, u: &[Four; 27], out: &mut [[Four; 3]]) {
    let zero = Four::default();
    // along x: value and slope
    let (mut v, mut s) = ([[[zero; N]; 3]; 3], [[[zero; N]; 3]; 3]);
    for c in 0..3 { for b in 0..3 {
        let w = [u[c * 9 + b * 3], u[c * 9 + b * 3 + 1], u[c * 9 + b * 3 + 2]];
        for i in 0..N {
            v[c][b][i] = w[0] * l.value[i][0] + w[1] * l.value[i][1] + w[2] * l.value[i][2];
            s[c][b][i] = w[0] * l.slope[i][0] + w[1] * l.slope[i][1] + w[2] * l.slope[i][2];
        }
    } }
    // along y
    let (mut vv, mut vs, mut sv) = ([[[zero; N]; N]; 3], [[[zero; N]; N]; 3], [[[zero; N]; N]; 3]);
    for c in 0..3 { for j in 0..N { let (a, d) = (&l.value[j], &l.slope[j]); for i in 0..N {
        vv[c][j][i] = v[c][0][i] * a[0] + v[c][1][i] * a[1] + v[c][2][i] * a[2];
        vs[c][j][i] = v[c][0][i] * d[0] + v[c][1][i] * d[1] + v[c][2][i] * d[2];
        sv[c][j][i] = s[c][0][i] * a[0] + s[c][1][i] * a[1] + s[c][2][i] * a[2];
    } } }
    for k in 0..N { let (a, d) = (&l.value[k], &l.slope[k]); for j in 0..N { for i in 0..N {
        out[(k * N + j) * N + i] = [
            sv[0][j][i] * a[0] + sv[1][j][i] * a[1] + sv[2][j][i] * a[2],
            vs[0][j][i] * a[0] + vs[1][j][i] * a[1] + vs[2][j][i] * a[2],
            vv[0][j][i] * d[0] + vv[1][j][i] * d[1] + vv[2][j][i] * d[2],
        ];
    } } }
}

/// The other way round: adds to every node what the points give to its slopes.
#[inline]
pub fn gather<const N: usize>(l: &Line<N>, q: &[[Four; 3]], out: &mut [Four; 27]) {
    let zero = Four::default();
    let (mut vv, mut vs, mut sv) = ([[[zero; N]; N]; 3], [[[zero; N]; N]; 3], [[[zero; N]; N]; 3]);
    for k in 0..N { let (a, d) = (&l.value[k], &l.slope[k]); for j in 0..N { for i in 0..N {
        let p = &q[(k * N + j) * N + i];
        for c in 0..3 { sv[c][j][i] += p[0] * a[c]; vs[c][j][i] += p[1] * a[c]; vv[c][j][i] += p[2] * d[c]; }
    } } }
    let (mut v, mut s) = ([[[zero; N]; 3]; 3], [[[zero; N]; 3]; 3]);
    for c in 0..3 { for j in 0..N { let (a, d) = (&l.value[j], &l.slope[j]); for b in 0..3 { for i in 0..N {
        v[c][b][i] += vv[c][j][i] * a[b] + vs[c][j][i] * d[b];
        s[c][b][i] += sv[c][j][i] * a[b];
    } } } }
    for c in 0..3 { for b in 0..3 { for i in 0..N { for a in 0..3 { out[c * 9 + b * 3 + a] += v[c][b][i] * l.value[i][a] + s[c][b][i] * l.slope[i][a]; } } } }
}

/// The field itself at all points.
#[inline]
pub fn values<const N: usize>(l: &Line<N>, u: &[Four; 27], out: &mut [Four]) {
    let zero = Four::default();
    let mut v = [[[zero; N]; 3]; 3];
    for c in 0..3 { for b in 0..3 { let w = [u[c * 9 + b * 3], u[c * 9 + b * 3 + 1], u[c * 9 + b * 3 + 2]]; for i in 0..N { v[c][b][i] = w[0] * l.value[i][0] + w[1] * l.value[i][1] + w[2] * l.value[i][2]; } } }
    let mut vv = [[[zero; N]; N]; 3];
    for c in 0..3 { for j in 0..N { let a = &l.value[j]; for i in 0..N { vv[c][j][i] = v[c][0][i] * a[0] + v[c][1][i] * a[1] + v[c][2][i] * a[2]; } } }
    for k in 0..N { let a = &l.value[k]; for j in 0..N { for i in 0..N { out[(k * N + j) * N + i] = vv[0][j][i] * a[0] + vv[1][j][i] * a[1] + vv[2][j][i] * a[2]; } } }
}
/// The other way round: what the points give to the nodes.
#[inline]
pub fn spread<const N: usize>(l: &Line<N>, q: &[Four]) -> [Four; 27] {
    let zero = Four::default();
    let mut vv = [[[zero; N]; N]; 3];
    for k in 0..N { let a = &l.value[k]; for j in 0..N { for i in 0..N { let p = q[(k * N + j) * N + i]; for c in 0..3 { vv[c][j][i] += p * a[c]; } } } }
    let mut v = [[[zero; N]; 3]; 3];
    for c in 0..3 { for j in 0..N { let a = &l.value[j]; for b in 0..3 { for i in 0..N { v[c][b][i] += vv[c][j][i] * a[b]; } } } }
    let mut out = [zero; 27];
    for c in 0..3 { for b in 0..3 { for i in 0..N { for a in 0..3 { out[c * 9 + b * 3 + a] += v[c][b][i] * l.value[i][a]; } } } }
    out
}

/// Values and slopes of the 27 functions at one place of a cell. A slope is still per cell, not per millimetre.
pub fn all(x: [f64; 3]) -> ([f64; 27], [[f64; 3]; 27]) {
    let (v, s) = (x.map(quad), x.map(slope));
    let (mut a, mut d) = ([0.0; 27], [[0.0; 3]; 27]);
    for k in 0..3 { for j in 0..3 { for i in 0..3 {
        let n = k * 9 + j * 3 + i;
        a[n] = v[0][i] * v[1][j] * v[2][k];
        d[n] = [s[0][i] * v[1][j] * v[2][k], v[0][i] * s[1][j] * v[2][k], v[0][i] * v[1][j] * s[2][k]];
    } } }
    (a, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gauss_is_exact() {
        for n in 1..9 { for p in 0..2 * n { let s: f64 = gauss(n).iter().map(|(x, w)| w * x.powi(p as i32)).sum(); assert!((s - 1.0 / (p as f64 + 1.0)).abs() < 1e-14, "{n} {p} {s}"); } }
    }
    #[test]
    fn slopes_and_back() {
        let l = Line::<CUT>::new();
        let u: [Four; 27] = std::array::from_fn(|i| Four([(i * 7 % 11) as f64, i as f64, 1.0, (i * i % 5) as f64]));
        let mut s = vec![[Four::default(); 3]; CUT * CUT * CUT];
        slopes(&l, &u, &mut s);
        for (q, s) in s.iter().enumerate() {
            let (_, d) = all([l.at[q % CUT], l.at[q / CUT % CUT], l.at[q / CUT / CUT]]);
            for c in 0..3 { for k in 0..4 { let w: f64 = (0..27).map(|n| d[n][c] * u[n].0[k]).sum(); assert!((w - s[c].0[k]).abs() < 1e-11); } }
        }
        // the two ways fit together: q . slopes(u) = gather(q) . u
        let q: Vec<[Four; 3]> = (0..125).map(|i| [Four([i as f64; 4]), Four([(i % 7) as f64; 4]), Four([(i % 3) as f64; 4])]).collect();
        let mut g = [Four::default(); 27];
        gather(&l, &q, &mut g);
        let a: f64 = s.iter().zip(&q).map(|(s, q)| (0..3).map(|c| s[c].0[1] * q[c].0[1]).sum::<f64>()).sum();
        let b: f64 = g.iter().zip(&u).map(|(g, u)| g.0[1] * u.0[1]).sum();
        assert!((a - b).abs() < 1e-9 * a.abs(), "{a} {b}");
    }
}

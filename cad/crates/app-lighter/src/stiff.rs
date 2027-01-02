//! One small box of the material: which forces its eight corners need to be moved so.
use app_solve::cells::P;

/// Rows and columns are corner by corner x, y, z. Corners are counted along x first, then y, then z.
pub type Matrix = [[f64; 24]; 24];

/// For a stiffness of 1. `bends`: with the extra shapes of Wilson that let one box bend like a beam does. Without them it is the element
/// of the textbooks, which is too stiff when it is bent.
pub fn matrix(h: P, nu: f64, bends: bool) -> Matrix {
    let (lambda, mu) = (nu / (1.0 + nu) / (1.0 - 2.0 * nu), 0.5 / (1.0 + nu));
    let mut law = [[0.0; 6]; 6];
    for a in 0..3 { for b in 0..3 { law[a][b] = lambda; } law[a][a] += 2.0 * mu; law[a + 3][a + 3] = mu; }
    const N: usize = 33;
    let mut all = [[0.0; N]; N];
    let g = 1.0 / 3f64.sqrt();
    let volume = h[0] * h[1] * h[2];
    for q in 0..8 {
        let at: P = std::array::from_fn(|c| if q >> c & 1 == 1 { g } else { -g });
        // the slope of every shape per mm: eight corners, then three bubbles
        let mut d = [[0.0; 3]; 11];
        for (k, d) in d.iter_mut().enumerate().take(8) {
            let s: P = std::array::from_fn(|c| if k >> c & 1 == 1 { 1.0 } else { -1.0 });
            for c in 0..3 { let (a, b) = ((c + 1) % 3, (c + 2) % 3); d[c] = s[c] / 8.0 * (1.0 + s[a] * at[a]) * (1.0 + s[b] * at[b]) * 2.0 / h[c]; }
        }
        for c in 0..3 { d[8 + c][c] = -2.0 * at[c] * 2.0 / h[c]; }
        // strains xx, yy, zz, xy, yz, xz of every movement
        let mut b = [[0.0; N]; 6];
        for (k, d) in d.iter().enumerate() {
            for c in 0..3 { b[c][k * 3 + c] = d[c]; }
            (b[3][k * 3], b[3][k * 3 + 1]) = (d[1], d[0]);
            (b[4][k * 3 + 1], b[4][k * 3 + 2]) = (d[2], d[1]);
            (b[5][k * 3], b[5][k * 3 + 2]) = (d[2], d[0]);
        }
        let mut s = [[0.0; N]; 6];
        for i in 0..6 { for j in 0..6 { if law[i][j] != 0.0 { for k in 0..N { s[i][k] += law[i][j] * b[j][k]; } } } }
        for i in 0..N { for j in 0..N { all[i][j] += (0..6).map(|k| b[k][i] * s[k][j]).sum::<f64>() * volume / 8.0; } }
    }
    if bends { // the bubbles belong to nobody else, so they are worked out here and now
        for p in 24..N { for i in 0..N { if i == p { continue; } let f = all[i][p] / all[p][p]; if f != 0.0 { let row = all[p]; for (a, r) in all[i].iter_mut().zip(row) { *a -= f * r; } } } }
    }
    std::array::from_fn(|i| std::array::from_fn(|j| (all[i][j] + all[j][i]) / 2.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A box that is pulled, sheared and bent stores the energy it should.
    #[test]
    fn energies() {
        let h = [2.0, 3.0, 5.0];
        let work = |m: &Matrix, f: &dyn Fn(P) -> P| { let u: Vec<f64> = (0..8).flat_map(|k| f(std::array::from_fn(|c| if k >> c & 1 == 1 { h[c] / 2.0 } else { -h[c] / 2.0 }))).collect(); (0..24).map(|i| (0..24).map(|j| u[i] * m[i][j] * u[j]).sum::<f64>()).sum::<f64>() };
        let (soft, plain) = (matrix(h, 0.3, true), matrix(h, 0.3, false));
        for m in [&soft, &plain] {
            assert!(work(m, &|p| [1.0 - 0.1 * p[1], 0.1 * p[0], 2.0]).abs() < 1e-12);
            assert!((work(m, &|p| [p[0], -0.3 * p[1], -0.3 * p[2]]) - 30.0).abs() < 1e-9);
            assert!((work(m, &|p| [p[1], 0.0, 0.0]) - 30.0 * 0.5 / 1.3).abs() < 1e-9);
        }
        // bent about z: E I k² l, with the sides free
        let bent = |p: P| [p[0] * p[1], -p[0] * p[0] / 2.0, 0.0];
        assert!((22.4..24.8).contains(&work(&soft, &bent)));
        assert!(work(&plain, &bent) > 1.3 * work(&soft, &bent));
    }
}

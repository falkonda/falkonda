//! Small full matrices: a symmetric one split into halves, and how many rows of a table are independent.

/// Splits the symmetric matrix `a` of size `n`, of which the lower half counts, in place. Gives the row where it is not positive.
pub fn factor(a: &mut [f64], n: usize) -> Result<(), usize> {
    for i in 0..n {
        let (above, row) = a.split_at_mut(i * n);
        let row = &mut row[..n];
        for j in 0..i { let l = &above[j * n..j * n + n]; row[j] = (row[j] - dot(&row[..j], &l[..j])) / l[j]; }
        let d = row[i] - dot(&row[..i], &row[..i]);
        // what is left of the diagonal has to stand out from rounding
        if !(d > 1e-15 * row[i].abs() && d.is_finite()) { return Err(i); }
        row[i] = d.sqrt();
    }
    Ok(())
}
/// Solves with what [`factor`] left.
pub fn solve(l: &[f64], n: usize, x: &mut [f64]) {
    for i in 0..n { x[i] = (x[i] - dot(&l[i * n..i * n + i], &x[..i])) / l[i * n + i]; }
    for i in (0..n).rev() {
        x[i] /= l[i * n + i];
        let v = x[i];
        for (x, l) in x[..i].iter_mut().zip(&l[i * n..i * n + i]) { *x -= l * v; }
    }
}

/// Four sums side by side, which the computer adds up at once.
#[inline]
pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len());
    let (a, b) = (&a[..n], &b[..n]);
    let mut s = [0.0; 4];
    let (mut p, mut q) = (a.chunks_exact(4), b.chunks_exact(4));
    for (a, b) in (&mut p).zip(&mut q) { for i in 0..4 { s[i] += a[i] * b[i]; } }
    let rest: f64 = p.remainder().iter().zip(q.remainder()).map(|(a, b)| a * b).sum();
    (s[0] + s[1]) + (s[2] + s[3]) + rest
}
pub fn norm(a: &[f64]) -> f64 { dot(a, a).sqrt() }

/// Directions that a table of rows leaves open.
///
/// Rows are taken in order of what is left of them, largest first. One that has less left than `tiny` says nothing new. The answer
/// are vectors of length one, square to each other and to all rows.
pub fn open(rows: &[Vec<f64>], n: usize, tiny: f64) -> Vec<Vec<f64>> {
    let mut left: Vec<Vec<f64>> = rows.to_vec();
    let mut base: Vec<Vec<f64>> = vec![];
    while base.len() < n {
        let Some((i, most)) = left.iter().map(|r| norm(r)).enumerate().max_by(|a, b| a.1.total_cmp(&b.1)) else { break };
        if !(most > tiny) { break; }
        let mut r = left.swap_remove(i);
        // taken away twice, so it is square to the last digit
        for _ in 0..2 { for b in &base { let d = dot(&r, b); for (r, b) in r.iter_mut().zip(b) { *r -= d * b; } } }
        let l = norm(&r);
        if !(l > tiny) { continue; }
        for v in &mut r { *v /= l; }
        for o in &mut left { let d = dot(o, &r); for (o, r) in o.iter_mut().zip(&r) { *o -= d * r; } }
        base.push(r);
    }
    // what the unit vectors have left over fills up the rest
    let told = base.len();
    let mut rest: Vec<f64> = (0..n).map(|i| 1.0 - base.iter().map(|b| b[i] * b[i]).sum::<f64>()).collect();
    while base.len() < n {
        let Some(i) = (0..n).max_by(|&a, &b| rest[a].total_cmp(&rest[b])) else { break };
        let mut e = vec![0.0; n];
        e[i] = 1.0;
        for _ in 0..2 { for b in &base { let d = dot(&e, b); for (e, b) in e.iter_mut().zip(b) { *e -= d * b; } } }
        let l = norm(&e);
        if !(l > 1e-9) { break; }
        for v in &mut e { *v /= l; }
        for (r, e) in rest.iter_mut().zip(&e) { *r -= e * e; }
        base.push(e);
    }
    base.split_off(told)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_and_solves() {
        let n = 23;
        let mut x = 5u64;
        let mut rnd = || { x = x * 16807 % 2_147_483_647; x as f64 / 2_147_483_647.0 - 0.5 };
        let b: Vec<f64> = (0..n * n).map(|_| rnd()).collect();
        let a: Vec<f64> = (0..n * n).map(|i| (0..n).map(|k| b[i / n * n + k] * b[i % n * n + k]).sum::<f64>() + if i / n == i % n { 0.1 } else { 0.0 }).collect();
        let y: Vec<f64> = (0..n).map(|_| rnd()).collect();
        let (mut l, mut z) = (a.clone(), y.clone());
        assert_eq!(factor(&mut l, n), Ok(()));
        solve(&l, n, &mut z);
        for i in 0..n { assert!((dot(&a[i * n..i * n + n], &z) - y[i]).abs() < 1e-11); }
        let mut bad = a;
        bad[7 * n + 7] = -1.0;
        assert_eq!(factor(&mut bad, n), Err(7));
    }

    #[test]
    fn finds_what_is_open() {
        let rows = [vec![1.0, 1.0, 0.0, 0.0], vec![2.0, 2.0, 1e-12, 0.0], vec![0.0, 0.0, 0.0, 3.0]];
        let o = open(&rows, 4, 1e-9);
        assert_eq!(o.len(), 2);
        for v in &o { assert!((norm(v) - 1.0).abs() < 1e-14); for r in &rows { assert!(dot(v, r).abs() < 1e-11); } }
        assert!(dot(&o[0], &o[1]).abs() < 1e-14);
        assert_eq!(open(&[], 3, 1e-9).len(), 3);
        assert_eq!(open(&rows, 0, 1e-9).len(), 0);
    }
}

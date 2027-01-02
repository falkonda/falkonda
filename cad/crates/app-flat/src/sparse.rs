//! Solves large symmetric systems with few numbers in each row: every unknown is a place with two coordinates, the order is found by
//! dividing the places in space, and the factors are kept as blocks of two by two.
use kern_math::Vec3;

type M2 = [f64; 4];
fn sub(a: &mut M2, l: &M2, r: &M2) {
    // a -= l rᵀ
    a[0] -= l[0] * r[0] + l[1] * r[1];
    a[1] -= l[0] * r[2] + l[1] * r[3];
    a[2] -= l[2] * r[0] + l[3] * r[1];
    a[3] -= l[2] * r[2] + l[3] * r[3];
}

/// The places of the numbers, which stay while their values change.
pub struct Plan {
    /// New number of every place, and the old one of every new.
    to: Vec<u32>,
    from: Vec<u32>,
    /// What each row of the lower half has, without its diagonal: new numbers.
    start: Vec<usize>,
    row: Vec<u32>,
    /// Factors, column by column, rows going up.
    col: Vec<usize>,
    at: Vec<u32>,
    up: Vec<u32>,
}
/// The values that go with a plan.
pub struct Values { pub diag: Vec<M2>, pub off: Vec<M2> }
pub struct Factor<'a> { plan: &'a Plan, diag: Vec<M2>, off: Vec<M2> }

/// Halves the places again and again; what lies between two halves comes after both.
fn order(at: &[Vec3], near: &[Vec<u32>]) -> Vec<u32> {
    fn go(mut l: Vec<u32>, at: &[Vec3], near: &[Vec<u32>], side: &mut [u8], out: &mut Vec<u32>) {
        if l.len() <= 24 { out.extend(l); return; }
        let (lo, hi) = l.iter().fold((Vec3::new(1e300, 1e300, 1e300), Vec3::new(-1e300, -1e300, -1e300)), |b, i| (b.0.min(at[*i as usize]), b.1.max(at[*i as usize])));
        let d = hi - lo;
        let key = |i: u32| { let p = at[i as usize]; if d.x >= d.y && d.x >= d.z { p.x } else if d.y >= d.z { p.y } else { p.z } };
        let m = l.len() / 2;
        l.select_nth_unstable_by(m, |a, b| key(*a).total_cmp(&key(*b)));
        for (k, i) in l.iter().enumerate() { side[*i as usize] = if k < m { 1 } else { 2 }; }
        let (mut a, mut b, mut mid) = (vec![], vec![], vec![]);
        for (k, i) in l.iter().enumerate() { if k >= m { b.push(*i); } else if near[*i as usize].iter().any(|j| side[*j as usize] == 2) { mid.push(*i); } else { a.push(*i); } }
        for i in &l { side[*i as usize] = 0; }
        drop(l);
        go(a, at, near, side, out);
        go(b, at, near, side, out);
        out.extend(mid);
    }
    // pieces that hang together only by nothing are dealt with one after the other
    let n = at.len();
    let (mut seen, mut out, mut side) = (vec![false; n], Vec::with_capacity(n), vec![0; n]);
    for s in 0..n {
        if seen[s] { continue; }
        seen[s] = true;
        let mut l = vec![s as u32];
        let mut k = 0;
        while k < l.len() { for j in &near[l[k] as usize] { if !std::mem::replace(&mut seen[*j as usize], true) { l.push(*j); } } k += 1; }
        go(l, at, near, &mut side, &mut out);
    }
    out
}

impl Plan {
    /// `near` says for each place which others share a number with it.
    pub fn new(at: &[Vec3], mut near: Vec<Vec<u32>>) -> Self {
        let n = at.len();
        for (i, l) in near.iter_mut().enumerate() { l.sort_unstable(); l.dedup(); l.retain(|j| *j as usize != i); }
        let from = order(at, &near);
        let mut to = vec![0; n];
        for (k, i) in from.iter().enumerate() { to[*i as usize] = k as u32; }
        let (mut start, mut row) = (vec![0], vec![]);
        for i in &from {
            let me = to[*i as usize];
            let s = row.len();
            row.extend(near[*i as usize].iter().map(|j| to[*j as usize]).filter(|j| *j < me));
            row[s..].sort_unstable();
            start.push(row.len());
        }
        // which column the next number of each stands in, and how many each has
        let (mut up, mut old) = (vec![u32::MAX; n], vec![u32::MAX; n]);
        for k in 0..n {
            for j in &row[start[k]..start[k + 1]] {
                let mut i = *j;
                while i != u32::MAX && i < k as u32 { let next = old[i as usize]; old[i as usize] = k as u32; if next == u32::MAX { up[i as usize] = k as u32; } i = next; }
            }
        }
        let mut count = vec![0usize; n];
        let mut mark = vec![u32::MAX; n];
        for k in 0..n { mark[k] = k as u32; for j in &row[start[k]..start[k + 1]] { let mut i = *j; while mark[i as usize] != k as u32 { mark[i as usize] = k as u32; count[i as usize] += 1; i = up[i as usize]; } } }
        let mut col = vec![0; n + 1];
        for i in 0..n { col[i + 1] = col[i] + count[i]; }
        let mut at = vec![0; col[n]];
        let mut fill = col.clone();
        mark.fill(u32::MAX);
        for k in 0..n { mark[k] = k as u32; for j in &row[start[k]..start[k + 1]] { let mut i = *j; while mark[i as usize] != k as u32 { mark[i as usize] = k as u32; at[fill[i as usize]] = k as u32; fill[i as usize] += 1; i = up[i as usize]; } } }
        Self { to, from, start, row, col, at, up }
    }
    pub fn values(&self) -> Values { Values { diag: vec![[0.0; 4]; self.to.len()], off: vec![[0.0; 4]; self.row.len()] } }
    pub fn clear(v: &mut Values) { v.diag.fill([0.0; 4]); v.off.fill([0.0; 4]); }
    /// Where the block of two places lies, and whether it is turned over there.
    fn find(&self, i: usize, j: usize) -> (usize, bool) {
        let (a, b) = (self.to[i], self.to[j]);
        let (r, c, t) = if a > b { (a, b, false) } else { (b, a, true) };
        let s = self.start[r as usize];
        (s + self.row[s..self.start[r as usize + 1]].partition_point(|x| *x < c), t)
    }
    /// Adds a block for the places `i` and `j`; of two different ones only one order is given.
    pub fn add(&self, v: &mut Values, i: usize, j: usize, m: M2) {
        if i == j { let d = &mut v.diag[self.to[i] as usize]; for k in 0..4 { d[k] += m[k]; } return; }
        let (k, t) = self.find(i, j);
        let m = if t { [m[0], m[2], m[1], m[3]] } else { m };
        for (d, m) in v.off[k].iter_mut().zip(m) { *d += m; }
    }
    /// None if it is not positive, so that there is no lowest point.
    pub fn factor(&self, v: &Values) -> Option<Factor<'_>> {
        let n = self.to.len();
        // `diag` holds the turned over inverse of the corner factors, so that only multiplying is left
        let (mut diag, mut off) = (vec![[0.0; 4]; n], vec![[0.0; 4]; self.at.len()]);
        let mut fill = self.col.clone();
        let mut x = vec![[0.0; 4]; n];
        let (mut mark, mut stack) = (vec![u32::MAX; n], Vec::with_capacity(n));
        for k in 0..n {
            mark[k] = k as u32;
            stack.clear();
            for p in self.start[k]..self.start[k + 1] {
                let j = self.row[p];
                x[j as usize] = v.off[p];
                let mut i = j;
                while mark[i as usize] != k as u32 { mark[i as usize] = k as u32; stack.push(i); i = self.up[i as usize]; }
            }
            stack.sort_unstable();
            let mut d = v.diag[k];
            for j in &stack {
                let j = *j as usize;
                let y = std::mem::take(&mut x[j]);
                let i = diag[j];
                // l = y · L⁻ᵀ with L⁻¹ = [i0 0; i2 i3]
                let l = [y[0] * i[0], y[0] * i[2] + y[1] * i[3], y[2] * i[0], y[2] * i[2] + y[3] * i[3]];
                for p in self.col[j]..fill[j] { sub(&mut x[self.at[p] as usize], &l, &off[p]); }
                sub(&mut d, &l, &l);
                off[fill[j]] = l;
                fill[j] += 1;
            }
            let a = d[0];
            if a <= 0.0 || !a.is_finite() { return None; }
            let a = a.sqrt();
            let b = d[2] / a;
            let c = d[3] - b * b;
            if c <= 0.0 || !c.is_finite() { return None; }
            let c = c.sqrt();
            diag[k] = [1.0 / a, 0.0, -b / (a * c), 1.0 / c];
        }
        Some(Factor { plan: self, diag, off })
    }
}
impl Factor<'_> {
    pub fn solve(&self, b: &[[f64; 2]]) -> Vec<[f64; 2]> {
        let p = self.plan;
        let n = b.len();
        let mut x: Vec<[f64; 2]> = p.from.iter().map(|i| b[*i as usize]).collect();
        for j in 0..n {
            let (i, v) = (self.diag[j], x[j]);
            let v = [i[0] * v[0], i[2] * v[0] + i[3] * v[1]];
            x[j] = v;
            for q in p.col[j]..p.col[j + 1] { let (l, r) = (self.off[q], &mut x[p.at[q] as usize]); r[0] -= l[0] * v[0] + l[1] * v[1]; r[1] -= l[2] * v[0] + l[3] * v[1]; }
        }
        for j in (0..n).rev() {
            let mut v = x[j];
            for q in p.col[j]..p.col[j + 1] { let (l, r) = (self.off[q], x[p.at[q] as usize]); v[0] -= l[0] * r[0] + l[2] * r[1]; v[1] -= l[1] * r[0] + l[3] * r[1]; }
            let i = self.diag[j];
            x[j] = [i[0] * v[0] + i[2] * v[1], i[3] * v[1]];
        }
        p.to.iter().map(|k| x[*k as usize]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_of_springs_is_solved() {
        let n = 30;
        let at: Vec<Vec3> = (0..n * n).map(|i| Vec3::new((i % n) as f64, (i / n) as f64, 0.0)).collect();
        let mut near = vec![vec![]; n * n];
        let mut links = vec![];
        for i in 0..n * n { if i % n + 1 < n { links.push((i, i + 1)); } if i + n < n * n { links.push((i, i + n)); } if i % n + 1 < n && i + n < n * n { links.push((i, i + n + 1)); } }
        for (a, b) in &links { near[*a].push(*b as u32); near[*b].push(*a as u32); }
        let p = Plan::new(&at, near);
        let mut v = p.values();
        for (k, (a, b)) in links.iter().enumerate() {
            let (c, s) = ((k as f64).cos(), (k as f64).sin());
            let m = [c * c + 0.1, c * s, c * s, s * s + 0.1];
            p.add(&mut v, *a, *a, m); p.add(&mut v, *b, *b, m);
            p.add(&mut v, *a, *b, m.map(|x| -x));
        }
        for i in 0..n * n { p.add(&mut v, i, i, [0.01, 0.0, 0.0, 0.01]); }
        let want: Vec<[f64; 2]> = (0..n * n).map(|i| [(i as f64 * 0.7).sin(), (i as f64 * 1.3).cos()]).collect();
        let mut b: Vec<[f64; 2]> = want.iter().map(|w| [0.01 * w[0], 0.01 * w[1]]).collect();
        for (k, (i, j)) in links.iter().enumerate() {
            let (c, s) = ((k as f64).cos(), (k as f64).sin());
            let d = [want[*i][0] - want[*j][0], want[*i][1] - want[*j][1]];
            let f = [(c * c + 0.1) * d[0] + c * s * d[1], c * s * d[0] + (s * s + 0.1) * d[1]];
            b[*i][0] += f[0]; b[*i][1] += f[1]; b[*j][0] -= f[0]; b[*j][1] -= f[1];
        }
        let x = p.factor(&v).unwrap().solve(&b);
        for (x, w) in x.iter().zip(&want) { assert!((x[0] - w[0]).abs() < 1e-9 && (x[1] - w[1]).abs() < 1e-9); }
        for d in &mut v.diag { d[0] -= 10.0; }
        assert!(p.factor(&v).is_none());
    }
}

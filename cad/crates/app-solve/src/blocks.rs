//! Large matrices made of small blocks, and a solver that works on coarser and coarser copies of them.
//!
//! Neighbouring nodes are gathered into groups. A group can only do what a piece that moves without changing its shape
//! can do (or, for heat, have one temperature). That gives a smaller matrix of the same kind, until one is small enough
//! to be solved at once ("smoothed aggregation").
use rayon::prelude::*;

pub type B<const R: usize, const C: usize> = [[f64; C]; R];
/// Rows handled together by one core.
const BIT: usize = 512;

#[inline(always)]
pub fn add_mul<const R: usize, const M: usize, const C: usize>(o: &mut B<R, C>, a: &B<R, M>, b: &B<M, C>, f: f64) { for r in 0..R { for m in 0..M { let v = a[r][m] * f; for c in 0..C { o[r][c] += v * b[m][c]; } } } }
#[inline(always)]
pub fn times<const R: usize, const C: usize>(a: &B<R, C>, x: &[f64; C]) -> [f64; R] { let mut o = [0.0; R]; for r in 0..R { for c in 0..C { o[r] += a[r][c] * x[c]; } } o }

/// The inverse of a small block that is positive. Directions without anything in them stay put.
pub fn inverse<const R: usize>(a: &B<R, R>) -> B<R, R> {
    let top = (0..R).map(|i| a[i][i]).fold(0.0, f64::max);
    let mut m = *a;
    let mut o = [[0.0; R]; R];
    for i in 0..R { o[i][i] = 1.0; }
    let mut dead = [false; R];
    for i in 0..R {
        if m[i][i] <= 1e-12 * top || top == 0.0 { dead[i] = true; continue; }
        let d = 1.0 / m[i][i];
        for c in 0..R { m[i][c] *= d; o[i][c] *= d; }
        for r in 0..R { if r != i { let f = m[r][i]; if f != 0.0 { for c in 0..R { m[r][c] -= f * m[i][c]; o[r][c] -= f * o[i][c]; } } } }
    }
    for i in 0..R { if dead[i] { for c in 0..R { o[i][c] = 0.0; o[c][i] = 0.0; } } }
    for i in 0..R { for j in 0..i { let v = (o[i][j] + o[j][i]) / 2.0; o[i][j] = v; o[j][i] = v; } }
    o
}

#[derive(Clone, Debug, Default)]
pub struct Matrix<const R: usize, const C: usize> { pub cols: usize, pub ptr: Vec<usize>, pub col: Vec<u32>, pub val: Vec<B<R, C>> }

impl<const R: usize, const C: usize> Matrix<R, C> {
    pub fn rows(&self) -> usize { self.ptr.len() - 1 }
    fn join(cols: usize, rows: Vec<(Vec<usize>, Vec<u32>, Vec<B<R, C>>)>) -> Self {
        let mut m = Matrix { cols, ptr: vec![0], col: vec![], val: vec![] };
        for (n, c, v) in rows { for k in n { m.ptr.push(m.ptr.last().unwrap() + k); } m.col.extend(c); m.val.extend(v); }
        m
    }
    pub fn mul(&self, x: &[[f64; C]], out: &mut [[f64; R]]) {
        out.par_chunks_mut(BIT).enumerate().for_each(|(b, out)| for (k, o) in out.iter_mut().enumerate() {
            let r = b * BIT + k;
            *o = [0.0; R];
            for i in self.ptr[r]..self.ptr[r + 1] { let (v, x) = (&self.val[i], &x[self.col[i] as usize]); for r in 0..R { for c in 0..C { o[r] += v[r][c] * x[c]; } } }
        });
    }
    pub fn turned(&self) -> Matrix<C, R> {
        let mut ptr = vec![0usize; self.cols + 1];
        for c in &self.col { ptr[*c as usize + 1] += 1; }
        for i in 0..self.cols { ptr[i + 1] += ptr[i]; }
        let mut at = ptr.clone();
        let (mut col, mut val) = (vec![0u32; self.col.len()], vec![[[0.0; R]; C]; self.col.len()]);
        for r in 0..self.rows() { for i in self.ptr[r]..self.ptr[r + 1] {
            let k = &mut at[self.col[i] as usize];
            col[*k] = r as u32;
            for a in 0..R { for b in 0..C { val[*k][b][a] = self.val[i][a][b]; } }
            *k += 1;
        } }
        Matrix { cols: self.rows(), ptr, col, val }
    }
    pub fn product<const D: usize>(&self, o: &Matrix<C, D>) -> Matrix<R, D> {
        let list: Vec<usize> = (0..self.rows()).step_by(BIT).collect();
        let rows = list.par_iter().map_init(|| vec![u32::MAX; o.cols], |seen, &from| {
            let (mut n, mut col, mut val) = (vec![], Vec::<u32>::new(), Vec::<B<R, D>>::new());
            for r in from..(from + BIT).min(self.rows()) {
                let start = col.len();
                for i in self.ptr[r]..self.ptr[r + 1] {
                    let m = self.col[i] as usize;
                    for j in o.ptr[m]..o.ptr[m + 1] {
                        let c = o.col[j] as usize;
                        if seen[c] == u32::MAX { seen[c] = col.len() as u32; col.push(c as u32); val.push([[0.0; D]; R]); }
                        add_mul(&mut val[seen[c] as usize], &self.val[i], &o.val[j], 1.0);
                    }
                }
                for c in &col[start..] { seen[*c as usize] = u32::MAX; }
                n.push(col.len() - start);
            }
            (n, col, val)
        }).collect();
        Matrix::join(o.cols, rows)
    }
}
impl<const R: usize> Matrix<R, R> {
    pub fn diagonal(&self) -> Vec<B<R, R>> { (0..self.rows()).map(|r| (self.ptr[r]..self.ptr[r + 1]).find(|i| self.col[*i] as usize == r).map_or([[0.0; R]; R], |i| self.val[i])).collect() }
}

/// Something that turns movements into forces.
pub trait Turns<const R: usize>: Sync { fn turn(&self, x: &[[f64; R]], out: &mut [[f64; R]]); }
impl<const R: usize> Turns<R> for Matrix<R, R> { fn turn(&self, x: &[[f64; R]], out: &mut [[f64; R]]) { self.mul(x, out); } }

pub fn dot<const R: usize>(a: &[[f64; R]], b: &[[f64; R]]) -> f64 { a.par_chunks(4096).zip(b.par_chunks(4096)).map(|(a, b)| a.iter().zip(b).map(|(a, b)| (0..R).map(|r| a[r] * b[r]).sum::<f64>()).sum::<f64>()).collect::<Vec<_>>().iter().sum() }
/// y = a x + b y
pub fn mix<const R: usize>(y: &mut [[f64; R]], a: f64, x: &[[f64; R]], b: f64) { y.par_chunks_mut(4096).zip(x.par_chunks(4096)).for_each(|(y, x)| for (y, x) in y.iter_mut().zip(x) { for r in 0..R { y[r] = a * x[r] + b * y[r]; } }); }

/// Takes away the quickly changing part of an error.
pub struct Smooth<const R: usize> { inv: Vec<B<R, R>>, high: f64 }
impl<const R: usize> Smooth<R> {
    pub fn new(a: &impl Turns<R>, diagonal: &[B<R, R>]) -> Smooth<R> {
        let inv: Vec<B<R, R>> = diagonal.par_iter().map(inverse).collect();
        // the largest stretch, by trying again and again
        let mut x: Vec<[f64; R]> = (0..inv.len()).map(|i| std::array::from_fn(|c| { let v = ((i * R + c) as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15); (v >> 40) as f64 / (1u64 << 24) as f64 - 0.5 })).collect();
        let mut y = vec![[0.0; R]; x.len()];
        let mut high = 1.0;
        for _ in 0..14 {
            a.turn(&x, &mut y);
            y.par_iter_mut().zip(&inv).for_each(|(y, i)| *y = times(i, y));
            let n = dot(&y, &y).sqrt();
            high = n / dot(&x, &x).sqrt().max(1e-300);
            if n < 1e-300 { break; }
            for (x, y) in x.iter_mut().zip(&y) { *x = y.map(|v| v / n); }
        }
        Smooth { inv, high: high.max(1e-3) * 1.15 }
    }
    /// Chebyshev: a few rounds, each with the step that fits best. `x` is improved in place; `fresh` says that it is still zero.
    fn run(&self, a: &impl Turns<R>, b: &[[f64; R]], x: &mut [[f64; R]], fresh: bool, rounds: usize) {
        let (hi, lo) = (self.high, self.high / 12.0);
        let (mid, half) = ((hi + lo) / 2.0, (hi - lo) / 2.0);
        let sigma = mid / half;
        let mut rho = 1.0 / sigma;
        let mut r = vec![[0.0; R]; x.len()];
        if fresh { r.copy_from_slice(b); } else { a.turn(x, &mut r); mix(&mut r, 1.0, b, -1.0); }
        let mut d: Vec<[f64; R]> = r.par_iter().zip(&self.inv).map(|(r, i)| times(i, r).map(|v| v / mid)).collect();
        let mut t = vec![[0.0; R]; x.len()];
        for k in 0..rounds {
            mix(x, 1.0, &d, 1.0);
            if k + 1 == rounds { break; }
            a.turn(&d, &mut t);
            mix(&mut r, -1.0, &t, 1.0);
            let next = 1.0 / (2.0 * sigma - rho);
            let (p, q) = (next * rho, 2.0 * next / half);
            d.par_iter_mut().zip(&r).zip(&self.inv).for_each(|((d, r), i)| { let z = times(i, r); for c in 0..R { d[c] = p * d[c] + q * z[c]; } });
            rho = next;
        }
    }
}

struct Level<const R: usize, const K: usize> { a: Matrix<R, R>, down: Matrix<K, R>, up: Matrix<R, K>, smooth: Smooth<R> }
impl<const R: usize, const K: usize> Level<R, K> {
    fn cycle(&self, b: &[[f64; R]], next: impl FnOnce(&[[f64; K]]) -> Vec<[f64; K]>) -> Vec<[f64; R]> { cycle(&self.a, &self.smooth, 3, &self.down, &self.up, b, next) }
}
/// Smooth, solve the rest on the smaller copy, smooth again.
pub fn cycle<const R: usize, const K: usize>(a: &impl Turns<R>, s: &Smooth<R>, rounds: usize, down: &Matrix<K, R>, up: &Matrix<R, K>, b: &[[f64; R]], next: impl FnOnce(&[[f64; K]]) -> Vec<[f64; K]>) -> Vec<[f64; R]> {
    let mut x = vec![[0.0; R]; b.len()];
    s.run(a, b, &mut x, true, rounds);
    let mut r = vec![[0.0; R]; b.len()];
    a.turn(&x, &mut r);
    mix(&mut r, 1.0, b, -1.0);
    let mut c = vec![[0.0; K]; down.rows()];
    down.mul(&r, &mut c);
    let e = next(&c);
    up.mul(&e, &mut r);
    mix(&mut x, 1.0, &r, 1.0);
    s.run(a, b, &mut x, false, rounds);
    x
}

/// A small matrix solved at once.
struct Dense { n: usize, l: Vec<f64> }
impl Dense {
    fn new<const R: usize>(a: &Matrix<R, R>) -> Dense {
        let n = a.rows() * R;
        let mut l = vec![0.0; n * n];
        for r in 0..a.rows() { for i in a.ptr[r]..a.ptr[r + 1] { for p in 0..R { for q in 0..R { l[(r * R + p) * n + a.col[i] as usize * R + q] = a.val[i][p][q]; } } } }
        let top = (0..n).map(|i| l[i * n + i]).fold(0.0, f64::max);
        for i in 0..n {
            let (done, rest) = l.split_at_mut(i * n);
            let row = &mut rest[..n];
            for j in 0..i { let o = &done[j * n..j * n + j + 1]; let s: f64 = row[..j].iter().zip(o).map(|(a, b)| a * b).sum(); row[j] = if o[j] > 0.0 { (row[j] - s) / o[j] } else { 0.0 }; }
            let d = row[i] - row[..i].iter().map(|v| v * v).sum::<f64>();
            // nothing holds this direction
            row[i] = if d > 1e-12 * top { d.sqrt() } else { 0.0 };
        }
        Dense { n, l }
    }
    fn solve<const R: usize>(&self, b: &[[f64; R]]) -> Vec<[f64; R]> {
        let n = self.n;
        let mut x: Vec<f64> = b.iter().flatten().copied().collect();
        for i in 0..n { let r = &self.l[i * n..i * n + i + 1]; let s: f64 = r[..i].iter().zip(&x).map(|(a, b)| a * b).sum(); x[i] = if r[i] > 0.0 { (x[i] - s) / r[i] } else { 0.0 }; }
        for i in (0..n).rev() { let d = self.l[i * n + i]; if d > 0.0 { x[i] /= d; let v = x[i]; for j in 0..i { x[j] -= self.l[i * n + j] * v; } } else { x[i] = 0.0; } }
        (0..b.len()).map(|i| std::array::from_fn(|c| x[i * R + c])).collect()
    }
}

/// The ladder of smaller and smaller copies.
pub struct Ladder<const R: usize, const K: usize> { top: Option<Level<R, K>>, rest: Vec<Level<K, K>>, last: Dense }
impl<const R: usize, const K: usize> Ladder<R, K> {
    /// `stiff` are the ways in which a node moves when nothing changes its shape.
    pub fn new(a: Matrix<R, R>, stiff: Vec<B<R, K>>) -> Ladder<R, K> {
        const SMALL: usize = 900;
        if a.rows() * R <= SMALL { return Ladder { last: Dense::new(&a), top: None, rest: vec![] }; }
        let (top, mut a, mut stiff) = coarser(a, stiff);
        let mut rest = vec![];
        while a.rows() * K > SMALL && rest.len() < 12 { let n = a.rows(); let (l, b, s) = coarser(a, stiff); rest.push(l); (a, stiff) = (b, s); if a.rows() * 10 > n * 9 { break; } }
        Ladder { last: Dense::new(&a), top: Some(top), rest }
    }
    pub fn solve(&self, b: &[[f64; R]]) -> Vec<[f64; R]> {
        match &self.top { None => self.last.solve(b), Some(t) => t.cycle(b, |c| self.deeper(0, c)) }
    }
    fn deeper(&self, i: usize, b: &[[f64; K]]) -> Vec<[f64; K]> { match self.rest.get(i) { None => self.last.solve(b), Some(l) => l.cycle(b, |c| self.deeper(i + 1, c)) } }
    pub fn sizes(&self) -> Vec<usize> { self.top.iter().map(|l| l.a.rows()).chain(self.rest.iter().map(|l| l.a.rows())).chain([self.last.n / K]).collect() }
}

fn coarser<const R: usize, const K: usize>(a: Matrix<R, R>, stiff: Vec<B<R, K>>) -> (Level<R, K>, Matrix<K, K>, Vec<B<K, K>>) {
    let n = a.rows();
    let diag = a.diagonal();
    fn size<const R: usize>(b: &B<R, R>) -> f64 { b.iter().flatten().map(|v| v * v).sum::<f64>().sqrt() }
    let sizes: Vec<f64> = diag.iter().map(size).collect();
    let near = |r: usize| { let (a, own) = (&a, &sizes); (a.ptr[r]..a.ptr[r + 1]).filter(move |i| { let c = a.col[*i] as usize; c != r && size(&a.val[*i]) > 0.02 * (own[r] * own[c]).sqrt() }).map(move |i| a.col[i] as usize) };
    // a node without neighbours is solved by the smoothing alone and needs no group
    let alone: Vec<bool> = (0..n).map(|r| near(r).next().is_none()).collect();
    // groups: first around nodes whose neighbours are all free, then the leftovers join a neighbour
    let mut group = vec![u32::MAX; n];
    let mut many = 0u32;
    for r in 0..n { if !alone[r] && group[r] == u32::MAX && near(r).all(|c| group[c] == u32::MAX) { group[r] = many; for c in near(r) { group[c] = many; } many += 1; } }
    let first = group.clone();
    for r in 0..n { if group[r] == u32::MAX {
        let best = near(r).filter(|c| first[*c] != u32::MAX).max_by(|x, y| { let s = |c: usize| (a.ptr[r]..a.ptr[r + 1]).find(|i| a.col[*i] as usize == c).map_or(0.0, |i| size(&a.val[i])); s(*x).total_cmp(&s(*y)) });
        if let Some(c) = best { group[r] = first[c]; }
    } }
    for r in 0..n { if !alone[r] && group[r] == u32::MAX { group[r] = many; let l: Vec<usize> = near(r).filter(|c| group[*c] == u32::MAX).collect(); for c in l { group[c] = many; } many += 1; } }
    let many = many as usize;
    // in each group the stiff ways are made square to each other
    let mut members: Vec<Vec<u32>> = vec![vec![]; many];
    for r in (0..n).filter(|r| !alone[*r]) { members[group[r] as usize].push(r as u32); }
    let done: Vec<(Vec<B<R, K>>, B<K, K>)> = members.par_iter().map(|m| {
        let mut q: Vec<B<R, K>> = m.iter().map(|r| stiff[*r as usize]).collect();
        let mut t = [[0.0; K]; K];
        let len = |q: &[B<R, K>], k: usize| q.iter().map(|b| (0..R).map(|r| b[r][k] * b[r][k]).sum::<f64>()).sum::<f64>().sqrt();
        for k in 0..K {
            let before = len(&q, k);
            for _ in 0..2 { for j in 0..k { let d: f64 = q.iter().map(|b| (0..R).map(|r| b[r][k] * b[r][j]).sum::<f64>()).sum(); t[j][k] += d; for b in &mut q { for r in 0..R { b[r][k] -= d * b[r][j]; } } } }
            let l = len(&q, k);
            // this way is already there, or the group is too small for it
            if l <= 1e-8 * before || l == 0.0 { for b in &mut q { for r in 0..R { b[r][k] = 0.0; } } } else { t[k][k] = l; for b in &mut q { for r in 0..R { b[r][k] /= l; } } }
        }
        (q, t)
    }).collect();
    let mut own = vec![[[0.0; K]; R]; n];
    for (g, m) in members.iter().enumerate() { for (i, r) in m.iter().enumerate() { own[*r as usize] = done[g].0[i]; } }
    let mut rough = Matrix::<R, K> { cols: many, ptr: vec![0], col: vec![], val: vec![] };
    for r in 0..n { if !alone[r] { rough.col.push(group[r]); rough.val.push(own[r]); } rough.ptr.push(rough.col.len()); }
    let smooth = Smooth::new(&a, &diag);
    // one round of smoothing for the way back up
    let mut up = a.product(&rough);
    let f = -4.0 / 3.0 / smooth.high;
    for r in 0..n { for i in up.ptr[r]..up.ptr[r + 1] {
        let mut v = [[0.0; K]; R];
        add_mul(&mut v, &smooth.inv[r], &up.val[i], f);
        if up.col[i] == group[r] { for a in 0..R { for b in 0..K { v[a][b] += own[r][a][b]; } } }
        up.val[i] = v;
    } }
    let down = up.turned();
    let mut next = down.product(&a.product(&up));
    // ways that a group does not have
    for r in 0..many { for i in next.ptr[r]..next.ptr[r + 1] { if next.col[i] as usize == r { for k in 0..K { if done[r].1[k][k] == 0.0 { next.val[i][k][k] = 1.0; } } } } }
    (Level { a, down, up, smooth }, next, done.into_iter().map(|d| d.1).collect())
}

/// Conjugate gradients. `hear` gets how far it is, 0 to 1, and says whether to go on.
pub fn solve<const R: usize>(a: &impl Turns<R>, help: impl Fn(&[[f64; R]]) -> Vec<[f64; R]>, b: &[[f64; R]], x: &mut [[f64; R]], small: f64, most: usize, hear: &mut dyn FnMut(f64) -> bool) -> Option<usize> {
    let whole = dot(b, b).sqrt();
    if whole == 0.0 { x.fill([0.0; R]); return Some(0); }
    let mut r = vec![[0.0; R]; b.len()];
    a.turn(x, &mut r);
    mix(&mut r, 1.0, b, -1.0);
    let mut z = help(&r);
    let mut p = z.clone();
    let mut q = vec![[0.0; R]; b.len()];
    let mut rz = dot(&r, &z);
    for n in 0..most {
        let left = dot(&r, &r).sqrt() / whole;
        if left <= small { return Some(n); }
        if !hear((left.min(1.0).ln() / small.ln()).clamp(0.0, 1.0)) { return None; }
        a.turn(&p, &mut q);
        let s = rz / dot(&p, &q);
        if !s.is_finite() { break; }
        mix(x, s, &p, 1.0);
        mix(&mut r, -s, &q, 1.0);
        z = help(&r);
        let now = dot(&r, &z);
        mix(&mut p, 1.0, &z, now / rz);
        rz = now;
    }
    Some(most)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_wall_that_conducts() {
        // points on a cube, each tied to its six neighbours, held at zero around
        let m = 24usize;
        let mut a = Matrix::<1, 1> { cols: m * m * m, ptr: vec![0], col: vec![], val: vec![] };
        for i in 0..m * m * m {
            let p = [i % m, i / m % m, i / m / m];
            a.col.push(i as u32); a.val.push([[6.0]]);
            for (c, s) in [(0, 1), (1, m), (2, m * m)] { if p[c] > 0 { a.col.push((i - s) as u32); a.val.push([[-1.0]]); }
                if p[c] + 1 < m { a.col.push((i + s) as u32); a.val.push([[-1.0]]); } }
            a.ptr.push(a.col.len());
        }
        let l = Ladder::<1, 1>::new(a.clone(), vec![[[1.0]]; m * m * m]);
        let want: Vec<[f64; 1]> = (0..m * m * m).map(|i| [((i * 31) % 17) as f64]).collect();
        let mut b = want.clone();
        a.mul(&want, &mut b);
        let mut x = vec![[0.0]; b.len()];
        let n = solve(&a, |r| l.solve(r), &b, &mut x, 1e-11, 100, &mut |_| true).unwrap();
        assert!(n < 25, "{n} rounds, {:?}", l.sizes());
        assert!(x.iter().zip(&want).all(|(a, b)| (a[0] - b[0]).abs() < 1e-7));
    }
}

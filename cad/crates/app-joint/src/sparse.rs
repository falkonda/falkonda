//! A symmetric system made of 6×6 blocks of which only few are there: one row of blocks for each loop of an assembly.
//!
//! Loops only have to do with those they share a joint with, so even hundreds of them are solved in little time as long as the empty
//! blocks are left out. The order in which they are worked off is chosen once, always the one with the fewest neighbours next.

pub type Block = [[f64; 6]; 6];
const EMPTY: Block = [[0.0; 6]; 6];

#[derive(Clone, Debug, Default)]
pub struct Sparse {
    /// When each row is worked off.
    place: Vec<u32>,
    /// The blocks on the diagonal, then those below it column by column, all in the order of work.
    blocks: Vec<Block>,
    /// Where each column begins in `rows`; the block of `rows[i]` is `blocks[n + i]`.
    start: Vec<u32>,
    rows: Vec<u32>,
    /// For each pair of blocks in a column, the block that both of them change.
    hits: Vec<u32>,
}

impl Sparse {
    /// `near` tells for each row which other rows it shares something with.
    pub fn new(mut near: Vec<Vec<u32>>) -> Self {
        let n = near.len();
        for (i, l) in near.iter_mut().enumerate() { l.retain(|&j| j as usize != i); l.sort_unstable(); l.dedup(); }
        let (mut place, mut order, mut below) = (vec![u32::MAX; n], vec![], vec![]);
        for at in 0..n {
            let Some(k) = (0..n).filter(|&i| place[i] == u32::MAX).min_by_key(|&i| near[i].len()) else { break };
            place[k] = at as u32;
            order.push(k);
            let its = std::mem::take(&mut near[k]);
            // those left behind now have to do with each other
            for &i in &its {
                let l = &mut near[i as usize];
                l.extend(its.iter().filter(|&&j| j != i));
                l.sort_unstable();
                l.dedup();
                l.retain(|&j| j as usize != k);
            }
            below.push(its);
        }
        let (mut start, mut rows) = (vec![0], vec![]);
        for its in below {
            let mut r: Vec<u32> = its.iter().map(|&i| place[i as usize]).collect();
            r.sort_unstable();
            rows.extend(r);
            start.push(rows.len() as u32);
        }
        let mut s = Self { place, blocks: vec![EMPTY; n + rows.len()], start, rows, hits: vec![] };
        for k in 0..n {
            let r = s.col(k);
            for a in r.clone() { for b in r.start..=a { s.hits.push(s.at(s.rows[a] as usize, s.rows[b] as usize)); } }
        }
        s
    }
    fn len(&self) -> usize { self.place.len() }
    fn col(&self, k: usize) -> std::ops::Range<usize> { self.start[k] as usize..self.start[k + 1] as usize }
    /// The block at a row and a column in the order of work, `i` not before `k`.
    fn at(&self, i: usize, k: usize) -> u32 {
        if i == k { return k as u32; }
        let r = self.col(k);
        let p = self.rows[r.clone()].binary_search(&(i as u32)).unwrap_or(0);
        (self.len() + r.start + p) as u32
    }
    /// Where the block of rows `i` and `j` is, and whether it is kept the other way round.
    pub fn find(&self, i: usize, j: usize) -> (u32, bool) {
        let (a, b) = (self.place[i] as usize, self.place[j] as usize);
        if a >= b { (self.at(a, b), false) } else { (self.at(b, a), true) }
    }
    pub fn clear(&mut self) { self.blocks.fill(EMPTY); }
    pub fn block(&mut self, at: u32) -> &mut Block { &mut self.blocks[at as usize] }
    /// Adds a number to the diagonal.
    pub fn lift(&mut self, by: f64) { let n = self.len(); for b in &mut self.blocks[..n] { for (i, r) in b.iter_mut().enumerate() { r[i] += by; } } }

    /// Splits it into a lower half and its mirror. `false` if it is not positive.
    pub fn factor(&mut self) -> bool { self.split(None).is_some() }
    /// The same for one whose rows may say things twice. Those that say nothing new are left out. Gives how many are left.
    pub fn factor_weak(&mut self, tiny: f64) -> usize { self.split(Some(tiny)).unwrap_or(0) }
    fn split(&mut self, weak: Option<f64>) -> Option<usize> {
        let (n, mut hit, mut rank) = (self.len(), 0, 0);
        let whole: Vec<[f64; 6]> = if weak.is_some() { self.blocks[..n].iter().map(|b| std::array::from_fn(|i| b[i][i])).collect() } else { vec![] };
        for k in 0..n {
            match weak { Some(tiny) => rank += halve_weak(&mut self.blocks[k], &whole[k], tiny), None => if !halve(&mut self.blocks[k]) { return None; } }
            let l = self.blocks[k];
            let r = self.col(k);
            for a in r.clone() { behind(&mut self.blocks[n + a], &l); }
            for a in r.clone() {
                let x = self.blocks[n + a];
                for b in r.start..=a {
                    let to = self.hits[hit] as usize;
                    hit += 1;
                    let y = self.blocks[n + b];
                    let to = &mut self.blocks[to];
                    for (to, x) in to.iter_mut().zip(&x) { for (to, y) in to.iter_mut().zip(&y) { *to -= x[0] * y[0] + x[1] * y[1] + x[2] * y[2] + x[3] * y[3] + x[4] * y[4] + x[5] * y[5]; } }
                }
            }
        }
        Some(rank)
    }

    /// Solves for one right side, given and returned by the rows as they are outside.
    pub fn solve(&self, b: &mut [[f64; 6]]) {
        let n = self.len();
        let mut x = vec![[0.0; 6]; n];
        for (i, p) in self.place.iter().enumerate() { x[*p as usize] = b[i]; }
        for k in 0..n {
            let l = &self.blocks[k];
            for i in 0..6 { let s: f64 = (0..i).map(|j| l[i][j] * x[k][j]).sum(); x[k][i] = (x[k][i] - s) / l[i][i]; }
            let v = x[k];
            for a in self.col(k) { let (m, to) = (&self.blocks[n + a], &mut x[self.rows[a] as usize]); for (to, m) in to.iter_mut().zip(m) { for (m, v) in m.iter().zip(&v) { *to -= m * v; } } }
        }
        for k in (0..n).rev() {
            let mut v = x[k];
            for a in self.col(k) { let (m, u) = (&self.blocks[n + a], &x[self.rows[a] as usize]); for (m, u) in m.iter().zip(u) { for (v, m) in v.iter_mut().zip(m) { *v -= m * u; } } }
            let l = &self.blocks[k];
            for i in (0..6).rev() { let s: f64 = (i + 1..6).map(|j| l[j][i] * v[j]).sum(); v[i] = (v[i] - s) / l[i][i]; }
            x[k] = v;
        }
        for (i, p) in self.place.iter().enumerate() { b[i] = x[*p as usize]; }
    }
}

/// The lower half of one block, times its mirror gives the block back.
fn halve(b: &mut Block) -> bool {
    for j in 0..6 {
        let d = b[j][j] - (0..j).map(|k| b[j][k] * b[j][k]).sum::<f64>();
        if !(d > 0.0 && d.is_finite()) { return false; }
        let d = d.sqrt();
        b[j][j] = d;
        for i in j + 1..6 { let s: f64 = (0..j).map(|k| b[i][k] * b[j][k]).sum(); b[i][j] = (b[i][j] - s) / d; }
    }
    true
}
/// The same, but a row with next to nothing left of `whole` gets a pivot so large that it counts for nothing. Gives how many count.
fn halve_weak(b: &mut Block, whole: &[f64; 6], tiny: f64) -> usize {
    let mut n = 0;
    for j in 0..6 {
        let d = b[j][j] - (0..j).map(|k| b[j][k] * b[j][k]).sum::<f64>();
        let d = if d > tiny * whole[j].max(1.0) { n += 1; d.sqrt() } else { 1e100 };
        b[j][j] = d;
        for i in j + 1..6 { let s: f64 = (0..j).map(|k| b[i][k] * b[j][k]).sum(); b[i][j] = (b[i][j] - s) / d; }
    }
    n
}
/// Divides a block below the diagonal by the half `l`.
fn behind(b: &mut Block, l: &Block) { for r in b { for j in 0..6 { let s: f64 = (0..j).map(|k| r[k] * l[j][k]).sum(); r[j] = (r[j] - s) / l[j][j]; } } }

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid of rows that only know their neighbours, against multiplying back.
    #[test]
    fn solves_a_grid() {
        let (w, n) = (7usize, 42usize);
        let near: Vec<Vec<u32>> = (0..n).map(|i| [(i % w > 0).then(|| i - 1), (i % w < w - 1).then(|| i + 1), i.checked_sub(w), (i + w < n).then(|| i + w)].into_iter().flatten().map(|i| i as u32).collect()).collect();
        let mut s = Sparse::new(near.clone());
        let mut x = 7u64;
        let mut rnd = || { x = x * 16807 % 2_147_483_647; x as f64 / 2_147_483_647.0 - 0.5 };
        for _ in 0..2 {
            s.clear();
            let mut full = vec![vec![0.0; n * 6]; n * 6];
            for i in 0..n {
                for &j in near[i].iter().filter(|&&j| (j as usize) < i) {
                    let j = j as usize;
                    let (at, other) = s.find(i, j);
                    for a in 0..6 { for b in 0..6 { let v = rnd(); if other { s.block(at)[b][a] = v } else { s.block(at)[a][b] = v } (full[i * 6 + a][j * 6 + b], full[j * 6 + b][i * 6 + a]) = (v, v); } }
                }
                let at = s.find(i, i).0;
                for a in 0..6 { s.block(at)[a][a] = 9.0; full[i * 6 + a][i * 6 + a] = 10.0; }
            }
            s.lift(1.0);
            assert!(s.factor());
            let b: Vec<[f64; 6]> = (0..n).map(|_| [(); 6].map(|()| rnd())).collect();
            let mut y = b.clone();
            s.solve(&mut y);
            for i in 0..n * 6 { let v: f64 = (0..n * 6).map(|j| full[i][j] * y[j / 6][j % 6]).sum(); assert!((v - b[i / 6][i % 6]).abs() < 1e-13); }
        }
        s.clear();
        s.lift(-1.0);
        assert!(!s.factor());
    }
}

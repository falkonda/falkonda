//! A symmetric table for very many numbers, of which each only has to do with few others: those it shares a loop with.
//!
//! It is the sum of small full tables, two for each such set, a soft and a firm one, and 1 on the diagonal. It is split front by front:
//! numbers that have to do with the fewest others go first, each time in one small full table with all the numbers they touch, and what
//! that leaves for the others is handed on. The order is found once. After that hundreds of loops take a few milliseconds.

use crate::dense::dot;
use std::ops::Range;

const NONE: u32 = u32::MAX;

/// Numbers that go together, and the later ones that they touch.
#[derive(Clone, Debug, Default)]
struct Front {
    /// Their places in the order of work.
    cols: Range<usize>,
    /// The places of the others, smallest first.
    rows: Vec<u32>,
    /// The front that goes on with what this one leaves, and which row there each of `rows` is.
    next: u32,
    into: Vec<u32>,
    /// Where its columns are kept: one row after the other, as wide as `cols`.
    at: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Many {
    /// For each number its place in the order of work.
    place: Vec<u32>,
    fronts: Vec<Front>,
    /// The sets, their tables (lower halves, row by row), and where each entry goes.
    sets: Vec<Vec<u32>>,
    pub soft: Vec<Vec<f64>>,
    pub firm: Vec<Vec<f64>>,
    goes: Vec<Vec<u32>>,
    own: Vec<f64>,
    cut: Vec<f64>,
    /// For each number its place among the free ones.
    slot: Vec<u32>,
    left: Vec<Vec<f64>>,
}

/// Where row `i` and column `j` of a lower half that is written row by row are, whichever is larger.
pub fn half(i: usize, j: usize) -> usize { let (i, j) = (i.max(j), i.min(j)); i * (i + 1) / 2 + j }

impl Many {
    /// `sets` are the numbers of each small table, none of them twice.
    pub fn new(n: usize, sets: Vec<Vec<u32>>) -> Self {
        // numbers that are in the same sets are one node
        let mut its: Vec<Vec<u32>> = vec![vec![]; n];
        for (s, l) in sets.iter().enumerate() { for &i in l { its[i as usize].push(s as u32); } }
        let mut order: Vec<u32> = (0..n as u32).collect();
        order.sort_by(|a, b| its[*a as usize].cmp(&its[*b as usize]));
        let (mut node, mut members): (Vec<u32>, Vec<Vec<u32>>) = (vec![0; n], vec![]);
        for (k, &i) in order.iter().enumerate() {
            if k == 0 || its[i as usize].is_empty() || its[i as usize] != its[order[k - 1] as usize] { members.push(vec![]); }
            node[i as usize] = members.len() as u32 - 1;
            if let Some(m) = members.last_mut() { m.push(i); }
        }
        let c = members.len();
        let mut near: Vec<Vec<u32>> = vec![vec![]; c];
        for l in &sets {
            let mut l: Vec<u32> = l.iter().map(|&i| node[i as usize]).collect();
            l.sort_unstable();
            l.dedup();
            for &a in &l { near[a as usize].extend(&l); }
        }
        for (a, l) in near.iter_mut().enumerate() { l.sort_unstable(); l.dedup(); l.retain(|&b| b as usize != a); }
        // always the one with the fewest neighbours next
        let wide: Vec<usize> = members.iter().map(Vec::len).collect();
        let weigh = |l: &[u32]| l.iter().map(|&b| wide[b as usize]).sum::<usize>();
        let mut deg: Vec<usize> = near.iter().map(|l| weigh(l)).collect();
        let (mut when, mut done, mut touch) = (vec![NONE; c], vec![], vec![vec![]; c]);
        while done.len() < c {
            let Some(k) = (0..c).filter(|&k| when[k] == NONE).min_by_key(|&k| deg[k]) else { break };
            when[k] = done.len() as u32;
            done.push(k);
            let l = std::mem::take(&mut near[k]);
            for &a in &l {
                let o = &mut near[a as usize];
                o.extend(l.iter().filter(|&&b| b != a));
                o.sort_unstable();
                o.dedup();
                o.retain(|&b| b as usize != k);
                deg[a as usize] = weigh(o);
            }
            touch[k] = l;
        }
        // one that touches exactly what the next one is and touches goes together with it
        let next = |k: usize| touch[k].iter().copied().min_by_key(|&a| when[a as usize]);
        let mut head: Vec<u32> = (0..c as u32).collect();
        for &k in done.iter().rev() { if let Some(p) = next(k) && touch[k].len() == touch[p as usize].len() + 1 { head[k] = head[p as usize]; } }
        let mut groups: Vec<Vec<usize>> = vec![vec![]; c];
        for &k in &done { groups[head[k] as usize].push(k); }
        let mut m = Self { place: vec![0; n], slot: vec![NONE; n], ..Self::default() };
        let mut at = 0;
        let mut of = vec![0u32; c];
        for &h in done.iter().filter(|&&h| head[h] as usize == h) {
            let from = at;
            for &k in &groups[h] { of[k] = m.fronts.len() as u32; for &i in &members[k] { m.place[i as usize] = at as u32; at += 1; } }
            // the last one of them touches only others
            m.fronts.push(Front { cols: from..at, rows: touch[h].clone(), ..Front::default() });
        }
        let mut size = 0;
        for f in 0..m.fronts.len() {
            let mut rows: Vec<u32> = m.fronts[f].rows.iter().flat_map(|&a| &members[a as usize]).map(|&i| m.place[i as usize]).collect();
            rows.sort_unstable();
            let next = m.fronts[f].rows.iter().map(|&a| of[a as usize]).min().unwrap_or(NONE);
            let front = &mut m.fronts[f];
            (front.rows, front.next, front.at) = (rows, next, size);
            size += (front.cols.len() + front.rows.len()) * front.cols.len();
        }
        for f in 0..m.fronts.len() {
            if m.fronts[f].next == NONE { continue; }
            let to = &m.fronts[m.fronts[f].next as usize];
            let into = m.fronts[f].rows.iter().map(|&p| to.row(p) as u32).collect();
            m.fronts[f].into = into;
        }
        let mut front_of = vec![0u32; n];
        for (f, x) in m.fronts.iter().enumerate() { front_of[x.cols.clone()].fill(f as u32); }
        for l in &sets {
            let mut goes = vec![0; l.len() * (l.len() + 1) / 2];
            for a in 0..l.len() { for b in 0..=a {
                let (p, q) = (m.place[l[a] as usize], m.place[l[b] as usize]);
                let (p, q) = (p.max(q), p.min(q));
                let f = &m.fronts[front_of[q as usize] as usize];
                goes[half(a, b)] = (f.at + f.row(p) * f.cols.len() + q as usize - f.cols.start) as u32;
            } }
            m.goes.push(goes);
        }
        m.soft = sets.iter().map(|l| vec![0.0; l.len() * (l.len() + 1) / 2]).collect();
        m.firm = m.soft.clone();
        (m.own, m.cut, m.left, m.sets) = (vec![0.0; size], vec![0.0; size], vec![vec![]; m.fronts.len()], sets);
        m
    }

    /// The soft tables times `s`, and how large the numbers were that were added up for that.
    pub fn bend(&self, s: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let (mut out, mut all) = (vec![0.0; s.len()], vec![0.0; s.len()]);
        for (l, t) in self.sets.iter().zip(&self.soft) {
            for (a, &i) in l.iter().enumerate() {
                let i = i as usize;
                for (&j, t) in l[..=a].iter().zip(&t[half(a, 0)..]) {
                    let j = j as usize;
                    (out[i], all[i]) = (out[i] + t * s[j], all[i] + (t * s[j]).abs());
                    if i != j { (out[j], all[j]) = (out[j] + t * s[i], all[j] + (t * s[i]).abs()); }
                }
            }
        }
        (out, all)
    }

    /// Splits the rows of the `free` numbers with only a `part` of what is soft and so much of what is `firm`. `false` if that is not
    /// positive.
    pub fn factor(&mut self, free: &[usize], part: f64, firm: f64) -> bool {
        self.slot.fill(NONE);
        for (a, &i) in free.iter().enumerate() { self.slot[i] = a as u32; }
        let mut open = vec![false; self.place.len()];
        for &i in free { open[self.place[i] as usize] = true; }
        self.own.fill(0.0);
        for ((goes, soft), hold) in self.goes.iter().zip(&self.soft).zip(&self.firm) { for ((&g, s), f) in goes.iter().zip(soft).zip(hold) { self.own[g as usize] += part * s + firm * f; } }
        let mut left = std::mem::take(&mut self.left);
        for l in &mut left { l.clear(); }
        let mut room: Vec<f64> = vec![];
        let mut ok = true;
        for (k, f) in self.fronts.iter().enumerate() {
            let (w, all) = (f.cols.len(), f.cols.len() + f.rows.len());
            // what earlier ones left is there already, or it is empty
            let mut m = std::mem::take(&mut left[k]);
            if m.is_empty() { m = std::mem::take(&mut room); m.clear(); m.resize(all * all, 0.0); }
            for i in 0..all {
                let p = f.place(i);
                for j in 0..w.min(i + 1) { if open[p] && open[f.cols.start + j] { m[i * all + j] += self.own[f.at + i * w + j]; } }
                if i < w { m[i * all + i] += 1.0; }
            }
            for j in 0..w {
                let row = &m[j * all..=j * all + j];
                let (whole, d) = (row[j], row[j] - dot(&row[..j], &row[..j]));
                if !(d > 1e-15 * whole.abs() && d.is_finite()) { ok = false; break; }
                let l = d.sqrt();
                m[j * all + j] = l;
                let (top, below) = m.split_at_mut((j + 1) * all);
                let top = &top[j * all..j * all + j];
                for r in below.chunks_exact_mut(all) { r[j] = (r[j] - dot(&r[..j], top)) / l; }
            }
            if !ok { left[k] = m; break; }
            for i in 0..all { let n = w.min(i + 1); self.cut[f.at + i * w..f.at + i * w + n].copy_from_slice(&m[i * all..i * all + n]); }
            if f.next != NONE {
                let to = &self.fronts[f.next as usize];
                let wide = to.cols.len() + to.rows.len();
                if left[f.next as usize].is_empty() { left[f.next as usize].resize(wide * wide, 0.0); }
                let t = &mut left[f.next as usize];
                for a in 0..f.rows.len() {
                    let (x, p) = (&m[(w + a) * all..(w + a + 1) * all], f.into[a] as usize * wide);
                    for b in 0..=a { t[p + f.into[b] as usize] += x[w + b] - dot(&x[..w], &m[(w + b) * all..(w + b) * all + w]); }
                }
            }
            room = m;
        }
        self.left = left;
        ok
    }
    /// How many numbers were free when it was split.
    pub fn free(&self) -> usize { self.slot.iter().filter(|s| **s != NONE).count() }
    /// The first half of solving. What it gives is in another order.
    pub fn forward(&self, x: &mut [f64]) { let y = self.down(x); for (x, y) in x.iter_mut().zip(self.of_free(&y)) { *x = y; } }
    fn of_free(&self, y: &[f64]) -> Vec<f64> {
        let mut x = vec![0.0; self.free()];
        for (s, p) in self.slot.iter().zip(&self.place) { if *s != NONE { x[*s as usize] = y[*p as usize]; } }
        x
    }
    fn down(&self, x: &[f64]) -> Vec<f64> {
        let mut y = vec![0.0; self.place.len()];
        for (s, p) in self.slot.iter().zip(&self.place) { if *s != NONE { y[*p as usize] = x[*s as usize]; } }
        for f in &self.fronts {
            let w = f.cols.len();
            let l = &self.cut[f.at..];
            for j in 0..w { let p = f.cols.start + j; y[p] = (y[p] - dot(&l[j * w..j * w + j], &y[f.cols.start..p])) / l[j * w + j]; }
            for (i, &r) in f.rows.iter().enumerate() { y[r as usize] -= dot(&l[(w + i) * w..(w + i + 1) * w], &y[f.cols.clone()]); }
        }
        y
    }
    /// Solves with what [`Many::factor`] left.
    pub fn solve(&self, x: &mut [f64]) {
        let mut y = self.down(x);
        for f in self.fronts.iter().rev() {
            let w = f.cols.len();
            let l = &self.cut[f.at..];
            for (i, &r) in f.rows.iter().enumerate() { let v = y[r as usize]; for (y, l) in y[f.cols.clone()].iter_mut().zip(&l[(w + i) * w..(w + i + 1) * w]) { *y -= l * v; } }
            for j in (0..w).rev() {
                let p = f.cols.start + j;
                y[p] /= l[j * w + j];
                let v = y[p];
                for (y, l) in y[f.cols.start..p].iter_mut().zip(&l[j * w..j * w + j]) { *y -= l * v; }
            }
        }
        for (x, y) in x.iter_mut().zip(self.of_free(&y)) { *x = y; }
    }
}

impl Front {
    /// Which row of its own table a place is.
    fn row(&self, p: u32) -> usize { if (p as usize) < self.cols.end { p as usize - self.cols.start } else { self.cols.len() + self.rows.binary_search(&p).unwrap_or(0) } }
    /// Which place a row of its own table is.
    fn place(&self, i: usize) -> usize { if i < self.cols.len() { self.cols.start + i } else { self.rows[i - self.cols.len()] as usize } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dense;

    /// A grid of small sets with one long one across it, against the whole table.
    #[test]
    fn as_good_as_the_whole_table() {
        let (w, h) = (7usize, 6usize);
        // each square of the grid ties the numbers on its four sides together, three on each side
        let side = |x: usize, y: usize, up: bool| (3 * (y * (2 * w + 1) + if up { w + x } else { x })) as u32;
        let n = 3 * (h * (2 * w + 1) + w);
        let mut sets: Vec<Vec<u32>> = vec![];
        for y in 0..h { for x in 0..w { sets.push([side(x, y, false), side(x, y + 1, false), side(x, y, true), side(x + 1, y, true)].iter().flat_map(|&s| s..s + 3).collect()); } }
        sets.push((0..n as u32).step_by(11).collect());
        let mut x = 11u64;
        let mut rnd = || { x = x * 16807 % 2_147_483_647; x as f64 / 2_147_483_647.0 - 0.5 };
        let mut m = Many::new(n, sets.clone());
        for round in 0..2 {
            let mut full = [vec![0.0; n * n], vec![0.0; n * n]];
            for ((l, soft), firm) in sets.iter().zip(&mut m.soft).zip(&mut m.firm) {
                for (t, full) in [soft, firm].into_iter().zip(&mut full) {
                    // something times itself
                    let k = l.len();
                    let b: Vec<f64> = (0..k * k).map(|_| rnd() * 3.0).collect();
                    for p in 0..k { for q in 0..=p { let v = dense::dot(&b[p * k..p * k + k], &b[q * k..q * k + k]); t[half(p, q)] = v; let (i, j) = (l[p] as usize, l[q] as usize); full[i * n + j] += v; if i != j { full[j * n + i] += v; } } }
                }
            }
            let s: Vec<f64> = (0..n).map(|_| rnd()).collect();
            for (i, v) in m.bend(&s).0.iter().enumerate() { assert!((v - dense::dot(&full[0][i * n..i * n + n], &s)).abs() < 1e-11); }
            let free: Vec<usize> = (0..n).filter(|i| round == 0 || i % 5 != 1).collect();
            let k = free.len();
            let mut cut: Vec<f64> = (0..k * k).map(|i| { let at = free[i / k] * n + free[i % k]; 0.4 * full[0][at] + 3.0 * full[1][at] + if i / k == i % k { 1.0 } else { 0.0 } }).collect();
            assert!(dense::factor(&mut cut, k).is_ok() && m.factor(&free, 0.4, 3.0));
            let b: Vec<f64> = (0..k).map(|_| rnd()).collect();
            let (mut p, mut q, mut r) = (b.clone(), b.clone(), b);
            dense::solve(&cut, k, &mut p);
            m.solve(&mut q);
            for (p, q) in p.iter().zip(&q) { assert!((p - q).abs() < 1e-10, "{p} {q}"); }
            // half way it is as long as with the other one, in whatever order
            let want = dense::dot(&r, &p);
            m.forward(&mut r);
            assert!((dense::dot(&r, &r) - want).abs() < 1e-10);
        }
        // numbers that nobody shares anything with
        let mut one = Many::new(4, vec![vec![2]]);
        one.soft[0][0] = 3.0;
        assert!(one.factor(&[0, 1, 2, 3], 1.0, 1.0));
        let mut x = vec![1.0, 2.0, 4.0, 5.0];
        one.solve(&mut x);
        assert_eq!(x, [1.0, 2.0, 1.0, 5.0]);
        // and one that bends the wrong way
        one.soft[0][0] = -3.0;
        assert!(!one.factor(&[0, 1, 2, 3], 1.0, 1.0) && one.factor(&[0, 1, 3], 1.0, 1.0) && one.factor(&[0, 1, 2, 3], 0.3, 1.0));
    }
}

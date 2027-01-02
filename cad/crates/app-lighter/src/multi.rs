//! Solves how a body of small boxes bends, on grids that get coarser and coarser.
//!
//! Only the finest grid knows how much material is in each box. Every coarser one gets the sum of what its finer boxes answer, so it knows
//! about bars and holes that it is too coarse to see.
#![allow(clippy::needless_range_loop)]
use crate::stiff::Matrix;
use rayon::prelude::*;
use std::ops::{AddAssign, Mul, Sub};

pub trait Real: Copy + Send + Sync + Default + AddAssign + Mul<Output = Self> + Sub<Output = Self> + 'static { fn of(v: f64) -> Self; fn up(self) -> f64; }
impl Real for f32 { fn of(v: f64) -> f32 { v as f32 } fn up(self) -> f64 { f64::from(self) } }
impl Real for f64 { fn of(v: f64) -> f64 { v } fn up(self) -> f64 { self } }

/// What holds a corner of a box: the box, which of its corners, and the stiffness in all directions.
#[derive(Clone, Copy, Debug)]
pub struct Tie { pub cell: u32, pub corner: u8, pub k: [[f64; 3]; 3] }

enum Kind { /** All boxes are alike, only more or less of them is there. */ Alike { wide: Box<Matrix>, there: Vec<f64> }, /** Each has a matrix of its own. */ Own(Vec<[f32; 576]>) }
/// Which boxes and corners of a grid there are. Only those are counted, line after line.
#[derive(Default)]
struct Map {
    n: [usize; 3],
    /// The boxes, by their place in the whole grid.
    cells: Vec<u32>,
    /// For each box where its four lower corners along the first direction are; the one after each is beside it.
    at: Vec<[u32; 4]>,
    /// Where the boxes and the corners of each line begin.
    rows: Vec<u32>, lines: Vec<u32>,
    /// The number of each corner and box of the whole grid, if it is there.
    corner: Vec<u32>, cell: Vec<u32>,
}
const NONE: u32 = u32::MAX;
const PAR: usize = 3000;
impl Map {
    fn new(n: [usize; 3], there: &[bool]) -> Map {
        let mut used = vec![false; count(n)];
        for e in (0..there.len()).filter(|e| there[*e]) { let c = place(n, e); for k in 0..8 { used[corner(n, c, k)] = true; } }
        let (mut m, mut k) = (Map { n, ..Default::default() }, 0u32);
        m.lines.push(0);
        for l in used.chunks(n[0] + 1) { for u in l { m.corner.push(if *u { k += 1; k - 1 } else { NONE }); } m.lines.push(k); }
        m.rows.push(0);
        for (r, l) in there.chunks(n[0]).enumerate() {
            for (i, u) in l.iter().enumerate() { m.cell.push(if *u { m.cells.len() as u32 } else { NONE }); if *u { let e = r * n[0] + i; m.cells.push(e as u32); m.at.push(std::array::from_fn(|q| m.corner[corner(n, place(n, e), q * 2)])); } }
            m.rows.push(m.cells.len() as u32);
        }
        m
    }
    fn corners(&self) -> usize { self.lines.last().map_or(0, |l| *l as usize) }
    fn eight(&self, i: usize) -> [usize; 8] { std::array::from_fn(|k| self.at[i][k / 2] as usize + (k & 1)) }
}
/// For each corner of the finer grid from which corners of the coarser one, and how much of each. The same the other way round.
#[derive(Default)]
struct Steps { from: Vec<u32>, of: Vec<(u32, f32)> }
impl Steps {
    fn new(rows: usize, mut l: Vec<(u32, u32, f32)>) -> Steps { l.sort_by_key(|q| (q.0, q.1)); let mut from = vec![0u32; rows + 1]; for q in &l { from[q.0 as usize + 1] += 1; } for i in 0..rows { from[i + 1] += from[i]; } Steps { from, of: l.into_iter().map(|q| (q.1, q.2)).collect() } }
    fn sum(&self, i: usize, x: &[f32]) -> f32 { self.of[self.from[i] as usize..self.from[i + 1] as usize].iter().map(|(p, w)| w * x[*p as usize]).sum() }
}
struct Level {
    map: Map,
    /// Down to the next one and back up, for each direction of each corner.
    down: Steps, up: Steps,
    /// Which directions the next one is coarser in.
    halves: [bool; 3],
    thin: Option<Thin>,
    kind: Kind,
    /// What stands on the diagonal at each corner, turned around.
    inv: Vec<[f32; 9]>,
    /// Stiffness that only one corner has.
    ties: Vec<(u32, [[f64; 3]; 3])>,
    /// The largest answer of the grid to a movement, against its diagonal.
    top: f64,
    wave: Vec<f32>,
}
pub struct Multi { levels: Vec<Level>, floor: Floor, soft: Matrix, ties: Vec<Tie>, pub rounds: usize, /** Of all solves together. */ pub total: usize }
/// The coarsest grid, solved straight away.
#[derive(Default)]
struct Floor { of: Vec<u32>, l: Vec<f64> }

fn corner(n: [usize; 3], cell: [usize; 3], k: usize) -> usize { (cell[0] + (k & 1)) + (n[0] + 1) * ((cell[1] + (k >> 1 & 1)) + (n[1] + 1) * (cell[2] + (k >> 2))) }
fn count(n: [usize; 3]) -> usize { (n[0] + 1) * (n[1] + 1) * (n[2] + 1) }
fn place(n: [usize; 3], e: usize) -> [usize; 3] { [e % n[0], e / n[0] % n[1], e / n[0] / n[1]] }

/// The grids for `n` boxes of the size `h`, finest first, until few enough corners are left.
fn ladder(n: [usize; 3], h: [f64; 3]) -> Vec<([usize; 3], [bool; 3], Option<Thin>)> {
    let (mut n, mut h, mut out) = (n, h, vec![]);
    loop {
        if count(n) * 3 <= 500 { out.push((n, [false; 3], None)); return out; }
        // the short sides first, so that the boxes become cubes
        let can: [bool; 3] = std::array::from_fn(|c| n[c].is_multiple_of(2) && n[c] > 1);
        let least = (0..3).filter(|c| can[*c]).map(|c| h[c]).fold(f64::MAX, f64::min);
        let halves: [bool; 3] = std::array::from_fn(|c| can[c] && h[c] < 1.5 * least);
        out.push((n, halves, thin(n, h, halves)));
        if !halves.contains(&true) { return out; }
        for c in 0..3 { if halves[c] { n[c] /= 2; h[c] *= 2.0; } }
    }
}
/// The next number of boxes that can be halved often enough.
pub fn even(n: usize) -> usize { let mut k = 1; while n.div_ceil(k) > 6 { k *= 2; } n.div_ceil(k) * k }

/// For each direction of each corner of a fine box: which directions of which corners of its coarse box it follows, and how much.
type Follows = Vec<Vec<(usize, f64)>>;
/// A plate of one layer bends without being sheared. So where its middle goes between two coarse corners depends on how much the plate
/// is tilted at both, not only on where they are: `tilts` says for each direction how much, 0 where nothing is halved or nothing is thin.
#[derive(Clone, Copy, Debug)]
struct Thin { axis: usize, tilts: [f64; 3] }
fn thin(n: [usize; 3], h: [f64; 3], halves: [bool; 3]) -> Option<Thin> {
    let axis = (0..3).find(|a| n[*a] == 1)?;
    Some(Thin { axis, tilts: std::array::from_fn(|c| if halves[c] { 2.0 * h[c] / 8.0 / h[axis] } else { 0.0 }) })
}
fn follows(halves: [bool; 3], child: usize, thin: Option<Thin>) -> Follows {
    // along one direction: the share of the coarse corner on this side
    let one = |f: usize, c: usize, a: usize| -> f64 { let (f, c) = ((f >> a & 1) as f64, c >> a & 1); let at = if halves[a] { ((child >> a & 1) as f64 + f) / 2.0 } else { f }; if c == 1 { at } else { 1.0 - at } };
    (0..24).map(|i| {
        let (f, d) = (i / 3, i % 3);
        let mut l: Vec<(usize, f64)> = (0..8).map(|c| (c * 3 + d, (0..3).map(|a| one(f, c, a)).product())).filter(|q: &(usize, f64)| q.1 != 0.0).collect();
        if let Some(t) = thin && t.axis == d { for a in (0..3).filter(|a| t.tilts[*a] != 0.0) {
            // in the middle between two coarse corners
            if (child >> a & 1) + (f >> a & 1) != 1 { continue; }
            let o = 3 - a - t.axis;
            for c in 0..8 { let w = one(f, c, o); if w == 0.0 { continue; } let side = if c >> a & 1 == 0 { -1.0 } else { 1.0 }; let top = if c >> t.axis & 1 == 1 { 1.0 } else { -1.0 }; l.push((c * 3 + a, w * t.tilts[a] * side * top)); }
        } }
        l
    }).collect()
}
/// A fine matrix as its coarse box sees it.
fn seen(k: impl Fn(usize, usize) -> f64, s: &Follows, out: &mut [f64; 576]) {
    let mut half = [[0.0; 24]; 24];
    for i in 0..24 { for j in 0..24 { let v = k(i, j); if v != 0.0 { for (c, w) in &s[j] { half[i][*c] += v * w; } } } }
    for i in 0..24 { for (c, w) in &s[i] { for j in 0..24 { out[c * 24 + j] += half[i][j] * w; } } }
}

/// How two grids follow each other.
fn between(fine: &Map, halves: [bool; 3], thin: Option<Thin>, coarse: &Map) -> (Steps, Steps) {
    let (nf, nc) = (fine.n, coarse.n);
    let from = |c: usize, i: usize| -> [(usize, f32); 2] { if !halves[c] { [(i, 1.0), (i, 0.0)] } else if i.is_multiple_of(2) { [(i / 2, 1.0), (i / 2, 0.0)] } else { [(i / 2, 0.5), (i / 2 + 1, 0.5)] } };
    let to = |c: [usize; 3]| coarse.corner[c[0] + (nc[0] + 1) * (c[1] + (nc[1] + 1) * c[2])];
    let mut l: Vec<(u32, u32, f32)> = vec![];
    for (i, p) in fine.corner.iter().enumerate().filter(|c| *c.1 != NONE) {
        let at = [i % (nf[0] + 1), i / (nf[0] + 1) % (nf[1] + 1), i / (nf[0] + 1) / (nf[1] + 1)];
        let mut put = |c: [usize; 3], d: usize, e: usize, w: f32| { let q = to(c); if q != NONE { l.push((p * 3 + d as u32, q * 3 + e as u32, w)); } };
        for (cz, wz) in from(2, at[2]) { for (cy, wy) in from(1, at[1]) { for (cx, wx) in from(0, at[0]) { let w = wx * wy * wz; if w != 0.0 { for d in 0..3 { put([cx, cy, cz], d, d, w); } } } } }
        // what the tilt of a thin plate does to the places between
        if let Some(t) = thin { for a in (0..3).filter(|a| t.tilts[*a] != 0.0 && !at[*a].is_multiple_of(2)) {
            let o = 3 - a - t.axis;
            for (co, w) in from(o, at[o]) { if w == 0.0 { continue; } for side in 0..2 { for top in 0..2 { let mut c = [0; 3]; (c[a], c[o], c[t.axis]) = (at[a] / 2 + side, co, top); put(c, t.axis, a, w * if side == top { 1.0 } else { -1.0 } * t.tilts[a] as f32); } } }
        } }
    }
    let back = l.iter().map(|q| (q.1, q.0, q.2)).collect();
    (Steps::new(coarse.corners() * 3, back), Steps::new(fine.corners() * 3, l))
}

fn turned(m: [[f64; 3]; 3]) -> [f32; 9] {
    let c = |a: usize, b: usize| { let (i, j, k, l) = ((a + 1) % 3, (a + 2) % 3, (b + 1) % 3, (b + 2) % 3); m[i][k] * m[j][l] - m[i][l] * m[j][k] };
    let det = (0..3).map(|j| m[0][j] * c(0, j)).sum::<f64>();
    let size = m[0][0].abs().max(m[1][1].abs()).max(m[2][2].abs());
    if size <= 0.0 || det.abs() < 1e-12 * size.powi(3) { return [0.0; 9]; }
    std::array::from_fn(|k| (c(k % 3, k / 3) / det) as f32)
}

/// Six rows of a matrix times a movement.
#[inline(always)]
fn six<T: Real>(k: &[[T; 24]; 6], u: &[T; 24], scale: T, out: &mut [T; 6]) {
    // column by column, so that all six are worked out side by side
    for r in 0..6 { let mut a = [T::default(); 8]; for g in 0..3 { for v in 0..8 { a[v] += k[r][g * 8 + v] * u[g * 8 + v]; } } let mut s = T::default(); for v in a { s += v; } out[r] += scale * s; }
}
/// One piece for each line of corners.
fn cut<'a, T>(mut x: &'a mut [T], lines: &[u32]) -> Vec<&'a mut [T]> { lines.windows(2).map(|w| { let (a, b) = std::mem::take(&mut x).split_at_mut((w[1] - w[0]) as usize * 3); x = b; a }).collect() }

impl Level {
    /// `out = b - A x`, or `A x` without `b`.
    fn rest<T: Real>(&self, x: &[T], b: Option<&[T]>, out: &mut [T]) {
        let (n, m) = (self.map.n, &self.map);
        let k: Box<[[T; 24]; 24]> = match &self.kind { Kind::Alike { wide, .. } => Box::new(std::array::from_fn(|i| std::array::from_fn(|j| T::of(wide[i][j])))), Kind::Own(_) => Box::new([[T::default(); 24]; 24]) };
        let sign = T::of(if b.is_some() { -1.0 } else { 1.0 });
        let run = |(row, out): (usize, &mut [T])| {
            let (j, l) = (row % (n[1] + 1), row / (n[1] + 1));
            let begin = m.lines[row] as usize * 3;
            if let Some(b) = b { out.copy_from_slice(&b[begin..begin + out.len()]); } else { out.fill(T::default()); }
            for (dy, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                // the boxes of which this line is the side at dy, dz
                if j < dy || l < dz || j - dy >= n[1] || l - dz >= n[2] { continue; }
                let r = (j - dy) + n[1] * (l - dz);
                let first = (dy * 2 + dz * 4) * 3;
                for e in m.rows[r] as usize..m.rows[r + 1] as usize {
                    let mut u = [T::default(); 24];
                    for q in 0..4 { let s = m.at[e][q] as usize * 3; u[q * 6..q * 6 + 6].copy_from_slice(&x[s..s + 6]); }
                    let to = m.at[e][dy + 2 * dz] as usize * 3 - begin;
                    let out: &mut [T; 6] = (&mut out[to..to + 6]).try_into().unwrap_or_else(|_| unreachable!());
                    match &self.kind {
                        Kind::Alike { there, .. } => { let k: &[[T; 24]; 6] = k[first..first + 6].try_into().unwrap_or_else(|_| unreachable!()); six(k, &u, sign * T::of(there[e]), out); }
                        Kind::Own(l) => { let k: &[[f32; 24]; 6] = l[e].as_chunks::<24>().0[first..first + 6].try_into().unwrap_or_else(|_| unreachable!()); six(&std::array::from_fn(|r| std::array::from_fn(|c| T::of(f64::from(k[r][c])))), &u, sign, out); }
                    }
                }
            }
        };
        if x.len() > PAR { cut(out, &m.lines).into_par_iter().enumerate().with_min_len(8).for_each(run); } else { cut(out, &m.lines).into_iter().enumerate().for_each(run); }
        let sign = if b.is_some() { -1.0 } else { 1.0 };
        for (p, k) in &self.ties { let p = *p as usize * 3; for c in 0..3 { out[p + c] += T::of(sign * (0..3).map(|d| k[c][d] * x[p + d].up()).sum::<f64>()); } }
    }
    fn diagonal(&mut self) {
        let mut d = vec![[[0.0f64; 3]; 3]; self.map.corners()];
        for e in 0..self.map.cells.len() { let c = self.map.eight(e); for k in 0..8 {
            let o = &mut d[c[k]];
            match &self.kind { Kind::Alike { wide, there, .. } => if there[e] != 0.0 { for a in 0..3 { for b in 0..3 { o[a][b] += there[e] * wide[k * 3 + a][k * 3 + b]; } } }, Kind::Own(l) => for a in 0..3 { for b in 0..3 { o[a][b] += f64::from(l[e][(k * 3 + a) * 24 + k * 3 + b]); } } }
        } }
        for (p, k) in &self.ties { for a in 0..3 { for b in 0..3 { d[*p as usize][a][b] += k[a][b]; } } }
        self.inv = d.into_par_iter().map(turned).collect();
    }
    fn over(&self, r: &[f32], out: &mut [f32]) { for ((o, r), m) in out.chunks_exact_mut(3).zip(r.chunks_exact(3)).zip(&self.inv) { for c in 0..3 { o[c] = m[c * 3] * r[0] + m[c * 3 + 1] * r[1] + m[c * 3 + 2] * r[2]; } } }
    /// Looks for the largest answer, going on from where it ended last time.
    fn measure(&mut self) {
        let len = self.map.corners() * 3;
        let first = self.wave.len() != len;
        if first { let mut s = 1u32; self.wave = (0..len).map(|_| { s = s.wrapping_mul(1664525).wrapping_add(1013904223); (s >> 16) as f32 / 65536.0 - 0.5 }).collect(); }
        let mut wave = std::mem::take(&mut self.wave);
        let mut t = vec![0.0f32; len];
        for _ in 0..if first { 12 } else { 3 } {
            self.rest(&wave, None, &mut t);
            self.over(&t, &mut wave);
            let l = wave.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>().sqrt();
            if !(l > 0.0) { break; }
            // it began one long
            self.top = l;
            let k = (1.0 / l) as f32;
            wave.iter_mut().for_each(|v| *v *= k);
        }
        self.wave = wave;
    }
    /// Evens out what is rough: a polynomial in the matrix that is small for all answers from an eighth of the largest on.
    fn smooth(&self, b: &[f32], x: &mut [f32], zero: bool) {
        let (hi, lo) = (self.top * 1.15, self.top / 7.0);
        let (mid, half) = ((hi + lo) / 2.0, (hi - lo) / 2.0);
        let mut r = vec![0.0f32; b.len()];
        let mut z = vec![0.0f32; b.len()];
        let mut p = vec![0.0f32; b.len()];
        let mut alpha = 0.0;
        for i in 0..3 {
            if i == 0 && zero { r.copy_from_slice(b); } else { self.rest(x, Some(b), &mut r); }
            self.over(&r, &mut z);
            let beta = match i { 0 => 0.0, 1 => 0.5 * (half * alpha) * (half * alpha), _ => (half * alpha / 2.0) * (half * alpha / 2.0) };
            alpha = if i == 0 { 1.0 / mid } else { 1.0 / (mid - beta / alpha) };
            let (a, q) = (alpha as f32, beta as f32);
            for ((p, z), x) in p.iter_mut().zip(&z).zip(x.iter_mut()) { *p = z + q * *p; *x += a * *p; }
        }
    }
}

impl Multi {
    /// `there` says how stiff each box is, 0 where there is none.
    pub fn new(n: [usize; 3], h: [f64; 3], k: &Matrix, ties: Vec<Tie>, there: &[bool]) -> Multi {
        let (mut there, mut levels): (Vec<bool>, Vec<Level>) = (there.to_vec(), vec![]);
        for (i, (n, halves, thin)) in ladder(n, h).into_iter().enumerate() {
            let map = Map::new(n, &there);
            let kind = if i == 0 { Kind::Alike { wide: Box::new(*k), there: vec![0.0; map.cells.len()] } } else { Kind::Own(vec![[0.0; 576]; map.cells.len()]) };
            let next: [usize; 3] = std::array::from_fn(|c| if halves[c] { n[c] / 2 } else { n[c] });
            there = vec![false; next[0] * next[1] * next[2]];
            for e in &map.cells { let c = place(n, *e as usize); let q: [usize; 3] = std::array::from_fn(|k| if halves[k] { c[k] / 2 } else { c[k] }); there[q[0] + next[0] * (q[1] + next[1] * q[2])] = true; }
            if let Some(l) = levels.last_mut() { let l: &mut Level = l; (l.down, l.up) = between(&l.map, l.halves, l.thin, &map); }
            levels.push(Level { map, halves, thin, kind, inv: vec![], ties: vec![], top: 1.0, wave: vec![], down: Steps::default(), up: Steps::default() });
        }
        let mut m = Multi { levels, floor: Floor::default(), soft: *k, ties, rounds: 0, total: 0 };
        let mut own: std::collections::BTreeMap<u32, [[f64; 3]; 3]> = Default::default();
        for t in &m.ties { let o = own.entry(m.levels[0].map.corner[corner(n, place(n, t.cell as usize), t.corner as usize)]).or_default(); for a in 0..3 { for b in 0..3 { o[a][b] += t.k[a][b]; } } }
        m.levels[0].ties = own.into_iter().filter(|t| t.0 != NONE).collect();
        m
    }
    pub fn corners(&self) -> usize { count(self.levels[0].map.n) }
    pub fn set(&mut self, stiff: &[f64]) {
        let first = &mut self.levels[0];
        if let Kind::Alike { there, .. } = &mut first.kind { for (t, e) in there.iter_mut().zip(&first.map.cells) { *t = stiff[*e as usize]; } }
        self.levels[0].diagonal();
        self.levels[0].measure();
        for i in 1..self.levels.len() {
            let (a, b) = self.levels.split_at_mut(i);
            let (fine, coarse) = (&a[i - 1], &mut b[0]);
            let s: Vec<Follows> = (0..8).map(|c| follows(fine.halves, c, fine.thin)).collect();
            let sets: Vec<[f64; 576]> = if let Kind::Alike { .. } = fine.kind { s.iter().map(|s| { let mut o = [0.0; 576]; seen(|i, j| self.soft[i][j], s, &mut o); o }).collect() } else { vec![] };
            let (nf, nc, halves) = (fine.map.n, coarse.map.n, fine.halves);
            // ties by the box of the coarse grid they are in; only those of the finest one are left alone
            let mut tied: std::collections::HashMap<usize, Vec<(usize, &Tie)>> = Default::default();
            if i == 1 { for t in &self.ties { let c = place(nf, t.cell as usize); let q: [usize; 3] = std::array::from_fn(|k| if halves[k] { c[k] / 2 } else { c[k] }); let child = (0..3).map(|k| if halves[k] { (c[k] & 1) << k } else { 0 }).sum(); tied.entry(q[0] + nc[0] * (q[1] + nc[1] * q[2])).or_default().push((child, t)); } }
            let Kind::Own(list) = &mut coarse.kind else { continue };
            list.par_iter_mut().enumerate().for_each(|(e, out)| {
                let e = coarse.map.cells[e] as usize;
                let c = place(nc, e);
                let mut sum = [0.0f64; 576];
                for child in 0..8usize {
                    if (0..3).any(|k| child >> k & 1 == 1 && !halves[k]) { continue; }
                    let q: [usize; 3] = std::array::from_fn(|k| if halves[k] { c[k] * 2 + (child >> k & 1) } else { c[k] });
                    let f = fine.map.cell[q[0] + nf[0] * (q[1] + nf[1] * q[2])];
                    if f == NONE { continue; }
                    let f = f as usize;
                    match &fine.kind {
                        Kind::Alike { there, .. } => if there[f] != 0.0 { for (o, v) in sum.iter_mut().zip(&sets[child]) { *o += there[f] * v; } },
                        Kind::Own(l) => { let m = &l[f]; if m[0] != 0.0 { seen(|i, j| f64::from(m[i * 24 + j]), &s[child], &mut sum); } }
                    }
                }
                for (child, t) in tied.get(&e).into_iter().flatten() { let at = t.corner as usize; seen(|i, j| if i / 3 == at && j / 3 == at { t.k[i % 3][j % 3] } else { 0.0 }, &s[*child], &mut sum); }
                for (o, v) in out.iter_mut().zip(sum) { *o = v as f32; }
            });
            coarse.diagonal();
            coarse.measure();
        }
        self.floor = self.bottom();
    }
    /// The coarsest grid as one matrix, split so that it can be solved at once.
    fn bottom(&self) -> Floor {
        let Some(l) = self.levels.last() else { return Floor::default() };
        let all = l.map.corners() * 3;
        let mut m = vec![0.0f64; all * all];
        for e in 0..l.map.cells.len() {
            let at = l.map.eight(e);
            for i in 0..24 { for j in 0..24 { m[(at[i / 3] * 3 + i % 3) * all + at[j / 3] * 3 + j % 3] += match &l.kind { Kind::Alike { wide, there, .. } => there[e] * wide[i][j], Kind::Own(k) => f64::from(k[e][i * 24 + j]) }; } }
        }
        for (p, k) in &l.ties { let p = *p as usize * 3; for a in 0..3 { for b in 0..3 { m[(p + a) * all + p + b] += k[a][b]; } } }
        let of: Vec<u32> = (0..all as u32).filter(|i| m[*i as usize * all + *i as usize] > 0.0).collect();
        let n = of.len();
        let mut a = vec![0.0; n * n];
        for i in 0..n { for j in 0..=i { a[i * n + j] = m[of[i] as usize * all + of[j] as usize]; } a[i * n + i] *= 1.0 + 1e-6; }
        for i in 0..n {
            let (done, rest) = a.split_at_mut(i * n);
            let row = &mut rest[..n];
            for j in 0..i { let q = &done[j * n..j * n + j + 1]; let s: f64 = row[..j].iter().zip(&q[..j]).map(|(a, b)| a * b).sum(); row[j] = (row[j] - s) / q[j]; }
            let s: f64 = row[..i].iter().map(|v| v * v).sum();
            row[i] = (row[i] - s).max(1e-30 + row[i] * 1e-12).sqrt();
        }
        Floor { of, l: a }
    }
    fn cycle(&self, i: usize, b: &[f32], x: &mut [f32]) {
        let l = &self.levels[i];
        if i + 1 == self.levels.len() {
            let (f, n) = (&self.floor, self.floor.of.len());
            let mut y: Vec<f64> = f.of.iter().map(|p| f64::from(b[*p as usize])).collect();
            for r in 0..n { let s: f64 = (0..r).map(|c| f.l[r * n + c] * y[c]).sum(); y[r] = (y[r] - s) / f.l[r * n + r]; }
            for r in (0..n).rev() { y[r] /= f.l[r * n + r]; let v = y[r]; for c in 0..r { y[c] -= f.l[r * n + c] * v; } }
            x.fill(0.0);
            for (p, v) in f.of.iter().zip(y) { x[*p as usize] = v as f32; }
            return;
        }
        x.fill(0.0);
        l.smooth(b, x, true);
        let mut r = vec![0.0f32; b.len()];
        l.rest(x, Some(b), &mut r);
        let len = self.levels[i + 1].map.corners() * 3;
        let mut bc = vec![0.0f32; len];
        if len > 3000 { bc.par_iter_mut().enumerate().with_min_len(2000).for_each(|(i, v)| *v = l.down.sum(i, &r)); } else { for (i, v) in bc.iter_mut().enumerate() { *v = l.down.sum(i, &r); } }
        let mut xc = vec![0.0f32; len];
        self.cycle(i + 1, &bc, &mut xc);
        let add = |(i, v): (usize, &mut f32)| if l.inv[i / 3] != [0.0; 9] { *v += l.up.sum(i, &xc); };
        if x.len() > 6000 { x.par_iter_mut().enumerate().with_min_len(2000).for_each(add); } else { x.iter_mut().enumerate().for_each(add); }
        l.smooth(b, x, false);
    }
    /// Improves `x` until what is left is smaller than `eps` of the load. `false` if it did not get there.
    pub fn solve(&mut self, b: &[f64], x: &mut [f64], eps: f64, most: usize) -> bool {
        // only the corners that are there
        let l: Vec<usize> = self.levels[0].map.corner.iter().enumerate().filter(|c| *c.1 != NONE).map(|c| c.0).collect();
        let few = |x: &[f64]| -> Vec<f64> { l.iter().flat_map(|p| [x[p * 3], x[p * 3 + 1], x[p * 3 + 2]]).collect() };
        let (b, mut y) = (few(b), few(x));
        let ok = self.closer(&b, &mut y, eps, most);
        x.fill(0.0);
        for (p, v) in l.iter().zip(y.as_chunks::<3>().0) { x[p * 3..p * 3 + 3].copy_from_slice(v); }
        ok
    }
    fn closer(&mut self, b: &[f64], x: &mut [f64], eps: f64, most: usize) -> bool {
        let dot = |a: &[f64], b: &[f64]| -> f64 { a.iter().zip(b).map(|(a, b)| a * b).sum() };
        let l = &self.levels[0];
        let size = dot(b, b).sqrt();
        if size == 0.0 { x.fill(0.0); return true; }
        let mut r = vec![0.0; b.len()];
        l.rest(x, Some(b), &mut r);
        if dot(&r, &r) > size * size { x.fill(0.0); r.copy_from_slice(b); }
        let (mut z, mut p, mut q, mut was) = (vec![0.0f32; b.len()], vec![0.0; b.len()], vec![0.0; b.len()], vec![0.0; b.len()]);
        let mut old = 0.0;
        for i in 0..most {
            let left = dot(&r, &r).sqrt();
            if left <= eps * size { self.rounds = i; self.total += i; return true; }
            let small: Vec<f32> = r.iter().map(|v| (*v / left) as f32).collect();
            self.cycle(0, &small, &mut z);
            let z: Vec<f64> = z.iter().map(|v| f64::from(*v) * left).collect();
            let rz = dot(&r, &z);
            let beta = if i == 0 { 0.0 } else { ((rz - dot(&was, &z)) / old).max(0.0) };
            old = rz;
            for (p, z) in p.iter_mut().zip(&z) { *p = z + beta * *p; }
            l.rest(&p, None, &mut q);
            let a = rz / dot(&p, &q);
            if !a.is_finite() { break; }
            was.copy_from_slice(&r);
            for i in 0..x.len() { x[i] += a * p[i]; r[i] -= a * q[i]; }
        }
        self.rounds = most;
        self.total += most;
        false
    }
    /// What each box stores if it were all there: the energy, twice.
    pub fn energy(&self, x: &[f64]) -> Vec<f64> {
        let (n, map) = (self.levels[0].map.n, &self.levels[0].map);
        (0..n[0] * n[1] * n[2]).into_par_iter().with_min_len(512).map(|e| {
            if map.cell[e] == NONE { return 0.0; }
            let c = place(n, e);
            let mut u = [0.0; 24];
            for k in 0..8 { let p = corner(n, c, k) * 3; u[k * 3..k * 3 + 3].copy_from_slice(&x[p..p + 3]); }
            (0..24).map(|i| u[i] * (0..24).map(|j| self.soft[i][j] * u[j]).sum::<f64>()).sum()
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stiff::matrix;
    fn beam(n: [usize; 3], h: [f64; 3], stiff: impl Fn([usize; 3]) -> f64) -> (f64, usize, bool, f64) {
        let cells = n[0] * n[1] * n[2];
        let k = 1e3 * h[1] * h[2] / h[0];
        let ties = (0..cells).filter(|e| place(n, *e)[0] == 0).flat_map(|e| [0u8, 2, 4, 6].map(|c| Tie { cell: e as u32, corner: c, k: [[k, 0.0, 0.0], [0.0, k, 0.0], [0.0, 0.0, k]] })).collect();
        let mut m = Multi::new(n, h, &matrix(h, 0.3, true), ties, &vec![true; cells]);
        let mut b = vec![0.0; m.corners() * 3];
        let ends = (n[1] + 1) * (n[2] + 1);
        for e in 0..count(n) { if e % (n[0] + 1) == n[0] { b[e * 3 + 2] = 1.0 / ends as f64; } }
        let mut x = vec![0.0; b.len()];
        let t = std::time::Instant::now();
        m.set(&(0..cells).map(|e| stiff(place(n, e))).collect::<Vec<_>>());
        let ok = m.solve(&b, &mut x, 1e-7, 300);
        (b.iter().zip(&x).map(|(a, b)| a * b).sum(), m.rounds, ok, t.elapsed().as_secs_f64())
    }
    #[test]
    fn a_shelf_bends_as_it_should() {
        for (n, h) in [([128, 64, 1], [1.0, 1.0, 1.0]), ([32, 8, 8], [2.0, 2.0, 2.0]), ([32, 16, 1], [2.0, 2.0, 8.0]), ([64, 32, 1], [1.0, 1.0, 1.0]), ([64, 32, 2], [1.0, 1.0, 1.0])] {
            let l: [f64; 3] = std::array::from_fn(|c| n[c] as f64 * h[c]);
            let want = l[0].powi(3) / (3.0 * l[1] * l[2].powi(3) / 12.0);
            let (got, rounds, ok, s) = beam(n, h, |_| 1.0);
            println!("{n:?}: {got:.4e} against {want:.4e}, {:+.1} %, {rounds} rounds, {s:.2} s", (got / want - 1.0) * 100.0);
            assert!(ok && (got / want - 1.0).abs() < 0.06);
        }
    }
    /// Bars that are a million times stiffer than what lies between them.
    #[test]
    fn hard_and_soft() {
        for n in [[32, 16, 16], [128, 64, 1], [64, 32, 4]] {
            let (got, rounds, ok, s) = beam(n, [1.0; 3], |c| if c[0] / 4 % 4 == 0 || c[1] / 4 % 2 == 0 && c[2] / 4 % 2 == 0 { 1.0 } else { 1e-6 });
            println!("{n:?}: {got:.4e}, {rounds} rounds, {s:.2} s");
            assert!(ok);
        }
    }
}

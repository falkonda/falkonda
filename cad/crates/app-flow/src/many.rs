//! Sums over all cells, side by side: levels of coarser and coarser grids that together solve what pressure and conduction need.
use crate::grid::{EDGE, Grid};
use rayon::prelude::*;

pub fn dot(a: &[f32], b: &[f32]) -> f64 {
    a.par_chunks(4096).zip(b.par_chunks(4096)).map(|(a, b)| {
        let mut s = [0f64; 8];
        let (x, y) = (a.chunks_exact(8), b.chunks_exact(8));
        let rest: f64 = x.remainder().iter().zip(y.remainder()).map(|(a, b)| *a as f64 * *b as f64).sum();
        for (a, b) in x.zip(y) { for k in 0..8 { s[k] += (a[k] * b[k]) as f64; } }
        s.iter().sum::<f64>() + rest
    }).sum()
}
/// y = a x + b y
pub fn mix(a: f32, x: &[f32], b: f32, y: &mut [f32]) { y.par_chunks_mut(8192).zip(x.par_chunks(8192)).for_each(|(y, x)| for (y, x) in y.iter_mut().zip(x) { *y = a * x + b * *y; }); }

/// One grid of the pile. Links are numbers between a cell and the one before it in each direction.
struct Level { n: [usize; 3], step: [usize; 3], link: [Vec<f32>; 3], /** One over the sum of all links of a cell and what holds it. */ inv: Vec<f32>, /** Which cell of the next grid each cell goes into, for each direction. */ map: [Vec<u32>; 3], x: Vec<f32>, b: Vec<f32>, r: Vec<f32>, d: Vec<f32> }

/// Solves sums where each cell is tied to its neighbours and some to a fixed value: `Σ link (x - neighbour) + hold x = b`.
pub struct Many { level: Vec<Level>, small: Vec<f64>, /** No cell is held: only differences count. */ pub loose: bool, live: Vec<u32>, p: Vec<f32>, q: Vec<f32>, z: Vec<f32>, r: Vec<f32> }

const TOP: f32 = 1.0; // cells outside at each end on the levels: one is enough
impl Level {
    fn new(n: [usize; 3], step: [usize; 3], all: usize, link: [Vec<f32>; 3], hold: &[f32]) -> Self {
        let _ = TOP;
        let mut l = Self { n, step, link, inv: vec![0.0; all], map: [vec![], vec![], vec![]], x: vec![0.0; all], b: vec![0.0; all], r: vec![0.0; all], d: vec![0.0; all] };
        for i in 0..all - step[2] { let s: f32 = hold[i] + (0..3).map(|a| l.link[a][i] + l.link[a][i + step[a]]).sum::<f32>(); l.inv[i] = if s > 0.0 { 1.0 / s } else { 0.0 }; }
        l
    }
    /// r = b - A x, or A x if there is no b.
    fn rest(&self, edge: usize, b: Option<&[f32]>, x: &[f32], out: &mut [f32]) {
        let ([nx, ny, nz], [_, sy, sz]) = (self.n, self.step);
        out.par_chunks_mut(sz).enumerate().skip(edge).take(nz).for_each(|(k, out)| for j in edge..edge + ny {
            let o = k * sz + j * sy + edge;
            let row = |v: &'_ [f32], at: usize| -> *const f32 { v[at..at + nx].as_ptr() };
            let _ = row;
            let (c, w, e) = (&x[o..o + nx], &x[o - 1..o - 1 + nx], &x[o + 1..o + 1 + nx]);
            let (s, n, d, u) = (&x[o - sy..o - sy + nx], &x[o + sy..o + sy + nx], &x[o - sz..o - sz + nx], &x[o + sz..o + sz + nx]);
            let (lw, le) = (&self.link[0][o..o + nx], &self.link[0][o + 1..o + 1 + nx]);
            let (ls, ln) = (&self.link[1][o..o + nx], &self.link[1][o + sy..o + sy + nx]);
            let (ld, lu) = (&self.link[2][o..o + nx], &self.link[2][o + sz..o + sz + nx]);
            let inv = &self.inv[o..o + nx];
            let out = &mut out[j * sy + edge..j * sy + edge + nx];
            match b {
                Some(b) => { let b = &b[o..o + nx]; for i in 0..nx { let a = if inv[i] > 0.0 { c[i] / inv[i] } else { 0.0 }; out[i] = b[i] - a + lw[i] * w[i] + le[i] * e[i] + ls[i] * s[i] + ln[i] * n[i] + ld[i] * d[i] + lu[i] * u[i]; } }
                None => for i in 0..nx { let a = if inv[i] > 0.0 { c[i] / inv[i] } else { 0.0 }; out[i] = a - (lw[i] * w[i] + le[i] * e[i] + ls[i] * s[i] + ln[i] * n[i] + ld[i] * d[i] + lu[i] * u[i]); }
            }
        });
    }
    /// Takes the short waves out of what is wrong (Chebyshev, three rounds).
    fn smooth(&mut self, edge: usize, from_zero: bool) {
        const ROUNDS: usize = 3;
        let (hi, lo) = (2.0f32, 0.35f32);
        let (mid, half) = ((hi + lo) / 2.0, (hi - lo) / 2.0);
        let sig = mid / half;
        let mut rho = 1.0 / sig;
        let (mut x, mut r, mut d) = (std::mem::take(&mut self.x), std::mem::take(&mut self.r), std::mem::take(&mut self.d));
        if from_zero { x.par_iter_mut().for_each(|x| *x = 0.0); }
        for round in 0..ROUNDS {
            let first = from_zero && round == 0;
            if !first { self.rest(edge, Some(&self.b), &x, &mut r); }
            let r: &[f32] = if first { &self.b } else { &r };
            let next = 1.0 / (2.0 * sig - rho);
            let (a, b) = if round == 0 { (0.0, 1.0 / mid) } else { (next * rho, 2.0 * next / half) };
            if round > 0 { rho = next; }
            d.par_chunks_mut(8192).zip(x.par_chunks_mut(8192)).zip(r.par_chunks(8192).zip(self.inv.par_chunks(8192))).for_each(|((d, x), (r, v))| for i in 0..d.len() { d[i] = a * d[i] + b * v[i] * r[i]; x[i] += d[i]; });
        }
        (self.x, self.r, self.d) = (x, r, d);
    }
}
impl Many {
    /// `link[a][i]` ties cell `i` to the one before it in direction `a`; `hold` ties it to zero.
    pub fn new(g: &Grid, link: [Vec<f32>; 3], hold: Vec<f32>) -> Self {
        let loose = hold.iter().all(|h| *h <= 0.0);
        let (mut n, mut hold) = (g.n(), hold);
        // where the planes are: cells are joined where they are small, so that they become even on the way
        let mut planes: [Vec<f64>; 3] = std::array::from_fn(|a| g.row[a].f[EDGE..=EDGE + n[a]].to_vec());
        let mut size = 1.3 * (0..3).filter(|a| n[*a] > 1).map(|a| planes[a].windows(2).map(|w| w[1] - w[0]).fold(f64::MAX, f64::min)).fold(f64::MAX, f64::min);
        let mut level = vec![Level::new(n, g.step, g.all, link, &hold)];
        loop {
            let (edge, cells) = (if level.len() == 1 { EDGE } else { 1 }, n.iter().product::<usize>());
            if cells <= 250 { break; }
            let l = level.last_mut().unwrap_or_else(|| unreachable!());
            let mut next;
            loop {
                size *= 2.0;
                next = [0, 1, 2].map(|a: usize| {
                    let (p, mut map, mut q) = (&planes[a], vec![0u32; n[a]], vec![planes[a][0]]);
                    let mut i = 0;
                    while i < n[a] { let two = i + 1 < n[a] && p[i + 2] - p[i] <= size; map[i] = q.len() as u32 - 1; if two { map[i + 1] = q.len() as u32 - 1; } i += if two { 2 } else { 1 }; q.push(p[i]); }
                    (map, q)
                });
                if (next.iter().map(|x| x.1.len() - 1).product::<usize>() as f64) < 0.7 * cells as f64 { break; }
            }
            let m = [0, 1, 2].map(|a: usize| next[a].1.len() - 1);
            // a tie gets weaker the further apart the middles are
            let far = |p: &[f64], i: usize| if i == 0 { 1.0 } else { 0.5 * (p[i + 1] - p[i - 1]) };
            let weak: [Vec<f32>; 3] = std::array::from_fn(|a| (0..n[a]).map(|i| { let j = next[a].0[i] as usize; if i > 0 && next[a].0[i - 1] as usize != j { (far(&planes[a], i) / far(&next[a].1, j)) as f32 } else { 0.0 } }).collect());
            let step = [1, m[0] + 2, (m[0] + 2) * (m[1] + 2)];
            let all = step[2] * (m[2] + 2);
            let mut up: [Vec<f32>; 3] = std::array::from_fn(|_| vec![0.0; all]);
            let mut h = vec![0.0; all];
            for k in 0..n[2] { for j in 0..n[1] { for i in 0..n[0] {
                let p = [i, j, k];
                let from = p[0] + edge + (p[1] + edge) * l.step[1] + (p[2] + edge) * l.step[2];
                let q = [0, 1, 2].map(|a: usize| next[a].0[p[a]] as usize + 1);
                let to = q[0] + q[1] * step[1] + q[2] * step[2];
                h[to] += hold[from];
                for a in 0..3 { let w = weak[a][p[a]]; if w > 0.0 { up[a][to] += l.link[a][from] * w; } }
            } } }
            let [x, y, z] = next;
            planes = [x.1, y.1, z.1];
            l.map = [x.0, y.0, z.0];
            n = m;
            hold = h;
            level.push(Level::new(n, step, all, up, &hold));
        }
        // the smallest one is solved at once
        let l = &level[level.len() - 1];
        let edge = if level.len() == 1 { EDGE } else { 1 };
        let mut live = vec![];
        let mut place = vec![usize::MAX; l.inv.len()];
        for k in 0..l.n[2] { for j in 0..l.n[1] { for i in 0..l.n[0] { let at = i + edge + (j + edge) * l.step[1] + (k + edge) * l.step[2]; if l.inv[at] > 0.0 { place[at] = live.len(); live.push(at as u32); } } } }
        let m = live.len();
        let mut a = vec![0.0f64; m * m];
        for (r, at) in live.iter().enumerate() {
            let at = *at as usize;
            a[r * m + r] = 1.0 / l.inv[at] as f64 * (1.0 + 1e-6);
            for d in 0..3 { for (o, w) in [(at - l.step[d], l.link[d][at]), (at + l.step[d], l.link[d][at + l.step[d]])] { if place[o] < m { a[r * m + place[o]] -= w as f64; } } }
        }
        for c in 0..m { // Cholesky
            for k in 0..c { let v = a[c * m + k]; a[c * m + c] -= v * v; }
            let d = a[c * m + c].max(1e-300).sqrt();
            a[c * m + c] = d;
            for r in c + 1..m { let mut s = a[r * m + c]; for k in 0..c { s -= a[r * m + k] * a[c * m + k]; } a[r * m + c] = s / d; }
        }
        let v = || vec![0.0; g.all];
        Self { level, small: a, loose, live, p: v(), q: v(), z: v(), r: v() }
    }
    /// About the answer for `r`, always the same way: what a better method needs to be quick.
    pub fn about(&mut self, r: &[f32], z: &mut [f32]) {
        self.level[0].b.copy_from_slice(r);
        let last = self.level.len() - 1;
        for l in 0..last {
            let edge = if l == 0 { EDGE } else { 1 };
            self.level[l].smooth(edge, true);
            let (a, b) = self.level.split_at_mut(l + 1);
            let (fine, coarse) = (&mut a[l], &mut b[0]);
            let mut r = std::mem::take(&mut fine.r);
            fine.rest(edge, Some(&fine.b), &fine.x, &mut r);
            fine.r = r;
            let fine = &*fine;
            let (map, n, s) = (&fine.map, fine.n, fine.step);
            let cs = coarse.step;
            coarse.b.par_chunks_mut(cs[2]).enumerate().skip(1).take(coarse.n[2]).for_each(|(k, out)| {
                out.fill(0.0);
                for fk in (0..n[2]).filter(|f| map[2][*f] as usize == k - 1) { for fj in 0..n[1] {
                    let o = (fk + edge) * s[2] + (fj + edge) * s[1] + edge;
                    let r = &fine.r[o..o + n[0]];
                    let to = (map[1][fj] as usize + 1) * cs[1] + 1;
                    let out = &mut out[to..];
                    for (m, r) in map[0].iter().zip(r) { out[*m as usize] += r; }
                } }
            });
        }
        // forwards and backwards through the small one
        {
            let l = &mut self.level[last];
            let m = self.live.len();
            let mut y: Vec<f64> = self.live.iter().map(|i| l.b[*i as usize] as f64).collect();
            if self.loose && m > 0 { let mean = y.iter().sum::<f64>() / m as f64; for v in &mut y { *v -= mean; } }
            let a = &self.small;
            for r in 0..m { let mut s = y[r]; for k in 0..r { s -= a[r * m + k] * y[k]; } y[r] = s / a[r * m + r]; }
            for r in (0..m).rev() { let mut s = y[r]; for k in r + 1..m { s -= a[k * m + r] * y[k]; } y[r] = s / a[r * m + r]; }
            if self.loose && m > 0 { let mean = y.iter().sum::<f64>() / m as f64; for v in &mut y { *v -= mean; } }
            l.x.fill(0.0);
            for (i, v) in self.live.iter().zip(&y) { l.x[*i as usize] = *v as f32; }
        }
        for l in (0..last).rev() {
            let edge = if l == 0 { EDGE } else { 1 };
            let (a, b) = self.level.split_at_mut(l + 1);
            let (fine, coarse) = (&mut a[l], &b[0]);
            let (n, s, cs) = (fine.n, fine.step, coarse.step);
            let (inv, map) = (&fine.inv, &fine.map);
            fine.x.par_chunks_mut(s[2]).enumerate().skip(edge).take(n[2]).for_each(|(k, x)| for j in 0..n[1] {
                let fk = k - edge;
                let from = (map[2][fk] as usize + 1) * cs[2] + (map[1][j] as usize + 1) * cs[1] + 1;
                let to = (j + edge) * s[1] + edge;
                let (x, v) = (&mut x[to..to + n[0]], &inv[k * s[2] + to..k * s[2] + to + n[0]]);
                let c = &coarse.x[from..];
                for i in 0..n[0] { if v[i] > 0.0 { x[i] += c[map[0][i] as usize]; } }
            });
            self.level[l].smooth(edge, false);
        }
        z.copy_from_slice(&self.level[0].x);
    }
    /// Solves for `x`, starting from what is in it, until the rest is `tol` of the right side or `most` rounds are over. Tells the rounds and what is left.
    pub fn solve(&mut self, b: &[f32], x: &mut [f32], tol: f64, most: usize) -> (usize, f64) {
        let (mut p, mut q, mut z, mut r) = (std::mem::take(&mut self.p), std::mem::take(&mut self.q), std::mem::take(&mut self.z), std::mem::take(&mut self.r));
        let size = dot(b, b).sqrt();
        self.level[0].rest(EDGE, Some(b), x, &mut r);
        let mut left = dot(&r, &r).sqrt();
        let (mut before, mut n) = (0.0, 0);
        while size > 0.0 && left > tol * size && n < most {
            self.about(&r, &mut z);
            let rz = dot(&r, &z);
            if !rz.is_finite() || rz <= 0.0 { break; }
            mix(1.0, &z, if n == 0 { 0.0 } else { (rz / before) as f32 }, &mut p);
            self.level[0].rest(EDGE, None, &p, &mut q);
            let pq = dot(&p, &q);
            if pq <= 0.0 || !pq.is_finite() { break; }
            let a = (rz / pq) as f32;
            mix(a, &p, 1.0, x);
            mix(-a, &q, 1.0, &mut r);
            before = rz;
            left = dot(&r, &r).sqrt();
            n += 1;
        }
        (self.p, self.q, self.z, self.r) = (p, q, z, r);
        (n, if size > 0.0 { left / size } else { 0.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Row;
    fn links(g: &Grid, k: impl Fn([usize; 3], usize) -> f64) -> [Vec<f32>; 3] {
        let n = g.n();
        let mut l: [Vec<f32>; 3] = std::array::from_fn(|_| vec![0.0; g.all]);
        for i in g.inside() { for a in 0..3 { if i[a] > EDGE && i[a] < EDGE + n[a] { let area: f64 = (0..3).filter(|b| *b != a).map(|b| g.row[b].wide(i[b])).product(); l[a][g.at(i)] = (k(i, a) * area / (g.row[a].c[i[a]] - g.row[a].c[i[a] - 1])) as f32; } } }
        l
    }
    /// Few rounds on an even grid, on one with flat cells, with holes in it, and with nothing that holds it.
    #[test]
    fn few_rounds() {
        let bent: Vec<f64> = (0..=48).map(|i| { let t = i as f64 / 48.0; t + 0.12 * (t * std::f64::consts::TAU).sin() }).collect();
        for (name, g, holes, loose, most) in [
            ("even", Grid::new([0; 3].map(|_| Row::even(0.0, 1.0, 48))), false, false, 14),
            ("flat cells", Grid::new([Row::even(0.0, 1.0, 48), Row::even(0.0, 0.2, 48), Row::new(&bent)]), false, false, 25),
            ("holes", Grid::new([0; 3].map(|_| Row::new(&bent))), true, false, 40),
            ("loose", Grid::new([0; 3].map(|_| Row::even(0.0, 1.0, 48))), true, true, 40),
            ("one layer", Grid::new([Row::even(0.0, 2.0, 200), Row::even(0.0, 1.0, 100), Row::even(0.0, 1.0, 1)]), false, false, 18),
        ] {
            let solid = |i: [usize; 3]| holes && (i[0] / 6 + i[1] / 7 + i[2] / 5) % 4 == 0;
            let l = links(&g, |i, a| { let mut o = i; o[a] -= 1; if solid(i) || solid(o) { 0.0 } else { 1.0 } });
            let mut hold = vec![0.0; g.all];
            if !loose { for i in g.inside() { if i[0] == EDGE && !solid(i) { hold[g.at(i)] = 2.0 * (g.row[1].wide(i[1]) * g.row[2].wide(i[2]) / g.row[0].wide(i[0])) as f32; } } }
            let mut m = Many::new(&g, l, hold);
            // a known answer, and what it needs
            let mut want = vec![0f32; g.all];
            for i in g.inside() { if m.level[0].inv[g.at(i)] > 0.0 { want[g.at(i)] = ((i[0] * 7 + i[1] * 3 + i[2] * 5) % 17) as f32 + (g.row[0].c[i[0]] * 9.0).sin() as f32 * 30.0; } }
            let mut b = vec![0f32; g.all];
            m.level[0].rest(EDGE, None, &want, &mut b);
            let mut x = vec![0f32; g.all];
            let t = std::time::Instant::now();
            let (n, left) = m.solve(&b, &mut x, 1e-5, 100);
            println!("{name}: {n} rounds, left {left:.1e}, {:.0} ms, {} levels", t.elapsed().as_secs_f64() * 1e3, m.level.len());
            assert!(left <= 1e-5 && n <= most, "{name}: {n} {left}");
        }
    }
}

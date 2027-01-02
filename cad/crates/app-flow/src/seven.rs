//! Sums where each cell knows itself and its six neighbours, and the two ways of a pair may differ because the fluid carries something along.
use crate::grid::EDGE;
use crate::many::dot;
use rayon::prelude::*;

/// `own x - Σ to[d] x(neighbour d) = b`. Neighbours count before, after for each direction.
#[derive(Clone, Default)]
pub struct Seven { pub n: [usize; 3], pub step: [usize; 3], pub own: Vec<f32>, pub to: [Vec<f32>; 6], /** The same for the neighbours two places away. */ pub far: [Vec<f32>; 6], v: [Vec<f32>; 8], keep: Vec<f32> }

impl Seven {
    pub fn new(n: [usize; 3], step: [usize; 3], all: usize) -> Self { let v = || vec![0.0; all]; Self { n, step, own: vec![1.0; all], to: std::array::from_fn(|_| v()), far: std::array::from_fn(|_| v()), v: std::array::from_fn(|_| v()), keep: v() } }
    fn times(&self, x: &[f32], out: &mut [f32]) {
        let ([nx, ny, nz], [_, sy, sz]) = (self.n, self.step);
        out.par_chunks_mut(sz).enumerate().skip(EDGE).take(nz).for_each(|(k, out)| for j in EDGE..EDGE + ny {
            let o = k * sz + j * sy + EDGE;
            let on = |v: usize| -> std::ops::Range<usize> { v..v + nx };
            let (c, w, e, s, n, d, u) = (&x[on(o)], &x[on(o - 1)], &x[on(o + 1)], &x[on(o - sy)], &x[on(o + sy)], &x[on(o - sz)], &x[on(o + sz)]);
            let (w2, e2, s2, n2, d2, u2) = (&x[on(o - 2)], &x[on(o + 2)], &x[on(o - 2 * sy)], &x[on(o + 2 * sy)], &x[on(o - 2 * sz)], &x[on(o + 2 * sz)]);
            let f: [&[f32]; 6] = std::array::from_fn(|q| &self.far[q][on(o)]);
            let [f0, f1, f2, f3, f4, f5] = f;
            let t: [&[f32]; 6] = std::array::from_fn(|q| &self.to[q][on(o)]);
            let ([t0, t1, t2, t3, t4, t5], own) = (t, &self.own[on(o)]);
            let out = &mut out[j * sy + EDGE..j * sy + EDGE + nx];
            for i in 0..nx { out[i] = own[i] * c[i] - t0[i] * w[i] - t1[i] * e[i] - t2[i] * s[i] - t3[i] * n[i] - t4[i] * d[i] - t5[i] * u[i] - (f0[i] * w2[i] + f1[i] * e2[i] + f2[i] * s2[i] + f3[i] * n2[i] + f4[i] * d2[i] + f5[i] * u2[i]); }
        });
    }
    /// Solves for `x` from what is in it (BiCGStab), to `tol` of the right side or of `least` if that is more. `about` gives a quick guess for a rest, which `tame` makes better; without one each cell is taken alone.
    pub fn solve(&mut self, b: &[f32], x: &mut [f32], tol: f64, least: f64, most: usize, tame: Option<&Tame>, mut about: Option<&mut dyn FnMut(&[f32], &mut [f32])>) -> (usize, f64) {
        let [mut r, mut r0, mut p, mut v, mut s, mut t, mut y, mut old] = std::mem::take(&mut self.v);
        let mut keep = std::mem::take(&mut self.keep);
        let me = &*self;
        let own = &me.own;
        let mut guess = |r: &[f32], z: &mut [f32]| match &mut about { Some(f) => { f(r, z); if let Some(t) = tame { t.sweep(r, z, &mut old); } } None => z.par_chunks_mut(8192).zip(r.par_chunks(8192).zip(own.par_chunks(8192))).for_each(|(z, (r, o))| for i in 0..z.len() { z[i] = r[i] / o[i]; }) };
        // cells outside hold given values: they count in the rest and never change
        r.fill(0.0);
        self.times(x, &mut r);
        r.par_iter_mut().zip(b).for_each(|(r, b)| *r = b - *r);
        self.clear(&mut r);
        r0.copy_from_slice(&r);
        p.fill(0.0);
        v.fill(0.0);
        let size = dot(b, b).sqrt().max(least).max(1e-30);
        let begin = dot(&r, &r).sqrt();
        let (mut left, mut best) = (begin, begin);
        keep.copy_from_slice(x);
        let (mut rho, mut al, mut om, mut n) = (1.0f64, 1.0f64, 1.0f64, 0);
        while (left > tol * size || n == 0) && left > 0.0 && n < most {
            let new = dot(&r0, &r);
            if new.abs() < 1e-300 || !new.is_finite() { break; }
            let be = (new / rho) * (al / om);
            rho = new;
            let (bf, of) = (be as f32, om as f32);
            p.par_chunks_mut(8192).zip(r.par_chunks(8192).zip(v.par_chunks(8192))).for_each(|(p, (r, v))| for i in 0..p.len() { p[i] = r[i] + bf * (p[i] - of * v[i]); });
            guess(&p, &mut y);
            self.times(&y, &mut v);
            let d = dot(&r0, &v);
            if d == 0.0 || !d.is_finite() { break; }
            al = rho / d;
            let a = al as f32;
            s.par_chunks_mut(8192).zip(r.par_chunks(8192).zip(v.par_chunks(8192))).for_each(|(s, (r, v))| for i in 0..s.len() { s[i] = r[i] - a * v[i]; });
            crate::many::mix(a, &y, 1.0, x);
            guess(&s, &mut y);
            self.times(&y, &mut t);
            let tt = dot(&t, &t);
            om = if tt > 0.0 { dot(&t, &s) / tt } else { 0.0 };
            let o = om as f32;
            crate::many::mix(o, &y, 1.0, x);
            r.par_chunks_mut(8192).zip(s.par_chunks(8192).zip(t.par_chunks(8192))).for_each(|(r, (s, t))| for i in 0..r.len() { r[i] = s[i] - o * t[i]; });
            left = dot(&r, &r).sqrt();
            n += 1;
            if left < 0.5 * best { best = left; keep.copy_from_slice(x); }
            if om == 0.0 || !left.is_finite() || left > 1e4 * begin { break; }
        }
        // never worse than it was
        if !(left <= best * 2.0) { x.copy_from_slice(&keep); left = best; }
        self.v = [r, r0, p, v, s, t, y, old];
        self.keep = keep;
        (n, left / size)
    }
    fn clear(&self, r: &mut [f32]) {
        let (n, s) = (self.n, self.step);
        r.par_chunks_mut(s[2]).enumerate().for_each(|(k, r)| if k < EDGE || k >= EDGE + n[2] { r.fill(0.0); } else { for (j, r) in r.chunks_mut(s[1]).enumerate() { if j < EDGE || j >= EDGE + n[1] { r.fill(0.0); } else { r[..EDGE].fill(0.0); r[EDGE + n[0]..].fill(0.0); } } });
    }
}

/// The same sums with each cell knowing only the one the fluid comes from: less exact, but never wild, so that it can be swept through.
#[derive(Clone, Default)]
pub struct Tame { pub n: [usize; 3], pub step: [usize; 3], pub own: Vec<f32>, pub to: [Vec<f32>; 6] }
impl Tame {
    pub fn new(n: [usize; 3], step: [usize; 3], all: usize) -> Self { Self { n, step, own: vec![1.0; all], to: std::array::from_fn(|_| vec![0.0; all]) } }
    /// Makes a guess better along the flow: each cell from its neighbours, there and back, in stacks of planes that don't wait for each other.
    fn sweep(&self, r: &[f32], z: &mut [f32], old: &mut [f32]) {
        const STACK: usize = 8;
        let ([nx, ny, nz], [_, sy, sz]) = (self.n, self.step);
        old.copy_from_slice(z);
        let old = &*old;
        z[EDGE * sz..(EDGE + nz) * sz].par_chunks_mut(STACK * sz).enumerate().for_each(|(b, z)| {
            let from = (EDGE + b * STACK) * sz;
            let planes = z.len() / sz;
            let one = |z: &mut [f32], k: usize, j: usize, i: usize| {
                let l = k * sz + j * sy + i;
                let at = from + l;
                let see = |d: usize, up: bool| if up { z.get(l + d).copied().unwrap_or_else(|| old[at + d]) } else if l >= d { z[l - d] } else { old[at - d] };
                let mut s = r[at];
                for (q, d) in [(0, 1), (2, sy), (4, sz)] { s += self.to[q][at] * see(d, false) + self.to[q + 1][at] * see(d, true); }
                z[l] = s / self.own[at];
            };
            for k in 0..planes { for j in EDGE..EDGE + ny { for i in EDGE..EDGE + nx { one(z, k, j, i); } } }
            for k in (0..planes).rev() { for j in (EDGE..EDGE + ny).rev() { for i in (EDGE..EDGE + nx).rev() { one(z, k, j, i); } } }
        });
    }
}

//! The block while it is being milled: its height on a fine grid, and below each place how far down there is material at all.
use crate::cutter::{Cutter, P3};

/// Nothing is left on this line.
pub const GONE: f32 = -1e9;

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// The lower left corner of the grid, the size of a square, and how many there are.
    pub x0: f64, pub y0: f64, pub c: f64, pub nx: usize, pub ny: usize,
    pub top: Vec<f32>, /** Where it ends below. */ pub low: Vec<f32>,
}
/// What a cut met on its way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Met { /** mm³ */ pub gone: f64, /** How far above the tip the highest material was that it took. */ pub deep: f64 }

impl Block {
    /// A full block. The squares are as small as `most` of them allow, and never smaller than `least`.
    pub fn new(lo: P3, hi: P3, least: f64, most: usize) -> Self {
        let (w, d) = (hi[0] - lo[0], hi[1] - lo[1]);
        let c = (w * d / most as f64).sqrt().max(least);
        // a whole number of squares, so that the block turned over lies on the same ones
        let (nx, ny) = ((w / c).round().max(1.0) as usize, (d / c).round().max(1.0) as usize);
        let c = (w / nx as f64).max(d / ny as f64);
        let (x0, y0) = ((lo[0] + hi[0] - nx as f64 * c) / 2.0, (lo[1] + hi[1] - ny as f64 * c) / 2.0);
        Self { x0, y0, c, nx, ny, top: vec![hi[2] as f32; nx * ny], low: vec![lo[2] as f32; nx * ny] }
    }
    /// Turned over from front to back. `z` = what the height 0 becomes, `y` = the same across: it lies at `y - old` afterwards.
    pub fn over(&self, y: f64, z: f64) -> Self {
        let mut s = Self { y0: y - self.y0 - self.ny as f64 * self.c, top: vec![0.0; self.top.len()], low: vec![0.0; self.top.len()], ..*self };
        for j in 0..self.ny { for i in 0..self.nx {
            let (a, b) = (j * self.nx + i, (self.ny - 1 - j) * self.nx + i);
            let (t, l) = (self.top[a], self.low[a]);
            (s.top[b], s.low[b]) = if t <= l { (GONE, GONE) } else { ((z - f64::from(l)) as f32, (z - f64::from(t)) as f32) };
        } }
        s
    }
    pub fn mid(&self, i: usize) -> [f64; 2] { [self.x0 + ((i % self.nx) as f64 + 0.5) * self.c, self.y0 + ((i / self.nx) as f64 + 0.5) * self.c] }
    fn span(&self, lo: f64, hi: f64, x: bool) -> std::ops::Range<usize> {
        let (o, n) = if x { (self.x0, self.nx) } else { (self.y0, self.ny) };
        let a = ((lo - o) / self.c - 0.5).ceil().max(0.0) as usize;
        let b = ((hi - o) / self.c - 0.5).floor();
        if b < 0.0 { return 0..0; }
        a.min(n)..(b as usize + 1).min(n)
    }
    /// The highest place within `r` of a point.
    pub fn highest(&self, x: f64, y: f64, r: f64) -> f64 {
        let mut z = GONE;
        for j in self.span(y - r, y + r, false) {
            let dy = self.y0 + (j as f64 + 0.5) * self.c - y;
            let w = (r * r - dy * dy).max(0.0).sqrt();
            for i in self.span(x - w, x + w, true) { z = z.max(self.top[j * self.nx + i]); }
        }
        f64::from(z)
    }
    /// The highest place within `r` of a straight way.
    pub fn highest_along(&self, a: [f64; 2], b: [f64; 2], r: f64) -> f64 {
        let mut z = GONE;
        self.rows(a, b, r, |j, l| z = self.top[j * self.nx + l.start..j * self.nx + l.end].iter().fold(z, |a, b| if *b > a { *b } else { a }));
        f64::from(z)
    }
    /// The squares whose middle is within `r` of the way from `a` to `b`, row by row.
    fn rows(&self, a: [f64; 2], b: [f64; 2], r: f64, mut f: impl FnMut(usize, std::ops::Range<usize>)) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        for j in self.span(a[1].min(b[1]) - r, a[1].max(b[1]) + r, false) {
            let y = self.y0 + (j as f64 + 0.5) * self.c;
            // the stretch of this row that the band covers
            let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
            for p in [a, b] { let w = r * r - (y - p[1]).powi(2); if w >= 0.0 { x0 = x0.min(p[0] - w.sqrt()); x1 = x1.max(p[0] + w.sqrt()); } }
            if l > 1e-9 {
                let n = [-dy / l * r, dx / l * r];
                for s in [1.0, -1.0] {
                    let (p, q) = ([a[0] + n[0] * s, a[1] + n[1] * s], [b[0] + n[0] * s, b[1] + n[1] * s]);
                    if (p[1] - y) * (q[1] - y) <= 0.0 { if (q[1] - p[1]).abs() < 1e-12 { x0 = x0.min(p[0].min(q[0])); x1 = x1.max(p[0].max(q[0])); } else { let x = p[0] + (q[0] - p[0]) * (y - p[1]) / (q[1] - p[1]); x0 = x0.min(x); x1 = x1.max(x); } }
                }
            }
            if x0 <= x1 { let s = self.span(x0, x1, true); if !s.is_empty() { f(j, s); } }
        }
    }
    /// The same one by one: number of the square, how far along (0 to 1) and how far beside.
    fn capsule(&self, a: [f64; 2], b: [f64; 2], r: f64, mut f: impl FnMut(usize, f64, f64)) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        self.rows(a, b, r, |j, s| {
            let y = self.y0 + (j as f64 + 0.5) * self.c;
            for i in s {
                let x = self.x0 + (i as f64 + 0.5) * self.c;
                let t = if l2 > 1e-18 { ((x - a[0]) * dx + (y - a[1]) * dy) / l2 } else { 0.0 };
                let k = t.clamp(0.0, 1.0);
                f(j * self.nx + i, t, (x - a[0] - dx * k).hypot(y - a[1] - dy * k));
            }
        });
    }
    /// Takes away what the cutter reaches on its way.
    pub fn cut(&mut self, c: &Cutter, a: P3, b: P3) -> Met {
        let mut m = Met::default();
        let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
        let l = dx.hypot(dy);
        let low = a[2].min(b[2]);
        let mut top = std::mem::take(&mut self.top);
        let level = dz.abs() < 1e-9;
        let slope = if l > 1e-9 { dz / l } else { 0.0 };
        let cell = self.c * self.c;
        if c.round == 0.0 && c.cone.is_none() && (level || l < 1e-9) {
            // the usual case, and the same height for all of them
            let z = low as f32;
            self.rows([a[0], a[1]], [b[0], b[1]], c.r, |j, s| for i in j * self.nx + s.start..j * self.nx + s.end {
                let was = top[i];
                if was <= z { continue; }
                m.gone += f64::from((was - z.max(self.low[i])).max(0.0)) * cell;
                m.deep = m.deep.max(f64::from(was - z));
                top[i] = if z <= self.low[i] { GONE } else { z };
            });
            self.top = top;
            return m;
        }
        self.capsule([a[0], a[1]], [b[0], b[1]], c.r, |i, t, off| {
            let was = f64::from(top[i]);
            if was <= low { return; }
            let z = if level { a[2] + c.rise(off) } else if l < 1e-9 { low + c.rise(off) } else {
                // the lowest that its skin gets over this place while it goes by
                let across = { let p = self.mid(i); ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / l };
                let half = (c.r * c.r - across * across).max(0.0).sqrt() / l;
                let t1 = (t + half).clamp(0.0, 1.0);
                let t0 = (t - half).clamp(0.0, t1);
                let z = |s: f64| a[2] + dz * s + c.rise(across.hypot((t - s) * l));
                let mut best = z(t0).min(z(t1)).min(z(t.clamp(0.0, 1.0)));
                if c.round > 0.0 || c.cone.is_some() {
                    let rho = (c.round * c.round - across * across).max(0.0).sqrt();
                    best = best.min(z((t - rho * slope / (1.0 + slope * slope).sqrt() / l).clamp(t0, t1)));
                    if c.round < c.r {
                        // it bends one way only, so its lowest place is found by narrowing down
                        let (mut u, mut v) = (t0, t1);
                        for _ in 0..24 { let (p, q) = (u + (v - u) * 0.382, u + (v - u) * 0.618); if z(p) > z(q) { u = p; } else { v = q; } }
                        best = best.min(z((u + v) / 2.0));
                    }
                }
                best
            };
            if z >= was { return; }
            m.gone += (was - z.max(f64::from(self.low[i]))).max(0.0) * cell;
            m.deep = m.deep.max(was - z);
            top[i] = if z <= f64::from(self.low[i]) { GONE } else { z as f32 };
        });
        self.top = top;
        m
    }
    /// How much of the front half of a cutter that goes this way has material before it, 0 to 1.
    pub fn bite(&self, x: f64, y: f64, z: f64, way: [f64; 2], r: f64) -> f64 {
        const N: usize = 16;
        let r = (r - self.c * 0.4).max(r * 0.5);
        let mut n = 0;
        for k in 0..N {
            let (s, c) = ((k as f64 + 0.5) / N as f64 * std::f64::consts::PI - std::f64::consts::FRAC_PI_2).sin_cos();
            let (i, j) = (((x + (way[0] * c - way[1] * s) * r - self.x0) / self.c).floor(), ((y + (way[1] * c + way[0] * s) * r - self.y0) / self.c).floor());
            if i >= 0.0 && j >= 0.0 && (i as usize) < self.nx && (j as usize) < self.ny && f64::from(self.top[j as usize * self.nx + i as usize]) > z + 0.02 { n += 1; }
        }
        n as f64 / N as f64
    }
    /// The same in strips across, to be worked on side by side.
    pub fn strips(&self, n: usize) -> Vec<Self> { let h = self.ny.div_ceil(n.max(1)); (0..self.ny).step_by(h.max(1)).map(|j| { let k = h.min(self.ny - j); let r = j * self.nx..(j + k) * self.nx; Self { y0: self.y0 + j as f64 * self.c, ny: k, top: self.top[r.clone()].to_vec(), low: self.low[r].to_vec(), ..*self } }).collect() }
    pub fn joined(l: Vec<Self>) -> Option<Self> { let mut it = l.into_iter(); let mut s = it.next()?; for b in it { s.ny += b.ny; s.top.extend(b.top); s.low.extend(b.low); } Some(s) }
    /// What is left, mm³.
    pub fn volume(&self) -> f64 { self.top.iter().zip(&self.low).map(|(t, l)| f64::from((t - l).max(0.0))).sum::<f64>() * self.c * self.c }
}

/// How high it is anywhere within a radius, roughly and never too low: for a holder, quickly.
pub struct Around { x0: f64, y0: f64, c: f64, nx: usize, ny: usize, z: Vec<f32>, r: f64 }
impl Around {
    pub fn new(b: &Block, r: f64) -> Self {
        let c = b.c.max(1.0).max(r / 12.0);
        let k = (r / c).ceil() as i64 + 1;
        let (w, h) = ((b.nx as f64 * b.c / c).ceil() as usize + 2 * k as usize, (b.ny as f64 * b.c / c).ceil() as usize + 2 * k as usize);
        let (x0, y0) = (b.x0 - k as f64 * c, b.y0 - k as f64 * c);
        let mut m = vec![GONE; w * h];
        for i in 0..b.top.len() { let q = b.mid(i); let (x, y) = (((q[0] - x0) / c) as usize, ((q[1] - y0) / c) as usize); let v = &mut m[y.min(h - 1) * w + x.min(w - 1)]; *v = v.max(b.top[i]); }
        // everything that any place of one square may reach from any place of another
        let far: Vec<(i64, i64)> = (-k..=k).flat_map(|y| (-k..=k).map(move |x| (x, y))).filter(|(x, y)| { let d = |v: i64| (v.abs() - 1).max(0) as f64 * c; d(*x).hypot(d(*y)) <= r }).collect();
        let z = (0..w * h).map(|i| { let (x, y) = ((i % w) as i64, (i / w) as i64); far.iter().filter_map(|(a, b)| { let (a, b) = (x + a, y + b); (a >= 0 && b >= 0 && a < w as i64 && b < h as i64).then(|| m[b as usize * w + a as usize]) }).fold(GONE, f32::max) }).collect();
        Self { x0, y0, c, nx: w, ny: h, z, r }
    }
    /// All places around which something is higher than `z`, as squares.
    pub fn above(&self, z: f64) -> Vec<Vec<[i64; 2]>> {
        let mut l: Vec<Vec<[i64; 2]>> = vec![];
        // the same stretch in the next row makes the piece longer
        let mut open: Vec<(usize, usize, usize)> = vec![];
        let put = |(a, b, j0): (usize, usize, usize), j1: usize, l: &mut Vec<Vec<[i64; 2]>>| { let p = |i: usize, j: usize| [((self.x0 + i as f64 * self.c) * 1e4).round() as i64, ((self.y0 + j as f64 * self.c) * 1e4).round() as i64]; l.push(vec![p(a, j0), p(b, j0), p(b, j1), p(a, j1)]); };
        for j in 0..=self.ny {
            let mut now: Vec<(usize, usize, usize)> = vec![];
            if j < self.ny { let r = &self.z[j * self.nx..(j + 1) * self.nx]; let mut i = 0; while i < self.nx { if f64::from(r[i]) <= z { i += 1; continue; } let a = i; while i < self.nx && f64::from(r[i]) > z { i += 1; } now.push((a, i, j)); } }
            for o in open { match now.iter_mut().find(|n| n.0 == o.0 && n.1 == o.1) { Some(n) => n.2 = o.2, None => put(o, j, &mut l) } }
            open = now;
        }
        l
    }
    pub fn at(&self, x: f64, y: f64) -> f64 { let (i, j) = (((x - self.x0) / self.c).floor(), ((y - self.y0) / self.c).floor()); if i < 0.0 || j < 0.0 || i as usize >= self.nx || j as usize >= self.ny { return GONE.into(); } debug_assert!(self.r > 0.0); f64::from(self.z[j as usize * self.nx + i as usize]) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cuts_have_the_right_size() {
        let mut b = Block::new([0.0; 3], [40.0, 30.0, 10.0], 0.1, 400_000);
        assert!((b.volume() - 12000.0).abs() < 1.0);
        // a groove of 20 mm with round ends, 6 wide and 2 deep
        let m = b.cut(&Cutter::flat(6.0), [10.0, 15.0, 8.0], [30.0, 15.0, 8.0]);
        assert!((m.gone - (240.0 + std::f64::consts::PI * 18.0)).abs() < 1.5 && (m.deep - 2.0).abs() < 1e-6, "{m:?}");
        assert_eq!(b.highest(20.0, 15.0, 2.0), 8.0);
        assert_eq!((b.bite(20.0, 15.0, 8.0, [1.0, 0.0], 3.0), b.bite(20.0, 15.0, 7.0, [1.0, 0.0], 2.0)), (0.0, 1.0));
        // a ball leaves half a pipe
        let mut b = Block::new([0.0; 3], [40.0, 30.0, 10.0], 0.1, 400_000);
        let m = b.cut(&Cutter::ball(6.0), [-10.0, 15.0, 7.0], [50.0, 15.0, 7.0]);
        assert!((m.gone / 40.0 - std::f64::consts::PI * 4.5).abs() < 0.1, "{m:?}");
        // turned over twice it is what it was
        assert_eq!(b.over(30.0, 10.0).over(30.0, 10.0).top.iter().zip(&b.top).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max), 0.0);
        // down through it: nothing stays there
        b.cut(&Cutter::flat(6.0), [5.0, 5.0, 12.0], [5.0, 5.0, -1.0]);
        assert_eq!(b.highest(5.0, 5.0, 2.0), f64::from(GONE));
    }
    /// A leaning way against a great many still cutters.
    #[test]
    fn leaning_ways() {
        for c in [Cutter::flat(6.0), Cutter::ball(6.0), Cutter { r: 3.0, round: 1.0, cone: None }, Cutter { r: 3.0, round: 0.0, cone: Some((0.2, 1.0)) }] {
            let (a, q) = ([4.0, 5.0, 9.0], [15.0, 11.0, 3.0]);
            let mut b = Block::new([0.0; 3], [20.0, 16.0, 10.0], 0.1, 400_000);
            let mut d = b.clone();
            b.cut(&c, a, q);
            for i in 0..=2000 { let t = f64::from(i) / 2000.0; let p = [0, 1, 2].map(|k| a[k] + (q[k] - a[k]) * t); d.cut(&c, p, p); }
            let off = b.top.iter().zip(&d.top).map(|(a, b)| a - b).fold((0f32, 0f32), |s, v| (s.0.min(v), s.1.max(v)));
            assert!(off.0 > -0.01 && off.1 < 0.03, "{c:?} {off:?}");
        }
    }
}

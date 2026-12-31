//! How far the nearest edge of an area is. A coarse grid of the edges makes it quick.
use crate::area::{Pt, Ring, box_of};

pub struct Near { cell: f64, o: [f64; 2], n: [i64; 2], first: Vec<u32>, list: Vec<u32>, e: Vec<(Pt, Pt)>, of: Vec<u32> }
impl Near {
    pub fn new(l: &[Ring]) -> Self {
        let e: Vec<(Pt, Pt)> = l.iter().flat_map(|r| (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()]))).collect();
        let b = box_of(l);
        let (w, h) = if e.is_empty() { (1.0, 1.0) } else { ((b[2] - b[0] + 1) as f64, (b[3] - b[1] + 1) as f64) };
        let cell = (w * h / e.len().max(1) as f64).sqrt().max(w.max(h) / 400.0).max(1.0);
        let n = [(w / cell) as i64 + 1, (h / cell) as i64 + 1];
        let o = if e.is_empty() { [0.0; 2] } else { [b[0] as f64, b[1] as f64] };
        let of = l.iter().enumerate().flat_map(|(i, r)| r.iter().map(move |_| i as u32)).collect();
        let mut s = Self { cell, o, n, first: vec![0; (n[0] * n[1]) as usize + 1], list: vec![], e, of };
        // counted first, then put in their places
        let all: Vec<[i64; 4]> = s.e.iter().map(|(a, b)| { let (p, q) = (s.at(a[0].min(b[0]) as f64, a[1].min(b[1]) as f64), s.at(a[0].max(b[0]) as f64, a[1].max(b[1]) as f64)); [p[0], p[1], q[0], q[1]] }).collect();
        for c in &all { for y in c[1]..=c[3] { for x in c[0]..=c[2] { s.first[(y * n[0] + x) as usize + 1] += 1; } } }
        for i in 1..s.first.len() { s.first[i] += s.first[i - 1]; }
        let mut to = s.first.clone();
        s.list = vec![0; s.first[s.first.len() - 1] as usize];
        for (i, c) in all.iter().enumerate() { for y in c[1]..=c[3] { for x in c[0]..=c[2] { let k = &mut to[(y * n[0] + x) as usize]; s.list[*k as usize] = i as u32; *k += 1; } } }
        s
    }
    fn at(&self, x: f64, y: f64) -> [i64; 2] { [(((x - self.o[0]) / self.cell) as i64).clamp(0, self.n[0] - 1), (((y - self.o[1]) / self.cell) as i64).clamp(0, self.n[1] - 1)] }
    pub fn far(&self, x: f64, y: f64) -> f64 { self.find(x, y).0 }
    /// How far, and on which loop.
    pub fn find(&self, x: f64, y: f64) -> (f64, usize) {
        if self.e.is_empty() { return (f64::INFINITY, 0); }
        let c = self.at(x, y);
        // a place outside the grid is further from every cell by at least this much
        let mut best = (f64::INFINITY, 0);
        for r in 0..=self.n[0].max(self.n[1]) {
            // all cells not looked at yet lie at least this far away
            let rim = (r - 1) as f64 * self.cell;
            if rim > 0.0 && best.0 <= rim * rim { break; }
            let mut look = |i: i64, j: i64| if i >= 0 && j >= 0 && i < self.n[0] && j < self.n[1] {
                let k = (j * self.n[0] + i) as usize;
                for e in &self.list[self.first[k] as usize..self.first[k + 1] as usize] { let d = gap2(self.e[*e as usize], x, y); if d < best.0 { best = (d, self.of[*e as usize]); } }
            };
            if r == 0 { look(c[0], c[1]); continue; }
            for i in -r..=r { look(c[0] + i, c[1] - r); look(c[0] + i, c[1] + r); }
            for j in 1 - r..r { look(c[0] - r, c[1] + j); look(c[0] + r, c[1] + j); }
        }
        (best.0.sqrt(), best.1 as usize)
    }
}
fn gap2((a, b): (Pt, Pt), x: f64, y: f64) -> f64 {
    let (ex, ey, px, py) = ((b[0] - a[0]) as f64, (b[1] - a[1]) as f64, x - a[0] as f64, y - a[1] as f64);
    let l = ex * ex + ey * ey;
    let t = if l > 0.0 { ((px * ex + py * ey) / l).clamp(0.0, 1.0) } else { 0.0 };
    (px - ex * t).powi(2) + (py - ey * t).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn as_far_as_looking_at_all() {
        let mut s = 3u64;
        let mut r = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s % 100_000) as i64 };
        for n in [1, 2, 40, 900] {
            let l: Vec<Ring> = (0..n).map(|_| { let (x, y) = (r(), r()); (0..3).map(|_| [x + r() / 20, y + r() / 60]).collect() }).collect();
            let q = Near::new(&l);
            for _ in 0..300 {
                let (x, y) = ((r() * 2 - 50_000) as f64, (r() * 2 - 50_000) as f64);
                let all = l.iter().flat_map(|r| (0..3).map(move |i| (r[i], r[(i + 1) % 3]))).map(|e| gap2(e, x, y)).fold(f64::INFINITY, f64::min).sqrt();
                assert!((q.far(x, y) - all).abs() < 1e-6, "{n}: {} {all}", q.far(x, y));
            }
        }
        assert_eq!(Near::new(&[]).far(0.0, 0.0), f64::INFINITY);
    }
}

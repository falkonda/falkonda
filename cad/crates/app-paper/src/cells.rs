//! Squares laid over a view, so that only what is near has to be looked at.

use crate::tools::spread;
use crate::trace::Rect;
use kern_math::Vec2;

pub(crate) struct Cells { o: Vec2, h: f64, nx: usize, ny: usize, from: Vec<u32>, what: Vec<u32> }

impl Cells {
    /// Empty squares over an area, about `n` of them.
    pub(crate) fn new(area: &Rect, n: usize) -> Self {
        let (w, h) = (area.w().max(1e-9), area.h().max(1e-9));
        let n = n.clamp(16, 1 << 20) as f64;
        // long and narrow views still get squares
        let side = (w * h / n).sqrt().max(w.max(h) / 4096.0);
        let count = |x: f64| ((x / side).ceil() as usize).clamp(1, 4100);
        Self { o: area.min, h: side, nx: count(w), ny: count(h), from: vec![], what: vec![] }
    }
    fn col(&self, x: f64) -> usize { (((x - self.o.x) / self.h).max(0.0) as usize).min(self.nx - 1) }
    fn row(&self, y: f64) -> usize { (((y - self.o.y) / self.h).max(0.0) as usize).min(self.ny - 1) }
    fn cell(&self, p: Vec2) -> usize { self.row(p.y) * self.nx + self.col(p.x) }

    /// All squares a straight piece touches, made wider by `g`.
    pub(crate) fn walk(&self, a: Vec2, b: Vec2, g: f64, mut f: impl FnMut(usize)) {
        let (a, b) = if a.x <= b.x { (a, b) } else { (b, a) };
        let lean = if b.x > a.x { (b.y - a.y) / (b.x - a.x) } else { 0.0 };
        for x in self.col(a.x - g)..=self.col(b.x + g) {
            let l = self.o.x + x as f64 * self.h - g;
            let r = l + self.h + 2.0 * g;
            let p = if a.x >= l || x == 0 { a.y } else { a.y + lean * (l - a.x).min(b.x - a.x) };
            let q = if b.x <= r || x + 1 == self.nx { b.y } else { a.y + lean * (r - a.x).max(0.0) };
            for y in self.row(p.min(q) - g)..=self.row(p.max(q) + g) { f(y * self.nx + x); }
        }
    }
    /// All squares a triangle touches, made wider by `g`.
    pub(crate) fn fill(&self, t: &[Vec2; 3], g: f64, mut f: impl FnMut(usize)) {
        let b = Rect::of(*t);
        let (x0, x1) = (self.col(b.min.x - g), self.col(b.max.x + g));
        if x0 == x1 { for y in self.row(b.min.y - g)..=self.row(b.max.y + g) { f(y * self.nx + x0); } return; }
        for x in x0..=x1 {
            let l = if x == 0 { f64::NEG_INFINITY } else { self.o.x + x as f64 * self.h - g };
            let r = if x + 1 == self.nx { f64::INFINITY } else { self.o.x + (x + 1) as f64 * self.h + g };
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let (a, b) = if a.x <= b.x { (a, b) } else { (b, a) };
                if b.x < l || a.x > r { continue; }
                let d = b.x - a.x;
                let at = |x: f64| if d > 0.0 { a.y + (b.y - a.y) * ((x - a.x) / d) } else { a.y };
                let (p, q) = (if a.x >= l { a.y } else { at(l) }, if b.x <= r { b.y } else { at(r) });
                (lo, hi) = (lo.min(p).min(q), hi.max(p).max(q));
            }
            if lo <= hi { for y in self.row(lo - g)..=self.row(hi + g) { f(y * self.nx + x); } }
        }
    }

    /// Puts `n` things into the squares that `cover` names for each.
    pub(crate) fn put(&mut self, n: usize, cover: impl Fn(&Self, usize, &mut dyn FnMut(usize)) + Sync) {
        let bite = 512;
        let lists = spread(n.div_ceil(bite), 4, |k| { let mut v: Vec<(u32, u32)> = vec![]; for i in k * bite..((k + 1) * bite).min(n) { cover(self, i, &mut |c| v.push((c as u32, i as u32))); } v });
        let mut from = vec![0u32; self.nx * self.ny + 1];
        for l in &lists { for (c, _) in l { from[*c as usize + 1] += 1; } }
        for i in 1..from.len() { from[i] += from[i - 1]; }
        let mut what = vec![0; from[from.len() - 1] as usize];
        let mut next = from.clone();
        for l in &lists { for (c, i) in l { let k = &mut next[*c as usize]; what[*k as usize] = *i; *k += 1; } }
        (self.from, self.what) = (from, what);
    }
    pub(crate) fn at(&self, p: Vec2) -> &[u32] { self.of(self.cell(p)) }
    pub(crate) fn of(&self, c: usize) -> &[u32] { if self.from.is_empty() { &[] } else { &self.what[self.from[c] as usize..self.from[c + 1] as usize] } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_near_is_missed() {
        let mut s = 7u64;
        let mut r = || { s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (s >> 33) as f64 / (1u64 << 31) as f64 * 100.0 };
        let mut c = Cells::new(&Rect::new(0.0, 0.0, 100.0, 60.0), 900);
        let t: Vec<[Vec2; 3]> = (0..300).map(|_| [0; 3].map(|_| Vec2::new(r(), r() * 0.6))).collect();
        c.put(t.len(), |c, i, f| c.fill(&t[i], 0.0, f));
        let mut hits = 0;
        for _ in 0..3000 {
            let p = Vec2::new(r(), r() * 0.6);
            for (i, t) in t.iter().enumerate() {
                let side = |k: usize| (t[(k + 1) % 3] - t[k]).cross(p - t[k]);
                let inside = (0..3).all(|k| side(k) >= 0.0) || (0..3).all(|k| side(k) <= 0.0);
                if inside { hits += 1; assert!(c.at(p).contains(&(i as u32))); }
            }
        }
        assert!(hits > 3000);
        c.put(t.len(), |c, i, f| c.walk(t[i][0], t[i][1], 0.0, f));
        for (i, t) in t.iter().enumerate() { for k in 0..=50 { assert!(c.at(t[0].lerp(t[1], k as f64 / 50.0)).contains(&(i as u32))); } }
    }
}

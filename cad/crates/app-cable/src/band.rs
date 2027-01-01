//! Many equations of which each knows only its neighbours, solved in one go down and up.

/// How far an unknown can be from another one that it knows: two nodes of three numbers, and the rest of its own.
const WIDE: usize = 9;

/// A symmetric system. Row `i` holds what it has with `i - 8` to `i`.
pub struct Band { a: Vec<[f64; WIDE]>, pub b: Vec<f64> }

impl Band {
    pub fn new(n: usize) -> Self { Self { a: vec![[0.0; WIDE]; n], b: vec![0.0; n] } }
    pub fn clear(&mut self, damp: f64) { for r in &mut self.a { *r = [0.0; WIDE]; r[WIDE - 1] = damp; } self.b.fill(0.0); }
    /// Adds to the place `(i, j)`; whoever adds above the diagonal adds the same below, so only one half is kept.
    #[inline]
    pub fn add(&mut self, i: usize, j: usize, v: f64) { if j <= i && i - j < WIDE { self.a[i][WIDE - 1 - (i - j)] += v; } }
    /// This unknown stays 0.
    pub fn hold(&mut self, i: usize) {
        self.a[i] = [0.0; WIDE];
        self.a[i][WIDE - 1] = 1.0;
        self.b[i] = 0.0;
        for k in 1..WIDE { if let Some(r) = self.a.get_mut(i + k) { r[WIDE - 1 - k] = 0.0; } }
    }
    /// Leaves the answer in `b`. False if the system has none.
    pub fn solve(&mut self) -> bool { if !self.factor() { return false; } let mut b = std::mem::take(&mut self.b); self.with(&mut b); self.b = b; true }
    /// Makes it ready for [`Band::with`].
    pub fn factor(&mut self) -> bool {
        let n = self.a.len();
        for i in 0..n {
            let from = i.saturating_sub(WIDE - 1);
            for j in from..=i {
                let mut s = self.a[i][WIDE - 1 - (i - j)];
                for k in from.max(j.saturating_sub(WIDE - 1))..j { s -= self.a[i][WIDE - 1 - (i - k)] * self.a[j][WIDE - 1 - (j - k)]; }
                if i == j { if !(s > 0.0) { return false; } self.a[i][WIDE - 1] = s.sqrt(); } else { self.a[i][WIDE - 1 - (i - j)] = s / self.a[j][WIDE - 1]; }
            }
        }
        true
    }
    /// The answer to one more right side, once it is ready.
    pub fn with(&self, b: &mut [f64]) {
        let n = b.len();
        for i in 0..n {
            let mut s = b[i];
            for k in i.saturating_sub(WIDE - 1)..i { s -= self.a[i][WIDE - 1 - (i - k)] * b[k]; }
            b[i] = s / self.a[i][WIDE - 1];
        }
        for i in (0..n).rev() {
            let mut s = b[i];
            for k in i + 1..(i + WIDE).min(n) { s -= self.a[k][WIDE - 1 - (k - i)] * b[k]; }
            b[i] = s / self.a[i][WIDE - 1];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_goes_in_comes_out() {
        let n = 40;
        let mut m = Band::new(n);
        m.clear(3.0);
        let at = |i: usize, j: usize| if i == j { 3.0 + i as f64 } else { 1.0 / (1.0 + (i as f64 - j as f64).abs()) * if i.max(j) - i.min(j) < WIDE { 1.0 } else { 0.0 } };
        for i in 0..n { for j in 0..n { m.add(i, j, if i == j { i as f64 } else { at(i, j) }); } }
        let want: Vec<f64> = (0..n).map(|i| (i as f64 * 0.7).sin()).collect();
        for i in 0..n { m.b[i] = (0..n).map(|j| at(i, j) * want[j]).sum(); }
        assert!(m.solve());
        for i in 0..n { assert!((m.b[i] - want[i]).abs() < 1e-10); }
    }
}

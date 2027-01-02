//! How often a sum of things that are each a bit off comes out as what. Everything that is spread like a bell is taken together and stays
//! exact, also far out where only one in a million lies. The rest is added up on a fine grid, which is exact to the size of its cells.

use std::f64::consts::{PI, SQRT_2};

/// The share of a bell of width 1 that lies below `x`. Good to 1e-15, and far out to as many digits as there are.
pub fn below(x: f64) -> f64 { 0.5 * erfc(-x / SQRT_2) }

/// What is left of the bell above `x`, doubled for both sides: 1 − erf. A continued fraction far out, a series near the middle.
fn erfc(x: f64) -> f64 {
    if x < 0.0 { return 2.0 - erfc(-x); }
    if x < 2.5 {
        let (mut term, mut sum, mut n) = (x, x, 0.0);
        while term.abs() > 1e-17 * sum.abs() && n < 200.0 { n += 1.0; term *= -x * x / n; sum += term / (2.0 * n + 1.0); }
        return 1.0 - 2.0 / PI.sqrt() * sum;
    }
    if x > 38.0 { return 0.0; }
    let mut f = 0.0;
    for k in (1..=120).rev() { f = 0.5 * f64::from(k) / (x + f); }
    (-x * x).exp() / (PI.sqrt() * (x + f))
}

const CELLS: usize = 4096;

/// A sum: a bell around `mid`, and weights on a grid that is added to it.
#[derive(Clone, Debug)]
pub struct Law { pub mid: f64, /** One standard deviation of the bell. */ pub bell: f64, /** All else: its cells from `from` on, each `step` wide. Empty if there is nothing else. */ cells: Vec<f64>, from: f64, step: f64 }

impl Law {
    /// A bell and boxes: each box is as likely anywhere between −h and h. `plays` are what a pin does in its hole: it lies anywhere
    /// between −c and c, and c itself has a middle and a bell.
    pub fn new(mid: f64, bell: f64, boxes: &[f64], plays: &[(f64, f64)]) -> Self {
        let reach: f64 = boxes.iter().map(|h| h.abs()).sum::<f64>() + plays.iter().map(|(m, s)| (m + 6.0 * s).max(0.0)).sum::<f64>();
        if !(reach > 0.0) { return Self { mid, bell, cells: vec![], from: 0.0, step: 0.0 }; }
        let half = reach * (1.0 + 4.0 / CELLS as f64);
        let step = 2.0 * half / (CELLS - 1) as f64;
        let mut cells = vec![0.0; CELLS];
        // begins as nothing but 0, in the two cells beside it
        (cells[CELLS / 2 - 1], cells[CELLS / 2]) = (0.5, 0.5);
        for h in boxes { cells = spread(&cells, h.abs() / step); }
        for (m, s) in plays {
            let mut out = vec![0.0; CELLS];
            // below no play at all it is none: the pin does not go in, and that is counted elsewhere
            let n = if *s > 1e-9 * m.abs().max(1e-9) { 24 } else { 0 };
            let (mut all, mut list) = (0.0, vec![]);
            for k in -n..=n { let u = f64::from(k) / 4.0; let w = (-0.5 * u * u).exp(); all += w; list.push(((m + s * u).max(0.0), w)); }
            for (c, w) in list { for (o, i) in out.iter_mut().zip(spread(&cells, c / step)) { *o += w / all * i; } }
            cells = out;
        }
        Self { mid, bell, cells, from: -half, step }
    }
    /// How many of one come out below `x`.
    pub fn below(&self, x: f64) -> f64 {
        let one = |x: f64| if self.bell > 0.0 { below(x / self.bell) } else if x < 0.0 { 0.0 } else if x > 0.0 { 1.0 } else { 0.5 };
        if self.cells.is_empty() { return one(x - self.mid); }
        let sharp = self.bell < self.step;
        self.cells.iter().enumerate().filter(|c| *c.1 > 0.0).map(|(i, w)| {
            let off = x - self.mid - self.from - self.step * i as f64;
            // within a cell it is even
            w * if sharp { ((off / self.step) + 0.5).clamp(0.0, 1.0) } else { one(off) }
        }).sum::<f64>().clamp(0.0, 1.0)
    }
    /// How many come out above it. Not one minus the other, which would lose the last digits.
    pub fn above(&self, x: f64) -> f64 { let mut l = self.clone(); l.mid = -self.mid; l.cells.reverse(); l.below(-x) }
    /// Below what such a share of all lies.
    pub fn at(&self, share: f64) -> f64 {
        let r = 12.0 * self.bell - self.from + self.step;
        let (mut lo, mut hi) = (self.mid - r, self.mid + r);
        for _ in 0..70 { let m = 0.5 * (lo + hi); if self.below(m) < share { lo = m } else { hi = m } }
        0.5 * (lo + hi)
    }
    /// How close it lies at a place, for a curve of it.
    pub fn density(&self, x: f64, w: f64) -> f64 { (self.below(x + 0.5 * w) - self.below(x - 0.5 * w)) / w }
}

/// Adds something that is as likely anywhere between `h` cells left and right. What is at the rim of it counts by its share.
fn spread(c: &[f64], h: f64) -> Vec<f64> {
    if !(h > 1e-9) { return c.to_vec(); }
    let n = c.len();
    // the sum of all before a place between cells; linear within a cell
    let mut sum = Vec::with_capacity(n + 1);
    let mut s = 0.0;
    sum.push(0.0);
    for v in c { s += v; sum.push(s); }
    // and the sum of that, so that the mean over a cell is exact
    let mut twice = Vec::with_capacity(n + 1);
    let mut t = 0.0;
    twice.push(0.0);
    for k in 0..n { t += 0.5 * (sum[k] + sum[k + 1]); twice.push(t); }
    let f = |x: f64| if x <= 0.0 { 0.0 } else if x >= n as f64 { twice[n] + (x - n as f64) * s } else { let k = x as usize; let r = x - k as f64; twice[k] + r * sum[k] + 0.5 * r * r * (sum[k + 1] - sum[k]) };
    // the mean of (sum(x+h) − sum(x−h)) / 2h over the cell
    (0..n).map(|k| { let k = k as f64; ((f(k + 1.0 + h) - f(k + h)) - (f(k + 1.0 - h) - f(k - h))) / (2.0 * h) }).map(|v| v.max(0.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_bell_is_the_one_of_the_tables() {
        for (x, p) in [(0.0, 0.5), (1.0, 0.841_344_746_068_542_9), (-3.0, 1.349_898_031_630_094_6e-3), (-4.86, 5.869_4e-7), (-6.0, 9.865_876_450_376_946e-10), (-10.0, 7.619_853_024_160_525e-24)] { assert!((below(x) / p - 1.0).abs() < 1e-4, "{x}: {} {p}", below(x)); }
        assert!((below(1.0) - 0.841_344_746_068_542_9).abs() < 1e-14 && (below(-6.0) / 9.865_876_450_376_946e-10 - 1.0).abs() < 1e-12);
    }
    #[test]
    fn boxes_add_up_as_by_hand() {
        // two equal ones make a triangle, three a curve of squares
        let l = Law::new(0.0, 0.0, &[1.0, 1.0], &[]);
        for (x, p) in [(-2.0, 0.0), (-1.0, 0.125), (0.0, 0.5), (1.0, 0.875), (1.9, 1.0 - 0.01 / 8.0)] { assert!((l.below(x) - p).abs() < 1e-3, "{x}: {} {p}", l.below(x)); }
        let l = Law::new(5.0, 0.0, &[0.5, 0.5, 0.5], &[]);
        assert!((l.below(5.0 - 1.0) - 0.5f64.powi(3) / 6.0).abs() < 2e-4, "{}", l.below(4.0));
        // one box and a bell, against the integral
        let l = Law::new(0.0, 1.0, &[2.0], &[]);
        let n = 20000;
        let p = (0..n).map(|i| below(-1.0 - (-2.0 + 4.0 * (f64::from(i) + 0.5) / f64::from(n)))).sum::<f64>() / f64::from(n);
        assert!((l.below(-1.0) - p).abs() < 1e-6, "{} {p}", l.below(-1.0));
        assert!((l.above(1.0) - p).abs() < 1e-6);
        assert!((l.below(l.at(0.01)) - 0.01).abs() < 1e-9);
    }
    #[test]
    fn a_pin_in_its_hole() {
        // the play itself is 1 with no bell: then it is a box
        let (a, b) = (Law::new(0.0, 0.2, &[1.0], &[]), Law::new(0.0, 0.2, &[], &[(1.0, 0.0)]));
        for x in [-1.3, -0.9, 0.3] { assert!((a.below(x) - b.below(x)).abs() < 1e-3, "{x} {} {}", a.below(x), b.below(x)); }
        // its square is a third of the mean square of the play
        let l = Law::new(0.0, 0.0, &[], &[(1.0, 0.2)]);
        let var: f64 = l.cells.iter().enumerate().map(|(i, w)| w * (l.from + l.step * i as f64).powi(2)).sum();
        assert!((var - (1.0 + 0.04) / 3.0).abs() < 1e-3, "{var}");
    }
}

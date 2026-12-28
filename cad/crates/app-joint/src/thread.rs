//! One way through joints without any loop: a symmetric table that is known by two short rows for each number, and split and solved in as
//! many steps as there are numbers, however many that are.
//!
//! Joint `i` turns everything behind it, so what a pull at the end feels of the joints `i` and `j` together only depends on `i` through one
//! direction and on `j`, the later one, through another: `q[i] · v[j]`. On the diagonal 1 is added when it is split.

use kern_math::Vec3;

#[derive(Clone, Debug, Default)]
pub struct Thread {
    /// In the order of the way: the number that is there, and its two directions.
    pub var: Vec<usize>,
    pub q: Vec<Vec3>,
    pub v: Vec<Vec3>,
    // split: for each free place its place among the free numbers, its pivot and what it leaves for later ones
    at: Vec<usize>,
    l: Vec<f64>,
    g: Vec<Vec3>,
    w: Vec<Vec3>,
}

impl Thread {
    /// The table times `s`, and how large the numbers were that were added up for that.
    pub fn bend(&self, s: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let (mut out, mut all) = (vec![0.0; s.len()], vec![0.0; s.len()]);
        let size = |a: Vec3, b: Vec3| (a.x * b.x).abs() + (a.y * b.y).abs() + (a.z * b.z).abs();
        let abs = |a: Vec3| Vec3::new(a.x.abs(), a.y.abs(), a.z.abs());
        let (mut t, mut most) = (Vec3::ZERO, Vec3::ZERO);
        for ((&i, q), v) in self.var.iter().zip(&self.q).zip(&self.v) {
            t = t + *q * s[i];
            most = most + abs(*q * s[i]);
            out[i] = v.dot(t);
            all[i] = size(*v, most);
        }
        (t, most) = (Vec3::ZERO, Vec3::ZERO);
        for ((&i, q), v) in self.var.iter().zip(&self.q).zip(&self.v).rev() {
            out[i] += q.dot(t);
            all[i] += size(*q, most);
            t = t + *v * s[i];
            most = most + abs(*v * s[i]);
        }
        (out, all)
    }
    /// Splits the rows of the `free` numbers with only a `part` of the table. `false` if that is not positive.
    pub fn factor(&mut self, free: &[usize], part: f64) -> bool {
        let mut place = vec![usize::MAX; self.var.len()];
        for (a, &i) in free.iter().enumerate() { place[i] = a; }
        for l in [&mut self.g, &mut self.w] { l.clear(); }
        (self.at.clear(), self.l.clear());
        let mut s = [Vec3::ZERO; 3];
        for ((&i, q), v) in self.var.iter().zip(&self.q).zip(&self.v) {
            if place[i] == usize::MAX { continue; }
            let (q, sv) = (*q * part, s[0] * v.x + s[1] * v.y + s[2] * v.z);
            let whole = 1.0 + q.dot(*v);
            let d = whole - v.dot(sv);
            if !(d > 1e-15 * whole.abs() && d.is_finite()) { return false; }
            let l = d.sqrt();
            let g = (q - sv) / l;
            for (s, f) in s.iter_mut().zip([g.x, g.y, g.z]) { *s = *s + g * f; }
            self.at.push(place[i]);
            self.l.push(l);
            self.g.push(g);
            self.w.push(*v);
        }
        true
    }
    /// How many numbers were free when it was split.
    pub fn free(&self) -> usize { self.at.len() }
    /// The first half of solving.
    pub fn forward(&self, x: &mut [f64]) {
        let mut t = Vec3::ZERO;
        for (((&a, l), g), v) in self.at.iter().zip(&self.l).zip(&self.g).zip(&self.w) { x[a] = (x[a] - v.dot(t)) / l; t = t + *g * x[a]; }
    }
    /// Solves with what [`Thread::factor`] left.
    pub fn solve(&self, x: &mut [f64]) {
        self.forward(x);
        let mut u = Vec3::ZERO;
        for (((&a, l), g), v) in self.at.iter().zip(&self.l).zip(&self.g).zip(&self.w).rev() { x[a] = (x[a] - g.dot(u)) / l; u = u + *v * x[a]; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dense;

    /// The same as with the whole table.
    #[test]
    fn as_good_as_the_whole_table() {
        let n = 37;
        let mut x = 9u64;
        let mut rnd = || { x = x * 16807 % 2_147_483_647; x as f64 / 2_147_483_647.0 - 0.5 };
        let mut t = Thread { var: (0..n).map(|i| (i * 5 + 3) % n).collect(), ..Thread::default() };
        for _ in 0..n { t.v.push(Vec3::new(rnd(), rnd(), rnd())); }
        // a pull a hundred times as heavy, and a little bend
        t.q = t.v.iter().map(|v| *v * 100.0 + Vec3::new(rnd(), rnd(), rnd()) * 0.05).collect();
        let mut full = vec![0.0; n * n];
        for a in 0..n { for b in a..n { let (i, j) = (t.var[a], t.var[b]); let h = t.q[a].dot(t.v[b]); (full[i * n + j], full[j * n + i]) = (h, h); } }
        let s: Vec<f64> = (0..n).map(|_| rnd()).collect();
        for (i, m) in t.bend(&s).0.iter().enumerate() { assert!((m - dense::dot(&full[i * n..i * n + n], &s)).abs() < 1e-11); }
        // some numbers are held
        let free: Vec<usize> = (0..n).filter(|i| i % 7 != 2).collect();
        let k = free.len();
        let mut half: Vec<f64> = (0..k * k).map(|i| 0.7 * full[free[i / k] * n + free[i % k]] + if i / k == i % k { 1.0 } else { 0.0 }).collect();
        assert!(dense::factor(&mut half, k).is_ok() && t.factor(&free, 0.7) && t.free() == k);
        let b: Vec<f64> = (0..k).map(|_| rnd()).collect();
        let (mut p, mut q) = (b.clone(), b);
        dense::solve(&half, k, &mut p);
        t.solve(&mut q);
        for (p, q) in p.iter().zip(&q) { assert!((p - q).abs() < 1e-10, "{p} {q}"); }
        // bent too far the wrong way it is told
        t.q[20] = t.v[20] * -50.0;
        assert!(!t.factor(&free, 1.0));
    }
}

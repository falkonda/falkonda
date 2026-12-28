//! How everything bends: a symmetric table for all numbers that are pulled at, of which each has 1 on the diagonal.
//!
//! It has two parts. The soft one says what the pull does, and a step that would go too far takes only a part of it. The firm one holds
//! the loops and is never made less.

use crate::dense;
use crate::many::{Many, half};
use crate::thread::Thread;

#[derive(Clone, Debug)]
pub enum Table {
    /// All against all.
    Full(Full),
    /// A single way without loops.
    Thread(Thread),
    /// Very many numbers, of which each only has to do with few others.
    Many(Box<Many>),
}

#[derive(Clone, Debug, Default)]
pub struct Full {
    n: usize,
    soft: Vec<f64>,
    firm: Vec<f64>,
    /// Split into halves for the free ones, and how many those are.
    cut: Vec<f64>,
    free: usize,
}

impl Table {
    pub fn full(n: usize) -> Self { Self::Full(Full { n, ..Full::default() }) }
    /// Empties it.
    pub fn clear(&mut self) {
        match self {
            Self::Full(t) => for l in [&mut t.soft, &mut t.firm] { l.clear(); l.resize(t.n * t.n, 0.0); },
            Self::Thread(_) => (),
            Self::Many(t) => for l in t.soft.iter_mut().chain(&mut t.firm) { l.fill(0.0); },
        }
    }
    /// Adds to what two numbers of a set have to do with each other. Each is told by itself and by its place in the set.
    pub fn add(&mut self, set: usize, a: (usize, usize), b: (usize, usize), soft: f64, firm: f64) {
        match self {
            Self::Full(t) => { let at = a.0.max(b.0) * t.n + a.0.min(b.0); t.soft[at] += soft; t.firm[at] += firm; }
            Self::Thread(_) => (),
            Self::Many(t) => { let at = half(a.1, b.1); t.soft[set][at] += soft; t.firm[set][at] += firm; }
        }
    }

    /// The soft part times `s`, and how large the numbers were that were added up for that.
    pub fn bend(&self, s: &[f64]) -> (Vec<f64>, Vec<f64>) {
        match self {
            Self::Thread(t) => t.bend(s),
            Self::Many(t) => t.bend(s),
            Self::Full(t) => {
                let (mut out, mut all) = (vec![0.0; t.n], vec![0.0; t.n]);
                for i in 0..t.n {
                    for (j, f) in t.soft[i * t.n..=i * t.n + i].iter().enumerate() {
                        let (p, q) = (f * s[j], f * s[i]);
                        (out[i], all[i]) = (out[i] + p, all[i] + p.abs());
                        if i != j { (out[j], all[j]) = (out[j] + q, all[j] + q.abs()); }
                    }
                }
                (out, all)
            }
        }
    }

    /// Splits the rows of the `free` numbers with only a `part` of what is soft and so much of what is `firm`. `false` if that is not
    /// positive.
    pub fn factor(&mut self, free: &[usize], part: f64, firm: f64) -> bool {
        match self {
            Self::Thread(t) => t.factor(free, part),
            Self::Many(t) => t.factor(free, part, firm),
            Self::Full(t) => {
                let (n, k) = (t.n, free.len());
                t.cut.clear();
                t.cut.resize(k * k, 0.0);
                t.free = k;
                for (a, &i) in free.iter().enumerate() {
                    let (to, soft, hold) = (&mut t.cut[a * k..=a * k + a], &t.soft[i * n..=i * n + i], &t.firm[i * n..=i * n + i]);
                    for (to, &j) in to.iter_mut().zip(free) { *to = part * soft[j] + firm * hold[j]; }
                    to[a] += 1.0;
                }
                dense::factor(&mut t.cut, k).is_ok()
            }
        }
    }
    /// How many numbers were free when it was split.
    pub fn free(&self) -> usize { match self { Self::Full(t) => t.free, Self::Thread(t) => t.free(), Self::Many(t) => t.free() } }
    /// The first half of solving. In which order the answer comes is not told.
    pub fn forward(&self, x: &mut [f64]) {
        match self {
            Self::Full(t) => { let k = t.free; for i in 0..k { x[i] = (x[i] - dense::dot(&t.cut[i * k..i * k + i], &x[..i])) / t.cut[i * k + i]; } }
            Self::Thread(t) => t.forward(x),
            Self::Many(t) => t.forward(x),
        }
    }
    /// Solves with what was split last.
    pub fn solve(&self, x: &mut [f64]) { match self { Self::Full(t) => dense::solve(&t.cut, t.free, x), Self::Thread(t) => t.solve(x), Self::Many(t) => t.solve(x) } }
}

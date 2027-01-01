//! Small square matrices of complex numbers.

use ecad_sim::Complex;

pub const ZERO: Complex = Complex::new(0.0, 0.0);
pub const ONE: Complex = Complex::new(1.0, 0.0);

/// Row by row.
#[derive(Clone, PartialEq, Debug)]
pub struct Square {
    pub size: usize,
    pub values: Vec<Complex>,
}

impl Square {
    pub fn zero(size: usize) -> Square {
        Square { size, values: vec![ZERO; size * size] }
    }

    pub fn one(size: usize) -> Square {
        Square::from_fn(size, |i, j| if i == j { ONE } else { ZERO })
    }

    pub fn from_fn(size: usize, of: impl Fn(usize, usize) -> Complex) -> Square {
        Square { size, values: (0..size * size).map(|k| of(k / size, k % size)).collect() }
    }

    pub fn at(&self, row: usize, column: usize) -> Complex {
        self.values[row * self.size + column]
    }

    pub fn at_mut(&mut self, row: usize, column: usize) -> &mut Complex {
        &mut self.values[row * self.size + column]
    }

    pub fn plus(&self, other: &Square) -> Square {
        let values = self.values.iter().zip(&other.values).map(|(&a, &b)| a + b).collect();
        Square { size: self.size, values }
    }

    pub fn minus(&self, other: &Square) -> Square {
        let values = self.values.iter().zip(&other.values).map(|(&a, &b)| a - b).collect();
        Square { size: self.size, values }
    }

    pub fn scaled(&self, by: Complex) -> Square {
        Square { size: self.size, values: self.values.iter().map(|&v| v * by).collect() }
    }

    pub fn times(&self, other: &Square) -> Square {
        let mut out = Square::zero(self.size);
        product(self.size, &self.values, &other.values, &mut out.values);
        out
    }

    /// The one that gives [`Square::one`] together with this one. `None` if there is none.
    pub fn inverse(&self) -> Option<Square> {
        let n = self.size;
        let (mut a, mut out) = (self.clone(), Square::one(n));
        for k in 0..n {
            let size = |r: usize| a.at(r, k).magnitude();
            let pivot = (k..n).max_by(|&i, &j| size(i).total_cmp(&size(j)))?;
            if size(pivot) < 1e-300 {
                return None;
            }
            for j in 0..n {
                a.values.swap(k * n + j, pivot * n + j);
                out.values.swap(k * n + j, pivot * n + j);
            }
            let by = ONE / a.at(k, k);
            for j in 0..n {
                *a.at_mut(k, j) = a.at(k, j) * by;
                *out.at_mut(k, j) = out.at(k, j) * by;
            }
            for i in (0..n).filter(|&i| i != k) {
                let factor = a.at(i, k);
                if factor == ZERO {
                    continue;
                }
                for j in 0..n {
                    let (from_a, from_out) = (a.at(k, j), out.at(k, j));
                    *a.at_mut(i, j) -= factor * from_a;
                    *out.at_mut(i, j) -= factor * from_out;
                }
            }
        }
        Some(out)
    }

    /// `e` to the power of this one.
    pub fn exp(&self) -> Square {
        let largest = self.values.iter().map(|v| v.magnitude()).fold(0.0, f64::max);
        // Halved until the series needs few terms, and squared as often.
        let halvings = (largest * self.size as f64 * 4.0).log2().ceil().max(0.0) as i32;
        let small = self.scaled(Complex::new(0.5f64.powi(halvings), 0.0));
        let (mut term, mut sum) = (Square::one(self.size), Square::one(self.size));
        // Goes to and fro with the others, as this is done very often.
        let mut next = Square::zero(self.size);
        for k in 1..=10 {
            product(self.size, &term.values, &small.values, &mut next.values);
            let by = Complex::new(1.0 / f64::from(k), 0.0);
            next.values.iter_mut().for_each(|v| *v = *v * by);
            std::mem::swap(&mut term, &mut next);
            sum.values.iter_mut().zip(&term.values).for_each(|(s, &t)| *s += t);
        }
        for _ in 0..halvings {
            product(self.size, &sum.values, &sum.values, &mut next.values);
            std::mem::swap(&mut sum, &mut next);
        }
        sum
    }
}

/// `a` times `b`, each with `n` rows.
fn product(n: usize, a: &[Complex], b: &[Complex], out: &mut [Complex]) {
    match n {
        2 => product_of::<2>(a, b, out),
        // Two tracks beside each other, and three and four.
        4 => product_of::<4>(a, b, out),
        6 => product_of::<6>(a, b, out),
        8 => product_of::<8>(a, b, out),
        _ => {
            out.fill(ZERO);
            for (a, out) in a.chunks_exact(n).zip(out.chunks_exact_mut(n)) {
                for (&a, b) in a.iter().zip(b.chunks_exact(n)).filter(|(a, _)| **a != ZERO) {
                    out.iter_mut().zip(b).for_each(|(o, &b)| *o += a * b);
                }
            }
        }
    }
}

/// The same for a number of rows that is known beforehand, which is much quicker.
fn product_of<const N: usize>(a: &[Complex], b: &[Complex], out: &mut [Complex]) {
    let (a, b, out) = (a.as_chunks::<N>().0, b.as_chunks::<N>().0, out.as_chunks_mut::<N>().0);
    for (a, out) in a.iter().zip(out) {
        let mut row = [ZERO; N];
        for (&a, b) in a.iter().zip(b) {
            if a != ZERO {
                for (o, &b) in row.iter_mut().zip(b) {
                    *o += a * b;
                }
            }
        }
        *out = row;
    }
}

pub fn sqrt(v: Complex) -> Complex {
    let size = v.magnitude();
    let re = ((size + v.re) / 2.0).max(0.0).sqrt();
    let im = ((size - v.re) / 2.0).max(0.0).sqrt();
    Complex::new(re, if v.im < 0.0 { -im } else { im })
}

pub fn exp(v: Complex) -> Complex {
    let size = v.re.exp();
    Complex::new(size * v.im.cos(), size * v.im.sin())
}

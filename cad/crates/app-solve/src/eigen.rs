//! The lowest numbers of a pair of large matrices, `A x = t B x`, and what belongs to them: own frequencies and loads that buckle.
//!
//! Many directions are improved together, each with a hint of where to go and with where it came from (LOBPCG, Knyazev 2001).
//! The matrices are only ever asked what they do to a movement.
use rayon::prelude::*;

pub type V = Vec<[f64; 3]>;
/// What a matrix does to a movement.
pub type Does<'a> = dyn Fn(&[[f64; 3]], &mut [[f64; 3]]) + 'a;
const BIT: usize = 4096;

/// Eigenvalues and ways of a small symmetric matrix (Jacobi), the smallest first.
pub fn small(mut a: Vec<Vec<f64>>) -> Vec<(f64, Vec<f64>)> {
    let n = a.len();
    let mut v: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| f64::from(u8::from(i == j))).collect()).collect();
    for _ in 0..60 {
        let off: f64 = (0..n).flat_map(|i| (0..i).map(move |j| (i, j))).map(|(i, j)| a[i][j] * a[i][j]).sum();
        let all: f64 = (0..n).map(|i| a[i][i] * a[i][i]).sum();
        if off <= 1e-30 * all { break; }
        for p in 0..n { for q in p + 1..n {
            if a[p][q] == 0.0 { continue; }
            let t = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = t.signum() / (t.abs() + (t * t + 1.0).sqrt());
            let t = if t == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in a.iter_mut() { let (x, y) = (row[p], row[q]); row[p] = c * x - s * y; row[q] = s * x + c * y; }
            for k in 0..n { let (x, y) = (a[p][k], a[q][k]); a[p][k] = c * x - s * y; a[q][k] = s * x + c * y; }
            for row in v.iter_mut() { let (x, y) = (row[p], row[q]); row[p] = c * x - s * y; row[q] = s * x + c * y; }
        } }
    }
    let mut o: Vec<(f64, Vec<f64>)> = (0..n).map(|i| (a[i][i], (0..n).map(|k| v[k][i]).collect())).collect();
    o.sort_by(|a, b| a.0.total_cmp(&b.0));
    o
}

/// All products of two lists of movements.
fn gram(a: &[&V], b: &[&V]) -> Vec<Vec<f64>> {
    let n = a.first().map_or(0, |v| v.len());
    let w = b.len();
    let sum = (0..n.div_ceil(BIT)).into_par_iter().map(|k| {
        let r = k * BIT..((k + 1) * BIT).min(n);
        let mut o = vec![0.0; a.len() * w];
        for (i, a) in a.iter().enumerate() { for (j, b) in b.iter().enumerate() { o[i * w + j] = a[r.clone()].iter().zip(&b[r.clone()]).map(|(a, b)| a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).sum(); } }
        o
    }).collect::<Vec<_>>().into_iter().fold(vec![0.0; a.len() * w], |mut s, o| { for (s, o) in s.iter_mut().zip(o) { *s += o; } s });
    (0..a.len()).map(|i| sum[i * w..(i + 1) * w].to_vec()).collect()
}
/// A new movement for each list of shares.
fn blend(of: &[&V], shares: &[Vec<f64>]) -> Vec<V> {
    let n = of.first().map_or(0, |v| v.len());
    shares.iter().map(|c| {
        let mut o = vec![[0.0; 3]; n];
        o.par_chunks_mut(BIT).enumerate().for_each(|(k, o)| for (v, c) in of.iter().zip(c) { if *c != 0.0 { for (o, v) in o.iter_mut().zip(&v[k * BIT..]) { for q in 0..3 { o[q] += c * v[q]; } } } });
        o
    }).collect()
}
/// Takes the part along `y` out of `x`; `by` is `B y`, and `y` is square and one long in `B`.
fn without(x: &mut [V], y: &[V], by: &[V]) {
    if y.is_empty() || x.is_empty() { return; }
    let (yr, br): (Vec<&V>, Vec<&V>) = (y.iter().collect(), by.iter().collect());
    let c = gram(&x.iter().collect::<Vec<_>>(), &br);
    for (x, c) in x.iter_mut().zip(blend(&yr, &c)) { x.par_iter_mut().zip(&c).for_each(|(x, c)| for q in 0..3 { x[q] -= c[q]; }); }
}
/// Makes movements square to each other and one long in `B`. Those that say nothing new are dropped.
pub fn square(x: &[V], b: &Does) -> (Vec<V>, Vec<V>) {
    if x.is_empty() { return (vec![], vec![]); }
    let bx: Vec<V> = x.iter().map(|x| { let mut y = vec![[0.0; 3]; x.len()]; b(x, &mut y); y }).collect();
    let (xr, br): (Vec<&V>, Vec<&V>) = (x.iter().collect(), bx.iter().collect());
    let c = shares(&gram(&xr, &br), 1e-12);
    (blend(&xr, &c), blend(&br, &c))
}
/// Shares that make movements with these products square to each other and one long.
fn shares(g: &[Vec<f64>], small_: f64) -> Vec<Vec<f64>> {
    let n = g.len();
    let d: Vec<f64> = (0..n).map(|i| if g[i][i] > 0.0 { 1.0 / g[i][i].sqrt() } else { 0.0 }).collect();
    let e = small((0..n).map(|i| (0..n).map(|j| (g[i][j] + g[j][i]) / 2.0 * d[i] * d[j]).collect()).collect());
    let top = e.last().map_or(0.0, |e| e.0);
    e.into_iter().filter(|e| e.0 > small_ * top).map(|(v, w)| (0..n).map(|i| w[i] * d[i] / v.sqrt()).collect()).collect()
}

/// What to look for.
pub struct Look<'a> {
    pub a: &'a Does<'a>, pub b: &'a Does<'a>, /** About what `A` undoes; for loads that buckle, about what `B` does. */ pub hint: &'a dyn Fn(&[[f64; 3]]) -> V,
    /** Movements to leave out, square to each other and one long in `B`, and `B` times them. */ pub known: (Vec<V>, Vec<V>),
    pub want: usize, /** How little the numbers may still change, as a share. */ pub still: f64, /** Numbers closer to nothing than this need not be known well. */ pub far: f64, pub most: usize,
}
/// The lowest ones, beginning from `x`. `hear` gets how far it is and says whether to go on.
pub fn lowest(l: &Look, mut x: Vec<V>, hear: &mut dyn FnMut(f64) -> bool) -> Option<Vec<(f64, V)>> {
    let does = |f: &Does, x: &[V]| -> Vec<V> { x.iter().map(|x| { let mut y = vec![[0.0; 3]; x.len()]; f(x, &mut y); y }).collect() };
    without(&mut x, &l.known.0, &l.known.1);
    let (mut x, mut bx) = square(&x, l.b);
    if x.is_empty() { return Some(vec![]); }
    let mut ax = does(l.a, &x);
    let many = x.len();
    let (mut p, mut ap, mut bp): (Vec<V>, Vec<V>, Vec<V>) = (vec![], vec![], vec![]);
    let mut t: Vec<f64> = vec![];
    let mut calm = 0;
    let mut worst = 1f64;
    for round in 0..l.most {
        if round == 0 {
            let e = small(gram(&x.iter().collect::<Vec<_>>(), &ax.iter().collect::<Vec<_>>()));
            let c: Vec<Vec<f64>> = e.iter().map(|e| e.1.clone()).collect();
            t = e.iter().map(|e| e.0).collect();
            (x, ax, bx) = (blend(&x.iter().collect::<Vec<_>>(), &c), blend(&ax.iter().collect::<Vec<_>>(), &c), blend(&bx.iter().collect::<Vec<_>>(), &c));
        }
        if !hear((worst.ln() / l.still.ln()).clamp(0.0, 1.0)) { return None; }
        let mut w: Vec<V> = (0..x.len()).map(|i| { let mut r = ax[i].clone(); r.par_iter_mut().zip(&bx[i]).for_each(|(r, b)| for q in 0..3 { r[q] -= t[i] * b[q]; }); (l.hint)(&r) }).collect();
        without(&mut w, &l.known.0, &l.known.1);
        without(&mut w, &x, &bx);
        let (w, bw) = square(&w, l.b);
        let aw = does(l.a, &w);
        let s: Vec<&V> = x.iter().chain(&w).chain(&p).collect();
        let sa: Vec<&V> = ax.iter().chain(&aw).chain(&ap).collect();
        let sb: Vec<&V> = bx.iter().chain(&bw).chain(&bp).collect();
        let (ga, gb) = (gram(&s, &sa), gram(&s, &sb));
        let c = shares(&gb, 1e-10);
        let n = c.len();
        let half: Vec<Vec<f64>> = c.iter().map(|c| (0..s.len()).map(|j| (0..s.len()).map(|i| c[i] * (ga[i][j] + ga[j][i]) / 2.0).sum()).collect()).collect();
        let e = small((0..n).map(|i| (0..n).map(|j| (0..s.len()).map(|k| half[i][k] * c[j][k]).sum()).collect()).collect());
        let e = &e[..many.min(n)];
        let cx: Vec<Vec<f64>> = e.iter().map(|(_, v)| (0..s.len()).map(|k| (0..n).map(|i| v[i] * c[i][k]).sum()).collect()).collect();
        // the way it came: the same without the share of where it was
        let cp: Vec<Vec<f64>> = cx.iter().map(|c| c.iter().enumerate().map(|(k, v)| if k < x.len() { 0.0 } else { *v }).collect()).collect();
        let new: Vec<f64> = e.iter().map(|e| e.0).collect();
        let next = (blend(&s, &cx), blend(&sa, &cx), blend(&sb, &cx), blend(&s, &cp), blend(&sa, &cp), blend(&sb, &cp));
        // a number that is nothing against the others is not looked at closely
        let floor = new.iter().fold(0f64, |a, v| a.max(v.abs())) * 1e-7;
        worst = new.iter().zip(&t).take(l.want).map(|(a, b)| { let d = (a - b).abs(); if a.abs().max(b.abs()) < l.far { d / l.far * l.still / 0.1 } else { d / a.abs().max(floor).max(1e-300) } }).fold(0.0, f64::max).clamp(1e-300, 1.0);
        (x, ax, bx, p, ap, bp) = next;
        t = new;
        calm = if worst < l.still { calm + 1 } else { 0 };
        if calm == 2 { break; }
    }
    Some(t.into_iter().zip(x).take(l.want).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A string of springs and weights: its frequencies are known.
    #[test]
    fn springs() {
        let n = 200;
        let a = |x: &[[f64; 3]], y: &mut [[f64; 3]]| for i in 0..n { for c in 0..3 { let k = [1.0, 1.7, 2.9][c]; y[i][c] = k * (2.0 * x[i][c] - if i > 0 { x[i - 1][c] } else { 0.0 } - if i + 1 < n { x[i + 1][c] } else { 0.0 }); } };
        let b = |x: &[[f64; 3]], y: &mut [[f64; 3]]| y.copy_from_slice(x);
        let start = (0..8).map(|k| (0..n).map(|i| std::array::from_fn(|c| ((i * (k * 7 + 3) + c * 11 + k) as f64 * 0.37).sin())).collect()).collect();
        // solved exactly along the string
        let hint = |r: &[[f64; 3]]| -> V { let mut o = r.to_vec(); for c in 0..3 { let k = [1.0, 1.7, 2.9][c]; let mut d = vec![2.0; n]; for i in 1..n { let m = 1.0 / d[i - 1]; d[i] -= m; let q = o[i - 1][c]; o[i][c] += m * q; } o[n - 1][c] /= d[n - 1]; for i in (0..n - 1).rev() { let q = o[i + 1][c]; o[i][c] = (o[i][c] + q) / d[i]; } for v in &mut o { v[c] /= k; } } o };
        let got = lowest(&Look { a: &a, b: &b, hint: &hint, known: (vec![], vec![]), want: 5, still: 1e-9, far: 0.0, most: 60 }, start, &mut |_| true).unwrap();
        let mut want: Vec<f64> = [1.0, 1.7, 2.9].iter().flat_map(|k| (1..6).map(move |m| k * 4.0 * (m as f64 * std::f64::consts::PI / (2.0 * (n as f64 + 1.0))).sin().powi(2))).collect();
        want.sort_by(f64::total_cmp);
        for (g, w) in got.iter().zip(&want) { assert!((g.0 / w - 1.0).abs() < 1e-6, "{} {w}", g.0); }
    }
}

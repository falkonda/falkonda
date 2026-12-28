//! Small full matrices: what a few rows leave free, and motions that hold as much as possible still.

pub fn dot(a: &[f64], b: &[f64]) -> f64 { a.iter().zip(b).map(|(a, b)| a * b).sum() }
/// `f·a + g·b`
pub fn mixed(a: &[f64], b: &[f64], f: f64, g: f64) -> Vec<f64> { a.iter().zip(b).map(|(a, b)| f * a + g * b).collect() }
/// Makes it `f` times as long.
fn scale(a: &mut [f64], f: f64) { for a in a { *a *= f; } }
/// Takes `f` times `b` out of `a`.
fn take(a: &mut [f64], b: &[f64], f: f64) { for (a, b) in a.iter_mut().zip(b) { *a -= f * b; } }

/// Brings rows to a shape where each has a leading 1 that is alone in its column. Leading ones are only in the first `lead`
/// columns, and rows with nothing there are dropped. Gives each row with the column of its 1.
pub fn echelon(rows: impl IntoIterator<Item = Vec<f64>>, lead: usize) -> Vec<(Vec<f64>, usize)> {
    let mut rows: Vec<Vec<f64>> = rows.into_iter().filter_map(|mut r| {
        let l = dot(&r[..lead], &r[..lead]).sqrt();
        (l > 1e-9).then(|| { scale(&mut r, 1.0 / l); r })
    }).collect();
    let mut out: Vec<(usize, usize)> = vec![];
    loop {
        let (mut big, mut best) = (1e-6, None);
        for (i, r) in rows.iter().enumerate().filter(|(i, _)| !out.iter().any(|o| o.0 == *i)) {
            for (j, v) in r[..lead].iter().enumerate() { if v.abs() > big * (1.0 + 1e-9) { big = v.abs(); best = Some((i, j)); } }
        }
        let Some((i, j)) = best else { break };
        out.push((i, j));
        let mut p = std::mem::take(&mut rows[i]);
        let f = 1.0 / p[j];
        scale(&mut p, f);
        for r in rows.iter_mut().filter(|r| !r.is_empty()) { let f = r[j]; if f.abs() >= 1e-14 { take(r, &p, f); } }
        rows[i] = p;
    }
    out.into_iter().map(|(i, j)| (std::mem::take(&mut rows[i]), j)).collect()
}

/// All motions of `k` free numbers that every row turns to nothing.
pub fn null(rows: impl IntoIterator<Item = Vec<f64>>, k: usize) -> Vec<Vec<f64>> {
    let e = echelon(rows, k);
    (0..k).filter(|f| !e.iter().any(|(_, j)| j == f)).map(|f| {
        let mut v = vec![0.0; k];
        v[f] = 1.0;
        for (r, j) in &e { v[*j] = -r[f]; }
        v
    }).collect()
}

/// Solves a small full system. Each row ends with its right side. `None` when there is no single answer.
fn solved(mut m: Vec<Vec<f64>>) -> Option<Vec<f64>> {
    let n = m.len();
    for j in 0..n {
        let mut p = j;
        for i in j + 1..n { if m[i][j].abs() > m[p][j].abs() { p = i; } }
        if !(m[p][j].abs() > 1e-12) { return None; }
        m.swap(j, p);
        let r = std::mem::take(&mut m[j]);
        for q in m.iter_mut().filter(|q| !q.is_empty()) { let f = q[j] / r[j]; if f != 0.0 { take(&mut q[j..], &r[j..], f); } }
        m[j] = r;
    }
    Some(m.iter().enumerate().map(|(i, r)| r[n] / r[i]).collect())
}

/// Adds a motion to a set of square ones if it says something new.
pub fn apart(base: &mut Vec<Vec<f64>>, w: &[f64]) -> bool {
    let mut u = w.to_vec();
    let all = dot(&u, &u).sqrt();
    for _ in 0..2 { for b in base.iter() { let f = dot(b, &u); take(&mut u, b, f); } }
    let l = dot(&u, &u).sqrt();
    if !(l > 1e-5 * all) { return false; }
    scale(&mut u, 1.0 / l);
    base.push(u);
    true
}

/// The motions of `k` free numbers that move a picked thing while others are held still, one after the other.
pub struct Holder {
    k: usize,
    /// How many motions are left. Each is a row of `w`, and `g` tells how much it moves the picked thing.
    left: usize,
    w: Vec<f64>,
    g: Vec<f64>,
    /// How much each moves what is to be held.
    c: Vec<f64>,
    old: (Vec<f64>, Vec<f64>),
}

impl Holder {
    pub fn new(k: usize) -> Self { Self { k, left: k, w: vec![0.0; k * k], g: vec![0.0; k], c: vec![0.0; k], old: Default::default() } }

    /// Lets go of everything and picks the thing that `row` speaks about.
    pub fn pick(&mut self, row: &[f64]) {
        self.left = self.k;
        self.w.fill(0.0);
        for i in 0..self.k { self.w[i * self.k + i] = 1.0; }
        self.g.copy_from_slice(row);
        scale(&mut self.g, 1.0 / dot(row, row).sqrt());
    }
    pub fn left(&self) -> usize { self.left }

    /// Holds all these rows still, or none of them if that would stop the picked thing.
    pub fn hold(&mut self, rows: &[Vec<f64>]) -> bool {
        if let [r] = rows { return self.hold_one(r); }
        let left = self.left;
        self.old.0.clone_from(&self.w);
        self.old.1.clone_from(&self.g);
        if rows.iter().all(|r| self.hold_one(r)) { return true; }
        self.left = left;
        self.w.clone_from(&self.old.0);
        self.g.clone_from(&self.old.1);
        false
    }
    fn hold_one(&mut self, r: &[f64]) -> bool {
        let (k, d) = (self.k, self.left);
        let mut p = 0;
        for i in 0..d { self.c[i] = dot(&self.w[i * k..(i + 1) * k], r); if self.c[i].abs() > self.c[p].abs() { p = i; } }
        let by = self.c[p];
        if by.abs() < 1e-7 * dot(r, r).sqrt() { return true; }
        if d == 1 { return false; }
        let gp = self.g[p];
        if !(0..d).any(|i| i != p && (self.g[i] - self.c[i] / by * gp).abs() >= 1e-6) { return false; }
        // the one that would move it goes, and the others each take as much of it as brings them to rest
        let last = d - 1;
        if p != last { for j in 0..k { self.w.swap(p * k + j, last * k + j); } self.g.swap(p, last); self.c.swap(p, last); }
        let (rest, gone) = self.w.split_at_mut(last * k);
        for (i, w) in rest.chunks_mut(k).enumerate() {
            let f = self.c[i] / by;
            take(w, gone, f);
            let l = 1.0 / dot(w, w).sqrt();
            scale(w, l);
            self.g[i] = (self.g[i] - f * gp) * l;
        }
        self.left = last;
        true
    }

    /// Of all motions that are left, the one that moves the picked thing with the least movement in all. `much` tells for each
    /// pair of free numbers how much they move together.
    pub fn least(&self, much: &[Vec<f64>]) -> Option<Vec<f64>> {
        let v: Vec<&[f64]> = self.w.chunks(self.k).take(self.left).collect();
        if let [w] = v[..] { return Some(w.to_vec()); }
        let f = solved(v.iter().zip(&self.g).map(|(u, g)| {
            let q: Vec<f64> = much.iter().map(|r| dot(r, u)).collect();
            v.iter().map(|w| dot(&q, w)).chain([*g]).collect()
        }).collect())?;
        let mut w = vec![0.0; self.k];
        for (f, v) in f.into_iter().zip(v) { take(&mut w, v, -f); }
        Some(w)
    }
}

/// The own directions of a small symmetric matrix, each with its factor. Found by turning two axes at a time (Jacobi).
pub fn eigen(m: &[Vec<f64>]) -> Vec<(f64, Vec<f64>)> {
    let n = m.len();
    let mut a: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| (m[i][j] + m[j][i]) / 2.0).collect()).collect();
    let mut v: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| if i == j { 1.0 } else { 0.0 }).collect()).collect();
    for _ in 0..40 {
        let off: f64 = (0..n).flat_map(|i| (0..i).map(move |j| (i, j))).map(|(i, j)| a[i][j].powi(2)).sum();
        if off < 1e-24 { break; }
        for p in 0..n {
            for q in p + 1..n {
                if a[p][q].abs() < 1e-18 { continue; }
                let h = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = (if h < 0.0 { -1.0 } else { 1.0 }) / (h.abs() + (h * h + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for r in a.iter_mut().chain(&mut v) { (r[p], r[q]) = (c * r[p] - s * r[q], s * r[p] + c * r[q]); }
                for k in 0..n { (a[p][k], a[q][k]) = (c * a[p][k] - s * a[q][k], s * a[p][k] + c * a[q][k]); }
            }
        }
    }
    (0..n).map(|k| (a[k][k], v.iter().map(|r| r[k]).collect())).collect()
}

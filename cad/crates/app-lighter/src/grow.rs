//! Takes material away where it carries least, until only a share of it is left.
//!
//! What can be taken away is said by [`Field`]s: a picture across one direction that says how much of each column stays. So everything it
//! finds can be cut with a straight tool. A box is there as far as all the fields through it say so.
#![allow(clippy::needless_range_loop)]
use crate::multi::{Multi, Tie};
use crate::stiff::matrix;
use app_solve::cells::P;
use rayon::prelude::*;

/// Boxes all of one size, and how much of each is inside of the part.
#[derive(Clone, Debug, Default)]
pub struct Boxes { pub from: P, pub h: P, pub n: [usize; 3], pub fill: Vec<f64> }
impl Boxes {
    pub fn count(&self) -> usize { self.n[0] * self.n[1] * self.n[2] }
    pub fn at(&self, e: usize) -> [usize; 3] { [e % self.n[0], e / self.n[0] % self.n[1], e / self.n[0] / self.n[1]] }
    pub fn mid(&self, e: usize) -> P { let c = self.at(e); std::array::from_fn(|k| self.from[k] + (c[k] as f64 + 0.5) * self.h[k]) }
    /// The two directions across `axis`, so that they and it are right-handed.
    pub fn across(axis: usize) -> [usize; 2] { [(axis + 1) % 3, (axis + 2) % 3] }
    pub fn volume(&self) -> f64 { self.fill.iter().sum::<f64>() * self.h[0] * self.h[1] * self.h[2] }
}

/// A picture across one direction: which columns stay, over some of the layers.
#[derive(Clone, Debug)]
pub struct Field {
    pub axis: usize,
    /// From which layer to which it cuts.
    pub from: usize, pub to: usize,
    /// Columns that may not be cut.
    pub stays: Vec<bool>,
}
impl Field {
    pub fn size(&self, b: &Boxes) -> [usize; 2] { Boxes::across(self.axis).map(|c| b.n[c]) }
    pub fn column(&self, b: &Boxes, e: usize) -> Option<usize> { let c = b.at(e); let [u, v] = Boxes::across(self.axis); (c[self.axis] >= self.from && c[self.axis] < self.to).then_some(c[u] + b.n[u] * c[v]) }
}

/// A load that comes at a time of its own: forces at places, and whether the weight counts.
#[derive(Clone, Debug, Default)]
pub struct Pull { pub forces: Vec<(P, P)>, /** N for each mm³ of material. */ pub weight: P, /** How much it counts beside the others. */ pub counts: f64 }
/// A place that is held, and the stiffness there in N/mm for each unit of the material's.
#[derive(Clone, Copy, Debug)]
pub struct Held { pub at: P, pub k: [[f64; 3]; 3] }

#[derive(Clone, Debug)]
pub struct Setup { pub boxes: Boxes, pub fields: Vec<Field>, pub pulls: Vec<Pull>, pub held: Vec<Held>, /** N/mm² */ pub e: f64, pub nu: f64, /** The least width of a bar, mm. */ pub wall: f64 }

/// How to look for it. The tests that compare with published numbers use the ways of those.
#[derive(Clone, Copy, Debug)]
pub struct Way { /** The elements bend like beams. */ pub bends: bool, /** Ends with clear edges. */ pub sharp: bool, pub rounds: usize, pub power: f64, /** How well each round is solved. */ pub eps: f64 }
impl Default for Way { fn default() -> Self { Way { bends: true, sharp: true, rounds: 48, power: 3.0, eps: 1e-2 } } }

/// What came out.
#[derive(Clone, Debug)]
pub struct Shape {
    /// For each field how much of each column stays, 0 to 1, smooth: a half is the edge.
    pub soft: Vec<Vec<f64>>,
    /// The same with a clear edge.
    pub hard: Vec<Vec<f64>>,
    /// What was chosen, before it was evened out: where to go on from.
    pub chosen: Vec<Vec<f64>>,
    /// Share of the material that is left.
    pub left: f64,
    /// For each pull: force times movement, N mm.
    pub gives: Vec<f64>,
    /** Comes from a coarser grid at the same share: only its edges are still to be found. */ pub close: bool,
}

const THIN: f64 = 1e-6;

/// How much each column counts for its neighbours.
struct Blur { size: [usize; 2], reach: [i64; 2], w: Vec<f64>, sum: Vec<f64>, there: Vec<bool> }
impl Blur {
    fn new(size: [usize; 2], h: [f64; 2], r: f64, there: Vec<bool>) -> Blur { let reach = h.map(|h| (r / h) as i64);
        let w = (-reach[1]..=reach[1]).flat_map(|v| (-reach[0]..=reach[0]).map(move |u| (r - (u as f64 * h[0]).hypot(v as f64 * h[1])).max(0.0))).collect();
        let mut b = Blur { size, reach, w, sum: vec![], there }; b.sum = b.gather(&vec![1.0; size[0] * size[1]]); b }
    fn gather(&self, x: &[f64]) -> Vec<f64> {
        let [nu, nv] = self.size;
        let [ru, rv] = self.reach;
        // what is not there counts nothing
        let x: Vec<f64> = x.iter().zip(&self.there).map(|(x, t)| if *t { *x } else { 0.0 }).collect();
        (0..nu * nv).into_par_iter().with_min_len(512).map(|i| {
            if !self.there[i] { return 0.0; }
            let (u, v) = ((i % nu) as i64, (i / nu) as i64);
            let (a, b) = ((u - ru).max(0), (u + ru).min(nu as i64 - 1));
            let mut s = 0.0;
            for q in (v - rv).max(0)..=(v + rv).min(nv as i64 - 1) {
                let at = (q as usize) * nu;
                let w = ((q - v + rv) * (2 * ru + 1) + a - u + ru) as usize;
                let n = (b - a + 1) as usize;
                for (x, w) in x[at + a as usize..at + a as usize + n].iter().zip(&self.w[w..w + n]) { s += x * w; }
            }
            s
        }).collect()
    }
    fn on(&self, x: &[f64]) -> Vec<f64> { self.gather(x).iter().zip(&self.sum).map(|(a, s)| if *s > 0.0 { a / s } else { 0.0 }).collect() }
    /// The same backwards, for slopes.
    fn back(&self, d: &[f64]) -> Vec<f64> { self.gather(&d.iter().zip(&self.sum).map(|(d, s)| if *s > 0.0 { d / s } else { 0.0 }).collect::<Vec<_>>()) }
}
/// Pushes what is above a half to 1 and what is below to 0; and how steep that is.
fn clear(x: f64, beta: f64) -> (f64, f64) {
    if beta <= 0.0 { return (x, 1.0); }
    let (a, b) = ((beta * 0.5).tanh(), (beta * (x - 0.5)).tanh());
    ((a + b) / (2.0 * a), beta * (1.0 - b * b) / (2.0 * a))
}

pub struct Grow { pub set: Setup, way: Way, multi: Multi, loads: Vec<Vec<f64>>, moves: Vec<Vec<f64>>, blurs: Vec<Blur>, pub(crate) columns: Vec<Vec<u32>>, whole: Vec<f64>, /** Middle planes on both sides of which all is alike: 0 to 3 for which directions. */ pub(crate) mirrors: Vec<crate::alike::Mirror>, pub planes: Vec<usize> }
pub(crate) const NONE: u32 = u32::MAX;

/// The eight corners of the box at a place, and how much each counts.
fn spread(b: &Boxes, p: P) -> (usize, [usize; 8], [f64; 8]) {
    let g: P = std::array::from_fn(|c| (p[c] - b.from[c]) / b.h[c]);
    let clamp = |g: P| -> [usize; 3] { std::array::from_fn(|c| (g[c].floor().max(0.0) as usize).min(b.n[c] - 1)) };
    let id = |c: [usize; 3]| c[0] + b.n[0] * (c[1] + b.n[1] * c[2]);
    let mut cell = clamp(g);
    // on the skin the box beside it may be the one with the material
    if b.fill[id(cell)] < 0.3 { let mut best = b.fill[id(cell)]; for k in 0..27 { let q: P = std::array::from_fn(|c| g[c] + ([k % 3, k / 3 % 3, k / 9][c] as f64 - 1.0) * 0.51); let c = clamp(q); if b.fill[id(c)] > best + 1e-9 { best = b.fill[id(c)]; cell = c; } } }
    let t: P = std::array::from_fn(|c| (g[c] - cell[c] as f64).clamp(0.0, 1.0));
    let node = std::array::from_fn(|k| (cell[0] + (k & 1)) + (b.n[0] + 1) * ((cell[1] + (k >> 1 & 1)) + (b.n[1] + 1) * (cell[2] + (k >> 2))));
    (id(cell), node, std::array::from_fn(|k| (0..3).map(|c| if k >> c & 1 == 1 { t[c] } else { 1.0 - t[c] }).product()))
}

impl Grow {
    pub fn new(set: Setup, way: Way) -> Grow {
        let b = &set.boxes;
        let mut own: std::collections::BTreeMap<(u32, u8), [[f64; 3]; 3]> = Default::default();
        for h in &set.held { let (cell, _, w) = spread(b, h.at); for k in 0..8 { if w[k] > 1e-9 { let o = own.entry((cell as u32, k as u8)).or_default(); for a in 0..3 { for c in 0..3 { o[a][c] += h.k[a][c] * w[k]; } } } } }
        let ties = own.into_iter().map(|((cell, corner), k)| Tie { cell, corner, k }).collect();
        // worked out for a material of 1 N/mm²
        let multi = Multi::new(b.n, b.h, &matrix(b.h, set.nu, way.bends), ties, &b.fill.iter().map(|f| *f > 0.0).collect::<Vec<_>>());
        let len = multi.corners() * 3;
        let loads: Vec<Vec<f64>> = set.pulls.iter().map(|p| { let mut l = vec![0.0; len]; for (at, f) in &p.forces { let (_, node, w) = spread(b, *at); for k in 0..8 { for c in 0..3 { l[node[k] * 3 + c] += w[k] * f[c]; } } } l }).collect();
        let columns: Vec<Vec<u32>> = set.fields.iter().map(|f| (0..b.count()).map(|e| f.column(b, e).map_or(NONE, |c| c as u32)).collect()).collect();
        let blurs = set.fields.iter().zip(&columns).map(|(f, col)| { let size = f.size(b); let mut there = vec![false; size[0] * size[1]]; for (e, c) in col.iter().enumerate() { if *c != NONE && b.fill[e] > 0.0 { there[*c as usize] = true; } } let h = Boxes::across(f.axis).map(|c| b.h[c]); Blur::new(size, h, (set.wall * 0.75).max(1.01 * h[0].max(h[1])), there) }).collect();
        let mut g = Grow { moves: vec![vec![0.0; len]; loads.len()], whole: vec![], multi, loads, blurs, columns, set, way, mirrors: vec![], planes: vec![] };
        (g.planes, g.mirrors) = g.mirrors().into_iter().unzip();
        g
    }
    /// The material in each box for these fields.
    fn there(&self, hard: &[Vec<f64>]) -> Vec<f64> { (0..self.set.boxes.count()).map(|e| self.columns.iter().zip(hard).map(|(c, h)| if c[e] == NONE { 1.0 } else { h[c[e] as usize] }).product()).collect() }
    /// Works out how it bends with this much in each box. Gives what each pull does.
    fn bend(&mut self, rho: &[f64], power: f64, eps: f64, most: usize) -> Vec<f64> {
        let b = &self.set.boxes;
        let stiff: Vec<f64> = b.fill.iter().zip(rho).map(|(f, r)| if *f <= 0.0 { 0.0 } else { f.max(1e-3) * (THIN + (1.0 - THIN) * r.powf(power)) }).collect();
        self.multi.set(&stiff);
        let v = b.h[0] * b.h[1] * b.h[2];
        let mut out = vec![];
        for (i, p) in self.set.pulls.iter().enumerate() {
            let mut l = self.loads[i].clone();
            if p.weight != [0.0; 3] { for e in 0..b.count() { let m = b.fill[e] * rho[e] * v / 8.0; if m > 0.0 { let c = b.at(e); for k in 0..8 { let q = (c[0] + (k & 1)) + (b.n[0] + 1) * ((c[1] + (k >> 1 & 1)) + (b.n[1] + 1) * (c[2] + (k >> 2))); for d in 0..3 { l[q * 3 + d] += m * p.weight[d]; } } } } }
            self.multi.solve(&l, &mut self.moves[i], eps, most);
            out.push(l.iter().zip(&self.moves[i]).map(|(a, b)| a * b).sum::<f64>() / self.set.e);
        }
        out
    }
    /// What each pull does to the part as it is, N mm.
    pub fn whole(&mut self) -> Vec<f64> { if self.whole.is_empty() { let one = vec![1.0; self.set.boxes.count()]; self.whole = self.bend(&one, 1.0, 1e-5, 200); } self.whole.clone() }
    /// Keeps `share` of the material that may go. `from` is where to begin; `hear` gets how far it is and the picture so far, and stops it with `false`.
    pub fn run(&mut self, share: f64, from: Option<&Shape>, hear: &mut dyn FnMut(f64, &[Vec<f64>]) -> bool) -> Option<Shape> {
        let whole = self.whole();
        let n = self.set.fields.len();
        let boxes = self.set.boxes.count();
        let there: Vec<Vec<bool>> = self.blurs.iter().map(|b| b.there.clone()).collect();
        let stays: Vec<Vec<std::cell::Cell<bool>>> = self.set.fields.iter().map(|f| f.stays.iter().map(|s| std::cell::Cell::new(*s)).collect()).collect();
        let fixed = |f: usize, i: usize| stays[f][i].get();
        // the share of a column, if all fields give the same
        let deep = { let most = (0..boxes).map(|e| self.columns.iter().filter(|c| c[e] != NONE).count()).max().unwrap_or(1).max(1); share.powf(1.0 / most as f64) };
        let mut x: Vec<Vec<f64>> = match from { Some(s) => s.chosen.iter().map(|l| l.iter().map(|v| { let k = if s.close { 0.15 } else { 0.4 }; v.clamp(0.05, 0.95) * (1.0 - k) + deep * k }).collect()).collect(), None => there.iter().map(|t| vec![deep; t.len()]).collect() };
        for f in 0..n { for i in 0..x[f].len() { if fixed(f, i) { x[f][i] = 1.0; } else if !there[f][i] { x[f][i] = 0.0; } } }
        let rounds = if from.is_some_and(|s| !s.close) { self.way.rounds * 2 / 3 } else { self.way.rounds };
        let begin = if from.is_some_and(|s| s.close) { rounds / 2 } else { 0 };
        let fill = self.set.boxes.fill.clone();
        // what no field may touch is not counted
        let free: Vec<bool> = (0..boxes).map(|e| fill[e] > 0.0 && (0..n).any(|f| self.columns[f][e] != NONE && !stays[f][self.columns[f][e] as usize].get())).collect();
        let all: f64 = (0..boxes).filter(|e| free[*e]).map(|e| fill[e]).sum();
        let total: f64 = fill.iter().sum();
        let want = share * all;
        let look = |s: &Self, x: &[Vec<f64>], beta: f64| -> (Vec<Vec<f64>>, Vec<Vec<f64>>, Vec<Vec<f64>>) {
            let mut soft: Vec<Vec<f64>> = x.iter().zip(&s.blurs).map(|(x, b)| b.on(x)).collect();
            for f in 0..n { for i in 0..soft[f].len() { if stays[f][i].get() { soft[f][i] = 1.0; } } }
            let two: Vec<Vec<(f64, f64)>> = soft.iter().map(|l| l.iter().map(|v| clear(*v, beta)).collect()).collect();
            (soft, two.iter().map(|l| l.iter().map(|v| v.0).collect()).collect(), two.iter().map(|l| l.iter().map(|v| v.1).collect()).collect())
        };
        let volume = |rho: &[f64]| -> f64 { (0..boxes).filter(|e| free[*e]).map(|e| fill[e] * rho[e]).sum() };
        let (mut gives, mut price, mut spent) = (vec![], 1.0f64, [0.0f64; 2]);
        let (clock, before) = (std::time::Instant::now(), self.multi.total);
        let mut last = f64::MAX;
        const MORE: usize = 14;
        let (mut round, mut end) = (begin, rounds);
        loop {
            // what has to stay but floats gets a bar to the rest: on the way when it begins to be clear, and at the end
            if self.way.sharp && (round == rounds * 5 / 8 || round == end) {
                let rho = self.there(&look(self, &x, 32.0).1);
                let l = self.untied(&rho);
                for (f, i) in &l { if there[*f][*i] { stays[*f][*i].set(true); x[*f][*i] = 1.0; } }
                if round == end && !l.is_empty() && end < rounds + 3 * MORE { end += MORE; }
            }
            if round >= end { break; }
            let done = (round as f64 / rounds as f64).min(0.999);
            let beta = if !self.way.sharp { 0.0 } else { [0.0, 0.0, 0.0, 2.0, 4.0, 8.0, 16.0, 32.0][((done * 8.0) as usize).min(7)] };
            let power = if from.is_some() || !self.way.sharp { self.way.power } else { (1.0 + done * 8.0).min(self.way.power) };
            let (_, hard, steep) = look(self, &x, beta);
            let rho = self.there(&hard);
            let began = std::time::Instant::now();
            gives = self.bend(&rho, power, if round + 1 == end { 1e-4 } else { self.way.eps }, if round + 1 == end { 200 } else { 24 });
            spent[0] += began.elapsed().as_secs_f64();
            if round % 10 == 9 { note!(ecad_say::plain!("    {round}: beta {beta} power {power:.1} gives {gives:.4?}, {} solver rounds, {:.1} s, bending {:.1}, choosing {:.1}", self.multi.total - before, clock.elapsed().as_secs_f64(), spent[0], spent[1])); }
            let began = std::time::Instant::now();
            // how much worse it gets for each bit of a box that goes
            let mut worse = vec![0.0; boxes];
            for (i, p) in self.set.pulls.iter().enumerate() {
                let k = p.counts / whole[i].max(1e-300) / self.set.e;
                let e = self.multi.energy(&self.moves[i]);
                for q in 0..boxes { if free[q] { worse[q] += k * e[q] * fill[q].max(1e-3) * power * rho[q].powf(power - 1.0); } }
            }
            let (mut down, mut much) = (vec![], vec![]);
            for f in 0..n {
                let (mut d, mut v) = (vec![0.0; x[f].len()], vec![0.0; x[f].len()]);
                for e in 0..boxes { let c = self.columns[f][e]; if c != NONE && free[e] { let c = c as usize; let rest = if hard[f][c] > 1e-9 { rho[e] / hard[f][c] } else { 0.0 }; d[c] += worse[e] * rest; v[c] += fill[e] * rest; } }
                for i in 0..d.len() { d[i] *= steep[f][i]; v[i] *= steep[f][i]; }
                down.push(self.blurs[f].back(&d));
                much.push(self.blurs[f].back(&v));
            }
            let step = if beta >= 16.0 { 0.1 } else { 0.2 };
            let try_at = |l: f64| -> Vec<Vec<f64>> { (0..n).map(|f| (0..x[f].len()).map(|i| {
                if !there[f][i] || fixed(f, i) { return x[f][i]; }
                let o = x[f][i];
                let r = if much[f][i] > 1e-12 { (down[f][i] / much[f][i] / l).max(0.0).sqrt() } else { 1.0 };
                (o * r).clamp((o - step).max(0.0), (o + step).min(1.0)).max(1e-3)
            }).collect()).collect() };
            let much_at = |m: f64| volume(&self.there(&look(self, &try_at(m), beta).1));
            let (mut lo, mut hi) = (price / 1.5, price * 1.5);
            while lo > 1e-14 && much_at(lo) < want { hi = lo; lo /= 8.0; }
            while hi < 1e14 && much_at(hi) > want { lo = hi; hi *= 8.0; }
            for _ in 0..40 { let m = (lo * hi).sqrt(); if much_at(m) > want { lo = m; } else { hi = m; } if hi / lo < 1.0 + 1e-4 { break; } }
            price = (lo * hi).sqrt();
            spent[1] += began.elapsed().as_secs_f64();
            let mut new = try_at((lo * hi).sqrt());
            crate::alike::even_out(&mut new, &self.mirrors);
            let change = x.iter().flatten().zip(new.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            x = new;
            if !hear((round - begin) as f64 / (rounds - begin) as f64, &hard) { return None; }
            if !self.way.sharp { let c: f64 = gives.iter().sum(); if change < 0.01 && (last / c - 1.0).abs() < 1e-4 { break; } last = c; }
            round += 1;
        }
        let beta = if self.way.sharp { 32.0 } else { 0.0 };
        let (mut soft, mut hard, _) = look(self, &x, beta);
        if self.way.sharp { for (f, i) in self.floating(&self.there(&hard)) { soft[f][i] = 0.0; hard[f][i] = 0.0; } }
        let rho = self.there(&hard);
        gives.copy_from_slice(&self.bend(&rho, if self.way.sharp { 1.0 } else { self.way.power }, 1e-4, 200));
        Some(Shape { left: fill.iter().zip(&rho).map(|(f, r)| f * r).sum::<f64>() / total, soft, hard, chosen: x, gives, close: false })
    }
    /// How many columns each field has.
    pub fn columns_of(&self) -> impl Iterator<Item = usize> { self.blurs.iter().map(|b| b.there.len()) }
    /// What was found on another grid through the same part, as a beginning for this one.
    pub fn taken(&self, other: &Grow, s: &Shape) -> Shape {
        let (a, b) = (&self.set.boxes, &other.set.boxes);
        let chosen = self.set.fields.iter().zip(&s.chosen).map(|(f, l)| {
            let (d, m, n) = (Boxes::across(f.axis), f.size(a), f.size(b));
            let there = &other.blurs[self.set.fields.iter().position(|g| std::ptr::eq(f, g)).unwrap_or(0)].there;
            (0..m[0] * m[1]).map(|i| {
                let at = [i % m[0], i / m[0]];
                let g: [f64; 2] = std::array::from_fn(|k| ((a.from[d[k]] + (at[k] as f64 + 0.5) * a.h[d[k]] - b.from[d[k]]) / b.h[d[k]] - 0.5).clamp(0.0, (n[k] - 1) as f64));
                let (mut sum, mut all) = (0.0, 1e-9);
                for q in 0..4 { let c: [usize; 2] = std::array::from_fn(|k| (g[k] as usize + (q >> k & 1)).min(n[k] - 1)); let w: f64 = (0..2).map(|k| { let t = g[k].fract(); if q >> k & 1 == 1 { t } else { 1.0 - t } }).product(); let j = c[0] + n[0] * c[1]; if there[j] { sum += w * l[j]; all += w; } }
                sum / all
            }).collect()
        }).collect();
        Shape { chosen, close: true, ..s.clone() }
    }
    /// What each pull does if exactly this stays: 1 or 0 for each box, or between where an edge goes through.
    pub fn check(&mut self, rho: &[f64]) -> Vec<f64> { self.bend(rho, 1.0, 1e-6, 300) }
}

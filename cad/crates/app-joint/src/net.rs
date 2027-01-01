//! Loops that have to do with each other, ready to be worked with: how far each one is open, how that changes with the numbers, and
//! the smallest change that closes all of them at once.

use crate::look::{Chain, Look};
use crate::mech::{Mech, NONE, State};
use crate::pose::{Rt, Twist};
use crate::sparse::Sparse;
use kern_math::Vec3;

/// Directions in which a loop answers less than this are taken as no direction at all.
const WEAK: f64 = 1e-12;

#[derive(Clone, Debug, Default)]
pub struct Net {
    /// The numbers that may change, by their place in the [`Mech`].
    pub vars: Vec<u32>,
    pub loops: Vec<u32>,
    /// The joints these numbers belong to.
    pub edges: Vec<u32>,
    /// The way around each loop. Its columns are places in `vars`.
    pub chains: Vec<Chain>,
    /// By how much each loop is open, see [`Mech::gap`].
    pub gaps: Vec<[f64; 6]>,
    /// How the gaps change, column by column.
    pub slopes: Vec<Vec<[f64; 6]>>,
    /// The small motions around each loop, and where it ends.
    pub go: Vec<Vec<Twist>>,
    pub ends: Vec<Rt>,
    /// The place of each number in `vars`.
    index: Vec<u32>,
    sparse: Sparse,
    pairs: Vec<Pair>,
    /// The largest arm of its loops, in mm.
    pub size: f64,
    /// Numbers that somebody leads by hand: nothing in here changes them, except by `push` in the next step.
    pub led: Vec<bool>,
    pub push: Vec<f64>,
}

/// Two loops that share a number: where their product goes.
#[derive(Clone, Copy, Debug)]
struct Pair { at: u32, a: u32, ca: u32, b: u32, cb: u32, var: u32 }

/// What pulls at the numbers besides the loops: rows that should become 0, each with its slopes.
#[derive(Clone, Debug, Default)]
pub struct Rows { pub r: Vec<f64>, pub j: Vec<Vec<f64>>, pub k: f64 }

impl Net {
    /// All of some loop groups, and more numbers that are in no loop.
    pub fn new(m: &Mech, groups: &[u32], more: &[u32]) -> Self {
        let mut n = Self { index: vec![NONE; m.vars.len()], size: 0.0, ..Self::default() };
        for &g in groups { let g = &m.groups[g as usize]; n.vars.extend(&g.vars); n.loops.extend(&g.loops); n.size = n.size.max(g.size); }
        n.vars.extend(more);
        n.vars.sort_unstable();
        n.vars.dedup();
        if !(n.size > 0.0) { n.size = m.size; }
        for (i, &v) in n.vars.iter().enumerate() { n.index[v as usize] = i as u32; }
        for &l in &n.loops { let l = &m.loops[l as usize]; n.chains.push(if l.row == NONE { m.chain(l.steps.clone(), |_| true) } else { m.chain_of(l.row) }); }
        for c in &mut n.chains { for v in &mut c.cols { *v = n.index[*v as usize]; } }
        n.edges = n.vars.iter().flat_map(|&v| &m.vars[v as usize].dofs).map(|&d| m.dofs[d as usize].edge).collect();
        n.edges.sort_unstable();
        n.edges.dedup();
        // who shares a number with whom
        let mut its: Vec<Vec<(u32, u32)>> = vec![vec![]; n.vars.len()];
        for (l, c) in n.chains.iter().enumerate() { for (k, &v) in c.cols.iter().enumerate() { its[v as usize].push((l as u32, k as u32)); } }
        let mut near: Vec<Vec<u32>> = vec![vec![]; n.loops.len()];
        for i in &its { for &(a, _) in i { near[a as usize].extend(i.iter().map(|b| b.0)); } }
        n.sparse = Sparse::new(near);
        for (v, i) in its.iter().enumerate() {
            for (x, &(a, ca)) in i.iter().enumerate() {
                for &(b, cb) in &i[..=x] {
                    let (at, turned) = n.sparse.find(a as usize, b as usize);
                    let var = v as u32;
                    n.pairs.push(if turned { Pair { at, a: b, ca: cb, b: a, cb: ca, var } } else { Pair { at, a, ca, b, cb, var } });
                }
            }
        }
        // one block after the other
        n.pairs.sort_by_key(|p| p.at);
        (n.led, n.push) = (vec![false; n.vars.len()], vec![0.0; n.vars.len()]);
        let k = n.loops.len();
        (n.gaps, n.slopes, n.go, n.ends) = (vec![[0.0; 6]; k], vec![vec![]; k], vec![vec![]; k], vec![Rt::HOME; k]);
        n
    }
    pub fn len(&self) -> usize { self.vars.len() }
    /// Works out the joints that can have changed.
    pub fn look(&self, m: &Mech, st: &State, look: &mut Look) { for &e in &self.edges { m.look_one(st, e, look); } for &l in &self.loops { let r = m.loops[l as usize].row; if r != NONE { m.look_row(st, r, look); } } }

    /// Measures all gaps and gives the largest one, in mm.
    pub fn measure(&mut self, m: &Mech, look: &Look) -> f64 {
        let mut most = 0.0;
        for (i, &l) in self.loops.iter().enumerate() {
            let l = &m.loops[l as usize];
            if l.row != NONE { self.gaps[i] = [look.rows[l.row as usize].off * m.weight(l), 0.0, 0.0, 0.0, 0.0, 0.0]; most = worst(most, &self.gaps[i]); continue; }
            self.ends[i] = m.end(look, &self.chains[i], &Rt::HOME);
            self.gaps[i] = m.gap(l, &self.ends[i]);
            most = worst(most, &self.gaps[i]);
        }
        most
    }
    /// The same, and how they change.
    pub fn slope(&mut self, m: &Mech, look: &Look) -> f64 {
        let mut most = 0.0;
        for (i, &l) in self.loops.iter().enumerate() {
            let l = &m.loops[l as usize];
            if l.row != NONE {
                let (at, w, c) = (&look.rows[l.row as usize], m.weight(l), &self.chains[i]);
                self.gaps[i] = [at.off * w, 0.0, 0.0, 0.0, 0.0, 0.0];
                self.slopes[i] = vec![[0.0; 6]; c.cols.len()];
                for (n, per) in c.items.iter().zip(&at.per).filter(|(n, _)| n.col != NONE) { self.slopes[i][n.col as usize][0] += per * n.f * w / m.vars[self.vars[c.cols[n.col as usize] as usize] as usize].unit; }
                most = worst(most, &self.gaps[i]);
                continue;
            }
            self.ends[i] = m.walk(look, &self.chains[i], &Rt::HOME, &mut self.go[i]);
            self.gaps[i] = m.gap(l, &self.ends[i]);
            m.slopes(l, &self.chains[i], &self.ends[i], &self.go[i], &mut self.slopes[i]);
            for (a, &v) in self.slopes[i].iter_mut().zip(&self.chains[i].cols) { let u = m.vars[self.vars[v as usize] as usize].unit; for a in a { *a /= u; } }
            most = worst(most, &self.gaps[i]);
        }
        most
    }

    /// The change of all numbers that closes the loops, as far as the slopes tell, and stays nearest to `-g`.
    ///
    /// `held` numbers change by what `s` says already. The others are written there. `soft` makes everything answer less.
    /// `gaps` may be others than those measured. `pull` adds rows that should become 0 but do not have to.
    pub fn step(&mut self, g: &[f64], held: &[bool], gaps: &[[f64; 6]], pull: Option<&Rows>, soft: f64, s: &mut [f64]) {
        // A s = -c over all, s = -(g + Aᵀu + Jᵀv) for those that are free
        let n = self.loops.len();
        self.sparse.clear();
        for p in self.pairs.iter().filter(|p| !held[p.var as usize]) {
            let (a, b) = (&self.slopes[p.a as usize][p.ca as usize], &self.slopes[p.b as usize][p.cb as usize]);
            for (to, a) in self.sparse.block(p.at).iter_mut().zip(a) { for (to, b) in to.iter_mut().zip(b) { *to += a * b; } }
        }
        let mut lift = WEAK * (1.0 + soft);
        self.sparse.lift(lift);
        while n > 0 && !self.sparse.factor() {
            // rounding beat the smallest direction: build it again, a little firmer
            lift *= 100.0;
            if !(lift < 1.0) { for (s, h) in s.iter_mut().zip(held) { if !h { *s = 0.0; } } return; }
            self.sparse.clear();
            for p in self.pairs.iter().filter(|p| !held[p.var as usize]) {
                let (a, b) = (&self.slopes[p.a as usize][p.ca as usize], &self.slopes[p.b as usize][p.cb as usize]);
                for (to, a) in self.sparse.block(p.at).iter_mut().zip(a) { for (to, b) in to.iter_mut().zip(b) { *to += a * b; } }
            }
            self.sparse.lift(lift);
        }
        // what the loops ask for, once g and the held numbers did their part
        let first = |i: usize, s: &[f64]| if held[i] { s[i] } else { -g[i] };
        let mut u: Vec<[f64; 6]> = gaps.to_vec();
        for ((u, c), a) in u.iter_mut().zip(&self.chains).zip(&self.slopes) { for (&v, a) in c.cols.iter().zip(a) { let f = first(v as usize, s); for (u, a) in u.iter_mut().zip(a) { *u += a * f; } } }
        // now u = c - A g + …: solve A Aᵀ u = that
        self.sparse.solve(&mut u);
        for (i, s) in s.iter_mut().enumerate() { if !held[i] { *s = -g[i]; } }
        self.back(&u, held, s);
        let Some(p) = pull.filter(|p| !p.r.is_empty()) else { return };

        // each pulling row as the loops let it through
        let k = p.r.len();
        let free: Vec<Vec<f64>> = p.j.iter().map(|j| {
            let mut w: Vec<[f64; 6]> = vec![[0.0; 6]; n];
            for ((w, c), a) in w.iter_mut().zip(&self.chains).zip(&self.slopes) { for (&v, a) in c.cols.iter().zip(a).filter(|(v, _)| !held[**v as usize]) { for (w, a) in w.iter_mut().zip(a) { *w += a * j[v as usize]; } } }
            self.sparse.solve(&mut w);
            let mut t: Vec<f64> = j.iter().zip(held).map(|(j, h)| if *h { 0.0 } else { *j }).collect();
            self.back(&w, held, &mut t);
            t
        }).collect();
        let mut q = vec![0.0; k * k];
        for a in 0..k { for b in 0..=a { q[a * k + b] = crate::dense::dot(&p.j[a], &free[b]); } q[a * k + a] += 1.0 / p.k; }
        let mut v: Vec<f64> = (0..k).map(|a| p.r[a] + crate::dense::dot(&p.j[a], s)).collect();
        if crate::dense::factor(&mut q, k).is_err() { return; }
        crate::dense::solve(&q, k, &mut v);
        for (v, t) in v.iter().zip(&free) { for (s, t) in s.iter_mut().zip(t) { *s -= v * t; } }
    }
    /// How many of the rows of all loops say something of their own. Leaves them split for [`Net::open`].
    pub fn rank(&mut self) -> usize {
        self.sparse.clear();
        for p in &self.pairs {
            let (a, b) = (&self.slopes[p.a as usize][p.ca as usize], &self.slopes[p.b as usize][p.cb as usize]);
            for (to, a) in self.sparse.block(p.at).iter_mut().zip(a) { for (to, b) in to.iter_mut().zip(b) { *to += a * b; } }
        }
        self.sparse.factor_weak(WEAK)
    }
    /// Takes away from a change of all numbers what would open the loops.
    pub fn open(&self, d: &mut [f64]) {
        let mut w: Vec<[f64; 6]> = vec![[0.0; 6]; self.loops.len()];
        for ((w, c), a) in w.iter_mut().zip(&self.chains).zip(&self.slopes) { for (&v, a) in c.cols.iter().zip(a) { for (w, a) in w.iter_mut().zip(a) { *w += a * d[v as usize]; } } }
        self.sparse.solve(&mut w);
        self.back(&w, &vec![false; d.len()], d);
    }
    /// Takes `Aᵀ u` away from the free ones.
    fn back(&self, u: &[[f64; 6]], held: &[bool], s: &mut [f64]) {
        for ((u, c), a) in u.iter().zip(&self.chains).zip(&self.slopes) {
            for (&v, a) in c.cols.iter().zip(a) { if !held[v as usize] { s[v as usize] -= a.iter().zip(u).map(|(a, u)| a * u).sum::<f64>(); } }
        }
    }
    /// How far everything is from `from`, in mm of motion.
    pub fn apart(&self, m: &Mech, from: &State, st: &State, out: &mut Vec<f64>) {
        out.clear();
        out.extend(self.vars.iter().map(|&v| m.apart(from, st, v)));
    }
    /// The room up to both limits of a number, in mm of motion.
    pub fn room(&self, m: &Mech, st: &State, i: usize) -> (f64, f64) {
        let v = self.vars[i] as usize;
        let x = &m.vars[v];
        ((x.lo - st.y[v]) * x.unit, (x.hi - st.y[v]) * x.unit)
    }
    /// The place of a number of the [`Mech`] in here.
    pub fn place(&self, v: u32) -> Option<usize> { self.index.get(v as usize).filter(|i| **i != NONE).map(|i| *i as usize) }
    /// A way from the root to a body, its columns being places in `vars`.
    pub fn way_to(&self, m: &Mech, body: u32) -> Chain {
        let mut c = m.chain(m.steps_to(body), |v| self.index[v as usize] != NONE);
        for v in &mut c.cols { *v = self.index[*v as usize]; }
        c
    }
}

/// The larger one, and what is no number is worst of all.
fn worst(most: f64, g: &[f64; 6]) -> f64 {
    let v = Vec3::new(g[0], g[1], g[2]).norm().max(Vec3::new(g[3], g[4], g[5]).norm());
    if v.is_nan() || most.is_nan() || g.iter().any(|v| v.is_nan()) { f64::INFINITY } else { v.max(most) }
}

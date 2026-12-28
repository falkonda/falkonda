//! What is still loose, what repeats, and what contradicts.

use crate::clash::view;
use crate::equations::{NONE, Owner, System};
use crate::linear::{dot, eigen};
use crate::model::{ConId, EntityId, PointId, Sketch};
use crate::words::Refusal;

/// Everything a screen shows about how well a sketch is held.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// In how many ways things can still move. 0: everything is held.
    pub free: usize,
    /// Things and points that can still move.
    pub loose: Vec<EntityId>,
    pub loose_points: Vec<PointId>,
    /// Constraints that only repeat what others say already.
    pub extra: Vec<ConId>,
    /// Which constraints cannot all hold, and why. The rest is then judged without the one that asks for too much.
    pub clash: Option<Refusal>,
}

impl Sketch {
    /// What is loose, what repeats, and what contradicts.
    pub fn state(&self) -> State {
        let mut v = view(self);
        let a = Analysis::new(&mut v.system, None);
        let (s, l) = (&v.system, a.loose());
        let is_loose = |u: usize| a.id[u] != NONE && l[a.id[u] as usize];
        let point = |p: PointId| { let p = p.number() as usize; is_loose(2 * p) || is_loose(2 * p + 1) };
        State {
            free: a.z.as_ref().map_or(a.free.len(), Vec::len),
            loose: self.ents.iter().enumerate().filter(|(i, e)| is_loose(s.r0 + i) || e.what.points().any(point)).map(|(_, e)| e.id).collect(),
            loose_points: (0..s.np as u32).map(PointId::new).filter(|&p| point(p)).collect(),
            extra: self.cons.iter().enumerate().filter(|&(i, _)| v.only.as_ref().is_none_or(|o| o[i]) && a.is_extra(s, i)).map(|(_, c)| c.id).collect(),
            clash: v.clash,
        }
    }
}

/// An equation after what earlier ones say was taken out of it. It gives one unknown by the others.
pub struct Row {
    pub eq: u32,
    /// How long its slope was, and one over its leading entry.
    l: f64,
    s: f64,
    /// The unknown it gives, by its place among the used ones.
    pub col: u32,
    /// Which earlier rows were taken out, and how much of each.
    how: Vec<(u32, f64)>,
    terms: Vec<(u32, f64)>,
    /// The unknown in terms of the free ones only.
    pub free: Vec<(u32, f64)>,
}

/// An equation of which nothing was left: others say it already.
pub struct Repeat {
    pub eq: u32,
    pub l: f64,
    how: Vec<(u32, f64)>,
    /// It repeats them everywhere, and not only just here.
    pub real: bool,
    /// The equations that add up to it, with their factors.
    pub mix: Vec<(u32, f64)>,
}

/// All equations of a sketch taken apart: which unknowns they claim, and which are free to move.
pub struct Analysis {
    /// The unknowns that something uses, and the place of each unknown among them.
    pub vars: Vec<u32>,
    pub id: Vec<u32>,
    /// The row that gives each used unknown, [`NONE`] for a free one.
    pub given_by: Vec<u32>,
    pub rows: Vec<Row>,
    pub repeat: Vec<Repeat>,
    /// The free ones, and the number of each used unknown among them.
    pub free: Vec<u32>,
    pub free_id: Vec<u32>,
    /// The directions that are really free, when some that look free are held after all.
    pub z: Option<Vec<Vec<f64>>>,
}

/// A list of numbers that is mostly empty.
struct Sparse { r: Vec<f64>, seen: Vec<bool>, hit: Vec<u32> }

impl Sparse {
    fn new(n: usize) -> Self { Self { r: vec![0.0; n], seen: vec![false; n], hit: vec![] } }
    /// Adds to one of them. True if it was not touched before.
    fn add(&mut self, c: u32, v: f64) -> bool {
        let new = !std::mem::replace(&mut self.seen[c as usize], true);
        if new { self.hit.push(c); }
        self.r[c as usize] += v;
        new
    }
    fn clear(&mut self) { for c in self.hit.drain(..) { self.r[c as usize] = 0.0; self.seen[c as usize] = false; } }
}

impl Analysis {
    /// Goes through the equations in the order they were added and takes out of each what earlier ones already say. Nothing
    /// left: it repeats them. What no equation claims in the end is free to move. Those in `late` come last.
    pub fn new(s: &mut System, late: Option<&[bool]>) -> Self {
        s.look_all(true);
        let (np, n) = (s.np, s.eqs.len());
        let mut used = vec![false; np + 3];
        for p in s.things[..s.ne].iter().flat_map(|t| t.points()) { used[p as usize] = true; }
        for v in s.eqs.iter().flat_map(|e| e.of) { if (v as usize) < 2 * np { used[v as usize / 2] = true; } }
        let mut id = vec![NONE; s.x.len()];
        let mut vars = vec![];
        for v in 0..s.x.len() { if !s.given[v] && (v >= s.r0 || used[v / 2]) { id[v] = vars.len() as u32; vars.push(v as u32); } }
        let m = vars.len();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| if late.is_some_and(|l| l[i]) { 2 } else { 0 } + u8::from(s.eqs[i].quiet));
        let mut a = Self { vars, id, given_by: vec![NONE; m], rows: vec![], repeat: vec![], free: vec![], free_id: vec![NONE; m], z: None };
        let (mut r, mut flag) = (Sparse::new(m), vec![false; n]);
        for i in order {
            let mut how = vec![];
            for (v, g) in s.eqs[i].of.into_iter().zip(s.g[i]) {
                if v == NONE || a.id[v as usize] == NONE { continue; }
                let c = a.id[v as usize];
                if r.add(c, g) && a.given_by[c as usize] != NONE { flag[a.given_by[c as usize] as usize] = true; }
            }
            let l = r.hit.iter().map(|&c| r.r[c as usize].powi(2)).sum::<f64>().sqrt();
            if l > 1e-12 { for &c in &r.hit { r.r[c as usize] /= l; } }
            for (k, q) in a.rows.iter().enumerate() {
                if !std::mem::take(&mut flag[k]) { continue; }
                let f = std::mem::take(&mut r.r[q.col as usize]);
                if f.abs() < 1e-14 { continue; }
                how.push((k as u32, f));
                for &(c, v) in &q.terms {
                    if c != q.col && r.add(c, -f * v) && a.given_by[c as usize] != NONE { flag[a.given_by[c as usize] as usize] = true; }
                }
            }
            let (mut best, mut big) = (None, 1e-7);
            for &c in &r.hit { let v = r.r[c as usize].abs(); if a.given_by[c as usize] == NONE && v > big { big = v; best = Some(c); } }
            match best {
                Some(col) if l > 1e-12 => {
                    let s = 1.0 / r.r[col as usize];
                    let terms = r.hit.iter().map(|&c| (c, r.r[c as usize])).filter(|t| t.1.abs() > 1e-13).map(|(c, v)| (c, v * s)).collect();
                    a.given_by[col as usize] = a.rows.len() as u32;
                    a.rows.push(Row { eq: i as u32, l, s, col, how, terms, free: vec![] });
                }
                _ => a.repeat.push(Repeat { eq: i as u32, l, how, real: false, mix: vec![] }),
            }
            r.clear();
        }
        // each claimed unknown in terms of the free ones only, last to first
        a.free = (0..m as u32).filter(|&c| a.given_by[c as usize] == NONE).collect();
        for (k, &c) in a.free.iter().enumerate() { a.free_id[c as usize] = k as u32; }
        for k in (0..a.rows.len()).rev() {
            for &(c, f) in &a.rows[k].terms {
                if c == a.rows[k].col { continue; }
                if a.given_by[c as usize] == NONE { r.add(c, f); } else { for &(j, v) in &a.rows[a.given_by[c as usize] as usize].free { r.add(a.free[j as usize], f * v); } }
            }
            a.rows[k].free = r.hit.iter().filter(|&&c| r.r[c as usize].abs() > 1e-9).map(|&c| (a.free_id[c as usize], -r.r[c as usize])).collect();
            r.clear();
        }
        a.weigh();
        if !a.repeat.is_empty() { a.stiff(s); }
        a
    }

    /// What earlier equations add up to each repeated one: factors on the equations, each scaled to length one.
    fn weigh(&mut self) {
        let mut w = vec![0.0; self.rows.len()];
        for q in &mut self.repeat {
            w.fill(0.0);
            for &(k, f) in &q.how { w[k as usize] += f; }
            for (k, p) in self.rows.iter().enumerate().rev() {
                if w[k].abs() < 1e-9 { continue; }
                let a = w[k] * p.s;
                for &(j, f) in &p.how { w[j as usize] -= a * f; }
                if a.abs() > 1e-7 { q.mix.push((p.eq, a / p.l)); }
            }
        }
    }

    /// How every used unknown moves along the free direction `k`.
    pub fn basis(&self, k: u32) -> Vec<f64> {
        let mut out = vec![0.0; self.vars.len()];
        out[self.free[k as usize] as usize] = 1.0;
        for q in &self.rows { for &(j, v) in &q.free { if j == k { out[q.col as usize] = v; } } }
        out
    }

    /// Equations can also depend on each other only just here, like two bars stretched out in a line. Then nothing repeats, and
    /// what looks free is held after all. How the slopes change along the free directions tells the two apart.
    fn stiff(&mut self, s: &mut System) {
        let (m, n, size) = (self.vars.len(), self.free.len(), s.size);
        let mut stop: Vec<Vec<f64>> = vec![];
        let x = s.x.clone();
        for at in 0..self.repeat.len() {
            self.repeat[at].real = true;
            let q = &self.repeat[at];
            if q.mix.is_empty() { continue; }
            let eqs: Vec<(usize, f64)> = std::iter::once((q.eq as usize, 1.0 / q.l)).chain(q.mix.iter().map(|&(i, f)| (i as usize, -f))).collect();
            // the free directions these equations feel
            let mut dirs: Vec<u32> = vec![];
            for v in eqs.iter().flat_map(|&(i, _)| s.eqs[i].of) {
                if v == NONE || self.id[v as usize] == NONE { continue; }
                let c = self.id[v as usize];
                let mut touch = |k: u32| if !dirs.contains(&k) { dirs.push(k); };
                match self.row_of(c) { None => touch(self.free_id[c as usize]), Some(r) => r.free.iter().for_each(|&(k, _)| touch(k)) }
            }
            if dirs.is_empty() || dirs.len() > 24 { continue; }
            let ways: Vec<Vec<f64>> = dirs.iter().map(|&k| self.basis(k)).collect();
            let mut slope = |d: &[f64], h: f64| {
                for (&v, d) in self.vars.iter().zip(d) { s.x[v as usize] = x[v as usize] + h * d; }
                let mut o = vec![0.0; m];
                for &(i, f) in &eqs {
                    s.look_one(i, true);
                    for (v, g) in s.eqs[i].of.into_iter().zip(s.g[i]) { if v != NONE && self.id[v as usize] != NONE { o[self.id[v as usize] as usize] += f * g; } }
                }
                o
            };
            let bend: Vec<Vec<f64>> = ways.iter().map(|d| {
                let h = 1e-4 * size / d.iter().fold(0.0, |l: f64, e| l.max(e.abs()));
                let (a, b) = (slope(d, h), slope(d, -h));
                ways.iter().map(|e| e.iter().zip(a.iter().zip(&b)).map(|(e, (a, b))| e * (a - b)).sum::<f64>() / (2.0 * h) * size).collect()
            }).collect();
            s.x.copy_from_slice(&x);
            let big = bend.iter().flatten().fold(0.0, |b: f64, e| b.max(e.abs()));
            if big < 1e-4 { continue; }
            self.repeat[at].real = false;
            let own = eigen(&bend);
            // bends both ways: it can still go along where they cancel
            if own.iter().any(|e| e.0 < -1e-3 * big) && own.iter().any(|e| e.0 > 1e-3 * big) { continue; }
            for (e, v) in own {
                if e.abs() <= 1e-3 * big { continue; }
                let mut u = vec![0.0; n];
                for (&d, v) in dirs.iter().zip(v) { u[d as usize] = v; }
                stop.push(u);
            }
        }
        s.look_all(true);
        if stop.is_empty() { return; }
        // the free directions that are left once the held ones are out
        let mut base: Vec<Vec<f64>> = vec![];
        let add = |base: &mut Vec<Vec<f64>>, mut u: Vec<f64>| {
            for _ in 0..2 { for b in base.iter() { let s = dot(b, &u); for (u, b) in u.iter_mut().zip(b) { *u -= s * b; } } }
            let l = dot(&u, &u).sqrt();
            if l < 1e-6 { return; }
            for u in &mut u { *u /= l; }
            base.push(u);
        };
        for u in stop { add(&mut base, u); }
        let held = base.len();
        for k in 0..n { let mut u = vec![0.0; n]; u[k] = 1.0; add(&mut base, u); }
        self.z = Some(base.split_off(held));
    }

    /// The row that gives a used unknown, `None` for a free one.
    pub fn row_of(&self, c: u32) -> Option<&Row> { self.rows.get(self.given_by[c as usize] as usize) }

    /// Which of the used unknowns can still move.
    pub fn loose(&self) -> Vec<bool> {
        let mut l = vec![false; self.vars.len()];
        let Some(z) = &self.z else {
            for &c in &self.free { l[c as usize] = true; }
            for q in &self.rows { l[q.col as usize] = q.free.iter().any(|f| f.1.abs() > 1e-6); }
            return l;
        };
        for z in z {
            for (&c, v) in self.free.iter().zip(z) { l[c as usize] |= v.abs() > 1e-6; }
            for q in &self.rows { l[q.col as usize] |= q.free.iter().map(|&(k, v)| v * z[k as usize]).sum::<f64>().abs() > 1e-6; }
        }
        l
    }

    /// Whether constraint number `i` only repeats others.
    pub fn is_extra(&self, s: &System, i: usize) -> bool {
        let mut some = false;
        for e in s.first[i]..s.first[i + 1] {
            if s.eqs[e as usize].quiet { continue; }
            some = true;
            if !self.repeats(e) { return false; }
        }
        some
    }
    /// Whether an equation repeats others everywhere.
    pub fn repeats(&self, e: u32) -> bool { self.repeat.iter().any(|q| q.eq == e && q.real) }

    /// The constraints whose equations add up to a repeated one, without `what`, in the order they came.
    pub fn because<'a>(s: &System, mixes: impl Iterator<Item = &'a Repeat>, what: usize) -> Vec<usize> {
        let mut by: Vec<usize> = mixes.flat_map(|q| &q.mix).filter_map(|m| match s.eqs[m.0 as usize].owner { Owner::Con(i) if i as usize != what => Some(i as usize), _ => None }).collect();
        by.sort_unstable();
        by.dedup();
        by
    }
}

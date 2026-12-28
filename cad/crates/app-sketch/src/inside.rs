//! What the tests of this crate look at from outside: the equations behind a sketch. Not part of the interface.

use crate::equations::{Job, NONE, System};
use crate::model::Sketch;
use crate::state::Analysis;

/// The equations of a sketch as it stands.
pub struct Equations(System);

impl Equations {
    pub fn new(sk: &Sketch) -> Self {
        let mut s = System::default();
        s.compile(sk, &Job::default());
        Self(s)
    }
    /// How many there are.
    pub fn count(&self) -> usize { self.0.eqs.len() }
    /// The equations of the constraint at this place in the list.
    pub fn of(&self, con: usize) -> std::ops::Range<usize> { self.0.first[con] as usize..self.0.first[con + 1] as usize }
    /// How far equation `i` is off, and its slope for each unknown it speaks about.
    pub fn look(&mut self, i: usize) -> (f64, Vec<(usize, f64)>) {
        self.0.look_one(i, true);
        let mut l: Vec<(usize, f64)> = vec![];
        for (v, g) in self.0.eqs[i].of.into_iter().zip(self.0.g[i]) {
            if v == NONE { continue; }
            match l.iter_mut().find(|e| e.0 == v as usize) { Some(e) => e.1 += g, None => l.push((v as usize, g)) }
        }
        (self.0.c[i], l)
    }
    /// The unknown `v`: two for each point, then six for the axes, then one radius for each thing.
    pub fn x(&mut self, v: usize) -> &mut f64 { &mut self.0.x[v] }
}

/// The equations taken apart.
pub struct Apart {
    /// All of them over the unknowns that are in use.
    pub rows: Vec<Vec<f64>>,
    pub unknowns: usize,
    /// How many unknowns are claimed.
    pub rank: usize,
    /// How everything moves along each free direction.
    pub ways: Vec<Vec<f64>>,
    pub repeats: Vec<Again>,
}

/// An equation that repeats others: `mix` tells how much of each, once it is divided by its length `l`.
pub struct Again { pub eq: usize, pub l: f64, pub mix: Vec<(usize, f64)> }

/// Solves a sketch and takes its equations apart. `None` if it does not hold.
pub fn apart(sk: &Sketch) -> Option<Apart> {
    let mut s = System::new(sk, &Job::default());
    if !s.fit { return None; }
    let a = Analysis::new(&mut s, None);
    let rows = s.eqs.iter().zip(&s.g).map(|(e, g)| {
        let mut r = vec![0.0; a.vars.len()];
        for (v, g) in e.of.into_iter().zip(g) { if v != NONE && a.id[v as usize] != NONE { r[a.id[v as usize] as usize] += g; } }
        r
    }).collect();
    Some(Apart {
        rows,
        unknowns: a.vars.len(),
        rank: a.rows.len(),
        ways: (0..a.free.len() as u32).map(|k| a.basis(k)).collect(),
        repeats: a.repeat.iter().map(|q| Again { eq: q.eq as usize, l: q.l, mix: q.mix.iter().map(|&(i, f)| (i as usize, f)).collect() }).collect(),
    })
}

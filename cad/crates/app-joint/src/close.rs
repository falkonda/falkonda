//! Closing loops: from numbers for which they are open to the nearest ones for which they are shut.
//!
//! The gap is made smaller step by step and all its parts at the same rate, so the way there is the one a hand would push it, and an
//! elbow stays on its side. Only if that way ends before the loops are shut, other starts are tried.

use crate::look::Look;
use crate::mech::{Mech, State};
use crate::model::Kind;
use crate::net::{Net, Rows};
use std::f64::consts::TAU;

/// Below this part of the size a gap is rounding.
pub const SHUT: f64 = 2e-14;
/// A gap of this part of the size is forgiven if nothing closes it: joints that say the same thing twice never say it to the last digit.
pub const FORGIVEN: f64 = 1e-6;
/// The same in mm. Shapes themselves are no better than this last bit, so it also holds for the smallest things.
pub fn fine(size: f64) -> f64 { (FORGIVEN * size).max(1e-7) }

/// Numbers that look like chance but are the same each time.
#[derive(Clone, Debug)]
pub struct Chance(pub u64);
impl Chance {
    /// Between minus one and one.
    pub fn next(&mut self) -> f64 { self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); (self.0 >> 11) as f64 / (1u64 << 52) as f64 - 1.0 }
}

impl Net {
    /// Closes all loops with as little motion as it takes. Gives the largest gap that is left, in mm.
    pub fn close(&mut self, m: &Mech, st: &mut State, look: &mut Look, tries: usize) -> f64 {
        if self.loops.is_empty() { return 0.0; }
        let from = st.clone();
        let mut best = (self.run(m, st, look, &from), st.clone());
        let fine = fine(self.size);
        if best.0 <= fine { return best.0; }
        // it ended before it was shut: look for another start, the near ones first
        let (mut found, mut far) = (0, f64::INFINITY);
        let (mut chance, mut z) = (Chance(0x1234_5678), vec![]);
        // of a screw also a few full turns more or less, for the place alone tells them badly
        let turn: Vec<f64> = self.vars.iter().map(|&v| m.vars[v as usize].dofs.iter().map(|&d| &m.dofs[d as usize]).find(|d| matches!(m.edges[d.edge as usize].kind, Kind::Screw { .. })).map_or(0.0, |d| TAU / d.s.abs() * m.vars[v as usize].unit)).collect();
        let turns: Vec<(u32, f64)> = m.turns.iter().copied().filter(|t| self.place(t.0).is_some()).collect();
        for t in 0..tries {
            let wide = (t + 1) as f64 / tries as f64;
            let by: Vec<f64> = (0..self.len()).map(|i| {
                let (lo, hi) = self.room(m, &from, i);
                let full = if turn[i] > 0.0 && t % 2 == 1 { (chance.next() * 3.49).round() * turn[i] } else { 0.0 };
                (chance.next() * wide * 2.5 * self.size + full).clamp(lo.min(0.0), hi.max(0.0))
            }).collect();
            *st = from.clone();
            if t == 0 && !turns.is_empty() { for &(v, y) in &turns { let x = &m.vars[v as usize]; st.y[v as usize] = y.clamp(x.lo, x.hi); } } else { m.go(st, &self.vars, &by); }
            self.look(m, st, look);
            let c = self.run(m, st, look, &from);
            if c > fine { if c < best.0 && found == 0 { best = (c, st.clone()); } continue; }
            self.apart(m, &from, st, &mut z);
            let d = crate::dense::norm(&z);
            if d < far { (far, best) = (d, (c, st.clone())); }
            found += 1;
            if found == 4 { break; }
        }
        *st = best.1;
        self.look(m, st, look);
        best.0
    }

    /// One way from where it stands. `from` is what it should stay near to.
    pub fn run(&mut self, m: &Mech, st: &mut State, look: &mut Look, from: &State) -> f64 {
        let (n, size) = (self.len(), self.size);
        let (mut g, mut s, mut held) = (vec![0.0; n], vec![0.0; n], vec![false; n]);
        let (mut old, mut soft) = (vec![], 0.0);
        let (mut c, mut mark) = (self.slope(m, look), f64::INFINITY);
        for i in 0..200 {
            if c <= SHUT * size || !c.is_finite() { break; }
            // it has come to where nothing goes on
            if i % 10 == 0 { if c > 0.7 * mark && c > fine(size) { break; } mark = c; }
            // while there is a real gap it also looks for the nearest way out, later only for a shut one
            if i > 0 && i < 12 && c > 1e-5 * size { self.apart(m, from, st, &mut g); } else { g.fill(0.0); }
            old.clone_from(&self.gaps);
            self.bounded_step(m, st, &g, &old, soft, None, &mut held, &mut s);
            let long = s.iter().fold(0.0f64, |a, b| a.max(b.abs()));
            if !long.is_finite() { break; }
            // a tiny gap is not worth a long way
            if c <= fine(size) && long > 10.0 * (size * c).sqrt() {
                soft = if soft == 0.0 { 1e2 } else { soft * 1e2 };
                if soft > 1e13 { break; }
                continue;
            }
            let mut f = (0.35 * size / long.max(1e-300)).min(1.0);
            let was = st.clone();
            let next = loop {
                let by: Vec<f64> = s.iter().map(|s| s * f).collect();
                m.go(st, &self.vars, &by);
                self.look(m, st, look);
                let c1 = self.measure(m, look);
                // what is left should be what the slopes foretold
                let wrong = self.gaps.iter().zip(&old).flat_map(|(a, b)| a.iter().zip(b)).map(|(a, b)| (a - (1.0 - f) * b).abs()).fold(0.0, f64::max);
                if c1 < c && wrong <= 0.6 * f * c { break Some(c1); }
                st.clone_from(&was);
                f *= 0.5;
                if f < 1e-5 || c <= 1e-11 * size { break None; }
            };
            if next.is_none() { self.look(m, st, look); self.slope(m, look); break; }
            c = self.slope(m, look);
        }
        c
    }

    /// [`Net::step`], but no number goes past its limits: those that would are taken there and the others do the rest.
    pub fn bounded_step(&mut self, m: &Mech, st: &State, g: &[f64], gaps: &[[f64; 6]], soft: f64, pull: Option<&Rows>, held: &mut [bool], s: &mut [f64]) {
        held.copy_from_slice(&self.led);
        for (i, s) in s.iter_mut().enumerate() { if held[i] { *s = self.push[i]; } }
        for _ in 0..6 {
            self.step(g, held, gaps, pull, soft, s);
            let mut more = false;
            for i in 0..s.len() {
                if held[i] { continue; }
                let (lo, hi) = self.room(m, st, i);
                if s[i] < lo || s[i] > hi { s[i] = s[i].clamp(lo.min(0.0), hi.max(0.0)); held[i] = true; more = true; }
            }
            if !more { return; }
        }
        for i in 0..s.len() { if !self.led[i] { let (lo, hi) = self.room(m, st, i); s[i] = s[i].clamp(lo.min(0.0), hi.max(0.0)); } }
    }
}

impl Net {
    /// Brings all loops as near to shut as they come together, where they cannot be shut.
    pub fn least(&mut self, m: &Mech, st: &mut State, look: &mut Look) {
        let n = self.len();
        let (g, mut s, mut held) = (vec![0.0; n], vec![0.0; n], vec![false; n]);
        let sum = |gaps: &[[f64; 6]]| gaps.iter().flatten().map(|v| v * v).sum::<f64>();
        self.slope(m, look);
        let (mut f, mut firm) = (sum(&self.gaps), 1e-2);
        for _ in 0..300 {
            let gaps = self.gaps.clone();
            self.bounded_step(m, st, &g, &gaps, firm / 1e-12, None, &mut held, &mut s);
            let long = s.iter().fold(0.0f64, |a, b| a.max(b.abs()));
            if !long.is_finite() || long < 1e-9 * self.size { return; }
            let was = st.clone();
            m.go(st, &self.vars, &s.iter().map(|s| s * (0.35 * self.size / long).min(1.0)).collect::<Vec<_>>());
            self.look(m, st, look);
            self.measure(m, look);
            let f1 = sum(&self.gaps);
            if f1 < f {
                let little = f - f1 < 1e-10 * f;
                f = f1;
                self.slope(m, look);
                firm = (firm * 0.3).max(1e-9);
                if little { return; }
            } else {
                st.clone_from(&was);
                self.look(m, st, look);
                self.slope(m, look);
                firm *= 6.0;
                if firm > 1e8 { return; }
            }
        }
    }
}

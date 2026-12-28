//! What can still move, and in how many ways.

use crate::assembly::Assembly;
use crate::close::Chance;
use crate::dense;
use crate::look::Look;
use crate::mech::{Mech, NONE, State as Numbers};
use crate::model::CompId;
use crate::net::Net;
use crate::pose::{Rt, Twist};
use crate::solve::Stand;
use crate::words::Refusal;

/// Everything a screen shows about how well an assembly is held.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// In how many ways things can still move. 0: everything is held.
    pub free: usize,
    /// The components that can still move, each with the number of ways, from 1 to 6. Limits and what stands at them do not count.
    pub loose: Vec<(CompId, usize)>,
    /// Which joints cannot hold together, and why. The rest is then judged without them.
    pub clash: Option<Refusal>,
}

impl Assembly {
    /// What is loose, and what contradicts.
    pub fn state(&self) -> State {
        let (m, s, clash) = self.settled();
        let f = Free::new(&m, &s);
        State { free: f.count(), loose: f.loose(self), clash }
    }
    /// The assembly ready for work with all loops shut, and why some joints had to be left out for that.
    pub(crate) fn settled(&self) -> (Mech, Stand, Option<Refusal>) {
        let m = Mech::new(self, None);
        let mut s = Stand::new(&m);
        if s.close(&m, 24) && m.wrong.is_empty() { return (m, s, None); }
        // without what is in the way, one set of joints after the other
        let mut on = vec![true; self.joints.len() + self.links.len()];
        let mut first = None;
        for _ in 0..32 {
            let Some((why, out)) = self.clash(&on) else { break };
            first.get_or_insert(why);
            on[out] = false;
            let m = Mech::new(self, Some(&on));
            let mut s = Stand::new(&m);
            if s.close(&m, 24) && m.wrong.is_empty() { return (m, s, first); }
        }
        on.fill(false);
        let m = Mech::new(self, Some(&on));
        let s = Stand::new(&m);
        (m, s, first)
    }
}

/// How often motions are tried out: more than the ways that are told one by one.
const TRIES: usize = 20;

/// What can move, limits aside.
pub struct Free {
    pub m: Mech,
    /// Everything at a place next to where it stands where nothing special holds, or right there.
    pub s: Stand,
    /// In how many ways each loop group can move.
    pub dims: Vec<usize>,
    /// Several motions of all numbers at once, in mm: whatever can move does so in one of them.
    pub motions: Vec<Vec<f64>>,
}

impl Free {
    pub fn new(m: &Mech, s: &Stand) -> Self {
        let mut m = m.clone();
        m.plain();
        for v in &mut m.vars { (v.lo, v.hi) = (f64::NEG_INFINITY, f64::INFINITY); }
        let (mut s, mut chance) = (s.clone(), Chance(77));
        let mut motions: Vec<Vec<f64>> = (0..TRIES).map(|_| m.vars.iter().map(|v| if v.group == NONE { chance.next() * m.size } else { 0.0 }).collect()).collect();
        let mut dims = vec![];
        for g in 0..m.groups.len() as u32 {
            let mut net = Net::new(&m, &[g], &[]);
            let (dim, its) = net.free(&m, &mut s.st, &mut s.look, &mut chance);
            for (all, it) in motions.iter_mut().zip(&its) { for (v, z) in net.vars.iter().zip(it) { all[*v as usize] = *z; } }
            dims.push(dim);
        }
        s.x = m.stand(&s.look);
        Self { m, s, dims, motions }
    }
    /// All ways together: six for whatever hangs on nothing, one for each number outside of loops, and what the loops leave.
    pub fn count(&self) -> usize {
        let hang = (1..self.m.bodies.len()).filter(|&b| self.m.root[b] as usize == b).count();
        6 * hang + self.m.vars.iter().filter(|v| v.group == NONE).count() + self.dims.iter().sum::<usize>()
    }
    /// In how many ways each body moves, seen from the world.
    pub fn ways_of_bodies(&self) -> Vec<usize> {
        let m = &self.m;
        let go: Vec<Vec<Twist>> = self.motions.iter().map(|z| m.speeds(&self.s.look, &self.s.x, z)).collect();
        (0..m.bodies.len()).map(|b| {
            if m.root[b] != 0 { return 6; }
            // about its own place, so that a long way from the origin does not blur it
            let rows: Vec<Vec<f64>> = go.iter().map(|g| { let (w, v) = (g[b].w * m.size, g[b].at(self.s.x[b].t)); vec![w.x, w.y, w.z, v.x, v.y, v.z] }).collect();
            let most = rows.iter().map(|r| dense::norm(r)).fold(0.0, f64::max);
            if !(most > 1e-7 * m.size) { 0 } else { 6 - dense::open(&rows, 6, 1e-6 * most).len() }
        }).collect()
    }
    fn loose(&self, asm: &Assembly) -> Vec<(CompId, usize)> {
        let n = self.ways_of_bodies();
        asm.comps.iter().enumerate().filter_map(|(i, c)| Some((c.id, n[self.m.at(i)?.0 as usize])).filter(|l| l.1 > 0)).collect()
    }
}

impl Mech {
    /// How fast every body goes when the numbers change at these rates, in mm. What hangs on nothing stays with its first body.
    pub fn speeds(&self, look: &Look, x: &[Rt], z: &[f64]) -> Vec<Twist> {
        let mut go = vec![Twist::NONE; self.bodies.len()];
        for b in &self.tree {
            let e = &self.edges[b.edge as usize];
            let a = &x[e.a as usize];
            let mut t = Twist::NONE;
            for k in 0..e.n {
                let d = &self.dofs[(e.dof + k) as usize];
                if d.var != NONE { t = t.plus(&look.ax[b.edge as usize][k as usize].times(d.s * z[d.var as usize] / self.vars[d.var as usize].unit)); }
            }
            let t = a.motion(&t).times(if b.ahead { 1.0 } else { -1.0 });
            go[b.body as usize] = go[b.from as usize].plus(&t);
        }
        go
    }
}

impl Net {
    /// How many ways the loops leave open at one place, by their slopes alone. Leaves what [`Net::open`] needs.
    fn count(&mut self, m: &Mech, look: &Look) -> usize { self.slope(m, look); self.len().saturating_sub(self.rank()) }
    /// A motion that leaves all loops shut, of length one.
    fn some(&self, chance: &mut Chance) -> Vec<f64> {
        let mut d: Vec<f64> = (0..self.len()).map(|_| chance.next()).collect();
        for _ in 0..2 { self.open(&mut d); }
        let l = dense::norm(&d);
        if l > 1e-9 { for d in &mut d { *d /= l; } }
        d
    }

    /// In how many ways the numbers can really change, and motions that show all of them.
    ///
    /// Slopes alone can promise too much: two stretched bars between two pins seem to give way, and a flat parallelogram seems to
    /// have two ways although each of its two ends in one. So it is tried out a little further on. If the place is a special one,
    /// `st` is moved a little to where it is not.
    fn free(&mut self, m: &Mech, st: &mut Numbers, look: &mut Look, chance: &mut Chance) -> (usize, Vec<Vec<f64>>) {
        let (k, from) = (self.count(m, look), st.clone());
        if k == 0 { return (0, vec![vec![0.0; self.len()]; TRIES]); }
        let far = 1e-3 * self.size;
        let mut z = vec![];
        // one step along a motion, then shut again: how far it got
        let mut go = |net: &mut Self, d: &[f64], st: &mut Numbers, look: &mut Look| {
            st.clone_from(&from);
            m.go(st, &net.vars, &d.iter().map(|d| d * far).collect::<Vec<_>>());
            net.look(m, st, look);
            let near = st.clone();
            let c = net.run(m, st, look, &near);
            net.apart(m, &from, st, &mut z);
            if c <= crate::close::fine(net.size) { z.iter().map(|z| z / far).collect() } else { vec![0.0; net.len()] }
        };
        let all: Vec<Vec<f64>> = (0..TRIES).map(|_| self.some(chance)).collect();
        let got = go(self, &all[0], st, look);
        let miss = got.iter().zip(&all[0]).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt();
        if miss < 0.3 / (k as f64).sqrt() && self.count(m, look) == k {
            st.clone_from(&from);
            self.look(m, st, look);
            return (k, all);
        }
        // a special place: look around
        let mut best = (0.0, from.clone());
        let mut found: Vec<Vec<f64>> = vec![];
        self.look(m, &from, look);
        self.count(m, look);
        let ways: Vec<Vec<f64>> = (0..(2 * k + 4).min(28)).map(|_| self.some(chance)).collect();
        for d in ways {
            let got = go(self, &d, st, look);
            let l = dense::norm(&got);
            if l > best.0 { best = (l, st.clone()); }
            if l > 0.05 { found.push(got); }
        }
        if best.0 < 0.05 { st.clone_from(&from); self.look(m, st, look); return (0, vec![vec![0.0; self.len()]; TRIES]); }
        st.clone_from(&best.1);
        self.look(m, st, look);
        let here = self.count(m, look);
        let n = self.len();
        let real = if found.len() < k { here } else { n - dense::open(&found, n, 0.05).len() };
        if here <= real { let all = (0..TRIES).map(|_| self.some(chance)).collect(); return (here, all); }
        // some of what the slopes promise goes nowhere even here: count what was reached
        let all = (0..TRIES).map(|_| { let mut d = vec![0.0; n]; for f in &found { let c = chance.next(); for (d, f) in d.iter_mut().zip(f) { *d += c * f; } } d }).collect();
        (real, all)
    }
}


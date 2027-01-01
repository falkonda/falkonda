//! From where the components are to where all joints hold.

use crate::assembly::Assembly;
use crate::close::fine;
use crate::look::Look;
use crate::lead::Went;
use crate::mech::{Mech, NONE, State};
use crate::model::{Joint, Kind, Unit};
use crate::net::Net;
use crate::pose::{DEG, Place, Rt, Twist};
use crate::words::Miss;

/// What came of solving.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Solved {
    /// All joints hold. If not, nothing has moved.
    pub ok: bool,
    /// By how much the worst joint still misses.
    pub off: Miss,
    /// How far the connector or component that moved most has moved, in mm.
    pub moved: f64,
}

impl Miss {
    pub(crate) fn worse(self, o: Self) -> Self { Self { mm: self.mm.max(o.mm), degrees: self.degrees.max(o.degrees) } }
}

impl Assembly {
    /// Brings the components to where every joint holds, with as little motion as it takes and never past a limit.
    ///
    /// It starts from where they are and keeps every part on its side. What stands on the ground stays; where nothing does, the oldest
    /// component stays. If it cannot be done nothing moves, and [`Assembly::state`] says which joints are in each other's way.
    pub fn solve(&mut self) -> Solved {
        if let Some(done) = self.solve_led() { return done; }
        let m = Mech::new(self, None);
        let mut s = Stand::new(&m);
        let ok = m.wrong.is_empty() & s.close(&m, 24);
        let off = s.off(&m);
        Solved { ok, off, moved: if ok { self.write(&m, &mut s) } else { 0.0 } }
    }

    /// By how much the worst joint misses as things stand, limits and links included.
    pub fn off(&self) -> Miss {
        let m = Mech::new(self, None);
        let mut worst = Miss::default();
        for e in &m.edges { worst = worst.worse(self.miss(&self.joints[e.joint as usize])); }
        // rigid joints that hold a body together, and links
        for (i, j) in self.joints.iter().enumerate() { if m.edge_of[i] == NONE && self.sleeps(j).is_none() { worst = worst.worse(self.miss(j)); } }
        for l in self.links.iter().filter(|l| l.on) {
            let at = |v: crate::model::Val| { let i = self.joint_index(v.joint).filter(|&i| m.edge_of[i] != NONE)?; let j = &self.joints[i]; Some((self.values_now(j)[v.k as usize], j.kind.values()[v.k as usize].0)) };
            if l.vals().any(|v| at(v).is_none()) { continue; }
            let Some(b) = at(l.to) else { continue };
            let d = (l.wants(|v| at(v).map_or(0.0, |a| a.0)) - b.0).abs();
            worst = worst.worse(match b.1 { Unit::Mm => Miss { mm: d, degrees: 0.0 }, Unit::Degrees => Miss { mm: 0.0, degrees: d } });
        }
        worst
    }
    /// The numbers of a joint, read off the places.
    pub(crate) fn values_now(&self, j: &Joint) -> [f64; 3] {
        let mut q = j.kind.read(&j.moved(&self.between(j)), &j.inner());
        for (q, (u, _)) in q.iter_mut().zip(j.kind.values()) { *q *= u.factor(); }
        q
    }
    /// How far the two sides of one joint are from the nearest place it allows.
    fn miss(&self, j: &Joint) -> Miss {
        let e = j.moved(&self.between(j));
        let mut q = self.values_now(j);
        for ((q, v), (u, _)) in q.iter_mut().zip(j.values()).zip(j.kind.values()) { *q = v.drive.unwrap_or(v.within(*q)) / u.factor(); }
        let left = j.kind.moves(&q, None, &mut [Twist::NONE; 3]).inverse().of(&e);
        Miss { mm: left.t.norm(), degrees: left.rotation().norm() * DEG }
    }

    /// Writes places and numbers down. What has not moved is not touched. Gives how far the furthest has moved.
    pub(crate) fn write(&mut self, m: &Mech, s: &mut Stand) -> f64 {
        let (mut far, mut moved) = (0.0f64, false);
        let old = s.shown.clone();
        // holders come before what they hold. If one has moved, all it holds has to be written again
        let mut new = vec![false; self.comps.len()];
        for (i, p) in m.pieces.iter().enumerate().filter(|(_, p)| p.top != NONE && p.body != NONE) {
            let (c, now) = (p.top as usize, s.x[p.body as usize].of(&p.rel));
            let mut up = self.comps[c].holder.and_then(|h| self.comp_index(h));
            let mut rides = false;
            while let Some(h) = up { rides |= new[h]; up = self.comps[h].holder.and_then(|h| self.comp_index(h)); }
            if !rides && is_still(&now, &old[i], m.size) { continue; }
            s.shown[i] = now;
            far = far.max(now.t.dist(old[i].t));
            let world = Place::from(&now);
            self.comps[c].place = if self.comps[c].holder.is_some() { self.into_holder(self.comps[c].holder, &world) } else { world };
            (new[c], moved) = (true, true);
        }
        let before: Vec<[f64; 3]> = m.edges.iter().map(|e| self.joints[e.joint as usize].inner()).collect();
        for (i, e) in m.edges.iter().enumerate() {
            let mut q = m.numbers(&s.st, i as u32);
            let j = &self.joints[e.joint as usize];
            if let Some(b) = s.st.balls.get(e.ball as usize) { q = j.kind.read(&Rt::from_quat(*b, kern_math::Vec3::ZERO), &j.inner()); }
            moved |= self.note(e.joint as usize, &q, m.size);
            for (c, f, body) in [(&self.joints[e.joint as usize].a, &e.fa, e.a), (&self.joints[e.joint as usize].b, &e.fb.inverse(), e.b)] {
                let Some(k) = self.comp_index(c.on) else { continue };
                let p = m.piece_of[k] as usize;
                far = far.max(s.x[body as usize].point(f.t).dist(old[p].point(m.pieces[p].rel.local(f.t))));
            }
        }
        if !moved { return far; }
        for (e, q) in m.edges.iter().zip(before) { let now = self.joints[e.joint as usize].inner(); self.joints[e.joint as usize].went = Went(std::array::from_fn(|k| now[k] - q[k])); }
        // joints that sleep only tell where they are
        for i in 0..self.joints.len() {
            if m.edge_of[i] != NONE || self.joints[i].kind.free() == 0 { continue; }
            let j = &self.joints[i];
            let q = j.kind.read(&j.moved(&self.between(j)), &j.inner());
            self.note(i, &q, m.size);
        }
        self.touch();
        far
    }
    /// Writes the numbers of a joint down unless they are the same but for rounding, a little more of it than places are allowed.
    fn note(&mut self, i: usize, q: &[f64; 3], size: f64) -> bool {
        let j = &self.joints[i];
        let most = |u: Unit, now: f64| match u { Unit::Mm => 1e-11 * size + 1e-14 * now.abs(), Unit::Degrees => 5e-10 + 1e-14 * now.abs() };
        // the angles of a ball change much with little where it is tilted far, so there it goes by the rotation
        let same = if j.kind == Kind::Ball { let at = |q: &[f64; 3]| j.kind.moves(q, None, &mut [Twist::NONE; 3]); at(q).inverse().of(&at(&j.inner())).rotation().norm() <= 1e-11 && q.iter().zip(j.inner()).all(|(a, b)| (a - b).abs() < 3.0) } else {
            j.values().iter().zip(j.kind.values()).zip(q).all(|((v, (u, _)), q)| (q * u.factor() - v.now).abs() <= most(*u, v.now))
        };
        if !same { self.write_values(i, q); }
        !same
    }
}

/// An assembly with its numbers, its joints worked out and its bodies in place.
#[derive(Clone, Debug)]
pub struct Stand {
    pub st: State,
    pub look: Look,
    pub x: Vec<Rt>,
    /// Where each piece is in the assembly as it was written last.
    pub shown: Vec<Rt>,
    /// Groups of loops that could not be shut. Their numbers are as they were.
    pub open: Vec<u32>,
}

impl Stand {
    pub fn new(m: &Mech) -> Self { let look = m.look(&m.state); Self { st: m.state.clone(), x: m.stand(&look), look, shown: m.pieces.iter().map(|p| p.was).collect(), open: vec![] } }
    /// Closes all loops. `false` if some stay open.
    pub fn close(&mut self, m: &Mech, tries: usize) -> bool {
        self.open.clear();
        for g in 0..m.groups.len() as u32 {
            let mut net = Net::new(m, &[g], &[]);
            let first = net.measure(m, &self.look);
            // what is shut stays as it is
            if first <= 1e-12 * net.size { continue; }
            let tries = tries.min(1 + 4000 / net.len().max(1));
            let was = self.st.clone();
            let c = net.close(m, &mut self.st, &mut self.look, tries);
            if c <= fine(net.size) && c < 0.5 * first { continue; }
            // and so does what cannot be shut any better, for joints that say the same thing twice do not say it to the last digit
            if first > fine(net.size) { self.open.push(g); }
            self.st = was;
            net.look(m, &self.st, &mut self.look);
        }
        self.x = m.stand(&self.look);
        self.open.is_empty() && self.dead_loops_hold(m)
    }
    /// Takes everything that hangs on open loops or on `wrong` joints as written already: it only moves when something carries it.
    pub fn leave(&mut self, m: &Mech) {
        let bad = |b: u32| m.steps_to(b).iter().any(|&(e, _)| {
            let e = &m.edges[e as usize];
            m.wrong.binary_search(&e.joint).is_ok() || m.dofs[e.dof as usize..(e.dof + e.n) as usize].iter().any(|d| d.var != NONE && self.open.contains(&m.vars[d.var as usize].group))
        });
        let bad: Vec<bool> = (0..m.bodies.len() as u32).map(bad).collect();
        for (i, p) in m.pieces.iter().enumerate() { if p.body != NONE && bad[p.body as usize] { self.shown[i] = self.x[p.body as usize].of(&p.rel); } }
    }
    /// Whether loops that have no open number are shut.
    pub fn dead_loops_hold(&self, m: &Mech) -> bool {
        m.loops.iter().filter(|l| l.group == NONE).all(|l| {
            let (mm, angle) = m.opens(&self.look, l);
            mm <= fine(l.arm) && angle * l.arm <= fine(l.arm)
        })
    }
    /// The worst gap of all loops.
    pub fn off(&self, m: &Mech) -> Miss {
        m.loops.iter().fold(Miss::default(), |w, l| { let (mm, angle) = m.opens(&self.look, l); w.worse(Miss { mm, degrees: angle * DEG }) })
    }
}

/// Whether two places are the same but for rounding. So what is solved already stays as it is to the last bit.
fn is_still(a: &Rt, b: &Rt, size: f64) -> bool {
    a.t.dist(b.t) <= 1e-12 * size + 1e-14 * a.t.norm() && [(a.x, b.x), (a.y, b.y), (a.z, b.z)].iter().all(|(a, b)| a.dist(*b) <= 1e-12)
}

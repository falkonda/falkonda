//! Where everything is for given numbers, and how it goes when they change a little.

use crate::mech::{Loop, Mech, NONE, State};
use crate::pose::DEG;
use crate::pose::{Rt, Twist, mul, unit};
use kern_math::Vec3;

/// A way through joints: around a loop, or from the ground to a body.
#[derive(Clone, Debug, Default)]
pub struct Chain {
    pub steps: Vec<(u32, bool)>,
    /// Every number on the way, in the order in which it moves what comes after it.
    pub items: Vec<Item>,
    /// The open numbers among them, each once.
    pub cols: Vec<u32>,
}

/// One number on a way: which one of its joint, which column it adds to and by which factor.
#[derive(Clone, Copy, Debug)]
pub struct Item { pub k: u8, pub col: u32, pub f: f64 }

/// Every joint worked out for one state.
#[derive(Clone, Debug, Default)]
pub struct Look {
    /// Side b as seen from side a, and the small motions of the numbers seen from side a.
    pub t: Vec<Rt>,
    pub ax: Vec<[Twist; 3]>,
    /// How the rows stand.
    pub rows: Vec<Stands>,
}

/// By how much a row is off, how that changes with each of its numbers, and how much it bends with the one of its law.
#[derive(Clone, Debug, Default)]
pub struct Stands { pub off: f64, pub per: Vec<f64>, pub bend: f64 }

impl Mech {
    /// The numbers of a joint in a state.
    pub fn numbers(&self, st: &State, e: u32) -> [f64; 3] {
        let edge = &self.edges[e as usize];
        let mut q = [0.0; 3];
        for (q, d) in q.iter_mut().zip(&self.dofs[edge.dof as usize..(edge.dof + edge.n) as usize]) { *q = if d.var == NONE { d.o } else { d.s * st.y[d.var as usize] + d.o }; }
        q
    }

    /// Works out one row.
    pub fn look_row(&self, st: &State, r: u32, out: &mut Look) {
        let at = |d: u32| { let d = &self.dofs[d as usize]; if d.var == NONE { d.o } else { d.s * st.y[d.var as usize] + d.o } };
        let (row, to) = (&self.rows[r as usize], &mut out.rows[r as usize]);
        to.off = row.o + row.terms.iter().map(|(d, f)| f * at(*d)).sum::<f64>();
        to.per.clear();
        to.per.extend(row.terms.iter().map(|t| t.1));
        to.bend = 0.0;
        if let Some((d, law, f)) = &row.law { let (v, s, b) = law.look(at(*d) * DEG); to.off += v / f; to.per.push(s * DEG / f); to.bend = b * DEG * DEG / f; }
    }
    /// Works out one joint.
    #[inline]
    pub fn look_one(&self, st: &State, e: u32, out: &mut Look) {
        let edge = &self.edges[e as usize];
        let ax = &mut out.ax[e as usize];
        let ball = st.balls.get(edge.ball as usize).copied();
        let m = edge.kind.moves(&self.numbers(st, e), ball, ax);
        for a in &mut ax[..edge.n as usize] { *a = edge.fa.motion(a); }
        out.t[e as usize] = edge.fa.of(&m).of(&edge.fb);
    }
    /// Works out all joints.
    pub fn look(&self, st: &State) -> Look {
        let mut out = Look { t: vec![Rt::HOME; self.edges.len()], ax: vec![[Twist::NONE; 3]; self.edges.len()], rows: vec![Stands::default(); self.rows.len()] };
        for e in 0..self.edges.len() as u32 { self.look_one(st, e, &mut out); }
        for r in 0..self.rows.len() as u32 { self.look_row(st, r, &mut out); }
        out
    }

    /// Where every body is. What hangs on nothing stays where its first body was.
    pub fn stand(&self, look: &Look) -> Vec<Rt> {
        let mut x: Vec<Rt> = (0..self.bodies.len() as u32).map(|b| *self.was(b)).collect();
        for b in &self.tree {
            let t = &look.t[b.edge as usize];
            x[b.body as usize] = x[b.from as usize].of(&if b.ahead { *t } else { t.inverse() });
        }
        x
    }

    /// Makes a way ready. `keep` tells which open numbers count.
    pub fn chain(&self, steps: Vec<(u32, bool)>, keep: impl Fn(u32) -> bool) -> Chain {
        let mut c = Chain { steps, ..Chain::default() };
        // where a number has its column already
        let mut col: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        for &(e, ahead) in &c.steps {
            let edge = &self.edges[e as usize];
            for i in 0..edge.n {
                let k = if ahead { i } else { edge.n - 1 - i };
                let d = &self.dofs[(edge.dof + k) as usize];
                let f = if ahead { d.s } else { -d.s };
                if d.var == NONE || !keep(d.var) { c.items.push(Item { k: k as u8, col: NONE, f }); continue; }
                let at = *col.entry(d.var).or_insert_with(|| { c.cols.push(d.var); c.cols.len() as u32 - 1 });
                c.items.push(Item { k: k as u8, col: at, f });
            }
        }
        c
    }
    /// The numbers of a row, made ready like a way that leads nowhere.
    pub fn chain_of(&self, r: u32) -> Chain {
        let mut c = Chain::default();
        for d in self.rows[r as usize].dofs() {
            let d = &self.dofs[d as usize];
            if d.var == NONE { c.items.push(Item { k: 0, col: NONE, f: 0.0 }); continue; }
            let col = c.cols.iter().position(|v| *v == d.var).unwrap_or_else(|| { c.cols.push(d.var); c.cols.len() - 1 });
            c.items.push(Item { k: 0, col: col as u32, f: d.s });
        }
        c
    }
    /// The way from what a body hangs on to the body.
    pub fn steps_to(&self, body: u32) -> Vec<(u32, bool)> {
        let (mut at, mut out) = (body, vec![]);
        while self.branch[at as usize] != NONE { let b = &self.tree[self.branch[at as usize] as usize]; out.push((b.edge, b.ahead)); at = b.from; }
        out.reverse();
        out
    }

    /// Goes a way from `start` and gives where it ends. `out` gets the small motion each number makes of all that comes after it.
    pub fn walk(&self, look: &Look, c: &Chain, start: &Rt, out: &mut Vec<Twist>) -> Rt {
        out.clear();
        let (mut x, mut items) = (*start, c.items.iter());
        for &(e, ahead) in &c.steps {
            let t = &look.t[e as usize];
            let from = if ahead { x } else { x.of(&t.inverse()) };
            for _ in 0..self.edges[e as usize].n {
                let Some(i) = items.next() else { break };
                out.push(if i.col == NONE { Twist::NONE } else { from.motion(&look.ax[e as usize][i.k as usize]).times(i.f) });
            }
            x = if ahead { x.of(t) } else { from };
        }
        x
    }
    /// The same without the motions.
    pub fn end(&self, look: &Look, c: &Chain, start: &Rt) -> Rt {
        c.steps.iter().fold(*start, |x, &(e, ahead)| { let t = &look.t[e as usize]; x.of(&if ahead { *t } else { t.inverse() }) })
    }

    /// Changes numbers by `dz`, each in mm of motion.
    pub fn go(&self, st: &mut State, vars: &[u32], dz: &[f64]) {
        let mut turned: Vec<(u32, [f64; 3])> = vec![];
        for (&v, dz) in vars.iter().zip(dz) {
            let x = &self.vars[v as usize];
            let d = dz / x.unit;
            if x.ball == NONE { st.y[v as usize] += d; continue; }
            if turned.last().is_none_or(|t| t.0 != x.ball) { turned.push((x.ball, [0.0; 3])); }
            if let Some(t) = turned.last_mut() { t.1[self.dofs[x.lead as usize].k as usize] = d; }
        }
        for (b, d) in turned {
            let [x, y, z] = d.map(|d| (d / 2.0).sin_cos());
            let q = mul(mul([x.1, x.0, 0.0, 0.0], [y.1, 0.0, y.0, 0.0]), [z.1, 0.0, 0.0, z.0]);
            st.balls[b as usize] = unit(mul(q, st.balls[b as usize]));
        }
    }
    /// How far number `v` is from `a` to `b`, in mm of motion.
    pub fn apart(&self, a: &State, b: &State, v: u32) -> f64 {
        let x = &self.vars[v as usize];
        if x.ball == NONE { return (b.y[v as usize] - a.y[v as usize]) * x.unit; }
        let r = crate::pose::rotation(mul(b.balls[x.ball as usize], crate::pose::conj(a.balls[x.ball as usize])));
        [r.x, r.y, r.z][self.dofs[x.lead as usize].k as usize] * x.unit
    }

    /// Once around a loop.
    pub fn round(&self, look: &Look, l: &Loop) -> Rt { l.steps.iter().fold(Rt::HOME, |x, &(e, ahead)| { let t = &look.t[e as usize]; x.of(&if ahead { *t } else { t.inverse() }) }) }
    /// By how much a loop does not close: first the rotation, then the gap, both in mm.
    pub fn gap(&self, l: &Loop, end: &Rt) -> [f64; 6] {
        let (r, g) = (end.rotation() * l.arm, (end.point(l.at) - l.at) * l.scale);
        [r.x, r.y, r.z, g.x, g.y, g.z]
    }
    /// The same as somebody would measure it: the gap in mm and the angle.
    pub fn gap_plain(&self, l: &Loop, end: &Rt) -> (f64, f64) { ((end.point(l.at) - l.at).norm(), end.rotation().norm()) }

    /// By how much a loop or a row is open, as somebody would measure it: in mm and as an angle.
    pub fn opens(&self, look: &Look, l: &Loop) -> (f64, f64) {
        if l.row == NONE { return self.gap_plain(l, &self.round(look, l)); }
        let off = look.rows[l.row as usize].off.abs();
        if self.rows[l.row as usize].turns { (0.0, off) } else { (off, 0.0) }
    }
    /// How much one of what a row counts is in mm.
    pub fn weight(&self, l: &Loop) -> f64 { if self.rows[l.row as usize].turns { l.arm } else { 1.0 } }

    /// How the gap of a loop changes with each of its numbers. `go` are the motions around it.
    pub fn slopes(&self, l: &Loop, c: &Chain, end: &Rt, go: &[Twist], out: &mut Vec<[f64; 6]>) {
        out.clear();
        out.resize(c.cols.len(), [0.0; 6]);
        let (at, r) = (end.point(l.at), end.rotation());
        for (i, t) in c.items.iter().zip(go).filter(|(i, _)| i.col != NONE) {
            let (w, v) = (back(r, t.w) * l.arm, t.at(at) * l.scale);
            let o = &mut out[i.col as usize];
            for (o, d) in o.iter_mut().zip([w.x, w.y, w.z, v.x, v.y, v.z]) { *o += d; }
        }
    }
}

/// How the rotation `r`, told as an axis with a length, changes when a small turn `w` comes after it.
fn back(r: Vec3, w: Vec3) -> Vec3 {
    let a = r.norm();
    if a < 1e-9 { return w; }
    // half an angle over its tangent, taken from one: a²/12 for small angles
    let h = a / 2.0;
    let k = if a < 1e-2 { (1.0 / 12.0 + a * a / 720.0) * a * a } else { 1.0 - h * h.cos() / h.sin().max(1e-9) };
    let u = r / a;
    w - r.cross(w) * 0.5 + u.cross(u.cross(w)) * k
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose::{DEG, Place};

    #[test]
    fn rotations_change_as_told() {
        let turn = |v: Vec3| Rt::from(&Place::turned(Vec3::ZERO, v, v.norm() * DEG).unwrap());
        for a in [1e-6, 1e-3, 5e-3, 0.02, 0.5, 2.0, 3.0] {
            let r = Vec3::new(1.0, -2.0, 0.5).normalized().unwrap() * a;
            for w in [Vec3::X, Vec3::Y, Vec3::Z] {
                let h = 1e-6;
                let (p, m) = (turn(w * h).of(&turn(r)).rotation(), turn(w * -h).of(&turn(r)).rotation());
                assert!(((p - m) / (2.0 * h)).dist(back(r, w)) < 1e-7, "{a}: {:?} {:?}", (p - m) / (2.0 * h), back(r, w));
            }
        }
    }
}

//! An assembly made ready for solving: as few bodies, numbers and loops as it really has.
//!
//! What moves as one piece becomes one body: everything on the ground, a sub-assembly that is not flexible, parts that are held by
//! rigid joints. The other joints are the edges between bodies. A tree of them says where every body is once the numbers of the joints
//! are known, so an open chain has no equations at all. Each edge that is left over closes a loop, and only loops have to be solved.
//! Links between numbers go first: each writes one number as a multiple of another.

use crate::assembly::Assembly;
use crate::law::Law;
use crate::model::{How, Kind, Unit};
use crate::pose::Rt;
use kern_math::{Aabb3, Vec3};
use std::collections::VecDeque;

/// No such thing.
pub const NONE: u32 = u32::MAX;

/// What moves as one because of what holds what. The first one is the ground.
#[derive(Clone, Debug)]
pub struct Piece {
    /// The component whose place moves all of it, [`NONE`] for the ground.
    pub top: u32,
    pub body: u32,
    /// Its place in its body.
    pub rel: Rt,
    /// Where it was before solving.
    pub was: Rt,
    /// It has a shape, or a joint takes hold of it.
    pub real: bool,
}

/// A joint between two bodies.
#[derive(Clone, Debug)]
pub struct Edge {
    /// Its place among the joints of the assembly.
    pub joint: u32,
    pub a: u32,
    pub b: u32,
    pub kind: Kind,
    /// From body `a` to the first connector with its offset, and from where the numbers lead to body `b`.
    pub fa: Rt,
    pub fb: Rt,
    /// Its first number, and how many it has.
    pub dof: u32,
    pub n: u32,
    /// The rotation of a ball that is not told by angles, by its place in [`State::balls`].
    pub ball: u32,
}

/// One number of a joint: `s · y[var] + o`, or only `o` if it is known.
#[derive(Clone, Copy, Debug)]
pub struct Dof {
    pub edge: u32,
    pub k: u8,
    pub var: u32,
    pub s: f64,
    pub o: f64,
}

/// A number that is still open, and all numbers of joints that hang on it.
#[derive(Clone, Debug)]
pub struct Var {
    pub lo: f64,
    pub hi: f64,
    /// How many mm of motion one unit stands for, to weigh angles against ways.
    pub unit: f64,
    /// The number it is told by: the one that leads the others.
    pub lead: u32,
    pub dofs: Vec<u32>,
    /// The first loop group it is in, or [`NONE`].
    pub group: u32,
    /// The ball it turns.
    pub ball: u32,
}

/// The way from one body to the next in the tree. `ahead`: from side a to side b.
#[derive(Clone, Copy, Debug)]
pub struct Branch { pub body: u32, pub from: u32, pub edge: u32, pub ahead: bool }

/// A link that no ratio alone can tell, such as a cam: `Σ f · number + law(number) + o` has to be 0.
#[derive(Clone, Debug)]
pub struct Row {
    /// Its place among the links, counted on behind the joints.
    pub link: u32,
    /// Numbers of joints with their factors.
    pub terms: Vec<(u32, f64)>,
    /// The number a cam turns by, what it makes of it, and how much of what the user sees is one of what it leads.
    pub law: Option<(u32, Law, f64)>,
    pub o: f64,
    /// It is told as an angle.
    pub turns: bool,
}
impl Row {
    /// Every number in it, the one of the law last.
    pub fn dofs(&self) -> impl Iterator<Item = u32> + '_ { self.terms.iter().map(|t| t.0).chain(self.law.iter().map(|l| l.0)) }
}

/// Joints that lead back to where they began.
#[derive(Clone, Debug)]
pub struct Loop {
    /// Edges, each with whether it is gone through from a to b.
    pub steps: Vec<(u32, bool)>,
    /// It is no way through joints but this one of [`Mech::rows`].
    pub row: u32,
    /// Where the gap is measured, seen from the first body, and how much a gap there counts.
    pub at: Vec3,
    pub scale: f64,
    /// How much a rotation counts, in mm.
    pub arm: f64,
    pub group: u32,
}

/// Loops that share numbers, and all numbers in them.
#[derive(Clone, Debug, Default)]
pub struct Group { pub vars: Vec<u32>, pub loops: Vec<u32>, pub size: f64 }

/// The open numbers as they stand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State { pub y: Vec<f64>, pub balls: Vec<[f64; 4]> }

#[derive(Clone, Debug)]
pub struct Mech {
    pub pieces: Vec<Piece>,
    /// For each component its piece, and its place in there.
    pub piece_of: Vec<u32>,
    pub inner: Vec<Rt>,
    /// The first piece of each body.
    pub bodies: Vec<u32>,
    pub edges: Vec<Edge>,
    /// The edge of each joint. A rigid joint that is needed has none.
    pub edge_of: Vec<u32>,
    pub dofs: Vec<Dof>,
    pub vars: Vec<Var>,
    /// Every body but the first of each connected set, the nearer ones first.
    pub tree: Vec<Branch>,
    /// For each body its branch, and the body its set hangs on.
    pub branch: Vec<u32>,
    pub root: Vec<u32>,
    pub loops: Vec<Loop>,
    pub groups: Vec<Group>,
    pub rows: Vec<Row>,
    pub state: State,
    /// Numbers of screws that would be some full turns away if they went by the angle they had before and not by where the parts are.
    pub turns: Vec<(u32, f64)>,
    /// How far everything reaches, in mm.
    pub size: f64,
    /// Joints and links, counted on behind the joints, whose numbers contradict each other already.
    pub wrong: Vec<u32>,
}

impl Mech {
    /// `only` tells for each joint, and behind them for each link, whether it counts.
    pub fn new(asm: &Assembly, only: Option<&[bool]>) -> Self {
        let mut m = Self {
            pieces: vec![Piece { top: NONE, body: 0, rel: Rt::HOME, was: Rt::HOME, real: true }],
            piece_of: vec![], inner: vec![], bodies: vec![], edges: vec![], edge_of: vec![NONE; asm.joints.len()], dofs: vec![], vars: vec![], tree: vec![], branch: vec![], root: vec![],
            loops: vec![], groups: vec![], rows: vec![], state: State::default(), turns: vec![], size: 1.0, wrong: vec![],
        };
        m.cut(asm);
        let joints: Vec<usize> = (0..asm.joints.len()).filter(|&i| only.is_none_or(|o| o[i]) && asm.sleeps(&asm.joints[i]).is_none()).collect();
        m.merge(asm, &joints);
        m.measure(asm, &joints);
        m.number(asm, only);
        m.grow();
        m.close();
        m
    }

    /// Finds the pieces.
    fn cut(&mut self, asm: &Assembly) {
        let n = asm.comps.len();
        (self.piece_of, self.inner) = (vec![NONE; n], vec![Rt::HOME; n]);
        let mut done = vec![false; n];
        let inside = asm.inside.and_then(|i| asm.comp_index(i));
        // what is worked in stands still where it is in the world
        if let Some(i) = inside { (self.piece_of[i], self.inner[i], done[i]) = (0, Rt::from(&asm.world(asm.comps[i].id)), true); }
        let mut up = vec![];
        for i in 0..n {
            // from here to the top, or to something that is known; then back down
            let mut at = i;
            loop {
                if done[at] { break; }
                up.push(at);
                match asm.comps[at].holder.and_then(|h| asm.comp_index(h)) { Some(h) => at = h, None => break }
            }
            while let Some(c) = up.pop() {
                done[c] = true;
                let (comp, holder) = (&asm.comps[c], asm.comps[c].holder.and_then(|h| asm.comp_index(h)));
                let mut place = Rt::from(&comp.place);
                let piece = match holder {
                    None => if inside.is_some() { NONE } else if comp.ground { 0 } else { self.pieces.len() as u32 },
                    Some(h) if self.piece_of[h] == NONE => NONE,
                    Some(h) => {
                        let loose = asm.comps[h].flexible || inside == Some(h);
                        place = self.inner[h].of(&place);
                        if loose && !comp.ground { place = self.pieces[self.piece_of[h] as usize].was.of(&place); self.pieces.len() as u32 } else { self.piece_of[h] }
                    }
                };
                self.piece_of[c] = piece;
                if piece as usize == self.pieces.len() {
                    self.pieces.push(Piece { top: c as u32, body: NONE, rel: Rt::HOME, was: place, real: !comp.hollow });
                } else if piece != NONE {
                    self.inner[c] = place;
                    self.pieces[piece as usize].real |= !comp.hollow;
                }
            }
        }
    }

    /// The piece a connector is on, and the connector as seen from there.
    fn hold(&self, asm: &Assembly, c: &crate::model::Connector) -> (usize, Rt) {
        match asm.comp_index(c.on) { Some(i) => (self.piece_of[i] as usize, self.inner[i].of(&c.rt())), None => (0, c.rt()) }
    }

    /// Joins pieces that rigid joints hold together into bodies. A rigid joint too many becomes an edge from a body to itself.
    fn merge(&mut self, asm: &Assembly, joints: &[usize]) {
        let n = self.pieces.len();
        let mut next: Vec<Vec<(usize, usize, bool)>> = vec![vec![]; n];
        for &i in joints {
            let j = &asm.joints[i];
            let (a, b) = (self.hold(asm, &j.a).0, self.hold(asm, &j.b).0);
            (self.pieces[a].real, self.pieces[b].real) = (true, true);
            if j.kind == Kind::Rigid && a != b { next[a].push((i, b, true)); next[b].push((i, a, false)); }
        }
        let mut used = vec![false; asm.joints.len()];
        let mut todo = VecDeque::new();
        for p in 0..n {
            if self.pieces[p].body != NONE && p > 0 || !self.pieces[p].real { continue; }
            let body = self.bodies.len() as u32;
            self.bodies.push(p as u32);
            (self.pieces[p].body, self.pieces[p].rel) = (body, Rt::HOME);
            todo.push_back(p);
            while let Some(p) = todo.pop_front() {
                for &(i, q, ahead) in &next[p] {
                    if self.pieces[q].body != NONE { continue; }
                    let j = &asm.joints[i];
                    let (fa, fb) = (self.hold(asm, &j.a).1, self.hold(asm, &j.b).1);
                    let t = shifted(&fa, j.offset).of(&j.seat()).of(&fb.inverse());
                    self.pieces[q].rel = self.pieces[p].rel.of(&if ahead { t } else { t.inverse() });
                    self.pieces[q].body = body;
                    used[i] = true;
                    todo.push_back(q);
                }
            }
        }
        for &i in joints { if used[i] { self.edge_of[i] = NONE - 1; } }
    }

    /// Makes the edges, and finds out how large everything is.
    fn measure(&mut self, asm: &Assembly, joints: &[usize]) {
        let mut all = Aabb3::EMPTY;
        for p in self.pieces.iter().filter(|p| p.real && p.top != NONE) { all = all.include(p.was.t); }
        for &i in joints {
            if self.edge_of[i] == NONE - 1 { self.edge_of[i] = NONE; continue; }
            let j = &asm.joints[i];
            let ((a, fa), (b, fb)) = (self.hold(asm, &j.a), self.hold(asm, &j.b));
            let (a, b) = (&self.pieces[a], &self.pieces[b]);
            all = all.include(a.was.point(fa.t)).include(b.was.point(fb.t));
            self.edge_of[i] = self.edges.len() as u32;
            self.edges.push(Edge {
                joint: i as u32, a: a.body, b: b.body, kind: j.kind, dof: self.dofs.len() as u32, n: j.kind.free() as u32, ball: NONE,
                fa: shifted(&a.rel.of(&fa), j.offset), fb: j.seat().of(&b.rel.of(&fb).inverse()),
            });
            let e = self.edges.len() as u32 - 1;
            self.dofs.extend((0..j.kind.free()).map(|k| Dof { edge: e, k: k as u8, var: NONE, s: 1.0, o: 0.0 }));
        }
        if !all.is_empty() { let s = all.size(); self.size = s.x.max(s.y).max(s.z); }
        if !(self.size > 1e-6) { self.size = 1.0; }
    }

    /// Reads all numbers off the places as they stand, and takes the known and the linked ones out.
    fn number(&mut self, asm: &Assembly, only: Option<&[bool]>) {
        let n = self.dofs.len();
        let (mut q, mut known) = (vec![0.0; n], vec![None; n]);
        let (mut rel, mut turns) = (vec![Rt::HOME; self.edges.len()], vec![]);
        for (e, edge) in self.edges.iter().enumerate() {
            let j = &asm.joints[edge.joint as usize];
            let ((a, fa), (b, fb)) = (self.hold(asm, &j.a), self.hold(asm, &j.b));
            rel[e] = j.moved(&self.pieces[a].was.of(&fa).inverse().of(&self.pieces[b].was.of(&fb)));
            let now = j.kind.read(&rel[e], &j.inner());
            if matches!(j.kind, Kind::Screw { .. }) { let q = Kind::Turning.read(&rel[e], &j.inner())[0]; if (q - now[0]).abs() > 1.0 { turns.push((edge.dof as usize, q)); } }
            for (k, (v, (unit, _))) in j.values().iter().zip(j.kind.values()).enumerate() {
                let d = edge.dof as usize + k;
                q[d] = now[k];
                known[d] = v.drive.or(v.lo.filter(|lo| v.hi == Some(*lo))).map(|v| v / unit.factor());
            }
        }

        // links: the number that is driven hangs on the one that drives it, by a factor and a shift
        let mut up: Vec<(u32, f64, f64)> = vec![(NONE, 1.0, 0.0); n];
        let find = |up: &[(u32, f64, f64)], d: usize| {
            let (mut r, mut s, mut o) = (d, 1.0, 0.0);
            while up[r].0 != NONE { o += s * up[r].2; s *= up[r].1; r = up[r].0 as usize; }
            (r, s, o)
        };
        let mut told: Vec<(usize, u32)> = vec![];
        let mut bad: Vec<usize> = vec![];
        let same = |a: f64, b: f64| (a - b).abs() <= 1e-9 * (1.0 + a.abs());
        for (i, l) in asm.links.iter().enumerate().filter(|(i, l)| l.on && l.is_plain() && only.is_none_or(|o| o[asm.joints.len() + i])) {
            let at = |v: crate::model::Val| {
                let e = asm.joint_index(v.joint).map(|j| self.edge_of[j]).filter(|e| *e != NONE)?;
                Some((self.edges[e as usize].dof as usize + v.k as usize, self.edges[e as usize].kind.values()[v.k as usize].0.factor()))
            };
            let (Some((a, fa)), Some((b, fb))) = (at(l.from), at(l.to)) else { continue };
            let (r, c) = (l.ratio * fa / fb, l.offset / fb);
            let ((ra, sa, oa), (rb, sb, ob)) = (find(&up, a), find(&up, b));
            told.push((a, (asm.joints.len() + i) as u32));
            let rest = r * oa + c - ob;
            if ra == rb {
                let f = sb - r * sa;
                if f.abs() > 1e-9 * (sb.abs() + (r * sa).abs()) {
                    let v = rest / f;
                    if known[ra].is_some_and(|k| !same(k, v)) { bad.push(ra); }
                    known[ra] = Some(v);
                } else if !same(rest, 0.0) { bad.push(ra); }
                continue;
            }
            let (s, o) = (r * sa / sb, rest / sb);
            if let Some(k) = known[rb] {
                let v = (k - o) / s;
                if known[ra].is_some_and(|k| !same(k, v)) { bad.push(ra); }
                known[ra] = known[ra].or(Some(v));
            }
            up[rb] = (ra as u32, s, o);
        }

        // cams and sums of several numbers are held like loops are
        for (i, l) in asm.links.iter().enumerate().filter(|(i, l)| l.on && !l.is_plain() && only.is_none_or(|o| o[asm.joints.len() + i])) {
            let at = |v: crate::model::Val| {
                let e = asm.joint_index(v.joint).map(|j| self.edge_of[j]).filter(|e| *e != NONE)?;
                let u = self.edges[e as usize].kind.values()[v.k as usize].0;
                Some((self.edges[e as usize].dof + u32::from(v.k), u))
            };
            let Some((b, u)) = at(l.to) else { continue };
            let Some(mut terms) = l.with.iter().map(|(v, r)| at(*v).map(|(d, w)| (d, r * w.factor() / u.factor()))).collect::<Option<Vec<_>>>() else { continue };
            let Some((a, w)) = at(l.from) else { continue };
            let law = if let How::Cam(law) = &l.how { Some((a, law.clone(), u.factor())) } else { terms.push((a, l.ratio * w.factor() / u.factor())); None };
            terms.push((b, -1.0));
            self.rows.push(Row { link: (asm.joints.len() + i) as u32, terms, law, o: l.offset / u.factor(), turns: u == Unit::Degrees });
        }

        // a cam lifts its rod by what its law says, however close together the joints themselves are
        for r in self.rows.iter().filter(|r| !r.turns) {
            let (lo, hi) = r.law.as_ref().map_or((0.0, 0.0), |l| l.1.reach());
            self.size = self.size.max(lo.abs().max(hi.abs())).max(r.o.abs());
        }

        // what is still open, with its limits
        let mut var = vec![NONE; n];
        for d in 0..n {
            let (r, s, o) = find(&up, d);
            let (e, k) = (self.dofs[d].edge as usize, self.dofs[d].k as usize);
            let j = &asm.joints[self.edges[e].joint as usize];
            let (v, f) = (j.values()[k], j.kind.values()[k].0.factor());
            if let Some(y) = known[r] {
                (self.dofs[d].s, self.dofs[d].o) = (0.0, s * y + o);
                // what a link asks for has to be within the limits too
                let at = self.dofs[d].o * f;
                if v.lo.is_some_and(|lo| at < lo - 1e-7 * (1.0 + lo.abs())) || v.hi.is_some_and(|hi| at > hi + 1e-7 * (1.0 + hi.abs())) { bad.push(r); }
                continue;
            }
            if var[r] == NONE {
                var[r] = self.vars.len() as u32;
                self.vars.push(Var { lo: f64::NEG_INFINITY, hi: f64::INFINITY, unit: 0.0, lead: r as u32, dofs: vec![], group: NONE, ball: NONE });
                self.state.y.push(q[r]);
            }
            let x = &mut self.vars[var[r] as usize];
            x.dofs.push(d as u32);
            (self.dofs[d].var, self.dofs[d].s, self.dofs[d].o) = (var[r], s, o);
            let end = |l: Option<f64>| l.map(|l| (l / f - o) / s);
            let (lo, hi) = if s > 0.0 { (end(v.lo), end(v.hi)) } else { (end(v.hi), end(v.lo)) };
            x.lo = x.lo.max(lo.unwrap_or(f64::NEG_INFINITY));
            x.hi = x.hi.min(hi.unwrap_or(f64::INFINITY));
        }
        for x in &mut self.vars {
            if x.lo > x.hi {
                if x.lo - x.hi > 1e-7 * (1.0 + x.lo.abs()) { bad.push(x.lead as usize); }
                (x.lo, x.hi) = ((x.lo + x.hi) / 2.0, (x.lo + x.hi) / 2.0);
            }
        }
        // a ball that has no limits, links or typed angles keeps its rotation whole
        for (e, edge) in self.edges.iter_mut().enumerate().filter(|(_, e)| e.kind == Kind::Ball) {
            let d = edge.dof as usize;
            let free = |d: usize| self.dofs[d].var != NONE && { let v = &self.vars[self.dofs[d].var as usize]; v.dofs.len() == 1 && v.lo == f64::NEG_INFINITY && v.hi == f64::INFINITY };
            if !(d..d + 3).all(free) { continue; }
            edge.ball = self.state.balls.len() as u32;
            self.state.balls.push(rel[e].quat());
            for d in d..d + 3 { let v = self.dofs[d].var as usize; self.state.y[v] = 0.0; self.vars[v].ball = edge.ball; }
        }
        for (y, v) in self.state.y.iter_mut().zip(&self.vars) { *y = y.max(v.lo).min(v.hi); }
        for (d, q) in turns { let d = &self.dofs[d]; if d.var != NONE { self.turns.push((d.var, (q - d.o) / d.s)); } }

        if bad.is_empty() { return; }
        let roots: Vec<usize> = bad.iter().map(|&d| find(&up, d).0).collect();
        for d in 0..n { if roots.contains(&find(&up, d).0) { self.wrong.push(self.edges[self.dofs[d].edge as usize].joint); } }
        for (d, l) in told { if roots.contains(&find(&up, d).0) { self.wrong.push(l); } }
        self.wrong.sort_unstable();
        self.wrong.dedup();
    }

    /// Walks from the ground outwards, always the shortest way, then from the oldest part of what is not joined to it.
    fn grow(&mut self) {
        let n = self.bodies.len();
        let mut next: Vec<Vec<u32>> = vec![vec![]; n];
        for (i, e) in self.edges.iter().enumerate().filter(|(_, e)| e.a != e.b) { next[e.a as usize].push(i as u32); next[e.b as usize].push(i as u32); }
        (self.branch, self.root) = (vec![NONE; n], vec![NONE; n]);
        let mut todo = VecDeque::new();
        for r in 0..n as u32 {
            if self.root[r as usize] != NONE { continue; }
            self.root[r as usize] = r;
            todo.push_back(r);
            while let Some(p) = todo.pop_front() {
                for &i in &next[p as usize] {
                    let e = &self.edges[i as usize];
                    let ahead = e.a == p;
                    let b = if ahead { e.b } else { e.a };
                    if self.root[b as usize] != NONE { continue; }
                    (self.root[b as usize], self.branch[b as usize]) = (r, self.tree.len() as u32);
                    self.tree.push(Branch { body: b, from: p, edge: i, ahead });
                    todo.push_back(b);
                }
            }
        }
    }

    /// Finds a short loop for every edge that is not in the tree, and which loops have to do with each other.
    fn close(&mut self) {
        let n = self.bodies.len();
        let mut next: Vec<Vec<(u32, u32, bool)>> = vec![vec![]; n];
        let mut left: Vec<u32> = (0..self.edges.len() as u32).collect();
        let join = |next: &mut Vec<Vec<(u32, u32, bool)>>, i: u32, e: &Edge| { next[e.a as usize].push((e.b, i, true)); next[e.b as usize].push((e.a, i, false)); };
        for b in &self.tree { join(&mut next, b.edge, &self.edges[b.edge as usize]); left[b.edge as usize] = NONE; }
        left.retain(|e| *e != NONE);
        let (mut seen, mut stamp) = (vec![(0u32, NONE, 0u32, false); n], 0);
        let mut todo = VecDeque::new();
        // the way from `from` to `to`, no longer than `most` steps
        let mut way = |next: &Vec<Vec<(u32, u32, bool)>>, from: u32, to: u32, most: usize| -> Option<Vec<(u32, bool)>> {
            if from == to { return Some(vec![]); }
            stamp += 1;
            seen[to as usize] = (stamp, NONE, 0, false);
            todo.clear();
            todo.push_back((to, 0));
            // searched backwards, so that it can be read off forwards
            while let Some((p, far)) = todo.pop_front() {
                if far >= most { break; }
                for &(q, e, ahead) in &next[p as usize] {
                    if seen[q as usize].0 == stamp { continue; }
                    seen[q as usize] = (stamp, p, e, !ahead);
                    if q == from {
                        let (mut at, mut out) = (q, vec![]);
                        while at != to { let (_, p, e, ahead) = seen[at as usize]; out.push((e, ahead)); at = p; }
                        return Some(out);
                    }
                    todo.push_back((q, far + 1));
                }
            }
            None
        };
        let mut most = 0;
        let mut loops: Vec<(Vec<(u32, bool)>, u32)> = vec![];
        while !left.is_empty() {
            let had = left.len();
            left.retain(|&i| {
                let e = &self.edges[i as usize];
                let Some(back) = way(&next, e.b, e.a, most) else { return true };
                loops.push((std::iter::once((i, true)).chain(back).collect(), NONE));
                if e.a != e.b { join(&mut next, i, e); }
                false
            });
            if left.len() < had { continue; }
            // nothing that short: go on with the shortest there is
            let least = left.iter().filter_map(|&i| { let e = &self.edges[i as usize]; way(&next, e.b, e.a, usize::MAX) }).map(|w| w.len()).min();
            let Some(least) = least else { break };
            most = least;
        }

        // which numbers they share
        let mut up: Vec<u32> = (0..self.vars.len() as u32).collect();
        fn find(up: &mut [u32], mut v: u32) -> u32 { while up[v as usize] != v { up[v as usize] = up[up[v as usize] as usize]; v = up[v as usize]; } v }
        loops.extend((0..self.rows.len() as u32).map(|r| (vec![], r)));
        let its = |l: &(Vec<(u32, bool)>, u32)| -> Vec<u32> { l.0.iter().flat_map(|&(e, _)| { let e = &self.edges[e as usize]; e.dof..e.dof + e.n }).chain(self.rows.get(l.1 as usize).into_iter().flat_map(Row::dofs)).map(|d| self.dofs[d as usize].var).filter(|v| *v != NONE).collect() };
        for l in &loops { for w in its(l).windows(2) { let (a, b) = (find(&mut up, w[0]), find(&mut up, w[1])); up[a.max(b) as usize] = a.min(b); } }
        let mut group = vec![NONE; self.vars.len()];
        for l in loops {
            let mut g = NONE;
            if let Some(&v) = its(&l).first() {
                let r = find(&mut up, v) as usize;
                if group[r] == NONE { group[r] = self.groups.len() as u32; self.groups.push(Group::default()); }
                g = group[r];
                self.groups[g as usize].loops.push(self.loops.len() as u32);
            }
            let (at, wide) = if l.1 == NONE { self.extent(&l.0) } else { (Vec3::ZERO, self.size) };
            self.loops.push(Loop { steps: l.0, row: l.1, at, scale: wide, arm: 0.0, group: g });
        }
        for v in 0..self.vars.len() {
            let g = group[find(&mut up, v as u32) as usize];
            self.vars[v].group = g;
            if g != NONE { self.groups[g as usize].vars.push(v as u32); }
        }
        // each group is as large as its loops are, so a small thing in a large one is solved as well as the large one
        for g in &mut self.groups { g.size = g.loops.iter().map(|&l| self.loops[l as usize].scale).fold(0.0, f64::max); if !(g.size > 1e-9 * self.size) { g.size = self.size; } }
        for l in &mut self.loops {
            l.arm = if l.group == NONE { l.scale } else { self.groups[l.group as usize].size };
            // a small loop counts as much as a large one. One without any extent only says that two points are the same
            l.scale = if l.scale > 1e-9 * l.arm { l.arm / l.scale.max(1e-3 * l.arm) } else { 1.0 };
            if !(l.arm > 1e-9 * self.size) { (l.arm, l.scale) = (self.size, 1.0); }
        }
        self.weigh();
    }

    /// Says for each open number how many mm of motion one unit of it stands for, to weigh angles against ways.
    ///
    /// An angle counts with the size of its loops, because that far away things go with it. Something that only spins about itself, like
    /// a spindle or a pin, moves nothing and counts little: else a nut on a fine thread would seem hard to move. Of numbers that are
    /// linked the slow ones count, however fast a motor turns behind its gears.
    fn weigh(&mut self) {
        // what takes hold of each body: the joint, where, along which axis, whether it lets the body spin, and whether the axis counts
        let mut on: Vec<Vec<(u32, Vec3, Vec3, bool, bool)>> = vec![vec![]; self.bodies.len()];
        for (i, e) in self.edges.iter().enumerate() {
            let back = e.fb.inverse();
            let spins = |a: bool| match e.kind { Kind::Rigid | Kind::Sliding => false, Kind::Slot => !a, _ => true };
            on[e.a as usize].push((i as u32, e.fa.t, e.fa.z, spins(true), e.kind != Kind::Ball));
            on[e.b as usize].push((i as u32, back.t, back.z, spins(false), e.kind != Kind::Ball));
        }
        // how far from the axis of a joint a body is held by others
        let lever = |i: u32, body: u32, at: Vec3, axis: Vec3, arm: f64| on[body as usize].iter().filter(|h| h.0 != i).map(|&(_, p, z, spins, counts)| {
            let d = p - at;
            if !spins { arm } else { (d - axis * d.dot(axis)).norm() + if counts { z.cross(axis).norm() * arm } else { 0.0 } }
        }).fold(0.0, f64::max);
        let arms: Vec<f64> = self.dofs.iter().map(|d| {
            if d.var == NONE { return 1.0; }
            let (e, x) = (&self.edges[d.edge as usize], &self.vars[d.var as usize]);
            if e.kind.values()[d.k as usize].0 == Unit::Mm { return 1.0; }
            let arm = match x.group { NONE => self.size, g => self.groups[g as usize].size };
            // only those that turn about one axis can spin
            let about = matches!((e.kind, d.k), (Kind::Turning | Kind::Screw { .. }, 0) | (Kind::Cylinder, 1));
            if !about || e.a == e.b || (x.group == NONE && x.dofs.len() == 1) { return arm; }
            let back = e.fb.inverse();
            let (a, b) = (lever(d.edge, e.a, e.fa.t, e.fa.z, arm), lever(d.edge, e.b, back.t, back.z, arm));
            (4.0 * a.min(b)).clamp(0.02 * arm, arm)
        }).collect();
        for x in &mut self.vars {
            let its = |d: &u32| { let k = &self.dofs[*d as usize]; (k.s.abs(), arms[*d as usize], self.edges[k.edge as usize].kind.values()[k.k as usize].0) };
            let whole = match x.group { NONE => self.size, g => self.groups[g as usize].size };
            let sum: f64 = x.dofs.iter().map(|d| { let (s, arm, _) = its(d); (s * arm).powi(2) }).sum();
            let slow = if x.dofs.len() < 2 { 0.0 } else { x.dofs.iter().map(|d| { let (s, _, u) = its(d); s * if u == Unit::Mm { 1.0 } else { whole } }).fold(f64::INFINITY, f64::min) };
            x.unit = sum.sqrt().max(slow);
        }
    }
    /// Lets every angle count with the size of its loops, spindle or not. For counting what can move at all.
    pub fn plain(&mut self) {
        for x in &mut self.vars {
            let arm = match x.group { NONE => self.size, g => self.groups[g as usize].size };
            let sum: f64 = x.dofs.iter().map(|&d| { let d = &self.dofs[d as usize]; (d.s * match self.edges[d.edge as usize].kind.values()[d.k as usize].0 { crate::model::Unit::Mm => 1.0, crate::model::Unit::Degrees => arm }).powi(2) }).sum();
            x.unit = sum.sqrt();
        }
    }

    /// Where a loop leaves its first body, and the longest way from joint to joint inside one of its bodies.
    fn extent(&self, l: &[(u32, bool)]) -> (Vec3, f64) {
        // where a joint takes hold of the body it comes from, and of the one it leads to
        let holds = |&(e, ahead): &(u32, bool)| { let e = &self.edges[e as usize]; let (a, b) = (e.fa.t, e.fb.inverse().t); if ahead { (a, b) } else { (b, a) } };
        let (Some(first), Some(last)) = (l.first(), l.last()) else { return (Vec3::ZERO, 0.0) };
        let wide = l.windows(2).map(|w| (&w[0], &w[1])).chain([(last, first)]).map(|(p, q)| holds(p).1.dist(holds(q).0)).fold(0.0, f64::max);
        (holds(first).0, wide)
    }

    /// Where a body stood before solving, by its first piece.
    pub fn was(&self, body: u32) -> &Rt { &self.pieces[self.bodies[body as usize] as usize].was }
    /// The place of a component in its body, and that body. `None` for what takes no part.
    pub fn at(&self, comp: usize) -> Option<(u32, Rt)> {
        let p = self.pieces.get(*self.piece_of.get(comp)? as usize)?;
        (p.body != NONE).then(|| (p.body, p.rel.of(&self.inner[comp])))
    }
}

/// A connector moved along its z axis.
fn shifted(f: &Rt, by: f64) -> Rt { Rt { t: f.t + f.z * by, ..*f } }


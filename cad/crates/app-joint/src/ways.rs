//! What can still move, told in sentences, each with a small motion that shows it.

use crate::assembly::Assembly;
use crate::dense;
use crate::drag::Drag;
use crate::mech::{Mech, NONE};
use crate::model::{CompId, Kind, Unit, Val};
use crate::pose::{DEG, Place};
use crate::solve::Stand;
use crate::state::Free;
use crate::words::{and, with_unit};
use ecad_say::{Said, say};
use kern_math::Vec3;
use std::f64::consts::TAU;

/// One way in which something can still move, independent of all others.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// In a sentence: `The gripper can turn 40° further and 160° back.`
    pub say: Said,
    /// The numbers that show it. None if it is about something that hangs on nothing.
    pub vals: Vec<Val>,
    /// All components that move with it.
    pub comps: Vec<CompId>,
    /// For how many of [`State::free`](crate::State::free) it stands: a ball joint turns in three ways but is one entry.
    pub n: usize,
    /// How far each number swings down and up when it is shown, in degrees and mm. For something loose the shift and the turn.
    pub swing: Vec<(f64, f64)>,
    /// Numbers that lead other ways through the same loops. They stay meanwhile.
    still: Vec<Val>,
}

/// Up to this many ways of one set of loops are told one by one.
const LISTED: usize = 12;

/// What it can do, and how far that goes from where it stands: `turn 40° further and 160° back`. Also whether there is an `and` in it.
fn room(todo: &Said, unit: Unit, back: Option<f64>, on: Option<f64>) -> (Said, bool) {
    let tiny = 1e-6;
    let far = |v: f64| with_unit(v, unit);
    match (back, on) {
        (None, None) => (todo.clone(), false),
        (Some(b), Some(o)) if b < tiny && o < tiny => (say!("hardly {todo}"), false),
        (Some(b), Some(o)) if b < tiny => (say!("{todo} {} further", far(o)), false),
        (Some(b), Some(o)) if o < tiny => (say!("{todo} {} back", far(b)), false),
        (Some(b), Some(o)) => (say!("{todo} {} further and {} back", far(o), far(b)), true),
        (None, Some(o)) if o < tiny => (say!("{todo} back"), false),
        (None, Some(o)) => (say!("{todo} back, and {} further", far(o)), true),
        (Some(b), None) if b < tiny => (say!("{todo} further"), false),
        (Some(b), None) => (say!("{todo} further, and {} back", far(b)), true),
    }
}

impl Assembly {
    /// All ways in which things can still move, the sum of their [`Way::n`] being [`State::free`](crate::State::free).
    ///
    /// Joints that contradict others are left out as in [`Assembly::state`]. First comes what hangs on nothing, then what joints let
    /// move, in the order in which the joints were made.
    pub fn ways(&self) -> Vec<Way> {
        let (m, s, _) = self.settled();
        let f = Free::new(&m, &s);
        let mut out: Vec<(u32, Way)> = vec![];
        // the names of what a body is made of, the oldest first
        let of_body = |b: u32| -> Vec<CompId> { (0..self.comps.len()).filter(|&i| m.at(i).is_some_and(|a| a.0 == b) && !self.comps[i].hollow).map(|i| self.comps[i].id).collect() };
        for r in (1..m.bodies.len() as u32).filter(|&b| m.root[b as usize] == b) {
            let comps: Vec<CompId> = (0..m.bodies.len() as u32).filter(|&b| m.root[b as usize] == r).flat_map(of_body).collect();
            let Some(&first) = comps.first() else { continue };
            let who = self.who(first);
            let say = match comps.len() {
                1 => say!("{} is loose: it can move and turn every way.", who.large()),
                2 => say!("{} and {} are loose: together they can move and turn every way.", who.large(), self.who(comps[1])),
                n => say!("{} and the {} parts that hang on it are loose: together they can move and turn every way.", who.large(), n - 1),
            };
            out.push((0, Way { say, vals: vec![], comps, n: 6, swing: vec![(0.0, 0.08 * m.size.max(self.reach_of(&m, r))), (0.0, 20.0)], still: vec![] }));
        }
        // joints outside of loops: each number by itself, those of one joint in one entry
        let mut by_joint: Vec<(u32, Vec<u32>)> = vec![];
        for (v, x) in m.vars.iter().enumerate().filter(|(_, x)| x.group == NONE) {
            let e = m.dofs[x.lead as usize].edge;
            match by_joint.iter_mut().find(|b| b.0 == e) { Some(b) => b.1.push(v as u32), None => by_joint.push((e, vec![v as u32])) }
        }
        for (e, vars) in by_joint { out.push((self.joints[m.edges[e as usize].joint as usize].id.0, self.joint_way(&m, &s, e, &vars))); }
        for g in 0..m.groups.len() { self.loop_ways(&m, &f, g, &mut out); }
        out.sort_by_key(|w| w.0);
        out.into_iter().map(|w| w.1).collect()
    }
    /// How far a set of bodies reaches, by its connectors.
    fn reach_of(&self, m: &Mech, root: u32) -> f64 { m.pieces.iter().filter(|p| p.body != NONE && m.root[p.body as usize] == root).map(|p| p.was.t.dist(m.was(root).t)).fold(0.0, f64::max) }

    /// The component that a joint moves: the one on its far side, seen from the ground.
    fn mover(&self, m: &Mech, e: u32) -> CompId {
        let (edge, j) = (&m.edges[e as usize], &self.joints[m.edges[e as usize].joint as usize]);
        let ahead = m.branch.get(edge.b as usize).is_some_and(|b| *b != NONE && m.tree[*b as usize].edge == e) || edge.a == 0;
        let back = m.branch.get(edge.a as usize).is_some_and(|b| *b != NONE && m.tree[*b as usize].edge == e) || edge.b == 0;
        if back && !ahead { j.a.on } else { j.b.on }
    }
    /// All components that move when these numbers change, by the slopes.
    fn moved_by(&self, m: &Mech, s: &Stand, z: &[f64]) -> Vec<CompId> {
        let go = m.speeds(&s.look, &s.x, z);
        let most = go.iter().enumerate().map(|(b, t)| (t.w * m.size).norm().max(t.at(s.x[b].t).norm())).fold(0.0, f64::max);
        (0..self.comps.len()).filter(|&i| m.at(i).is_some_and(|(b, _)| { let t = &go[b as usize]; (t.w * m.size).norm().max(t.at(s.x[b as usize].t).norm()) > 1e-6 * most })).map(|i| self.comps[i].id).collect()
    }

    fn joint_way(&self, m: &Mech, s: &Stand, e: u32, vars: &[u32]) -> Way {
        let j = &self.joints[m.edges[e as usize].joint as usize];
        let (mut say, mut vals, mut swing, mut also) = (vec![], vec![], vec![], vec![]);
        let (mut z, mut free) = (vec![0.0; m.vars.len()], true);
        let whole = j.kind == Kind::Ball && vars.len() == 3 && vars.iter().all(|&v| m.vars[v as usize].lo == f64::NEG_INFINITY && m.vars[v as usize].hi == f64::INFINITY);
        for &v in vars {
            let x = &m.vars[v as usize];
            z[v as usize] = m.size;
            let d = &m.dofs[x.lead as usize];
            let (unit, name) = j.kind.values()[d.k as usize];
            let y = s.st.y[v as usize];
            // the room as its own number counts it
            let f = d.s.abs() * unit.factor();
            let (mut back, mut on) = ((y - x.lo) * f, (x.hi - y) * f);
            if d.s < 0.0 { std::mem::swap(&mut back, &mut on); }
            swing.push((small_swing(back, unit, m.size), small_swing(on, unit, m.size)));
            let todo = match (unit, j.kind) { (Unit::Mm, Kind::Flat) if vars.len() > 1 && name == "y" => say!("slide sideways"), (Unit::Mm, Kind::Sliding) => say!("move"), (Unit::Mm, _) => say!("slide"), (_, Kind::Ball) => tilts(d.k), _ => say!("turn", as "rotate") };
            let end = |v: f64| v.is_finite().then_some(v);
            free &= end(back).is_none() && end(on).is_none();
            say.push(room(&todo, unit, end(back), end(on)));
            vals.push(j.id.val(d.k));
            also.extend(x.dofs.iter().filter(|d| m.dofs[**d as usize].edge != e).map(|&d| self.mover(m, m.dofs[d as usize].edge)));
        }
        let who = self.mover(m, e);
        let todo = if whole { say!("turn every way") } else if j.kind == Kind::Flat && vars.len() == 3 && free { say!("slide every way and turn") }
            else if say.iter().any(|s| s.1) { say.into_iter().map(|s| s.0).reduce(|a, b| say!("{a}, and {b}")).unwrap_or_default() }
            else { and(&say.into_iter().map(|s| s.0).collect::<Vec<_>>()) };
        let mut text = say!("{} can {todo}", self.who(who));
        if let Kind::Screw { pitch } = j.kind && pitch != 0.0 { text = say!("{text}, and goes {} with each turn", with_unit(pitch.abs(), Unit::Mm)); }
        also.sort_unstable();
        also.dedup();
        also.retain(|c| *c != who);
        text = match also.len() { 0 => text, 1 => say!("{text}, and {} goes with it", self.who(also[0])), n => say!("{text}, and {n} other parts go with it") };
        Way { say: text.sentence(), vals, comps: self.moved_by(m, s, &z), n: vars.len(), swing, still: vec![] }
    }

    /// The ways of loops that hang together: as many leading numbers as it has ways, best those next to the ground.
    fn loop_ways(&self, m: &Mech, f: &Free, g: usize, out: &mut Vec<(u32, Way)>) {
        let dim = f.dims[g];
        if dim == 0 { return; }
        let vars = &m.groups[g].vars;
        let liking = |v: u32| {
            let d = &m.dofs[m.vars[v as usize].lead as usize];
            let (e, j) = (&m.edges[d.edge as usize], &self.joints[m.edges[d.edge as usize].joint as usize]);
            let near = if e.a == 0 || e.b == 0 { 4.0 } else { 1.0 };
            let kind = match j.kind { Kind::Ball if d.k < 2 => 0.1, Kind::Ball => 0.3, Kind::Turning | Kind::Sliding => 1.5, _ => 1.0 };
            let known = if j.values().iter().any(|v| v.lo.is_some() || v.hi.is_some() || v.rest.is_some()) { 2.0 } else { 1.0 };
            near * kind * known * if j.name.is_empty() { 1.0 } else { 2.0 }
        };
        // each number by how fast it goes in some motions that show everything
        let mut rows: Vec<(u32, Vec<f64>, f64)> = vars.iter().map(|&v| { let r: Vec<f64> = f.motions.iter().map(|z| z[v as usize]).collect(); let l = dense::norm(&r); (v, r, l) }).collect();
        // a free ball turns about three fixed axes in there, but its numbers are angles one after the other
        for e in m.edges.iter().filter(|e| e.ball != NONE) {
            let (sx, cx) = (self.joints[e.joint as usize].values()[0].now / DEG).sin_cos();
            let (sy, cy) = (self.joints[e.joint as usize].values()[1].now / DEG).sin_cos();
            let at = |k: u32| rows.iter().position(|r| r.0 == m.dofs[(e.dof + k) as usize].var);
            let (Some(x), Some(y), Some(z)) = (at(0), at(1), at(2)) else { continue };
            if cy.abs() < 0.05 { continue; }
            for i in 0..f.motions.len() {
                let w = Vec3::new(rows[x].1[i], rows[y].1[i], rows[z].1[i]);
                // the axes of the second and the third angle
                let (b, c) = (w.y * cx + w.z * sx, (w.z * cx - w.y * sx) / cy);
                (rows[x].1[i], rows[y].1[i], rows[z].1[i]) = (w.x - c * sy, b, c);
            }
            for k in [x, y, z] { rows[k].2 = dense::norm(&rows[k].1); }
        }
        let most = rows.iter().map(|r| r.2).fold(0.0, f64::max);
        let mut leads: Vec<u32> = vec![];
        // so many that a list of them still helps, and of more the first few
        let listed = if dim <= LISTED { dim } else { LISTED - 4 };
        while leads.len() < dim.min(LISTED) {
            // it has to move well by itself, and the older joint wins between two alike
            let Some(best) = rows.iter().enumerate().filter(|(_, r)| dense::norm(&r.1) > 1e-3 * most).max_by(|(i, a), (j, b)| {
                let w = |r: &(u32, Vec<f64>, f64)| liking(r.0) * (dense::norm(&r.1) / most).min(0.2);
                w(a).total_cmp(&w(b)).then(j.cmp(i))
            }).map(|r| r.0) else { break };
            let (v, r, _) = rows.swap_remove(best);
            let l = dense::norm(&r);
            for o in &mut rows { let d = dense::dot(&o.1, &r) / (l * l); for (o, r) in o.1.iter_mut().zip(&r) { *o -= d * r; } }
            leads.push(v);
            rows.sort_by_key(|r| r.0);
        }
        let comps = {
            // what moves at all when these loops move
            let mut all: Vec<CompId> = f.motions.iter().take(2).flat_map(|z| { let mut only = vec![0.0; m.vars.len()]; for &v in vars { only[v as usize] = z[v as usize]; } self.moved_by(&f.m, &f.s, &only) }).collect();
            all.sort_unstable();
            all.dedup();
            all
        };
        let name = |v: u32| { let d = &m.dofs[m.vars[v as usize].lead as usize]; (self.joints[m.edges[d.edge as usize].joint as usize].id.val(d.k), d.edge) };
        let all: Vec<Val> = leads.iter().map(|&v| name(v).0).collect();
        // how far one of them can really go while the others stay
        let free = |val: Val, still: &[Val]| -> (Unit, Option<f64>, Option<f64>) {
            let (unit, now) = self.joint(val.joint).map_or((Unit::Mm, 0.0), |j| (j.kind.values()[val.k as usize].0, j.values()[val.k as usize].now));
            let r = (vars.len() <= 40).then(|| self.with_still(still).range(val).ok()).flatten();
            let own = self.value(val).copied().unwrap_or_default();
            let (lo, hi) = r.map_or((own.lo, own.hi), |r| (r.lo, r.hi));
            (unit, lo.map(|l| (now - l).max(0.0)), hi.map(|h| (h - now).max(0.0)))
        };
        let far = |v: Option<f64>, unit| small_swing(v.unwrap_or(f64::INFINITY), unit, m.groups[g].size);
        for &v in leads.iter().take(listed) {
            let (val, e) = name(v);
            let still: Vec<Val> = all.iter().copied().filter(|a| *a != val).collect();
            let Some(j) = self.joint(val.joint) else { continue };
            let (unit, back, on) = free(val, &still);
            let todo = match (unit, j.kind) { (Unit::Mm, Kind::Sliding) => say!("move"), (Unit::Mm, _) => say!("slide"), (_, Kind::Ball) => tilts(val.k), _ => say!("turn", as "rotate") };
            let say = say!("{} can {}, and the rest follows.", self.who(self.mover(m, e)).large(), room(&todo, unit, back, on).0);
            out.push((val.joint.0, Way { say, vals: vec![val], comps: comps.clone(), n: 1, swing: vec![(far(back, unit), far(on, unit))], still }));
        }
        if dim > listed {
            // the others in one entry, which shows some of them
            let (still, vals) = (all[..listed.min(all.len())].to_vec(), all[listed.min(all.len())..].to_vec());
            let swing = vals.iter().map(|&v| { let (unit, back, on) = free(v, &still); (far(back, unit), far(on, unit)) }).collect();
            let last = all.iter().map(|v| v.joint.0).max().unwrap_or(0);
            out.push((last, Way { say: say!("The same parts can still move in {} more ways.", dim - listed), vals, comps, n: dim - listed, swing, still }));
        }
    }
    /// A copy in which some numbers are held where they stand.
    fn with_still(&self, still: &[Val]) -> Self {
        let mut a = self.clone();
        for v in still { if let Some(x) = a.joint_index(v.joint).and_then(|i| a.joints[i].values.get_mut(v.k as usize)) { x.drive.get_or_insert(x.now); } }
        a
    }
}

/// What a ball does with each of its three numbers.
fn tilts(k: u8) -> Said { match k { 0 => say!("tilt"), 1 => say!("tilt sideways"), _ => say!("twist", as "what it can do") } }

/// How far to swing when there is that much room.
fn small_swing(room: f64, unit: Unit, size: f64) -> f64 { room.max(0.0).min(match unit { Unit::Degrees => 15.0, Unit::Mm => 0.08 * size }) }

/// Shows a [`Way`] on a copy of the assembly: a small motion there and back.
#[derive(Clone, Debug)]
pub struct Follow {
    asm: Assembly,
    way: Way,
    from: Vec<f64>,
    drags: Vec<Drag>,
    places: Vec<Place>,
}

impl Follow {
    pub fn new(asm: &Assembly, way: &Way) -> Self {
        let mut a = asm.with_still(&way.still);
        a.solve();
        let from = way.vals.iter().map(|v| a.value(*v).map_or(0.0, |v| v.now)).collect();
        Self { from, drags: way.vals.iter().map(|v| Drag::value(*v)).collect(), places: way.comps.iter().map(|c| a.world(*c)).collect(), asm: a, way: way.clone() }
    }
    /// The assembly at the time `t`: from 0 to 1 it goes there and back once, one kind of motion after the other. It starts and ends softly
    /// where everything is now.
    pub fn at(&mut self, t: f64) -> &Assembly {
        let t = if t.is_finite() { t.rem_euclid(1.0) } else { 0.0 };
        if self.way.vals.is_empty() { self.shift(t); return &self.asm; }
        let n = self.way.vals.len();
        for (k, ((v, from), d)) in self.way.vals.iter().zip(&self.from).zip(&mut self.drags).enumerate() {
            let u = t * n as f64 - k as f64;
            let (lo, hi) = self.way.swing.get(k).copied().unwrap_or_default();
            let to = from + if (0.0..1.0).contains(&u) { swing(u, lo, hi) } else { 0.0 };
            if self.asm.value(*v).is_some_and(|v| v.now != to) { d.step(&mut self.asm, to); }
        }
        &self.asm
    }
    /// Something loose goes a little along each axis and then turns about each.
    fn shift(&mut self, t: f64) {
        let (k, u) = ((t * 6.0) as usize, (t * 6.0).fract());
        let axis = [Vec3::X, Vec3::Y, Vec3::Z][k % 3];
        let (far, turn) = (self.way.swing.first().map_or(0.0, |s| s.1), self.way.swing.get(1).map_or(0.0, |s| s.1));
        let middle = self.places.iter().fold(Vec3::ZERO, |a, p| a + p.at) / self.places.len().max(1) as f64;
        let by = if k < 3 { Place { at: axis * swing(u, far, far), ..Place::HOME } } else { Place::turned(middle, axis, swing(u, turn, turn)).unwrap_or(Place::HOME) };
        for (c, p) in self.way.comps.iter().zip(&self.places) {
            let Some(i) = self.asm.comp_index(*c) else { continue };
            // what sits in something else that moves too goes with it
            let mut up = self.asm.comps[i].holder;
            let mut rides = false;
            while let Some(h) = up { rides |= self.way.comps.contains(&h); up = self.asm.component(h).and_then(|h| h.holder); }
            if !rides { let world = p.then(&by); self.asm.comps[i].place = self.asm.into_holder(self.asm.comps[i].holder, &world); }
        }
        self.asm.touch();
    }
}

/// There and back in the time from 0 to 1, up to `hi` one way and `lo` the other, at rest at both ends and never with a jerk.
fn swing(u: f64, lo: f64, hi: f64) -> f64 {
    let one = |u: f64| { let s = (u * TAU / 2.0).sin(); s * s };
    if hi <= 1e-9 * lo { -lo * one(u) } else if lo <= 1e-9 * hi { hi * one(u) } else if u < 0.5 { hi * one(2.0 * u) } else { -lo * one(2.0 * u - 1.0) }
}

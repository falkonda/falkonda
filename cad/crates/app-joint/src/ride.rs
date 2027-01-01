//! An assembly whose numbers somebody else turns many times a second, such as motors in a simulation: where everything is, and how fast
//! it goes along, without working anything out twice.

use ecad_say::say;
use crate::assembly::Assembly;
use crate::lead::Lead;
use crate::mech::{Mech, NONE};
use crate::model::{CompId, NO_VALUE, Unit, Val};
use crate::net::Net;
use crate::pose::{Place, Rt, Twist};
use crate::solve::Stand;
use crate::state::Free;
use crate::words::{Refusal, and, say};
use kern_math::Vec3;

/// How a body goes at one moment, seen from the world.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Swing {
    /// The axis it turns about, as long as the radians per second.
    pub turn: Vec3,
    /// How fast the point of it goes that is at the origin of the world, in mm per second.
    pub slide: Vec3,
}
impl Swing {
    /// How fast a point of the body goes, in mm per second.
    pub fn at(&self, p: Vec3) -> Vec3 { self.turn.cross(p) + self.slide }
}

/// One number that is led.
#[derive(Clone, Copy, Debug)]
struct Led { val: Val, var: u32, s: f64, o: f64, f: f64 }

/// An assembly in motion. [`Assembly::ride`] makes one.
pub struct Ride {
    m: Mech,
    s: Stand,
    lead: Lead,
    led: Vec<Led>,
    /// The first so many were asked for.
    asked: usize,
    nets: Vec<Net>,
    still: Vec<Val>,
}

impl Assembly {
    /// Makes ready to lead these numbers. What else can still move is led as well, so that nothing goes by chance: [`Ride::vals`] has
    /// those behind the ones asked for. A number that is held stays where it is, unless it is one of them.
    pub fn ride(&self, vals: &[Val]) -> Result<Ride, Refusal> {
        let mut a = self.clone();
        for v in vals {
            let Some(i) = a.joint_index(v.joint) else { return Err(say(crate::model::JOINT_GONE)) };
            if v.k as usize >= a.joints[i].kind.free() { return Err(say(NO_VALUE)); }
            if let Some(why) = a.asleep(v.joint) { return Err(why); }
            a.joints[i].values[v.k as usize].drive = None;
        }
        let (m, mut s, clash) = a.settled();
        if let Some(why) = clash { return Err(why); }
        let find = |v: Val| m.dof(&a, v).map(|(d, f)| Led { val: v, var: d.var, s: d.s, o: d.o, f });
        let mut led: Vec<Led> = vec![];
        let free = Free::new(&m, &s);
        // which numbers of one group say something of their own: what is left of each once the chosen ones are taken away
        let column = |v: u32| free.motions.iter().map(|z| z[v as usize]).collect::<Vec<f64>>();
        let mut base: Vec<(u32, Vec<f64>)> = vec![];
        let left = |base: &[(u32, Vec<f64>)], v: u32| {
            let g = m.vars[v as usize].group;
            let mut c = column(v);
            let all = crate::dense::norm(&c);
            for _ in 0..2 { for (_, b) in base.iter().filter(|b| b.0 == g) { let d = crate::dense::dot(&c, b); for (c, b) in c.iter_mut().zip(b) { *c -= d * b; } } }
            let n = crate::dense::norm(&c);
            (n, all, c.into_iter().map(|c| c / n).collect::<Vec<f64>>())
        };
        for &v in vals {
            let l = find(v).filter(|l| l.var != NONE);
            let name = || a.joint_name(v.joint).large();
            let Some(l) = l else { return Err(Refusal { joints: vec![v.joint], ..say(say!("{} cannot move: other numbers that are held decide where it stands.", name())) }) };
            let g = m.vars[l.var as usize].group;
            if g == NONE {
                if let Some(o) = led.iter().find(|o| o.var == l.var) { return Err(twice(&a, o.val, v)); }
            } else {
                let (n, all, c) = left(&base, l.var);
                if !(all > 1e-9 * m.size) { return Err(Refusal { joints: vec![v.joint], ..say(say!("{} cannot move, because the joints hold it.", name())) }); }
                if !(n > 1e-6 * all) {
                    let with = led.iter().rev().find(|o| m.vars[o.var as usize].group == g).map_or(v, |o| o.val);
                    return Err(twice(&a, with, v));
                }
                base.push((g, c));
            }
            led.push(l);
        }
        let asked = led.len();
        // the rest: whatever says most first, so that small numbers do not lead large ones
        let mut still = vec![];
        let vals_of = |v: u32| { let x = &m.vars[v as usize]; let d = &m.dofs[x.lead as usize]; a.joints[m.edges[d.edge as usize].joint as usize].id.val(d.k) };
        for v in 0..m.vars.len() as u32 {
            let x = &m.vars[v as usize];
            if x.ball != NONE { still.push(vals_of(v)); continue; }
            if x.group == NONE && !led.iter().any(|l| l.var == v) { led.extend(find(vals_of(v))); }
        }
        for (g, group) in m.groups.iter().enumerate() {
            let g = g as u32;
            let mut have = base.iter().filter(|b| b.0 == g).count();
            while have < free.dims[g as usize] {
                let lift = |v: u32| m.rows.iter().any(|r| r.law.is_some() && r.terms.iter().any(|t| m.dofs[t.0 as usize].var == v));
                // what a cam lifts stands still for a part of its turn, so it leads only where nothing else can
                let best = group.vars.iter().filter(|v| m.vars[**v as usize].ball == NONE).map(|&v| (left(&base, v), v)).max_by(|a, b| { let w = |q: &((f64, f64, Vec<f64>), u32)| if lift(q.1) { 1e-3 * q.0.0 } else { q.0.0 }; w(a).total_cmp(&w(b)) });
                let Some(((n, all, c), v)) = best else { break };
                if !(n > 1e-4 * all.max(1e-9 * m.size)) { break; }
                base.push((g, c));
                led.extend(find(vals_of(v)));
                have += 1;
            }
        }
        still.sort_unstable_by_key(|v: &Val| (v.joint, v.k));
        let all: Vec<Val> = led.iter().map(|l| l.val).collect();
        let lead = Lead::new(&a, &m, &all)?;
        s.x = m.stand(&s.look);
        let nets = (0..m.groups.len() as u32).map(|g| Net::new(&m, &[g], &[])).collect();
        Ok(Ride { m, s, lead, led, asked, nets, still })
    }
}
fn twice(a: &Assembly, one: Val, two: Val) -> Refusal {
    Refusal { joints: vec![one.joint, two.joint], ..say(say!("{} move together, so only one of them can be turned.", and(&[a.joint_name(one.joint), a.joint_name(two.joint)]).large())) }
}

impl Ride {
    /// The numbers that are led: first those that were asked for, then what else can move.
    pub fn vals(&self) -> impl ExactSizeIterator<Item = Val> + '_ { self.led.iter().map(|l| l.val) }
    /// How many of them were asked for.
    pub fn asked(&self) -> usize { self.asked }
    /// Joints that turn every way, like a ball in its socket. Nothing leads them: they follow, or stay as they are.
    pub fn balls(&self) -> &[Val] { &self.still }

    /// Whether the number counts degrees or mm.
    pub fn unit(&self, i: usize) -> Unit { if self.led[i].f == 1.0 { Unit::Mm } else { Unit::Degrees } }
    /// Where each number stands, in degrees or mm.
    pub fn now(&self) -> Vec<f64> { self.led.iter().map(|l| (l.s * self.s.st.y[l.var as usize] + l.o) * l.f).collect() }
    /// Where any number of any joint stands, led or not. `a` is the assembly that it was made from.
    pub fn read(&self, a: &Assembly, v: Val) -> Option<f64> {
        let e = *self.m.edge_of.get(a.joint_index(v.joint)?)?;
        let edge = self.m.edges.get(e as usize)?;
        let (unit, _) = edge.kind.values().get(v.k as usize)?;
        let mut q = self.m.numbers(&self.s.st, e);
        if let Some(b) = self.s.st.balls.get(edge.ball as usize) { q = edge.kind.read(&Rt::from_quat(*b, Vec3::ZERO), &a.joints[edge.joint as usize].inner()); }
        Some(q[v.k as usize] * unit.factor())
    }
    /// The limits of each number, those that come by links included. What other joints in a loop allow shows only in [`Ride::take`].
    pub fn ends(&self) -> Vec<(f64, f64)> {
        self.led.iter().map(|l| {
            let x = &self.m.vars[l.var as usize];
            let (a, b) = ((l.s * x.lo + l.o) * l.f, (l.s * x.hi + l.o) * l.f);
            (a.min(b), a.max(b))
        }).collect()
    }
    /// Brings the numbers to these values, and everything goes along. `false` if the joints do not let them get there; then everything is
    /// as far as it got.
    pub fn take(&mut self, to: &[f64]) -> bool { to.iter().all(|t| t.is_finite()) && to.len() == self.led.len() && self.lead.take(&self.m, &mut self.s, to) }

    /// How fast every body goes when the numbers change by so much per second.
    pub fn swings(&mut self, rates: &[f64]) -> Vec<Swing> {
        let mut z = vec![0.0; self.m.vars.len()];
        for (l, r) in self.led.iter().zip(rates) { z[l.var as usize] = r / (l.s * l.f) * self.m.vars[l.var as usize].unit; }
        for net in &mut self.nets {
            let held: Vec<bool> = net.vars.iter().map(|v| self.led.iter().any(|l| l.var == *v)).collect();
            let mut s: Vec<f64> = net.vars.iter().map(|v| z[*v as usize]).collect();
            if s.iter().all(|s| *s == 0.0) { continue; }
            net.slope(&self.m, &self.s.look);
            net.step(&vec![0.0; s.len()], &held, &vec![[0.0; 6]; net.loops.len()], None, 0.0, &mut s);
            for (v, s) in net.vars.iter().zip(s) { z[*v as usize] = s; }
        }
        self.m.speeds(&self.s.look, &self.s.x, &z).iter().map(|t: &Twist| Swing { turn: t.w, slide: t.m }).collect()
    }
    /// The body a component belongs to, by its place in what [`Ride::swings`] gives. `None` for what takes no part. Body 0 is the ground.
    pub fn body(&self, a: &Assembly, c: CompId) -> Option<usize> { self.m.at(a.comp_index(c)?).map(|b| b.0 as usize) }
    /// Where a component is in the world.
    pub fn place(&self, a: &Assembly, c: CompId) -> Option<Place> { let (b, rel) = self.m.at(a.comp_index(c)?)?; Some(Place::from(&self.s.x[b as usize].of(&rel))) }
    /// Where a body is in the world, against which [`Ride::inside`] tells places.
    pub fn stands(&self, body: usize) -> Place { Place::from(&self.s.x[body]) }
    /// Where a component is in its body.
    pub fn inside(&self, a: &Assembly, c: CompId) -> Option<Place> { self.m.at(a.comp_index(c)?).map(|b| Place::from(&b.1)) }

    /// The body that all of its set hangs on. That is 0, the ground, for whatever is joined to it in some way.
    pub fn root(&self, body: usize) -> usize { self.m.root[body] as usize }
    /// How many bodies there are, the ground included.
    pub fn bodies(&self) -> usize { self.m.bodies.len() }
    /// Puts sets that hang on nothing somewhere else, each by its root. All that hangs on them goes along.
    pub fn put(&mut self, to: impl IntoIterator<Item = (usize, Place)>) {
        for (root, p) in to { if root > 0 && self.m.root[root] as usize == root { let i = self.m.bodies[root] as usize; self.m.pieces[i].was = Rt::from(&p); } }
        self.s.x = self.m.stand(&self.s.look);
    }
    /// Bodies that belong to each other: a joint is between them, or a link such as gears or a belt.
    pub fn tied(&self) -> Vec<[usize; 2]> {
        let ends = |d: u32| { let e = &self.m.edges[self.m.dofs[d as usize].edge as usize]; [e.a as usize, e.b as usize] };
        let mut out: Vec<[usize; 2]> = self.m.edges.iter().map(|e| [e.a as usize, e.b as usize]).collect();
        let mut meet = |d: u32, e: u32| for a in ends(d) { for b in ends(e) { if a != 0 && b != 0 { out.push([a, b]); } } };
        for x in &self.m.vars { for (i, &d) in x.dofs.iter().enumerate() { for &e in &x.dofs[..i] { meet(d, e); } } }
        // a cam and its follower
        for r in &self.m.rows { let l: Vec<u32> = r.dofs().collect(); for (i, &d) in l.iter().enumerate() { for &e in &l[..i] { meet(d, e); } } }
        for t in &mut out { t.sort_unstable(); }
        out.sort_unstable();
        out.dedup();
        out.retain(|[a, b]| a != b);
        out
    }

    /// Writes down in the assembly it was made from where everything is.
    pub fn show(&mut self, a: &mut Assembly) { a.write(&self.m, &mut self.s); }
}

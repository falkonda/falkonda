//! Dragging: from pressing the button to letting it go.

use crate::assembly::Assembly;
use crate::mech::{Mech, NONE};
use crate::model::{CompId, FAR, Unit, Val};
use crate::net::Net;
use crate::pose::Rt;
use crate::pull::{Pull, Wish};
use crate::solve::Stand;
use kern_math::{Point3, Vec3};

/// Where something is pulled to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// To this point of the world.
    Point(Point3),
    /// To anywhere on this line: what is under the mouse on the screen. The line goes from the eye through the mouse.
    Line { from: Point3, along: Vec3 },
    /// A number to this value, in degrees or mm.
    Value(f64),
}
impl From<Point3> for Target { fn from(p: Point3) -> Self { Self::Point(p) } }
impl From<f64> for Target { fn from(v: f64) -> Self { Self::Value(v) } }

/// What one step of a drag came to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dragged {
    /// All joints hold. If not nothing has moved, because the joints did not hold before either.
    pub ok: bool,
    /// How far the grip is from the target: in mm, or for a number in what it counts. Far away means that the joints do not let it go further.
    pub off: f64,
    /// How far the connector or component that moved most has moved in this step, in mm.
    pub moved: f64,
    /// Where the grip is now.
    pub at: Point3,
    /// The numbers that stand at a limit and hold it back.
    pub stops: Vec<Val>,
    /// It came to rest. Otherwise the target was too far for one step, and another one with the same target brings it nearer.
    pub rest: bool,
}

/// Pulls a component at one of its points, or a number of a joint.
///
/// It lives from pressing the button to letting it go. It looks for the place nearest to where the parts were in the beginning, not to
/// where they were a moment ago. So nothing creeps, and pulled back to where it was taken everything is as before, unless it was pulled
/// past a place from which it can go on in two ways. Numbers that are driven stay as they are, limits are never passed, and what is on
/// no way from the ground to the grip rides along or stays.
///
/// Where nothing stands on the ground the oldest component stays and the others move on their joints. Pulled itself, it takes all with
/// it. [`Drag::whole`] and [`Drag::hold`] change that.
#[derive(Clone, Debug)]
pub struct Drag {
    what: What,
    hold: Vec<CompId>,
    whole: bool,
    work: Option<Box<Work>>,
}

#[derive(Clone, Copy, Debug)]
enum What {
    /// A component, and where it was taken: first in the world, then as seen from itself.
    Comp { id: CompId, at: Point3, local: Option<Point3> },
    Value(Val),
}

/// The assembly made ready, as long as nobody else changes it.
#[derive(Clone, Debug)]
struct Work { rev: u64, m: Mech, s: Stand, way: Way, last: Option<Target> }

#[derive(Clone, Debug)]
enum Way {
    /// Nothing can move. `true` if that is because the joints do not hold.
    None(bool),
    /// All that hangs together with the grip shifts as one.
    Shift { root: u32, body: u32, at: Vec3 },
    /// The grip on a body, pulled through joints.
    Pull { pull: Box<Pull>, body: u32, at: Vec3 },
    /// A number of a joint, and whether it is held there afterwards.
    Num { pull: Option<Box<Pull>>, went: Vec<f64>, var: u32, s: f64, o: f64, f: f64, driven: bool },
}

impl Drag {
    /// Takes hold of a component at a point of the world.
    pub fn new(comp: CompId, at: Point3) -> Self { Self::of(What::Comp { id: comp, at, local: None }) }
    /// Takes hold of a number of a joint, like a slider on the screen does. If the number was driven it is driven to the new value.
    pub fn value(v: impl Into<Val>) -> Self { Self::of(What::Value(v.into())) }
    fn of(what: What) -> Self { Self { what, hold: vec![], whole: false, work: None } }
    /// Keeps this component where it is as long as the drag lasts.
    pub fn hold(mut self, comp: CompId) -> Self { self.hold.push(comp); self }
    /// Moves all that hangs together as one piece, if nothing of it stands on the ground.
    pub fn whole(mut self) -> Self { self.whole = true; self }

    /// Pulls towards the target from where everything is now.
    pub fn step(&mut self, asm: &mut Assembly, to: impl Into<Target>) -> Dragged {
        let to = to.into();
        let fits = matches!((&self.what, &to), (What::Comp { .. }, Target::Point(_) | Target::Line { .. }) | (What::Value(_), Target::Value(_)));
        let Some(to) = usable(to).filter(|_| fits) else { return Dragged { at: self.grip(asm), rest: true, ..Dragged::default() } };
        let mut w = match self.work.take() { Some(w) if w.rev == asm.rev => w, _ => Box::new(self.prepare(asm)) };
        let mut out = w.pull(asm, to);
        if let Way::None(_) = w.way {
            out.at = self.grip(asm);
            out.off = match (to, self.what) { (Target::Value(to), What::Value(v)) => asm.value(v).map_or(0.0, |v| (v.now - to).abs()), _ => out.at.dist(nearest(to, out.at)) };
        }
        if let (What::Value(v), Way::Num { driven: true, .. }) = (self.what, &w.way) && out.moved > 0.0 && let (Some(now), Some(i)) = (asm.value(v).map(|v| v.now), asm.joint_index(v.joint)) {
            asm.joints[i].values[v.k as usize].drive = Some(now);
        }
        w.rev = asm.rev;
        self.work = Some(w);
        out
    }
    /// Takes a number as many steps as it needs to come to rest.
    pub(crate) fn rest(&mut self, asm: &mut Assembly, to: f64) -> Dragged {
        let mut out = self.step(asm, to);
        for _ in 0..40 {
            if out.rest || !out.ok { break; }
            let moved = out.moved;
            out = self.step(asm, to);
            out.moved = out.moved.max(moved);
        }
        out
    }
    /// Where it holds on now.
    fn grip(&self, asm: &Assembly) -> Point3 {
        match self.what {
            What::Comp { id, at, local } => local.map_or(at, |l| asm.world(id).point(l)),
            What::Value(v) => asm.joint(v.joint).and_then(|j| asm.connector_frame(&j.b)).map_or(Vec3::ZERO, |f| f.origin()),
        }
    }

    fn prepare(&mut self, asm: &Assembly) -> Work {
        // on a copy some are held, and a driven number is let go
        let mut copy = asm.clone();
        for &h in &self.hold {
            let mut up = copy.comp_index(h);
            while let Some(i) = up { copy.comps[i].ground = true; up = copy.comps[i].holder.and_then(|h| copy.comp_index(h)); }
        }
        let mut driven = false;
        if let What::Value(v) = self.what && let Some(v) = copy.joint_index(v.joint).and_then(|i| copy.joints[i].values.get_mut(v.k as usize)) { driven = v.drive.take().is_some(); }
        let m = Mech::new(&copy, None);
        let mut s = Stand::new(&m);
        let ok = s.close(&m, 24) && m.wrong.is_empty();
        let mut way = self.way(asm, &m, &s, driven);
        if !ok {
            // joints that contradict each other are only in the way of what they hold
            s.leave(&m);
            let wrong = |e: &u32| m.wrong.binary_search(&m.edges[*e as usize].joint).is_ok();
            let bad = match &way {
                Way::None(_) | Way::Shift { .. } => false,
                Way::Pull { pull, body, .. } => pull.net.is_bad(&m, &s.open) || pull.net.edges.iter().any(wrong) || m.steps_to(*body).iter().any(|(e, _)| wrong(e)),
                Way::Num { pull, var, .. } => pull.as_ref().is_some_and(|p| p.net.is_bad(&m, &s.open) || p.net.edges.iter().any(wrong)) || m.vars[*var as usize].dofs.iter().any(|d| wrong(&m.dofs[*d as usize].edge)),
            };
            if bad { way = Way::None(true); }
        }
        Work { rev: asm.rev, m, s, way, last: None }
    }
    fn way(&mut self, asm: &Assembly, m: &Mech, s: &Stand, driven: bool) -> Way {
        match &mut self.what {
            What::Comp { id, at, local } => {
                let Some(c) = asm.comp_index(*id) else { return Way::None(false) };
                let local = *local.get_or_insert_with(|| Rt::from(&asm.world(*id)).local(*at));
                let Some((body, rel)) = m.at(c) else { return Way::None(false) };
                let (at, root) = (rel.point(local), m.root[body as usize]);
                if body == 0 || !near(local) { return Way::None(false); }
                let shift = Way::Shift { root, body, at };
                if body == root || (self.whole && root != 0) { return shift; }
                let vars: Vec<u32> = m.chain(m.steps_to(body), |_| true).cols;
                if vars.is_empty() { return if root == 0 { Way::None(false) } else { shift }; }
                Way::Pull { pull: Box::new(Pull::new(m, around(m, &vars), s.st.clone(), vec![Wish::Point { body, at, to: s.x[body as usize].point(at) }])), body, at }
            }
            What::Value(v) => {
                let Some((d, f)) = m.dof(asm, *v) else { return Way::None(false) };
                if d.var == NONE { return Way::None(false); }
                let pull = (m.vars[d.var as usize].group != NONE).then(|| Box::new(Pull::new(m, around(m, &[d.var]), s.st.clone(), vec![Wish::Num { var: d.var, to: s.st.y[d.var as usize] }])));
                Way::Num { went: pull.as_ref().map_or(vec![], |p| p.net.went(asm, m)), pull, var: d.var, s: d.s, o: d.o, f, driven }
            }
        }
    }
}

/// These numbers, and all that have to change with them.
pub fn around(m: &Mech, vars: &[u32]) -> Net {
    let mut groups: Vec<u32> = vars.iter().map(|&v| m.vars[v as usize].group).filter(|g| *g != NONE).collect();
    groups.sort_unstable();
    groups.dedup();
    let more: Vec<u32> = vars.iter().copied().filter(|&v| m.vars[v as usize].group == NONE).collect();
    Net::new(m, &groups, &more)
}

impl Net {
    /// Whether it has one of these groups of loops.
    fn is_bad(&self, m: &Mech, open: &[u32]) -> bool { self.vars.iter().any(|&v| open.contains(&m.vars[v as usize].group)) }
}

/// Whether a point is not too far away for anything.
fn near(p: Point3) -> bool { p.is_finite() && p.norm() <= 1e3 * FAR }
/// Whether a target makes sense, its direction brought to length one.
fn usable(to: Target) -> Option<Target> {
    match to {
        Target::Point(p) => near(p).then_some(to),
        Target::Line { from, along } => { let along = along.normalized()?; (near(from) && along.is_finite()).then_some(Target::Line { from, along }) }
        Target::Value(v) => (v.abs() <= 1e3 * FAR).then_some(to),
    }
}

impl Work {
    fn pull(&mut self, asm: &mut Assembly, to: Target) -> Dragged {
        let (m, s, mut reached) = (&self.m, &mut self.s, to);
        let mut out = Dragged { ok: true, rest: true, ..Dragged::default() };
        match &mut self.way {
            Way::None(broken) => { out.ok = !*broken; return out; }
            Way::Shift { root, body, at } => {
                let p = s.x[*body as usize].point(*at);
                let by = nearest(to, p) - p;
                for (b, x) in s.x.iter_mut().enumerate() { if m.root[b] == *root { x.t += by; } }
                out.at = p + by;
            }
            Way::Pull { pull, body, at } => {
                let now = s.x[*body as usize].point(*at);
                // a target that jumps is followed in small steps, so nothing is jumped over
                let last = self.last.unwrap_or(match to { Target::Line { from, along } => Target::Line { from: now - along * along.dot(now - from), along }, _ => Target::Point(now) });
                let parts = steps(last, to, now, 0.12 * pull.net.size.min(m.size));
                let mut room = pull.room();
                for i in 1..=parts {
                    let t = i as f64 / parts as f64;
                    let next = match (last, to) {
                        _ if i == parts => to,
                        (Target::Point(a), Target::Point(b)) => Target::Point(a.lerp(b, t)),
                        (Target::Line { from: a, along: u }, Target::Line { from: b, along: v }) => Target::Line { from: a.lerp(b, t), along: u.lerp(v, t).normalized().unwrap_or(v) },
                        _ => to,
                    };
                    pull.wishes[0] = wish(*body, *at, next);
                    if i == parts { out.rest = pull.settle(m, &mut s.st, &mut s.look, room.max(6)).done; break; }
                    room = room.saturating_sub(pull.pass(m, &mut s.st, &mut s.look));
                    // the next step goes on from here
                    if room == 0 { (out.rest, reached) = (false, next); break; }
                }
                finish(m, s, &mut pull.net);
                out.at = s.x[*body as usize].point(*at);
                out.off = out.at.dist(nearest(to, out.at));
                if out.off > 1e-5 * pull.net.size { out.stops = stops(asm, m, &pull.net, &pull.held); }
            }
            Way::Num { pull, went, var, s: by, o, f, .. } => {
                let Target::Value(v) = to else { return out };
                let y = (v / *f - *o) / *by;
                let x = &m.vars[*var as usize];
                match pull {
                    None => {
                        let to = y.clamp(x.lo, x.hi);
                        s.st.y[*var as usize] = to;
                        for &d in &x.dofs { m.look_one(&s.st, m.dofs[d as usize].edge, &mut s.look); }
                        if to != y { out.stops = stop(asm, m, *var, to < y).into_iter().collect(); }
                    }
                    Some(pull) => {
                        let now = s.st.y[*var as usize];
                        let Some(k) = pull.net.place(*var) else { return out };
                        let parts = (((y - now) * x.unit).abs() / (0.12 * pull.net.size)).ceil().clamp(1.0, 60.0) as usize;
                        let mut room = pull.room();
                        for i in 1..=parts {
                            let to = if i == parts { y } else { now + (y - now) * i as f64 / parts as f64 };
                            // straight on first, which also passes places where ways cross, then as near to the beginning as that lets it
                            pull.net.advance(m, &mut s.st, &mut s.look, &[(k, to.clamp(x.lo, x.hi))], went);
                            pull.wishes[0] = Wish::Num { var: *var, to };
                            let r = pull.settle(m, &mut s.st, &mut s.look, room.max(6));
                            out.rest = r.done;
                            if r.left > 0.05 * pull.net.size { break; }
                            room = room.saturating_sub(r.steps);
                            if room == 0 && i < parts { out.rest = false; break; }
                        }
                        // nearly there is not enough for a number that was asked for
                        let end = y.clamp(x.lo, x.hi);
                        let by = (s.st.y[*var as usize] - end).abs() * x.unit;
                        if by > 0.0 && by < 1e-2 * pull.net.size { let mut w = went.clone(); pull.net.advance(m, &mut s.st, &mut s.look, &[(k, end)], &mut w); }
                        finish(m, s, &mut pull.net);
                        if (s.st.y[*var as usize] - y).abs() * x.unit > 1e-9 * pull.net.size { out.stops = stops(asm, m, &pull.net, &pull.held); }
                    }
                }
                out.off = ((s.st.y[*var as usize] * *by + *o) * *f - v).abs();
                s.x = m.stand(&s.look);
                let d = m.vars[*var as usize].lead;
                let j = &asm.joints[m.edges[m.dofs[d as usize].edge as usize].joint as usize];
                if let Some((b, f)) = asm.comp_index(j.b.on).and_then(|c| m.at(c)) { out.at = s.x[b as usize].of(&f).point(j.b.at); }
            }
        }
        self.last = Some(reached);
        out.moved = asm.write(m, s);
        out
    }
}

/// Shuts the loops to the last digit, if they are not shut like that already, and puts the bodies in place.
fn finish(m: &Mech, s: &mut Stand, net: &mut Net) {
    if !net.loops.is_empty() && net.measure(m, &s.look) > 1e-12 * net.size { let near = s.st.clone(); net.run(m, &mut s.st, &mut s.look, &near); }
    s.x = m.stand(&s.look);
}
fn wish(body: u32, at: Vec3, to: Target) -> Wish {
    match to { Target::Point(to) => Wish::Point { body, at, to }, Target::Line { from, along } => Wish::Line { body, at, from, along }, Target::Value(_) => Wish::Point { body, at, to: at } }
}
/// The point of the target that is nearest to `p`.
fn nearest(to: Target, p: Point3) -> Point3 { match to { Target::Point(t) => t, Target::Line { from, along } => from + along * along.dot(p - from), Target::Value(_) => p } }
/// Into how many parts the way of the target is cut, none longer than `long` where the grip is.
fn steps(a: Target, b: Target, p: Point3, long: f64) -> usize {
    let far = match (a, b) {
        // a line far away may swing a lot although its beginning stays
        (Target::Line { from: f, along: u }, Target::Line { from: g, along: v }) => { let (q, r) = (f + u * u.dot(p - f), g + v * v.dot(p - g)); q.dist(r).max(u.dist(v) * long * 5.0) }
        _ => nearest(a, p).dist(nearest(b, p)),
    };
    ((far / long.max(1e-12)).ceil()).clamp(1.0, 40.0) as usize
}

/// The limits that hold back, as the user knows them.
pub fn stops(asm: &Assembly, m: &Mech, net: &Net, held: &[i8]) -> Vec<Val> {
    held.iter().enumerate().filter(|(_, h)| **h != 0).filter_map(|(i, h)| stop(asm, m, net.vars[i], *h > 0)).collect()
}
/// Of all numbers that hang on this one, the one whose limit is reached at its upper or its lower end.
pub fn stop(asm: &Assembly, m: &Mech, var: u32, upper: bool) -> Option<Val> {
    let x = &m.vars[var as usize];
    let y = if upper { x.hi } else { x.lo };
    x.dofs.iter().map(|&d| {
        let d = &m.dofs[d as usize];
        let e = &m.edges[d.edge as usize];
        let (j, f) = (&asm.joints[e.joint as usize], e.kind.values()[d.k as usize].0.factor());
        let (now, v) = ((d.s * y + d.o) * f, j.values()[d.k as usize]);
        // the end it runs into, seen from this number
        let far = if upper == (d.s > 0.0) { v.hi } else { v.lo }.map_or(f64::INFINITY, |l| (l - now).abs() / f / d.s.abs());
        (far, j.id.val(d.k))
    }).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|s| s.0.is_finite()).map(|s| s.1)
}

impl Mech {
    /// The number of a joint as it is used in here, and how much of what the user sees is one of it.
    pub fn dof(&self, asm: &Assembly, v: Val) -> Option<(crate::mech::Dof, f64)> {
        let i = asm.joint_index(v.joint)?;
        let e = self.edges.get(self.edge_of[i] as usize)?;
        let (unit, _): (Unit, _) = *e.kind.values().get(v.k as usize)?;
        Some((self.dofs[e.dof as usize + v.k as usize], unit.factor()))
    }
}

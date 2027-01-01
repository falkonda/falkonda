//! Reaching: the numbers for which a point of a component is where somebody wants it, and all places it can get to.

use ecad_say::{Said, say};
use crate::assembly::Assembly;
use crate::close::{Chance, fine};
use crate::drag::{around, stops};
use crate::mech::{Mech, NONE};
use crate::model::{CompId, Unit, Val, check_point};
use crate::net::Net;
use crate::pose::{DEG, Rt};
use crate::pull::{PLENTY, Pull, Wish};
use crate::solve::Stand;
use crate::words::{Refusal, and, num, say};
use kern_math::{Aabb3, Point3, Vec3};

/// Where a point of a component should be, and which way the component should point there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub comp: CompId,
    /// The point, seen from the component.
    pub point: Point3,
    /// Where it should be in the world.
    pub to: Point3,
    /// A direction of the component, and which way it should show in the world.
    pub along: Option<(Vec3, Vec3)>,
    /// A second one, for the turn about the first.
    pub side: Option<(Vec3, Vec3)>,
}
impl Aim {
    pub fn new(comp: CompId, point: Point3, to: Point3) -> Self { Self { comp, point, to, along: None, side: None } }
    /// This direction of the component should show along `world`.
    pub fn along(mut self, own: Vec3, world: Vec3) -> Self { self.along = Some((own, world)); self }
    /// And this one as near to `world` as the first allows.
    pub fn side(mut self, own: Vec3, world: Vec3) -> Self { self.side = Some((own, world)); self }
}

/// How far an [`Aim`] was met.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reached {
    /// It is exactly there.
    pub ok: bool,
    /// How far the point is from where it should be, in mm.
    pub off: f64,
    /// How far the directions are from where they should show, in degrees.
    pub tilt: f64,
    /// The numbers that stand at a limit and hold it back.
    pub stops: Vec<Val>,
    /// What is wrong, in one sentence. Empty if nothing is.
    pub say: Said,
}

/// All places a point can get to, found by trying many.
#[derive(Clone, Debug, PartialEq)]
pub struct Space {
    pub points: Vec<Point3>,
    /// The box around all of them.
    pub lo: Point3,
    pub hi: Point3,
    /// Something in its way slides on without a limit, so the box only holds what was tried.
    pub endless: bool,
}

impl Assembly {
    /// Moves the joints so that a point of a component gets to where it should be: inverse kinematics.
    ///
    /// Of all ways it takes the one nearest to how things stand, if possible without passing through anything odd on the way. If the
    /// place is out of reach it goes as near as it can, and the answer says by how much it misses. If only the direction cannot be
    /// kept, the point still gets there. What is driven stays as it is.
    pub fn reach(&mut self, aim: &Aim) -> Result<Reached, Refusal> {
        let c = self.need(aim.comp)?;
        check_point(aim.point)?;
        check_point(aim.to)?;
        let mut dirs = vec![];
        for (own, world) in [aim.along, aim.side].into_iter().flatten() {
            let (Some(o), Some(w)) = (own.normalized(), world.normalized()) else { return Err(say(say!("A direction to show along has no length."))) };
            dirs.push((o, w));
        }
        // the second one only decides about the turn about the first
        if let [(o, w), (p, q)] = &mut dirs[..] {
            let (Some(a), Some(b)) = ((*p - *o * p.dot(*o)).normalized(), (*q - *w * q.dot(*w)).normalized()) else { return Err(say(say!("Both directions are the same, so the second one says nothing."))) };
            (*p, *q) = (a, b);
        }
        let m = Mech::new(self, None);
        let mut s = Stand::new(&m);
        if !(s.close(&m, 24) && m.wrong.is_empty()) { return Err(self.why_not()); }
        let Some((body, rel)) = m.at(c) else { return Err(say(say!("{} takes no part in this.", self.who(aim.comp).large()))) };
        let (at, root) = (rel.point(aim.point), m.root[body as usize]);
        let dirs: Vec<(Vec3, Vec3)> = dirs.into_iter().map(|(o, w)| (rel.dir(o), w)).collect();

        if body == root && body != 0 { return Ok(self.put_loose(&m, s, body, at, aim.to, &dirs)); }
        let vars: Vec<u32> = m.chain(m.steps_to(body), |_| true).cols;
        if vars.is_empty() {
            let r = self.judge(&m, &s, body, at, aim.to, &dirs, vec![]);
            let say = if r.ok { Said::default() } else if body == 0 { say!("{} stands on the ground and cannot move.", self.who(aim.comp).large()) } else { say!("{} cannot move: all its joints are held.", self.who(aim.comp).large()) };
            return Ok(Reached { say, ..r });
        }
        let net = around(&m, &vars);
        let arm = 0.4 * net.size;
        let wishes = |arm: f64, to: Vec3| -> Vec<Wish> { std::iter::once(Wish::Point { body, at, to }).chain(dirs.iter().map(|&(dir, to)| Wish::Dir { body, dir, to, arm })).collect() };
        let start = s.clone();
        let mut pull = Pull::new(&m, net, start.st.clone(), wishes(arm, aim.to));
        let near = 2e-3 * pull.net.size;

        // on the straight way from here, bit by bit
        let from = s.x[body as usize].point(at);
        let parts = (from.dist(aim.to) / (0.1 * pull.net.size)).ceil().clamp(1.0, 40.0) as usize;
        let mut left = f64::INFINITY;
        for i in 1..=parts {
            let t = i as f64 / parts as f64;
            pull.wishes = wishes(arm * t, from.lerp(aim.to, t));
            if i < parts { pull.pass(&m, &mut s.st, &mut s.look); } else { left = pull.settle(&m, &mut s.st, &mut s.look, PLENTY).left; }
        }
        let mut good: Option<(f64, Stand)> = None;
        let mut near_miss = (left, s.clone(), pull.held.clone());
        if left < near && pull.meet(&m, &mut s.st, &mut s.look) <= 1e-9 * pull.net.size { good = Some((0.0, s.clone())); }
        // from many other places, the nearest answer wins
        let n = pull.net.len();
        let (mut chance, mut z) = (Chance(4711), vec![]);
        let mut found = 0;
        for t in 0..if good.is_some() { 0 } else { (600 / n).clamp(8, 60) } {
            let mut s = start.clone();
            if !pull.net.scatter(&m, &mut s, &mut chance, (t as f64 + 4.0) / 20.0) { continue; }
            pull.restart(&m, &s.st, &s.look);
            let l = pull.settle(&m, &mut s.st, &mut s.look, PLENTY).left;
            if l < near && pull.meet(&m, &mut s.st, &mut s.look) <= 1e-9 * pull.net.size {
                pull.net.apart(&m, &start.st, &s.st, &mut z);
                let d = crate::dense::norm(&z);
                if good.as_ref().is_none_or(|g| d < g.0) { good = Some((d, s)); }
                found += 1;
                if found >= 6 { break; }
            } else if l < near_miss.0 - 1e-6 * pull.net.size { near_miss = (l, s, pull.held.clone()); }
        }
        if let Some((_, mut s)) = good {
            s.x = m.stand(&s.look);
            let r = self.judge(&m, &s, body, at, aim.to, &dirs, vec![]);
            self.write(&m, &mut s);
            return Ok(r);
        }

        // the point matters more than the direction: first the point alone, then the directions as well as it lets them
        let (_, mut s, mut held) = near_miss;
        if !dirs.is_empty() {
            let mut best: Option<(f64, Stand, Vec<i8>)> = None;
            for t in 0..12 {
                let mut s = if t == 0 { s.clone() } else { let mut o = start.clone(); if !pull.net.scatter(&m, &mut o, &mut chance, t as f64 / 12.0) { continue; } o };
                pull.restart(&m, &s.st, &s.look);
                for part in [0.1, 0.01] { pull.wishes = wishes(arm * part, aim.to); pull.settle(&m, &mut s.st, &mut s.look, PLENTY); }
                s.x = m.stand(&s.look);
                let r = self.judge(&m, &s, body, at, aim.to, &dirs, vec![]);
                // one degree more or less does not matter against a mm to the point
                let cost = r.off * 1e3 + r.tilt;
                if best.as_ref().is_none_or(|b| cost < b.0) { best = Some((cost, s, pull.held.clone())); }
            }
            if let Some((_, b, h)) = best { (s, held) = (b, h); }
            // exactly on the point, if it gets there at all
            pull.wishes = vec![Wish::Point { body, at, to: aim.to }];
            pull.meet(&m, &mut s.st, &mut s.look);
        }
        if !pull.net.loops.is_empty() { let near = s.st.clone(); pull.net.run(&m, &mut s.st, &mut s.look, &near); }
        s.x = m.stand(&s.look);
        let mut r = self.judge(&m, &s, body, at, aim.to, &dirs, stops(self, &m, &pull.net, &held));
        r.say = self.tell_reach(&m, &s, aim, body, at, &r);
        self.write(&m, &mut s);
        Ok(r)
    }

    /// How well an aim is met.
    #[allow(clippy::too_many_arguments)]
    fn judge(&self, m: &Mech, s: &Stand, body: u32, at: Vec3, to: Vec3, dirs: &[(Vec3, Vec3)], stops: Vec<Val>) -> Reached {
        let x = &s.x[body as usize];
        let tilt = dirs.iter().map(|&(o, w)| { let d = x.dir(o); d.cross(w).norm().atan2(d.dot(w)) }).fold(0.0, f64::max) * DEG;
        let off = x.point(at).dist(to);
        Reached { ok: off <= 1e-8 * m.size.max(1.0) && tilt <= 1e-6, off, tilt, stops, say: Said::default() }
    }
    fn tell_reach(&self, m: &Mech, s: &Stand, aim: &Aim, body: u32, at: Vec3, r: &Reached) -> Said {
        if r.ok { return Said::default(); }
        let l: Vec<Said> = r.stops.iter().map(|v| self.joint_name(v.joint)).collect();
        let limits = match l.len() { 0 => Said::default(), 1 => say!("{} is at its limit.", and(&l).large()), _ => say!("{} are at their limits.", and(&l).large()) };
        if r.off <= 1e-6 * m.size.max(1.0) { return say!("It gets there, but {} tilts by {}°.", self.who(aim.comp), num(r.tilt)).then(limits, " "); }
        // seen from where its chain begins: beyond the end of its reach, or inside
        let first = m.steps_to(body).first().map(|&(e, _)| { let e = &m.edges[e as usize]; s.x[e.a as usize].point(e.fa.t) }).unwrap_or_default();
        let (p, by) = (s.x[body as usize].point(at), num(r.off));
        if aim.to.dist(first) >= p.dist(first) { say!("Out of reach by {by} mm.").then(limits, " ") } else { say!("Too close by {by} mm.").then(limits, " ") }
    }
    /// A component that hangs on nothing simply goes there, and all that hangs on it goes along.
    fn put_loose(&mut self, m: &Mech, mut s: Stand, body: u32, at: Vec3, to: Vec3, dirs: &[(Vec3, Vec3)]) -> Reached {
        let x = s.x[body as usize];
        let mut turn = Rt { t: Vec3::ZERO, ..x };
        if let Some(&(o, w)) = dirs.first() { turn = crate::fit::tilt(turn.dir(o), w).of(&turn); }
        if let Some(&(o, w)) = dirs.get(1) { turn = crate::fit::tilt(turn.dir(o), w).of(&turn); }
        let new = Rt { t: to - turn.dir(at), ..turn };
        let by = new.of(&x.inverse());
        for (b, x) in s.x.iter_mut().enumerate() { if m.root[b] == body { *x = by.of(x); } }
        let r = self.judge(m, &s, body, at, to, dirs, vec![]);
        self.write(m, &mut s);
        r
    }

    /// The space a point of a component can get to, limits and loops respected: `n` points of it, by chance but the same each time.
    pub fn reachable(&self, comp: CompId, point: Point3, n: usize) -> Result<Space, Refusal> {
        let c = self.need(comp)?;
        check_point(point)?;
        let n = n.min(200_000);
        let m = Mech::new(self, None);
        let mut s = Stand::new(&m);
        if !(s.close(&m, 24) && m.wrong.is_empty()) { return Err(self.why_not()); }
        let Some((body, rel)) = m.at(c) else { return Err(say(say!("{} takes no part in this.", self.who(comp).large()))) };
        let at = rel.point(point);
        let here = s.x[body as usize].point(at);
        let vars: Vec<u32> = m.chain(m.steps_to(body), |_| true).cols;
        let mut out = Space { points: vec![here], lo: here, hi: here, endless: false };
        if vars.is_empty() { return Ok(out); }
        let mut net = around(&m, &vars);
        out.endless = net.vars.iter().any(|&v| { let x = &m.vars[v as usize]; let d = &m.dofs[x.lead as usize]; x.group == NONE && m.edges[d.edge as usize].kind.values()[d.k as usize].0 == Unit::Mm && (x.lo == f64::NEG_INFINITY || x.hi == f64::INFINITY) });
        let way = net.way_to(&m, body);
        let root = *m.was(m.root[body as usize]);
        let (mut chance, start) = (Chance(815), s.clone());
        // the furthest one found in each of six directions
        let mut ends: [(f64, Option<Stand>); 6] = std::array::from_fn(|_| (f64::NEG_INFINITY, None));
        let axis = |i: usize| [Vec3::X, Vec3::Y, Vec3::Z][i / 2] * if i % 2 == 0 { 1.0 } else { -1.0 };
        for _ in 1..n.max(64) {
            // loops go on from the last place, single joints anywhere
            if net.loops.is_empty() { s.st.clone_from(&start.st); }
            if !net.scatter(&m, &mut s, &mut chance, 1.0) { s.clone_from(&start); continue; }
            let p = m.end(&s.look, &way, &root).point(at);
            if out.points.len() < n { out.points.push(p); }
            for (i, e) in ends.iter_mut().enumerate() { let d = p.dot(axis(i)); if d > e.0 + 1e-3 * m.size { *e = (d, Some(s.clone())); } else if d > e.0 { e.0 = d; } }
        }
        let mut all = Aabb3::from_points(out.points.iter().copied());
        // and from there as far as it goes
        for (i, (_, s)) in ends.into_iter().enumerate() {
            let Some(mut s) = s else { continue };
            let p = m.end(&s.look, &way, &root).point(at);
            let mut pull = Pull::new(&m, std::mem::take(&mut net), s.st.clone(), vec![Wish::Point { body, at, to: p + axis(i) * 1e3 * m.size }]);
            if !out.endless { pull.settle(&m, &mut s.st, &mut s.look, PLENTY); all = all.include(m.end(&s.look, &way, &root).point(at)); }
            net = pull.net;
        }
        if !all.is_empty() { (out.lo, out.hi) = (all.min, all.max); }
        Ok(out)
    }
}

impl Net {
    /// Brings all numbers to a place by chance, up to a part of their room away, and shuts the loops there. `false` if that failed.
    fn scatter(&mut self, m: &Mech, s: &mut Stand, chance: &mut Chance, part: f64) -> bool {
        let part = part.min(1.0);
        let by: Vec<f64> = (0..self.len()).map(|i| {
            let x = &m.vars[self.vars[i] as usize];
            let (lo, hi) = self.room(m, &s.st, i);
            let turns = { let d = &m.dofs[x.lead as usize]; m.edges[d.edge as usize].kind.values()[d.k as usize].0 == Unit::Degrees };
            let wide = if turns { std::f64::consts::PI * x.unit } else { self.size };
            let (lo, hi) = (lo.max(-wide), hi.min(wide));
            let t = 0.5 + 0.5 * chance.next();
            (lo + (hi - lo) * t) * part
        }).collect();
        // loops are followed only as far as they can
        let f = if self.loops.is_empty() { 1.0 } else { 0.3 };
        m.go(&mut s.st, &self.vars, &by.iter().map(|b| b * f).collect::<Vec<_>>());
        for &v in &self.vars { let (x, y) = (&m.vars[v as usize], &mut s.st.y[v as usize]); *y = y.clamp(x.lo, x.hi); }
        self.look(m, &s.st, &mut s.look);
        if self.loops.is_empty() { return true; }
        let near = s.st.clone();
        self.run(m, &mut s.st, &mut s.look, &near) <= fine(self.size)
    }
}

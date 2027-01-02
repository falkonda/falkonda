//! Chains through joints that turn because of the sizes: a crank and its rod, a roller that is wedged in, a linkage. There the gap does not
//! simply grow by what a size grows. So each size is made a bit longer, the joints are closed anew, and the gap is measured again.

use crate::find::{At, Face, Shape, Spot, Unit, between};
use crate::sum::{Bent, Chain, Spread};
use app_joint::{Assembly, CompId, Connector, JointId, Kind, Taken, Val, Vec3};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// Where a size takes hold: a connector of a joint (its first or second side), or one of the two faces that are measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hold { Side(JointId, bool), End(bool) }

/// A size of a component, and what moves when it grows, seen from the component.
#[derive(Clone, Debug, PartialEq)]
pub struct Nudge { pub comp: CompId, pub moves: Vec<(Hold, Vec3)>, pub size: f64, pub from: Hold, pub to: Hold, /** In which direction, as it stands. */ pub dir: Vec3, pub aligned: bool, pub slope: f64 }
/// A pin in its hole at a joint.
#[derive(Clone, Debug, PartialEq)]
pub struct Slack { pub joint: JointId, /** Which side is the hole. */ pub hole: bool, pub d: [f64; 2], /** Which way it counts, seen from the first component. */ pub dir: Vec3, pub slope: f64 }

/// An assembly whose joints turn, ready to be measured.
#[derive(Clone, Debug)]
pub struct Turned { pub asm: Assembly, pub ends: [(CompId, Face); 2], pub nudges: Vec<Nudge>, pub slacks: Vec<Slack>, /** Numbers of joints that are held where they stand, because no size says where. */ pub held: Vec<Val>, pub gap: f64 }

impl Turned {
    /// The gap when every size is so much larger and every pin is pushed so far.
    pub fn gap(&self, x: &[f64], y: &[f64]) -> Option<f64> {
        let mut a = self.asm.clone();
        let mut by: HashMap<Hold, Vec3> = HashMap::new();
        for (n, v) in self.nudges.iter().zip(x) { for (h, d) in &n.moves { *by.entry(*h).or_insert(Vec3::ZERO) += *d * *v; } }
        for (s, v) in self.slacks.iter().zip(y) { *by.entry(Hold::Side(s.joint, false)).or_insert(Vec3::ZERO) += s.dir * *v; }
        for (h, d) in &by { if let Hold::Side(j, second) = h { a.edit(*j, |j| { let c = if *second { &mut j.b } else { &mut j.a }; c.at += *d; }).ok()?; } }
        if !by.is_empty() && !a.solve().ok { return None; }
        let end = |k: usize| { let (c, f) = &self.ends[k]; let t = a.world(*c).transform(); let d = by.get(&Hold::End(k == 1)).copied().unwrap_or(Vec3::ZERO); Face { shape: f.shape, o: t.point(f.o + d), n: t.vector(f.n), tri: vec![], bounds: f.bounds } };
        Some(distance(&end(0), &end(1), self.gap))
    }

    /// Sets this up, if there is a ring of joints between the two faces that turns. `lead` are numbers that somebody drives: they are held first.
    pub fn new(mech: &Assembly, units: &[Unit], a: At, b: At, lead: &[Val]) -> Option<Self> {
        let (ca, cb) = (units[a.0].comp, units[b.0].comp);
        let firm = |c: CompId| { let (mut out, mut at) = (c, mech.component(c)?.holder); while let Some(h) = at.and_then(|h| mech.component(h)) { if !h.flexible { out = h.id; } at = h.holder; } Some(out) };
        let ground = |c: CompId| c == CompId::GROUND || { let mut at = Some(c); let mut is = false; while let Some(q) = at.and_then(|c| mech.component(c)) { is |= q.ground; at = q.holder; } is };
        let node = |c: CompId| if ground(c) { Some(CompId::GROUND) } else { firm(c) };
        let (pa, pb) = (node(ca)?, node(cb)?);
        // what hangs at one joint only has nothing to do with the gap, unless it is one of the two
        let mut edges: Vec<(JointId, CompId, CompId)> = mech.joints().iter().filter(|j| j.on).filter_map(|j| Some((j.id, node(j.a.on)?, node(j.b.on)?))).filter(|e| e.1 != e.2).collect();
        loop { let n = edges.len(); let deg = |c: CompId, l: &[(JointId, CompId, CompId)]| l.iter().filter(|e| e.1 == c || e.2 == c).count(); let l = edges.clone(); edges.retain(|e| [e.1, e.2].iter().all(|c| *c == pa || *c == pb || deg(*c, &l) > 1)); if edges.len() == n { break; } }
        // what hangs together with the first one
        let mut set = BTreeSet::from([pa]);
        loop { let n = set.len(); for e in &edges { if set.contains(&e.1) || set.contains(&e.2) { set.extend([e.1, e.2]); } } if set.len() == n { break; } }
        edges.retain(|e| set.contains(&e.1));
        if !set.contains(&pb) || edges.len() < set.len() || edges.len() > 60 { return None; }
        let turns = |j: JointId| mech.joint(j).is_some_and(|j| !matches!(j.kind, Kind::Rigid | Kind::Sliding));
        if edges.iter().filter(|e| turns(e.0)).count() < 2 { return None; }
        // only these, so that nothing else has to be closed each time
        let mut asm = mech.clone();
        let keep: BTreeSet<JointId> = edges.iter().map(|e| e.0).collect();
        for j in mech.joints() { if !keep.contains(&j.id) { asm.remove_joint(j.id); } else { for k in 0..j.values().len() { asm.set_limits(j.id.val(k as u8), None, None).ok()?; } } }
        if !asm.solve().ok { return None; }
        let local = |c: CompId, f: &Face| { let t = mech.world(c).transform().inverse(); Face { shape: f.shape, o: t.point(if f.shape == Shape::Flat { f.o } else { let p = f.tri.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| { let t = p.dot(f.n); (l.min(t), h.max(t)) }); f.o + f.n * (0.5 * (p.0 + p.1) - f.o.dot(f.n)) }), n: t.vector(f.n), tri: vec![], bounds: f.bounds } };
        let (fa, fb) = (&units[a.0].faces[a.1], &units[b.0].faces[b.1]);
        let now = between(fa, fb).ok().filter(|m| !m.sides)?.now;
        let mut me = Self { asm, ends: [(ca, local(ca, fa)), (cb, local(cb, fb))], nudges: vec![], slacks: vec![], held: vec![], gap: now };
        me.hold(&edges, lead);
        // what each component has in the ring
        let mut holds: HashMap<CompId, Vec<(Hold, CompId, Vec3, Vec3, bool)>> = HashMap::new();
        for (id, p, q) in &edges { let j = me.asm.joint(*id)?; for (c, n, second) in [(&j.a, p, false), (&j.b, q, true)] { holds.entry(*n).or_default().push((Hold::Side(*id, second), c.on, me.asm.world(c.on).transform().point(c.at), me.asm.world(c.on).transform().vector(c.z).normalized()?, looks(&j.kind, c))); } }
        for (k, (p, c, f)) in [(pa, ca, fa), (pb, cb, fb)].into_iter().enumerate() { let o = me.asm.world(c).transform().point(me.ends[k].1.o); holds.entry(p).or_default().push((Hold::End(k == 1), c, o, f.n, f.shape == Shape::Flat)); }
        let mut order: Vec<CompId> = holds.keys().copied().collect();
        order.sort_unstable();
        for c in order {
            let l = &holds[&c];
            let (h0, _, o, z, flat) = l[0];
            for &(h, on, p, y, level) in &l[1..] {
                for (dir, size) in drawn(p - o, z, flat, y, level) {
                    let t = me.asm.world(on).transform().inverse();
                    let n = Nudge { comp: on, moves: vec![(h, t.vector(dir))], size: size.abs(), from: h0, to: h, dir, aligned: size.abs() < 1e-6 && !flat && !level, slope: 0.0 };
                    let n = if size < 0.0 { Nudge { moves: vec![(h, -n.moves[0].1)], dir: -dir, ..n } } else { n };
                    me.nudges.push(n);
                }
            }
        }
        // play of pins
        for (id, _, _) in &edges {
            let j = me.asm.joint(*id)?;
            let d = match (j.a.from, j.b.from) { (Taken::Hole { d }, Taken::Shaft { d: p }) => Some((false, [d, p])), (Taken::Shaft { d: p }, Taken::Hole { d }) => Some((true, [d, p])), _ => None };
            let Some((hole, d)) = d.filter(|d| d.1[0] >= d.1[1] - 0.02 && matches!(j.kind, Kind::Turning | Kind::Cylinder | Kind::Slot)) else { continue };
            let Some(f) = j.a.frame() else { continue };
            let s = [f.x(), f.y()].map(|v| { let mut m = me.clone(); m.slacks = vec![Slack { joint: *id, hole, d, dir: v, slope: 0.0 }]; m.slope_of(1, 0, true).unwrap_or(0.0) });
            let all = s[0].hypot(s[1]);
            if all > 1e-4 { me.slacks.push(Slack { joint: *id, hole, d, dir: f.x() * (s[0] / all) + f.y() * (s[1] / all), slope: all }); }
        }
        let s: Vec<Option<f64>> = (0..me.nudges.len()).map(|i| me.slope_of(me.nudges.len(), i, false)).collect();
        // along the axes of a flat linkage no joint gives way and nothing hangs on it. A size in any other direction that no joint lets grow
        // says that the parts hold each other twice: then this is no mechanism, and what touches tells more
        let axes: Vec<Vec3> = edges.iter().filter(|e| turns(e.0)).filter_map(|e| me.asm.connector_frame(&me.asm.joint(e.0)?.a).map(|f| f.z())).collect();
        if me.nudges.iter().zip(&s).any(|(n, s)| s.is_none() && axes.iter().any(|z| z.dot(n.dir).abs() < 1.0 - 1e-6)) { return None; }
        let mut s = s.into_iter();
        me.nudges = std::mem::take(&mut me.nudges).into_iter().filter_map(|n| { let v = s.next().flatten()?; (v.abs() > 1e-4).then_some(Nudge { slope: v, ..n }) }).collect();
        // where nothing turns because of a size, each one counts as it lies along the gap, and a row of sizes says the same and more simply
        let u = between(fa, fb).ok()?.dir;
        let turned = me.nudges.iter().any(|n| (n.slope.abs() - n.dir.dot(u).abs()).abs() > 1e-3);
        Some(me).filter(|_| turned)
    }
    /// By how much the gap grows when one size grows by one. None if the joints do not close then.
    pub fn slope_of(&self, n: usize, i: usize, slack: bool) -> Option<f64> {
        const H: f64 = 1e-3;
        let at = |v: f64| { let mut x = vec![0.0; n]; x[i] = v; if slack { self.gap(&[], &x) } else { self.gap(&x, &[]) } };
        Some((at(H)? - at(-H)?) / (2.0 * H))
    }
    /// Holds what no size decides: the angle of a crank, say.
    fn hold(&mut self, edges: &[(JointId, CompId, CompId)], lead: &[Val]) {
        let mut free = self.asm.state().free;
        let mut list: Vec<Val> = lead.to_vec();
        for first in [true, false] { for e in edges { if (e.1 == CompId::GROUND || e.2 == CompId::GROUND) == first { let n = self.asm.joint(e.0).map_or(0, |j| j.values().len()); list.extend((0..n).map(|k| e.0.val(k as u8))); } } }
        for v in list {
            if free == 0 { return; }
            let Some(at) = self.asm.joint(v.joint).and_then(|j| j.values().get(v.k as usize).copied()) else { continue };
            if at.drive.is_some() || self.asm.set_drive(v, Some(at.now)).is_err() { continue; }
            let n = self.asm.state().free;
            if n < free { free = n; self.held.push(v); } else { self.asm.set_drive(v, None).ok(); }
        }
    }

    /// The true ends of a chain whose sizes are these nudges and whose plays are these slacks, in this order, and what `count` tries give. No tries where the gap follows the
    /// sizes evenly enough that the chain itself is right.
    pub fn bend(&self, c: &Chain, count: usize, stop: &(dyn Fn() -> bool + Sync)) -> Option<Bent> {
        let n = c.links.len().min(self.nudges.len());
        let ends = |s: f64| -> Option<f64> {
            // once more from there, as a size may count the other way round far out
            let mut x: Vec<f64> = (0..n).map(|i| if c.links[i].slope * s > 0.0 { c.links[i].up } else { c.links[i].lo }).collect();
            let y: Vec<f64> = c.plays.iter().map(|p| { let m = p.room().1.max(0.0); match p.lies { crate::Lies::Any => s * m, crate::Lies::Middle => 0.0, crate::Lies::Wide => m, crate::Lies::Tight => -m } }).collect();
            let mut best = self.gap(&x, &y)?;
            for i in 0..n { let was = x[i]; for v in [c.links[i].up, c.links[i].lo, 0.5 * (c.links[i].up + c.links[i].lo)] { if (v - x[i]).abs() < 1e-12 { continue; } let old = x[i]; x[i] = v; match self.gap(&x, &y) { Some(g) if g * s > best * s + 1e-9 => best = g, _ => x[i] = old } } let _ = was; }
            Some(best)
        };
        let (lo, hi) = (ends(-1.0)?, ends(1.0)?);
        let even = Chain { bent: None, ..c.clone() };
        let w = even.worst();
        let off = (lo - w.0).abs().max((hi - w.1).abs());
        if off < 1e-9 { return None; }
        // so near to even that only the ends are worth it, or nobody asks for more
        if count == 0 || off < 2e-3 * (w.1 - w.0).max(1e-9) { return Some(Bent { lo, hi, tries: Arc::default() }); }
        // as many as there is time for, always the same ones
        let (sizes, pushes) = (n, c.plays.len());
        let many = std::thread::available_parallelism().map_or(2, |k| k.get()).min(8);
        let mut tries: Vec<f64> = std::thread::scope(|s| {
            let l: Vec<_> = (0..many).map(|k| s.spawn(move || {
                let mut out = Vec::with_capacity(count / many + 1);
                for t in (k..count).step_by(many) {
                    if t / many % 64 == 0 && stop() { break; }
                    let mut d = Dice::new(t as u64);
                    let x: Vec<f64> = (0..sizes).map(|i| { let l = &c.links[i]; d.some(l.spread, l.half()) + l.mid() - l.size }).collect();
                    let y: Vec<f64> = (0..pushes).map(|i| { let p = &c.plays[i]; let m = p.room().0 + 0.5 * (d.some(p.hole.spread, p.hole.half()) - d.some(p.pin.spread, p.pin.half())); let m = m.max(0.0); match p.lies { crate::Lies::Any => m * (2.0 * d.one() - 1.0), crate::Lies::Middle => 0.0, crate::Lies::Wide => m, crate::Lies::Tight => -m } }).collect();
                    // where the joints do not close any more it does not go together at all
                    out.push(self.gap(&x, &y).unwrap_or(f64::NEG_INFINITY));
                }
                out
            })).collect();
            l.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
        });
        tries.sort_by(f64::total_cmp);
        Some(Bent { lo, hi, tries: Arc::new(tries) })
    }
}
/// The gap between two faces that may have turned a little. `near` tells on which side of each other they are.
fn distance(a: &Face, b: &Face, near: f64) -> f64 {
    let r = |f: &Face| match f.shape { Shape::Round { r, .. } | Shape::Ball { r, .. } => r, Shape::Flat => 0.0 };
    let v = |s: f64| if (s - near).abs() <= (-s - near).abs() { s } else { -s };
    match (a.shape, b.shape) {
        (Shape::Flat, Shape::Flat) => v((b.o - a.o).dot(a.n)),
        (Shape::Flat, _) => (b.o - a.o).dot(a.n).abs() - r(b),
        (_, Shape::Flat) => (a.o - b.o).dot(b.n).abs() - r(a),
        _ => { let d = b.o - a.o; let x = if matches!(a.shape, Shape::Round { .. }) { a.n } else { b.n }; let ball = matches!((a.shape, b.shape), (Shape::Ball { .. }, Shape::Ball { .. })); let l = if ball { d.norm() } else { (d - x * d.dot(x)).norm() }; let (ha, hb) = (hollow(a), hollow(b)); if ha != hb && near > l - r(a) - r(b) + 1e-6 { (r(a) - r(b)).abs() - l } else { l - r(a) - r(b) } }
    }
}
fn hollow(f: &Face) -> bool { matches!(f.shape, Shape::Round { hollow: true, .. } | Shape::Ball { hollow: true, .. }) }
/// Whether the axis of a connector is the normal of a face that slides, so that the distance along it is a size.
fn looks(k: &Kind, c: &Connector) -> bool { matches!(k, Kind::Flat) || (c.from == Taken::Flat && !matches!(k, Kind::Sliding)) }
/// In which directions a drawing tells where one place is from another, and by how much.
fn drawn(d: Vec3, z: Vec3, flat: bool, y: Vec3, level: bool) -> Vec<(Vec3, f64)> {
    let same = z.cross(y).norm() < 1e-6;
    let dirs = if same && !flat && !level {
        // two axes: how far apart, and how far off to the side of that line
        let e = (d - z * d.dot(z)).normalized().filter(|_| (d - z * d.dot(z)).norm() > 1e-6).or_else(|| z.any_perp()?.normalized()).unwrap_or(Vec3::X);
        [e, z.cross(e), z]
    } else if same { let x = z.any_perp().and_then(|v| v.normalized()).unwrap_or(Vec3::X); [z, x, z.cross(x)] } else { let w = z.cross(y).normalized().unwrap_or(Vec3::X); [z, w, z.cross(w)] };
    dirs.map(|v| (v, d.dot(v))).to_vec()
}
/// Numbers by chance that are the same each time.
struct Dice(u64);
impl Dice {
    fn new(s: u64) -> Self { Self(s.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x1234_5678_9abc_def1) }
    fn one(&mut self) -> f64 { self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15); let mut z = self.0; z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9); z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb); ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64 }
    fn some(&mut self, s: Spread, t: f64) -> f64 {
        match s {
            Spread::Bell { .. } => { let (a, b) = (self.one().max(1e-300), self.one()); s.sigma(t) * (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos() }
            Spread::Even => t * (2.0 * self.one() - 1.0),
            Spread::Sloped { top } => 0.5 * t * ((1.0 + top) * (2.0 * self.one() - 1.0) + (1.0 - top) * (2.0 * self.one() - 1.0)),
        }
    }
}
/// Which face of a part a size of a mechanism begins at, if a joint was taken from one.
pub fn spot(h: Hold, a: At, b: At) -> Spot { match h { Hold::End(second) => Spot::Face(if second { b.1 } else { a.1 }), Hold::Side(j, _) => Spot::Joint(j) } }

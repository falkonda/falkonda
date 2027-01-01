//! How the parts of an assembly can stand to each other, as far as a cable has to know: every joint over all of its way, and those that move
//! its own ends in all their combinations.
use ecad_say::{Said, say};
use crate::lay::Moves;
use crate::world::{World, boxed};
use app_doc::app_joint::{Assembly, CompId, Unit, Val};
use kern_math::{Aabb3, Transform, Vec3};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};

/// How far a joint goes, and whether somebody said so.
#[derive(Clone, Debug, PartialEq)]
pub struct Way { pub val: Val, pub name: Said, pub unit: Unit, pub lo: f64, pub hi: f64, /** Where it stands when everything begins. */ pub home: f64, /** Nobody gave it limits: it was tried until something touched. */ pub open: bool, /** Two ends of the cable move against each other when it moves. */ pub pulls: bool }

/// All positions, and where the joints stand in each of them.
#[derive(Clone, Debug)]
pub struct Travel { pub moves: Moves, pub ways: Vec<Way>, vals: Vec<Vec<(usize, f64)>> }
impl Travel {
    /// The joints that were moved to a position, or those that pull at it where everything begins.
    fn moved(&self, spot: usize) -> Vec<(usize, f64)> { match self.vals.get(spot) { Some(l) if !l.is_empty() => l.clone(), _ => self.ways.iter().enumerate().filter(|w| w.1.pulls).map(|(i, w)| (i, w.home)).collect() } }
    /// Where the joints stand at a position, in words.
    pub fn say(&self, spot: usize) -> Said {
        Said::join(self.moved(spot).iter().map(|(w, v)| { let w = &self.ways[*w]; let n = (v * 10.0).round() / 10.0; let n = if n == 0.0 { 0.0 } else { n }; say!("{} at {n}{}", w.name, if w.unit == Unit::Degrees { "°" } else { " mm" }) }), ", ")
    }
    /// The numbers to take the joints to a position.
    pub fn values(&self, spot: usize) -> Vec<(Val, f64)> {
        let l = self.moved(spot);
        self.ways.iter().enumerate().filter(|(i, w)| w.pulls || l.iter().any(|m| m.0 == *i)).map(|(i, w)| (w.val, l.iter().find(|m| m.0 == i).map_or(w.home, |m| m.1))).collect()
    }
}

pub fn groups(m: &Assembly) -> Vec<Transform> { m.components().iter().map(|c| m.world(c.id).transform()).collect() }
pub fn group(m: &Assembly, c: CompId) -> Option<usize> { m.components().iter().position(|q| q.id == c) }
pub(crate) fn apart(a: &Transform, b: &Transform) -> f64 { [Vec3::ZERO, Vec3::X * 50.0, Vec3::Y * 50.0, Vec3::Z * 50.0].iter().map(|p| a.point(*p).dist(b.point(*p))).fold(0.0, f64::max) }

/// The assembly as it begins: every joint where it rests, or at 0, or as near to that as its limits allow. It does not matter how it stands now.
pub fn home(m: &Assembly) -> Assembly {
    let mut a = m.clone();
    for j in m.joints().iter().filter(|j| j.on) { for (k, v) in j.values().iter().enumerate() { let to = v.within(v.rest.unwrap_or(0.0)); if v.drive.is_none() && (to - v.now).abs() > 1e-9 { a.go(j.id.val(k as u8), to).ok(); } } }
    a
}

/// More positions than this take too long, and tell nothing new.
const MOST: usize = 220;

/// `ends` are the groups that hold the cable, `region` where it may run at home. `meant` are pairs of groups that may overlap.
pub fn travel(home: &Assembly, world: &World, ends: &[usize], region: Aabb3, meant: &BTreeSet<(usize, usize)>, stop: &AtomicBool) -> Option<Travel> {
    let g0 = groups(home);
    let base = ends[0];
    let rel = |g: &[Transform], i: usize| g[i].then(&g[base].inverse());
    // which joints matter
    let mut ways: Vec<Way> = vec![];
    for j in home.joints().iter().filter(|j| j.on) {
        for (k, v) in j.values().iter().enumerate() {
            if stop.load(Ordering::Relaxed) { return None; }
            if v.drive.is_some() { continue; }
            let val = j.id.val(k as u8);
            let unit = j.kind.values()[k].0;
            let Ok(r) = home.range(val) else { continue };
            let far = if unit == Unit::Degrees { 180.0 } else { home.size().max(1.0) };
            let (mut lo, mut hi) = (r.lo.unwrap_or(v.now - far), r.hi.unwrap_or(v.now + far));
            if hi - lo < 1e-6 { continue; }
            // a look at a few places tells whether the cable feels it at all
            let looks: Vec<Vec<Transform>> = [lo, 0.5 * (lo + v.now), 0.5 * (hi + v.now), hi].iter().filter_map(|t| { let mut a = home.clone(); a.go(val, *t).ok()?; Some(groups(&a)) }).collect();
            let pulls = looks.iter().any(|g| ends.iter().any(|e| apart(&rel(g, *e), &rel(&g0, *e)) > 0.01));
            let near = || looks.iter().any(|g| world.bodies.iter().any(|b| apart(&rel(g, b.group), &rel(&g0, b.group)) > 0.01 && boxed(b.skin.bounds(), &b.at.then(&g[b.group]).then(&g[base].inverse()).then(&g0[base])).intersects(&region)));
            if !pulls && !near() { continue; }
            let open = r.lo.is_none() || r.hi.is_none();
            if r.lo.is_none() { lo = until(home, world, val, v.now, lo, unit, meant, stop); }
            if r.hi.is_none() { hi = until(home, world, val, v.now, hi, unit, meant, stop); }
            if hi - lo < 1e-6 { continue; }
            ways.push(Way { val, name: if j.name.is_empty() { say!("A joint") } else { Said::name(j.name.clone()) }, unit, lo, hi, home: v.now, open, pulls });
        }
    }
    // first those that pull at it
    ways.sort_by_key(|w| !w.pulls);
    ways.truncate(14);
    let pull = ways.iter().filter(|w| w.pulls).count();
    // of more than three only each one alone is tried
    let deep = if pull > 3 { 1 } else { pull };
    let runs = (0..deep).map(|i| 3usize.pow(i as u32)).sum::<usize>() + ways.len() - deep.min(ways.len());
    let steps = |w: &Way| { let n = (w.hi - w.lo) / if w.unit == Unit::Degrees { 5.0 } else { (home.size() * 0.03).max(2.0) }; (n.ceil() as usize).clamp(4, (MOST / runs.max(1)).clamp(6, 48)) };
    let mut t = Travel { moves: Moves::still(g0), ways: ways.clone(), vals: vec![vec![]] };
    struct Go<'a> { ways: &'a [Way], steps: &'a dyn Fn(&Way) -> usize, stop: &'a AtomicBool }
    impl Go<'_> {
        /// Moves the joint `i` both ways from there. Gives both ends.
        fn one(&self, t: &mut Travel, i: usize, a: &Assembly, from: usize) -> Vec<(Assembly, usize)> {
            let w = &self.ways[i];
            let now = a.joint(w.val.joint).and_then(|j| j.values().get(w.val.k as usize)).map_or(0.0, |v| v.now);
            let n = (self.steps)(w) as f64;
            let mut ends = vec![];
            for to in [w.lo, w.hi] {
                let n = (n * (to - now).abs() / (w.hi - w.lo)).ceil() as usize;
                let (mut b, mut at) = (a.clone(), from);
                for k in 1..=n {
                    if self.stop.load(Ordering::Relaxed) { return ends; }
                    let v = now + (to - now) * k as f64 / n as f64;
                    if b.go(w.val, v).is_err() { break; }
                    at = t.moves.push(groups(&b), at);
                    let mut l = t.vals[from].clone();
                    l.push((i, v));
                    t.vals.push(l);
                }
                if at != from { ends.push((b, at)); }
            }
            ends
        }
        fn all(&self, t: &mut Travel, i: usize, to: usize, a: &Assembly, from: usize) {
            if i >= to { return; }
            let ends = self.one(t, i, a, from);
            self.all(t, i + 1, to, a, from);
            for (b, at) in ends { self.all(t, i + 1, to, &b, at); }
        }
    }
    let go = Go { ways: &ways, steps: &steps, stop };
    go.all(&mut t, 0, deep, home, 0);
    for i in deep..ways.len() { go.one(&mut t, i, home, 0); }
    (!stop.load(Ordering::Relaxed)).then_some(t)
}

/// How far a joint without a limit goes until two parts run into each other that did not before.
#[allow(clippy::too_many_arguments)]
fn until(home: &Assembly, world: &World, val: Val, from: f64, to: f64, unit: Unit, meant: &BTreeSet<(usize, usize)>, stop: &AtomicBool) -> f64 {
    let g0 = groups(home);
    let n = if unit == Unit::Degrees { 60 } else { 40 };
    let mut a = home.clone();
    let mut last = from;
    let touch = |g: &[Transform], i: usize, j: usize| { let (p, q) = (&world.bodies[i], &world.bodies[j]); p.skin.touch(&q.skin, &q.at.then(&g[q.group]).then(&p.at.then(&g[p.group]).inverse()), true).is_some() };
    let mut old: std::collections::HashMap<(usize, usize), bool> = Default::default();
    for k in 1..=n {
        let v = from + (to - from) * f64::from(k) / f64::from(n);
        if stop.load(Ordering::Relaxed) || a.go(val, v).is_err() { return last; }
        let g = groups(&a);
        let size: Vec<Aabb3> = world.bodies.iter().map(|b| boxed(b.skin.bounds(), &b.at.then(&g[b.group]))).collect();
        let went: Vec<bool> = world.bodies.iter().map(|b| apart(&g[b.group], &g0[b.group]) > 1e-6).collect();
        for i in (0..size.len()).filter(|i| went[*i]) {
            for j in (0..size.len()).filter(|j| !went[*j]) {
                let (p, q) = (world.bodies[i].group, world.bodies[j].group);
                if world.bodies[i].sheet || world.bodies[j].sheet || !size[i].intersects(&size[j]) || meant.contains(&(p.min(q), p.max(q))) { continue; }
                if touch(&g, i, j) && !*old.entry((i, j)).or_insert_with(|| touch(&g0, i, j)) { return last; }
            }
        }
        last = v;
    }
    to
}

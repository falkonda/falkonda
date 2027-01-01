//! The order. Everything stands together, and piece by piece what nothing holds back is taken away; the other way round it is built.
//!
//! What is free stays free when more is gone, so no order that begins well ends in a dead end. That leaves room to choose the one that is
//! good for a person: the largest first, each part with the screws that hold it, equal ones together, from above where that goes, and never
//! something that hangs in the air. Theory: Wilson and Latombe, "Geometric reasoning about mechanical assembly", 1994.
use crate::block::{Bite, Body, clash, deeper};
use app_stage::touch::Under;
use kern_math::{Aabb3, Transform, Vec3};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock, atomic::{AtomicBool, AtomicUsize, Ordering}};

/// Parts with less air between them lie on each other, in mm.
const TOUCH: f64 = 0.06;

/// One thing that is taken in the hand: a part with all of its bodies.
#[derive(Clone)]
pub struct Unit {
    pub name: String,
    /// The same for equal ones.
    pub key: u64,
    pub bodies: Vec<Body>,
    /// It only holds others: a screw, a nut, a washer.
    pub fix: bool,
    /// For a screw: where its head looks, because there is no other way for it.
    pub out: Option<Vec3>,
    /// Ways that make sense for it, such as the axis of its joint.
    pub ways: Vec<Vec3>,
    pub bite: Option<Bite>,
    /// It goes on a screw, so it comes after it.
    pub nut: bool,
    pub ground: bool,
}
/// Parts that somebody has put into one group: they are built on their own first, if that goes.
#[derive(Clone, Debug)]
pub struct Wish { pub name: String, pub units: Vec<usize> }

/// What is put in: one part, or something that was built before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Put { Unit(usize), Chapter(usize) }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step { pub puts: Vec<Put> }
/// Something that is built on its own. The last one is the whole.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chapter { pub name: String, pub steps: Vec<Step> }

/// The way out of something: what goes in comes the other way round.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way { /** One straight piece after the other. */ pub legs: Vec<Vec3>, /** It cannot get there without going through these. */ pub through: Vec<usize>, /** It stands there from the start, or nothing is there yet. */ pub first: bool }
impl Way {
    pub fn last(&self) -> Vec3 { self.legs.last().copied().unwrap_or(Vec3::ZERO) }
    pub fn all(&self) -> Vec3 { self.legs.iter().fold(Vec3::ZERO, |s, l| s + *l) }
    /// How far it is from its place when it has gone this part of its way in, from 0 to 1.
    pub fn at(&self, x: f64) -> Vec3 {
        let long: f64 = self.legs.iter().map(|l| l.norm()).sum();
        let mut left = (1.0 - x.clamp(0.0, 1.0)) * long;
        let mut at = Vec3::ZERO;
        for l in &self.legs { let n = l.norm(); if n <= 0.0 { continue; } let k = (left / n).min(1.0); at += *l * k; left -= n * k; if left <= 0.0 { break; } }
        at
    }
}

type Dir = [i32; 3];
fn dir(d: Vec3) -> Dir { [d.x, d.y, d.z].map(|v| (v * 2e3).round() as i32) }
const MAIN: [Vec3; 6] = [Vec3::Z, Vec3 { x: 0.0, y: -1.0, z: 0.0 }, Vec3::X, Vec3 { x: -1.0, y: 0.0, z: 0.0 }, Vec3::Y, Vec3 { x: 0.0, y: 0.0, z: -1.0 }];

/// The parts as they were given, and what is known about two of them. Those that are put together later keep it.
struct Atoms {
    units: Vec<Unit>,
    boxes: Vec<Aabb3>,
    near: Vec<BTreeSet<usize>>,
    /// How deep two stand in each other from the start, such as a pin that is pressed in.
    was: HashMap<(usize, usize), f64>,
    /// Whether one is in the way of another that goes straight along there. The smaller number goes.
    known: Mutex<HashMap<(usize, usize, Dir), bool>>,
}
pub struct World {
    pub units: Vec<Unit>,
    pub boxes: Vec<Aabb3>,
    /// What lies on what.
    pub near: Vec<BTreeSet<usize>>,
    size: f64,
    atoms: Arc<Atoms>,
    /// What each is made of.
    of: Vec<Vec<usize>>,
    known: Mutex<HashMap<(usize, Dir), Arc<Vec<usize>>>>,
    ways: Vec<OnceLock<Vec<Vec3>>>,
    /// Whoever asked does not wait for it any more.
    pub stop: Arc<AtomicBool>,
    /// Those that no straight way leads apart, found while the order was looked for.
    stuck: Mutex<Vec<BTreeSet<usize>>>,
    /// How many have found their place in the order.
    pub done: Arc<AtomicUsize>,
}

/// So far something has to go along `d` to be clear of the other, seen as boxes.
pub(crate) fn clear(a: &Aabb3, b: &Aabb3, d: Vec3) -> f64 {
    let u = d.any_perp().unwrap_or(Vec3::X);
    let axes = if d.x.abs() > 0.999 { [Vec3::Y, Vec3::Z] } else if d.y.abs() > 0.999 { [Vec3::X, Vec3::Z] } else if d.z.abs() > 0.999 { [Vec3::X, Vec3::Y] } else { [u, d.cross(u)] };
    let along = |b: &Aabb3, d: Vec3| { let (c, h) = (b.center().dot(d), b.size() / 2.0); let r = h.x * d.x.abs() + h.y * d.y.abs() + h.z * d.z.abs(); (c - r, c + r) };
    let meets = axes.iter().all(|s| { let (p, q) = (along(a, *s), along(b, *s)); p.0 < q.1 - 1e-6 && q.0 < p.1 - 1e-6 });
    if meets { (along(b, d).1 - along(a, d).0).max(0.0) } else { 0.0 }
}
fn moved(b: &Aabb3, v: Vec3) -> Aabb3 { Aabb3 { min: b.min + v, max: b.max + v } }

impl Atoms {
    fn was(&self, a: usize, b: usize) -> f64 { self.was.get(&(a, b)).copied().unwrap_or(0.0) }
    /// The thread is that of the screw, whichever of the two is moved.
    fn bite(&self, a: usize, b: usize) -> Option<&Bite> { self.units[a].bite.as_ref().or(self.units[b].bite.as_ref()) }
    fn meets(&self, u: usize, from: Vec3, o: usize, d: Vec3, upto: f64) -> bool {
        if self.boxes[u].is_empty() || self.boxes[o].is_empty() || clear(&moved(&self.boxes[u], from), &self.boxes[o], d) <= 0.0 { return false; }
        let here = from == Vec3::ZERO;
        let (was, touch) = if here { (self.was(u, o), self.near[u].contains(&o)) } else { (0.0, false) };
        self.units[u].bodies.iter().any(|p| { let p = Body { skin: p.skin.clone(), place: p.place.then(&Transform::translation(from)) }; self.units[o].bodies.iter().any(|q| clash(&p, q, d, upto, was, touch, self.bite(u, o)).is_some()) })
    }
    fn deeper(&self, u: usize, o: usize, by: Vec3, d: Vec3) -> bool { self.units[u].bodies.iter().any(|p| self.units[o].bodies.iter().any(|q| moved(&p.bounds(), by).intersects(&q.bounds()) && deeper(p, q, by, self.was(u, o), self.bite(u, o), d))) }
}

impl World {
    pub fn new(units: Vec<Unit>) -> Self {
        let n = units.len();
        let boxes: Vec<Aabb3> = units.iter().map(|u| u.bodies.iter().fold(Aabb3::EMPTY, |b, q| b.union(q.bounds()))).collect();
        let all = boxes.iter().fold(Aabb3::EMPTY, |a, b| a.union(*b));
        let size = if all.is_empty() { 1.0 } else { all.size().norm().max(1.0) };
        let grown = |b: &Aabb3| Aabb3 { min: b.min - Vec3::new(TOUCH, TOUCH, TOUCH), max: b.max + Vec3::new(TOUCH, TOUCH, TOUCH) };
        let pairs: Vec<(usize, usize)> = (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j))).filter(|(i, j)| !boxes[*i].is_empty() && !boxes[*j].is_empty() && grown(&boxes[*i]).intersects(&boxes[*j])).collect();
        let found: Vec<(usize, usize, Option<f64>, bool)> = pairs.par_iter().map(|&(i, j)| {
            let (mut deep, mut near): (Option<f64>, bool) = (None, false);
            for a in &units[i].bodies { for b in &units[j].bodies {
                if !grown(&a.bounds()).intersects(&b.bounds()) { continue; }
                if let Some((d, _)) = a.depth(b, Vec3::ZERO, false) { deep = Some(deep.map_or(d, |e| e.max(d))); near = true; }
                else if !near && a.skin.gap(&b.skin, &b.place.then(&a.place.inverse()), TOUCH).is_some() { near = true; }
            } }
            (i, j, deep, near)
        }).collect();
        let mut near = vec![BTreeSet::new(); n];
        let mut was = HashMap::new();
        for (i, j, d, t) in found { if t { near[i].insert(j); near[j].insert(i); } if let Some(d) = d { was.insert((i, j), d); was.insert((j, i), d); } }
        // a nut that is drawn with air around the thread holds on to it all the same
        for i in (0..n).filter(|i| units[*i].nut) { let c = boxes[i].center(); for (j, b) in units.iter().enumerate().filter(|u| u.1.fix && !u.1.nut) { if boxes[j].contains(c) { let v = c - boxes[j].center(); let off = b.out.map_or_else(|| { let mut c = [v.x.abs(), v.y.abs(), v.z.abs()]; c.sort_by(f64::total_cmp); c[1] }, |o| (v - o * v.dot(o)).norm()); if off < 0.1 * { let s = boxes[i].size(); s.x.min(s.y).min(s.z) } { near[i].insert(j); near[j].insert(i); } } } }
        let atoms = Arc::new(Atoms { units: units.clone(), boxes, near, was, known: Mutex::default() });
        Self::made_of(atoms, units, (0..n).map(|i| vec![i]).collect(), size)
    }
    fn made_of(atoms: Arc<Atoms>, units: Vec<Unit>, of: Vec<Vec<usize>>, size: f64) -> Self {
        let mut to = vec![usize::MAX; atoms.units.len()];
        for (u, l) in of.iter().enumerate() { for a in l { to[*a] = u; } }
        let near = of.iter().enumerate().map(|(u, l)| l.iter().flat_map(|a| atoms.near[*a].iter().map(|b| to[*b])).filter(|b| *b != u && *b != usize::MAX).collect()).collect();
        let boxes = of.iter().map(|l| l.iter().fold(Aabb3::EMPTY, |b, a| b.union(atoms.boxes[*a]))).collect();
        Self { ways: units.iter().map(|_| OnceLock::new()).collect(), units, boxes, near, size, atoms, of, known: Mutex::default(), stuck: Mutex::default(), stop: Arc::default(), done: Arc::default() }
    }
    /// The same with some of them put together: `of` says of which old ones each is made. What was found out about them stays.
    pub fn put_together(&self, units: Vec<Unit>, of: &[Vec<usize>]) -> Self { Self::made_of(self.atoms.clone(), units, of.iter().map(|l| l.iter().flat_map(|u| self.of[*u].clone()).collect()).collect(), self.size) }
    pub fn size(&self) -> f64 { self.size }

    /// All that is in the way of a part that goes straight along `d`, whether it is there already or not.
    pub fn blockers(&self, u: usize, d: Vec3) -> Arc<Vec<usize>> {
        let k = (u, dir(d));
        if let Some(b) = self.known.lock().ok().and_then(|m| m.get(&k).cloned()) { return b; }
        let l: Vec<usize> = (0..self.units.len()).into_par_iter().filter(|o| *o != u && self.blocks(u, *o, d)).collect();
        let l = Arc::new(l);
        if let Ok(mut m) = self.known.lock() { m.insert(k, l.clone()); }
        l
    }
    fn blocks(&self, u: usize, o: usize, d: Vec3) -> bool {
        if self.boxes[u].is_empty() || self.boxes[o].is_empty() || clear(&self.boxes[u], &self.boxes[o], d) <= 0.0 { return false; }
        self.of[u].iter().any(|a| self.of[o].iter().any(|b| {
            // one that goes there is the other one that goes the other way
            let (i, j, e) = if a < b { (*a, *b, d) } else { (*b, *a, -d) };
            let k = (i, j, dir(e));
            if let Some(b) = self.atoms.known.lock().ok().and_then(|m| m.get(&k).copied()) { return b; }
            let is = self.atoms.meets(i, Vec3::ZERO, j, e, self.size * 4.0);
            if let Ok(mut m) = self.atoms.known.lock() { m.insert(k, is); }
            is
        }))
    }
    /// Whether a part that has gone `from` already runs into another one on its next piece of way.
    fn meets(&self, u: usize, from: Vec3, o: usize, d: Vec3, upto: f64) -> bool { self.of[u].iter().any(|a| self.of[o].iter().any(|b| self.atoms.meets(*a, from, *b, d, upto))) }
    /// The parts that somebody goes through who takes this way, looked at step by step and not worked out. For tests, and to be sure.
    pub fn runs_into(&self, units: &[usize], way: &Way, there: &[usize], steps: usize) -> Vec<(usize, usize, f64)> {
        let mut at = Vec3::ZERO;
        let mut out = vec![];
        for l in &way.legs {
            let long = l.norm();
            if long <= 0.0 { continue; }
            // close steps where it is still tight
            let ts: Vec<f64> = (1..=steps).map(|i| (i as f64 / steps as f64).powi(2)).collect();
            out.par_extend(units.par_iter().flat_map_iter(|u| there.iter().map(move |o| (*u, *o))).filter_map(|(u, o)| {
                ts.iter().find(|t| self.of[u].iter().any(|a| self.of[o].iter().any(|b| self.atoms.deeper(*a, *b, at + *l * **t, *l / long)))).map(|t| (u, o, t * long))
            }));
            at += *l;
        }
        out
    }

    /// Goes through a whole order step by step, as [`World::runs_into`] does. What was missed when it was worked out is known from then on,
    /// and `false` says that another order may be the better one.
    pub fn sure(&self, chapters: &[Chapter], ways: &[Vec<Vec<Way>>]) -> bool {
        let mut todo: Vec<(Vec<usize>, &Way, Vec<usize>)> = vec![];
        for (c, ws) in chapters.iter().zip(ways) {
            let mut there: Vec<usize> = vec![];
            for (p, w) in c.steps.iter().zip(ws).flat_map(|(s, w)| s.puts.iter().zip(w)) { let u = Self::units_of(chapters, *p); if !w.first && w.through.is_empty() { todo.push((u.clone(), w, there.clone())); } there.extend(u); }
        }
        let bad: Vec<(usize, usize, Vec3)> = todo.par_iter().filter(|_| !self.stopped()).flat_map_iter(|(u, w, there)| { let d = w.legs.first().and_then(|l| l.normalized()).unwrap_or(Vec3::Z); self.runs_into(u, w, there, 24).into_iter().map(move |h| (h.0, h.1, d)) }).collect();
        if let (Ok(mut m), Ok(mut k)) = (self.atoms.known.lock(), self.known.lock()) { for (u, o, d) in &bad { k.remove(&(*u, dir(*d))); k.remove(&(*o, dir(-*d))); for a in &self.of[*u] { for b in &self.of[*o] { m.insert(if a < b { (*a, *b, dir(*d)) } else { (*b, *a, dir(-*d)) }, true); } } } }
        bad.is_empty()
    }

    /// Ways that make sense for a part, the likely ones first.
    fn ways(&self, u: usize) -> &[Vec3] {
        self.ways[u].get_or_init(|| {
            let q = &self.units[u];
            if let Some(o) = q.out { return if q.fix { vec![o] } else { vec![o, -o] }; }
            let mut l: Vec<Vec3> = vec![];
            let mut put = |d: Vec3| if let Some(d) = d.normalized() && !l.iter().any(|q| q.dot(d) > 0.9999) { l.push(d); };
            for w in &q.ways { put(*w); put(-*w); }
            // a nut, a washer and a pin go along their line and nowhere else
            if q.fix && !q.ways.is_empty() { return l; }
            for d in MAIN { put(d); }
            // where its large flat faces look, and along its round ones
            let mut by: Vec<(f64, Vec3)> = vec![];
            for b in &q.bodies {
                let m = &b.skin.mesh;
                let mut add = |d: Vec3, w: f64| match by.iter_mut().find(|q| q.1.dot(d).abs() > 0.9999) { Some(q) => q.0 += w, None => if by.len() < 64 { by.push((w, d)); } };
                for t in m.tri.iter().step_by((m.tri.len() / 4000).max(1)) {
                    let f = m.v[t[0] as usize][6].to_bits() as usize;
                    let [p, q, r] = t.map(|i| m.at(i));
                    let n = (q - p).cross(r - p);
                    let w = n.norm();
                    match b.skin.under.get(f).map(|u| u.0) { Some(Under::Flat) => if let Some(n) = n.normalized() { add(b.place.direction(n), w); }, Some(Under::Cylinder { axis, .. } | Under::Cone { axis, .. }) => add(b.place.direction(axis), w), _ => {} }
                }
            }
            by.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (_, d) in by.into_iter().take(5) { put(d); put(-d); }
            l
        })
    }
    pub(crate) fn stopped(&self) -> bool { self.stop.load(Ordering::Relaxed) }
}

/// Something that moves as one while the order is looked for.
#[derive(Clone, Debug)]
struct Node { units: Vec<usize>, chapter: Option<usize>, name: String, fix: bool, key: u64 }
/// A part with what holds it, in the order in which it is put in.
struct Pack { nodes: Vec<Node>, main: Option<u64>, way: Vec3 }

/// Everything about one run of taking apart.
struct Level<'a> { w: &'a World, of: Vec<usize>, nodes: Vec<Node> }
impl Level<'_> {
    fn new<'a>(w: &'a World, nodes: Vec<Node>) -> Level<'a> { let mut l = Level { w, of: vec![usize::MAX; w.units.len()], nodes }; l.sort(); l }
    fn sort(&mut self) { self.of.fill(usize::MAX); for (i, n) in self.nodes.iter().enumerate() { for u in &n.units { self.of[*u] = i; } } }
    fn blockers(&self, n: usize, d: Vec3) -> BTreeSet<usize> { self.nodes[n].units.iter().flat_map(|u| self.w.blockers(*u, d).iter().map(|o| self.of[*o]).collect::<Vec<_>>()).filter(|o| *o != usize::MAX && *o != n).collect() }
    fn near(&self, n: usize) -> BTreeSet<usize> { self.nodes[n].units.iter().flat_map(|u| self.w.near[*u].iter().map(|o| self.of[*o])).filter(|o| *o != usize::MAX && *o != n).collect() }
    fn ways(&self, n: usize) -> Vec<Vec3> {
        let q = &self.nodes[n];
        if let [u] = q.units[..] { return self.w.ways(u).to_vec(); }
        // what was built before goes in along the joints of what is in it, or straight
        let mut l: Vec<Vec3> = vec![];
        for d in q.units.iter().flat_map(|u| self.w.units[*u].ways.iter().flat_map(|w| [*w, -*w])).chain(MAIN).filter_map(Vec3::normalized) { if l.len() < 14 && !l.iter().any(|q| q.dot(d) > 0.9999) { l.push(d); } }
        l
    }
    fn bounds(&self, n: usize) -> Aabb3 { self.nodes[n].units.iter().fold(Aabb3::EMPTY, |b, u| b.union(self.w.boxes[*u])) }
    /// Into how many pieces it falls that do not touch each other.
    fn pieces(&self, r: &BTreeSet<usize>, near: &[BTreeSet<usize>]) -> usize {
        let (mut seen, mut n) = (BTreeSet::new(), 0);
        for i in r { if !seen.insert(*i) { continue; } n += 1; let mut open = vec![*i]; while let Some(c) = open.pop() { for o in near[c].intersection(r) { if seen.insert(*o) { open.push(*o); } } } }
        n
    }
    fn nut(&self, n: usize) -> bool { matches!(self.nodes[n].units[..], [u] if self.w.units[u].nut) }
    /// A screw only leaves when its nut is off, if somebody can get at that. One that sits in a pocket under everything stays.
    fn nut_first(&self, f: usize, rest: &BTreeSet<usize>, near: &[BTreeSet<usize>]) -> Option<(usize, Vec3)> {
        if self.nut(f) { return None; }
        near[f].intersection(rest).copied().filter(|n| self.nut(*n)).find_map(|n| Some((n, self.ways(n).into_iter().find(|e| self.blockers(n, *e).intersection(rest).next().is_none())?)))
    }
    /// The screws and nuts that have to go before something can go along `d`, in the order in which they go. None if something else is in the way.
    fn frees(&self, p: usize, d: Vec3, r: &BTreeSet<usize>, near: &[BTreeSet<usize>], strict: bool) -> Option<Vec<(usize, Vec3)>> {
        let block: BTreeSet<usize> = self.blockers(p, d).intersection(r).copied().collect();
        if block.iter().any(|b| !self.nodes[*b].fix) { return None; }
        let mut want: BTreeSet<usize> = near[p].intersection(r).copied().filter(|n| self.nodes[*n].fix).chain(block.iter().copied()).collect();
        let mut out: Vec<(usize, Vec3)> = vec![];
        let mut rest = r.clone();
        loop {
            let mut next = None;
            let mut more = BTreeSet::new();
            // the last one again and again: a screw, then its washer
            for f in want.iter().filter(|f| self.nut(**f)).chain(want.iter().filter(|f| !self.nut(**f))) {
                for e in self.ways(*f) {
                    let b: BTreeSet<usize> = self.blockers(*f, e).intersection(&rest).copied().collect();
                    if b.is_empty() { next = Some(self.nut_first(*f, &rest, near).unwrap_or((*f, e))); break; }
                    if b.iter().all(|q| self.nodes[*q].fix) { more.extend(b); }
                }
                if next.is_some() { break; }
            }
            if let Some((f, e)) = next { want.remove(&f); rest.remove(&f); out.push((f, e)); continue; }
            more.retain(|q| !want.contains(q));
            if more.is_empty() { break; }
            want.extend(more);
        }
        // one that cannot go yet stays, as long as it is not in the way
        if want.iter().any(|f| block.contains(f)) || strict && !want.is_empty() { return None; }
        Some(out)
    }
}

impl World {
    /// The whole order. `wishes` are built on their own first where that goes, the inner ones before those that hold them.
    pub fn plan(&self, name: &str, wishes: &[Wish]) -> Vec<Chapter> {
        (0..self.units.len()).into_par_iter().for_each(|u| for d in self.ways(u) { if self.stopped() { return; } self.blockers(u, *d); });
        let mut chapters = vec![];
        let mut nodes: Vec<Node> = (0..self.units.len()).map(|u| self.one(u)).collect();
        for w in wishes {
            let all: BTreeSet<usize> = w.units.iter().copied().collect();
            let (own, rest): (Vec<Node>, Vec<Node>) = nodes.into_iter().partition(|n| n.units.iter().all(|u| all.contains(u)));
            nodes = rest;
            if own.len() < 2 || !self.apart(&own.iter().flat_map(|n| n.units.iter().copied()).collect::<Vec<_>>()) { nodes.extend(own); continue; }
            nodes.push(self.build(&w.name, own, &mut chapters));
        }
        let steps = self.level(nodes, &mut chapters);
        chapters.push(Chapter { name: name.into(), steps });
        tidy(chapters)
    }
    /// Whether it makes sense to build these on their own: something that hangs together and is not only many of one.
    fn apart(&self, l: &[usize]) -> bool {
        let keys: BTreeSet<u64> = l.iter().filter(|u| !self.units[**u].fix).map(|u| self.units[*u].key).collect();
        if l.len() < 2 || keys.is_empty() || l.iter().map(|u| self.units[*u].key).collect::<BTreeSet<_>>().len() < 2 || l.len() == self.units.len() { return false; }
        let (all, mut seen, mut open): (BTreeSet<usize>, _, _) = (l.iter().copied().collect(), BTreeSet::from([l[0]]), vec![l[0]]);
        while let Some(c) = open.pop() { for o in self.near[c].intersection(&all) { if seen.insert(*o) { open.push(*o); } } }
        seen.len() == all.len()
    }
    fn one(&self, u: usize) -> Node { let q = &self.units[u]; Node { units: vec![u], chapter: None, name: q.name.clone(), fix: q.fix, key: q.key } }
    /// Works out how a few of them are built on their own, and gives the finished thing.
    fn build(&self, name: &str, nodes: Vec<Node>, chapters: &mut Vec<Chapter>) -> Node {
        let units: Vec<usize> = nodes.iter().flat_map(|n| n.units.iter().copied()).collect();
        let steps = self.level(nodes, chapters);
        chapters.push(Chapter { name: name.into(), steps });
        let mut keys: Vec<u64> = units.iter().map(|u| self.units[*u].key).collect();
        keys.sort_unstable();
        let key = keys.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, k| (h ^ k).wrapping_mul(0x100_0000_01b3));
        Node { units, chapter: Some(chapters.len() - 1), name: name.into(), fix: false, key }
    }
    fn level(&self, nodes: Vec<Node>, chapters: &mut Vec<Chapter>) -> Vec<Step> {
        let mut l = Level::new(self, nodes);
        let mut packs: Vec<Pack> = vec![];
        let mut r: BTreeSet<usize> = (0..l.nodes.len()).collect();
        let mut near: Vec<BTreeSet<usize>> = (0..l.nodes.len()).map(|n| l.near(n)).collect();
        let big = |l: &Level, n: usize| { let s = l.bounds(n); if s.is_empty() { 0.0 } else { let s = s.size(); s.x.max(0.1) * s.y.max(0.1) * s.z.max(0.1) } };
        let all = r.iter().fold(Aabb3::EMPTY, |b, n| b.union(l.bounds(*n)));
        let base = {
            let ground = |n: &usize| l.nodes[*n].units.iter().any(|u| self.units[*u].ground);
            let real: Vec<usize> = r.iter().copied().filter(|n| !l.nodes[*n].fix).collect();
            let g: Vec<usize> = real.iter().copied().filter(ground).collect();
            // where much stands on the ground, as in an opened file, the largest is the one to begin with
            let from = if g.is_empty() { real } else { g };
            let bed = |n: usize| { let s = l.bounds(n); if s.is_empty() { return 0.0; } let low = if s.min.z < all.min.z + 0.02 * all.size().z { 1.5 } else { 1.0 }; let s = s.size(); let mut s = [s.x, s.y, s.z]; s.sort_by(f64::total_cmp); low * s[1] * s[2] * (1.0 + 0.2 * near[n].iter().filter(|o| !l.nodes[**o].fix).count() as f64) };
            from.into_iter().max_by(|a, b| bed(*a).total_cmp(&bed(*b)).then(b.cmp(a)))
        };
        let largest = r.iter().map(|n| big(&l, *n)).fold(1e-9, f64::max);
        let (mut last, mut last_way) = (None, Vec3::Z);
        while !r.is_empty() && !self.stopped() {
            let real: Vec<usize> = r.iter().copied().filter(|n| !l.nodes[*n].fix && Some(*n) != base).collect();
            let was = l.pieces(&r, &near);
            // screws that hold nothing any more are laid in on their own
            let loose = nuts_first(&l, &r).into_iter().find(|n| l.nodes[*n].fix && !near[*n].intersection(&r).any(|o| !l.nodes[*o].fix) && (r.len() > 1));
            let mut best: Option<(f64, usize, Vec3, Vec<(usize, Vec3)>)> = None;
            for strict in [true, false] {
                if loose.is_some() { break; }
                for &p in &real {
                    let b = l.bounds(p);
                    let touching = near[p].intersection(&r).filter(|o| !l.nodes[**o].fix).count() as f64;
                    let same = last == Some(l.nodes[p].key);
                    for d in l.ways(p) {
                        let high = if b.is_empty() || all.is_empty() { 0.0 } else { let s = all.size() / 2.0; let h = (s.x * d.x.abs() + s.y * d.y.abs() + s.z * d.z.abs()).max(1e-6); let k = b.size() / 2.0; ((b.center() - all.center()).dot(d) + k.x * d.x.abs() + k.y * d.y.abs() + k.z * d.z.abs()) / h };
                        let from = if d.z > 0.9 { 0.0 } else if d.z < -0.5 { 2.0 } else { 1.0 };
                        let mut cost = from + if d.dot(last_way) > 0.99 { 0.0 } else { 0.7 } + 2.0 * (big(&l, p) / largest).cbrt() - high + 0.15 * touching - if same { 4.0 } else { 0.0 };
                        if best.as_ref().is_some_and(|b| b.0 <= cost) { continue; }
                        let Some(f) = l.frees(p, d, &r, &near, strict) else { continue };
                        let mut rest = r.clone();
                        rest.remove(&p);
                        for q in &f { rest.remove(&q.0); }
                        // whatever is left behind in the air would have to be held by a third hand
                        rest.retain(|n| !l.nodes[*n].fix || near[*n].iter().any(|o| *o == p) || near[*n].intersection(&r).next().is_some());
                        cost += 20.0 * l.pieces(&rest, &near).saturating_sub(was) as f64;
                        if best.as_ref().is_none_or(|b| cost < b.0) { best = Some((cost, p, d, f)); }
                    }
                }
                if best.is_some() { break; }
            }
            if let Some((_, p, d, f)) = best {
                (last, last_way) = (Some(l.nodes[p].key), d);
                r.remove(&p);
                for q in &f { r.remove(&q.0); }
                self.done.fetch_add(1 + f.len(), Ordering::Relaxed);
                packs.push(Pack { main: Some(l.nodes[p].key), way: d, nodes: [p].into_iter().chain(f.iter().rev().map(|q| q.0)).map(|n| l.nodes[n].clone()).collect() });
                continue;
            }
            // what is left without anything it could hold, or only the first part with its screws
            let free = |n: usize| l.ways(n).into_iter().find(|d| l.blockers(n, *d).intersection(&r).next().is_none());
            if let Some((n, d)) = loose.into_iter().chain(nuts_first(&l, &r).into_iter().filter(|n| l.nodes[*n].fix && real.is_empty())).find_map(|n| Some((n, free(n)?))) {
                r.remove(&n);
                self.done.fetch_add(1, Ordering::Relaxed);
                packs.push(Pack { main: None, way: d, nodes: vec![l.nodes[n].clone()] });
                continue;
            }
            if let ([], Some(b)) = (&real[..], base) && r.len() == 1 { r.remove(&b); packs.push(Pack { main: None, way: Vec3::Z, nodes: vec![l.nodes[b].clone()] }); break; }
            // round a corner
            let there = |n: usize| -> Vec<usize> { r.iter().filter(|o| **o != n).flat_map(|o| l.nodes[*o].units.iter().copied()).collect() };
            if let Some((n, w)) = real.iter().chain(loose.iter()).find_map(|&n| Some((n, self.bent(&l.nodes[n].units, &l.ways(n), &there(n))?))) {
                r.remove(&n);
                self.done.fetch_add(1, Ordering::Relaxed);
                (last, last_way) = (Some(l.nodes[n].key), w.last().normalized().unwrap_or(Vec3::Z));
                packs.push(Pack { main: Some(l.nodes[n].key), way: last_way, nodes: vec![l.nodes[n].clone()] });
                continue;
            }
            // a group that somebody made may be what holds everything up: its parts go in one by one then
            if let Some(n) = r.iter().copied().find(|n| l.nodes[*n].chapter.is_some()) {
                let old = l.nodes[n].clone();
                r.remove(&n);
                l.nodes[n].units.clear();
                for u in old.units { r.insert(l.nodes.len()); l.nodes.push(self.one(u)); }
                l.sort();
                near = (0..l.nodes.len()).map(|n| l.near(n)).collect();
                continue;
            }
            // several that can only go together are built on their own
            if let Some(g) = self.together(&l, &r, &near, base) {
                let units: Vec<usize> = g.iter().flat_map(|n| l.nodes[*n].units.clone()).collect();
                if self.apart(&units) {
                    let most = g.iter().max_by(|a, b| big(&l, **a).total_cmp(&big(&l, **b))).map_or(String::new(), |n| l.nodes[*n].name.clone());
                    let n = self.build(&format!("{most} with what is in it"), g.iter().map(|n| l.nodes[*n].clone()).collect(), chapters);
                    for i in &g { r.remove(i); l.nodes[*i].units.clear(); }
                    r.insert(l.nodes.len());
                    l.nodes.push(n);
                    l.sort();
                    near = (0..l.nodes.len()).map(|n| l.near(n)).collect();
                    continue;
                }
            }
            // nothing goes: whatever has the least in its way goes through it, and is told
            let least = |n: usize| l.ways(n).into_iter().map(|d| l.blockers(n, d).intersection(&r).copied().collect::<BTreeSet<_>>()).min_by_key(BTreeSet::len).unwrap_or_default();
            let worst = r.iter().copied().filter(|n| Some(*n) != base || r.len() == 1).map(|n| (n, least(n))).min_by_key(|q| q.1.len());
            let Some((n, held)) = worst else { break };
            if !held.is_empty() && let Ok(mut s) = self.stuck.lock() { s.push(held.iter().chain([&n]).flat_map(|n| l.nodes[*n].units.iter().copied()).collect()); }
            r.remove(&n);
            self.done.fetch_add(1, Ordering::Relaxed);
            packs.push(Pack { main: Some(l.nodes[n].key), way: Vec3::Z, nodes: vec![l.nodes[n].clone()] });
        }
        packs.reverse();
        steps(packs)
    }
    /// The smallest set of them that can leave together.
    fn together(&self, l: &Level, r: &BTreeSet<usize>, near: &[BTreeSet<usize>], base: Option<usize>) -> Option<BTreeSet<usize>> {
        let mut best: Option<BTreeSet<usize>> = None;
        let mut dirs: Vec<Vec3> = vec![];
        for d in r.iter().flat_map(|n| l.ways(*n)) { if dirs.len() < 24 && !dirs.iter().any(|q| q.dot(d) > 0.9999) { dirs.push(d); } }
        for d in dirs {
            for n in r.iter().filter(|n| Some(**n) != base) {
                let (mut set, mut open) = (BTreeSet::from([*n]), vec![*n]);
                while let Some(c) = open.pop() {
                    if best.as_ref().is_some_and(|b| b.len() <= set.len()) { break; }
                    // screws that sit in it go along
                    for o in l.blockers(c, d).into_iter().chain(near[c].iter().copied().filter(|o| l.nodes[*o].fix)) { if r.contains(&o) && set.insert(o) { open.push(o); } }
                }
                if open.is_empty() && set.len() > 1 && set.len() < r.len() && base.is_none_or(|b| !set.contains(&b)) && best.as_ref().is_none_or(|b| set.len() < b.len()) { best = Some(set); }
            }
        }
        best
    }
    /// A way of two straight pieces: first aside, then out.
    fn bent(&self, units: &[usize], ways: &[Vec3], there: &[usize]) -> Option<Way> {
        let own = units.iter().fold(Aabb3::EMPTY, |b, u| b.union(self.boxes[*u]));
        if own.is_empty() { return None; }
        let free = |from: Vec3, d: Vec3, upto: f64| units.iter().all(|u| !there.par_iter().any(|o| self.meets(*u, from, *o, d, upto)));
        for d in ways.iter().take(12) {
            // stops where something beside it ends
            let along = |b: &Aabb3| { let (c, h) = (b.center().dot(*d), b.size() / 2.0); let r = h.x * d.x.abs() + h.y * d.y.abs() + h.z * d.z.abs(); (c - r, c + r) };
            let me = along(&own);
            let mut stops: Vec<f64> = there.iter().flat_map(|o| &self.units[*o].bodies).flat_map(|b| { let b = along(&b.bounds()); [b.1 - me.0 + 0.05, b.0 - me.1 - 0.05] }).filter(|s| *s > 0.05).collect();
            let far = own.size();
            stops.extend([0.05, 0.1, 0.25, 0.5, 1.0].map(|k| k * (far.x * d.x.abs() + far.y * d.y.abs() + far.z * d.z.abs())));
            stops.sort_by(f64::total_cmp);
            stops.dedup_by(|a, b| (*a - *b).abs() < 0.05);
            for s in stops.into_iter().take(24) {
                if self.stopped() { return None; }
                if !free(Vec3::ZERO, *d, s) { break; }
                for e in ways.iter().take(12).filter(|e| e.dot(*d).abs() < 0.99) { if free(*d * s, *e, self.size * 4.0) { return Some(Way { legs: vec![*d * s, *e * self.out(&moved(&own, *d * s), there, *e)], ..Way::default() }); } }
            }
        }
        None
    }
    /// Whether something still lies on what it touches after its first millimetre.
    fn slides(&self, units: &[usize], there: &[usize], d: Vec3) -> bool {
        units.iter().any(|u| there.iter().filter(|o| self.near[*u].contains(o)).any(|o| self.of[*u].iter().any(|a| self.of[*o].iter().any(|b| self.atoms.units[*a].bodies.iter().any(|p| self.atoms.units[*b].bodies.iter().any(|q| {
            let at = p.place.then(&Transform::translation(d));
            p.skin.gap(&q.skin, &q.place.then(&at.inverse()), 0.4).is_some()
        }))))))
    }
    /// So far along `d` until it stands free, with a little air.
    fn out(&self, own: &Aabb3, there: &[usize], d: Vec3) -> f64 { there.iter().map(|o| clear(own, &self.boxes[*o], d)).fold(0.0, f64::max) + self.size * 0.04 }

    /// Sets of parts that no straight way leads apart, as they are drawn: a rivet, a bearing, something that is bought ready made. They are
    /// found by [`World::plan`]. Whoever builds has them in the hand as one piece.
    pub fn stuck(&self) -> Vec<BTreeSet<usize>> {
        let mut out: Vec<BTreeSet<usize>> = vec![];
        for mut s in self.stuck.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default() {
            while let Some(i) = out.iter().position(|q| !q.is_disjoint(&s)) { s.extend(out.swap_remove(i)); }
            out.push(s);
        }
        out.sort();
        out
    }
    /// Everything that is in something that is put in.
    pub fn units_of(chapters: &[Chapter], p: Put) -> Vec<usize> { match p { Put::Unit(u) => vec![u], Put::Chapter(c) => chapters.get(c).map_or(vec![], |c| c.steps.iter().flat_map(|s| &s.puts).flat_map(|p| Self::units_of(chapters, *p)).collect()) } }
    /// Whether these can come to their place along one straight line while the others are there.
    pub fn straight(&self, units: &[usize], there: &[usize]) -> bool {
        let there: BTreeSet<usize> = there.iter().copied().collect();
        Level::new(self, vec![Node { units: units.to_vec(), chapter: None, name: String::new(), fix: false, key: 0 }]).ways(0).into_iter().any(|d| units.iter().all(|u| !self.blockers(*u, d).iter().any(|b| there.contains(b))))
    }
    /// The way in for everything in an order as it is told, whoever made it: by chapter, step and what is put in there.
    pub fn follow(&self, chapters: &[Chapter]) -> Vec<Vec<Vec<Way>>> { (0..chapters.len()).map(|c| self.follow_one(chapters, c)).collect() }
    pub fn follow_one(&self, chapters: &[Chapter], c: usize) -> Vec<Vec<Way>> {
        let mut there: Vec<usize> = vec![];
        let mut last: BTreeMap<u64, Vec3> = BTreeMap::new();
        let mut before = Vec3::Z;
        chapters[c].steps.iter().map(|s| s.puts.iter().map(|p| {
            let units = Self::units_of(chapters, *p);
            let own = units.iter().fold(Aabb3::EMPTY, |b, u| b.union(self.boxes[*u]));
            if there.is_empty() || own.is_empty() || self.stopped() { there.extend(units); return Way { first: true, ..Way::default() }; }
            let node = Level::new(self, vec![Node { units: units.clone(), chapter: None, name: String::new(), fix: false, key: 0 }]);
            let key = if let Put::Unit(u) = p { self.units[*u].key } else { 0 };
            let ways = node.ways(0);
            let blocks = |d: Vec3| { let b: BTreeSet<usize> = units.iter().flat_map(|u| self.blockers(*u, d).iter().copied().collect::<Vec<_>>()).collect(); there.iter().copied().filter(|t| b.contains(t)).collect::<Vec<_>>() };
            let cost = |d: &Vec3| (if d.z > 0.9 { 0.0 } else if d.z < -0.5 { 2.0 } else { 1.0 }) + if d.dot(before) > 0.99 { 0.0 } else { 0.4 } - if last.get(&key).is_some_and(|l| l.dot(*d) > 0.99) { 1.5 } else { 0.0 } + self.out(&own, &there, *d) / self.size;
            let mut order = ways.clone();
            order.sort_by(|a, b| cost(a).total_cmp(&cost(b)));
            // a hand sets something down, it does not push it along what it lies on, unless there is no other way
            let free: Vec<Vec3> = order.iter().copied().filter(|d| blocks(*d).is_empty()).collect();
            let best = if free.len() < 2 { free.first().copied() } else { free.iter().map(|d| (*d, cost(d) + if self.slides(&units, &there, *d) { 1.3 } else { 0.0 })).min_by(|a, b| a.1.total_cmp(&b.1)).map(|q| q.0) };
            let way = if let Some(d) = best { Way { legs: vec![d * self.out(&own, &there, d)], ..Way::default() } }
                else if let Some(w) = self.bent(&units, &ways, &there) { w }
                else { let (d, l) = order.iter().map(|d| (*d, blocks(*d))).min_by_key(|q| q.1.len()).unwrap_or((Vec3::Z, vec![])); Way { legs: vec![d * self.out(&own, &there, d)], through: l, first: false } };
            if let Some(d) = way.last().normalized() { last.insert(key, d); before = d; }
            there.extend(units);
            way
        }).collect()).collect()
    }
}

/// Nuts leave before the screws they are on.
fn nuts_first(l: &Level, r: &BTreeSet<usize>) -> Vec<usize> { let (mut a, b): (Vec<usize>, Vec<usize>) = r.iter().copied().partition(|n| l.nut(*n)); a.extend(b); a }
/// One page for each part with its screws, and equal ones on one page.
fn steps(packs: Vec<Pack>) -> Vec<Step> {
    let mut out: Vec<(Step, Option<u64>, Vec<u64>, Vec3)> = vec![];
    for p in packs {
        let puts: Vec<Put> = p.nodes.iter().map(|n| n.chapter.map_or_else(|| Put::Unit(n.units[0]), Put::Chapter)).collect();
        let sign: Vec<u64> = p.nodes.iter().skip(usize::from(p.main.is_some())).map(|n| n.key).collect();
        let alike = |a: &[u64], b: &[u64]| { let s = |l: &[u64]| { let mut l = l.to_vec(); l.sort_unstable(); l }; s(a) == s(b) };
        let n = out.len();
        if n > 1 && let Some(l) = out.last_mut() {
            // more of the same, or screws alone that go with what was put in just before
            let loose = p.main.is_none();
            if (l.1 == p.main && !loose && alike(&l.2, &sign)) || (loose && l.1.is_none() && (l.2.iter().any(|k| sign.contains(k)) || l.0.puts.len() < 12 && l.2.iter().collect::<BTreeSet<_>>().len() < 4)) || (loose && l.1.is_some() && p.nodes.iter().all(|n| n.fix)) { l.0.puts.extend(puts); if loose { l.2.extend(sign); } continue; }
        }
        out.push((Step { puts }, p.main, sign, p.way));
    }
    out.into_iter().map(|s| s.0).collect()
}
/// Leaves out what nobody uses, and puts each chapter before the one that needs it.
fn tidy(l: Vec<Chapter>) -> Vec<Chapter> {
    fn go(l: &[Chapter], c: usize, order: &mut Vec<usize>) { if order.contains(&c) { return; } for p in l[c].steps.iter().flat_map(|s| &s.puts) { if let Put::Chapter(k) = p { go(l, *k, order); } } order.push(c); }
    let mut order = vec![];
    if !l.is_empty() { go(&l, l.len() - 1, &mut order); }
    order.iter().map(|c| { let mut q = l[*c].clone(); for s in &mut q.steps { for p in &mut s.puts { if let Put::Chapter(k) = p { *k = order.iter().position(|o| o == k).unwrap_or(0); } } } q }).collect()
}

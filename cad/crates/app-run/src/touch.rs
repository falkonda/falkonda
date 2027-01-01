//! Parts that push each other, lie on each other, and carry each other along.
//!
//! Joints stay as exact as they are without this: a contact only adds what one point of a part does to a point of another. It is found
//! before they touch, so nothing has to sink in first. A step ends with speeds at which nothing comes further than to where they touch,
//! and with friction as it is: what sticks does not creep, and what slides does not get lighter by it.

use crate::machine::{Halves, Machine, Whole, dot};
use crate::near::{self, Near, Shape, What};
use crate::weight::Weight;
use app_joint::{Assembly, CompId, Place, Swing, Vec3};
use std::collections::HashMap;
use std::sync::Arc;

/// Something with a surface that others run against.
#[derive(Clone, Debug)]
pub struct Thing {
    /// Whose it is. [`CompId::GROUND`] for what belongs to nobody and stands still, such as a floor.
    pub comp: CompId,
    /// Its surface in mm, as seen from the component.
    pub shape: Arc<Shape>,
    /// How well it grips: the friction between two parts of its kind, 0 for none.
    pub grip: f64,
    /// How much of its speed it has after it fell on its own kind, from 0 to 1.
    pub bounce: f64,
}
/// What is of note about the parts that can touch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    /// They stand in each other already, or a joint or gears hold them together right where they touch. They go on without pushing.
    pub through: Vec<[CompId; 2]>,
    /// Of those the ones that no joint has to do with: mostly a mistake in the design.
    pub clash: Vec<[CompId; 2]>,
    /// Meant to be loose, but a joint holds it, or it weighs nothing.
    pub fast: Vec<CompId>,
}
/// Two parts that push each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push { pub parts: [CompId; 2], pub at: Vec3, /** On the second part, in N. The first one feels the opposite. */ pub force: Vec3 }

/// Places are looked for this much further than anything gets in the step, in mm.
const AHEAD: f64 = 0.05;
/// So many places of two parts count.
const MOST: usize = 12;
/// Two parts that have moved less against each other, as a part of their size, still touch at the same places.
const SAME: f64 = 1e-5;
/// How much of what has sunk in comes out in one step, and how fast at most, in m/s.
const BACK: f64 = 0.2;
const BACK_SPEED: f64 = 0.05;
/// Slower than this nothing jumps back, in m/s.
const SOFT: f64 = 0.02;
/// How often all contacts are gone through at most, and what difference in speed is none, in m/s.
const ROUND: usize = 12;
const ROUNDS: usize = 400;
/// The same for working out all of them at once, and for how many numbers that is worth it.
const NEWTON: usize = 8;
const PULLS: usize = 100;
/// So few contacts are cheap enough to get exact.
const FEW: usize = 12;
fn fine(many: usize) -> f64 { if many > FEW { FINE } else { 0.01 * FINE } }
const LARGE: usize = 360;
const FINE: f64 = 1e-7;
/// What a shaft that cannot get on seems to weigh, as many times as it does when it can.
const STUCK: f64 = 1e4;

struct Solid { of: Thing, body: usize, rel: Place, /** Its middle in the body, and how far it reaches from there, in mm. */ middle: Vec3, far: f64 }
/// Something that hangs on nothing, and all that is joined to it.
struct Root { body: usize, /** Its middle, seen from it, in mm. */ c: Vec3, at: Place, /** In m/s and radians/s. */ v: Vec3, w: Vec3, /** Nothing is joined to it. */ alone: bool }
/// What a contact was like in the last step, to begin with in the next one.
struct Was { pair: (u32, u32), at: Vec3, push: Vec3 }

pub(crate) struct Touch {
    solids: Vec<Solid>,
    /// Those that have numbers hanging on them come first.
    roots: Vec<Root>,
    /// For each body its root in `roots`, or as many as there are.
    root_of: Vec<usize>,
    skip: std::collections::HashSet<(u32, u32)>,
    /// Where pairs were near each other when they were last looked at.
    known: HashMap<(u32, u32), Known>,
    was: Vec<Was>,
    /// What has been found out about this moment.
    now: Option<Now>,
    pub pushes: Vec<Push>,
}
/// How the second of two parts stood as seen from the first, how far around it was looked, and what was found, as seen from the first.
struct Known { rel: Stand, reach: f64, near: Vec<Near> }
type Stand = ([f64; 9], [f64; 3]);
struct Now { mass: Vec<f64>, load: Vec<f64>, hits: Vec<Hit>, /** For each that is alone: its mass, what a turn takes and gives, what moves it. */ lone: Vec<Lone> }
#[derive(Clone, Copy)]
struct Lone { light: f64, turns: [Vec3; 3], free: [f64; 6] }

/// One place where two parts are near each other, or a number that is near its end.
#[derive(Clone)]
struct Hit {
    pair: (u32, u32),
    at: Vec3,
    /// The way from the first to the second, and two ways square to it.
    axes: [Vec3; 3],
    /// How fast the second one leaves the first along each of them: by all numbers that are tied together, and by those that are alone.
    dense: Vec<f64>,
    lone: [(usize, [[f64; 6]; 3]); 2],
    /// Along the first way they may come so much nearer, in m/s.
    room: f64,
    grip: f64,
    bounce: f64,
    push: [f64; 3],
}
const NOBODY: usize = usize::MAX;

impl Machine {
    /// Lets these parts push each other from now on. `loose` ones fall if nothing holds them: whatever no joint ties to the ground.
    /// Everything else that has no joint stands still.
    pub fn touch(&mut self, a: &Assembly, things: Vec<Thing>, loose: &[CompId]) -> Told {
        let mut told = Told::default();
        let many = self.ride.bodies();
        let mut roots: Vec<Root> = vec![];
        for c in loose {
            let body = self.ride.body(a, *c);
            let Some(r) = body.map(|b| self.ride.root(b)).filter(|r| *r > 0) else { told.fast.push(*c); continue };
            if roots.iter().any(|o| o.body == r) { continue; }
            let its: Vec<usize> = (0..many).filter(|b| self.ride.root(*b) == r).collect();
            let grams = |b: usize| self.heavy.get(b).map_or(0.0, |w| w.grams);
            if !(grams(r) > 0.0) { told.fast.push(*c); continue; }
            roots.push(Root { body: r, c: self.heavy[r].middle, at: self.ride.stands(r), v: Vec3::ZERO, w: Vec3::ZERO, alone: its.len() == 1 });
        }
        roots.sort_by_key(|r| r.alone);
        let root_of = (0..many).map(|b| { let r = self.ride.root(b); roots.iter().position(|o| o.body == r).unwrap_or(roots.len()) }).collect();
        let solids: Vec<Solid> = things.into_iter().filter_map(|of| {
            let (body, rel) = if of.comp == CompId::GROUND { (0, Place::HOME) } else { (self.ride.body(a, of.comp)?, self.ride.inside(a, of.comp)?) };
            let n = of.shape.node.first()?;
            let (middle, far) = (rel.point(n.middle.into_vec()), 0.5 * of.shape.size + of.shape.radius);
            Some(Solid { of, body, rel, middle, far })
        }).collect();
        // what never moves does not push what never moves either
        let n = self.at.len();
        let still = |s: &Swing| s.turn == Vec3::ZERO && s.slide == Vec3::ZERO;
        let mut moves: Vec<bool> = (0..many).map(|b| roots.iter().any(|r| r.body == self.ride.root(b))).collect();
        for i in 0..n { let mut r = vec![0.0; n]; r[i] = 1.0; for (m, s) in moves.iter_mut().zip(self.swings(&r)) { *m |= !still(&s); } }
        // what belongs together and is close where it does: gears, a pin in its hole
        let tied = self.ride.tied();
        let mut skip = std::collections::HashSet::new();
        for i in 0..solids.len() {
            for j in i + 1..solids.len() {
                let (x, y) = (&solids[i], &solids[j]);
                if x.body == y.body || !moves[x.body] && !moves[y.body] { continue; }
                let bodies = [x.body.min(y.body), x.body.max(y.body)];
                let held = tied.binary_search(&bodies).is_ok();
                let reach = if held { 0.01 * x.of.shape.size.min(y.of.shape.size) } else { 0.0 };
                let (p, q) = (self.ride.stands(x.body), self.ride.stands(y.body));
                if p.point(x.middle).dist(q.point(y.middle)) > x.far + y.far + reach { continue; }
                let (p, q) = (x.rel.then(&p).table(), y.rel.then(&q).table());
                if near::stands_in(&x.of.shape, p, &y.of.shape, q) || held && !near::near(&x.of.shape, p, &y.of.shape, q, reach, 1).is_empty() {
                    skip.insert((i as u32, j as u32));
                    told.through.push([x.of.comp, y.of.comp]);
                    if !held { told.clash.push([x.of.comp, y.of.comp]); }
                }
            }
        }
        self.touch = Some(Touch { solids, roots, root_of, skip, known: HashMap::new(), was: vec![], now: None, pushes: vec![] });
        told
    }
    /// Who pushes whom, and how hard, in the last step.
    pub fn pushes(&self) -> &[Push] { self.touch.as_ref().map_or(&[], |t| &t.pushes) }
    /// How many numbers there are, with six for each root that others hang on.
    pub(crate) fn wide(&self) -> usize { self.at.len() + self.touch.as_ref().map_or(0, |t| 6 * t.roots.iter().filter(|r| !r.alone).count()) }
    /// The speeds of all of them.
    pub(crate) fn rates(&self) -> Vec<f64> {
        let mut u = self.speed.clone();
        for r in self.touch.iter().flat_map(|t| &t.roots).filter(|r| !r.alone) { u.extend([r.v.x, r.v.y, r.v.z, r.w.x, r.w.y, r.w.z]); }
        u
    }
    /// The same as places, a moment later.
    pub(crate) fn later(&mut self, to: &[f64], h: f64) -> bool {
        let Some(t) = &self.touch else { return self.ride.take(to) };
        let moved: Vec<(usize, Place)> = t.roots.iter().filter(|r| !r.alone).map(|r| (r.body, r.gone(h))).collect();
        if !moved.is_empty() { self.ride.put(moved); }
        self.ride.take(to)
    }
    /// How every body goes when the wide numbers go like this.
    pub(crate) fn flows(&mut self, rates: &[f64]) -> Vec<Swing> {
        let n = self.at.len();
        let mut s = self.swings(&rates[..n]);
        if let Some(t) = &self.touch {
            for (i, r) in t.roots.iter().enumerate().take_while(|(_, r)| !r.alone) {
                let u = &rates[n + 6 * i..n + 6 * i + 6];
                if u.iter().all(|u| *u == 0.0) { continue; }
                // where it is as [`Machine::later`] left it
                let w = Vec3::new(u[3], u[4], u[5]);
                let more = Swing { turn: w, slide: Vec3::new(u[0], u[1], u[2]) * 1e3 - w.cross(self.ride.stands(r.body).point(r.c)) };
                for (s, _) in s.iter_mut().zip(&t.root_of).filter(|(_, k)| **k == i) { s.turn = s.turn + more.turn; s.slide = s.slide + more.slide; }
            }
        }
        s
    }
    /// It moves by itself, whatever the joints do.
    pub(crate) fn alone(&self, body: usize) -> bool { self.touch.as_ref().is_some_and(|t| t.roots.get(t.root_of[body]).is_some_and(|r| r.alone)) }
    /// How fast a body goes that is alone.
    pub(crate) fn lone(&self, body: usize) -> Option<Swing> { let t = self.touch.as_ref()?; t.roots.get(t.root_of[body]).filter(|r| r.alone).map(|r| r.swing(r.v, r.w)) }
    /// How fast the quickest turns, in radians a second.
    pub fn pace(&self) -> f64 { self.speed.iter().map(|v| v.abs()).chain(self.touch.iter().flat_map(|t| &t.roots).map(|r| r.w.norm())).fold(0.0, f64::max) }
    /// Stops all loose things where they are, or lets them go like this: m/s and radians/s.
    pub fn throw(&mut self, a: &Assembly, c: CompId, v: Vec3, w: Vec3) -> bool {
        let Some(b) = self.ride.body(a, c) else { return false };
        let Some(t) = &mut self.touch else { return false };
        t.now = None;
        t.roots.get_mut(t.root_of[b]).map(|r| (r.v, r.w) = (v, w)).is_some()
    }

    /// Finds out all about this moment.
    fn see(&mut self, dt: f64) -> Now {
        let Whole { mass, load, each, mut bend } = self.whole();
        bend.resize(self.ride.bodies(), Swing::default());
        let (n, wide) = (self.at.len(), self.wide());
        let rates = self.rates();
        let mut go = self.flows(&rates);
        let mut known = std::mem::take(&mut self.touch.as_mut().expect("only with contacts").known);
        let t = self.touch.as_ref().expect("only with contacts");
        for (b, s) in go.iter_mut().enumerate() { if let Some(r) = t.roots.get(t.root_of[b]).filter(|r| r.alone) { *s = r.swing(r.v, r.w); bend[b].slide = -r.w.cross(r.v * 1e3); } }
        // what moves by itself: its weight, and its spin that wants to stay
        let lone = t.roots.iter().filter(|r| r.alone).map(|r| {
            let w = self.heavy[r.body].moved(&r.at);
            let kg = w.grams * 1e-3;
            // something without any extent would spin at a touch
            let small = 1e-6 * t.solids.iter().filter(|s| s.body == r.body).map(|s| s.far).fold(1.0, f64::max).powi(2) * w.grams;
            let table = |v: Vec3| (w.turned(v) + v * small) * 1e-9;
            let turns = inverse([table(Vec3::X), table(Vec3::Y), table(Vec3::Z)]);
            let mut f = self.pull * kg;
            let mut twist = Vec3::ZERO;
            if let Some((b, p, hand)) = self.hand && b == r.body { f = f + hand; twist = (r.at.point(p) - w.middle).cross(hand) * 1e-3; }
            // the spin, at the end of the step and not at its beginning, or it would grow by itself
            let around = |v: Vec3| v.cross(table(v)) * dt - (table(r.w - v) + twist * dt);
            let mut v = r.w;
            for _ in 0..2 {
                let miss = around(v);
                let col = |e: Vec3| table(e) + (e.cross(table(v)) + v.cross(table(e))) * dt;
                v = v - times(&inverse([col(Vec3::X), col(Vec3::Y), col(Vec3::Z)]), miss);
            }
            let go = r.v + f * (dt / kg);
            Lone { light: 1.0 / kg, turns, free: [go.x, go.y, go.z, v.x, v.y, v.z] }
        }).collect();
        // which bodies move at all
        let coupled = t.roots.iter().filter(|r| !r.alone).count();
        let moves: Vec<bool> = (0..self.ride.bodies()).map(|b| t.root_of[b] < t.roots.len() || each.iter().any(|s| s.get(b).is_some_and(|s| s.turn != Vec3::ZERO || s.slide != Vec3::ZERO))).collect();
        struct Stands { r: ([f64; 9], [f64; 3]), middle: Vec3, far: f64, fast: f64 }
        let fall = self.pull.norm() * dt;
        let at: Vec<Stands> = t.solids.iter().map(|s| {
            let p = self.ride.stands(s.body);
            let middle = p.point(s.middle);
            let fast = if moves[s.body] { (go[s.body].at(middle).norm() + go[s.body].turn.norm() * s.far) * 1.5e-3 + 2.0 * fall } else { 0.0 };
            Stands { r: s.rel.then(&p).table(), middle, far: s.far, fast }
        }).collect();
        let ahead = |s: &Stands| s.far + s.fast * dt * 1e3 + AHEAD;
        let mut order: Vec<usize> = (0..at.len()).collect();
        order.sort_by(|a, b| (at[*a].middle.x - ahead(&at[*a])).total_cmp(&(at[*b].middle.x - ahead(&at[*b]))));
        let mut hits = vec![];
        let mut room = near::Room::default();
        let mut still = HashMap::with_capacity(known.len());
        for (k, &i) in order.iter().enumerate() {
            let end = at[i].middle.x + ahead(&at[i]);
            for &j in order[k + 1..].iter().take_while(|j| at[**j].middle.x - ahead(&at[**j]) <= end) {
                let (i, j) = (i.min(j), i.max(j));
                let (x, y) = (&t.solids[i], &t.solids[j]);
                if x.body == y.body || !moves[x.body] && !moves[y.body] || at[i].middle.dist(at[j].middle) > ahead(&at[i]) + ahead(&at[j]) || t.skip.contains(&(i as u32, j as u32)) { continue; }
                let reach = (at[i].fast + at[j].fast) * dt * 1e3 + AHEAD;
                // what lies still is not looked at again
                let rel = seen(&at[i].r, &at[j].r);
                let k = match known.remove(&(i as u32, j as u32)) {
                    Some(k) if k.reach >= reach && apart(&k.rel, &rel, y.of.shape.size) < SAME * x.of.shape.size.min(y.of.shape.size) => k,
                    _ => {
                        let reach = reach + 0.2 * AHEAD;
                        let near = near::places(&x.of.shape, HOME, &y.of.shape, rel, reach, MOST, &mut room);
                        Known { rel, reach, near }
                    }
                };
                let found: Vec<Near> = k.near.iter().map(|n| n.gone(&k.rel, &rel, &at[i].r)).collect();
                still.insert((i as u32, j as u32), k);
                for hit in found {
                    let Near { at: p, normal, dist, what } = hit;
                    let (p, z) = (p.into_vec(), normal.into_vec());
                    let axes = [z, z.square(), z.cross(z.square())];
                    let mut dense = vec![0.0; 3 * wide];
                    for (c, s) in each.iter().enumerate() {
                        let v = |b: usize| s.get(b).map_or(Vec3::ZERO, |s| s.at(p) * 1e-3);
                        let v = v(y.body) - v(x.body);
                        for (r, a) in axes.iter().enumerate() { dense[r * wide + c] = v.dot(*a); }
                    }
                    let lone = [(x.body, -1.0), (y.body, 1.0)].map(|(b, s)| {
                        let k = t.root_of[b];
                        if k < coupled || k >= t.roots.len() { return (NOBODY, [[0.0; 6]; 3]); }
                        let arm = (p - t.roots[k].middle()) * 1e-3;
                        (k - coupled, axes.map(|a| { let w = arm.cross(a); [a.x, a.y, a.z, w.x, w.y, w.z].map(|v| v * s) }))
                    });
                    // what turns comes nearer on a bent way than on a straight one
                    let (gx, gy) = (&go[x.body], &go[y.body]);
                    let goes = |b: usize, p: Vec3| bend[b].at(p) + go[b].turn.cross(go[b].at(p));
                    // what is round goes as its middle does
                    let mut ends = [p - z * (x.of.shape.radius + 0.5 * dist), p + z * (y.of.shape.radius + 0.5 * dist)];
                    match what { [What::Face, _] => ends[0] = ends[1], [_, What::Face] => ends[1] = ends[0], _ => {} }
                    let w = gy.at(ends[1]) - gx.at(ends[0]);
                    let along = match what.map(|w| if let What::Side(e) = w { Some(e.into_vec()) } else { None }) {
                        // how far it slides along the one and along the other: they are not square to each other
                        [Some(e), Some(f)] if e.dot(f).abs() < 0.99 => { let (c, p, q) = (e.dot(f), w.dot(e), w.dot(f)); [e * ((p - c * q) / (1.0 - c * c)), f * ((q - c * p) / (1.0 - c * c))] }
                        [e, f] => [(e, 0), (f, 1)].map(|(e, i)| match (e, what[i]) { (Some(e), _) => e * e.dot(w), (None, What::Face) => w, _ => Vec3::ZERO }),
                    };
                    let bent = z.dot(goes(y.body, ends[1]) - goes(x.body, ends[0])) + 2.0 * (gx.turn.cross(z).dot(along[0]) + gy.turn.cross(z).dot(along[1]));
                    let bent = (0.5e-3 * bent * dt).min(0.0).max(-1e-5 * x.far.min(y.far) / dt);
                    let gap = dist * 1e-3;
                    let room = bent + if gap >= 0.0 { gap / dt } else { -(BACK * -gap / dt).min(BACK_SPEED) };
                    // what falls on it hard enough jumps back
                    let comes = (go[y.body].at(p) - go[x.body].at(p)).dot(z) * 1e-3;
                    let bounce = (x.of.bounce * y.of.bounce).max(0.0).sqrt().min(1.0);
                    let bounce = if comes < -SOFT && gap + comes * dt < 0.0 { -bounce * comes } else { 0.0 };
                    let push = t.was.iter().filter(|w| w.pair == (i as u32, j as u32)).map(|w| (w.at.dist(p), w.push)).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|w| w.0 < 1.0 + 2.0 * reach).map_or([0.0; 3], |w| axes.map(|a| a.dot(w.1)));
                    hits.push(Hit { pair: (i as u32, j as u32), at: p, axes, dense, lone, room, grip: (x.of.grip * y.of.grip).max(0.0).sqrt(), bounce, push });
                }
            }
        }
        // numbers near their ends
        if !self.stays {
            for i in self.led..n {
                for (way, gap) in [(1.0, self.at[i] - self.ends[i].0), (-1.0, self.ends[i].1 - self.at[i])] {
                    if !(gap < 0.02 + 4.0 * self.speed[i].abs() * dt) { continue; }
                    let mut dense = vec![0.0; 3 * wide];
                    dense[i] = way;
                    hits.push(Hit { pair: (u32::MAX, 2 * i as u32 + u32::from(way > 0.0)), at: Vec3::ZERO, axes: [Vec3::ZERO; 3], dense, lone: [(NOBODY, [[0.0; 6]; 3]); 2], room: gap.max(0.0) / dt, grip: 0.0, bounce: 0.0, push: [0.0; 3] });
                }
            }
        }
        self.touch.as_mut().expect("only with contacts").known = still;
        Now { mass, load, hits, lone }
    }

    /// What each led number has to bring to speed, that of its motor included, and what moves it besides its motor: with all that
    /// everything else and every contact does to it in a step of `dt`. `own` is what the motors bring along, `push` how hard they push.
    pub(crate) fn bears(&mut self, dt: f64, own: &[f64], push: &[f64]) -> Vec<(f64, f64)> {
        let mut now = self.see(dt);
        let (k, n, wide) = (self.led, self.at.len(), self.wide());
        let rates = self.rates();
        let free: Vec<usize> = (0..wide).filter(|i| *i < k || *i >= n || !self.stays).collect();
        let mut mass = now.mass.clone();
        for i in 0..k { mass[i * wide + i] += own[i]; }
        let load: Vec<f64> = free.iter().map(|&i| now.load[i] + push.get(i).filter(|_| i < k).unwrap_or(&0.0)).collect();
        let u: Vec<f64> = free.iter().map(|&i| rates[i]).collect();
        // A shaft gets as far as its speed in the middle of the step takes it, not at the end. So it brakes early enough to stand still
        // right where they touch
        let mut hits = now.hits.clone();
        for h in &mut hits { if h.room > 0.0 { h.room = (h.room + 0.5 * dot(&h.dense[..k], &rates[..k]).min(0.0)).max(0.0); } }
        let mut sys = System::new(&mass, wide, &free, &now.lone, &hits, &[]);
        let start = sys.start(&u, &load, dt);
        let (after, _) = sys.settle(&start);
        sys.keep(&mut now.hits);
        let touched = sys.rows.iter().any(|r| r.push[0] > 0.0 && r.dense.iter().any(|v| *v != 0.0));
        let out = (0..k).map(|i| {
            let mut e = vec![0.0; free.len()];
            e[i] = 1.0;
            sys.mass.solve(&mut e);
            let light = 1.0 / e[i];
            let mut whole = light;
            if touched {
                // it goes on being pushed as it is, and a little more
                let more = 1e-3 * if push[i] < 0.0 { -1.0 } else { 1.0 };
                let mut s = start.clone();
                for (s, e) in s.0.iter_mut().zip(&e) { *s += e * light * more; }
                let mut sys = sys.clone();
                let gives = (sys.settle(&s).0[i] - after[i]) / more;
                whole = light / gives.clamp(1.0 / STUCK, 1.0);
            }
            (whole, whole * (after[i] - u[i]) / dt - push[i])
        }).collect();
        self.touch.as_mut().expect("only with contacts").now = Some(now);
        out
    }

    /// Moves everything that is not led for a moment, and gives where the numbers are then.
    pub(crate) fn push_on(&mut self, dt: f64, to: &[(f64, f64)]) -> Vec<f64> {
        let known = self.touch.as_mut().and_then(|t| t.now.take());
        let mut now = match known { Some(n) => n, None => self.see(dt) };
        let (k, n, wide) = (self.led, self.at.len(), self.wide());
        let rates = self.rates();
        let free: Vec<usize> = (k..wide).filter(|i| *i >= n || !self.stays).collect();
        let gain: Vec<f64> = (0..k).map(|i| (to[i].1 - self.speed[i]) / dt).collect();
        let load: Vec<f64> = free.iter().map(|&i| now.load[i] - (0..k).map(|j| now.mass[i * wide + j] * gain[j]).sum::<f64>()).collect();
        let u: Vec<f64> = free.iter().map(|&i| rates[i]).collect();
        // how far they really get, or what they push would fall behind
        let led: Vec<f64> = to.iter().zip(&self.at).map(|(t, q)| (t.0 - q) / dt).collect();
        let mut sys = System::new(&now.mass, wide, &free, &now.lone, &now.hits, &led);
        let start = sys.start(&u, &load, dt);
        let (u, s) = sys.settle(&start);
        sys.keep(&mut now.hits);
        let mut next = self.at.clone();
        for (&i, v) in free.iter().zip(&u).filter(|(i, _)| **i < n) {
            next[i] = (self.at[i] + v * dt).clamp(self.ends[i].0, self.ends[i].1);
            self.speed[i] = *v;
        }
        let t = self.touch.as_mut().expect("only with contacts");
        let coupled = t.roots.iter().filter(|r| !r.alone).count();
        let mut put = vec![];
        for (i, r) in t.roots.iter_mut().enumerate() {
            let (g, hit): ([f64; 6], bool) = if i < coupled { let at = free.len() - 6 * (coupled - i); (std::array::from_fn(|c| u[at + c]), true) } else {
                (s[i - coupled], now.hits.iter().any(|h| h.push[0] > 0.0 && h.lone.iter().any(|l| l.0 == i - coupled)))
            };
            let was = r.v;
            (r.v, r.w) = (Vec3::new(g[0], g[1], g[2]), Vec3::new(g[3], g[4], g[5]));
            // what flies freely goes along its parabola exactly
            let mean = if hit { r.v } else { (was + r.v) * 0.5 };
            r.at = r.moved(mean, r.w, dt);
            put.push((r.body, r.at));
        }
        self.ride.put(put);
        t.was = now.hits.iter().filter(|h| h.pair.0 != u32::MAX).map(|h| Was { pair: h.pair, at: h.at, push: h.force() }).collect();
        t.pushes = now.hits.iter().filter(|h| h.push[0] > 0.0 && h.pair.0 != u32::MAX).map(|h| Push { parts: [t.solids[h.pair.0 as usize].of.comp, t.solids[h.pair.1 as usize].of.comp], at: h.at, force: h.force() / dt }).collect();
        next
    }
    /// What everything that is alone has in it, in joules.
    pub(crate) fn lone_energy(&self) -> f64 {
        self.touch.iter().flat_map(|t| &t.roots).filter(|r| r.alone).map(|r| {
            let w = self.heavy[r.body].moved(&r.at);
            0.5e-3 * w.grams * r.v.dot(r.v) + 0.5e-9 * r.w.dot(w.turned(r.w)) - w.grams * 1e-6 * self.pull.dot(w.middle)
        }).sum()
    }
}

impl Root {
    fn middle(&self) -> Vec3 { self.at.point(self.c) }
    fn swing(&self, v: Vec3, w: Vec3) -> Swing { Swing { turn: w, slide: v * 1e3 - w.cross(self.middle()) } }
    fn moved(&self, v: Vec3, w: Vec3, h: f64) -> Place {
        let c = self.middle() + v * (h * 1e3);
        let turn = Place::turned(Vec3::ZERO, w, (w.norm() * h).to_degrees()).map_or(self.at.turn, |t| Place { turn: self.at.turn, at: Vec3::ZERO }.then(&t).turn);
        let p = Place { turn, at: Vec3::ZERO };
        Place { at: c - p.point(self.c), ..p }
    }
    fn gone(&self, h: f64) -> Place { self.moved(self.v, self.w, h) }
}
impl Hit { fn force(&self) -> Vec3 { self.axes[0] * self.push[0] + self.axes[1] * self.push[1] + self.axes[2] * self.push[2] } }

/// A contact ready to be worked out: by the numbers that are free.
#[derive(Clone)]
struct Row {
    hit: usize,
    /// How fast it opens and slides by each free number, and what each number gains by a push.
    dense: Vec<f64>,
    gain: Vec<f64>,
    lone: [(usize, [[f64; 6]; 3], [[f64; 6]; 3]); 2],
    /// What it gains itself by a push along each way.
    d: [[f64; 3]; 3],
    /// What is added to its speed: the room that is left, and what led numbers do.
    base: [f64; 3],
    grip: f64,
    push: [f64; 3],
}
type Speeds = (Vec<f64>, Vec<[f64; 6]>);
#[derive(Clone)]
struct System { mass: Halves, n: usize, rows: Vec<Row>, lone: Vec<Lone> }

impl System {
    fn new(mass: &[f64], wide: usize, free: &[usize], lone: &[Lone], hits: &[Hit], led: &[f64]) -> Self {
        let n = free.len();
        let table = |more: f64| -> Vec<f64> { free.iter().flat_map(|&i| free.iter().map(move |&j| mass[i * wide + j] + if i == j { more } else { 0.0 })).collect() };
        let most = free.iter().map(|&i| mass[i * wide + i]).fold(1e-12, f64::max);
        let halves = [0.0, 1e-12, 1e-9, 1e-6, 1.0].iter().find_map(|k| Halves::new(table(k * most), n)).unwrap_or_else(|| Halves::one(n));
        let rows = hits.iter().enumerate().filter_map(|(hit, h)| {
            let dense: Vec<f64> = (0..3).flat_map(|r| free.iter().map(move |&i| h.dense[r * wide + i])).collect();
            let mut gain = dense.clone();
            if n > 0 { for r in gain.chunks_mut(n) { if r.iter().any(|v| *v != 0.0) { halves.solve(r); } } }
            let lone = h.lone.map(|(b, j)| (b, j, if b == NOBODY { j } else {
                let l = &lone[b];
                j.map(|j| { let w = times(&l.turns, Vec3::new(j[3], j[4], j[5])); [j[0] * l.light, j[1] * l.light, j[2] * l.light, w.x, w.y, w.z] })
            }));
            let mut d: [[f64; 3]; 3] = std::array::from_fn(|r| std::array::from_fn(|c| {
                dot(&dense[r * n..(r + 1) * n], &gain[c * n..(c + 1) * n]) + lone.iter().map(|(_, j, y)| dot(&j[r], &y[c])).sum::<f64>()
            }));
            // both stand still, or only the led numbers move them
            if !(d[0][0] > 1e-14) { return None; }
            for (r, d) in d.iter_mut().enumerate() { d[r] *= 1.0 + 1e-8; }
            let base = std::array::from_fn(|r| led.iter().enumerate().map(|(i, v)| h.dense[r * wide + i] * v).sum::<f64>() + if r == 0 { if h.bounce > 0.0 { -h.bounce } else { h.room } } else { 0.0 });
            Some(Row { hit, dense, gain, lone, d, base, grip: h.grip, push: h.push })
        }).collect();
        Self { mass: halves, n, rows, lone: lone.to_vec() }
    }
    /// The speeds if nothing touched.
    fn start(&self, u: &[f64], load: &[f64], dt: f64) -> Speeds {
        let mut a = load.to_vec();
        self.mass.solve(&mut a);
        (u.iter().zip(a).map(|(u, a)| u + a * dt).collect(), self.lone.iter().map(|l| l.free).collect())
    }
    fn push(&self, r: usize, by: [f64; 3], u: &mut Speeds) {
        let row = &self.rows[r];
        for (c, p) in by.iter().enumerate().filter(|(_, p)| **p != 0.0) {
            for (u, g) in u.0.iter_mut().zip(&row.gain[c * self.n..(c + 1) * self.n]) { *u += g * p; }
            for (b, _, y) in row.lone.iter().filter(|l| l.0 != NOBODY) { for (u, y) in u.1[*b].iter_mut().zip(&y[c]) { *u += y * p; } }
        }
    }
    fn speed(&self, r: usize, u: &Speeds) -> [f64; 3] {
        let row = &self.rows[r];
        std::array::from_fn(|c| row.base[c] + dot(&row.dense[c * self.n..(c + 1) * self.n], &u.0) + row.lone.iter().filter(|l| l.0 != NOBODY).map(|(b, j, _)| dot(&j[c], &u.1[*b])).sum::<f64>())
    }
    /// Works out how hard each contact pushes, beginning with how it pushed before, and gives the speeds after it.
    fn settle(&mut self, start: &Speeds) -> Speeds {
        let mut u = start.clone();
        for r in 0..self.rows.len() { self.push(r, self.rows[r].push, &mut u); }
        for set in self.sets() {
            // going round is quick where little is on top of each other. Where it takes long, all of it is worked out at once
            if self.content(&set, &u) || self.round(&set, &mut u, ROUND) { continue; }
            if 3 * set.len() > LARGE { self.round(&set, &mut u, ROUNDS); continue; }
            let g = self.table(&set);
            if self.whole(&set, &g, start, &mut u) { continue; }
            // that is good to a thousandth of a millimetre in a second at least. Mostly it gets exact from there
            if !self.pull(&set, &g, start, &mut u) { self.whole(&set, &g, start, &mut u); }
        }
        u
    }
    /// They push as in the last step, and that is still right. So what lies still costs little.
    fn content(&self, set: &[usize], u: &Speeds) -> bool {
        set.iter().all(|&r| {
            let (row, w) = (&self.rows[r], self.speed(r, u));
            let free = std::array::from_fn(|i| w[i] - dot(&row.d[i], &row.push));
            let new = cone(&row.d, free, row.grip);
            let by: [f64; 3] = std::array::from_fn(|i| new[i] - row.push[i]);
            row.d.iter().all(|d| dot(d, &by).abs() < if set.len() > FEW { 5.0 * FINE } else { fine(set.len()) })
        })
    }
    /// Contacts that have to do with each other, because they push the same things.
    fn sets(&self) -> Vec<Vec<usize>> {
        let many = self.lone.len() + 1;
        let mut up: Vec<usize> = (0..many).collect();
        fn find(up: &mut [usize], mut v: usize) -> usize { while up[v] != v { up[v] = up[up[v]]; v = up[v]; } v }
        let its = |r: &Row| { let mut on: Vec<usize> = r.lone.iter().filter(|l| l.0 != NOBODY).map(|l| l.0).collect(); if r.dense.iter().any(|v| *v != 0.0) { on.push(many - 1); } on };
        for r in &self.rows { for w in its(r).windows(2) { let (a, b) = (find(&mut up, w[0]), find(&mut up, w[1])); up[a] = b; } }
        let mut out: Vec<Vec<usize>> = vec![vec![]; many];
        for (i, r) in self.rows.iter().enumerate() { if let Some(&a) = its(r).first() { out[find(&mut up, a)].push(i); } }
        out.retain(|o| !o.is_empty());
        out
    }
    /// Goes through contacts until each is content, but not for ever: then it is `false`. What the last round gained shows the way ahead.
    fn round(&mut self, set: &[usize], u: &mut Speeds, most: usize) -> bool {
        let m = set.len();
        let (mut way, mut last) = (vec![[0.0f64; 3]; m], f64::INFINITY);
        for round in 0..most {
            let (mut off, mut all, mut steps) = (0.0f64, 0.0, vec![[0.0; 3]; m]);
            for i in 0..m {
                let i = if round % 2 == 0 { i } else { m - 1 - i };
                let r = set[i];
                let w = self.speed(r, u);
                let row = &self.rows[r];
                let old = row.push;
                let free = std::array::from_fn(|i| w[i] - dot(&row.d[i], &old));
                let new = cone(&row.d, free, row.grip);
                let by: [f64; 3] = std::array::from_fn(|i| new[i] - old[i]);
                if by == [0.0; 3] { continue; }
                for d in &row.d { let v = dot(d, &by); off = off.max(v.abs()); }
                all += (0..3).map(|i| by[i] * by[i] * row.d[i][i]).sum::<f64>();
                steps[i] = by;
                self.push(r, by, u);
                self.rows[r].push = new;
            }
            // small steps only say that it is done if they do not go on for long
            let k = if last > 0.0 && last.is_finite() { all / last } else { 0.0 };
            if off < fine(m) * (1.0 - k.min(1.0).sqrt()).max(0.05) || m == 1 && round > 1 { return true; }
            if round + 1 == most { return off < fine(m); }
            last = all;
            if !(k < 1.0) { way.fill([0.0; 3]); continue; }
            for (i, &r) in set.iter().enumerate() {
                let by: [f64; 3] = std::array::from_fn(|c| k * way[i][c]);
                for c in 0..3 { way[i][c] = by[c] + steps[i][c]; self.rows[r].push[c] += by[c]; }
                self.push(r, by, u);
            }
        }
        false
    }
    /// What each push of a set does to the speed of each of its contacts.
    fn table(&self, set: &[usize]) -> Vec<f64> {
        let m = 3 * set.len();
        // what each push does to the speed of each contact
        let mut g = vec![0.0; m * m];
        for (i, &r) in set.iter().enumerate() {
            for (j, &q) in set.iter().enumerate().skip(i) {
                let (x, y) = (&self.rows[r], &self.rows[q]);
                for a in 0..3 { for b in 0..3 {
                    let mut v = if i == j { x.d[a][b] } else { dot(&x.dense[a * self.n..(a + 1) * self.n], &y.gain[b * self.n..(b + 1) * self.n]) };
                    if i != j { for (o, j, _) in x.lone.iter().filter(|l| l.0 != NOBODY) { for (_, _, g) in y.lone.iter().filter(|l| l.0 == *o) { v += dot(&j[a], &g[b]); } } }
                    g[(3 * i + a) * m + 3 * j + b] = v;
                    g[(3 * j + b) * m + 3 * i + a] = v;
                } }
            }
        }
        g
    }
    /// Newton's way: guesses which contacts are open, which stick and which slide, works out all of them at once, and looks again.
    fn whole(&mut self, set: &[usize], g: &[f64], start: &Speeds, u: &mut Speeds) -> bool {
        let m = 3 * set.len();
        let base: Vec<f64> = set.iter().flat_map(|&r| self.speed(r, start)).collect();
        let per: Vec<[f64; 2]> = set.iter().map(|&r| { let d = &self.rows[r].d; [1.0 / d[0][0], if d[1][1] + d[2][2] > 0.0 { 2.0 / (d[1][1] + d[2][2]) } else { 0.0 }] }).collect();
        let grip: Vec<f64> = set.iter().map(|&r| self.rows[r].grip).collect();
        let speeds = |p: &[f64]| -> Vec<f64> { base.iter().zip(g.chunks(m)).map(|(b, g)| b + dot(g, p)).collect() };
        // how far the one is from being content that is furthest from it, as a speed
        let miss = |p: &[f64], w: &[f64]| (0..set.len()).map(|i| {
            let (n, [a, b]) = (3 * i, per[i]);
            let z = p[n] - a * w[n];
            if z <= 0.0 { return p[n].abs().max(p[n + 1].abs()).max(p[n + 2].abs()) / a; }
            if !(grip[i] > 0.0 && b > 0.0) { return w[n].abs(); }
            let y = [p[n + 1] - b * w[n + 1], p[n + 2] - b * w[n + 2]];
            let share = grip[i] * z / (y[0] * y[0] + y[1] * y[1]).sqrt();
            if share >= 1.0 || share.is_nan() { return w[n].abs().max(w[n + 1].abs()).max(w[n + 2].abs()); }
            w[n].abs().max((p[n + 1] - share * y[0]).abs() / b).max((p[n + 2] - share * y[1]).abs() / b)
        }).fold(0.0, f64::max);
        let mut p: Vec<f64> = set.iter().flat_map(|&r| self.rows[r].push).collect();
        let mut w = speeds(&p);
        let mut off = miss(&p, &w);
        let first = off;
        for _ in 0..NEWTON {
            if off < fine(set.len()) { break; }
            // those that are open let go. The others, and what they then have to do
            let on: Vec<usize> = (0..set.len()).filter(|&i| p[3 * i] - per[i][0] * w[3 * i] > 0.0).collect();
            let mut q = vec![0.0; m];
            for &i in &on { q[3 * i..3 * i + 3].copy_from_slice(&p[3 * i..3 * i + 3]); }
            let v = speeds(&q);
            let rows: Vec<usize> = on.iter().flat_map(|&i| if grip[i] > 0.0 && per[i][1] > 0.0 { 3 * i..3 * i + 3 } else { 3 * i..3 * i + 1 }).collect();
            let k = rows.len();
            let mut h = vec![0.0; k * k];
            let mut want = vec![0.0; k];
            for (r, &row) in rows.iter().enumerate() {
                let i = row / 3;
                let (n, [a, b]) = (3 * i, per[i]);
                let h = &mut h[r * k..(r + 1) * k];
                let mut add = |from: usize, by: f64| { for (h, &c) in h.iter_mut().zip(&rows) { *h += by * g[from * m + c]; } by * v[from] };
                let own = |c: usize| rows.binary_search(&c).ok();
                if row == n { want[r] = -add(n, a); h[r] += 1e-10; continue; }
                let y = [p[n + 1] - b * w[n + 1], p[n + 2] - b * w[n + 2]];
                let (most, long) = (grip[i] * (p[n] - a * w[n]), y[0].long(y[1]));
                if long <= most { want[r] = -add(row, b); h[r] += 1e-10; continue; }
                // it slides: as hard as it can against the way it goes, which turns with it
                let (e, x) = (y.map(|y| y / long), row - n - 1);
                let share = most / long;
                let mut now = add(n, grip[i] * a * e[x]);
                let turn: [f64; 2] = std::array::from_fn(|o| share * (f64::from(u8::from(x == o)) - e[x] * e[o]));
                for o in 0..2 { now += add(n + 1 + o, turn[o] * b); }
                for (c, by) in [(row, 1.0), (n, -grip[i] * e[x]), (n + 1, -turn[0]), (n + 2, -turn[1])] { if let Some(c) = own(c) { h[c] += by; } now += by * q[c]; }
                want[r] = -now;
            }
            let Some(by) = even(h, want) else { break };
            for (r, b) in rows.iter().zip(&by) { q[*r] += b; }
            p = q;
            w = speeds(&p);
            off = miss(&p, &w);
        }
        let done = off < fine(set.len());
        if !(off < first) { return done; }
        self.set_to(set, &p, u);
        done
    }
    /// Lets the contacts of a set push like this.
    fn set_to(&mut self, set: &[usize], p: &[f64], u: &mut Speeds) {
        for (p, &r) in p.chunks(3).zip(set) {
            let old = self.rows[r].push;
            self.push(r, std::array::from_fn(|c| p[c] - old[c]), u);
            self.rows[r].push = [p[0], p[1], p[2]];
        }
    }
    /// Slower and surer, for where many share one load: works everything out as if it did not matter how hard each may push, brings each
    /// to where it may, and lets the difference pull at the next round. (Carpentier and others, 2024: "From compliant to rigid contact".)
    fn pull(&mut self, set: &[usize], g: &[f64], start: &Speeds, u: &mut Speeds) -> bool {
        let m = 3 * set.len();
        // with all of them alike
        let k: Vec<f64> = set.iter().map(|&r| 1.0 / self.rows[r].d[0][0].sqrt()).collect();
        let grip: Vec<f64> = set.iter().map(|&r| self.rows[r].grip).collect();
        let base: Vec<f64> = set.iter().zip(&k).flat_map(|(&r, k)| self.speed(r, start).map(|w| w * k)).collect();
        let mut y: Vec<f64> = set.iter().zip(&k).flat_map(|(&r, k)| self.rows[r].push.map(|p| p / k)).collect();
        let mut x = y.clone();
        // how fast each goes as it is
        let mut z: Vec<f64> = (0..m).map(|i| base[i] + k[i / 3] * (0..m).map(|j| g[i * m + j] * k[j / 3] * y[j]).sum::<f64>()).collect();
        let halves = |r: f64| Halves::new((0..m * m).map(|i| g[i] * k[i / m / 3] * k[i % m / 3] + if i % (m + 1) == 0 { r } else { 0.0 }).collect(), m);
        let mut stiff = 0.1;
        let Some(mut solve) = halves(stiff + 1e-9) else { return false };
        let mut done = false;
        for round in 1..=PULLS {
            let mut b: Vec<f64> = (0..m).map(|i| 1e-9 * x[i] + stiff * y[i] + z[i] - base[i] - if i % 3 == 0 { grip[i / 3] * z[i + 1].long(z[i + 2]) } else { 0.0 }).collect();
            solve.solve(&mut b);
            x = b;
            let (mut far, mut slow) = (0.0f64, 0.0f64);
            for (i, &grip) in grip.iter().enumerate() {
                let to = cone_of(std::array::from_fn(|c| x[3 * i + c] - z[3 * i + c] / stiff), grip);
                for c in 0..3 {
                    let j = 3 * i + c;
                    slow = slow.max(stiff * (to[c] - y[j]).abs());
                    y[j] = to[c];
                    far = far.max((x[j] - y[j]).abs());
                    z[j] -= stiff * (x[j] - y[j]);
                }
            }
            if far.max(slow) < FINE { done = true; break; }
            if round % 20 == 0 && !(0.1..10.0).contains(&(far / slow)) {
                stiff = (stiff * (far / slow).sqrt().clamp(0.1, 10.0)).clamp(1e-6, 1e4);
                let Some(s) = halves(stiff + 1e-9) else { break };
                solve = s;
            }
        }
        let p: Vec<f64> = y.iter().enumerate().map(|(i, y)| y * k[i / 3]).collect();
        self.set_to(set, &p, u);
        done
    }
    /// Writes down how hard each contact pushes.
    fn keep(&self, hits: &mut [Hit]) { for r in &self.rows { hits[r.hit].push = r.push; } }
}

/// The nearest push that a contact may have.
fn cone_of([n, x, y]: [f64; 3], grip: f64) -> [f64; 3] {
    let t = x.long(y);
    if t <= grip * n { return [n, x, y]; }
    if grip * t <= -n { return [0.0; 3]; }
    let p = (n + grip * t) / (1.0 + grip * grip);
    let k = if t > 0.0 { grip * p / t } else { 0.0 };
    [p, k * x, k * y]
}

/// Divides by a table that is anything but even.
fn even(mut a: Vec<f64>, mut x: Vec<f64>) -> Option<Vec<f64>> {
    let n = x.len();
    for i in 0..n {
        let best = (i..n).max_by(|p, q| a[p * n + i].abs().total_cmp(&a[q * n + i].abs()))?;
        if !(a[best * n + i].abs() > 1e-300) { return None; }
        if best != i { for c in i..n { a.swap(i * n + c, best * n + c); } x.swap(i, best); }
        let (top, below) = a.split_at_mut((i + 1) * n);
        let head = &top[i * n..];
        for (r, row) in below.chunks_mut(n).enumerate() {
            let k = row[i] / head[i];
            if k == 0.0 { continue; }
            for (v, h) in row[i + 1..].iter_mut().zip(&head[i + 1..]) { *v -= k * h; }
            x[i + 1 + r] -= k * x[i];
        }
    }
    for i in (0..n).rev() { x[i] = (x[i] - dot(&a[i * n + i + 1..(i + 1) * n], &x[i + 1..])) / a[i * n + i]; }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

/// How hard one contact pushes so that it opens no slower than it may, sticks if it can, and slides against its friction if it cannot.
/// `w` is how fast it would go without any push.
fn cone(d: &[[f64; 3]; 3], w: [f64; 3], grip: f64) -> [f64; 3] {
    if w[0] >= 0.0 { return [0.0; 3]; }
    let alone = [-w[0] / d[0][0], 0.0, 0.0];
    if !(grip > 0.0) || !(d[1][1] > 0.0 && d[2][2] > 0.0) { return alone; }
    // without the first way: that one always comes out even
    let k = [d[0][1] / d[0][0], d[0][2] / d[0][0]];
    let s = [d[1][1] - k[0] * d[1][0], d[1][2] - k[1] * d[1][0], d[2][2] - k[1] * d[2][0]];
    let v = [w[1] - k[0] * w[0], w[2] - k[1] * w[0]];
    // `r` is how much it slides for each push that brakes it
    let at = |r: f64| {
        let (a, b, c) = (s[0] + r, s[1], s[2] + r);
        let det = a * c - b * b;
        let (x, y) = (-(c * v[0] - b * v[1]) / det, -(a * v[1] - b * v[0]) / det);
        let p = -(w[0] + d[0][1] * x + d[0][2] * y) / d[0][0];
        ([p, x, y], x.long(y) - grip * p)
    };
    let (stick, over) = at(0.0);
    if over <= 0.0 && stick[0] >= 0.0 { return stick; }
    let (mut lo, mut hi) = (0.0, s[0] + s[2]);
    while at(hi).1 > 0.0 { lo = hi; hi *= 16.0; if hi > 1e30 { return alone; } }
    let (mut a, mut b) = (at(lo).1, at(hi).1);
    // between the two, faster than by halves
    for i in 0..60 {
        let mid = if i % 3 == 2 { 0.5 * (lo + hi) } else { lo + (hi - lo) * a / (a - b) };
        let (p, o) = at(mid);
        if o.abs() <= 1e-13 * p[0].abs() || hi - lo <= 1e-15 * hi { return p; }
        if o > 0.0 { lo = mid; a = o; if i % 3 != 2 { b *= 0.5; } } else { hi = mid; b = o; if i % 3 != 2 { a *= 0.5; } }
    }
    at(hi).0
}

/// A table of three rows times something.
fn times(m: &[Vec3; 3], v: Vec3) -> Vec3 { Vec3::new(m[0].dot(v), m[1].dot(v), m[2].dot(v)) }
/// The inverse of a table given by its columns, as rows.
fn inverse([x, y, z]: [Vec3; 3]) -> [Vec3; 3] { let d = x.dot(y.cross(z)); [y.cross(z) / d, z.cross(x) / d, x.cross(y) / d] }

trait Turned { fn into_vec(self) -> Vec3; }
impl Turned for [f64; 3] { fn into_vec(self) -> Vec3 { Vec3::new(self[0], self[1], self[2]) } }
trait Long { fn long(self, o: Self) -> f64; }
/// The long side of a right angle, without the care that `hypot` takes with numbers nobody has here.
impl Long for f64 { fn long(self, o: Self) -> f64 { (self * self + o * o).sqrt() } }
trait Square { fn square(self) -> Vec3; }
const HOME: Stand = ([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], [0.0; 3]);
/// How the one stands as seen from the other.
fn seen(from: &Stand, of: &Stand) -> Stand {
    let (r, s) = (&from.0, &of.0);
    let t: [f64; 3] = std::array::from_fn(|i| of.1[i] - from.1[i]);
    (std::array::from_fn(|i| (0..3).map(|k| r[3 * k + i / 3] * s[3 * k + i % 3]).sum()), std::array::from_fn(|i| (0..3).map(|k| r[3 * k + i] * t[k]).sum()))
}
/// How far anything of a thing of this size has come from the one place to the other, at most.
fn apart(a: &Stand, b: &Stand, size: f64) -> f64 {
    let sum = |x: &[f64], y: &[f64]| x.iter().zip(y).map(|(x, y)| (x - y) * (x - y)).sum::<f64>().sqrt();
    sum(&a.1, &b.1) + sum(&a.0, &b.0) * size
}
trait Gone { fn gone(&self, was: &Stand, is: &Stand, to: &Stand) -> Self; }
impl Gone for Near {
    /// The same place in the world, after the second part has gone a little.
    fn gone(&self, was: &Stand, is: &Stand, to: &Stand) -> Self {
        let turn = |r: &[f64; 9], v: [f64; 3]| -> [f64; 3] { std::array::from_fn(|i| r[3 * i] * v[0] + r[3 * i + 1] * v[1] + r[3 * i + 2] * v[2]) };
        // where this point of the second one is now
        let d: [f64; 3] = std::array::from_fn(|i| self.at[i] - was.1[i]);
        let own: [f64; 3] = std::array::from_fn(|i| (0..3).map(|k| was.0[3 * k + i] * d[k]).sum());
        let now = turn(&is.0, own);
        let more: f64 = (0..3).map(|i| (now[i] + is.1[i] - self.at[i]) * self.normal[i]).sum();
        let at = turn(&to.0, self.at);
        Self { at: std::array::from_fn(|i| at[i] + to.1[i]), normal: turn(&to.0, self.normal), dist: self.dist + more, what: self.what.map(|w| if let What::Side(e) = w { What::Side(turn(&to.0, e)) } else { w }) }
    }
}
/// Some way square to it.
impl Square for Vec3 { fn square(self) -> Vec3 { let e = if self.x.abs() < 0.6 { Vec3::X } else { Vec3::Y }; self.cross(e).normalized().unwrap_or(Vec3::Z) } }
trait Table { fn table(&self) -> ([f64; 9], [f64; 3]); }
impl Table for Place {
    fn table(&self) -> ([f64; 9], [f64; 3]) {
        let (x, y, z) = (self.dir(Vec3::X), self.dir(Vec3::Y), self.dir(Vec3::Z));
        ([x.x, y.x, z.x, x.y, y.y, z.y, x.z, y.z, z.z], [self.at.x, self.at.y, self.at.z])
    }
}
/// The weight of a surface filled with something of so many grams for each cubic millimetre. `None` if it encloses nothing.
pub fn filled(s: &Shape, density: f64) -> Option<Weight> {
    let t = || s.face.iter().map(|f| f.map(|v| s.vert[v as usize].into_vec()));
    let six: f64 = t().map(|[a, b, c]| a.dot(b.cross(c))).sum();
    Weight::solid(t(), six.abs() / 6.0 * density)
}

//! Lays a flexible cable through an assembly whose parts can move: finds its way, how long it has to be, and what it does at every position.
//!
//! Each span between two points that hold it is a problem of its own, seen from the part that the first of them sits on. A span whose two ends
//! never move against each other is laid as short as it goes, clear of everything that ever comes by. A span that has to follow gets a length
//! that is enough at the widest position and is then tried at all of them, with more length, on other sides and other ways, until it is free.
use crate::chain::{Chain, Goal, Limits, Tight};
use crate::seek::{Gate, Room, seek};
use crate::world::{Stand, World, boxed};
use kern_math::{Aabb3, Point3, Transform, Vec3};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// A point that holds a cable, seen from the group it sits on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold { pub group: usize, pub p: Point3, /** Which way the cable runs there. At both ends it is the way out of the plug. */ pub way: Option<Vec3>, /** It lies on something there: the way out of that. */ pub flat: Option<Vec3> }

/// One position of all groups, and from which one it is reached.
#[derive(Clone, Debug)]
pub struct Spot { pub at: Vec<Transform>, pub from: usize }

/// All positions that are looked at. The first one is where everything begins.
#[derive(Clone, Debug)]
pub struct Moves { pub spots: Vec<Spot> }
impl Moves {
    pub fn still(at: Vec<Transform>) -> Self { Self { spots: vec![Spot { at, from: 0 }] } }
    /// One more position, reached from `from`.
    pub fn push(&mut self, at: Vec<Transform>, from: usize) -> usize { self.spots.push(Spot { at, from }); self.spots.len() - 1 }
}

/// What is asked for.
#[derive(Clone, Debug)]
pub struct Ask { pub holds: Vec<Hold>, pub limits: Limits, /** How long each span is, where somebody said so. */ pub long: Vec<Option<f64>> }

/// Something that is not as it should be, and at which position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    /** The cable is pulled: this much is missing, in mm. */ Short(f64),
    /** It runs into something, or is squeezed. */ Caught(Tight),
    /** It is nearer to something than it should be. */ Near(Tight),
    /** It is bent tighter than it may be: the radius, and where. */ Bent(f64, Point3),
    /** No way was found. */ NoWay,
}
impl Fault { fn weight(&self) -> f64 { match self { Self::NoWay => 1e6, Self::Caught(t) => 1e3 * (1.0 - t.gap.min(0.0)), Self::Short(s) => 1e3 * (1.0 + s), Self::Bent(r, _) => 100.0 + 400.0 / r.max(1.0), Self::Near(t) => 1.0 + t.lacks } } }

/// A span that was laid, seen from the group of its first hold.
#[derive(Clone, Debug)]
pub struct Span { /** The shape at each position, as far as it was looked at. */ shapes: Vec<Chain>, pub long: f64, /** Its ends move against each other. */ pub moves: bool, /** How long it has to be at least, over all positions. */ pub least: f64, /** The worst at each kind, with the number of the position. */ pub faults: Vec<(Fault, usize)>, /** The tightest bend and the smallest distance over all positions. */ pub bend: f64, pub gap: f64 }

#[derive(Clone, Debug)]
pub struct Laid { pub spans: Vec<Span>, holds: Vec<Hold>, limits: Limits, /** Which way it runs at each hold, seen from its group. */ pub ways: Vec<Vec3>, /** All groups as they were at each position. */ spots: Vec<Vec<Transform>> }

fn rel(at: &[Transform], g: usize) -> Vec<Transform> { let b = at[g].inverse(); at.iter().map(|t| t.then(&b)).collect() }
/// A place on the way from one to another. Good for small ways.
fn between(a: &Transform, b: &Transform, t: f64) -> Transform {
    let q = |m: &Transform| { let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|v| m.direction(v)); quat(x, y, z) };
    let (p, mut r) = (q(a), q(b));
    if p.iter().zip(&r).map(|(a, b)| a * b).sum::<f64>() < 0.0 { r = r.map(|v| -v); }
    let mut m: [f64; 4] = std::array::from_fn(|i| p[i] * (1.0 - t) + r[i] * t);
    let l = m.iter().map(|v| v * v).sum::<f64>().sqrt();
    m = m.map(|v| v / l);
    let [w, x, y, z] = m;
    let ax = Vec3::new(x, y, z);
    let turn = Transform::rotation(Vec3::ZERO, ax, 2.0 * ax.norm().atan2(w)).unwrap_or(Transform::IDENTITY);
    turn.then(&Transform::translation(a.point(Vec3::ZERO).lerp(b.point(Vec3::ZERO), t)))
}
fn quat(x: Vec3, y: Vec3, z: Vec3) -> [f64; 4] {
    let tr = x.x + y.y + z.z;
    let q = if tr > 0.0 { [1.0 + tr, y.z - z.y, z.x - x.z, x.y - y.x] } else if x.x > y.y && x.x > z.z { [y.z - z.y, 1.0 + x.x - y.y - z.z, x.y + y.x, x.z + z.x] } else if y.y > z.z { [z.x - x.z, x.y + y.x, 1.0 + y.y - x.x - z.z, y.z + z.y] } else { [x.y - y.x, x.z + z.x, y.z + z.y, 1.0 + z.z - x.x - y.y] };
    let l = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    q.map(|v| v / l)
}
/// How far any of these bodies goes at most.
fn went(w: &World, a: &[Transform], b: &[Transform]) -> f64 {
    let mut most = 0.0f64;
    let mut size: Vec<Aabb3> = vec![Aabb3::EMPTY; a.len()];
    for q in &w.bodies { if let Some(s) = size.get_mut(q.group) { *s = s.union(boxed(q.skin.bounds(), &q.at)); } }
    for (i, s) in size.iter().enumerate() { if !s.is_empty() { for p in app_stage::corners(*s) { most = most.max(a[i].point(p).dist(b[i].point(p))); } } }
    most
}
/// The two ends of a span in one position, seen from its first group: where, and which way the cable runs there.
type Ends = [(Point3, Vec3); 2];

/// What was found wrong so far, and the tightest bend and the smallest distance.
struct Seen { faults: Vec<(Fault, usize)>, bend: f64, gap: f64 }
impl Default for Seen { fn default() -> Self { Self { faults: vec![], bend: f64::INFINITY, gap: f64::INFINITY } } }

struct Site<'a> { /** What was spent on it, in turns of a node. */ spent: &'a AtomicU64, world: &'a World, limits: Limits, a: Hold, b: Hold, ways: [Vec3; 2], /** Seen from the first group, for each position. */ at: Vec<Vec<Transform>>, from: Vec<usize>, piece: f64, stop: &'a AtomicBool }

impl Site<'_> {
    fn ends(&self, at: &[Transform]) -> Ends { [(at[self.a.group].point(self.a.p), at[self.a.group].direction(self.ways[0])), (at[self.b.group].point(self.b.p), at[self.b.group].direction(self.ways[1]))] }
    fn region(&self, long: f64, at: &[Transform]) -> Aabb3 { let [a, b] = self.ends(at); Aabb3::from_points([a.0, b.0]).inflate(0.6 * long + 2.0 * self.limits.clear()) }
    /// Brings a chain to new ends: what is near to one end goes with it.
    fn carry(&self, c: &Chain, was: &[Transform], now: &[Transform]) -> Chain {
        let mut c = c.clone();
        let g = self.b.group;
        let go = was[g].inverse().then(&now[g]);
        let n = c.x.len() - 1;
        for (i, x) in c.x.iter_mut().enumerate() { let t = i as f64 / n as f64; let t = t * t * (3.0 - 2.0 * t); *x = x.lerp(go.point(*x), t); }
        let e = self.ends(now);
        (c.x[0], c.x[n]) = (e[0].0, e[1].0);
        c.ends = [Some(e[0].1), Some(e[1].1)];
        c
    }
    /// From one position to another, in as many steps as it takes to lose nothing on the way.
    fn follow(&self, c: &Chain, was: &[Transform], now: &[Transform], goal: Goal) -> Chain {
        let far = went(self.world, was, now).max(self.ends(was)[1].0.dist(self.ends(now)[1].0));
        if far < 1e-9 { return c.clone(); }
        let n = ((far / (2.5 * self.limits.clear())).ceil() as usize).clamp(1, 60);
        let (mut c, mut at) = (c.clone(), was.to_vec());
        let mut todo: Vec<(f64, u32)> = (1..=n).rev().map(|i| (i as f64 / n as f64, 0)).collect();
        let mut t0 = 0.0;
        while let Some((t, deep)) = todo.pop() {
            let to: Vec<Transform> = if t >= 1.0 { now.to_vec() } else { was.iter().zip(now).map(|(a, b)| between(a, b, t)).collect() };
            let region = self.region(c.length(), &to);
            let (old, new) = (self.world.stand(&at, region), self.world.stand(&to, region));
            let mut d = self.carry(&c, &at, &to);
            d.look(&self.limits, &new);
            let s = d.settle(goal, &self.limits, &new, if t >= 1.0 { 120 } else { 25 });
            self.spent.fetch_add((s.steps * d.x.len()) as u64, Ordering::Relaxed);
            if deep < 4 && c.x.iter().zip(&d.x).any(|(a, b)| new.crossed(&old, *a, *b)) { todo.extend([(t, deep + 1), (0.5 * (t0 + t), deep + 1)]); continue; }
            (c, at, t0) = (d, to, t);
            if self.stop.load(Ordering::Relaxed) { break; }
        }
        c
    }
    /// Every position in an order in which each one is next to one that came before, beginning at `first`.
    fn order(&self, first: usize) -> Vec<(usize, usize)> {
        let n = self.at.len();
        let mut next = vec![vec![]; n];
        for (i, f) in self.from.iter().enumerate() { if i != *f { next[i].push(*f); next[*f].push(i); } }
        let (mut out, mut seen, mut i) = (vec![(first, first)], vec![false; n], 0);
        seen[first] = true;
        while i < out.len() { let c = out[i].0; for k in &next[c] { if !seen[*k] { seen[*k] = true; out.push((*k, c)); } } i += 1; }
        out
    }
    /// The shape at every position, beginning with this one at `first`.
    fn all(&self, c: Chain, first: usize, goal: Goal) -> Option<Vec<Chain>> {
        let mut out: Vec<Option<Chain>> = vec![None; self.at.len()];
        out[first] = Some(c);
        for (i, f) in self.order(first).into_iter().skip(1) {
            if self.stop.load(Ordering::Relaxed) { return None; }
            out[i] = out[f].as_ref().map(|c| self.follow(c, &self.at[f], &self.at[i], goal));
        }
        out.into_iter().collect()
    }
    /// The way at one position, as short as it goes.
    fn short(&self, i: usize) -> Option<Chain> {
        let e = self.ends(&self.at[i]);
        let all = self.world.bodies.iter().fold(Aabb3::EMPTY, |b, q| b.union(boxed(q.skin.bounds(), &q.at.then(&self.at[i][q.group]))));
        let stand = self.world.stand(&self.at[i], all.union(Aabb3::from_points([e[0].0, e[1].0])).inflate(4.0 * self.limits.bend));
        self.short_in(e, &stand, all)
    }
    fn short_in(&self, e: Ends, stand: &Stand, all: Aabb3) -> Option<Chain> {
        let l = &self.limits;
        let way = seek(Gate { p: e[0].0, out: Some(e[0].1) }, Gate { p: e[1].0, out: Some(-e[1].1) }, stand, all, Room { clear: l.clear(), straight: 0.8 * l.bend })?;
        // it may have to become much longer at another position, and needs enough pieces for that
        let own = crate::chain::length(&way);
        let far = self.at.iter().map(|t| { let e = self.ends(t); 1.3 * e[0].0.dist(e[1].0) }).fold(own, f64::max);
        let mut c = Chain::along(&[way], [Some(e[0].1), Some(e[1].1)], self.piece * own / far);
        c.look(l, stand);
        c.settle(Goal::Short, l, stand, 250);
        Some(c)
    }
    /// What is wrong with it over all positions, the worst of each kind.
    fn judge(&self, shapes: &[Chain]) -> Seen { let mut s = Seen::default(); for (i, c) in shapes.iter().enumerate() { self.look(&mut s, c, i); } s }
    fn look(&self, s: &mut Seen, c: &Chain, i: usize) {
        let out = &mut s.faults;
        let mut put = |f: Fault| match out.iter_mut().find(|o| std::mem::discriminant(&o.0) == std::mem::discriminant(&f)) { Some(o) => if f.weight() > o.0.weight() || matches!((&f, &o.0), (Fault::Bent(a, _), Fault::Bent(b, _)) if a < b) { *o = (f, i); }, None => out.push((f, i)) };
        let l = &self.limits;
        let stand = self.world.stand(&self.at[i], c.bounds().inflate(l.clear()));
        let e = c.strain();
        if e > 0.004 { put(Fault::Short(e * c.length())); }
        let (r, at) = c.bend();
        s.bend = s.bend.min(r);
        if r < 0.97 * l.bend { put(Fault::Bent(r, c.x[at])); }
        if let Some(t) = c.tightest(l, &stand) {
            s.gap = s.gap.min(t.gap);
            if t.gap < -0.05 - 0.02 * l.r { put(Fault::Caught(t)); } else if t.lacks > 0.1 + 0.05 * l.gap { put(Fault::Near(t)); }
        }
    }
    /// The shape at every position and what is wrong with it. `None` as soon as it is as bad as `most`: more positions never make it better.
    fn tried(&self, c: Chain, first: usize, most: f64) -> Option<(Vec<Chain>, Seen)> {
        let mut out: Vec<Option<Chain>> = vec![None; self.at.len()];
        let mut seen = Seen::default();
        self.look(&mut seen, &c, first);
        out[first] = Some(c);
        for (i, f) in self.order(first).into_iter().skip(1) {
            if self.stop.load(Ordering::Relaxed) || score(&seen.faults) >= most { return None; }
            let c = self.follow(out[f].as_ref()?, &self.at[f], &self.at[i], Goal::Long);
            self.look(&mut seen, &c, i);
            out[i] = Some(c);
        }
        (score(&seen.faults) < most).then_some(())?;
        Some((out.into_iter().collect::<Option<_>>()?, seen))
    }
    /// The same chain with more length, which goes to one side. The sides with the most room come first.
    fn sides(&self, c: &Chain, i: usize) -> Vec<Vec3> {
        let n = c.x.len() / 2;
        let (p, w) = (c.x[n], c.way(n));
        let Some(u) = w.any_perp() else { return vec![Vec3::X] };
        let v = w.cross(u);
        let stand = self.world.stand(&self.at[i], c.bounds().inflate(3.0 * self.limits.bend));
        let mut out: Vec<(f64, Vec3)> = (0..8).map(|k| { let (s, c) = (f64::from(k) * std::f64::consts::FRAC_PI_4).sin_cos(); let d = u * c + v * s; let step = 0.6 * self.limits.clear(); let mut far = 0.0; while far < 3.0 * self.limits.bend && stand.nearest(p + d * (far + step), self.limits.clear()).is_none_or(|w| w.d >= 0.9 * self.limits.clear()) { far += step; } (far, d) }).collect();
        // of two that are equal the first one stays first
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.into_iter().map(|o| o.1).collect()
    }
    fn longer(&self, c: &Chain, i: usize, long: f64, side: Vec3) -> Chain {
        let mut c = c.clone();
        let n = c.x.len() - 1;
        let more = long - c.length();
        // shorter than its way: it is pulled, and what is missing shows as strain
        if more < 0.0 { let stand = self.world.stand(&self.at[i], c.bounds().inflate(4.0 * self.limits.clear())); c.look(&self.limits, &stand); c.set_span(0, long); c.settle(Goal::Long, &self.limits, &stand, 200); return c; }
        let lift = 0.5 * (more * c.length()).sqrt().min(c.length());
        let stand = self.world.stand(&self.at[i], c.bounds().inflate(2.0 * lift + 2.0 * self.limits.clear()));
        c.ease();
        c.look(&self.limits, &stand);
        // little by little, or it would jump through something
        let steps = ((lift / (2.0 * self.limits.clear())).ceil() as usize).clamp(2, 24);
        let from = c.length();
        for k in 1..=steps {
            let t = k as f64 / steps as f64;
            if k <= 2 { for (i, x) in c.x.iter_mut().enumerate() { let s = (std::f64::consts::PI * i as f64 / n as f64).sin(); *x = *x + side * (0.3 * self.limits.clear() * s * s); } }
            c.set_span(0, from + more * t);
            c.settle(Goal::Long, &self.limits, &stand, if k == steps { 200 } else { 25 });
        }
        c
    }
}

fn score(f: &[(Fault, usize)]) -> f64 { f.iter().map(|f| f.0.weight()).sum() }

/// No way was found: another direction at its ends would not find one either.
const LOST: u64 = WORTH + 1;
/// How much is spent on a cable before the best that was found has to do, in turns of a node: about a second.
const WORTH: u64 = 3_000_000;

/// Lays it. `None` only if somebody stopped it.
pub fn lay(world: &World, ask: &Ask, moves: &Moves, stop: &AtomicBool) -> Option<Laid> {
    let l = ask.limits;
    let at0 = &moves.spots[0].at;
    let n = ask.holds.len();
    let piece = (0.6 * l.r.max(0.25)).min(l.bend / 6.0).max(0.2);
    // which way it runs at the points that leave it open: laid through all of them at once, where everything begins
    let mut ways: Vec<Option<Vec3>> = ask.holds.iter().enumerate().map(|(i, h)| h.way.and_then(Vec3::normalized).map(|w| if i + 1 == n && n > 1 { -w } else { w })).collect();
    let open: Vec<bool> = ways.iter().map(Option::is_none).collect();
    let spot = |h: &Hold, w: Option<Vec3>| (at0[h.group].point(h.p), w.map(|w| at0[h.group].direction(w)));
    if ways.iter().any(Option::is_none) {
        let places: Vec<(Point3, Option<Vec3>)> = ask.holds.iter().zip(&ways).map(|(h, w)| spot(h, *w)).collect();
        let all = world.bodies.iter().fold(Aabb3::from_points(places.iter().map(|p| p.0)), |b, q| b.union(boxed(q.skin.bounds(), &q.at.then(&at0[q.group]))));
        let stand = world.stand(at0, all.inflate(4.0 * l.bend));
        let lines: Vec<Vec<Point3>> = places.windows(2).map(|w| seek(Gate { p: w[0].0, out: w[0].1 }, Gate { p: w[1].0, out: w[1].1.map(|v| -v) }, &stand, all, Room { clear: l.clear(), straight: 0.8 * l.bend }).unwrap_or_else(|| vec![w[0].0, w[1].0])).collect();
        let mut c = Chain::along(&lines, [places[0].1, places[n - 1].1], piece.max(crate::chain::length(&lines.concat()) / 800.0));
        c.look(&l, &stand);
        c.settle(Goal::Short, &l, &stand, 250);
        for (k, i) in c.held.iter().enumerate() { if ways[k].is_none() { let w = at0[ask.holds[k].group].inverse().direction(c.way(*i)); ways[k] = ask.holds[k].flat.and_then(Vec3::normalized).and_then(|n| (w - n * w.dot(n)).normalized()).or(w.normalized()); } }
    }
    let mut ways: Vec<Vec3> = ways.into_iter().map(|w| w.unwrap_or(Vec3::X)).collect();
    let spent = AtomicU64::new(0);
    let one = |i: usize, ways: &[Vec3], most: f64, quick: bool| {
        let (a, b) = (ask.holds[i], ask.holds[i + 1]);
        let site = Site { spent: &spent, world, limits: l, a, b, ways: [ways[i], ways[i + 1]], at: moves.spots.iter().map(|s| rel(&s.at, a.group)).collect(), from: moves.spots.iter().map(|s| s.from).collect(), piece, stop };
        site.span(ask.long.get(i).copied().flatten(), most, quick)
    };
    // other ways through a point that leaves it open, the nearest first
    let others = |k: usize, was: Vec3| {
        let mut tries: Vec<Vec3> = match ask.holds[k].flat.and_then(Vec3::normalized) {
            Some(n) => (1..12).filter_map(|i| Some(Transform::rotation(Vec3::ZERO, n, f64::from(i) * std::f64::consts::PI / 6.0)?.direction(was))).collect(),
            None => (0..27).filter(|i| *i != 13).filter_map(|i| Vec3::new(f64::from(i % 3 - 1), f64::from(i / 3 % 3 - 1), f64::from(i / 9 - 1)).normalized()).collect(),
        };
        tries.sort_by(|a, b| b.dot(was).total_cmp(&a.dot(was)));
        tries
    };
    // what stays still is quickly done. It says first which way it has to run at such a point, before anything that moves is tried from there
    let still = |i: usize| { let (a, b) = (ask.holds[i].group, ask.holds[i + 1].group); moves.spots.iter().all(|s| crate::travel::apart(&s.at[b].then(&s.at[a].inverse()), &at0[b].then(&at0[a].inverse())) < 1e-3) };
    let mut spans: Vec<Option<Span>> = vec![None; n - 1];
    for i in (0..n - 1).filter(|i| still(*i)) { spans[i] = Some(one(i, &ways, f64::INFINITY, false)?); }
    for k in (1..n - 1).filter(|k| open[*k]) {
        let beside: Vec<usize> = [k - 1, k].into_iter().filter(|i| spans[*i].is_some()).collect();
        let bad = |l: &[Option<Span>]| beside.iter().filter_map(|i| l[*i].as_ref()).map(|s| score(&s.faults)).sum::<f64>();
        let (was, mut best) = (ways[k], bad(&spans));
        if best == 0.0 { continue; }
        let mut kept = was;
        for w in others(k, was) {
            if spent.load(Ordering::Relaxed) > WORTH { break; }
            ways[k] = w;
            let mut new = spans.clone();
            for i in &beside { new[*i] = Some(one(*i, &ways, f64::INFINITY, false)?); }
            let b = bad(&new);
            if b < best { (best, kept, spans) = (b, w, new); }
            if best == 0.0 { break; }
        }
        ways[k] = kept;
    }
    spent.store(0, Ordering::Relaxed);
    for i in 0..n - 1 { if spans[i].is_none() { spans[i] = Some(one(i, &ways, f64::INFINITY, false)?); } }
    let mut spans: Vec<Span> = spans.into_iter().flatten().collect();
    spent.store(0, Ordering::Relaxed);
    // a point that lets it run as it likes may have been taken in a bad way: what is wrong beside it is tried in others, the nearest first
    for k in (0..n).filter(|k| open[*k]) {
        let beside: Vec<usize> = [k.checked_sub(1), (k < n - 1).then_some(k)].into_iter().flatten().collect();
        let mut best = beside.iter().map(|i| score(&spans[*i].faults)).sum::<f64>();
        if best == 0.0 { continue; }
        let was = ways[k];
        let mut kept = was;
        // what stays still is quickly done and tells first whether it is worth to go on
        let mut order = beside.clone();
        order.sort_by_key(|i| spans[*i].moves);
        for w in others(k, was) {
            // a point in a bad place can be bad in every way: it is not worth more than this
            if spent.load(Ordering::Relaxed) > WORTH { break; }
            ways[k] = w;
            let (mut new, mut sum) = (vec![], 0.0);
            for i in &order {
                let Some(s) = one(*i, &ways, best - sum, true) else { sum = f64::INFINITY; break };
                sum += score(&s.faults);
                new.push((*i, s));
            }
            if stop.load(Ordering::Relaxed) { return None; }
            if sum < best { (best, kept) = (sum, w); for (i, s) in new { spans[i] = s; } }
            if best == 0.0 { break; }
        }
        ways[k] = kept;
        // the best one gets everything
        if best > 0.0 && kept != was && spent.load(Ordering::Relaxed) < WORTH { for i in &beside { let most = score(&spans[*i].faults); if most > 0.0 && let Some(s) = one(*i, &ways, most, false) { spans[*i] = s; } } }
    }
    Some(Laid { spans, holds: ask.holds.clone(), limits: l, ways, spots: moves.spots.iter().map(|s| s.at.clone()).collect() })
}

impl Site<'_> {
    fn straight(&self, i: usize) -> Chain {
        let e = self.ends(&self.at[i]);
        let d = 0.33 * e[0].0.dist(e[1].0).max(1.0);
        // a smooth line that goes through everything, so that there is something to see
        let line: Vec<Point3> = (0..=24).map(|k| { let t = f64::from(k) / 24.0; let q = [e[0].0, e[0].0 + e[0].1 * d, e[1].0 - e[1].1 * d, e[1].0]; let s = 1.0 - t; q[0] * (s * s * s) + q[1] * (3.0 * s * s * t) + q[2] * (3.0 * s * t * t) + q[3] * (t * t * t) }).collect();
        Chain::along(&[line], [Some(e[0].1), Some(e[1].1)], self.piece)
    }
    fn span(&self, given: Option<f64>, most: f64, quick: bool) -> Option<Span> {
        let first = self.ends(&self.at[0]);
        let moves = self.at.iter().any(|t| { let e = self.ends(t); e[1].0.dist(first[1].0) > 0.02 || e[1].1.dist(first[1].1) > 1e-3 });
        if self.stop.load(Ordering::Relaxed) { return None; }
        if !moves && given.is_none() {
            // clear of all that ever comes by
            let all = self.world.bodies.iter().fold(Aabb3::from_points([first[0].0, first[1].0]), |b, q| b.union(boxed(q.skin.bounds(), &q.at.then(&self.at[0][q.group]))));
            let region = all.inflate(4.0 * self.limits.bend);
            // the ways between the positions too, or something thin would slip through
            let mut way = vec![];
            for (i, f) in self.from.iter().enumerate() {
                let n = ((went(self.world, &self.at[*f], &self.at[i]) / (1.5 * self.limits.clear())).ceil() as usize).clamp(1, 8);
                for k in 1..n { let t = k as f64 / n as f64; way.push(self.at[*f].iter().zip(&self.at[i]).map(|(a, b)| between(a, b, t)).collect()); }
                way.push(self.at[i].clone());
            }
            let ever = self.world.stand_all(&way, region);
            let c = self.short_in(first, &ever, all).or_else(|| self.short(0));
            let none = c.is_none();
            let c = c.unwrap_or_else(|| self.straight(0));
            let long = c.length();
            let shapes = vec![c; self.at.len()];
            let Seen { mut faults, bend, mut gap } = self.judge(&shapes);
            // what only happens between two positions
            if let Some(t) = shapes[0].tightest(&self.limits, &ever) && t.gap < gap - 0.05 {
                gap = t.gap;
                let f = if t.gap < -0.05 - 0.02 * self.limits.r { Some(Fault::Caught(t)) } else { (t.lacks > 0.1 + 0.05 * self.limits.gap).then_some(Fault::Near(t)) };
                let near = |i: usize| self.world.stand(&self.at[i], Aabb3::from_points([t.at]).inflate(60.0)).nearest(t.at, 60.0).map_or(f64::INFINITY, |w| w.d);
                if let Some(f) = f { faults.retain(|o| !matches!(o.0, Fault::Caught(_) | Fault::Near(_))); faults.push((f, (0..self.at.len()).min_by(|a, b| near(*a).total_cmp(&near(*b))).unwrap_or(0))); }
            }
            if none { self.spent.fetch_add(LOST, Ordering::Relaxed); faults.insert(0, (Fault::NoWay, 0)); }
            return Some(Span { shapes: shapes.into_iter().take(1).collect(), long, moves, least: long, faults, bend, gap });
        }
        // where the way is looked for: where everything begins, and at the ends of the movements, since a way that is there when a lid is shut is there when it is open too
        let mut anchors = vec![0];
        let ends: Vec<usize> = (0..self.at.len()).filter(|i| !self.from.iter().enumerate().any(|(k, f)| f == i && k != *i)).collect();
        anchors.extend(ends.into_iter().filter(|i| *i != 0).take(if quick { 1 } else { 4 }));
        let mut best: Option<(f64, Span)> = None;
        let mut any = false;
        // somewhere on its travel nothing leads through, such as when a lid shuts on it
        let mut lost: Option<usize> = None;
        for i in anchors {
            if lost.is_some() && self.spent.load(Ordering::Relaxed) > WORTH && best.is_some() { break; }
            let Some(c) = self.short(i) else { if lost.is_none() { lost = Some(i); self.spent.fetch_add(LOST, Ordering::Relaxed); } continue };
            any = true;
            let shorts = self.all(c.clone(), i, Goal::Short)?;
            let least = shorts.iter().map(Chain::length).fold(0.0, f64::max);
            let c = Chain::along(&[c.x.clone()], c.ends, self.piece * c.length() / (1.1 * least));
            let sides = self.sides(&c, i);
            let tries: Vec<(f64, Vec3)> = match given { Some(g) => sides.iter().take(4).map(|s| (g, *s)).collect(), None if quick => [1.05, 1.16, 1.4].iter().map(|f| ((least * f).ceil(), sides[0])).collect(), None => [1.03, 1.06, 1.1, 1.16, 1.24, 1.35, 1.5, 1.75, 2.1].iter().flat_map(|f| sides.iter().take(2).map(move |s| ((least * f).ceil(), *s))).collect() };
            // always as many at once, so that every computer finds the same
            for part in tries.chunks(4) {
                if best.is_some() && self.spent.load(Ordering::Relaxed) > WORTH { break; }
                let most = best.as_ref().map_or(most, |b| b.0);
                let done: Vec<Option<(f64, Span)>> = std::thread::scope(|s| {
                    let run: Vec<_> = part.iter().map(|(long, side)| { let c = &c; s.spawn(move || {
                        let c = self.longer(c, i, *long, *side);
                        let (shapes, Seen { faults, bend, gap }) = self.tried(c, i, most)?;
                        let long_is = if faults.is_empty() { 1e-4 } else { 0.3 };
                        Some((score(&faults) + long * long_is, Span { shapes, long: *long, moves, least, faults, bend, gap }))
                    }) }).collect();
                    run.into_iter().map(|r| r.join().ok().flatten()).collect()
                });
                if self.stop.load(Ordering::Relaxed) { return None; }
                for d in done.into_iter().flatten() { if best.as_ref().is_none_or(|b| d.0 < b.0) { best = Some(d); } }
                if best.as_ref().is_some_and(|b| b.1.faults.is_empty()) { break; }
            }
            if best.as_ref().is_some_and(|b| b.1.faults.is_empty()) { break; }
        }
        if !any {
            self.spent.fetch_add(LOST, Ordering::Relaxed);
            let mut c = self.straight(0);
            if let Some(g) = given { c.set_span(0, g); }
            let shapes: Vec<Chain> = self.all(c, 0, Goal::Long)?;
            let Seen { mut faults, bend, gap } = self.judge(&shapes);
            faults.insert(0, (Fault::NoWay, 0));
            let long = shapes[0].length();
            return Some(Span { shapes, long, moves, least: long, faults, bend, gap });
        }
        best.map(|(_, mut s)| {
            if let Some(i) = lost && !s.faults.is_empty() { s.faults.insert(0, (Fault::NoWay, i)); }
            s
        })
    }
}

impl Laid {
    /// The groups its two ends sit on.
    pub fn ends(&self) -> (usize, usize) { (self.holds[0].group, self.holds[self.holds.len() - 1].group) }
    /// How long it is from its first hold to its last.
    pub fn length(&self) -> f64 { self.spans.iter().map(|s| s.long).sum() }
    /// All that is wrong: in which span, what, and at which position.
    pub fn faults(&self) -> impl Iterator<Item = (usize, Fault, usize)> { self.spans.iter().enumerate().flat_map(|(i, s)| s.faults.iter().map(move |f| (i, f.0, f.1))) }
    pub fn bend(&self) -> f64 { self.spans.iter().map(|s| s.bend).fold(f64::INFINITY, f64::min) }
    pub fn gap(&self) -> f64 { self.spans.iter().map(|s| s.gap).fold(f64::INFINITY, f64::min) }
    /// The shape where the groups stand like this, span after span. It is the same for the same position, however one came there.
    pub fn shape(&self, world: &World, at: &[Transform]) -> Vec<Vec<Point3>> {
        let stop = AtomicBool::new(false);
        self.spans.iter().enumerate().map(|(i, s)| {
            let (a, b) = (self.holds[i], self.holds[i + 1]);
            let back = at[a.group];
            let c = if s.shapes.len() == 1 { &s.shapes[0].x } else {
                let now = rel(at, a.group);
                let site = Site { spent: &AtomicU64::new(0), world, limits: self.limits, a, b, ways: [self.ways[i], self.ways[i + 1]], at: vec![], from: vec![], piece: 1.0, stop: &stop };
                let far = |k: usize| { let r = rel(&self.spots[k], a.group); let (e, f) = (site.ends(&r), site.ends(&now)); went(world, &r, &now) + e[1].0.dist(f[1].0) + 10.0 * e[1].1.dist(f[1].1) };
                let k = (0..s.shapes.len()).map(|k| (far(k), k)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |k| k.1);
                &site.follow(&s.shapes[k], &rel(&self.spots[k], a.group), &now, Goal::Long).x
            };
            c.iter().map(|p| back.point(*p)).collect()
        }).collect()
    }
}

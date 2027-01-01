//! Lays parts out by letting them overlap and then pushing them apart, with more weight on what keeps on touching.
//!
//! This is the search of "sparrow" by Jeroen Gardeyn (An open-source heuristic to reboot 2D nesting research, arXiv 2509.13329,
//! <https://github.com/JeroenGar/sparrow>, MIT licence, see LICENSE-sparrow), written anew for several sheets, for holes of parts as places
//! for others, and for a user who waits. What finds overlaps is his library jagua-rs (MPL 2.0).
use crate::world::World;
use jagua_rs::collision_detection::hazards::BasicHazardEntity as On;
use jagua_rs::collision_detection::hazards::collector::BasicHazardCollector;
use jagua_rs::collision_detection::hazards::filter::NoFilter;
use jagua_rs::entities::{Item, Layout, PItemKey};
use jagua_rs::geometry::geo_enums::RotationRange;
use jagua_rs::geometry::geo_traits::{DistanceTo, TransformableFrom};
use jagua_rs::geometry::primitives::{Rect, SPolygon};
use jagua_rs::geometry::{DTransformation, normalize_rotation};
use rand::rngs::Xoshiro256PlusPlus as Dice;
use rand::seq::{IndexedRandom, SliceRandom};
use rand::{RngExt, SeedableRng};
use rayon::prelude::*;
use slotmap::SecondaryMap;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// How bad it is where a part lies. What touches nothing is always better than what touches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Score { Clear(f32), Hits(f32), No }
impl Score {
    fn key(self) -> (u8, f32) { match self { Score::Clear(v) => (0, v), Score::Hits(v) => (1, v), Score::No => (2, 0.0) } }
    /// 1 where it is worse, 0 where both are as good.
    fn cmp(self, o: Self) -> std::cmp::Ordering { let (a, b) = (self.key(), o.key()); a.0.cmp(&b.0).then(if (a.1 - b.1).abs() <= 1e-6 * a.1.abs().max(b.1.abs()) { std::cmp::Ordering::Equal } else { a.1.total_cmp(&b.1) }) }
    fn below(self, o: Self) -> bool { self.cmp(o).is_lt() }
}
trait Judge { fn score(&mut self, at: DTransformation, most: Score) -> Score; }

// ---- how much two shapes overlap ----

fn overlap(a: &SPolygon, b: &SPolygon) -> f32 {
    let eps = a.diameter().max(b.diameter()) * 0.01;
    let (e2, mut sum) = (eps * eps, 0.0);
    for p in &a.surrogate().poles { for q in &b.surrogate().poles {
        let d = (p.radius + q.radius) - p.center.distance_to(&q.center);
        sum += if d >= eps { d } else { e2 / (2.0 * eps - d) } * p.radius.min(q.radius);
    } }
    (sum * PI + e2).sqrt() * (size(a) * size(b)).sqrt()
}
fn size(a: &SPolygon) -> f32 { a.surrogate().convex_hull_area.sqrt() }

/// What a shape costs for the border it lies on: `rims` are the holes of parts whose line it crosses.
fn border(w: &World, s: &SPolygon) -> f32 { 2.0 * w.outside(s.bbox()).sqrt() * size(s) }

// ---- who touches whom ----

#[derive(Clone, Copy)]
struct Touch { loss: f32, weight: f32 }
const NONE: Touch = Touch { loss: 0.0, weight: 1.0 };
#[derive(Clone)]
struct Touches { n: usize, of: SecondaryMap<PItemKey, usize>, pairs: Vec<Touch>, walls: Vec<Touch> }
impl Touches {
    fn at(&self, a: usize, b: usize) -> usize { let (a, b) = (a.min(b), a.max(b)); a * self.n + b - a * (a + 1) / 2 }
    fn new(l: &Layout, w: &World) -> Self {
        let n = l.placed_items().len();
        let mut t = Self { n, of: l.placed_items().keys().enumerate().map(|(i, k)| (k, i)).collect(), pairs: vec![NONE; n * (n + 1) / 2], walls: vec![NONE; n] };
        for k in l.placed_items().keys() { t.look(k, l, w); }
        t
    }
    fn look(&mut self, k: PItemKey, l: &Layout, w: &World) {
        let i = self.of[k];
        for j in 0..self.n { let p = self.at(i, j); self.pairs[p].loss = 0.0; }
        self.walls[i].loss = 0.0;
        let me = &l.placed_items()[k];
        let mut hits = BasicHazardCollector::with_capacity(16);
        l.cde().collect_poly_collisions(me.shape(), &NoFilter, &mut hits);
        let mut wall = false;
        for (_, on) in hits.iter() { match on {
            On::PlacedItem { pk, .. } if *pk == k => {}
            On::PlacedItem { pk, .. } => { let p = self.at(i, self.of[*pk]); self.pairs[p].loss = overlap(me.shape(), l.placed_items()[*pk].shape()); }
            On::InferiorQualityZone { idx, .. } => { wall = true; if let Some(r) = w.rim(*idx) { self.walls[i].loss += overlap(me.shape(), r); } }
            _ => wall = true,
        } }
        if wall { self.walls[i].loss += border(w, me.shape()); }
    }
    fn loss(&self, k: PItemKey) -> f32 { let i = self.of[k]; self.walls[i].loss + (0..self.n).map(|j| self.pairs[self.at(i, j)].loss).sum::<f32>() }
    fn weight(&self, a: PItemKey, b: PItemKey) -> f32 { self.pairs[self.at(self.of[a], self.of[b])].weight }
    fn moved(&mut self, from: PItemKey, to: PItemKey, l: &Layout, w: &World) { if let Some(i) = self.of.remove(from) { self.of.insert(to, i); } self.look(to, l, w); }
    fn all(&self) -> f32 { self.walls.iter().chain(&self.pairs).map(|t| t.loss).sum() }
    fn weighed(&self) -> f32 { self.walls.iter().chain(&self.pairs).map(|t| t.loss * t.weight).sum() }
    /// What still touches weighs more the next time, what does not is slowly forgotten.
    fn heavier(&mut self) {
        let most = self.walls.iter().chain(&self.pairs).map(|t| t.loss).fold(0.0, f32::max);
        if most <= 0.0 { return; }
        for t in self.walls.iter_mut().chain(&mut self.pairs) { t.weight = (t.weight * if t.loss > 0.0 { 1.2 + 0.8 * t.loss / most } else { 0.95 }).clamp(1.0, 1e10); }
    }
}

// ---- looking for a better place ----

pub fn poses(item: &Item) -> Vec<(bool, f32)> {
    let o = item.allowed_orientations();
    [(false, Some(o.rotations())), (true, o.rotations_after_reflection())].into_iter().filter_map(|(m, r)| Some((m, r?))).flat_map(|(m, r)| match r {
        RotationRange::None => vec![0.0], RotationRange::Discrete(l) => l.clone(), RotationRange::Continuous => (0..16).map(|i| i as f32 * TAU / 16.0).collect(),
    }.into_iter().map(move |w| (m, w))).collect()
}
/// The nearest way of lying that a part may have.
pub fn allowed(at: DTransformation, item: &Item) -> DTransformation {
    let o = item.allowed_orientations();
    let (m, l) = match (at.reflected, o.rotations_after_reflection()) { (true, Some(r)) => (true, r), _ => (false, o.rotations()) };
    let w = match l { RotationRange::None => 0.0, RotationRange::Continuous => at.rotation(), RotationRange::Discrete(l) => l.iter().copied().min_by(|a, b| normalize_rotation(at.rotation() - a).abs().total_cmp(&normalize_rotation(at.rotation() - b).abs())).unwrap_or(0.0) };
    DTransformation::new(w, at.translation()).with_reflection(m)
}

/// Random places in a box where the part does not stick out of the room.
struct Sampler(Vec<(bool, f32, (f32, f32), (f32, f32))>);
impl Sampler {
    fn new(within: Rect, item: &Item, room: Rect) -> Self {
        let mut s = item.shape_cd().as_ref().clone();
        Self(poses(item).into_iter().filter_map(|(m, w)| {
            let b = s.transform_from(item.shape_cd(), &DTransformation::new(w, (0.0, 0.0)).with_reflection(m).compose()).bbox();
            let x = ((room.x_min - b.x_min).max(within.x_min), (room.x_max - b.x_max).min(within.x_max));
            let y = ((room.y_min - b.y_min).max(within.y_min), (room.y_max - b.y_max).min(within.y_max));
            (x.0 <= x.1 && y.0 <= y.1).then_some((m, w, x, y))
        }).collect())
    }
    fn one(&self, dice: &mut Dice) -> Option<DTransformation> {
        let (m, w, x, y) = *self.0.choose(dice)?;
        let mut at = |r: (f32, f32)| if r.0 < r.1 { dice.random_range(r.0..r.1) } else { r.0 };
        let to = (at(x), at(y));
        Some(DTransformation::new(w, to).with_reflection(m))
    }
}
/// The best few places, none like another.
struct Best { n: usize, near: f32, l: Vec<(DTransformation, Score)> }
impl Best {
    fn most(&self) -> Score { self.l.get(self.n - 1).map_or(Score::No, |b| b.1) }
    fn tell(&mut self, at: DTransformation, s: Score) {
        if !s.below(self.most()) { return; }
        let alike = |a: &DTransformation| a.reflected == at.reflected && (a.translation().0 - at.translation().0).abs() < self.near && (a.translation().1 - at.translation().1).abs() < self.near && (a.rotation() % TAU - at.rotation() % TAU).abs() < 0.0174;
        if self.l.iter().any(|b| alike(&b.0) && !s.below(b.1)) { return; }
        self.l.retain(|b| !alike(&b.0));
        self.l.truncate(self.n - 1);
        let i = self.l.partition_point(|b| !s.below(b.1));
        self.l.insert(i, (at, s));
    }
}
#[derive(Clone, Copy)]
pub struct Effort { pub wide: usize, pub near: usize, pub refine: usize }
pub const PUSH: Effort = Effort { wide: 50, near: 25, refine: 3 };

/// Steps from a place to the best one near it, along one direction at a time.
fn slide(from: (DTransformation, Score), j: &mut impl Judge, step: f32, least: f32, turn: (f32, f32), turns: bool, dice: &mut Dice) -> (DTransformation, Score) {
    let axis = |d: &mut Dice| d.random_range(0..if turns { 6u8 } else { 4 });
    let (mut at, mut s) = from;
    let (mut x, mut y, mut w, mut k) = (step, step, turn.0, axis(dice));
    while x >= least || y >= least || (turns && w >= turn.1) {
        let (p, r) = (at.translation(), at.rotation());
        let two = match k { 0 => [(x, 0.0, 0.0), (-x, 0.0, 0.0)], 1 => [(0.0, y, 0.0), (0.0, -y, 0.0)], 2 => [(x, y, 0.0), (-x, -y, 0.0)], 3 => [(-x, y, 0.0), (x, -y, 0.0)], _ => [(0.0, 0.0, w), (0.0, 0.0, -w)] };
        let [a, b] = two.map(|d| { let q = DTransformation::new(r + d.2, (p.0 + d.0, p.1 + d.1)).with_reflection(at.reflected); (q, j.score(q, s)) });
        let c = if b.1.below(a.1) { b } else { a };
        let o = c.1.cmp(s);
        if !o.is_gt() { (at, s) = c; }
        let m: f32 = if o.is_lt() { 1.1 } else { 0.5 };
        match k { 0 => x *= m, 1 => y *= m, 2 | 3 => { x *= m.sqrt(); y *= m.sqrt(); } _ => w *= m }
        if !o.is_lt() { k = axis(dice); }
    }
    (at, s)
}
fn find(l: &Layout, item: &Item, now: Option<PItemKey>, j: &mut impl Judge, room: Rect, e: Effort, dice: &mut Dice) -> Option<(DTransformation, Score)> {
    let b = item.shape_cd().bbox();
    let small = b.width().min(b.height());
    let mut best = Best { n: e.refine, near: small * 0.05, l: vec![] };
    if let Some(k) = now {
        let me = &l.placed_items()[k];
        let s = j.score(me.d_transf(), Score::No);
        best.tell(me.d_transf(), s);
        let near = Sampler::new(me.shape().bbox(), item, room);
        for _ in 0..e.near { if let Some(at) = near.one(dice) { let s = j.score(at, best.most()); best.tell(at, s); } }
    }
    let all = Sampler::new(room, item, room);
    for _ in 0..e.wide { if let Some(at) = all.one(dice) { let s = j.score(at, best.most()); best.tell(at, s); } }
    let turns = item.allowed_orientations().rotations() == &RotationRange::Continuous;
    for from in best.l.clone() { let (at, s) = slide(from, j, small * 0.25, small * 0.02, (0.087, 0.0175), turns, dice); best.tell(at, s); }
    let first = *best.l.first()?;
    Some(slide(first, j, small * 0.01, small * 0.001, (0.0087, 0.00087), turns, dice))
}

/// How much a part touches with the weights of now.
struct Push<'a> { l: &'a Layout, w: &'a World, t: &'a Touches, item: &'a Item, me: PItemKey, own: (jagua_rs::collision_detection::hazards::HazKey, On), hits: BasicHazardCollector, s: SPolygon }
impl Judge for Push<'_> {
    fn score(&mut self, at: DTransformation, most: Score) -> Score {
        let most = match most { Score::No => f32::INFINITY, Score::Hits(v) => v, Score::Clear(_) => 0.0 };
        let s = self.s.transform_from(self.item.shape_cd(), &at.compose());
        self.hits.clear();
        self.hits.insert(self.own.0, self.own.1);
        let (mut sum, mut wall) = (0.0, false);
        let (l, w, t, me) = (self.l, self.w, self.t, self.me);
        let mut add = |on: On, s: &SPolygon| {
            match on {
                On::PlacedItem { pk, .. } => sum += overlap(l.placed_items()[pk].shape(), s) * t.weight(me, pk),
                on => {
                    let k = t.walls[t.of[me]].weight;
                    if !wall { wall = true; sum += border(w, s) * k; }
                    if let On::InferiorQualityZone { idx, .. } = on && let Some(r) = w.rim(idx) { sum += overlap(s, r) * k; }
                }
            }
            sum > most
        };
        if l.cde().collect_surrogate_collisions_until(s, &NoFilter, &mut self.hits, |h| add(h, s)) || l.cde().collect_poly_collisions_until(s, &NoFilter, &mut self.hits, |h| add(h, s)) { return Score::No; }
        if self.hits.len() == 1 { Score::Clear(0.0) } else { Score::Hits(sum) }
    }
}
/// The lowest place at the left that is free.
struct Fill<'a> { l: &'a Layout, item: &'a Item, s: SPolygon }
impl Judge for Fill<'_> {
    fn score(&mut self, at: DTransformation, _: Score) -> Score {
        let t = at.compose();
        if self.l.cde().detect_surrogate_collision(self.item.shape_cd().surrogate(), &t, &NoFilter) { return Score::No; }
        self.s.transform_from(self.item.shape_cd(), &t);
        if self.l.cde().detect_poly_collision(&self.s, &NoFilter) { return Score::No; }
        let (p, b) = (self.s.poi().center, self.s.bbox());
        Score::Clear(10.0 * (p.0 + b.x_min) + p.1 + b.y_min)
    }
}

/// A part in a room, seen from the corner of the room.
#[derive(Clone, Copy, Debug)]
pub struct Put { pub item: usize, pub cell: usize, pub at: DTransformation }

/// Lays one part into a room beside those that are there. None if no place was found.
pub fn place(l: &Layout, w: &World, cell: usize, item: &Arc<Item>, tries: usize, dice: &mut Dice) -> Option<DTransformation> {
    let mut j = Fill { l, item, s: item.shape_cd().as_ref().clone() };
    match find(l, item, None, &mut j, w.cells[cell].rect(), Effort { wide: tries, near: 0, refine: 3 }, dice)? { (at, Score::Clear(_)) => Some(at), _ => None }
}
pub fn shifted(at: DTransformation, by: (f32, f32)) -> DTransformation { let p = at.translation(); DTransformation::new(at.rotation(), (p.0 + by.0, p.1 + by.1)).with_reflection(at.reflected) }

struct Hand { l: Layout, t: Touches, dice: Dice }
impl Hand {
    /// Every part that touches something goes to a better place, one after another.
    fn round(&mut self, w: &World, stop: &(dyn Fn() -> bool + Sync)) {
        let mut l: Vec<PItemKey> = self.l.placed_items().keys().filter(|k| self.t.loss(*k) > 0.0).collect();
        l.shuffle(&mut self.dice);
        for k in l {
            if self.t.loss(k) <= 0.0 { continue; }
            if stop() { return; }
            let item = self.l.placed_items()[k].item().clone();
            let own = On::from((k, &self.l.placed_items()[k]));
            let Some(key) = self.l.cde().haz_key(&own) else { continue };
            let mut j = Push { l: &self.l, w, t: &self.t, item: &item, me: k, own: (key, own), hits: BasicHazardCollector::with_capacity(32), s: item.shape_cd().as_ref().clone() };
            let room = self.l.container().outer_cd().bbox();
            let Some((at, _)) = find(&self.l, &item, Some(k), &mut j, room, PUSH, &mut self.dice) else { continue };
            self.go(k, at, w);
        }
    }
    fn go(&mut self, k: PItemKey, at: DTransformation, w: &World) -> PItemKey {
        let p = self.l.remove_item(k);
        let new = self.l.place_item(p.item(), at);
        self.t.moved(k, new, &self.l, w);
        new
    }
}

/// The room with everything in it, and several hands that try to put it in order.
pub struct Table<'a> { pub w: World, hands: Vec<Hand>, me: Hand, stop: &'a (dyn Fn() -> bool + Sync) }
impl<'a> Table<'a> {
    pub fn new(w: World, items: &'a [Arc<Item>], puts: &[Put], hands: usize, seed: u64, stop: &'a (dyn Fn() -> bool + Sync)) -> Self {
        let mut l = Layout::new(w.container.clone());
        for p in puts { l.place_item(&items[p.item], shifted(p.at, w.cells[p.cell].at)); }
        let t = Touches::new(&l, &w);
        let mut dice = Dice::seed_from_u64(seed);
        let hands = (0..hands.max(1)).map(|_| Hand { l: l.clone(), t: t.clone(), dice: Dice::seed_from_u64(dice.random()) }).collect();
        Self { w, hands, me: Hand { l, t, dice }, stop }
    }
    pub fn puts(&self) -> Vec<Put> {
        self.me.l.placed_items().values().map(|p| { let cell = self.w.cell_of(p.shape().bbox()); let at = self.w.cells[cell].at; Put { item: p.item().idx(), cell, at: shifted(p.d_transf(), (-at.0, -at.1)) } }).collect()
    }
    pub fn loss(&self) -> f32 { self.me.t.all() }
    /// Pushes everything apart. `patience`: how many rounds without a gain, and how often it begins again from the best.
    pub fn sort(&mut self, patience: (usize, usize)) -> bool {
        let mut best = (self.me.l.save(), self.me.t.clone());
        let mut least = self.me.t.all();
        let mut strikes = 0;
        while strikes < patience.1 && least > 0.0 && !(self.stop)() {
            let (from, mut idle) = (self.me.t.all(), 0);
            while idle < patience.0 && !(self.stop)() {
                let (now, w, stop) = (self.me.l.save(), &self.w, self.stop);
                let t = &self.me.t;
                self.hands.par_iter_mut().for_each(|h| { let _ = h.l.restore(&now); h.t.clone_from(t); h.round(w, stop); });
                let Some(h) = self.hands.iter().min_by(|a, b| a.t.weighed().total_cmp(&b.t.weighed())) else { return false };
                let _ = self.me.l.restore(&h.l.save());
                self.me.t.clone_from(&h.t);
                let loss = self.me.t.all();
                if loss < least {
                    if loss < 0.98 * least { idle = 0; }
                    best = (self.me.l.save(), self.me.t.clone());
                    least = loss;
                    if loss <= 0.0 { return true; }
                } else { idle += 1; }
                self.me.t.heavier();
            }
            if least > 0.98 * from { strikes += 1; } else { strikes = 0; }
            // back to the best, but what was learned stays
            let _ = self.me.l.restore(&best.0);
            let t = &mut self.me.t;
            t.of.clone_from(&best.1.of);
            for (a, b) in t.pairs.iter_mut().zip(&best.1.pairs).chain(t.walls.iter_mut().zip(&best.1.walls)) { a.loss = b.loss; }
        }
        self.loss() <= 0.0
    }
    /// Two large parts change places, and what lies in their way goes along.
    pub fn stir(&mut self) {
        let size = |i: &Item| i.shape_cd().surrogate().convex_hull_area;
        let l = self.me.l.placed_items();
        if l.len() < 2 { return; }
        let mut all: Vec<f32> = l.values().map(|p| size(p.item())).collect();
        all.sort_by(|a, b| b.total_cmp(a));
        let (half, mut sum, mut least) = (0.75 * all.iter().sum::<f32>(), 0.0, 0.0);
        for a in all { sum += a; if sum > half { least = a; break; } }
        let large: Vec<PItemKey> = l.iter().filter(|p| size(p.1.item()) >= least).map(|p| p.0).collect();
        let dice = &mut self.me.dice;
        let Some(&a) = large.choose(dice) else { return };
        let (pa, sa) = (l[a].d_transf(), l[a].shape().clone());
        let other: Vec<PItemKey> = large.iter().copied().filter(|k| { let s = l[*k].shape(); (s.area() - sa.area()).abs() > 0.01 * sa.area() && (s.diameter() - sa.diameter()).abs() > 0.01 * sa.diameter() }).collect();
        let any: Vec<PItemKey> = l.keys().filter(|k| *k != a).collect();
        let Some(&b) = other.choose(dice).or_else(|| any.choose(dice)) else { return };
        let pb = l[b].d_transf();
        let (na, nb) = (allowed(pb, l[a].item()), allowed(pa, l[b].item()));
        let (ka, kb) = (self.me.go(a, na, &self.w), self.me.go(b, nb, &self.w));
        for (k, not, old, new) in [(ka, kb, pa, na), (kb, ka, pb, nb)] {
            let to = new.compose().inverse().transform(&old.compose());
            for q in self.under(k) { if q == not || !self.me.l.placed_items().contains_key(q) { continue; }
                let p = &self.me.l.placed_items()[q];
                let at = allowed(p.d_transf().compose().transform(&to).decompose(), p.item());
                self.me.go(q, at, &self.w);
            }
        }
    }
    /// The parts whose middle lies on this one.
    fn under(&self, k: PItemKey) -> Vec<PItemKey> {
        use jagua_rs::geometry::geo_traits::CollidesWith;
        let me = &self.me.l.placed_items()[k];
        let mut hits = BasicHazardCollector::with_capacity(16);
        self.me.l.cde().collect_poly_collisions(me.shape(), &NoFilter, &mut hits);
        hits.iter().filter_map(|(_, on)| if let On::PlacedItem { pk, .. } = on { Some(*pk) } else { None }).filter(|q| *q != k && me.shape().collides_with(&self.me.l.placed_items()[*q].shape().poi().center)).collect()
    }
    /// A place somewhere in the rooms, for a part that has lost its own.
    pub fn anywhere(w: &World, item: &Item, dice: &mut Dice) -> Option<(usize, DTransformation)> {
        let l: Vec<usize> = (0..w.cells.len()).collect();
        // larger rooms are taken more often
        let c = *l.choose_weighted(dice, |c| f64::from(w.cells[*c].room.w * w.cells[*c].room.h)).ok()?;
        let r = w.cells[c].rect();
        Sampler::new(r, item, r).one(dice).map(|at| (c, shifted(at, (-r.x_min, -r.y_min))))
    }
}

//! From parts and sheets to a finished layout. First every part is laid down where it fits, which gives an answer at once. Then the last
//! sheet is made shorter and shorter, and all parts are pushed apart again, until the time is over.
use crate::ring::{Pose, Ring, Way, apart};
use crate::search::{Put, Table, place, shifted};
use crate::world::{Block, Kind, Room, Thing, World, rim, thing};
use jagua_rs::entities::{Item, Layout};
use jagua_rs::geometry::DTransformation;
use jagua_rs::geometry::geo_enums::RotationRange;
use kern_math::Vec2;
use rand::rngs::Xoshiro256PlusPlus as Dice;
use rand::{RngExt, SeedableRng};
use std::f32::consts::{FRAC_PI_2, PI};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// How a part may be turned on the sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Turn { /** Not at all: brushed or printed sheet with one direction. */ Fixed, /** By half a turn: along the grain. */ Half, /** In quarters. */ Quarter, #[default] Any }
/// A flat part. The line around it, its openings, and lines that are only drawn on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part { pub name: String, pub outer: Ring, pub holes: Vec<Ring>, pub marks: Vec<Way>, pub count: usize, pub turn: Turn, /** It may be turned over. */ pub over: bool }
impl Part {
    pub fn area(&self) -> f64 { self.outer.area().abs() - self.holes.iter().map(|h| h.area().abs()).sum::<f64>() }
}
/// A kind of sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Stock { pub name: String, pub w: f64, pub h: f64, /** How many there are; none: as many as needed. */ pub count: Option<usize>, /** What one costs. */ pub price: f64, /** A piece that is left from before: it is used up first. */ pub rest: bool }
#[derive(Clone, Debug, PartialEq)]
pub struct Ask { pub parts: Vec<Part>, pub stock: Vec<Stock>, /** Between two parts, and between a part and the edge of the sheet, mm. */ pub gap: f64, pub edge: f64, /** Small parts may lie in the holes of others. */ pub inside: bool, pub seed: u64 }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot { pub part: usize, pub at: Pose, /** The spot of the same sheet in whose hole it lies, and which hole. */ pub inside: Option<(usize, usize)> }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid { pub stock: usize, pub spots: Vec<Spot>, /** So much of its width is taken, from the left. */ pub used: f64 }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nest { pub sheets: Vec<Laid>, /** Parts that found no place, and how many. */ pub left: Vec<(usize, usize)> }

impl Nest {
    /// What was paid for all sheets that are begun.
    pub fn price(&self, a: &Ask) -> f64 { self.sheets.iter().map(|s| a.stock[s.stock].price).sum() }
    pub fn parts(&self) -> usize { self.sheets.iter().map(|s| s.spots.len()).sum() }
    /// The surface of the parts, and that of the sheets they lie on. The last sheet counts as far as it is used.
    pub fn areas(&self, a: &Ask) -> (f64, f64) {
        let n = self.sheets.len();
        (self.sheets.iter().flat_map(|s| &s.spots).map(|s| a.parts[s.part].area()).sum(), self.sheets.iter().enumerate().map(|(i, s)| { let k = &a.stock[s.stock]; k.h * if i + 1 == n { s.used.min(k.w) } else { k.w } }).sum())
    }
    /// What is left of the last sheet for another time, if it is worth keeping: which sheet, its width and height.
    pub fn rest(&self, a: &Ask) -> Option<(usize, f64, f64)> { let s = self.sheets.last()?; let k = &a.stock[s.stock]; let w = k.w - s.used; (w >= 0.1 * k.w && w >= 50.0).then_some((s.stock, w, k.h)) }
    /// How much of the sheets becomes parts.
    pub fn share(&self, a: &Ask) -> f64 { let (p, s) = self.areas(a); if s > 0.0 { p / s } else { 0.0 } }
    /// Less is better: parts without a place, money, and then what the last sheet is used.
    fn worth(&self, a: &Ask) -> (usize, f64, f64) { (self.left.iter().map(|l| l.1).sum(), self.price(a), self.sheets.last().map_or(0.0, |s| s.used * a.stock[s.stock].h)) }
    pub fn beats(&self, o: &Self, a: &Ask) -> bool { let (x, y) = (self.worth(a), o.worth(a)); x.0 < y.0 || x.0 == y.0 && (x.1 < y.1 - 1e-6 || x.1 < y.1 + 1e-6 && x.2 < y.2 - 1e-6) }
}

/// What is wrong with a layout. Worked out from the true outlines, by another way than the search.
#[derive(Clone, Debug, PartialEq)]
pub enum Wrong { /** Two parts of a sheet are nearer than they should be. */ Near { sheet: usize, a: usize, b: usize, is: f64 }, /** A part is too near to the edge. */ Edge { sheet: usize, a: usize, is: f64 }, Count { part: usize, is: usize, need: usize } }
/// Measures every pair of parts and every edge.
pub fn wrong(n: &Nest, a: &Ask) -> Vec<Wrong> {
    const SMALL: f64 = 2e-3;
    let mut out = vec![];
    let mut count = vec![0; a.parts.len()];
    for (i, s) in n.sheets.iter().enumerate() {
        let k = &a.stock[s.stock];
        let rings: Vec<(Ring, Vec<Ring>, crate::ring::Box2)> = s.spots.iter().map(|q| { count[q.part] += 1; let p = &a.parts[q.part]; let r = p.outer.put(&q.at); let b = r.bounds(); (r, p.holes.iter().map(|h| h.put(&q.at)).collect(), b) }).collect();
        for (x, r) in rings.iter().enumerate() {
            let is = r.2.lo.x.min(r.2.lo.y).min(k.w - r.2.hi.x).min(k.h - r.2.hi.y);
            if is < a.edge - SMALL { out.push(Wrong::Edge { sheet: i, a: x, is }); }
            for (y, q) in rings.iter().enumerate().skip(x + 1) {
                if !r.2.grown(a.gap).meets(&q.2) { continue; }
                let mut is = apart(&r.0, &q.0, a.gap);
                // one inside of the other is only right in a hole, with room to its line
                for (big, small) in [(r, q), (q, r)] { let p = small.0.0[0].0; if is > 0.0 && big.0.holds(p) { match big.1.iter().find(|h| h.holds(p)) { Some(h) => is = is.min(apart(h, &small.0, a.gap)), None => is = 0.0 } } }
                if is < a.gap - SMALL { out.push(Wrong::Near { sheet: i, a: x, b: y, is }); }
            }
        }
    }
    for l in &n.left { count[l.0] += l.1; }
    for (i, p) in a.parts.iter().enumerate() { if count[i] != p.count { out.push(Wrong::Count { part: i, is: count[i], need: p.count }); } }
    out
}

/// Says when to stop, and hears of everything that is better than before.
pub struct Watch<'a> { pub stop: &'a AtomicBool, pub time: Duration, pub better: &'a (dyn Fn(&Nest) + Sync), pub hands: usize }

/// Everything the search needs to know about the parts.
struct Set<'a> { ask: &'a Ask, things: Vec<Option<Thing>>, items: Vec<Arc<Item>>, /** Which part an item is. */ of: Vec<usize>, /** Holes where others fit: part, hole, room. */ holes: Vec<(usize, usize, Room, Vec2)>, blocks: Mutex<HashMap<Vec<Kind>, Arc<Block>>> }

/// Turned by this a part takes the smallest box.
fn lean(r: &Ring, tol: f64) -> f64 {
    let l = hull(&r.points(tol, 0));
    let mut best = (f64::INFINITY, 0.0);
    for i in 0..l.len() {
        let d = l[(i + 1) % l.len()] - l[i];
        if d.norm() < 1e-6 { continue; }
        let w = -d.y.atan2(d.x);
        let b = crate::ring::Box2::of(l.iter().map(|p| crate::ring::turned(*p, w))).size();
        if b.x * b.y < best.0 * (1.0 - 1e-9) { best = (b.x * b.y, w); }
    }
    // no more than half of a quarter
    let q = std::f64::consts::FRAC_PI_2;
    best.1 - (best.1 / q).round() * q
}
pub fn hull(p: &[Vec2]) -> Vec<Vec2> {
    let mut p = p.to_vec();
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let mut out: Vec<Vec2> = vec![];
    for pass in 0..2 {
        let from = out.len();
        let mut add = |q: Vec2| { while out.len() >= from + 2 && (out[out.len() - 1] - out[out.len() - 2]).cross(q - out[out.len() - 1]) <= 0.0 { out.pop(); } out.push(q); };
        if pass == 0 { p.iter().for_each(|q| add(*q)); } else { p.iter().rev().for_each(|q| add(*q)); }
        out.pop();
    }
    out
}

impl<'a> Set<'a> {
    /// `square`: parts that may lie any way are only turned in quarters, from where they take the smallest box.
    fn new(ask: &'a Ask, square: bool) -> Self {
        let half = ask.gap / 2.0 + 0.004;
        let mut s = Self { ask, things: vec![], items: vec![], of: vec![], holes: vec![], blocks: Mutex::default() };
        for (i, p) in ask.parts.iter().enumerate() {
            let t = (|| {
                if p.count == 0 { return None; }
                let ring = p.outer.clone().runs(true);
                let far = ring.bounds().size().norm();
                let tol = (0.05 * ask.gap).clamp(0.02, 0.2).min(far * 0.002);
                let ring = ring.grown(half).into_iter().max_by(|a, b| a.area().total_cmp(&b.area()))?;
                let (turns, lean) = match p.turn { Turn::Fixed => (RotationRange::None, 0.0), Turn::Half => (RotationRange::Discrete(vec![0.0, PI]), 0.0), Turn::Quarter => (quarters(), 0.0), Turn::Any => (if square { quarters() } else { RotationRange::Continuous }, lean(&ring, tol)) };
                thing(s.items.len(), &ring, tol, turns, p.over, lean)
            })();
            if let Some(t) = &t { s.items.push(t.item.clone()); s.of.push(i); }
            s.things.push(t);
        }
        if ask.inside { s.find_holes(half); }
        s
    }
    /// Holes in which one of the parts could lie. What lies there turns with the part around it, so it has to bear all its turns.
    fn find_holes(&mut self, half: f64) {
        let live = || self.ask.parts.iter().zip(&self.things).filter(|t| t.1.is_some()).map(|t| t.0);
        let Some(least) = live().map(|p| { let b = p.outer.bounds().size(); (b.x.min(b.y), p.outer.area().abs()) }).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1))) else { return };
        let (freest, turns) = (live().map(|p| p.turn).min().unwrap_or(Turn::Any), live().any(|p| !p.over));
        let mut l = vec![];
        for (i, p) in self.ask.parts.iter().enumerate() {
            if self.things[i].is_none() || p.turn > freest || (p.over && turns) { continue; }
            for (k, h) in p.holes.iter().enumerate() {
                let b = h.bounds().size();
                if b.x.min(b.y) < 0.7 * least.0 || h.area().abs() < least.1 { continue; }
                for r in h.clone().runs(true).grown(-half) {
                    let b = r.bounds();
                    let edge: Vec<Vec2> = r.points(0.1, -1).into_iter().map(|q| q - b.lo).collect();
                    let Some(rim) = rim(&edge, b.size().x, b.size().y) else { continue };
                    l.push((i, k, Room { kind: Kind::Hole { part: i, hole: k, nth: 0 }, w: b.size().x as f32, h: b.size().y as f32, rim: Some(Arc::new(rim)) }, b.lo));
                }
            }
        }
        self.holes = l;
    }
    fn world(&self, rooms: &[Room]) -> Option<World> {
        let n = rooms.iter().take_while(|r| r.rim.is_some()).count();
        if n == 0 { return World::new(rooms, None); }
        let mut key: Vec<Kind> = rooms[..n].iter().map(|r| r.kind).collect();
        if let [Kind::Hole { nth, .. }] = &mut key[..] { *nth = 0; }
        let mut all = self.blocks.lock().ok()?;
        let b = match all.get(&key) { Some(b) => b.clone(), None => { let b = Arc::new(Block::new(&rooms[..n])?); all.insert(key, b.clone()); b } };
        World::new(rooms, Some(b))
    }
    /// The places of all holes, for every copy of their parts.
    fn hole_rooms(&self) -> Vec<Room> {
        let mut l = vec![];
        for (i, _, r, _) in &self.holes { for n in 0..self.ask.parts[*i].count { if l.len() < 400 && let Kind::Hole { part, hole, .. } = r.kind { l.push(Room { kind: Kind::Hole { part, hole, nth: n }, ..r.clone() }); } } }
        l
    }
    fn sheet_room(&self, no: usize, stock: usize, long: Option<f64>) -> Room {
        let (k, a) = (&self.ask.stock[stock], self.ask);
        let less = a.gap - 2.0 * a.edge;
        Room { kind: Kind::Sheet(no), w: long.unwrap_or(k.w + less) as f32, h: (k.h + less) as f32, rim: None }
    }
    /// The layout as people see it.
    fn nest(&self, plan: &[usize], rooms: &[Room], puts: &[Put], left: Vec<(usize, usize)>) -> Nest {
        let shift = self.ask.edge - self.ask.gap / 2.0;
        // copies of a part are numbered as they come
        let mut nth = vec![0; self.ask.parts.len()];
        let mut own = vec![0; puts.len()];
        // who has something in its holes comes with the numbers that are used
        for (i, p) in puts.iter().enumerate() { let q = self.of[p.item]; own[i] = nth[q]; nth[q] += 1; }
        let pose = |p: &Put| { let t = self.things[self.of[p.item]].as_ref(); let (mid, lean) = t.map_or((Vec2::ZERO, 0.0), |t| (t.mid, t.lean)); let a = p.at.translation(); Pose { over: false, turn: lean, to: -mid }.then(&Pose { over: p.at.reflected, turn: f64::from(p.at.rotation()), to: Vec2::new(f64::from(a.0), f64::from(a.1)) }) };
        let host = |part: usize, n: usize| puts.iter().enumerate().position(|(i, p)| self.of[p.item] == part && own[i] == n);
        let mut sheets: Vec<Laid> = plan.iter().map(|s| Laid { stock: *s, spots: vec![], used: 0.0 }).collect();
        // parts in holes come after the part around them, so that it has its place already
        let mut done: Vec<Option<(usize, usize, Pose)>> = vec![None; puts.len()];
        for _ in 0..8 { for (i, p) in puts.iter().enumerate() {
            if done[i].is_some() { continue; }
            let (sheet, at, inside) = match rooms[p.cell].kind {
                Kind::Sheet(s) => (s, pose(p).then(&Pose { to: Vec2::new(shift, shift), ..Default::default() }), None),
                Kind::Hole { part, hole, nth } => {
                    let Some((h, (s, spot, at))) = host(part, nth).and_then(|h| Some((h, done[h]?))) else { continue };
                    let _ = h;
                    let corner = self.holes.iter().find(|q| q.0 == part && q.1 == hole).map_or(Vec2::ZERO, |q| q.3);
                    (s, pose(p).then(&Pose { to: corner, ..Default::default() }).then(&at), Some((spot, hole)))
                }
            };
            done[i] = Some((sheet, sheets[sheet].spots.len(), at));
            sheets[sheet].spots.push(Spot { part: self.of[p.item], at, inside });
        } }
        for s in &mut sheets { s.used = s.spots.iter().map(|q| self.ask.parts[q.part].outer.put(&q.at).bounds().hi.x).fold(0.0, f64::max); if s.used > 0.0 { s.used += self.ask.edge; } }
        Nest { sheets, left }
    }
}
fn quarters() -> RotationRange { RotationRange::Discrete(vec![0.0, FRAC_PI_2, PI, -FRAC_PI_2]) }

/// Everything about a layout while it is worked on.
#[derive(Clone)]
struct State { plan: Vec<usize>, rooms: Vec<Room>, puts: Vec<Put>, left: Vec<(usize, usize)> }

/// The sheets in the order they are taken: pieces that are left first, the smallest of them before the others, then new ones.
fn order(ask: &Ask, main: usize) -> Vec<usize> {
    let mut l: Vec<usize> = (0..ask.stock.len()).filter(|i| ask.stock[*i].rest).collect();
    l.sort_by(|a, b| (ask.stock[*a].w * ask.stock[*a].h).total_cmp(&(ask.stock[*b].w * ask.stock[*b].h)));
    let mut l: Vec<usize> = l.into_iter().flat_map(|i| std::iter::repeat_n(i, ask.stock[i].count.unwrap_or(1).min(99))).collect();
    if !ask.stock[main].rest { l.extend(std::iter::repeat_n(main, ask.stock[main].count.unwrap_or(9999).min(9999))); }
    l
}

/// Lays every part down where it fits, the largest first.
fn first(s: &Set<'_>, main: usize, tries: usize, dice: &mut Dice, stop: &(dyn Fn() -> bool + Sync)) -> Option<State> {
    let plenty = order(s.ask, main);
    let mut l: Vec<usize> = (0..s.items.len()).collect();
    let size = |i: &usize| { let q = s.items[*i].shape_cd(); q.surrogate().convex_hull_area * q.diameter() };
    l.sort_by(|a, b| size(b).total_cmp(&size(a)));
    // each room by itself: only the box around it is searched
    struct Open { w: World, l: Layout, room: Room, free: f32, no: Vec<usize>, /** The copy of the part around it has to be laid down first. */ host: Option<(usize, usize)> }
    let open = |room: Room| -> Option<Open> { let free = room.w * room.h; let host = if let Kind::Hole { part, nth, .. } = room.kind { Some((part, nth)) } else { None }; let w = s.world(std::slice::from_ref(&room))?; Some(Open { l: Layout::new(w.container.clone()), w, room, free, no: vec![], host }) };
    let mut all: Vec<Open> = s.hole_rooms().into_iter().filter_map(open).collect();
    let (mut plan, mut left, mut puts) = (vec![], vec![], vec![]);
    let mut laid = vec![0; s.ask.parts.len()];
    for i in l {
        let (item, need) = (&s.items[i], s.ask.parts[s.of[i]].count);
        let mut out = 0;
        'copies: for _ in 0..need {
            if stop() { return None; }
            let mut k = 0;
            loop {
                if k == all.len() {
                    // a new sheet, unless not even an empty one takes it
                    let Some(stock) = plenty.get(plan.len()) else { out += 1; continue 'copies };
                    all.push(open(s.sheet_room(plan.len(), *stock, None))?);
                    plan.push(*stock);
                }
                let o = &mut all[k];
                let there = o.host.is_none_or(|h| h.0 != s.of[i] && laid[h.0] > h.1);
                if there && !o.no.contains(&i) && o.free > item.shape_cd().area() {
                    if let Some(at) = place(&o.l, &o.w, 0, item, tries, dice) {
                        o.l.place_item(item, at);
                        let c = o.w.cells[0].at;
                        puts.push(Put { item: i, cell: k, at: shifted(at, (-c.0, -c.1)) });
                        o.free -= item.shape_cd().area();
                        laid[s.of[i]] += 1;
                        continue 'copies;
                    }
                    o.no.push(i);
                }
                k += 1;
                // where nothing fits into an empty sheet, more of them are no help
                if k == all.len() && all[k - 1].host.is_none() && all[k - 1].l.is_empty() && all[k - 1].no.contains(&i) && plenty.get(plan.len()) == plan.last() { out += 1; continue 'copies; }
            }
        }
        if out > 0 { left.push((s.of[i], out)); }
    }
    // holes of parts that found no place are no places either
    let there: Vec<bool> = all.iter().map(|o| o.host.is_none_or(|h| laid[h.0] > h.1)).collect();
    for p in &mut puts { p.cell = there[..p.cell].iter().filter(|t| **t).count(); }
    let mut rooms: Vec<Room> = all.into_iter().zip(there).filter(|o| o.1).map(|o| o.0.room).collect();
    // sheets on which nothing lies are not begun
    while plan.len() > 1 && !puts.iter().any(|p| p.cell + 1 == rooms.len()) { rooms.pop(); plan.pop(); }
    Some(State { plan, rooms, puts, left })
}

/// The least that the last sheet has to be long, if all parts filled everything without a gap.
fn floor(s: &Set<'_>, st: &State) -> f32 {
    let area: f32 = st.puts.iter().map(|p| s.items[p.item].shape_cd().area()).sum();
    let n = st.rooms.len();
    let room: f32 = st.rooms[..n - 1].iter().map(|r| r.w * r.h).sum();
    ((area - room) / st.rooms[n - 1].h).max(0.0)
}
/// Where the part furthest to the right in the last sheet ends.
fn reach(s: &Set<'_>, st: &State) -> f32 {
    let n = st.rooms.len() - 1;
    st.puts.iter().filter(|p| p.cell == n).map(|p| jagua_rs::entities::PlacedItem::new(&s.items[p.item], p.at).shape().bbox().x_max).fold(0.0, f32::max)
}
/// Closes the last sheet and throws what lay there somewhere into the others.
fn close(s: &Set<'_>, st: &State, dice: &mut Dice) -> Option<State> {
    let n = st.rooms.len() - 1;
    if st.plan.len() < 2 { return None; }
    let mut o = st.clone();
    o.rooms.pop();
    o.plan.pop();
    // the one that is the last now begins with its whole length
    let w = s.world(&o.rooms)?;
    for p in &mut o.puts { if p.cell == n { let (c, at) = Table::anywhere(&w, &s.items[p.item], dice)?; (p.cell, p.at) = (c, at); } }
    Some(o)
}
/// Makes the last sheet shorter by moving everything right of a random place to the left.
fn shorter(s: &Set<'_>, st: &State, to: f32, dice: &mut Dice) -> State {
    let mut o = st.clone();
    let n = o.rooms.len() - 1;
    let by = o.rooms[n].w - to;
    let cut = dice.random_range(0.0..o.rooms[n].w);
    o.rooms[n].w = to;
    for p in o.puts.iter_mut().filter(|p| p.cell == n) {
        let b = jagua_rs::entities::PlacedItem::new(&s.items[p.item], p.at).shape().bbox();
        if b.centroid().0 > cut || b.x_max > to { p.at = shifted(p.at, (-by.min(b.x_min.max(0.0)), 0.0)); }
    }
    o
}
const HARD: (usize, usize) = (200, 3);
const SOFT: (usize, usize) = (100, 5);

struct Run<'a> { s: &'a Set<'a>, w: &'a Watch<'a>, until: Instant, best: Option<Nest>, seed: u64 }
impl Run<'_> {
    fn over(&self) -> bool { self.w.stop.load(Relaxed) || Instant::now() >= self.until }
    /// Keeps a layout without overlaps if it is the best, after it was measured once more.
    fn keep(&mut self, st: &State) {
        let n = self.s.nest(&st.plan, &st.rooms, &st.puts, st.left.clone());
        if self.best.as_ref().is_some_and(|b| !n.beats(b, self.s.ask)) || !wrong(&n, self.s.ask).is_empty() { return; }
        (self.w.better)(&n);
        self.best = Some(n);
    }
    /// Shorter and shorter, until the time is over or nothing is to be gained any more.
    fn improve(&mut self, st: State, until: Instant) -> State {
        let (s, w) = (self.s, self.w);
        let began = Instant::now();
        let stop = move || w.stop.load(Relaxed) || Instant::now() >= until;
        let mut dice = Dice::seed_from_u64(self.seed);
        let mut good = st;
        if good.puts.is_empty() || good.rooms.is_empty() { return good; }
        self.squeeze(&mut good, &mut dice, &stop);
        let last = |o: &State| o.rooms.len() - 1;
        let tight = |o: &mut State| { let n = o.rooms.len() - 1; o.rooms[n].w = (reach(s, o) + 1e-3).min(o.rooms[n].w); };
        tight(&mut good);
        let narrow = s.items.iter().flat_map(|i| crate::search::poses(i).into_iter().map(|(m, r)| jagua_rs::entities::PlacedItem::new(i, DTransformation::new(r, (0.0, 0.0)).with_reflection(m)).shape().bbox().width())).fold(f32::INFINITY, f32::min);
        const LEAST: f32 = 0.001;
        let mut step = 0.04;
        // tries that did not work out, the nearest first, all for the same length
        let mut pool: Vec<(f32, State)> = vec![];
        let mut fails = 0;
        let soft = until - (until - began).mul_f64(0.2);
        while !stop() && Instant::now() < soft {
            let long = good.rooms[last(&good)].w;
            let to = long - step * long.max(0.25 * good.rooms.iter().map(|r| r.w).fold(0.0, f32::max));
            let least = floor(s, &good);
            let ends = to < narrow * 0.98 || (fails > 0 && fails % 4 == 0);
            let shut = if ends && least <= 0.0 { close(s, &good, &mut dice) } else { None };
            let closes = shut.is_some();
            let try_it = if let Some(o) = shut { o } else if to < least || to < narrow * 0.98 { if step > LEAST { step = (step / 2.0).max(LEAST); continue; } break; } else if pool.is_empty() || step > LEAST { shorter(s, &good, to, &mut dice) } else {
                // one of the better tries, with two parts exchanged
                let k = (dice.random::<f32>() + dice.random::<f32>() - 1.0).abs() * pool.len() as f32;
                pool[(k as usize).min(pool.len() - 1)].1.clone()
            };
            let Some(world) = s.world(&try_it.rooms) else { break };
            let mut t = Table::new(world, &s.items, &try_it.puts, w.hands, dice.random(), &stop);
            if !closes && !pool.is_empty() && step <= LEAST { t.stir(); }
            let done = t.sort(if step > LEAST && !closes { (20, 1) } else { HARD });
            let mut o = State { puts: t.puts(), ..try_it };
            if done {
                tight(&mut o);
                self.keep(&o);
                good = o;
                pool.clear();
                fails = 0;
                step = (step * 1.5).min(0.06);
            } else if step > LEAST && !closes { step = (step / 2.0).max(LEAST); } else {
                fails += 1;
                if !closes { let l = t.loss(); let i = pool.partition_point(|p| p.0 < l); pool.insert(i, (l, o)); pool.truncate(40); }
            }
        }
        // the last bit, always from the best
        let (from, whole) = (Instant::now(), until.saturating_duration_since(Instant::now()).as_secs_f32().max(1e-3));
        while !stop() {
            let step = 0.0005 + (0.00001 - 0.0005) * (from.elapsed().as_secs_f32() / whole).min(1.0);
            let n = last(&good);
            let to = good.rooms[n].w * (1.0 - step);
            if to < floor(s, &good) { break; }
            let o = shorter(s, &good, to, &mut dice);
            let Some(world) = s.world(&o.rooms) else { break };
            let mut t = Table::new(world, &s.items, &o.puts, w.hands, dice.random(), &stop);
            if t.sort(SOFT) { good = State { puts: t.puts(), ..o }; tight(&mut good); self.keep(&good); }
        }
        good
    }
    fn finish(mut self, st: State, best: &mut Option<Nest>) { if !self.over() { let until = self.until; self.improve(st, until); } *best = self.best; }
    /// Where there are no more sheets: parts that found no place are pushed in between the others.
    fn squeeze(&mut self, st: &mut State, dice: &mut Dice, stop: &(dyn Fn() -> bool + Sync)) {
        let s = self.s;
        for k in 0..st.left.len() { while st.left[k].1 > 0 && !stop() {
            let Some(item) = s.of.iter().position(|p| *p == st.left[k].0) else { break };
            let area: f32 = st.puts.iter().map(|p| s.items[p.item].shape_cd().area()).sum::<f32>() + s.items[item].shape_cd().area();
            if area > st.rooms.iter().map(|r| r.w * r.h).sum() { break; }
            let Some(w) = s.world(&st.rooms) else { return };
            let Some((cell, at)) = Table::anywhere(&w, &s.items[item], dice) else { break };
            let mut puts = st.puts.clone();
            puts.push(Put { item, cell, at });
            let mut t = Table::new(w, &s.items, &puts, self.w.hands, dice.random(), stop);
            if !t.sort(SOFT) { break; }
            st.puts = t.puts();
            st.left[k].1 -= 1;
            self.keep(st);
        } }
        st.left.retain(|l| l.1 > 0);
    }
}

/// Lays the parts out as well as the time allows. Every step forward is told at once, so somebody who has enough can stop it.
pub fn nest(ask: &Ask, w: &Watch<'_>) -> Nest {
    let began = Instant::now();
    let none = Nest { sheets: vec![], left: ask.parts.iter().enumerate().filter(|p| p.1.count > 0).map(|(i, p)| (i, p.count)).collect() };
    // Most parts lie best side by side with straight edges, and there are far fewer such ways to lie. So the first half looks among those,
    // and only then every angle is free. On racks of plates, gussets and rings that is worth 3 to 5 % of the sheet.
    let any = ask.parts.iter().any(|p| p.count > 0 && p.turn == Turn::Any);
    let s = Set::new(ask, any);
    let bad: Vec<(usize, usize)> = none.left.iter().copied().filter(|l| s.things[l.0].is_none()).collect();
    if s.items.is_empty() || ask.stock.is_empty() { return none; }
    let mut mains: Vec<usize> = (0..ask.stock.len()).filter(|i| !ask.stock[*i].rest).collect();
    if mains.is_empty() { mains.push(0); }
    let mut run = Run { s: &s, w, until: began + w.time, best: None, seed: ask.seed };
    let halt = || w.stop.load(Relaxed);
    // a first answer for each size of sheet, however little time there is
    let mut starts: Vec<(usize, State, Nest)> = vec![];
    for m in mains {
        let mut dice = Dice::seed_from_u64(ask.seed ^ m as u64);
        let Some(mut st) = first(&s, m, 150, &mut dice, &halt) else { continue };
        st.left.extend(&bad);
        run.keep(&st);
        let n = s.nest(&st.plan, &st.rooms, &st.puts, st.left.clone());
        starts.push((m, st, n));
    }
    // those that can still become the cheapest
    let area: f64 = s.of.iter().map(|p| ask.parts[*p].outer.area().abs() * ask.parts[*p].count as f64).sum();
    let least = |m: usize| { let k = &ask.stock[m]; if starts.iter().any(|q| q.0 == m && q.1.plan.iter().any(|i| ask.stock[*i].rest)) || ask.inside && !s.holes.is_empty() { 0.0 } else { (area / (k.w * k.h * 0.96)).ceil() * k.price } };
    let price = run.best.as_ref().map_or(f64::INFINITY, |b| b.price(ask));
    let mut hope: Vec<usize> = (0..starts.len()).filter(|i| least(starts[*i].0) <= price + 1e-9).collect();
    hope.sort_by(|a, b| if starts[*a].2.beats(&starts[*b].2, ask) { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater });
    hope.truncate(4);
    let mut best: Option<State> = None;
    if hope.len() > 1 {
        let each = w.time.mul_f64(if any { 0.25 } else { 0.4 } / hope.len() as f64);
        for i in &hope {
            if run.over() { break; }
            let had = run.best.clone();
            let st = run.improve(starts[*i].1.clone(), (Instant::now() + each).min(run.until));
            if run.best != had || best.is_none() { best = Some(st); }
        }
    } else if let Some(i) = hope.first() { best = Some(starts[*i].1.clone()); }
    if let Some(mut st) = best && !run.over() {
        let until = run.until;
        if any {
            st = run.improve(st, began + w.time.mul_f64(0.55));
            let free = Set::new(ask, false);
            Run { s: &free, w, until, best: run.best.take(), seed: ask.seed ^ 1 }.finish(st, &mut run.best);
        } else { run.improve(st, until); }
    }
    let mut n = run.best.unwrap_or(none);
    smaller(&mut n, ask, w);
    fall(&mut n, ask);
    n
}
/// Lets the parts of the last sheet fall towards its lower edge, as far as they are free. It is no shorter for that, but what stays free
/// lies in one place, and a few parts lie in the corner where one looks for them.
fn fall(n: &mut Nest, ask: &Ask) {
    let Some(s) = n.sheets.last_mut() else { return };
    let mut own: Vec<usize> = (0..s.spots.len()).filter(|i| s.spots[*i].inside.is_none()).collect();
    let mut rings: Vec<(Ring, crate::ring::Box2)> = s.spots.iter().map(|q| { let r = ask.parts[q.part].outer.put(&q.at); let b = r.bounds(); (r, b) }).collect();
    let host = |mut i: usize, s: &Laid| { while let Some((h, _)) = s.spots[i].inside { i = h; } i };
    let hosts: Vec<usize> = (0..s.spots.len()).map(|i| host(i, s)).collect();
    for _ in 0..2 {
        own.sort_by(|a, b| rings[*a].1.lo.y.total_cmp(&rings[*b].1.lo.y));
        for &i in &own {
            let mut step = rings[i].1.lo.y - ask.edge;
            while step > 0.5 {
                let r = rings[i].0.put(&Pose { over: false, turn: 0.0, to: Vec2::new(0.0, -step) });
                let b = r.bounds();
                let free = b.lo.y >= ask.edge && own.iter().all(|k| { let q = &rings[*k]; *k == i || !b.grown(ask.gap).meets(&q.1) || apart(&r, &q.0, ask.gap + 1.0) >= ask.gap && !q.0.holds(r.0[0].0) && !r.holds(q.0.0[0].0) });
                if free {
                    rings[i] = (r, b);
                    for k in 0..s.spots.len() { if hosts[k] == i { s.spots[k].at.to.y -= step; } }
                    step = step.min(b.lo.y - ask.edge);
                } else { step *= 0.5; }
            }
        }
    }
}
/// Whether the last sheet can be one that costs less.
fn smaller(n: &mut Nest, ask: &Ask, w: &Watch<'_>) {
    let Some(last) = n.sheets.last() else { return };
    let price = ask.stock[last.stock].price;
    let mut l: Vec<usize> = (0..ask.stock.len()).filter(|i| !ask.stock[*i].rest && ask.stock[*i].price < price - 1e-9).collect();
    l.sort_by(|a, b| ask.stock[*a].price.total_cmp(&ask.stock[*b].price));
    if l.is_empty() || ask.stock[last.stock].rest || w.stop.load(Relaxed) { return; }
    let area: f64 = last.spots.iter().filter(|s| s.inside.is_none()).map(|s| ask.parts[s.part].outer.area().abs()).sum();
    let mut parts = ask.parts.clone();
    for p in &mut parts { p.count = 0; }
    for s in &last.spots { parts[s.part].count += 1; }
    for i in l {
        let k = &ask.stock[i];
        if area > 0.95 * k.w * k.h { continue; }
        let small = Ask { parts: parts.clone(), stock: vec![Stock { count: Some(1), ..k.clone() }], ..ask.clone() };
        let s = Set::new(&small, true);
        let halt = || w.stop.load(Relaxed);
        let mut run = Run { s: &s, w: &Watch { better: &|_| {}, ..*w }, until: Instant::now() + w.time.mul_f64(0.1), best: None, seed: ask.seed };
        let Some(st) = first(&s, 0, 300, &mut Dice::seed_from_u64(ask.seed), &halt) else { return };
        run.keep(&st);
        let until = run.until;
        run.improve(st, until);
        if let Some(b) = run.best.filter(|b| b.left.is_empty() && b.sheets.len() == 1) && let Some(q) = n.sheets.last_mut() {
            *q = Laid { stock: i, ..b.sheets[0].clone() };
            (w.better)(n);
            return;
        }
    }
}

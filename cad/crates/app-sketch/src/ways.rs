//! In which ways a sketch can still move, said in words a person would use.
//!
//! The equations leave some numbers free, but one of those alone means nothing to anybody. So this looks for as many natural
//! motions as there are freedoms: things that slide or turn as a whole come first, then sizes. For what no such motion explains, one
//! thing is picked, as much of the rest as possible is held still, and what is left goes the shortest way.

use ecad_say::Said;
use crate::bites::bites;
use crate::clash::view;
use crate::equations::{Form, NONE, System, Thing};
use crate::linear::{Holder, apart, dot, echelon, mixed, null};
use crate::model::{EntityId, PointId, Sketch};
use crate::names::Names;
use crate::state::Analysis;
use kern_math::{Point2, Vec2};
use std::collections::HashSet;
use std::time::Duration;

/// What kind of motion a way is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    /// Everything that moves goes in the same direction.
    Slide { dir: Vec2 },
    Turn { about: Point2 },
    /// It grows or shrinks, seen from a point that stays.
    Grow { about: Point2 },
    /// Only sizes change, or things make room for them.
    Size,
    Other,
}

/// One way in which a sketch can still move. [`Follow`](crate::Follow) shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// `The slot can slide up and down`
    pub say: Said,
    /// What else goes along, as a second sentence. It may be empty.
    pub also: Said,
    pub kind: Motion,
    /// Everything that moves.
    pub ents: Vec<EntityId>,
    pub pts: Vec<PointId>,
    /// How every point starts off, by its number, and how every radius changes, by the place of its thing in the list.
    /// The fastest of all goes 1 mm for each mm.
    pub go: Vec<Vec2>,
    pub swell: Vec<f64>,
    /// How far a wiggle goes that shows it well, in mm.
    pub amp: f64,
    /// Where the name in `say` is.
    pub at: Point2,
    /// It neither runs straight nor turns about a point, so it has to be followed step by step.
    pub bends: bool,
    /// How many things a person would see moving. The list begins with the fewest.
    pub near: usize,
}

/// What a motion was looked for as.
#[derive(Clone, Copy, PartialEq)]
enum Sought { Any, Slide, Slant, Turn(Point2), Grow, Size, Swell }

/// Which points and radii move, and how fast: two numbers for each point, then one for each thing.
pub(crate) struct Moves {
    pub v: Vec<f64>,
    pub ents: Vec<EntityId>,
    pub pts: Vec<PointId>,
    pub rates: Vec<usize>,
}

/// A motion that was found. The lower `q`, the more natural.
struct Offer { moves: Moves, q: f64, w: Vec<f64> }

/// The sketch as it is looked at.
pub(crate) struct Scene {
    pub sk: Sketch,
    pub names: Names,
    pub s: System,
    /// All unknowns as they are when nothing moves.
    pub x0: Vec<f64>,
    pub used: Vec<PointId>,
}

/// Free numbers that have nothing to do with the others. The rows tell how everything they move goes with each of them.
struct Group {
    k: usize,
    pts: Vec<(PointId, [Vec<f64>; 2])>,
    rad: Vec<(usize, Vec<f64>)>,
    /// The unknowns that these numbers are, if each is one.
    own: Option<Vec<u32>>,
}

/// Something that may be held still.
struct Item { what: What, i: usize, rows: Vec<Vec<f64>>, at: Point2 }
#[derive(Clone, Copy, PartialEq)]
enum What { Radius, Centre, Point, Line }

/// The search in one group.
struct Search {
    /// Directions to slide along, and points to turn about.
    dirs: Vec<Vec2>,
    hubs: Vec<PointId>,
    offers: Vec<Offer>,
    /// For the last resort: what can be picked and held, each thing with one of its rows, and how much two free numbers move
    /// together.
    items: Vec<Item>,
    seeds: Vec<(usize, usize)>,
    much: Vec<Vec<f64>>,
    /// The motions that were taken, made square to each other.
    said: Vec<Vec<f64>>,
}

/// What comes next. A number counts the things of one kind that are gone through.
#[derive(Clone, Copy)]
enum Next { Names, Split, Slide(usize), Turn(usize), Grow(usize), Pick(usize), Alone(usize), Tell(usize), Done }

/// Looking for the ways in small bites, so that a window never waits for it.
pub struct WaysJob {
    scene: Scene,
    groups: std::vec::IntoIter<Group>,
    total: usize,
    group: Group,
    search: Search,
    next: Next,
    ways: Vec<Way>,
}

impl Sketch {
    /// In which ways this can still move: as many as there are freedoms, the most local first.
    pub fn ways(&self) -> Vec<Way> { WaysJob::new(self).finish() }
}

impl WaysJob {
    /// See [`Sketch::ways`].
    pub fn new(sk: &Sketch) -> Self {
        let scene = Scene { sk: sk.clone(), names: Names::default(), s: System::default(), x0: vec![], used: sk.used() };
        Self { scene, groups: vec![].into_iter(), total: 0, group: Group::none(), search: Search::new(), next: Next::Names, ways: vec![] }
    }

    /// Goes on for about this long. Gives how far it is; at 1 the answer is there.
    pub fn step(&mut self, time: Duration) -> f64 {
        bites(time, || self.bite());
        let part = |i: usize, n: usize| i as f64 / n.max(1) as f64;
        let f = match self.next {
            Next::Names => return 0.0,
            Next::Split => return 0.05,
            Next::Done => return 1.0,
            Next::Slide(i) => 0.1 * part(i, self.search.dirs.len()),
            Next::Turn(i) => 0.1 + 0.2 * part(i, self.search.hubs.len()),
            Next::Grow(i) => 0.3 + 0.2 * part(i, self.search.hubs.len()),
            Next::Pick(i) => 0.5 + 0.35 * part(i, self.search.seeds.len()),
            Next::Alone(i) => 0.85 + 0.05 * part(i, self.group.k),
            Next::Tell(_) => 0.9 + 0.1 * part(self.search.said.len(), self.group.k),
        };
        0.1 + 0.89 * (part(self.total - self.groups.len() - 1, self.total) + f / self.total as f64)
    }
    /// The answer, once it is there.
    pub fn result(&self) -> Option<&[Way]> { matches!(self.next, Next::Done).then_some(&self.ways) }
    /// Does all that is left at once.
    pub fn finish(mut self) -> Vec<Way> { while self.bite() {} self.ways }

    /// Does the next thing. False when nothing is left.
    fn bite(&mut self) -> bool {
        self.next = match self.next {
            Next::Names => {
                self.scene.names = self.scene.sk.names();
                Next::Split
            }
            Next::Split => {
                self.scene.s = view(&self.scene.sk).system;
                self.scene.x0.clone_from(&self.scene.s.x);
                let a = Analysis::new(&mut self.scene.s, None);
                self.groups = groups(&a, &self.scene.s).into_iter();
                self.total = self.groups.len();
                self.begin()
            }
            Next::Slide(i) => match self.search.dirs.get(i) {
                Some(&d) => {
                    self.slide(d);
                    if i == 1 { self.sizes(); }
                    Next::Slide(i + 1)
                }
                None => Next::Turn(0),
            },
            Next::Turn(i) => match self.search.hubs.get(i) {
                Some(&c) => { self.turn(c, false); Next::Turn(i + 1) }
                None => if self.is_full() { Next::Tell(0) } else { Next::Grow(0) },
            },
            // sliding and turning does not explain all of it
            Next::Grow(i) => match self.search.hubs.get(i) {
                Some(&c) => { self.turn(c, true); Next::Grow(i + 1) }
                None => { self.seeds(); Next::Pick(0) }
            },
            Next::Pick(i) => match self.search.seeds.get(i) {
                Some(_) => {
                    self.pick(i);
                    // that is enough to choose from
                    if i + 1 >= 24 && (i + 1) % 8 == 0 && self.is_full() { Next::Tell(0) } else { Next::Pick(i + 1) }
                }
                None => if self.is_full() { Next::Tell(0) } else { Next::Alone(0) },
            },
            Next::Alone(i) if i < self.group.k => {
                let mut w = vec![0.0; self.group.k];
                w[i] = 1.0;
                self.offer(Sought::Any, w, 0.0);
                Next::Alone(i + 1)
            }
            Next::Alone(_) => { self.search.offers.sort_by(|a, b| a.q.total_cmp(&b.q)); Next::Tell(0) }
            Next::Tell(i) => match self.search.offers.get_mut(i).filter(|_| self.search.said.len() < self.group.k) {
                Some(o) => {
                    if apart(&mut self.search.said, &o.w) {
                        let m = std::mem::replace(&mut o.moves, Moves { v: vec![], ents: vec![], pts: vec![], rates: vec![] });
                        self.ways.push(self.scene.tell(m));
                    }
                    Next::Tell(i + 1)
                }
                None => self.begin(),
            },
            Next::Done => return false,
        };
        !matches!(self.next, Next::Done)
    }

    /// Turns to the next group.
    fn begin(&mut self) -> Next {
        self.search = Search::new();
        let Some(g) = self.groups.next() else {
            let order = |k: &Motion| match k { Motion::Slide { .. } => 0, Motion::Turn { .. } => 1, Motion::Grow { .. } => 2, Motion::Size => 3, Motion::Other => 4 };
            self.ways.sort_by_key(|w| (w.near, order(&w.kind)));
            return Next::Done;
        };
        self.group = g;
        match self.group.k {
            1 => { self.offer(Sought::Any, vec![1.0], 0.0); Next::Tell(0) }
            2..=24 => { self.around(); Next::Slide(0) }
            // very loose: only see whether all of it slides
            _ => { self.slide_all(); Next::Alone(0) }
        }
    }

    /// Keeps a motion of this group, given by its free numbers.
    fn offer(&mut self, kind: Sought, w: Vec<f64>, more: f64) {
        let v = self.group.open(&w, 2 * self.scene.s.np, self.scene.s.ne);
        if let Some((moves, q)) = self.scene.weigh(v, kind) { self.search.offers.push(Offer { moves, q: q + more, w }); }
    }
    /// Whether the offers say all there is to say about this group. Puts the most natural ones first.
    fn is_full(&mut self) -> bool {
        self.search.offers.sort_by(|a, b| a.q.total_cmp(&b.q));
        let mut base = vec![];
        for o in &self.search.offers { if base.len() < self.group.k { apart(&mut base, &o.w); } }
        base.len() == self.group.k
    }

    /// Looks for motions of one kind, for which each point has one number. `zero` has to stay nothing, and each of `one` is either still
    /// or goes at the common pace: every set of points that goes together, and all of them at once. Other numbers would be a
    /// shear, and no such motion.
    fn family(&mut self, kind: Sought, zero: Vec<Vec<f64>>, one: &[Vec<f64>]) {
        let n = one.len();
        let rows = null(zero, self.group.k).into_iter().map(|w| one.iter().map(|o| dot(o, &w)).chain(w.iter().copied()).collect::<Vec<f64>>());
        let e = echelon(rows, n);
        let is = |v: f64, to: f64| (v - to).abs() < 1e-6;
        for (r, _) in &e { self.offer(if r[..n].iter().all(|&v| is(v, 0.0) || is(v, 1.0)) { kind } else { Sought::Any }, r[n..].to_vec(), 0.0); }
        if e.len() < 2 { return; }
        let all = e.iter().skip(1).fold(e[0].0.clone(), |a, (r, _)| mixed(&a, r, 1.0, 1.0));
        if all[..n].iter().all(|&v| is(v, 1.0)) { self.offer(kind, all[n..].to_vec(), 0.0); }
    }
    fn still(&self) -> Vec<Vec<f64>> { self.group.rad.iter().map(|r| r.1.clone()).collect() }
    fn slide(&mut self, d: Vec2) {
        let p = &self.group.pts;
        let zero = self.still().into_iter().chain(p.iter().map(|(_, [x, y])| mixed(x, y, -d.y, d.x))).collect();
        let one: Vec<_> = p.iter().map(|(_, [x, y])| mixed(x, y, d.x, d.y)).collect();
        self.family(if (d.x * d.y).abs() < 1e-9 { Sought::Slide } else { Sought::Slant }, zero, &one);
    }
    /// Radii that change while no point moves.
    fn sizes(&mut self) {
        let zero = self.group.pts.iter().flat_map(|(_, b)| b.clone()).collect();
        self.family(Sought::Size, zero, &self.still());
    }
    /// Everything turns about a point, or grows away from it.
    fn turn(&mut self, c: PointId, grow: bool) {
        let (x, size) = (&self.scene.x0, self.scene.s.size);
        let c = self.scene.place(c);
        let (mut zero, mut one) = (if grow { vec![] } else { self.still() }, vec![]);
        for (q, [a, b]) in &self.group.pts {
            let d = self.scene.place(*q) - c;
            let l = d.norm2();
            if l < 1e-12 * size * size { zero.extend([a.clone(), b.clone()]); continue; }
            let (out, round) = (d / l.sqrt(), d / l);
            if grow { zero.push(mixed(a, b, -out.y, out.x)); one.push(mixed(a, b, round.x, round.y)); }
            else { zero.push(mixed(a, b, out.x, out.y)); one.push(mixed(a, b, -round.y, round.x)); }
        }
        if one.is_empty() { return; }
        if grow { for (i, r) in &self.group.rad { one.push(r.iter().map(|v| v / x[self.scene.s.r0 + i]).collect()); } }
        self.family(if grow { Sought::Grow } else { Sought::Turn(c) }, zero, &one);
    }
    fn slide_all(&mut self) {
        let (r0, np) = (self.scene.s.r0 as u32, self.scene.s.np);
        let Some(own) = self.group.own.clone() else { return };
        for o in [0, 1] {
            let w: Vec<f64> = own.iter().map(|&v| if v < r0 && v & 1 == o { 1.0 } else { 0.0 }).collect();
            let v = self.group.open(&w, 2 * np, self.scene.s.ne);
            let goes = |p: PointId| { let p = 2 * p.0 as usize; (v[p + o as usize] - 1.0).abs() + v[p + 1 - o as usize].abs() < 1e-6 };
            if self.group.pts.iter().all(|p| goes(p.0)) && self.group.rad.iter().all(|r| v[2 * np + r.0].abs() < 1e-6) { self.offer(Sought::Slide, w, 0.0); }
        }
    }

    /// Finds the points and lines that have to do with this group: what may be slid along and turned about.
    fn around(&mut self) {
        let Self { scene: Scene { sk, s, .. }, group, search, .. } = self;
        let ones: HashSet<PointId> = group.pts.iter().map(|p| p.0).collect();
        let mut mine: HashSet<EntityId> = group.rad.iter().map(|r| sk.ents[r.0].id).collect();
        let mut near = ones.clone();
        for e in &sk.ents { if e.what.points().any(|p| ones.contains(&p)) { mine.insert(e.id); near.extend(e.what.points()); } }
        for k in sk.cons.iter().map(|c| c.kind) {
            if !k.points().any(|p| ones.contains(&p)) && !k.entities().any(|e| mine.contains(&e)) { continue; }
            near.extend(k.points().chain(k.entities().filter_map(|e| sk.entity(e)).flat_map(|e| e.points())));
        }
        search.dirs = vec![Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)];
        for t in &s.things[..s.ne] {
            let Thing::Line { a, b } = *t else { continue };
            if !near.contains(&PointId(a)) && !near.contains(&PointId(b)) { continue; }
            let d = s.at(b) - s.at(a);
            let l = d.norm();
            let d = d / l;
            if l > 1e-9 && d.x.abs().min(d.y.abs()) > 1e-6 && search.dirs.len() < 8 && !search.dirs[2..].iter().any(|o| o.cross(d).abs() < 1e-6) { search.dirs.push(d); }
        }
        let centre: HashSet<PointId> = sk.ents.iter().filter_map(|e| e.what.centre()).collect();
        search.hubs = near.into_iter().collect();
        search.hubs.sort_by_key(|q| (if ones.contains(q) { 2 } else { 0 } + if centre.contains(q) { 0 } else { 1 }, *q));
        search.hubs.truncate(14);
    }

    /// Lists what can be picked and what can be held still.
    fn seeds(&mut self) {
        let Self { scene: Scene { sk, s, .. }, group, search, .. } = self;
        let k = group.k;
        search.much = vec![vec![0.0; k]; k];
        for b in group.pts.iter().flat_map(|p| &p.1).chain(group.rad.iter().map(|r| &r.1)) {
            for (row, bi) in search.much.iter_mut().zip(b) { if *bi != 0.0 { for (m, bj) in row.iter_mut().zip(b) { *m += bi * bj; } } }
        }
        for (i, b) in &group.rad { search.items.push(Item { what: What::Radius, i: *i, rows: vec![b.clone()], at: s.things[*i].round().map_or(Point2::ZERO, |c| s.at(c)) }); }
        for (p, b) in &group.pts {
            let what = if sk.ents.iter().any(|e| e.what.centre() == Some(*p)) { What::Centre } else { What::Point };
            search.items.push(Item { what, i: p.0 as usize, rows: b.to_vec(), at: s.at(p.0) });
        }
        let row = |q: u32| group.pts.binary_search_by_key(&PointId(q), |p| p.0).ok().map(|i| &group.pts[i].1);
        for i in 0..s.ne {
            let Thing::Line { a, b } = s.things[i] else { continue };
            if row(a).is_none() && row(b).is_none() { continue; }
            let (p, q) = (s.at(a), s.at(b));
            let l = p.dist(q);
            let n = (q - p).perp() / if l == 0.0 { 1.0 } else { l };
            search.items.push(Item { what: What::Line, i, rows: [a, b].into_iter().filter_map(row).map(|[x, y]| mixed(x, y, n.x, n.y)).collect(), at: p.lerp(q, 0.5) });
        }
        // equal radii need only one try
        let mut had: Vec<Vec<i64>> = vec![];
        for (i, it) in search.items.iter_mut().enumerate() {
            it.rows.retain(|r| r.iter().any(|v| v.abs() > 1e-9));
            if it.what == What::Line { continue; }
            for (j, r) in it.rows.iter().enumerate() {
                if it.what == What::Radius {
                    let key = r.iter().map(|v| (v * 1e6).round() as i64).collect();
                    if had.contains(&key) { continue; }
                    had.push(key);
                }
                search.seeds.push((i, j));
            }
        }
    }

    /// Moves one thing while as much as possible stays still, the furthest and stiffest first.
    fn pick(&mut self, seed: usize) {
        let Self { scene, group, search, .. } = self;
        let (n, row) = search.seeds[seed];
        let it = &search.items[n];
        // the rounds of a shape rather keep the sides where they are, other circles their centre
        let soft = it.what == What::Radius && scene.names.of(scene.sk.ents[it.i].id).contains(" round");
        let first = |o: What| match o { What::Radius => 30.0, _ if it.what != What::Radius => 0.0, What::Line => if soft { 20.0 } else { 10.0 }, What::Centre => if soft { 10.0 } else { 20.0 }, What::Point => 0.0 };
        let mut order: Vec<(f64, &Item)> = search.items.iter().enumerate().filter(|(i, o)| *i != n && !o.rows.is_empty()).map(|(_, o)| (first(o.what) + o.at.dist(it.at) / scene.s.size, o)).collect();
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut h = Holder::new(group.k);
        h.pick(&it.rows[row]);
        let mut rest = vec![];
        for (_, o) in order {
            if h.left() == 1 { break; }
            if !h.hold(&o.rows) && o.rows.len() > 1 && o.what != What::Line { rest.extend(&o.rows); }
        }
        let kind = if it.what == What::Radius { Sought::Swell } else { Sought::Any };
        let whole = h.least(&search.much);
        // then also with half of what would not stay still
        let half = if h.left() == 1 || rest.is_empty() { None } else {
            for r in rest { h.hold(std::slice::from_ref(r)); }
            h.least(&search.much)
        };
        for (w, more) in [(whole, 0.0), (half, 0.3)] { if let Some(w) = w { self.offer(kind, w, more); } }
    }
}

impl Search {
    fn new() -> Self { Self { dirs: vec![], hubs: vec![], offers: vec![], items: vec![], seeds: vec![], much: vec![], said: vec![] } }
}

impl Group {
    fn none() -> Self { Self { k: 0, pts: vec![], rad: vec![], own: None } }
    /// What all points and radii do when the free numbers go like `w`.
    fn open(&self, w: &[f64], r0: usize, ne: usize) -> Vec<f64> {
        let mut v = vec![0.0; r0 + ne];
        for (p, b) in &self.pts { for o in 0..2 { v[2 * p.0 as usize + o] = dot(&b[o], w); } }
        for (i, b) in &self.rad { v[r0 + i] = dot(b, w); }
        v
    }
}

/// Splits what is free into groups that have nothing to do with each other.
fn groups(a: &Analysis, s: &System) -> Vec<Group> {
    // how each unknown goes with the free numbers
    let mut rows: Vec<Vec<(usize, f64)>> = (0..a.vars.len() as u32).map(|c| match a.row_of(c) { None => vec![(a.free_id[c as usize] as usize, 1.0)], Some(r) => r.free.iter().map(|&(k, v)| (k as usize, v)).collect() }).collect();
    let mut k = a.free.len();
    if let Some(z) = &a.z {
        let e = echelon(z.iter().cloned(), k);
        k = e.len();
        for r in &mut rows { *r = e.iter().enumerate().map(|(j, (z, _))| (j, r.iter().map(|&(i, v)| v * z[i]).sum())).filter(|t: &(usize, f64)| t.1.abs() > 1e-9).collect(); }
    }
    let mut up: Vec<usize> = (0..k).collect();
    let root = |up: &[usize], mut i: usize| { while up[i] != i { i = up[i]; } i };
    let mut tie = |i: usize, j: usize| { let (i, j) = (root(&up, i), root(&up, j)); up[i.max(j)] = i.min(j); };
    for r in &rows { for w in r.windows(2) { tie(w[0].0, w[1].0); } }
    // an equation that bends ties all it speaks about, also what it does not feel just here, like the end of an arc right above its centre
    for e in s.eqs.iter().filter(|e| e.form != Form::Linear) {
        let mut all = e.of.iter().filter(|&&v| v != NONE && a.id[v as usize] != NONE).filter_map(|&v| rows[a.id[v as usize] as usize].first()).map(|t| t.0);
        if let Some(first) = all.next() { for i in all { tie(first, i); } }
    }
    let (mut of, mut slot) = (vec![0; k], vec![0; k]);
    let mut out: Vec<Group> = vec![];
    for i in 0..k {
        let r = root(&up, i);
        if r == i { of[i] = out.len(); out.push(Group { own: a.z.is_none().then(Vec::new), ..Group::none() }); }
        of[i] = of[r];
        let g = &mut out[of[i]];
        slot[i] = g.k;
        g.k += 1;
        if let Some(own) = &mut g.own { own.push(a.vars[a.free[i] as usize]); }
    }
    for (r, &v) in rows.iter().zip(&a.vars) {
        let Some(first) = r.first() else { continue };
        let g = &mut out[of[first.0]];
        let mut b = vec![0.0; g.k];
        for &(i, f) in r { b[slot[i]] = f; }
        let v = v as usize;
        if v >= s.r0 { g.rad.push((v - s.r0, b)); continue; }
        let p = PointId(v as u32 / 2);
        if g.pts.last().is_none_or(|q| q.0 != p) { g.pts.push((p, [vec![0.0; g.k], vec![0.0; g.k]])); }
        if let Some(q) = g.pts.last_mut() { q.1[v & 1] = b; }
    }
    out
}

impl Scene {
    /// Where a point is when nothing moves.
    pub fn place(&self, p: PointId) -> Point2 { let p = 2 * p.0 as usize; Point2::new(self.x0[p], self.x0[p + 1]) }

    /// Whether every constraint would still hold a little further on: straight ahead, or turned about a point. A free point beside its
    /// hub can do either.
    pub fn runs(&mut self, m: &Moves, about: Option<Point2>) -> bool {
        let (size, r0, np) = (self.s.size, self.s.r0, self.s.np);
        let h = 0.02 * size;
        let turn = about.zip(m.pts.first()).map(|(c, &q)| {
            let far = m.pts.iter().map(|&p| self.place(p).dist(c)).fold(0.0, f64::max);
            let (y, x) = (h / far).sin_cos();
            (c, Vec2::new(x, if (self.place(q) - c).cross(m.go(q)) < 0.0 { -y } else { y }))
        });
        for &p in &m.pts {
            let a = self.place(p);
            let q = match turn { None => a + m.go(p) * h, Some((c, z)) => { let d = a - c; c + Vec2::new(z.x * d.x - z.y * d.y, z.y * d.x + z.x * d.y) } };
            (self.s.x[2 * p.0 as usize], self.s.x[2 * p.0 as usize + 1]) = (q.x, q.y);
        }
        for &i in &m.rates { self.s.x[r0 + i] += h * m.v[2 * np + i]; }
        let off = self.s.leftover();
        self.s.x.copy_from_slice(&self.x0);
        off < 1e-7 * size
    }

    /// What a motion does, and how natural it is: that depends most of all on how many things a person would see moving. The largest
    /// move becomes 1. `None` if nothing moves.
    fn weigh(&mut self, mut v: Vec<f64>, kind: Sought) -> Option<(Moves, f64)> {
        let r0 = 2 * self.s.np;
        let top = v[..r0].chunks(2).map(|p| p[0].hypot(p[1])).chain(v[r0..].iter().map(|v| v.abs())).fold(0.0, f64::max);
        if !(top > 1e-9) { return None; }
        for v in &mut v { *v /= top; if v.abs() < 1e-9 { *v = 0.0; } }
        if v.iter().find(|v| v.abs() > 1e-3).is_some_and(|v| *v < 0.0) { for v in &mut v { *v = 0.0 - *v; } }
        let goes = |p: PointId| v[2 * p.0 as usize] != 0.0 || v[2 * p.0 as usize + 1] != 0.0;
        let pts: Vec<PointId> = (0..self.s.np as u32).map(PointId).filter(|&p| goes(p)).collect();
        let (mut ents, mut rates, mut things) = (vec![], vec![], 0.0);
        let mut on = vec![0; self.names.rows.len()];
        for (i, e) in self.sk.ents.iter().enumerate() {
            if v[r0 + i] != 0.0 { rates.push(i); }
            if v[r0 + i] == 0.0 && !e.what.points().any(goes) { continue; }
            ents.push(e.id);
            match self.names.row.get(&e.id) { _ if e.help => things += 0.05, Some(&r) => on[r] += 1, None => things += 1.0 }
        }
        let whole = matches!(kind, Sought::Slide | Sought::Slant | Sought::Turn(_) | Sought::Grow);
        for (r, &n) in self.names.rows.iter().zip(&on) { things += if whole && n == r.ids.len() { 1.0 } else { f64::from(n as u32) }; }
        if kind == Sought::Swell { things = self.sized(&rates).max(1) as f64; } // whatever makes room for it does not count
        let m = Moves { v, ents, pts, rates };
        let (base, holds) = match kind {
            Sought::Any => (1.5, true),
            Sought::Size => (0.05, true),
            Sought::Slide => (0.1, self.runs(&m, None)),
            Sought::Slant => (0.3, self.runs(&m, None)),
            Sought::Turn(c) => (0.4, self.runs(&m, Some(c))),
            Sought::Grow => (6.0, self.runs(&m, None)),
            Sought::Swell => (1.5, self.runs(&m, None)),
        };
        Some((m, things + base + if holds { 0.0 } else { 1.2 }))
    }

    /// How many shapes and single things these radii belong to, without helper lines.
    pub fn sized(&self, rates: &[usize]) -> usize {
        let of = |&i: &usize| { let e = &self.sk.ents[i]; (!e.help).then(|| self.names.row.get(&e.id).map_or(Err(e.id), |r| Ok(*r))) };
        rates.iter().filter_map(of).collect::<HashSet<_>>().len()
    }
}

impl Moves {
    /// How fast a point goes, and in which direction.
    pub fn go(&self, p: PointId) -> Vec2 { let p = 2 * p.0 as usize; Vec2::new(self.v[p], self.v[p + 1]) }
    pub fn goes(&self, p: PointId) -> bool { self.pts.binary_search(&p).is_ok() }
}

//! From the skin of a part to all layers with their strands, times and weights.
use crate::area::{Area, U, and, box_of, has, islands, offset, open, or, size, sub, total};
use crate::fill::{Cutter, GYROID, P2, dist, hatch, link, thin, tour, waves};
use crate::motion::{along as seconds, hop};
use crate::plan::{heights, places};
use crate::settings::{Does, Kind, Pattern, Prop, Seam, Swap, Settings, pitch};
use crate::below::{Over, brim, held, over, lids, share, stout, supports, within};
use crate::tower::Tower;
use crate::notes::{Note, notes};
use crate::section::{round_hole, sections};
use crate::skin::{Place, Shape, Skin};
use crate::tree;
use crate::walls::{Bench, IRON, Run, Start, Shell, Slender};
use rayon::prelude::*;
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
use std::hash::Hash;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// Lets somebody else see how far the work is, and stop it.
#[derive(Clone, Debug, Default)]
pub struct Watch { pub stop: Arc<AtomicBool>, /** In thousandths. */ pub share: Arc<AtomicU32> }
impl Watch {
    pub fn stopped(&self) -> bool { self.stop.load(Relaxed) }
    pub fn at(&self, v: f64) { self.share.fetch_max((v * 1000.0) as u32, Relaxed); }
}

#[derive(Clone, Debug)]
pub struct Step { pub run: Arc<Run>, /** The filament is pulled back on the way here. */ pub pull: bool, /** Which filament, counted from 0. */ pub ink: u8 }

#[derive(Clone, Debug)]
pub struct Layer {
    /// The height of its upper side, and how thick it is.
    pub z: f64, pub h: f64, pub steps: Vec<Step>,
    /// Seconds for this layer, and until it is done.
    pub time: f64, pub until: f64, /** Its strands are laid this many times more slowly, so that it can cool. */ pub slow: f64, pub vol: f64, /** mm² of the part. */ pub area: f64,
}

/// What one kind of strand adds up to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sum { pub len: f64, pub vol: f64, pub time: f64 }

/// A finished print.
#[derive(Clone, Debug)]
pub struct Print {
    pub set: Settings, pub layers: Vec<Layer>, pub place: Place,
    /// Seconds, mm³ laid, mm³ the part has.
    pub time: f64, pub vol: f64, pub solid: f64,
    pub by: [Sum; 8], /** mm in between. */ pub travel: f64, /** How often the filament is pulled back. */ pub pulls: usize,
    /// The part on the plate.
    pub lo: [f64; 3], pub hi: [f64; 3], /** mm² on the plate. */ pub touch: f64, /** Upright round holes, as many as one layer has at most. */ pub holes: usize, pub notes: Vec<Note>, /** Its supports are trees. */ pub trees: bool, /** mm³ of each filament. */ pub inks: Vec<f64>, /** How often the filament is changed on the way. */ pub swaps: usize, /** Where the nozzle is cleaned: left, front, right, back. */ pub tower: Option<[f64; 4]>,
}
impl Print {
    pub fn grams(&self) -> f64 { self.set.grams(self.vol) }
    pub fn metres(&self) -> f64 { self.set.metres(self.vol) }
    pub fn cost(&self) -> f64 { self.grams() / 1000.0 * self.set.price }
    pub fn sum(&self, k: Kind) -> Sum { self.by[k as usize] }
    pub fn height(&self) -> f64 { self.layers.last().map_or(0.0, |l| l.z) }
}

/// Gives everything that is equal one number, in the order it comes.
struct Book<K> { no: HashMap<K, usize>, all: Vec<K> }
impl<K: Hash + Eq + Clone> Book<K> {
    fn new() -> Self { Self { no: HashMap::new(), all: vec![] } }
    fn of(&mut self, k: K) -> usize { if let Some(i) = self.no.get(&k) { return *i; } let i = self.all.len(); self.no.insert(k.clone(), i); self.all.push(k); i }
}

/// One part on the plate: its skin, where it goes, and which filament it gets, counted from 0.
#[derive(Clone, Copy, Debug)]
pub struct Part<'a> { pub shape: Shape<'a>, pub place: Place, pub ink: u8 }

/// Slices a part. None when it was stopped.
pub fn slice(shape: Shape, place: Option<&Place>, set: &Settings, watch: &Watch) -> Option<Print> {
    let skin = Skin::new(shape, place, set.sound().plate);
    let at = [skin.place];
    lay(vec![(skin, 0)], &at, set, watch)
}
/// Slices several parts on one plate. Those of one filament that touch grow together; where two of different ones share a place, it
/// belongs to the later one.
pub fn slice_all(parts: &[Part], set: &Settings, watch: &Watch) -> Option<Print> {
    let mut inks: Vec<u8> = parts.iter().map(|p| p.ink).collect();
    inks.sort_unstable();
    inks.dedup();
    let skins = inks.iter().map(|k| (Skin::of(&parts.iter().filter(|p| p.ink == *k).map(|p| (p.shape, p.place)).collect::<Vec<_>>()), *k)).collect();
    let mut at: Vec<Place> = vec![];
    for p in parts { if !at.contains(&p.place) { at.push(p.place); } }
    lay(skins, &at, set, watch)
}

/// What is filled how, and what is drawn once however often it is there.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Job { Support(usize, bool, bool, u32), Bridges(usize), Slim(usize), Broad(usize, bool), Infill(usize, bool, usize), Patch(usize, usize, bool, usize), Iron(usize, usize, usize, u32) }
/// The walls of an island, and what fills it.
type Crowd = (Vec<Arc<Run>>, Vec<Arc<Run>>);
/// Strands by the islands they lie in.
fn crowds(l: &Area, walls: impl Iterator<Item = Arc<Run>>, inside: Vec<Arc<Run>>) -> Vec<Crowd> {
    if l.iter().filter(|r| size(r) > 0.0).count() < 2 { return vec![(walls.collect(), inside)]; }
    let all = islands(l);
    let boxes: Vec<[i64; 4]> = all.iter().map(|a| box_of(a)).collect();
    let find = |r: &Run| {
        // the middle of a strand, its ends can lie over the edge
        let p = r.p[r.p.len() / 2].map(|v| f64::from(v) * U);
        let out = |b: &[i64; 4]| (b[0] as f64 - p[0]).max(p[0] - b[2] as f64).max(0.0) + (b[1] as f64 - p[1]).max(p[1] - b[3] as f64).max(0.0);
        (0..all.len()).find(|k| out(&boxes[*k]) == 0.0 && has(&all[*k], p[0], p[1])).unwrap_or_else(|| (0..all.len()).min_by(|a, b| out(&boxes[*a]).total_cmp(&out(&boxes[*b]))).unwrap_or(0))
    };
    let mut out: Vec<Crowd> = vec![(vec![], vec![]); all.len()];
    for r in walls { let k = find(&r); out[k].0.push(r); }
    for r in inside { let k = find(&r); out[k].1.push(r); }
    out.retain(|c| !c.0.is_empty() || !c.1.is_empty());
    out
}
struct Lay { bridges: Vec<(Area, f64)>, broad: Area, slim: Area }
/// The floors and roofs of one room, what is filled loosely, and places with a filling of their own.
#[derive(Default)]
struct Room { solid: Area, open: Area, own: Vec<(Area, f64)> }
/// The walls and the filling of everything that has one filament.
struct Body { ink: u8, sid: Vec<usize>, shells: Vec<Shell>, jid: Vec<Vec<usize>>, filled: Vec<Vec<Arc<Run>>> }
/// A thickness as a whole number.
fn whole(h: f64) -> u32 { (h * 10_000.0).round() as u32 }

fn lay(skins: Vec<(Skin, u8)>, at: &[Place], set: &Settings, watch: &Watch) -> Option<Print> {
    let o = &set.sound();
    let (skins, inks): (Vec<Skin>, Vec<u8>) = skins.into_iter().unzip();
    let one = skins.len() == 1;
    let high = skins.iter().map(|s| s.hi[2]).fold(0.0, f64::max);
    let (tops, thick) = heights(&skins, o);
    let n = tops.len();
    watch.at(0.02);
    if watch.stopped() { return None; }

    // 1. sections, of every filament alone and of all together
    let mid: Vec<f64> = (0..n).map(|i| if i == 0 { o.first.min(high) / 2.0 } else { tops[i] - thick[i] / 2.0 }).collect();
    let (mut own, mut open_at) = (vec![], 0);
    for s in &skins { let (shapes, gid, open) = sections(s, &mid, o, watch)?; open_at += open; own.push((shapes, gid)); }
    let (shapes, gid): (Vec<Area>, Vec<usize>) = if one { own[0].clone() } else {
        let mut b = Book::new();
        let gid = (0..n).map(|i| b.of(own.iter().map(|w| w.1[i]).collect::<Vec<_>>())).collect();
        let all = |k: &[usize], from: usize| or(&own.iter().zip(k).skip(from).map(|(w, g)| w.0[*g].as_slice()).collect::<Vec<_>>());
        let shapes = b.all.par_iter().map(|k| all(k, 0)).collect();
        // a place that two want belongs to the later one
        let cut: Vec<Vec<Area>> = (0..own.len()).map(|v| b.all.par_iter().map(|k| { let later = all(k, v + 1); let l = &own[v].0[k[v]]; if later.is_empty() || l.is_empty() { l.clone() } else { sub(l, &later) } }).collect()).collect();
        for (w, c) in own.iter_mut().zip(cut) { let mut b = Book::new(); let id: Vec<usize> = c.into_iter().map(|l| b.of(l)).collect(); w.1 = (0..n).map(|i| { let g: &Vec<usize> = &gid; id[g[i]] }).collect(); w.0 = b.all; }
        (shapes, gid)
    };
    let of = |i: usize| -> &Area { &shapes[gid[i]] };
    let spots = if o.zones.is_empty() { vec![vec![]; n] } else { places(at, &mid, o) };

    // 2. walls
    let done = AtomicU32::new(0);
    let tick = |from: f64, share: f64, all: usize| watch.at(from + share * (done.fetch_add(1, Relaxed) + 1) as f64 / all as f64);
    let lo = [0, 1, 2].map(|k| skins.iter().filter(|s| !s.tri.is_empty()).map(|s| s.lo[k]).fold(f64::INFINITY, f64::min));
    let hi = [0, 1, 2].map(|k| skins.iter().filter(|s| !s.tri.is_empty()).map(|s| s.hi[k]).fold(f64::NEG_INFINITY, f64::max));
    let (lo, hi) = if high > 0.0 { (lo, hi) } else { ([0.0; 3], [0.0; 3]) };
    let corner = [lo[0] as f32, hi[1] as f32];
    // layers that begin their loops alike have the same number
    let start = |i: usize| -> (usize, Start) {
        if let Some(s) = spots[i].iter().find(|s| s.does == Does::Seam) { return (i + 1, Start::Near(s.mid.map(|v| v * U), (f64::from(s.area[0].iter().map(|p| p[0]).max().unwrap_or(0) as i32) - s.mid[0] * U).max(1.0))); }
        match o.seam { Seam::Hidden => (0, Start::Hidden), Seam::Back => (0, Start::Back), Seam::Scattered => (i + 1, Start::Any(i as u32 + 1)) }
    };
    type Key = (usize, bool, u32, usize);
    let bench = |k: &Key| Bench { o, first: k.1, h: f64::from(k.2) / 10_000.0, seam: if k.3 > 0 { start(k.3 - 1).1 } else { start_of(o.seam) } };
    let walls: Vec<(Book<Key>, Vec<usize>, Vec<Shell>)> = own.iter().map(|(shapes, gid)| {
        let mut book = Book::new();
        let sid: Vec<usize> = (0..n).map(|i| book.of((gid[i], i == 0, whole(thick[i]), start(i).0))).collect();
        done.store(0, Relaxed);
        let shells = book.all.par_iter().map(|k| { if watch.stopped() { return Shell::default(); } let s = bench(k).shell(&shapes[k.0], corner); tick(0.15, 0.3, book.all.len() * own.len()); s }).collect();
        (book, sid, shells)
    }).collect();
    if watch.stopped() { return None; }

    // 3. what hangs in the air
    // a wall too thin for a strand is not there for what comes above it
    let real: Vec<Option<Area>> = { let mut l = vec![None; shapes.len()]; for (book, _, shells) in walls.iter().filter(|_| one) { for (k, key) in book.all.iter().enumerate() { if !key.1 && shells[k].slender.iter().any(|s| s.lost) { l[key.0] = Some(stout(&shapes[key.0], f64::from(key.2) / 10_000.0 * 0.51 * U)); } } } l };
    let solid = |g: usize| real[g].as_ref().unwrap_or(&shapes[g]);
    let mut pairs = Book::new();
    let oid: Vec<Option<usize>> = (0..n).map(|i| (i > 0 && gid[i] != gid[i - 1]).then(|| pairs.of((gid[i], gid[i - 1], whole(mid[i] - mid[i - 1]))))).collect();
    done.store(0, Relaxed);
    let props = o.support || o.zones.iter().any(|z| z.does == Does::Support);
    let overs: Vec<Over> = pairs.all.par_iter().map(|(a, b, up)| { if watch.stopped() { return Over::default(); } let v = over(solid(*a), solid(*b), f64::from(*up) / 10_000.0, o); tick(0.45, 0.1, pairs.all.len()); v }).collect();
    let (mut under, mut trees, mut roofs) = (vec![None; n], false, vec![]);
    if props {
        // support ends about 0.2 mm below what it holds, so that it comes off
        let mut ends = vec![vec![]; n];
        for j in 2..n { let low = tops[j] - thick[j]; if let Some(i) = (0..j - 1).rev().take(8).min_by(|a, b| (low - tops[*a] - 0.2).abs().total_cmp(&(low - tops[*b] - 0.2).abs())) { ends[i].push(j); } }
        let all: Vec<Arc<Area>> = overs.par_iter().map(|v| Arc::new(if o.support { held(v) } else { vec![] })).collect();
        let hangs: Vec<Option<Arc<Area>>> = (0..n).into_par_iter().map(|i| {
            let v = oid[i]?;
            let mut l = all[v].clone();
            for s in &spots[i] {
                match s.does {
                    Does::Free => l = Arc::new(sub(&l, &s.area)),
                    Does::Support => { let (a, b, _) = pairs.all[v]; let more = and(&sub(solid(a), &offset(solid(b), 0.05 * U, 100.0)), &s.area); l = Arc::new(or(&[&l, &more])); }
                    _ => {}
                }
            }
            (!l.is_empty()).then_some(l)
        }).collect();
        if o.prop != Prop::Pillars { let (u, p, fewer) = tree::trees(n, &gid, &solid, (&tops, &thick), &ends, &hangs, o, watch); if !fewer || o.prop == Prop::Trees { trees = u.iter().any(|u| u.is_some()); (under, roofs) = (u, p); } }
        if !trees { under = supports(n, &gid, &solid, &ends, &hangs, o, watch); }
    }
    if watch.stopped() { return None; }
    watch.at(0.6);
    let pid = if trees { under.iter().map(|u| u.as_ref().map(|u| u.0)).collect() } else { lids(&under, &mut roofs) };

    // 4. solid and open areas, and the lines that fill them
    let slant = |odd: bool| if odd { FRAC_PI_4 } else { -FRAC_PI_4 };
    let rows = |l: &Area, b: Bench, ang: f64, gap: f64, far: f64, shift: f64| -> Vec<Vec<P2>> { link(&hatch(l, ang, gap, shift, 0.25 * b.w()), l, far).iter().map(|p| thin(p, false, 60.0)).collect() };
    let runs = |b: Bench, k: Kind, l: Vec<Vec<P2>>| -> Vec<Run> { l.iter().map(|p| b.run(k, p, false)).collect() };
    let count = walls.len();
    let mut bodies: Vec<Body> = vec![];
    for (v, ((book, sid, shells), (mine, own_gid))) in walls.into_iter().zip(own).enumerate() {
        let mut rooms = Book::new();
        let all = |i: usize| tops[i] - thick[i] - if i > 0 { o.first - o.layer } else { 0.0 } < o.bottom as f64 * o.layer - 0.01 || tops[n - 1] - tops[i] < o.top as f64 * o.layer - 0.01 || o.infill >= 0.98;
        // every layer whose nearer side is within the thickness of a roof or a floor
        let near_of = |i: usize| -> Vec<usize> { let (low, up) = (o.bottom as f64 * o.layer - 0.01, o.top as f64 * o.layer - 0.01); let mut l: Vec<usize> = (0..i).rev().take_while(|j| tops[i] - tops[*j + 1] < low).chain((i + 1..n).take_while(|j| tops[*j - 1] - tops[i] < up)).map(|j| gid[j]).filter(|g| *g != gid[i]).collect(); l.sort_unstable(); l.dedup(); l };
        let rid: Vec<Option<usize>> = (0..n).map(|i| (!shells[sid[i]].room.is_empty()).then(|| {
            // the walls of the next layer need something to stand on where they lie further in
            let next = (!all(i) && i + 1 < n && own_gid[i + 1] != own_gid[i]).then(|| sid[i + 1]);
            let here = if spots[i].iter().any(|s| matches!(s.does, Does::Fill(_))) { i + 1 } else { 0 };
            rooms.of((sid[i], all(i), if all(i) { vec![] } else { near_of(i) }, next, here))
        })).collect();
        let parts: Vec<Room> = rooms.all.par_iter().map(|(s, all, near, next, here)| {
            let q = &shells[*s].room;
            if *all { return Room { solid: q.clone(), ..Room::default() }; }
            let k = &book.all[*s];
            let walls = next.map(|n| { let s = &shells[n]; sub(&and(q, &mine[book.all[n].0]), &offset(&s.room, 0.15 * U, 100.0)) }).unwrap_or_default();
            let sp = pitch(o.width, f64::from(k.2) / 10_000.0) * U;
            let (mut solid, mut open) = share(q, &near.iter().map(|g| shapes[*g].as_slice()).collect::<Vec<_>>(), &walls, sp);
            let mut own = vec![];
            for s in here.checked_sub(1).iter().flat_map(|i| &spots[*i]) {
                let Does::Fill(f) = s.does else { continue };
                let l = open_up(&and(&open, &s.area), 0.5 * sp);
                if l.is_empty() { continue; }
                open = open_up(&sub(&open, &offset(&s.area, 0.5 * sp, 100.0)), 0.5 * sp);
                if f >= 0.98 { solid = or(&[&solid, &offset(&l, 0.8 * sp, 200.0)]); } else if f > 0.005 { own.push((l, f)); }
            }
            Room { solid, open, own }
        }).collect();
        // bridges are cut out of the solid part, and what is left is told apart into broad and narrow
        let mut lays = Book::new();
        let lid: Vec<Option<usize>> = (0..n).map(|i| rid[i].filter(|r| !parts[*r].solid.is_empty()).map(|r| lays.of((r, oid[i].filter(|v| !overs[*v].bridges.is_empty()))))).collect();
        let key = |r: usize| book.all[rooms.all[r].0];
        let flats: Vec<Lay> = lays.all.par_iter().map(|(r, v)| {
            let sp = bench(&key(*r)).gap();
            let (mut l, mut bridges) = (parts[*r].solid.clone(), vec![]);
            for b in v.iter().flat_map(|v| &overs[*v].bridges) { let r = and(&l, &offset(&b.l, 1.2 * U, 50.0)); if !r.is_empty() { l = sub(&l, &r); bridges.push((r, b.ang)); } }
            let (mut broad, mut slim) = (vec![], vec![]);
            for i in islands(&l) { if offset(&i, -2.4 * sp, 200.0).is_empty() { slim.extend(i); } else { broad.extend(i); } }
            Lay { bridges, broad, slim }
        }).collect();
        if watch.stopped() { return None; }

        // 5. what is equal is drawn once
        let mut jobs = Book::new();
        let wave = |i: usize| if o.pattern == Pattern::Gyroid { i } else { 0 };
        let jid: Vec<Vec<usize>> = (0..n).map(|i| {
            let mut l = vec![];
            if v == 0 && let Some(s) = pid[i] { for top in [false, true] { if !(if top { &roofs[s].0 } else { &roofs[s].1 }).is_empty() { l.push(Job::Support(s, top, i == 0, whole(thick[i]))); } } }
            if let Some(k) = lid[i] { if !flats[k].bridges.is_empty() { l.push(Job::Bridges(k)); } if !flats[k].slim.is_empty() { l.push(Job::Slim(k)); } if !flats[k].broad.is_empty() { l.push(Job::Broad(k, i % 2 == 1)); } }
            if let Some(r) = rid[i] { if !parts[r].open.is_empty() && o.infill > 0.005 { l.push(Job::Infill(r, i % 2 == 1, wave(i))); } for k in 0..parts[r].own.len() { l.push(Job::Patch(r, k, i % 2 == 1, wave(i))); } }
            if o.iron && i > 0 && (i + 1 == n || gid[i + 1] != gid[i]) && !mine[own_gid[i]].is_empty() { l.push(Job::Iron(own_gid[i], if i + 1 == n { usize::MAX } else { gid[i + 1] }, usize::from(i % 2 == 1), whole(thick[i]))); }
            l.into_iter().map(|j| jobs.of(j)).collect()
        }).collect();
        let cutters: Vec<Option<Cutter>> = parts.par_iter().map(|p| (o.pattern == Pattern::Gyroid && !p.open.is_empty()).then(|| Cutter::new(&p.open, 2.0 * U))).collect();
        done.store(0, Relaxed);
        let fill = |b: Bench, l: &Area, c: Option<&Cutter>, odd: bool, i: usize, f: f64| -> Vec<Run> {
            let d = b.gap() / f;
            match o.pattern {
                Pattern::Lines => runs(b, Kind::Infill, rows(l, b, slant(odd), d, 2.2 * d, 0.5)),
                Pattern::Triangles => (0..3).flat_map(|j| runs(b, Kind::Infill, rows(l, b, j as f64 * PI / 3.0, 3.0 * d, 3.6 * d, 0.0))).collect(),
                Pattern::Gyroid => {
                    let period = GYROID * pitch(o.width, o.layer) / f.max(0.001);
                    let (mut p, own);
                    p = vec![];
                    let c = match c { Some(c) => c, None => { own = Cutter::new(l, 2.0 * U); &own } };
                    waves(mid[i] * U, period * U, box_of(l).map(|v| v as f64), 300.0, |q| c.cut(q, &mut p));
                    let l = link(&p, l, 0.75 * period * U).into_iter().filter(|q| q.len() > 2 || dist(q[0], q[1]) > b.w()).map(|p| thin(&p, false, 60.0)).collect();
                    runs(b, Kind::Infill, l)
                }
            }
        };
        let filled: Vec<Vec<Arc<Run>>> = jobs.all.par_iter().map(|j| {
            if watch.stopped() { return vec![]; }
            let r = match j {
                // open lines, close ones right below the part
                Job::Support(s, top, first, h) => {
                    let b = bench(&(0, *first, *h, 0));
                    let d = if *top { 0.7 } else if *first { 1.1 } else { 2.2 } * U;
                    let l = if *top { &roofs[*s].0 } else { &roofs[*s].1 };
                    let broad = if trees && !top && !first { vec![] } else { open(l, if *top { 0.4 } else { 0.9 } * U, 200.0) };
                    let mut r = runs(b, Kind::Support, rows(&broad, b, if *top { FRAC_PI_2 } else { 0.0 }, d, 1.6 * d, 0.5));
                    r.extend(b.slats(&open(&sub(l, &offset(&broad, 0.05 * U, 50.0)), 0.1 * U, 50.0)));
                    r
                }
                // the short way across
                Job::Bridges(k) => { let b = Bench { first: false, ..bench(&key(lays.all[*k].0)) }; flats[*k].bridges.iter().flat_map(|(l, ang)| rows(l, b, *ang, b.gap(), 3.0 * b.gap(), 0.5)).map(|p| b.bridge(&p)).collect() }
                Job::Slim(k) => bench(&key(lays.all[*k].0)).rows(&flats[*k].slim),
                // side by side, turned a quarter from layer to layer
                Job::Broad(k, odd) => { let b = bench(&key(lays.all[*k].0)); runs(b, Kind::Solid, rows(&flats[*k].broad, b, slant(*odd), b.gap(), 3.2 * b.gap(), 0.5)) }
                Job::Infill(r, odd, i) => fill(Bench { first: false, ..bench(&key(*r)) }, &parts[*r].open, cutters[*r].as_ref(), *odd, *i, o.infill),
                Job::Patch(r, k, odd, i) => { let (l, f) = &parts[*r].own[*k]; fill(Bench { first: false, ..bench(&key(*r)) }, l, None, *odd, *i, *f) }
                // across the lines of the top, so that the nozzle flattens them
                Job::Iron(g, next, odd, h) => {
                    let b = bench(&(0, false, *h, 0));
                    let bare = offset(&mine[*g], -0.55 * b.w(), 100.0);
                    let l = open(&if *next == usize::MAX { bare } else { sub(&bare, &offset(&shapes[*next], 0.3 * U, 100.0)) }, 0.6 * U, 100.0);
                    link(&hatch(&l, slant(*odd == 0), IRON * U, 0.5, 0.5 * U), &l, 0.5 * U).iter().map(|p| b.iron(&thin(p, false, 60.0))).collect()
                }
            };
            tick(0.65 + 0.27 * v as f64 / count as f64, 0.27 / count as f64, jobs.all.len());
            r.into_iter().map(Arc::new).collect()
        }).collect();
        if watch.stopped() { return None; }
        bodies.push(Body { ink: inks[v], sid, shells, jid, filled });
    }

    // 6. order and time: brim, support, walls, then the filling, always on to the nearest end, one filament after the other
    let ink_at = |i: usize, ink: u8| o.change.iter().filter(|c| tops[i] - thick[i] > c.0 - 1e-6).max_by(|a, b| a.0.total_cmp(&b.0)).map_or(ink, |c| c.1);
    let brim = if n > 0 { match under.first().and_then(|u| u.as_ref()).filter(|_| o.brim > 0.0) { Some(u) => brim(&or(&[of(0), &u.1]), o), None => brim(of(0), o) } } else { vec![] };
    // which filaments each layer takes, in which order, beginning with the one that is in the nozzle
    let mut now = None;
    let orders: Vec<Vec<(u8, Vec<usize>)>> = (0..n).map(|i| {
        let mut l: Vec<(u8, Vec<usize>)> = vec![];
        for (k, b) in bodies.iter().enumerate() { if shells_empty(b, i) && !(k == 0 && pid[i].is_some()) { continue; } let c = ink_at(i, b.ink); match l.iter_mut().find(|q| q.0 == c) { Some(q) => q.1.push(k), None => l.push((c, vec![k])) } }
        if let Some(k) = l.iter().position(|q| Some(q.0) == now) { l.swap(0, k); }
        if let Some(q) = l.last() { now = Some(q.0); }
        l
    }).collect();
    let mut now = orders.iter().find_map(|l| l.first()).map_or(0, |q| q.0);
    let swaps: Vec<usize> = orders.iter().map(|l| l.iter().filter(|q| { let c = q.0 != now; now = q.0; c }).count()).collect();
    let tower = (o.swap == Swap::Own).then(|| Tower::new(&swaps, &thick, [lo[0], lo[1], hi[0], hi[1]], &under, o)).flatten();
    let first_ink = orders.iter().find_map(|l| l.first()).map_or(0, |q| q.0);
    let (mut at, mut layers, mut by, mut travel, mut pulls, mut until) = ([0.0f32; 2], Vec::with_capacity(n), [Sum::default(); 8], 0.0, 0, 0.0);
    let (mut used, mut last): (Vec<f64>, u8) = (vec![], first_ink);
    for i in 0..n {
        let first = i == 0;
        let (mut steps, mut time, mut vol): (Vec<Step>, f64, f64) = (vec![], if first { 0.0 } else { hop(thick[i], 12.0, 500.0) }, 0.0);
        let mut put = |r: Arc<Run>, ink: u8, at: &mut [f32; 2], steps: &mut Vec<Step>| {
            let (p, e) = (r.start(), r.end());
            let d = ((p[0] - at[0]) as f64).hypot((p[1] - at[1]) as f64);
            // on the way from filling to filling a drip does no harm, as long as the nozzle does not leave the part, and neither does a thread from support to support beside it
            let inside = |k: Kind| k == Kind::Infill || k == Kind::Solid;
            let pull = match steps.last() { None => true, Some(s) => s.ink != ink || d > 1.5 && !((r.kind == Kind::Infill && inside(s.run.kind) || d < 12.0 && r.kind == Kind::Support && s.run.kind == Kind::Support) && within(of(i), *at, p)) };
            if d > 0.05 || pull { travel += d; time += hop(d, o.speed.travel, o.accel); if pull { pulls += 1; time += 2.0 * hop(o.pull, o.pull_speed, 3000.0); } }
            time += r.time;
            vol += r.vol;
            if used.len() <= ink as usize { used.resize(ink as usize + 1, 0.0); }
            used[ink as usize] += r.vol;
            *at = e;
            steps.push(Step { run: r, pull, ink });
        };
        let mut strip = 0;
        for (ink, who) in &orders[i] {
            let ink = *ink;
            if ink != last { if let Some(t) = &tower { for r in t.strip(i, strip, thick[i], o) { put(Arc::new(r), ink, &mut at, &mut steps); } strip += 1; } last = ink; }
            let visit = |l: Vec<&Arc<Run>>, at: &mut [f32; 2], steps: &mut Vec<Step>, put: &mut dyn FnMut(Arc<Run>, u8, &mut [f32; 2], &mut Vec<Step>)| {
                let ends: Vec<_> = l.iter().map(|r| (r.start(), r.end(), !r.closed)).collect();
                for (k, back) in tour(&ends, *at) {
                    // nobody looks at the seam of a support, so its rings begin where the nozzle comes from
                    let r = if back { Arc::new(l[k].turned()) } else if l[k].closed && l[k].kind == Kind::Support { Arc::new(l[k].begun(*at)) } else { l[k].clone() };
                    put(r, ink, at, steps);
                }
            };
            let more = |k: Kind| who.iter().flat_map(|w| bodies[*w].jid[i].iter().flat_map(|j| &bodies[*w].filled[*j])).filter(|r| r.kind == k).collect::<Vec<_>>();
            if first && who.contains(&0) { for r in &brim { put(r.clone(), ink, &mut at, &mut steps); } }
            visit(more(Kind::Support), &mut at, &mut steps, &mut put);
            // one island after the other, each with all that belongs to it, so that the nozzle does not cross the plate again and again
            let walls = who.iter().flat_map(|w| &bodies[*w].shells[bodies[*w].sid[i]].runs).cloned();
            let inside: Vec<Arc<Run>> = [Kind::Solid, Kind::Infill, Kind::Iron].into_iter().flat_map(|k| more(k).into_iter().cloned()).collect();
            let mut isles = crowds(of(i), walls, inside);
            while !isles.is_empty() {
                let far = |l: &[Arc<Run>]| l.iter().take(40).map(|r| { let p = r.start(); (p[0] - at[0]).hypot(p[1] - at[1]) }).fold(f32::INFINITY, f32::min);
                let k = (0..isles.len()).map(|k| (k, far(if isles[k].0.is_empty() { &isles[k].1 } else { &isles[k].0 }))).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |v| v.0);
                let (walls, inside) = isles.swap_remove(k);
                for r in walls { put(r, ink, &mut at, &mut steps); }
                for k in [Kind::Solid, Kind::Infill, Kind::Iron] { visit(inside.iter().filter(|r| r.kind == k).collect(), &mut at, &mut steps, &mut put); }
            }
        }
        // the tower grows with the rest, also where nothing is cleaned
        if let Some(t) = &tower && i <= t.last { for s in strip..t.strips { for r in t.rest(s, thick[i], first, o) { put(Arc::new(r), last, &mut at, &mut steps); } } }
        // small layers need time to cool: their strands are laid more slowly, the moves between them stay fast
        let mut slow = 1.0;
        let own: f64 = steps.iter().map(|s| s.run.time).sum();
        if !first && time < o.least && own > 0.0 {
            let rest = time - own;
            let at = |s: f64| rest + steps.iter().map(|q| seconds(&q.run.p, q.run.closed, (q.run.v / s).max(SLOWEST), o.accel_of(q.run.kind, false), o.corner)).sum::<f64>();
            slow = ((o.least - rest) / own).clamp(1.0, MOST);
            time = at(slow);
            for _ in 0..4 { if slow >= MOST || (time / o.least - 1.0).abs() < 0.005 { break; } slow = (slow * (1.0 + (o.least - time) / (time - rest))).clamp(1.0, MOST); time = at(slow); }
        }
        for s in &steps { let b = &mut by[s.run.kind as usize]; b.len += s.run.len; b.vol += s.run.vol; b.time += if slow > 1.0 { seconds(&s.run.p, s.run.closed, (s.run.v / slow).max(SLOWEST), o.accel_of(s.run.kind, false), o.corner) } else { s.run.time }; }
        // the filament is changed
        time += swaps[i] as f64 * if o.swap == Swap::Hand { HAND } else { OWN };
        until += time;
        layers.push(Layer { z: tops[i], h: thick[i], steps, time, until, slow, vol, area: total(of(i)) / U / U });
        if i % 64 == 0 { watch.at(0.92 + 0.06 * i as f64 / n as f64); if watch.stopped() { return None; } }
    }
    let vol = layers.iter().map(|l| l.vol).sum();
    let round = shapes.iter().map(|s| s.iter().filter(|r| round_hole(r).is_some_and(|h| h.1 > 0.8 * U)).count()).max().unwrap_or(0);
    let mut p = Print {
        set: o.clone(), layers, place: skins[0].place, time: until, vol, solid: skins.iter().map(|s| s.vol).sum(), by, travel, pulls, lo, hi, touch: if n > 0 { total(of(0)) / U / U } else { 0.0 }, holes: round, notes: vec![], trees,
        inks: used, swaps: swaps.iter().sum(), tower: tower.as_ref().map(|t| t.at),
    };
    let thin: Vec<Vec<Slender>> = (0..n).map(|i| bodies.iter().flat_map(|b| b.shells[b.sid[i]].slender.iter().copied()).collect()).collect();
    p.notes = notes(&p, &skins, &tops, &shapes, &gid, &oid, &overs, &under, &thin, open_at);
    if p.swaps > 0 && o.swap == Swap::Own && tower.is_none() { p.notes.push(Note::NoTower); }
    watch.at(1.0);
    Some(p)
}
fn start_of(s: Seam) -> Start { if s == Seam::Back { Start::Back } else { Start::Hidden } }
fn open_up(l: &Area, d: f64) -> Area { open(l, d, 200.0) }
fn shells_empty(b: &Body, i: usize) -> bool { b.shells[b.sid[i]].runs.is_empty() && b.jid[i].is_empty() }
/// Seconds it takes to change the filament by hand, and by the printer itself.
pub const HAND: f64 = 90.0;
pub const OWN: f64 = 45.0;
/// No strand is laid more slowly than this, mm/s.
pub const SLOWEST: f64 = 8.0;
/// Nor this many times more slowly than it could be.
const MOST: f64 = 25.0;

//! From the skin of a part to all layers with their strands, times and weights.
use crate::area::{Area, U, and, box_of, islands, offset, sub, total};
use crate::fill::{Cutter, GYROID, P2, dist, hatch, link, thin, tour, waves};
use crate::motion::{along as seconds, hop};
use crate::settings::{Kind, Pattern, Settings, pitch};
use crate::below::{Over, brim, over, reach_up, share, supports, within};
use crate::notes::{Note, notes};
use crate::section::{round_hole, sections};
use crate::skin::{Place, Shape, Skin};
use crate::walls::{Bench, Run, Shell, Slender};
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
pub struct Step { pub run: Arc<Run>, /** The filament is pulled back on the way here. */ pub pull: bool }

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
    pub by: [Sum; 6], /** mm in between. */ pub travel: f64, /** How often the filament is pulled back. */ pub pulls: usize,
    /// The part on the plate.
    pub lo: [f64; 3], pub hi: [f64; 3], /** mm² on the plate. */ pub touch: f64, /** Upright round holes, as many as one layer has at most. */ pub holes: usize, pub notes: Vec<Note>,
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

/// Slices a part. None when it was stopped.
pub fn slice(shape: Shape, place: Option<&Place>, set: &Settings, watch: &Watch) -> Option<Print> {
    let o = &set.sound();
    let skin = Skin::new(shape, place, o.plate);
    let high = skin.hi[2];
    let mut tops = vec![];
    if !skin.tri.is_empty() && high > 0.0 { tops.push(o.first); while tops.len() < 30_000 { let z = o.first + tops.len() as f64 * o.layer; if z - o.layer / 2.0 >= high - 1e-6 { break; } tops.push(z); } }
    let n = tops.len();
    let thick = |i: usize| o.thick(i == 0);
    let bench = |first: bool| Bench { o, first };
    watch.at(0.02);
    if watch.stopped() { return None; }

    // 1. sections
    let mid: Vec<f64> = tops.iter().enumerate().map(|(i, z)| if i == 0 { o.first.min(high) / 2.0 } else { z - o.layer / 2.0 }).collect();
    let (shapes, gid, open_at) = sections(&skin, &mid, o, watch)?;
    let of = |i: usize| -> &Area { &shapes[gid[i]] };

    // 2. walls
    let mut book = Book::new();
    let sid: Vec<usize> = (0..n).map(|i| book.of((gid[i], i == 0))).collect();
    let done = AtomicU32::new(0);
    let tick = |from: f64, share: f64, all: usize| watch.at(from + share * (done.fetch_add(1, Relaxed) + 1) as f64 / all as f64);
    let corner = [skin.lo[0] as f32, skin.hi[1] as f32];
    let shells: Vec<Shell> = book.all.par_iter().map(|(g, first)| { if watch.stopped() { return Shell::default(); } let s = bench(*first).shell(&shapes[*g], corner); tick(0.15, 0.3, book.all.len()); s }).collect();
    if watch.stopped() { return None; }

    // 3. what hangs in the air
    let mut pairs = Book::new();
    let oid: Vec<Option<usize>> = (0..n).map(|i| (i > 0 && gid[i] != gid[i - 1]).then(|| pairs.of((gid[i], gid[i - 1])))).collect();
    done.store(0, Relaxed);
    let overs: Vec<Over> = pairs.all.par_iter().map(|(a, b)| { if watch.stopped() { return Over::default(); } let v = over(&shapes[*a], &shapes[*b], if *b == gid[0] && n > 1 { mid[1] - mid[0] } else { o.layer }, o); tick(0.45, 0.1, pairs.all.len()); v }).collect();
    let under = if o.support { supports(n, &gid, &shapes, &oid, &overs, o, watch) } else { vec![None; n] };
    if watch.stopped() { return None; }
    watch.at(0.6);

    // 4. solid and open areas
    let mut rooms = Book::new();
    let all = |i: usize| i < o.bottom || i + o.top >= n || o.infill >= 0.98;
    let rid: Vec<Option<usize>> = (0..n).map(|i| (!shells[sid[i]].room.is_empty()).then(|| {
        let mut near: Vec<usize> = if all(i) { vec![] } else { (i.saturating_sub(o.bottom)..=(i + o.top).min(n - 1)).map(|j| gid[j]).filter(|g| *g != gid[i]).collect() };
        near.sort_unstable();
        near.dedup();
        rooms.of((sid[i], all(i), near))
    })).collect();
    let parts: Vec<(Area, Area)> = rooms.all.par_iter().map(|(s, all, near)| { let q = &shells[*s].room; if *all { (q.clone(), vec![]) } else { share(q, &near.iter().map(|g| shapes[*g].as_slice()).collect::<Vec<_>>(), pitch(o.width, o.layer) * U) } }).collect();
    // bridges are cut out of the solid part, and what is left is told apart into broad and narrow
    let mut lays = Book::new();
    let lid: Vec<Option<usize>> = (0..n).map(|i| rid[i].filter(|r| !parts[*r].0.is_empty()).map(|r| lays.of((r, oid[i].filter(|v| !overs[*v].bridges.is_empty()), i == 0)))).collect();
    struct Lay { bridges: Vec<(Area, f64)>, broad: Area, slim: Area }
    let flats: Vec<Lay> = lays.all.par_iter().map(|(r, v, first)| {
        let sp = bench(*first).gap();
        let (mut l, mut bridges) = (parts[*r].0.clone(), vec![]);
        for b in v.iter().flat_map(|v| &overs[*v].bridges) { let r = and(&l, &offset(&b.l, 1.2 * U, 50.0)); if !r.is_empty() { l = sub(&l, &r); bridges.push((r, b.ang)); } }
        let (mut broad, mut slim) = (vec![], vec![]);
        for i in islands(&l) { if offset(&i, -2.4 * sp, 200.0).is_empty() { slim.extend(i); } else { broad.extend(i); } }
        Lay { bridges, broad, slim }
    }).collect();
    if watch.stopped() { return None; }
    watch.at(0.65);

    // 5. the lines that fill them. What is equal is drawn once
    #[derive(Clone, PartialEq, Eq, Hash)]
    enum Job { Support(usize, bool, bool), Bridges(usize), Slim(usize), Broad(usize, bool), Infill(usize, bool, usize) }
    let top_of = reach_up(&under);
    let mut jobs = Book::new();
    let jid: Vec<Vec<usize>> = (0..n).map(|i| {
        let mut l = vec![];
        if let Some(s) = &under[i] { l.push(Job::Support(s.0, top_of[i] < 2, i == 0)); }
        if let Some(k) = lid[i] { if !flats[k].bridges.is_empty() { l.push(Job::Bridges(k)); } if !flats[k].slim.is_empty() { l.push(Job::Slim(k)); } if !flats[k].broad.is_empty() { l.push(Job::Broad(k, i % 2 == 1)); } }
        if let Some(r) = rid[i] && !parts[r].1.is_empty() && o.infill > 0.005 { l.push(Job::Infill(r, i % 2 == 1, if o.pattern == Pattern::Gyroid { i } else { 0 })); }
        l.into_iter().map(|j| jobs.of(j)).collect()
    }).collect();
    let spread: HashMap<usize, &Area> = under.iter().flatten().map(|s| (s.0, &*s.1)).collect();
    let cutters: Vec<Option<Cutter>> = parts.par_iter().map(|p| (o.pattern == Pattern::Gyroid && !p.1.is_empty()).then(|| Cutter::new(&p.1, 2.0 * U))).collect();
    let period = GYROID * pitch(o.width, o.layer) / o.infill.max(0.001);
    done.store(0, Relaxed);
    let filled: Vec<Vec<Arc<Run>>> = jobs.all.par_iter().map(|j| {
        if watch.stopped() { return vec![]; }
        let rows = |l: &Area, b: Bench, ang: f64, gap: f64, far: f64, shift: f64| -> Vec<Vec<P2>> { link(&hatch(l, ang, gap, shift, 0.25 * b.w()), l, far).iter().map(|p| thin(p, false, 60.0)).collect() };
        let runs = |b: Bench, k: Kind, l: Vec<Vec<P2>>| -> Vec<Run> { l.iter().map(|p| b.run(k, p, false)).collect() };
        let slant = |odd: bool| if odd { FRAC_PI_4 } else { -FRAC_PI_4 };
        let r = match j {
            // open lines, close ones right below the part
            Job::Support(s, top, first) => { let b = bench(*first); let d = if *top { 0.7 } else if *first { 1.1 } else { 2.2 } * U; runs(b, Kind::Support, rows(spread[s], b, if *top { FRAC_PI_2 } else { 0.0 }, d, 1.6 * d, 0.5)) }
            // the short way across
            Job::Bridges(k) => { let b = bench(false); flats[*k].bridges.iter().flat_map(|(l, ang)| rows(l, b, *ang, b.gap(), 3.0 * b.gap(), 0.5)).map(|p| b.bridge(&p)).collect() }
            Job::Slim(k) => bench(lays.all[*k].2).rows(&flats[*k].slim),
            // side by side, turned a quarter from layer to layer
            Job::Broad(k, odd) => { let b = bench(lays.all[*k].2); runs(b, Kind::Solid, rows(&flats[*k].broad, b, slant(*odd), b.gap(), 3.2 * b.gap(), 0.5)) }
            Job::Infill(r, odd, i) => {
                let (b, l) = (bench(false), &parts[*r].1);
                let d = b.gap() / o.infill;
                match o.pattern {
                    Pattern::Lines => runs(b, Kind::Infill, rows(l, b, slant(*odd), d, 2.2 * d, 0.5)),
                    Pattern::Triangles => (0..3).flat_map(|j| runs(b, Kind::Infill, rows(l, b, j as f64 * PI / 3.0, 3.0 * d, 3.6 * d, 0.0))).collect(),
                    Pattern::Gyroid => {
                        let mut p = vec![];
                        if let Some(c) = &cutters[*r] { waves((tops[*i] - o.layer / 2.0) * U, period * U, box_of(l).map(|v| v as f64), 300.0, |q| c.cut(q, &mut p)); }
                        let l = link(&p, l, 0.75 * period * U).into_iter().filter(|q| q.len() > 2 || dist(q[0], q[1]) > b.w()).map(|p| thin(&p, false, 60.0)).collect();
                        runs(b, Kind::Infill, l)
                    }
                }
            }
        };
        tick(0.65, 0.27, jobs.all.len());
        r.into_iter().map(Arc::new).collect()
    }).collect();
    if watch.stopped() { return None; }

    // 6. order and time: brim, support, walls, then the filling, always on to the nearest end
    let brim = if n > 0 { brim(of(0), o) } else { vec![] };
    let (mut at, mut layers, mut by, mut travel, mut pulls, mut until) = ([0.0f32; 2], Vec::with_capacity(n), [Sum::default(); 6], 0.0, 0, 0.0);
    for i in 0..n {
        let first = i == 0;
        let (mut steps, mut time, mut vol): (Vec<Step>, f64, f64) = (vec![], if first { 0.0 } else { hop(o.layer, 12.0, 500.0) }, 0.0);
        let mut put = |r: Arc<Run>, at: &mut [f32; 2], steps: &mut Vec<Step>| {
            let (p, e) = (r.start(), r.end());
            let d = ((p[0] - at[0]) as f64).hypot((p[1] - at[1]) as f64);
            // on the way from filling to filling a drip does no harm, as long as the nozzle does not leave the part
            let inside = |k: Kind| k == Kind::Infill || k == Kind::Solid;
            let pull = match steps.last() { None => true, Some(s) => d > 1.5 && !(r.kind == Kind::Infill && inside(s.run.kind) && within(of(i), *at, p)) };
            if d > 0.05 || pull { travel += d; time += hop(d, o.speed.travel, o.accel); if pull { pulls += 1; time += 2.0 * hop(o.pull, o.pull_speed, 3000.0); } }
            time += r.time;
            vol += r.vol;
            *at = e;
            steps.push(Step { run: r, pull });
        };
        let visit = |l: Vec<&Arc<Run>>, at: &mut [f32; 2], steps: &mut Vec<Step>, put: &mut dyn FnMut(Arc<Run>, &mut [f32; 2], &mut Vec<Step>)| {
            let ends: Vec<_> = l.iter().map(|r| (r.start(), r.end(), !r.closed)).collect();
            for (k, back) in tour(&ends, *at) { put(if back { Arc::new(l[k].turned()) } else { l[k].clone() }, at, steps); }
        };
        let more = |k: Kind| jid[i].iter().flat_map(|j| &filled[*j]).filter(|r| r.kind == k).collect::<Vec<_>>();
        if first { for r in &brim { put(r.clone(), &mut at, &mut steps); } }
        visit(more(Kind::Support), &mut at, &mut steps, &mut put);
        for r in &shells[sid[i]].runs { put(r.clone(), &mut at, &mut steps); }
        visit(more(Kind::Solid), &mut at, &mut steps, &mut put);
        visit(more(Kind::Infill), &mut at, &mut steps, &mut put);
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
        until += time;
        layers.push(Layer { z: tops[i], h: thick(i), steps, time, until, slow, vol, area: total(of(i)) / U / U });
        if i % 64 == 0 { watch.at(0.92 + 0.06 * i as f64 / n as f64); if watch.stopped() { return None; } }
    }
    let vol = layers.iter().map(|l| l.vol).sum();
    let mut p = Print { set: o.clone(), layers, place: skin.place, time: until, vol, solid: skin.vol, by, travel, pulls, lo: skin.lo, hi: skin.hi, touch: if n > 0 { total(of(0)) / U / U } else { 0.0 }, holes: shapes.iter().map(|s| s.iter().filter(|r| round_hole(r).is_some_and(|h| h.1 > 0.8 * U)).count()).max().unwrap_or(0), notes: vec![] };
    let thin: Vec<&[Slender]> = sid.iter().map(|s| shells[*s].slender.as_slice()).collect();
    p.notes = notes(&p, &skin, &tops, &shapes, &gid, &oid, &overs, &under, &thin, open_at);
    watch.at(1.0);
    Some(p)
}
/// No strand is laid more slowly than this, mm/s.
pub const SLOWEST: f64 = 8.0;
/// Nor this many times more slowly than it could be.
const MOST: f64 = 25.0;

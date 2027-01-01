//! Taking material away at one height, ring by ring towards the walls, and going along the walls themselves. Both know where the middle of the
//! tool may be, and where there is still something to cut.
use crate::block::{Around, Block};
use crate::form::{Part, disc, inside, mm, oblong};
use crate::tools::{Run, Tool};
use crate::way::{Trail, far};
use app_print::area::{Area, Ring, U, bounds, clean, islands, offset, or, sub, total};
use rayon::prelude::*;
use std::collections::HashMap;

/// How far a round corner of a way may be off, in steps of the grid.
const FINE: f64 = 20.0;
/// What stays below this is not material any more, mm.
pub const REST: f64 = 0.02;

/// Everything on one side that the tool has to stay away from.
pub struct Field<'a> {
    pub part: &'a Part,
    /// The block before anything is cut.
    pub lo: [f64; 3], pub hi: [f64; 3],
    /// Holes that a drill makes: closed for every other tool.
    pub shut: Vec<([f64; 2], f64, f64)>,
    /// The upper edge of the jaws and where they are.
    pub jaws: Option<(f64, Area)>,
    /// Material of a plate that stays around the part. `cut` = the slot around it, once it is cut out; before that only what lies open is milled.
    pub sheet: bool, pub cut: Option<f64>, pub outline: Area,
    pub shadows: HashMap<i64, Area>,
}
fn key(z: f64) -> i64 { (z * 1e4).round() as i64 }
impl<'a> Field<'a> {
    /// Finds what covers what at these heights, all at once.
    pub fn ready(&mut self, l: &[f64]) {
        let mut k: Vec<i64> = l.iter().map(|z| key(*z)).filter(|k| !self.shadows.contains_key(k)).collect();
        k.sort_unstable();
        k.dedup();
        let part = self.part;
        self.shadows.extend(k.par_iter().map(|k| (*k, part.shadow(*k as f64 / 1e4))).collect::<Vec<_>>());
    }
    pub fn shadow(&self, z: f64) -> Area { self.shadows.get(&key(z)).cloned().unwrap_or_else(|| self.part.shadow(z)) }
    /// What a tool with its tip at `z` must not touch.
    pub fn keep(&self, z: f64, r: f64) -> Area {
        let s = self.shadow(z);
        let mut l: Vec<Area> = vec![];
        let shut: Area = self.shut.iter().filter(|h| z < h.2 - 1e-6).map(|h| disc(h.0, h.1)).collect();
        if !shut.is_empty() { l.push(clean(&shut)); }
        if let Some((top, a)) = &self.jaws && z < top + 1.0 { l.push(a.clone()); }
        if self.sheet { l.push(self.frame(&s, z, r)); }
        l.push(s);
        or(&l.iter().map(Vec::as_slice).collect::<Vec<_>>())
    }
    /// What stays of the plate around the part.
    fn frame(&self, shadow: &[Ring], z: f64, r: f64) -> Area {
        let all = vec![oblong([self.lo[0], self.lo[1]], [self.hi[0], self.hi[1]])];
        if z >= self.part.size[2] - 1e-6 { return vec![]; }
        let mut open = offset(&sub(&self.outline, shadow), (2.0 * r + 0.5) * U, 100.0);
        if let Some(w) = self.cut { open = or(&[&open, &offset(&self.outline, w * U, FINE)]); }
        let b = [self.lo[0], self.lo[1], self.hi[0], self.hi[1]].map(|v| (v * U).round() as i64);
        // a small slug would fall out when its last side is cut: it is milled away instead
        islands(&sub(&all, &open)).into_iter().filter(|i| { let q = bounds(&i[0]); (q[0] <= b[0] || q[1] <= b[1] || q[2] >= b[2] || q[3] >= b[3]) || total(i) > (12.0 * r * r + 60.0) * U * U }).flatten().collect()
    }
    /// All the ground that a tool of this size may ever be over.
    fn ground(&self, r: f64) -> Area { let g = r + 0.5; vec![oblong([self.lo[0] - g, self.lo[1] - g], [self.hi[0] + g, self.hi[1] + g])] }
    /// Where the shank and the holder would touch something: everything that is higher than the edges reach.
    fn above(&self, z: f64, t: &Tool, holder: f64, b: Option<&Block>) -> Area {
        let r = holder.max(t.d / 2.0) + 0.3;
        if let Some(b) = b { return if b.top.iter().all(|h| f64::from(*h) <= z + t.flute) { vec![] } else { clean(&Around::new(b, r).above(z + t.flute)) }; }
        if z + t.flute >= self.part.size[2] - 1e-6 { vec![] } else { offset(&self.shadow(z + t.flute), r * U, 200.0) }
    }
    /// Where the middle of the tool may be, so far from everything. `b` = what is there now; without it only the part counts.
    pub fn free(&self, z: f64, t: &Tool, holder: f64, more: f64, b: Option<&Block>) -> Area {
        let r = t.d / 2.0;
        let a = sub(&self.ground(r), &offset(&self.keep(z, r), (r + more) * U, FINE));
        let up = self.above(z, t, holder, b);
        if up.is_empty() { a } else { sub(&a, &up) }
    }
}

struct Piece { k: usize, l: Vec<[f64; 2]>, closed: bool }
/// Pieces of outlines, without what runs along the border of `ground`.
fn pieces(a: &[Ring], g: [f64; 4], k: usize, out: &mut Vec<Piece>) {
    let rim = |p: [f64; 2], q: [f64; 2]| (0..4).any(|i| (p[i % 2] - g[i]).abs() < 2e-3 && (q[i % 2] - g[i]).abs() < 2e-3);
    for r in a {
        let l: Vec<[f64; 2]> = r.iter().map(|p| mm(*p)).collect();
        let n = l.len();
        let cut: Vec<bool> = (0..n).map(|i| rim(l[i], l[(i + 1) % n])).collect();
        let Some(s) = cut.iter().position(|c| *c) else { out.push(Piece { k, l, closed: true }); continue };
        let mut now: Vec<[f64; 2]> = vec![];
        for j in 1..=n {
            let i = (s + j) % n;
            if cut[i] { if now.len() > 1 { out.push(Piece { k, l: std::mem::take(&mut now), closed: false }); } now.clear(); continue; }
            if now.is_empty() { now.push(l[i]); }
            now.push(l[(i + 1) % n]);
        }
        if now.len() > 1 { out.push(Piece { k, l: now, closed: false }); }
    }
}
/// The parts of it whose places are all right.
fn low(p: Piece, ok: &dyn Fn([f64; 2]) -> bool) -> Vec<Piece> {
    let good: Vec<bool> = p.l.iter().map(|q| ok(*q)).collect();
    let Some(s) = good.iter().position(|g| !*g) else { return vec![p] };
    // the last place of a closed one is its first
    let n = if p.closed { p.l.len() - 1 } else { p.l.len() };
    let mut o = vec![];
    let mut now: Vec<[f64; 2]> = vec![];
    for j in 0..=n {
        let i = if p.closed { (s + j) % n } else { j };
        if i < n && good[i] { now.push(p.l[i]); if j < n { continue; } }
        if now.len() > 1 { o.push(Piece { k: p.k, l: std::mem::take(&mut now), closed: false }); }
        now.clear();
    }
    o
}
/// No longer steps than this.
fn walk(l: &[[f64; 2]], closed: bool, step: f64) -> Vec<[f64; 2]> {
    let mut o = vec![l[0]];
    let n = l.len();
    for i in 0..if closed { n } else { n - 1 } {
        let (a, b) = (l[i], l[(i + 1) % n]);
        let k = (far(a, b) / step).ceil().max(1.0);
        for j in 1..=k as usize { let t = j as f64 / k; o.push(if j == k as usize { b } else { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t] }); }
    }
    o
}

/// How a tool goes about it.
#[derive(Clone, Copy)]
pub struct How { pub tool: Tool, pub run: Run, pub holder: f64, /** Stays on the walls. */ pub more: f64 }

/// Into the material: down where nothing is, else on a slope along `l`. Gives where along it the depth is reached.
fn enter(t: &mut Trail, l: &[[f64; 2]], closed: bool, z: f64, how: &How) -> usize {
    let c = t.block.c;
    let top = t.block.highest(l[0][0], l[0][1], t.cutter.r + c);
    t.hop(l[0], z);
    if top <= z + REST { t.to([l[0][0], l[0][1], z], how.run.down); return 0; }
    let long: f64 = l.windows(2).map(|w| far(w[0], w[1])).sum();
    if long < t.cutter.r * 0.5 { t.to([l[0][0], l[0][1], z], how.run.down * 0.5); return 0; }
    // three degrees
    let lean = 0.052;
    let feed = how.run.feed * 0.7;
    let mut h = t.at.map_or(top, |a| a[2]);
    if h > top + 0.1 { h = top + 0.1; t.to([l[0][0], l[0][1], h], how.run.down); }
    if closed {
        let mut i = 0;
        while h > z + 1e-9 { let j = (i + 1) % (l.len() - 1); h = (h - far(l[i], l[j]) * lean).max(z); t.to([l[j][0], l[j][1], h], feed); i = j; }
        return i;
    }
    // to and fro at its beginning
    let room = (t.cutter.r * 4.0).max(6.0);
    let mut end = 1;
    let mut s = far(l[0], l[1]);
    while end + 1 < l.len() && s < room { s += far(l[end], l[end + 1]); end += 1; }
    let (mut i, mut on) = (0usize, true);
    while h > z + 1e-9 || i != 0 {
        if on && i == end { on = false; } else if !on && i == 0 { on = true; }
        let j = if on { i + 1 } else { i - 1 };
        h = (h - far(l[i], l[j]) * lean).max(z);
        t.to([l[j][0], l[j][1], h], feed);
        i = j;
    }
    0
}

/// Clears everything at this height that is still there and may go.
pub fn clear(f: &Field, t: &mut Trail, z: f64, how: &How) {
    let r = how.tool.d / 2.0;
    let c = t.block.c;
    // nothing to do for it anywhere: found without any outline
    if t.block.top.iter().all(|h| f64::from(*h) <= z + REST) { return; }
    let base = f.keep(z, r);
    let up = f.above(z, &how.tool, how.holder, Some(&*t.block));
    let ground = f.ground(r);
    let g = { let b = bounds(&ground[0]); [b[0], b[1], b[2], b[3]].map(|v| v as f64 / U) };
    let s = how.run.beside.min(r * 1.6);
    let less = |a: Area| if up.is_empty() { a } else { sub(&a, &up) };
    let mut l: Vec<Piece> = vec![];
    if base.is_empty() {
        // from the outside inwards
        let mut k = 0usize;
        let mut all = vec![];
        loop {
            let a = offset(&ground, -(r + 0.5 - (r - s).max(0.0) + s * k as f64) * U, FINE);
            if a.is_empty() || k > 4000 { break; }
            all.push(less(a));
            k += 1;
        }
        let n = all.len();
        for (k, a) in all.iter().enumerate() { let mut p = vec![]; pieces(a, [f64::NAN; 4], n - k, &mut p); for mut q in p { q.l.reverse(); l.push(q); } }
        // the last strip in the middle
        if let Some(b) = all.last().and_then(|a| a.first()).map(|r| bounds(r)) {
            let q = [b[0], b[1], b[2], b[3]].map(|v| v as f64 / U);
            let (w, d) = (q[2] - q[0], q[3] - q[1]);
            if w.min(d) / 2.0 > r * 0.9 { let m = [(q[0] + q[2]) / 2.0, (q[1] + q[3]) / 2.0]; let e = (w - d).abs() / 2.0; l.push(Piece { k: 0, l: if w > d { vec![[m[0] - e, m[1]], [m[0] + e, m[1]]] } else { vec![[m[0], m[1] - e], [m[0], m[1] + e]] }, closed: false }); }
        }
    } else {
        // each from the one before: small steps of an outline are quick to make, large ones fold its hollows inside out
        let mut a = offset(&base, (r + how.more) * U, FINE);
        for k in 0..4000 {
            let q = less(sub(&ground, &a));
            if q.iter().all(|r| total(std::slice::from_ref(r)).abs() < 1.0) { break; }
            pieces(&q, g, k, &mut l);
            a = offset(&a, s * U, FINE * 2.0);
        }
    }
    // steps so short that nothing is missed between them
    let step = (c * 1.5).max(r / 4.0).min(r).max(0.05);
    let mut l: Vec<Piece> = l.into_iter().map(|p| Piece { l: walk(&p.l, p.closed, step), ..p }).collect();
    // those that only pass through air are left out before the order is made
    { let (b, rr) = (&*t.block, (r - c).max(r * 0.5)); l = l.into_par_iter().filter(|p| p.l.windows(2).any(|w| b.highest_along(w[0], w[1], rr) > z + REST)).collect(); }
    // never into what the levels above left standing: that would be far too much at once
    { let (b, rr, high) = (&*t.block, (r - how.more - 1.5 * c).max(r * 0.5), z + how.run.deep * 1.3 + 0.05); if b.top.iter().any(|h| f64::from(*h) > high) { l = l.into_par_iter().flat_map_iter(|p| low(p, &|q| b.highest(q[0], q[1], rr) <= high)).collect(); } }
    if l.is_empty() { return; }
    let free = less(sub(&ground, &offset(&base, (r + how.more - 0.01).max(0.0) * U, FINE)));
    // a ring waits for the ones beside it that are further from the wall
    let cell = s.max(step) * 1.05;
    let at = |p: [f64; 2]| ((p[0] / cell).floor() as i32, (p[1] / cell).floor() as i32);
    let mut spots: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
    for (i, p) in l.iter().enumerate() { for q in &p.l { let v = spots.entry(at(*q)).or_default(); if v.last() != Some(&(i as u32)) { v.push(i as u32); } } }
    let mut wait = vec![0u32; l.len()];
    let mut next: Vec<Vec<u32>> = vec![vec![]; l.len()];
    for (i, p) in l.iter().enumerate() {
        let mut o: Vec<u32> = vec![];
        for q in &p.l { let (x, y) = at(*q); for dx in -1..=1 { for dy in -1..=1 { if let Some(v) = spots.get(&(x + dx, y + dy)) { for j in v { if l[*j as usize].k == p.k + 1 && !o.contains(j) { o.push(*j); } } } } } }
        wait[i] = o.len() as u32;
        for j in o { next[j as usize].push(i as u32); }
    }
    let mut ready: Vec<usize> = (0..l.len()).filter(|i| wait[*i] == 0).collect();
    while !ready.is_empty() {
        let here = t.at.map_or([f.lo[0], f.lo[1]], |a| [a[0], a[1]]);
        let best = (0..ready.len()).min_by(|a, b| { let d = |i: usize| { let p = &l[ready[i]]; if p.closed { p.l.iter().map(|q| far(*q, here)).fold(f64::INFINITY, f64::min) } else { far(p.l[0], here) } }; d(*a).total_cmp(&d(*b)).then(ready[*a].cmp(&ready[*b])) }).unwrap_or(0);
        let i = ready.swap_remove(best);
        ring(t, &l[i], z, how, &free, here, s);
        for j in std::mem::take(&mut next[i]) { wait[j as usize] -= 1; if wait[j as usize] == 0 { ready.push(j as usize); } }
    }
}

/// Whether the middle of the tool may go straight from here to there.
fn clear_way(free: &[Ring], a: [f64; 2], b: [f64; 2]) -> bool { let n = (far(a, b) / 0.3).ceil().max(1.0) as usize; (0..=n).all(|i| { let k = i as f64 / n as f64; inside(free, a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k) }) }

fn ring(t: &mut Trail, p: &Piece, z: f64, how: &How, free: &[Ring], here: [f64; 2], s: f64) {
    let r = t.cutter.r;
    let rr = (r - t.block.c).max(r * 0.5);
    let mut l = p.l.clone();
    let solid = |b: &Block, a: [f64; 2], q: [f64; 2]| b.highest_along(a, q, rr) > z + REST;
    let mut flag: Vec<bool> = l.windows(2).map(|w| solid(t.block, w[0], w[1])).collect();
    let n = flag.len();
    if !flag.contains(&true) { return; }
    let whole = p.closed && !flag.contains(&false);
    if p.closed {
        // begin where it comes out of the air, or right here
        let s = if whole { (0..n).min_by(|a, b| far(l[*a], here).total_cmp(&far(l[*b], here))).unwrap_or(0) } else { (0..n).filter(|i| flag[*i] && !flag[(*i + n - 1) % n]).min_by(|a, b| far(l[*a], here).total_cmp(&far(l[*b], here))).unwrap_or(0) };
        l.pop();
        l.rotate_left(s);
        l.push(l[0]);
        flag.rotate_left(s);
    }
    // short stretches of air are passed without lifting
    let long = 3.0 * r + 2.0;
    let mut runs: Vec<(usize, usize)> = vec![];
    let mut i = 0;
    while i < n {
        if !flag[i] { i += 1; continue; }
        let mut j = i;
        while j < n && flag[j] { j += 1; }
        match runs.last_mut() { Some(q) if l[q.1..=i].windows(2).map(|w| far(w[0], w[1])).sum::<f64>() < long => q.1 = j, _ => runs.push((i.saturating_sub(usize::from(!whole)), j)) }
        i = j;
    }
    for (a, b) in runs {
        let q = &l[a..=b];
        let mut from = 0;
        let linked = t.at.is_some_and(|w| {
            let d = far([w[0], w[1]], q[0]);
            (w[2] - z).abs() < 1e-6 && (d < 1e-6 || d < 8.0 * r + 5.0 && clear_way(free, [w[0], w[1]], q[0]) && (d <= 2.2 * s || !solid(t.block, [w[0], w[1]], q[0])))
        });
        if linked { t.along(&[q[0]], z, how); } else { from = enter(t, q, whole && b - a == n, z, how); }
        t.along(&q[from..], z, how);
        // where the way down was still too high
        if from > 0 { t.along(&q[..=from], z, how); }
    }
}
impl Trail<'_> {
    /// Along these places, slower where more of the tool cuts.
    fn along(&mut self, l: &[[f64; 2]], z: f64, how: &How) {
        let r = self.cutter.r;
        for (i, p) in l.iter().enumerate() {
            let Some(a) = self.at else { return };
            let d = far([a[0], a[1]], *p);
            if d < 1e-9 { continue; }
            let way = [(p[0] - a[0]) / d, (p[1] - a[1]) / d];
            let mut b = self.block.bite(a[0], a[1], z, way, r);
            // around a corner it sees the wall a little before
            if let Some(q) = l.get(i + 1) { let e = far(*p, *q).max(1e-9); b = b.max(self.block.bite(p[0], p[1], z, [(q[0] - p[0]) / e, (q[1] - p[1]) / e], r)); }
            let k = if b <= 0.57 { 1.0 } else if b <= 0.7 { 0.85 } else if b <= 0.82 { 0.7 } else { 0.5 };
            self.to([p[0], p[1], z], how.run.feed * k);
        }
    }
}

/// Where the walls are, to be found quickly.
pub struct Walls { cell: f64, at: HashMap<(i32, i32), Vec<u32>> }
impl Walls {
    pub fn new(p: &Part, but: impl Fn(usize) -> bool) -> Self {
        let cell = 2.0;
        let mut at: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, w) in p.walls.iter().enumerate() {
            if but(i) { continue; }
            let n = (far(w.a, w.b) / (cell * 0.5)).ceil().max(1.0) as usize;
            for k in 0..=n { let t = k as f64 / n as f64; let v = at.entry((((w.a[0] + (w.b[0] - w.a[0]) * t) / cell).floor() as i32, ((w.a[1] + (w.b[1] - w.a[1]) * t) / cell).floor() as i32)).or_default(); if v.last() != Some(&(i as u32)) { v.push(i as u32); } }
        }
        Self { cell, at }
    }
    /// The wall that a tool touches here, and the place on it.
    fn touch(&self, p: &Part, q: [f64; 2], r: f64, ok: impl Fn(usize) -> bool) -> Option<([f64; 2], f64)> {
        let k = (r / self.cell).ceil() as i32 + 1;
        let c = [0, 1].map(|i| (q[i] / self.cell).floor() as i32);
        let mut best: Option<(f64, [f64; 2], f64)> = None;
        for x in c[0] - k..=c[0] + k { for y in c[1] - k..=c[1] + k { for i in self.at.get(&(x, y)).into_iter().flatten() {
            let w = &p.walls[*i as usize];
            let v = [w.b[0] - w.a[0], w.b[1] - w.a[1]];
            let t = (((q[0] - w.a[0]) * v[0] + (q[1] - w.a[1]) * v[1]) / (v[0] * v[0] + v[1] * v[1])).clamp(0.0, 1.0);
            let m = [w.a[0] + v[0] * t, w.a[1] + v[1] * t];
            let d = far(m, q);
            if (d - r).abs() < 0.03 && best.is_none_or(|b| d < b.0) && ok(*i as usize) { best = Some((d, m, p.walls[*i as usize].hi)); }
        } } }
        best.map(|b| (b.1, b.2))
    }
}

/// Stretches of walls that are finished, with their heights.
#[derive(Default)]
pub struct Done { at: HashMap<(i32, i32), Vec<([f64; 2], [f64; 2], f64, f64)>> }
impl Done {
    fn put(&mut self, a: [f64; 2], b: [f64; 2], z: f64, top: f64) {
        let n = far(a, b).ceil().max(1.0) as usize;
        for k in 0..=n { let t = k as f64 / n as f64; let v = self.at.entry(((a[0] + (b[0] - a[0]) * t).floor() as i32, (a[1] + (b[1] - a[1]) * t).floor() as i32)).or_default(); if v.last() != Some(&(a, b, z, top)) { v.push((a, b, z, top)); } }
    }
    fn has(&self, q: [f64; 2], z: f64, top: f64) -> bool {
        let c = q.map(|v| v.floor() as i32);
        (c[0] - 1..=c[0] + 1).any(|x| (c[1] - 1..=c[1] + 1).any(|y| self.at.get(&(x, y)).is_some_and(|l| l.iter().any(|(a, b, z0, z1)| {
            if *z0 > z + 0.01 || *z1 < top - 0.01 { return false; }
            let v = [b[0] - a[0], b[1] - a[1]];
            let t = (((q[0] - a[0]) * v[0] + (q[1] - a[1]) * v[1]) / (v[0] * v[0] + v[1] * v[1]).max(1e-12)).clamp(0.0, 1.0);
            far([a[0] + v[0] * t, a[1] + v[1] * t], q) < 0.05
        }))))
    }
}

/// Along the walls at this height, touching them. `last` = the height of the pass before, `done` = where tools have been.
pub fn walls(f: &Field, t: &mut Trail, w: &Walls, z: f64, last: f64, how: &How, done: &mut Done, pick: &(dyn Fn(usize) -> bool + Sync)) {
    let r = how.tool.d / 2.0;
    let free = f.free(z, &how.tool, how.holder, 0.0, Some(&*t.block));
    let mut l: Vec<Vec<[f64; 2]>> = vec![];
    let mut new = vec![];
    let thick = (r - how.more - 1.5 * t.block.c).max(r * 0.5);
    let full = |b: &Block, p: [f64; 2]| b.highest(p[0], p[1], thick) > z + how.run.deep + 0.05;
    for q in &free {
        let p: Vec<[f64; 2]> = q.iter().map(|p| mm(*p)).collect();
        let p = walk(&p, true, (r / 3.0).clamp(0.1, 1.0));
        let n = p.len() - 1;
        let ok = |i: usize| { let w = &f.part.walls[i]; w.hi > z + 0.01 && w.lo < last - 0.01 && pick(i) };
        let touch: Vec<Option<([f64; 2], f64)>> = p[..n].par_iter().map(|q| w.touch(f.part, *q, r, ok)).collect();
        let mut on: Vec<bool> = touch.iter().map(|m| m.is_some_and(|(m, hi)| !done.has(m, z, last.min(hi)))).collect();
        new.push((touch, on.iter().zip(&p).map(|(o, q)| *o && !full(t.block, *q)).collect::<Vec<bool>>(), far(p[0], p[1]).max((r / 3.0).clamp(0.1, 1.0)) * 1.3 + 0.05));
        // never into what was not cleared before: that would be far too much at once
        for i in 0..n { if on[i] && full(t.block, p[i]) { on[i] = false; } }
        // a gap of a step or two is only the way round a corner
        for i in 0..n { if !on[i] && !full(t.block, p[i]) && on[(i + n - 1) % n] && (on[(i + 1) % n] || on[(i + 2) % n]) { on[i] = true; } }
        if !on.contains(&true) { continue; }
        let Some(s) = (0..n).find(|i| on[*i] && !on[(i + n - 1) % n]) else { let mut o = p; let k = (0..n).min_by(|a, b| far(o[*a], here(t, f)).total_cmp(&far(o[*b], here(t, f)))).unwrap_or(0); o.pop(); o.rotate_left(k); let first = o[0]; o.push(first); let more = o[1..].to_vec(); let mut far_on = 0.0; let mut a = first; for q in more { if far_on >= 0.8 { break; } far_on += far(a, q); a = q; o.push(q); } l.push(o); continue };
        let mut now: Vec<[f64; 2]> = vec![];
        for j in 0..=n {
            let i = (s + j) % n;
            if j < n && on[i] { if now.is_empty() && !full(t.block, p[(i + n - 1) % n]) { now.push(p[(i + n - 1) % n]); } now.push(p[i]); } else { if !now.is_empty() { if (j < n || !on[i]) && !full(t.block, p[i]) { now.push(p[i]); } l.push(std::mem::take(&mut now)); } }
        }
    }
    for (touch, on, step) in new { let n = on.len(); for i in 0..n { let j = (i + 1) % n; if on[i] && let (Some((a, h)), Some((b, _))) = (touch[i], touch[j]) && far(a, b) < step { done.put(a, b, z, last.min(h)); } } }
    let may = |p: [f64; 2]| inside(&free, p[0], p[1]);
    while !l.is_empty() {
        let h = here(t, f);
        let i = (0..l.len()).min_by(|a, b| far(l[*a][0], h).total_cmp(&far(l[*b][0], h))).unwrap_or(0);
        let q = l.swap_remove(i);
        let n = q.len();
        if n < 2 { continue; }
        let unit = |a: [f64; 2], b: [f64; 2]| { let d = far(a, b).max(1e-9); [(b[0] - a[0]) / d, (b[1] - a[1]) / d] };
        // in and out on a quarter of a circle, away from the wall, which is at the right
        let swing = |p: [f64; 2], d: [f64; 2], out: bool| -> Vec<[f64; 2]> {
            for g in [0.6, 0.3, 0.15] {
                let g = (r * g).max(0.1);
                let m = [p[0] - d[1] * g, p[1] + d[0] * g];
                let l: Vec<[f64; 2]> = (0..=8).map(|i| { let a = f64::from(i) / 8.0 * std::f64::consts::FRAC_PI_2 * if out { 1.0 } else { -1.0 }; let (s, c) = a.sin_cos(); let v = [d[1] * g, -d[0] * g]; [m[0] + v[0] * c - v[1] * s, m[1] + v[1] * c + v[0] * s] }).collect();
                if l[1..].iter().all(|p| may(*p) && !full(t.block, *p)) { return l; }
            }
            vec![p]
        };
        let e = swing(q[n - 1], unit(q[n - 2], q[n - 1]), true);
        let mut a = swing(q[0], unit(q[0], q[1]), false);
        a.reverse();
        let start = a[0];
        t.hop(start, z);
        // it may be over what is still there: then slowly
        let full = t.block.highest(start[0], start[1], (r - t.block.c).max(r * 0.5)) > z + REST;
        t.to([start[0], start[1], z], if full { how.run.down * 0.5 } else { how.run.down });
        for p in a[1..].iter().chain(&q[1..]).chain(&e[1..]) { t.to([p[0], p[1], z], how.run.feed * 0.9); }
    }
}
fn here(t: &Trail, f: &Field) -> [f64; 2] { t.at.map_or([f.lo[0], f.lo[1]], |a| [a[0], a[1]]) }

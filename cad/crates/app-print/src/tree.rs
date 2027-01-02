//! Supports like trees: thin trunks that start on the plate beside the part, lean and join on their way, and carry a thin roof right below
//! each place that hangs. Found from above to below: every layer the trunks move a little, towards each other and always to where a way
//! down to the plate is free. What has no way to the plate stands on the part, as a pillar does.
use crate::area::{Area, U, around, box_of, lack, offset, open, or, sub};
use crate::below::Under;
use crate::settings::Settings;
use crate::work::Watch;
use rayon::prelude::*;
use std::f64::consts::TAU;
use std::sync::Arc;

/// How far a trunk leans: sideways for one up. 40° from upright.
const LEAN: f64 = 0.84;
/// The thinnest trunk, from its middle to the middle of its strand, mm; how much it grows for each mm down; and the thickest.
const THIN: f64 = 0.5;
const GROWS: f64 = 0.035;
const THICK: f64 = 5.0;
/// How far the roof reaches from a tip, mm.
const COVER: f64 = 2.1;
/// Steps to one distance of 0.1 mm.
const FINE: f32 = 10.0;

/// Distances on a grid in tenths of a mm, up to 25 mm.
struct Far(Vec<u8>);
struct Grid { at: [f64; 2], cell: f64, n: [usize; 2] }
impl Grid {
    /// Between the places it knows. Outside of the grid it is far from everything.
    fn of(&self, f: &Far, p: [f64; 2]) -> f64 {
        let q = [(p[0] - self.at[0]) / self.cell - 0.5, (p[1] - self.at[1]) / self.cell - 0.5];
        if q[0] < 0.0 || q[1] < 0.0 || q[0] >= (self.n[0] - 1) as f64 || q[1] >= (self.n[1] - 1) as f64 { return 0.0; }
        let (i, j) = (q[0] as usize, q[1] as usize);
        let (u, v) = (q[0] - i as f64, q[1] - j as f64);
        let g = |x: usize, y: usize| f.0[y * self.n[0] + x] as f64;
        ((g(i, j) * (1.0 - u) + g(i + 1, j) * u) * (1.0 - v) + (g(i, j + 1) * (1.0 - u) + g(i + 1, j + 1) * u) * v) / FINE as f64
    }
    /// Marks the cells whose middle lies inside.
    fn fill(&self, l: &Area, out: &mut [bool]) {
        let mut x: Vec<f64> = vec![];
        if l.is_empty() { return; }
        let b = box_of(l);
        let row = |v: i64| ((v as f64 / U - self.at[1]) / self.cell - 0.5).clamp(0.0, self.n[1] as f64);
        for j in row(b[1]) as usize..(row(b[3]) as usize + 2).min(self.n[1]) {
            let y = (self.at[1] + (j as f64 + 0.5) * self.cell) * U + 0.25;
            x.clear();
            for r in l { let mut a = r[r.len() - 1]; for c in r { if (a[1] as f64 > y) != (c[1] as f64 > y) { x.push(a[0] as f64 + (c[0] - a[0]) as f64 * (y - a[1] as f64) / (c[1] - a[1]) as f64); } a = *c; } }
            x.sort_unstable_by(f64::total_cmp);
            for s in x.as_chunks::<2>().0 { let f = |v: f64| ((v / U - self.at[0]) / self.cell - 0.5).ceil().clamp(0.0, self.n[0] as f64) as usize; out[j * self.n[0] + f(s[0])..j * self.n[0] + f(s[1]).max(f(s[0]))].fill(true); }
        }
    }
    /// How far each cell is from the marked ones.
    fn far(&self, m: &[bool]) -> Far {
        const NONE: f32 = 1e9;
        let [nx, ny] = self.n;
        let mut d: Vec<f32> = m.iter().map(|v| if *v { 0.0 } else { NONE }).collect();
        let (mut f, mut out, mut v, mut z) = (vec![0.0f32; nx.max(ny)], vec![0.0f32; nx.max(ny)], vec![0usize; nx.max(ny)], vec![0.0f32; nx.max(ny) + 1]);
        // along x the nearest mark is found by walking both ways
        for r in d.chunks_mut(nx) {
            let mut k = NONE;
            for v in r.iter_mut() { k = if *v == 0.0 { 0.0 } else { k + 1.0 }; *v = k; }
            k = NONE;
            for v in r.iter_mut().rev() { k = if *v == 0.0 { 0.0 } else { k + 1.0 }; *v = v.min(k); }
            for v in r { *v = if *v > 30_000.0 { NONE } else { *v * *v }; }
        }
        // along y the lowest of all parabolas
        for x in 0..nx {
            let mut any = false;
            for y in 0..ny { f[y] = d[y * nx + x]; any |= f[y] < NONE; }
            if !any { continue; }
            let (mut k, mut begun) = (0, false);
            for q in 0..ny {
                if f[q] >= NONE { continue; }
                if !begun { v[0] = q; z[0] = f32::NEG_INFINITY; z[1] = f32::INFINITY; begun = true; continue; }
                loop {
                    let p = v[k];
                    let s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2 * (q - p)) as f32;
                    if s <= z[k] { k -= 1; continue; }
                    k += 1;
                    v[k] = q; z[k] = s; z[k + 1] = f32::INFINITY;
                    break;
                }
            }
            k = 0;
            for (y, o) in out.iter_mut().enumerate().take(ny) { while z[k + 1] < y as f32 { k += 1; } let e = y as f32 - v[k] as f32; *o = e * e + f[v[k]]; }
            for y in 0..ny { d[y * nx + x] = out[y]; }
        }
        let s = self.cell as f32 * FINE;
        Far(d.iter().map(|v| (v.sqrt() * s).min(255.0) as u8).collect())
    }
}

/// One trunk on its way down.
#[derive(Clone, Copy, Debug)]
struct Trunk { p: [f64; 2], go: [f64; 2], r: f64, /** What its thickness grows towards. */ want: f64, /** How wide its crown gets, and how far below the roof it is, mm. */ crown: f64, deep: f64, /** Has a way down to the plate. */ plate: bool, /** What is below it, mm. */ floor: f64 }
/// A place where a layer is held: middle and radius.
type Disc = ([f64; 2], f64);

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 { (a[0] - b[0]).hypot(a[1] - b[1]) }

/// Supports for every layer, and apart from each other their roofs and their trunks.
pub fn trees<'a>(n: usize, gid: &[usize], shapes: &(dyn Fn(usize) -> &'a Area + Sync), z: (&[f64], &[f64]), ends: &[Vec<usize>], hangs: &[Option<Arc<Area>>], o: &Settings, watch: &Watch) -> (Vec<Under>, Vec<(Area, Area)>, bool) {
    let none = || (vec![None; n], vec![], false);
    let ((tops, thick), w) = (z, o.width * U);
    let gap = 0.2 * U + w / 2.0;
    if hangs.iter().all(|h| h.is_none()) || n < 3 { return none(); }
    let most = gid.iter().copied().max().unwrap_or(0) + 1;
    let wide: Vec<Area> = (0..most).into_par_iter().map(|g| offset(shapes(g), gap, 200.0)).collect();
    // what touches the part at each layer, and the roof made of the touches of a few layers
    let touch: Vec<Area> = (0..n).into_par_iter().map(|i| { let l: Vec<Area> = ends[i].iter().filter_map(|j| hangs[*j].as_ref()).map(|h| if i < 2 { open(h, 0.05 * U, 200.0) } else { h.to_vec() }).collect(); if l.is_empty() { return vec![]; } let h = or(&l.iter().map(|l| l.as_slice()).collect::<Vec<_>>()); offset(&sub(&h, shapes(gid[i])), 0.5 * U, 200.0) }).collect();
    let bare = |l: &Area, i: usize| -> Area { let f = if i > 0 { gid[i - 1] } else { gid[i] }; let mut r = sub(l, &wide[gid[i]]); if f != gid[i] { r = sub(&r, shapes(f)); } open(&r, 0.12 * U, 200.0) };
    let roof: Vec<Area> = (0..n).into_par_iter().map(|i| { let l: Vec<&[_]> = touch[i..(i + ((0.6 / thick[i].max(0.05)).round() as usize).clamp(2, 8)).min(n)].iter().filter(|l| !l.is_empty()).map(|l| l.as_slice()).collect(); if l.is_empty() { vec![] } else { bare(&or(&l), i) } }).collect();
    if watch.stopped() { return none(); }
    watch.at(0.56);
    let Some(high) = roof.iter().rposition(|r| !r.is_empty()) else { return none() };

    // the grid: the part with room around it, in slabs of a few layers. The first is the first layer alone
    let mut b = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    for g in 0..most { let s = shapes(g); if !s.is_empty() { let q = box_of(s); b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[2]), b[3].max(q[3])]; } }
    let b = b.map(|v| v as f64 / U);
    let room = (tops[high] * LEAN).clamp(4.0, 20.0) + 2.0;
    // the top layer of each slab, and for every layer the highest slab that ends there or below
    let mut caps = vec![0usize];
    for i in 1..=high { if tops[i] - tops[caps[caps.len() - 1]] >= 0.79 { caps.push(i); } }
    let slabs = caps.len();
    let slab_of: Vec<usize> = (0..n).map(|i| caps.partition_point(|c| *c <= i) - 1).collect();
    let layers = |s: usize| if s == 0 { 0..1 } else { caps[s - 1] + 1..caps[s] + 1 };
    let size = [b[2] - b[0] + 2.0 * room, b[3] - b[1] + 2.0 * room];
    let cell = (size[0] * size[1] * slabs as f64 / 4e7).sqrt().clamp(0.3, 1.5);
    let grid = Grid { at: [b[0] - room, b[1] - room], cell, n: [(size[0] / cell) as usize + 2, (size[1] / cell) as usize + 2] };
    let cells = grid.n[0] * grid.n[1];
    // beside the plate, and in its corner that has to stay free, is no room
    let off: Vec<bool> = (0..cells).map(|k| { let p = [0, 1].map(|a| grid.at[a] + ((if a == 0 { k % grid.n[0] } else { k / grid.n[0] }) as f64 + 0.5) * cell); (0..2).any(|a| p[a] < 1.0 || p[a] > o.plate[a] - 1.0) || p[0] < o.keep[0] && p[1] < o.keep[1] }).collect();
    let part: Vec<Far> = (0..slabs).into_par_iter().map(|s| { let mut m = off.clone(); let mut last = usize::MAX; for g in &gid[layers(s)] { if *g != last { grid.fill(shapes(*g), &mut m); last = *g; } } grid.far(&m) }).collect();
    if watch.stopped() { return none(); }
    // from where the plate can be reached: 0 there, else how far it is to such a place
    let clear = THIN + o.width / 2.0 + 0.2;
    let mut way: Vec<Far> = Vec::with_capacity(slabs);
    for s in 0..slabs {
        if watch.stopped() { return none(); }
        let d = &part[s].0;
        let m: Vec<bool> = match way.last() { None => d.iter().map(|v| f64::from(*v) >= clear * 10.0).collect(), Some(l) => d.iter().zip(&l.0).map(|(v, t)| f64::from(*v) >= clear * 10.0 && f64::from(*t) <= LEAN * (tops[caps[s]] - tops[caps[s - 1]]) * 10.0).collect() };
        way.push(grid.far(&m));
    }
    watch.at(0.58);

    // down through all layers
    let mut all: Vec<Trunk> = vec![];
    let mut discs: Vec<Vec<Disc>> = vec![vec![]; n];
    for i in (0..=high).rev() {
        if i % 32 == 0 && watch.stopped() { return none(); }
        let slab = slab_of[i];
        let (z, h) = (tops[i] - tops[0], thick[i]);
        let (step, left) = (LEAN * h, LEAN * (tops[i] - tops[caps[slab]]));
        // trunks move on
        let old: Vec<Trunk> = all.clone();
        all.par_iter_mut().enumerate().with_min_len(32).for_each(|(k, t)| {
            t.deep += h;
            t.want = (t.want + GROWS * h).min(THICK).min(THIN + 0.055 * t.deep);
            let here = grid.of(&part[slab], t.p);
            // a way from here on that stays clear of the part and can still reach the plate
            let young = t.deep < 2.5;
            let far = if young { 1.5 * h } else { step };
            let need = (clear - 0.1).min(0.3 + t.deep * 0.5);
            let ok = |p: [f64; 2]| {
                if !t.plate { return t.deep < 4.0 || grid.of(&part[slab], p) >= (t.r + 0.5).min(here); }
                let (d, g) = (grid.of(&part[slab], p), grid.of(&way[slab], p));
                (d >= need || d > here) && g <= left + 0.05
            };
            let mut aim = [0.0; 2];
            {
                // to the nearest other one that can still be met above the plate
                let mut met: Option<(f64, &Trunk)> = None;
                let most = (1.5 * (z - t.floor) * LEAN).min(40.0);
                if t.deep > 0.8 { for (j, q) in old.iter().enumerate() {
                    let d = dist(q.p, t.p);
                    if d >= met.map_or(most, |m| m.0) || d <= 0.05 || j == k || q.plate != t.plate { continue; }
                    let m = (d / 1.5) as usize;
                    if (1..=m).all(|j| { let f = j as f64 / (m + 1) as f64; grid.of(&part[slab], [t.p[0] + (q.p[0] - t.p[0]) * f, t.p[1] + (q.p[1] - t.p[1]) * f]) > clear * 0.8 }) { met = Some((d, q)); }
                } }
                if let Some((d, q)) = met { let s = (step * 0.9).min(d / 2.0) / d; aim = [(q.p[0] - t.p[0]) * s, (q.p[1] - t.p[1]) * s]; }
                // thick trunks keep off the part
                let want = t.r + o.width / 2.0 + 0.4;
                if t.plate && here < want { let g = uphill(&grid, &part[slab], t.p); let s = step * 0.5; aim = [aim[0] + g[0] * s, aim[1] + g[1] * s]; }
            }
            if !t.plate && here < t.r + o.width / 2.0 + 0.2 && here > 0.0 && t.deep < 4.0 { let g = uphill(&grid, &part[slab], t.p); aim = [g[0] * step, g[1] * step]; }
            let mut v = [0.75 * t.go[0] + 0.25 * aim[0], 0.75 * t.go[1] + 0.25 * aim[1]];
            let l = v[0].hypot(v[1]);
            if l > step { v = [v[0] / l * step, v[1] / l * step]; }
            let to = [t.p[0] + v[0], t.p[1] + v[1]];
            if ok(to) { t.p = to; t.go = v; }
            else if !t.plate { t.go = [0.0; 2]; }
            else {
                // the way most like it that is allowed, or the one that gets nearest to where one is
                let score = |p: [f64; 2]| grid.of(&way[slab], p);
                let tries = (0..24).flat_map(|a| [1.0, 0.5].map(|f| (a as f64 / 24.0 * TAU, f * far))).map(|(a, f)| [t.p[0] + a.cos() * f, t.p[1] + a.sin() * f]).chain([t.p]);
                let best = tries.map(|p| { let g = score(p); let d = grid.of(&part[slab], p); let bad = (need - d).max(0.0) * 4.0 + (g - left).max(0.0) * 8.0; (bad * 10.0 + dist(p, to), p) }).min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, p)) = best { t.go = [(p[0] - t.p[0]).clamp(-step, step), (p[1] - t.p[1]).clamp(-step, step)]; t.p = p; }
            }
            let fits = if t.plate { (grid.of(&part[slab], t.p) - o.width / 2.0 - 0.2).max(THIN) } else { THICK };
            t.r = (t.r + (t.want.min(fits) - t.r).clamp(-0.6 * h, 0.25 * h)).max(THIN * 0.8);
        });
        // those that have met go on as one
        let mut k = 0;
        while k < all.len() {
            let mut j = k + 1;
            while j < all.len() {
                let (a, b) = (all[k], all[j]);
                if (a.p[0] - b.p[0]).abs() < 2.0 && a.plate == b.plate && dist(a.p, b.p) < 0.25_f64.max(0.3 * a.r.min(b.r)) && a.deep > 0.8 && b.deep > 0.8 {
                    let f = b.want.powi(3) / (a.want.powi(3) + b.want.powi(3));
                    let t = &mut all[k];
                    t.p = [a.p[0] + (b.p[0] - a.p[0]) * f, a.p[1] + (b.p[1] - a.p[1]) * f];
                    t.go = [a.go[0] + (b.go[0] - a.go[0]) * f, a.go[1] + (b.go[1] - a.go[1]) * f];
                    t.want = (a.want.powi(3) + b.want.powi(3)).cbrt().min(THICK);
                    t.r = a.r.max(b.r);
                    t.deep = a.deep.max(b.deep);
                    t.floor = a.floor.max(b.floor);
                    all.swap_remove(j);
                } else { j += 1; }
            }
            k += 1;
        }
        // what stands on the part ends inside of it
        all.retain(|t| t.plate || t.deep < 0.5 || !inside(shapes(gid[i]), t));
        // new ones below the parts of the roof that nothing holds
        if i < high && !roof[i + 1].is_empty() {
            let loose = if roof[i].is_empty() { roof[i + 1].clone() } else { sub(&roof[i + 1], &offset(&roof[i], 0.15 * U, 200.0)) };
            let mut spots = spots(&loose);
            spots.retain(|p| !all.iter().any(|t| dist(t.p, *p) < COVER + t.r - THIN) && grid.of(&part[slab], *p) > 0.0);
            // in squares, so that only those near by are looked at
            let square = |p: [f64; 2]| p.map(|v| (v / COVER).floor() as i32);
            let mut map: std::collections::HashMap<[i32; 2], Vec<usize>> = std::collections::HashMap::new();
            for (k, p) in spots.iter().enumerate() { map.entry(square(*p)).or_default().push(k); }
            let mut live = vec![true; spots.len()];
            let near = |live: &[bool], p: [f64; 2], far: f64| -> Vec<usize> { let q = square(p); let mut l: Vec<usize> = (-1..=1).flat_map(|x| (-1..=1).map(move |y| [q[0] + x, q[1] + y])).filter_map(|q| map.get(&q)).flatten().copied().filter(|k| live[*k] && dist(spots[*k], p) < far).collect(); l.sort_unstable(); l };
            for first in 0..spots.len() {
                if !live[first] { continue; }
                let p = near(&live, spots[first], 0.8 * COVER).into_iter().map(|q| (near(&live, spots[q], COVER).len(), q)).max_by_key(|q| q.0).map_or(spots[first], |q| spots[q.1]);
                let held = near(&live, p, COVER);
                let far = held.iter().map(|s| dist(spots[*s], p)).fold(0.0, f64::max);
                let plate = grid.of(&way[slab], p) <= 1.6;
                all.push(Trunk { p, go: [0.0; 2], r: THIN, want: THIN, crown: far.min(1.3), deep: 0.0, plate, floor: if plate { 0.0 } else { (0..=slab).rev().find(|s| grid.of(&part[*s], p) < 0.2).map_or(0.0, |s| tops[caps[s]]) } });
                for k in held { live[k] = false; }
            }
        }
        // crowns open towards the roof, but not into each other; the foot spreads on the plate
        discs[i] = all.iter().enumerate().map(|(k, t)| {
            let up = (t.crown - t.deep * 0.9).min(1.3);
            let r = if up > t.r { let near = all.iter().enumerate().filter(|(j, _)| *j != k).map(|(_, q)| dist(q.p, t.p)).fold(f64::INFINITY, f64::min); up.min(near / 2.0 - 0.3).max(t.r) } else { t.r };
            (t.p, r + if t.plate { (1.0 - 0.9 * z).max(0.0) } else { 0.0 })
        }).collect();
    }
    if watch.stopped() { return none(); }
    let made: Vec<(Area, Area)> = (0..n).into_par_iter().map(|i| {
        let l: Vec<Area> = discs[i].iter().map(|d| disc(d)).collect();
        let trunks = if l.is_empty() { vec![] } else { bare(&or(&l.iter().map(|l| l.as_slice()).collect::<Vec<_>>()), i) };
        let trunks = if roof[i].is_empty() || trunks.is_empty() { trunks } else { open(&lack(&trunks, &[&offset(&roof[i], 0.3 * U, 200.0)]), 0.15 * U, 200.0) };
        (roof[i].clone(), trunks)
    }).collect();
    let under = made.iter().enumerate().map(|(i, (a, b))| match (a.is_empty(), b.is_empty()) { (true, true) => None, (false, true) => Some((i, Arc::new(a.clone()))), (true, false) => Some((i, Arc::new(b.clone()))), _ => Some((i, Arc::new(or(&[a, b])))) }).collect();
    // would pillars down to the next thing below weigh less? They are rows 2.2 mm apart, trunks are their rims
    let (mut on, mut pillars) = (vec![false; cells], 0usize);
    for l in &touch[caps[slabs - 1] + 1..n] { grid.fill(l, &mut on); }
    for s in (0..slabs).rev() { for (v, d) in on.iter_mut().zip(&part[s].0) { *v &= *d > 0; pillars += if *v { layers(s).len() } else { 0 }; } for l in &touch[layers(s)] { grid.fill(l, &mut on); } }
    let rims: f64 = made.iter().flat_map(|m| &m.1).map(|r| around(r) / U).sum();
    let fewer = pillars as f64 * cell * cell / 2.2 < 0.75 * rims;
    (under, made, fewer)
}
/// Which way leads away from the part.
fn uphill(g: &Grid, f: &Far, p: [f64; 2]) -> [f64; 2] {
    let e = 1.2 * g.cell;
    let d = [g.of(f, [p[0] + e, p[1]]) - g.of(f, [p[0] - e, p[1]]), g.of(f, [p[0], p[1] + e]) - g.of(f, [p[0], p[1] - e])];
    let l = d[0].hypot(d[1]);
    if l < 1e-6 { [0.0; 2] } else { [d[0] / l, d[1] / l] }
}
fn disc(d: &Disc) -> Area {
    let m = (d.1 * 12.0).clamp(12.0, 48.0) as usize;
    vec![(0..m).map(|k| { let a = k as f64 / m as f64 * TAU; [((d.0[0] + d.1 * a.cos()) * U).round() as i64, ((d.0[1] + d.1 * a.sin()) * U).round() as i64] }).collect()]
}
/// Whether all of a trunk lies in the part.
fn inside(l: &Area, t: &Trunk) -> bool { (0..8).all(|k| { let a = k as f64 / 8.0 * TAU; crate::area::has(l, (t.p[0] + t.r * a.cos()) * U, (t.p[1] + t.r * a.sin()) * U) }) }
/// Places all over an area, about 0.45 mm apart.
fn spots(l: &Area) -> Vec<[f64; 2]> {
    if l.is_empty() { return vec![]; }
    crate::fill::hatch(l, 0.0, 0.45 * U, 0.5, 0.0).iter().flat_map(|q| { let d = (q.p[1][0] - q.p[0][0]) / U; let m = (d / 0.45).ceil().max(1.0) as usize; let p = q.p[0].map(|v| v / U); (0..m).map(move |k| [p[0] + d * (k as f64 + 0.5) / m as f64, p[1]]) }).collect()
}

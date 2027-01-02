//! A body on a grid of cells, cut exactly along its surface.
//!
//! No mesh has to be made: the grid goes through the body, and for every cell that the surface goes through we work out
//! the exact weights of 5 x 5 x 5 points, so that sums over them give the integral over the part of the cell that is inside.
//! Where a slot goes through a cell, both sides get nodes of their own, so that they do not stick together.
use crate::shape::{self, CUT, Line};
use rayon::prelude::*;
use std::collections::HashMap;

pub type P = [f64; 3];

/// The closed surface of a body: triangles, seen from outside against the clock, and which face each one belongs to.
#[derive(Clone, Debug, Default)]
pub struct Skin { pub pts: Vec<P>, pub tri: Vec<[u32; 3]>, pub face: Vec<u32> }

pub fn sub(a: P, b: P) -> P { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn dot(a: P, b: P) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: P, b: P) -> P { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
pub fn unit(a: P) -> P { let l = dot(a, a).sqrt(); if l > 0.0 { a.map(|v| v / l) } else { a } }

impl Skin {
    pub fn corners(&self, t: usize) -> [P; 3] { self.tri[t].map(|i| self.pts[i as usize]) }
    pub fn bounds(&self) -> (P, P) {
        let mut b = ([f64::MAX; 3], [f64::MIN; 3]);
        for t in &self.tri { for i in t { for c in 0..3 { let v = self.pts[*i as usize][c]; b.0[c] = b.0[c].min(v); b.1[c] = b.1[c].max(v); } } }
        b
    }
    pub fn volume(&self) -> f64 { (0..self.tri.len()).map(|t| { let [a, b, c] = self.corners(t); dot(a, cross(b, c)) / 6.0 }).sum() }
    pub fn area(&self, faces: &[u32]) -> f64 { (0..self.tri.len()).filter(|t| faces.contains(&self.face[*t])).map(|t| { let [a, b, c] = self.corners(t); let n = cross(sub(b, a), sub(c, a)); dot(n, n).sqrt() / 2.0 }).sum() }
}

/// A piece of a body in one cell.
#[derive(Clone, Debug)]
pub struct Elem {
    pub cell: [u32; 3],
    pub node: [u32; 27],
    /// How much of the cell is inside, 0 to 1.
    pub part: f64,
    /// Where its weights stand, if the surface goes through it.
    pub cut: Option<u32>,
    /// Which small cubes of the cell belong to it, if a slot parts the cell.
    apart: Option<u32>,
}

/// A place on the surface where something holds, pushes, heats or cools.
#[derive(Clone, Debug)]
pub struct Spot { pub elem: u32, /** In the cell, 0 to 1. */ pub at: P, /** mm² */ pub area: f64, pub normal: P, pub place: P, pub face: u32 }

#[derive(Clone, Debug)]
pub struct Cells {
    pub from: P,
    pub h: P,
    pub n: [usize; 3],
    pub elems: Vec<Elem>,
    /// Weights of the points of the cut cells, in parts of a cell.
    pub weights: Vec<[f64; CUT * CUT * CUT]>,
    pub nodes: usize,
    /// Where each node is, mm.
    pub places: Vec<P>,
    /// Neighbours with a cut cell among them, and the direction from the first to the second.
    pub seams: Vec<(u32, u32, u8)>,
    /// First element of a cell, the others of the same cell follow it.
    first: HashMap<[u32; 3], (u32, u32)>,
    apart: Vec<Bits>,
}

/// Small blocks along one side of a cell, for telling what hangs together in it.
const S: usize = 16;
/// Where they end. They are thin near the sides of the cell, so that a thin slice of material there is seen too.
const ENDS: [f64; S + 1] = [0.0, 0.004, 0.016, 0.04, 0.09, 0.17, 0.27, 0.38, 0.5, 0.62, 0.73, 0.83, 0.91, 0.96, 0.984, 0.996, 1.0];
fn mid(i: usize) -> f64 { (ENDS[i] + ENDS[i + 1]) / 2.0 }
fn wide(i: usize) -> f64 { ENDS[i + 1] - ENDS[i] }
/// Which small blocks are inside: one row along x for each y, and that for each z.
type Bits = Vec<u16>;
fn parts(m: &Bits) -> f64 { (0..S * S).map(|r| if m[r] == 0 { 0.0 } else { (0..S).filter(|x| m[r] >> x & 1 == 1).map(wide).sum::<f64>() * wide(r % S) * wide(r / S) }).sum() }
type Poly = Vec<P>;

/// The part of a flat piece between two planes across one direction.
fn slab(p: &[P], c: usize, lo: f64, hi: f64) -> Poly {
    let half = |p: &[P], s: f64, w: f64| -> Poly {
        let mut o = Vec::with_capacity(p.len() + 2);
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            let (da, db) = (s * (a[c] - w), s * (b[c] - w));
            if da >= 0.0 { o.push(a); }
            if da > 0.0 && db < 0.0 || da < 0.0 && db > 0.0 {
                // the same cut from both sides of an edge
                let (a, b, da, db) = if a <= b { (a, b, da, db) } else { (b, a, db, da) };
                let t = da / (da - db);
                let mut q: P = std::array::from_fn(|k| a[k] + t * (b[k] - a[k]));
                q[c] = w;
                o.push(q);
            }
        }
        o
    };
    half(&half(p, 1.0, lo), -1.0, hi)
}
/// Which slabs a flat piece goes through. A piece that lies exactly between two belongs to the upper one.
fn range(p: &[P], c: usize) -> std::ops::RangeInclusive<i64> {
    let (a, b) = p.iter().fold((f64::MAX, f64::MIN), |r, p| (r.0.min(p[c]), r.1.max(p[c])));
    a.floor() as i64..=(b.ceil() as i64 - 1).max(a.floor() as i64)
}

/// The same, only those of a grid with `n` of them.
fn within(p: &[P], c: usize, n: usize) -> std::ops::RangeInclusive<i64> { let r = range(p, c); (*r.start()).max(0).min(n as i64 - 1)..=(*r.end()).min(n as i64 - 1) }

struct Row { elems: Vec<([u32; 3], f64, Option<Box<[f64; 125]>>, Option<Bits>, Faces)> }
/// Which small blocks on the six sides of a cell a piece reaches, and whether they tell the truth there.
#[derive(Clone)]
struct Faces { side: Option<Box<[[u16; S]; 6]>>, sure: bool }
impl Faces {
    /// Whether material goes on from one side to the side of a neighbour. No sides stand for a full cell.
    fn meets(&self, s: usize, o: &Faces, t: usize) -> bool { (0..S).any(|r| self.side.as_ref().map_or(!0, |f| f[s][r]) & o.side.as_ref().map_or(!0, |f| f[t][r]) != 0) }
}

impl Cells {
    pub fn none() -> Cells { Cells { from: [0.0; 3], h: [1.0; 3], n: [0; 3], elems: vec![], weights: vec![], nodes: 0, places: vec![], seams: vec![], first: HashMap::new(), apart: vec![] } }
    /// `size` is about how large a cell may be, mm.
    pub fn new(skin: &Skin, size: f64) -> Cells {
        let (a, b) = skin.bounds();
        let n: [usize; 3] = std::array::from_fn(|c| (((b[c] - a[c]) / size - 0.02).ceil() as usize).max(1));
        let h: P = std::array::from_fn(|c| (b[c] - a[c]) / n[c] as f64);
        Cells::on(skin, a, h, n)
    }
    /// The part of a body that lies in a box, on cells of its own.
    pub fn on(skin: &Skin, from: P, h: P, n: [usize; 3]) -> Cells {
        let pts: Vec<P> = skin.pts.iter().map(|p| std::array::from_fn(|c| { let v = (p[c] - from[c]) / h[c]; if (v - v.round()).abs() < 1e-6 { v.round() } else { v } })).collect();
        let mut rows: Vec<Vec<u32>> = vec![vec![]; n[1]];
        for (t, c) in skin.tri.iter().enumerate() {
            let r = range(&c.map(|i| pts[i as usize]), 1);
            for j in *r.start().max(&0)..=*r.end().min(&(n[1] as i64 - 1)) { rows[j as usize].push(t as u32); }
        }
        let line = Line::<CUT>::new();
        let done: Vec<Row> = rows.par_iter().enumerate().map(|(j, list)| row(skin, &pts, list, j, n, &line)).collect();
        let mut out = Cells { from, h, n, elems: vec![], weights: vec![], nodes: 0, places: vec![], seams: vec![], first: HashMap::new(), apart: vec![] };
        let mut list: Vec<_> = done.into_iter().flat_map(|r| r.elems).collect();
        // layer after layer, so that far away elements share no nodes
        list.sort_by_key(|e| (e.0[2], e.0[1], e.0[0]));
        let mut faces = vec![];
        for (cell, part, w, apart, f) in list {
            let id = out.elems.len() as u32;
            out.first.entry(cell).or_insert((id, 0)).1 += 1;
            let cut = w.map(|w| { out.weights.push(*w); out.weights.len() as u32 - 1 });
            let apart = apart.map(|a| { out.apart.push(a); out.apart.len() as u32 - 1 });
            out.elems.push(Elem { cell, node: [0; 27], part, cut, apart });
            faces.push(f);
        }
        out.join(&faces);
        out
    }
    /// Gives nodes to all elements: neighbours share theirs where material goes from one to the other.
    fn join(&mut self, faces: &[Faces]) {
        let mut up: Vec<u32> = (0..self.elems.len() as u32 * 27).collect();
        fn root(up: &mut [u32], mut i: u32) -> u32 { while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize]; } i }
        for a in 0..self.elems.len() { for c in 0..3 {
            let mut to = self.elems[a].cell;
            to[c] += 1;
            let Some(&(first, many)) = self.first.get(&to) else { continue };
            for b in first..first + many {
                let (fa, fb) = (&faces[a], &faces[b as usize]);
                if fa.sure && fb.sure && !fa.meets(c * 2 + 1, fb, c * 2) { continue; }
                for i in 0..3 { for j in 0..3 {
                    let at = |s: usize| match c { 0 => s + 3 * i + 9 * j, 1 => i + 3 * s + 9 * j, _ => i + 3 * j + 9 * s };
                    let (p, q) = (root(&mut up, (a * 27 + at(2)) as u32), root(&mut up, b * 27 + at(0) as u32));
                    let (p, q) = (p.min(q), p.max(q));
                    up[q as usize] = p;
                } }
                if self.elems[a].cut.is_some() || self.elems[b as usize].cut.is_some() { self.seams.push((a as u32, b, c as u8)); }
            }
        } }
        let mut roots: Vec<(u32, [u32; 3])> = vec![];
        let place = |e: &Elem, k: usize| [e.cell[0] * 2 + (k % 3) as u32, e.cell[1] * 2 + (k / 3 % 3) as u32, e.cell[2] * 2 + (k / 9) as u32];
        for e in 0..self.elems.len() { for k in 0..27 { let i = (e * 27 + k) as u32; if up[i as usize] == i { roots.push((i, place(&self.elems[e], k))); } } }
        roots.sort_by_key(|(_, p)| (p[2], p[1], p[0]));
        let mut id = vec![0u32; up.len()];
        for (n, (i, p)) in roots.iter().enumerate() { id[*i as usize] = n as u32; self.places.push(std::array::from_fn(|c| self.from[c] + p[c] as f64 / 2.0 * self.h[c])); }
        self.nodes = roots.len();
        for e in 0..self.elems.len() { for k in 0..27 { self.elems[e].node[k] = id[root(&mut up, (e * 27 + k) as u32) as usize]; } }
    }
    /// How much of a cell counts, mm³.
    pub fn cell_volume(&self) -> f64 { self.h[0] * self.h[1] * self.h[2] }
    pub fn volume(&self) -> f64 { self.elems.iter().map(|e| e.part).sum::<f64>() * self.cell_volume() }
    /// The element at a place on the surface, and where in it. `normal` points out of the material.
    pub fn find(&self, p: P, normal: P) -> (u32, P) {
        let g: P = std::array::from_fn(|c| (p[c] - self.from[c]) / self.h[c]);
        // a hair inside, so that a place between two cells takes the one with the material
        for deep in [1e-4, 0.02, 0.1, 0.25] {
            let i: P = std::array::from_fn(|c| g[c] - deep * normal[c]);
            let cell: [i64; 3] = i.map(|v| v.floor() as i64);
            if (0..3).any(|c| cell[c] < 0 || cell[c] >= self.n[c] as i64) { continue; }
            let cell = cell.map(|v| v as u32);
            if let Some(&(first, many)) = self.first.get(&cell) {
                let at = std::array::from_fn(|c| g[c] - cell[c] as f64);
                return (if many == 1 { first } else { self.which(first, many, std::array::from_fn(|c| i[c] - cell[c] as f64)) }, at);
            }
        }
        // the nearest one with material
        let mut best = (f64::MAX, 0, [0.5; 3]);
        let at = g.map(|v| v.floor() as i64);
        for reach in 1..4i64 {
            for x in -reach..=reach { for y in -reach..=reach { for z in -reach..=reach {
                let c = [at[0] + x, at[1] + y, at[2] + z];
                if c.iter().any(|v| *v < 0) { continue; }
                let c = c.map(|v| v as u32);
                if let Some(&(first, many)) = self.first.get(&c) {
                    let q: P = std::array::from_fn(|k| g[k] - c[k] as f64);
                    let far: f64 = q.iter().map(|v| (v - v.clamp(0.0, 1.0)).powi(2)).sum();
                    if far < best.0 { best = (far, if many == 1 { first } else { self.which(first, many, q.map(|v| v.clamp(0.0, 1.0))) }, q); }
                }
            } } }
            if best.0 < f64::MAX { break; }
        }
        (best.1, best.2)
    }
    /// Which of the pieces in one cell is nearest to a place.
    fn which(&self, first: u32, many: u32, at: P) -> u32 {
        (first..first + many).map(|e| {
            let Some(a) = self.elems[e as usize].apart else { return (0.0, e) };
            let m = &self.apart[a as usize];
            let mut d = f64::MAX;
            for z in 0..S { for y in 0..S { for x in 0..S { if m[z * S + y] >> x & 1 == 1 { d = d.min((mid(x) - at[0]).powi(2) + (mid(y) - at[1]).powi(2) + (mid(z) - at[2]).powi(2)); } } } }
            (d, e)
        }).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1
    }
    /// The faces of a body as places to sum over.
    pub fn spots(&self, skin: &Skin, faces: &[u32]) -> Vec<Spot> { self.spots_of(skin, faces, 4) }
    /// With at most `most` by `most` places in a piece.
    pub fn spots_of(&self, skin: &Skin, faces: &[u32], most: usize) -> Vec<Spot> {
        let g: Vec<Vec<(f64, f64)>> = (0..5).map(shape::gauss).collect();
        // small pieces need few points
        let need = |l: f64| if l < 0.08 { 1 } else if l < 0.25 { 2 } else if l < 0.6 { 3 } else { 4 }.min(most);
        let far = |a: P, b: P| { let d = sub(a, b); dot(d, d).sqrt() };
        let list: Vec<usize> = (0..skin.tri.len()).filter(|t| faces.contains(&skin.face[*t])).collect();
        list.par_iter().flat_map_iter(|&t| {
            let (real, face) = (skin.corners(t), skin.face[t]);
            let n = unit(cross(sub(real[1], real[0]), sub(real[2], real[0])));
            let p: Poly = real.iter().map(|p| std::array::from_fn(|c| { let v = (p[c] - self.from[c]) / self.h[c]; if (v - v.round()).abs() < 1e-6 { v.round() } else { v } })).collect();
            let mut out = vec![];
            for i in within(&p, 0, self.n[0]) { let p = slab(&p, 0, i as f64, i as f64 + 1.0); if p.len() < 3 { continue; }
                for j in within(&p, 1, self.n[1]) { let p = slab(&p, 1, j as f64, j as f64 + 1.0); if p.len() < 3 { continue; }
                    for k in within(&p, 2, self.n[2]) {
                        let p = slab(&p, 2, k as f64, k as f64 + 1.0);
                        if p.len() < 3 { continue; }
                        let back = |p: P| -> P { std::array::from_fn(|c| self.from[c] + p[c] * self.h[c]) };
                        let mid: P = back(std::array::from_fn(|c| p.iter().map(|p| p[c]).sum::<f64>() / p.len() as f64));
                        if (0..3).any(|c| { let v = (mid[c] - self.from[c]) / self.h[c]; v < -1e-9 || v > self.n[c] as f64 + 1e-9 }) { continue; }
                        let (elem, at) = self.find(mid, n);
                        let base: P = std::array::from_fn(|c| (mid[c] - self.from[c]) / self.h[c] - at[c]);
                        for m in 1..p.len() - 1 {
                            let (a, b, c) = (p[0], p[m], p[m + 1]);
                            // v runs along the side from a to c, the shortest one
                            let (a, b, c) = [(a, b, c), (b, c, a), (c, a, b)].into_iter().min_by(|x, y| far(x.0, x.2).total_cmp(&far(y.0, y.2))).unwrap();
                            let (nu, nv) = (need(far(a, b).max(far(b, c))).max(2), need(far(a, c)));
                            let (ra, rb, rc) = (back(a), back(b), back(c));
                            let x = cross(sub(rb, ra), sub(rc, ra));
                            let area = dot(x, x).sqrt() / 2.0;
                            if area < 1e-14 { continue; }
                            for &(u, wu) in &g[nu] { for &(v, wv) in &g[nv] {
                                let (s, t) = (u, v * (1.0 - u));
                                let q: P = std::array::from_fn(|k| a[k] + s * (b[k] - a[k]) + t * (c[k] - a[k]));
                                out.push(Spot { elem, at: sub(q, base), area: 2.0 * area * wu * wv * (1.0 - u), normal: n, place: back(q), face });
                            } }
                        }
                    }
                }
            }
            out
        }).collect()
    }
}

/// All pieces of a body in one row of cells along x and z.
fn row(skin: &Skin, pts: &[P], list: &[u32], j: usize, n: [usize; 3], line: &Line<CUT>) -> Row {
    let at = &line.at;
    // the five functions that are 1 at one point and 0 at the others, and what is below them up to a height
    let lag = |x: f64| -> [f64; CUT] { std::array::from_fn(|a| (0..CUT).filter(|b| *b != a).map(|b| (x - at[b]) / (at[a] - at[b])).product()) };
    let g3 = shape::gauss(3);
    let below = |z: f64| -> [f64; CUT] { let mut s = [0.0; CUT]; for (x, w) in &g3 { let l = lag(x * z); for a in 0..CUT { s[a] += w * z * l[a]; } } s };
    let (gu, gv) = (shape::gauss(8), shape::gauss(7));
    let mut own: HashMap<(usize, usize), Box<[f64; 125]>> = HashMap::new();
    // what fills whole heights, from the cell below the named one downwards
    let mut flat: Vec<HashMap<usize, [f64; 25]>> = vec![HashMap::new(); n[0]];
    // where the lines through the middles of the small cubes go through the surface
    let mut hits: Vec<Vec<(f64, f64)>> = vec![vec![]; n[0] * S * S];
    for &t in list {
        let c = skin.tri[t as usize].map(|i| pts[i as usize]);
        let up = (c[1][0] - c[0][0]) * (c[2][1] - c[0][1]) - (c[2][0] - c[0][0]) * (c[1][1] - c[0][1]);
        if up.abs() < 1e-13 { continue; }
        let sign = up.signum();
        let p = slab(&c, 1, j as f64, j as f64 + 1.0);
        if p.len() < 3 { continue; }
        for i in (*range(&p, 0).start()).max(0)..=(*range(&p, 0).end()).min(n[0] as i64 - 1) {
            let p = slab(&p, 0, i as f64, i as f64 + 1.0);
            if p.len() < 3 { continue; }
            let iu = i as usize;
            let k = range(&p, 2);
            for k in (*k.start()).max(0)..=(*k.end()).max(*k.start()) {
                // all that is above the last cell at once
                let p = if k >= n[2] as i64 { slab(&p, 2, n[2] as f64, f64::MAX) } else { slab(&p, 2, k as f64, k as f64 + 1.0) };
                if p.len() < 3 { continue; }
                let ku = (k as usize).min(n[2]);
                let mut sheet = [0.0; 25];
                let inside = k < n[2] as i64;
                let k = k.min(n[2] as i64);
                let mut mine = [0.0; 125];
                for m in 1..p.len() - 1 {
                    let (a, b, c) = (p[0], p[m], p[m + 1]);
                    let area = ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs();
                    if area < 1e-16 { continue; }
                    for &(u, wu) in &gu { for &(v, wv) in &gv {
                        let (s, t) = (u, v * (1.0 - u));
                        let q: P = std::array::from_fn(|k| a[k] + s * (b[k] - a[k]) + t * (c[k] - a[k]));
                        let w = sign * area * wu * wv * (1.0 - u);
                        let (lx, ly) = (lag(q[0] - i as f64), lag(q[1] - j as f64));
                        let z = below(q[2] - k as f64);
                        for y in 0..CUT { for x in 0..CUT {
                            let f = w * lx[x] * ly[y];
                            sheet[y * CUT + x] += f;
                            if inside { for c in 0..CUT { mine[(c * CUT + y) * CUT + x] += f * z[c]; } }
                        } }
                    } }
                }
                if inside { let o = own.entry((iu, ku)).or_insert_with(|| Box::new([0.0; 125])); for q in 0..125 { o[q] += mine[q]; } }
                let f = flat[iu].entry(ku).or_insert([0.0; 25]);
                for q in 0..25 { f[q] += sheet[q]; }
                if !inside { break; }
            }
        }
        // the small lines
        let lim = |k: usize| c.iter().fold((f64::MAX, f64::MIN), |r, p| (r.0.min(p[k]), r.1.max(p[k])));
        let (x, y) = (lim(0), lim(1));
        for i in x.0.floor().max(0.0) as usize..(x.1.ceil().max(0.0) as usize).min(n[0]) { for sy in 0..S {
            // a hair beside the middle, so that no edge is met exactly
            let py = j as f64 + mid(sy) + 0.83e-5;
            if py < y.0 || py > y.1 { continue; }
            for sx in 0..S {
            let px = i as f64 + mid(sx) + 1.37e-5;
            if px < x.0 || px > x.1 { continue; }
            let u = ((px - c[0][0]) * (c[2][1] - c[0][1]) - (c[2][0] - c[0][0]) * (py - c[0][1])) / up;
            let v = ((c[1][0] - c[0][0]) * (py - c[0][1]) - (px - c[0][0]) * (c[1][1] - c[0][1])) / up;
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 { hits[(i * S + sx) * S + sy].push((c[0][2] + u * (c[1][2] - c[0][2]) + v * (c[2][2] - c[0][2]), sign)); }
        } } }
    }
    for h in &mut hits { h.sort_by(|a, b| b.0.total_cmp(&a.0)); }
    let whole: [f64; CUT] = line.weight;
    let mut out = Row { elems: vec![] };
    for i in 0..n[0] {
        let mut acc = [0.0; 25];
        if let Some(f) = flat[i].get(&n[2]) { acc = *f; }
        for k in (0..n[2]).rev() {
            let mut w = Box::new([0.0; 125]);
            for c in 0..CUT { for q in 0..25 { w[c * 25 + q] = acc[q] * whole[c]; } }
            let mine = own.get(&(i, k));
            if let Some(o) = mine { for q in 0..125 { w[q] += o[q]; } }
            if let Some(f) = flat[i].get(&k) { for q in 0..25 { acc[q] += f[q]; } }
            let part: f64 = w.iter().sum();
            if part < 1e-7 { continue; }
            let cell = [i as u32, j as u32, k as u32];
            if part > 1.0 - 1e-9 { out.elems.push((cell, 1.0, None, None, Faces { side: None, sure: true })); continue; }
            pieces(&mut out, cell, part, w, &hits, &lag);
        }
    }
    out
}

/// Looks whether what is in a cell hangs together, and makes one element of each piece.
fn pieces(out: &mut Row, cell: [u32; 3], part: f64, w: Box<[f64; 125]>, hits: &[Vec<(f64, f64)>], lag: &dyn Fn(f64) -> [f64; CUT]) {
    let mut full: Bits = vec![0; S * S];
    for x in 0..S { for y in 0..S {
        let h = &hits[(cell[0] as usize * S + x) * S + y];
        for z in 0..S {
            let m = cell[2] as f64 + mid(z);
            if h.iter().take_while(|h| h.0 > m).map(|h| h.1).sum::<f64>() > 0.5 { full[z * S + y] |= 1 << x; }
        }
    } }
    let seen = parts(&full);
    let sure = (seen - part).abs() < 0.15 && seen > 0.45 * part && seen < 2.2 * part;
    let mut left = full.clone();
    let mut found: Vec<Bits> = vec![];
    while let Some(r) = left.iter().position(|v| *v != 0) {
        let mut p: Bits = vec![0; S * S];
        p[r] = 1 << left[r].trailing_zeros();
        loop {
            let mut more = false;
            for r in 0..S * S {
                let (y, z, v) = (r % S, r / S, p[r]);
                let mut g = v | v << 1 | v >> 1;
                if y > 0 { g |= p[r - 1]; }
                if y + 1 < S { g |= p[r + 1]; }
                if z > 0 { g |= p[r - S]; }
                if z + 1 < S { g |= p[r + S]; }
                g &= full[r];
                if g != v { p[r] = g; more = true; }
            }
            if !more { break; }
        }
        for r in 0..S * S { left[r] &= !p[r]; }
        found.push(p);
    }
    let sides = |m: &Bits| {
        let mut s = Box::new([[0u16; S]; 6]);
        for z in 0..S {
            for y in 0..S { let r = m[z * S + y]; s[0][z] |= (r & 1) << y; s[1][z] |= (r >> (S - 1)) << y; }
            s[2][z] = m[z * S];
            s[3][z] = m[z * S + S - 1];
        }
        for y in 0..S { s[4][y] = m[y]; s[5][y] = m[(S - 1) * S + y]; }
        // a slanted wall may reach the side one small block further on
        Some(Box::new(s.map(|f| std::array::from_fn(|r| { let v = f[r] | if r > 0 { f[r - 1] } else { 0 } | if r + 1 < S { f[r + 1] } else { 0 }; v | v << 1 | v >> 1 }))))
    };
    // crumbs go with the largest piece
    found.sort_by(|a, b| parts(b).total_cmp(&parts(a)));
    let real = found.iter().filter(|m| parts(m) > 0.02 * part).count();
    // many pieces: a wall thinner than the small blocks, of which only some places are seen
    if !sure || !(2..=3).contains(&real) { out.elems.push((cell, part, Some(w), None, Faces { side: sides(&full), sure: sure && real == 1 })); return; }
    for m in found.split_off(real) { for r in 0..S * S { found[0][r] |= m[r]; } }
    let all = parts(&full);
    let at: [[f64; CUT]; S] = std::array::from_fn(|i| lag(mid(i)));
    for m in found {
        let mut w = Box::new([0.0; 125]);
        for z in 0..S { for y in 0..S { for x in 0..S { if m[z * S + y] >> x & 1 == 1 {
            let v = wide(x) * wide(y) * wide(z) * part / all;
            for c in 0..CUT { for b in 0..CUT { for a in 0..CUT { w[(c * CUT + b) * CUT + a] += at[x][a] * at[y][b] * at[z][c] * v; } } }
        } } } }
        let side = sides(&m);
        out.elems.push((cell, parts(&m) * part / all, Some(w), Some(m), Faces { side, sure: true }));
    }
}

/// Simple bodies for tests.
pub mod made {
    use super::*;
    /// A block from one corner to the other. Faces: 0 and 1 at the ends of x, 2 and 3 of y, 4 and 5 of z.
    pub fn block(a: P, b: P) -> Skin { warp([1, 1, 1], |p| std::array::from_fn(|c| a[c] + p[c] * (b[c] - a[c]))) }
    /// A bent block: its surface is cut into `n` pieces per side and every point put where `f` says. `f` gets 0 to 1.
    pub fn warp(n: [usize; 3], f: impl Fn(P) -> P) -> Skin {
        let mut s = Skin::default();
        let mut id: HashMap<[usize; 3], u32> = HashMap::new();
        for c in 0..3 { for end in 0..2 { let (u, v) = ((c + 1) % 3, (c + 2) % 3);
            for i in 0..n[u] { for j in 0..n[v] {
                let mut q = [[0; 2]; 4].map(|_| 0u32);
                for (k, (x, y)) in [(0, 0), (1, 0), (1, 1), (0, 1)].into_iter().enumerate() {
                    let mut g = [0; 3];
                    (g[c], g[u], g[v]) = (end * n[c], i + x, j + y);
                    q[k] = *id.entry(g).or_insert_with(|| { s.pts.push(f(std::array::from_fn(|c| g[c] as f64 / n[c] as f64))); s.pts.len() as u32 - 1 });
                }
                if end == 0 { q.reverse(); }
                for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] { s.tri.push(t); s.face.push((c * 2 + end) as u32); }
            } }
        } }
        s
    }
    /// The same body put elsewhere.
    pub fn moved(mut s: Skin, f: impl Fn(P) -> P) -> Skin { for p in &mut s.pts { *p = f(*p); } s }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn turn(p: P) -> P { let (a, b) = (0.3f64, 0.5f64); let q = [p[0] * a.cos() - p[1] * a.sin(), p[0] * a.sin() + p[1] * a.cos(), p[2]]; [q[0], q[1] * b.cos() - q[2] * b.sin(), q[1] * b.sin() + q[2] * b.cos()] }

    /// Volume, centre and square moments of a turned block come out exactly, whatever the cells.
    #[test]
    fn weights_are_exact() {
        let s = made::moved(made::block([0.0; 3], [10.0, 4.0, 3.0]), turn);
        for size in [3.1, 1.0, 0.7] {
            let c = Cells::new(&s, size);
            assert!((c.volume() - 120.0).abs() < 1e-9, "{}", c.volume());
            let line = Line::<CUT>::new();
            // x^4 y^2 of the turned block, against many small blocks
            let (mut got, mut want) = (0.0, 0.0);
            for e in &c.elems { for q in 0..125 {
                let i = [q % 5, q / 5 % 5, q / 25];
                let w = e.cut.map_or(line.weight[i[0]] * line.weight[i[1]] * line.weight[i[2]], |w| c.weights[w as usize][q]);
                let p: P = std::array::from_fn(|k| c.from[k] + (e.cell[k] as f64 + line.at[i[k]]) * c.h[k]);
                got += w * c.cell_volume() * p[0].powi(4) * p[1].powi(2);
            } }
            let g = shape::gauss(6);
            for (x, a) in &g { for (y, b) in &g { for (z, d) in &g { let p = turn([x * 10.0, y * 4.0, z * 3.0]); want += a * b * d * 120.0 * p[0].powi(4) * p[1].powi(2); } } }
            assert!((got / want - 1.0).abs() < 1e-9, "{got} {want}");
        }
    }
    #[test]
    fn faces_keep_their_area() {
        let s = made::moved(made::block([0.0; 3], [10.0, 4.0, 3.0]), turn);
        let c = Cells::new(&s, 0.9);
        let a: f64 = c.spots(&s, &[1]).iter().map(|s| s.area).sum();
        assert!((a - 12.0).abs() < 1e-9);
        for s in c.spots(&s, &[0, 1, 2, 3, 4, 5]) { assert!(s.at.iter().all(|v| (-0.02..1.02).contains(v)), "{:?}", s.at); }
    }
    /// The two arms of a fork stay apart although one cell holds both.
    #[test]
    fn a_slot_parts_a_cell() {
        // a U: outline swept along y
        let o = [[0.0, 0.0], [20.0, 0.0], [20.0, 2.0], [4.0, 2.0], [4.0, 3.0], [20.0, 3.0], [20.0, 5.0], [0.0, 5.0]];
        let s = fork(&o, 3.0);
        assert!((s.volume() - (100.0 - 16.0) * 3.0).abs() < 1e-9, "{}", s.volume());
        let c = Cells::on(&s, [0.0, 0.0, -1.7], [2.8; 3], [8, 2, 3]);
        assert!((c.volume() - 252.0).abs() < 1e-6, "{}", c.volume());
        // the upper and the lower end of the arms have nodes of their own at the same place
        let (a, _) = c.find([19.9, 1.0, 1.9], [0.0, 0.0, 1.0]);
        let (b, _) = c.find([19.9, 1.0, 3.1], [0.0, 0.0, -1.0]);
        assert_ne!(a, b);
        assert_eq!(c.elems[a as usize].cell, c.elems[b as usize].cell);

        assert!(c.elems[a as usize].node.iter().all(|n| !c.elems[b as usize].node.contains(n)));
    }
    pub fn fork(o: &[[f64; 2]], wide: f64) -> Skin {
        let n = o.len() as u32;
        let mut s = Skin::default();
        for y in [0.0, wide] { for p in o { s.pts.push([p[0], y, p[1]]); } }
        for i in 0..n { let k = (i + 1) % n; for t in [[i, n + k, k], [i, n + i, n + k]] { s.tri.push(t); s.face.push(i); } }
        // the outline as three blocks
        for t in [[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 7], [4, 5, 6], [4, 6, 7]] { s.tri.push(t); s.face.push(8); s.tri.push([t[0] + n, t[2] + n, t[1] + n]); s.face.push(9); }
        s
    }
}

//! A solid as triangles, looked at along a direction: what stands above and below every place.
use kern_math::{Aabb3, Frame, Vec2, Vec3};
use kern_occt::Body;
use kern_occt::show::{Fine, ShownEdge, ShownFace, Sits, show};
use kern_script::kernel::KResult;
use rayon::prelude::*;

pub struct Skin { pub at: Vec<Vec3>, pub tri: Vec<[u32; 3]>, pub face: Vec<u32>, pub faces: Vec<ShownFace>, pub edges: Vec<ShownEdge>, pub bounds: Aabb3, /** How far a triangle may lie beside the shape itself. */ pub chord: f64 }

impl Skin {
    pub fn new(b: &Body) -> KResult<Self> { Self::like(b, 1.0) }
    /// A piece that goes with another: no coarser than that one.
    pub fn like(b: &Body, chord: f64) -> KResult<Self> {
        let d = b.bounds()?.size();
        let size = d.norm();
        // coarser only for what is large in every direction
        let chord = (size / 6000.0).clamp(0.001, (d.x.min(d.y).min(d.z) / 200.0).clamp(0.05, 0.3).min(chord.max(0.05)));
        let s = show(b, Fine { chord, turn: 0.12, small: size / 4000.0 })?;
        let bounds = Aabb3::from_points(s.at.iter().copied());
        Ok(Self { face: s.tri.iter().map(|t| s.face[t[0] as usize]).collect(), at: s.at, tri: s.tri, faces: s.faces, edges: s.edges, bounds, chord })
    }
    pub fn corners(&self, t: usize) -> [Vec3; 3] { self.tri[t].map(|i| self.at[i as usize]) }
    /// How far it reaches along a direction.
    pub fn reach(&self, d: Vec3) -> (f64, f64) { self.at.iter().map(|p| p.dot(d)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, v| (a.0.min(v), a.1.max(v))) }
    /// Heights along a direction at which something begins, ends or is widest, exact where the shape says it.
    pub fn levels(&self, d: Vec3) -> Vec<f64> {
        let mut l = vec![];
        for f in &self.faces {
            match f.sits {
                Sits::Plane { o, n } if n.dot(d).abs() > 1.0 - 1e-9 => l.push(o.dot(d)),
                Sits::Cylinder { o, axis, .. } if axis.dot(d).abs() < 1e-7 => l.push(o.dot(d)),
                Sits::Sphere { o, .. } => l.push(o.dot(d)),
                Sits::Torus { o, axis, .. } if axis.dot(d).abs() > 1.0 - 1e-9 => l.push(o.dot(d)),
                _ => {}
            }
        }
        for e in &self.edges { let (a, b) = e.pts.iter().map(|p| p.dot(d)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, v| (a.0.min(v), a.1.max(v))); if a.is_finite() { l.push(a); if b - a > 1e-7 { l.push(b); } } }
        l.sort_by(f64::total_cmp);
        l.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        l
    }
}

/// From where to where there is material.
pub type Span = [f64; 2];

pub struct View {
    pub f: Frame,
    /// How wide a cell is, the corner of the first one, and how many there are.
    pub px: f64, pub lo: Vec2, pub n: [usize; 2],
    tri: Vec<[Vec3; 3]>,
    at: Vec<u32>, bin: Vec<u32>,
    /// What stands on the middle of every cell.
    from: Vec<u32>, all: Vec<Span>,
}

/// Whether the line to the right of `p` goes through the side, always the same for both triangles that share it.
fn right(p: Vec2, a: Vec3, b: Vec3) -> bool {
    if (a.y > p.y) == (b.y > p.y) { return false; }
    let (a, b) = if (a.x, a.y) < (b.x, b.y) { (a, b) } else { (b, a) };
    a.x + (b.x - a.x) * ((p.y - a.y) / (b.y - a.y)) > p.x
}

impl View {
    /// `f.z()` is the direction that is looked along. `room` cells are left around it.
    pub fn new(s: &Skin, f: Frame, px: f64, room: usize) -> Self {
        let tri: Vec<[Vec3; 3]> = (0..s.tri.len()).map(|t| s.corners(t).map(|p| f.to_local(p))).collect();
        let b = Aabb3::from_points(s.at.iter().map(|p| f.to_local(*p)));
        // middles of cells never lie on round numbers, where edges are
        let lo = Vec2::new(b.min.x - px * (room as f64 + 0.317), b.min.y - px * (room as f64 + 0.291));
        let n = [((b.max.x - lo.x) / px).ceil() as usize + room + 1, ((b.max.y - lo.y) / px).ceil() as usize + room + 1];
        let cells = |t: &[Vec3; 3], each: &mut dyn FnMut(usize)| {
            let (y0, y1) = (t.iter().map(|p| p.y).fold(f64::INFINITY, f64::min), t.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max));
            for j in ((y0 - lo.y) / px).floor().max(0.0) as usize..=(((y1 - lo.y) / px).floor() as usize).min(n[1] - 1) {
                let (a, b) = (lo.y + px * j as f64 - 1e-7, lo.y + px * (j + 1) as f64 + 1e-7);
                let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
                let mut add = |x: f64| { x0 = x0.min(x); x1 = x1.max(x); };
                for k in 0..3 {
                    let (p, q) = (t[k], t[(k + 1) % 3]);
                    if p.y >= a && p.y <= b { add(p.x); }
                    for h in [a, b] { if (p.y > h) != (q.y > h) { add(p.x + (q.x - p.x) * ((h - p.y) / (q.y - p.y))); } }
                }
                if x0 > x1 { continue; }
                for i in ((x0 - 1e-7 - lo.x) / px).floor().max(0.0) as usize..=(((x1 + 1e-7 - lo.x) / px).floor() as usize).min(n[0] - 1) { each(j * n[0] + i); }
            }
        };
        let mut at = vec![0u32; n[0] * n[1] + 1];
        for t in &tri { cells(t, &mut |c| at[c + 1] += 1); }
        for i in 1..at.len() { at[i] += at[i - 1]; }
        let mut next = at.clone();
        let mut bin = vec![0u32; at[n[0] * n[1]] as usize];
        for (i, t) in tri.iter().enumerate() { cells(t, &mut |c| { bin[next[c] as usize] = i as u32; next[c] += 1; }); }
        let mut v = Self { f, px, lo, n, tri, at, bin, from: vec![], all: vec![] };
        let rows: Vec<Vec<Vec<Span>>> = (0..n[1]).into_par_iter().map(|j| (0..n[0]).map(|i| v.stands(v.mid(j * n[0] + i))).collect()).collect();
        v.from = vec![0];
        for c in rows.into_iter().flatten() { v.all.extend(c); v.from.push(v.all.len() as u32); }
        v
    }
    pub fn mid(&self, c: usize) -> Vec2 { Vec2::new(self.lo.x + self.px * ((c % self.n[0]) as f64 + 0.5), self.lo.y + self.px * ((c / self.n[0]) as f64 + 0.5)) }
    pub fn cell(&self, p: Vec2) -> Option<usize> {
        let (i, j) = (((p.x - self.lo.x) / self.px).floor(), ((p.y - self.lo.y) / self.px).floor());
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.n[0] && (j as usize) < self.n[1]).then(|| j as usize * self.n[0] + i as usize)
    }
    pub fn len(&self) -> usize { self.n[0] * self.n[1] }
    /// What stands on the middle of a cell, from below.
    pub fn on(&self, c: usize) -> &[Span] { &self.all[self.from[c] as usize..self.from[c + 1] as usize] }
    /// What stands on any place.
    pub fn stands(&self, p: Vec2) -> Vec<Span> {
        let Some(c) = self.cell(p) else { return vec![] };
        let mut hit: Vec<(f64, i32)> = vec![];
        for t in &self.bin[self.at[c] as usize..self.at[c + 1] as usize] {
            let [a, b, c] = self.tri[*t as usize];
            if !(right(p, a, b) ^ right(p, b, c) ^ right(p, c, a)) { continue; }
            let n = (b - a).cross(c - a);
            if n.z == 0.0 { continue; }
            let (lo, hi) = (a.z.min(b.z).min(c.z), a.z.max(b.z).max(c.z));
            hit.push(((a.z - (n.x * (p.x - a.x) + n.y * (p.y - a.y)) / n.z).clamp(lo, hi), if n.z < 0.0 { 1 } else { -1 }));
        }
        // where one ends and the next begins at the same height there is no gap
        hit.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let (mut out, mut deep, mut from): (Vec<Span>, i32, f64) = (vec![], 0, 0.0);
        for (z, w) in hit {
            if deep == 0 && w > 0 { from = z; }
            deep = (deep + w).max(0);
            if deep == 0 && w < 0 && z > from { match out.last_mut() { Some(l) if from - l[1] < 1e-6 => l[1] = z, _ => out.push([from, z]) } }
        }
        out
    }
    pub fn local(&self, p: Vec3) -> Vec3 { self.f.to_local(p) }
    /// Nothing stands beyond this place, seen along the direction.
    pub fn free(&self, p: Vec3) -> bool { let q = self.local(p); self.stands(Vec2::new(q.x, q.y)).last().is_none_or(|s| s[1] < q.z + 1e-6) }
    /// Nothing stands before it.
    pub fn clear(&self, p: Vec3) -> bool { let q = self.local(p); self.stands(Vec2::new(q.x, q.y)).first().is_none_or(|s| s[0] > q.z - 1e-6) }

    /// Cells that touch each other, by what `same` says of two neighbours. Gives the number of the group of each cell that is `on`.
    pub fn groups(&self, on: &[bool]) -> (Vec<u32>, usize) {
        let mut g = vec![u32::MAX; on.len()];
        let mut n = 0;
        for s in 0..on.len() {
            if !on[s] || g[s] != u32::MAX { continue; }
            g[s] = n;
            let mut open = vec![s];
            while let Some(c) = open.pop() { for d in self.beside(c) { if on[d] && g[d] == u32::MAX { g[d] = n; open.push(d); } } }
            n += 1;
        }
        (g, n as usize)
    }
    pub fn beside(&self, c: usize) -> impl Iterator<Item = usize> {
        let (w, h) = (self.n[0], self.n[1]);
        let (i, j) = (c % w, c / w);
        [(i > 0).then(|| c - 1), (i + 1 < w).then(|| c + 1), (j > 0).then(|| c - w), (j + 1 < h).then(|| c + w)].into_iter().flatten()
    }
    /// All cells within `r` cells of those that are on.
    pub fn grown(&self, on: &[bool], r: f64) -> Vec<bool> {
        let k = r.ceil() as i64;
        let disc: Vec<(i64, i64)> = (-k..=k).flat_map(|x| (-k..=k).map(move |y| (x, y))).filter(|(x, y)| ((x * x + y * y) as f64) <= r * r).collect();
        let mut out = on.to_vec();
        for c in 0..on.len() {
            if !on[c] || self.beside(c).count() == 4 && self.beside(c).all(|d| on[d]) { continue; }
            let (i, j) = ((c % self.n[0]) as i64, (c / self.n[0]) as i64);
            for (x, y) in &disc { let (i, j) = (i + x, j + y); if i >= 0 && j >= 0 && (i as usize) < self.n[0] && (j as usize) < self.n[1] { out[j as usize * self.n[0] + i as usize] = true; } }
        }
        out
    }
}

/// Room between two things that stand on one place: nothing that moves up or down gets out of there.
#[derive(Clone, Copy, Debug)]
pub struct Gap { pub cell: u32, pub from: f64, pub to: f64 }

impl View {
    /// All such rooms. What is only there because round sides are made of flat triangles does not count.
    pub fn gaps(&self, slack: f64) -> Vec<Gap> {
        (0..self.len()).into_par_iter().filter(|c| self.on(*c).len() > 1).flat_map_iter(|c| {
            let m = self.mid(c);
            let near: Vec<Vec<Span>> = [(slack, 0.0), (-slack, 0.0), (0.0, slack), (0.0, -slack)].iter().map(|d| self.stands(Vec2::new(m.x + d.0, m.y + d.1))).collect();
            self.on(c).windows(2).filter(|w| near.iter().all(|s| s.windows(2).any(|v| v[0][1] < w[1][0] && v[1][0] > w[0][1]))).map(|w| Gap { cell: c as u32, from: w[0][1], to: w[1][0] }).collect::<Vec<_>>()
        }).collect()
    }
}

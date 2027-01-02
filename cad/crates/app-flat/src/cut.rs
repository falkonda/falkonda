//! Seams: straight cuts through the skin, and the pieces it falls into.
use crate::skin::{Is, Line, Skin, Tri, closest, key};
use kern_math::Vec3;
use std::collections::HashMap;

/// A seam that was drawn: the line in which a plane cuts the skin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut { /** A place on it, and where the plane looks. */ pub at: Vec3, pub up: Vec3, /** Where it begins and ends. With both, a place apart from the first says which way around it goes. None: at the next seam or the border, or all around. */ pub from: Option<Vec3>, pub to: Option<Vec3>, /** It is not cut open: it is only there for others to end at, where two pieces were joined again. */ pub shut: bool }
impl Cut {
    /// From one place to another, straight as seen from above the skin.
    pub fn line(a: Vec3, b: Vec3, n: Vec3) -> Option<Self> { Some(Self { at: a, up: (b - a).cross(n).normalized()?, from: Some(a), to: Some(b), shut: false }) }
}
const NONE: u32 = u32::MAX;

impl Skin {
    /// Makes sure that there is a corner at the place of the skin nearest to `p`.
    fn corner(&mut self, p: Vec3) -> Option<u32> {
        let (i, _, _) = self.nearest(p)?;
        let t = self.tri[i];
        let at = t.v.map(|k| self.at[k as usize]);
        let w = closest(p, at);
        if let Some(k) = (0..3).find(|k| w[*k] > 0.97) { return Some(t.v[k]); }
        let sides = self.sides();
        if let Some(k) = (0..3).find(|k| w[*k] < 0.03) {
            let (a, b) = (t.v[(k + 1) % 3], t.v[(k + 2) % 3]);
            let s = w[(k + 2) % 3] / (w[(k + 1) % 3] + w[(k + 2) % 3]);
            return Some(self.part(a, b, s, i, &sides[&key(a, b)]));
        }
        // lifted onto the surface
        let q = at[0] * w[0] + at[1] * w[1] + at[2] * w[2];
        let up = (0..3).fold(Vec3::ZERO, |s, k| s - t.n[k] * (w[k] * (q - at[k]).dot(t.n[k]))) * 0.5;
        let n = (t.n[0] * w[0] + t.n[1] * w[1] + t.n[2] * w[2]).normalized().unwrap_or(t.n[0]);
        let m = self.at.len() as u32;
        self.at.push(q + up);
        for k in 0..3 { let mut s = t; (s.v[k], s.n[k]) = (m, n); if k == 0 { self.tri[i] = s; } else { self.tri.push(s); } }
        Some(m)
    }
    /// A place on the surface in the plane, as near to `p` as the triangles have a side there.
    fn start(&mut self, p: Vec3, up: Vec3) -> Option<u32> {
        let mut best: Option<(f64, usize, u32, u32, f64)> = None;
        for (i, t) in self.tri.iter().enumerate() { for k in 0..3 {
            let (a, b) = (t.v[k], t.v[(k + 1) % 3]);
            let (x, y) = (self.at[a as usize], self.at[b as usize]);
            let (s, e) = ((x - p).dot(up), (y - p).dot(up));
            if s * e > 0.0 || s == e { continue; }
            let s = s / (s - e);
            let d = x.lerp(y, s).dist(p);
            if best.is_none_or(|q| d < q.0) { best = Some((d, i, a, b, s)); }
        } }
        let (_, i, a, b, s) = best?;
        let sides = self.sides_at(i, a, b);
        Some(self.meet(a, b, s, i, &sides, p, up))
    }
    /// Cuts along the plane, and gives the number of the new line. None if nothing could be cut. `open` says which lines are seams already.
    pub fn slice(&mut self, c: &Cut, is: Is, open: &dyn Fn(u32) -> bool) -> Option<u32> {
        let (from, to) = (c.from.and_then(|p| self.corner(p)), c.to.and_then(|p| self.corner(p)));
        let first = match (from, to) { (Some(a), _) => a, (None, Some(b)) => b, _ => self.start(c.at, c.up.normalized()?)? };
        let at = if from.is_none() && to.is_none() { c.at } else { self.at[first as usize] };
        // both ends lie in the plane, also after the shape has changed
        let up = match (from, to) { (Some(a), Some(b)) => { let d = (self.at[b as usize] - self.at[a as usize]).normalized()?; (c.up - d * c.up.dot(d)).normalized()? } _ => c.up.normalized()? };
        let n = self.tri.iter().filter(|t| t.v.contains(&first)).fold(Vec3::ZERO, |s, t| s + t.n[t.v.iter().position(|v| *v == first).unwrap_or(0)]);
        let way = up.cross(n).normalized()?;
        let no = self.lines.len() as u32;
        let shut = |s: &Self, v: u32, sides: &crate::skin::Sides| sides.iter().any(|(e, q)| (e.0 == v || e.1 == v) && (q[1] == NONE || s.on.get(e).is_some_and(|l| *l < no && open(*l))));
        let mut made = 0;
        // where seams meet already: what passes close by ends there too, or there would be seams as short as a stitch
        let mut ends_at: HashMap<u32, u32> = HashMap::new();
        for (e, q) in &self.sides() { if q[1] == NONE || self.on.get(e).is_some_and(|l| open(*l)) { for v in [e.0, e.1] { *ends_at.entry(v).or_default() += 1; } } }
        ends_at.retain(|_, n| *n != 2);
        let ends: Vec<(Option<u32>, Vec3)> = match (from, to) {
            (Some(_), Some(b)) => vec![(Some(b), { let (d, hint) = (self.at[b as usize] - at, c.at - c.from.unwrap_or(c.at)); let d = if hint.norm() > 1e-6 { hint } else { d }; if d.dot(way) < 0.0 { -way } else { way } })],
            // one end is free: it goes away from the other, which `at` lies on the way of
            (Some(_), None) | (None, Some(_)) => { let d = c.at - at; let w = if d.norm() > 1e-9 && d.dot(way) < 0.0 { -way } else { way }; vec![(None, w)] }
            (None, None) => vec![(None, way), (None, -way)],
        };
        'ends: for (goal, mut dir) in ends {
            let mut v = first;
            for _ in 0..20_000 {
                // what it can reach from here
                let here = self.at[v as usize];
                let mut best: Option<(f64, u32, u32, f64, usize)> = None;
                for (i, t) in self.tri.iter().enumerate() {
                    let Some(k) = t.v.iter().position(|x| *x == v) else { continue };
                    let (a, b) = (t.v[(k + 1) % 3], t.v[(k + 2) % 3]);
                    let (pa, pb) = (self.at[a as usize], self.at[b as usize]);
                    let (sa, sb) = ((pa - at).dot(up), (pb - at).dot(up));
                    // a place that all but lies in the plane is taken, or a cut would zigzag around a line that runs along it
                    let tiny = 1e-3 * (pa.dist(here) + pb.dist(here));
                    for (j, p, s) in [(a, pa, sa), (b, pb, sb)] { if goal.is_none() && ends_at.contains_key(&j) && v != first { let d = p - here; if s.abs() < 0.06 * pa.dist(pb).max(d.norm()) && d.dot(dir) > 0.5 * d.norm() && best.is_none_or(|q| q.0 < 2.0) { best = Some((2.0, j, NONE, 0.0, i)); } } }
                    let mut take = |x: Vec3, a: u32, b: u32, s: f64| if let Some(d) = (x - here).normalized() { let k = d.dot(dir); if k > 0.05 && best.is_none_or(|q| k > q.0) { best = Some((k, a, b, s, i)); } };
                    if let Some(g) = goal && (a == g || b == g) { take(self.at[g as usize], g, NONE, 0.0); }
                    if sa.abs() <= tiny { take(pa, a, NONE, 0.0); }
                    if sb.abs() <= tiny { take(pb, b, NONE, 0.0); }
                    if sa * sb < 0.0 && sa.abs() > tiny && sb.abs() > tiny { let s = sa / (sa - sb); take(pa.lerp(pb, s), a, b, s); }
                }
                let Some((_, a, b, s, i)) = best else { break };
                let next = if b == NONE { a } else {
                    let sides = self.sides_at(i, a, b);
                    self.meet(a, b, s, i, &sides, at, up)
                };
                let e = key(v, next);
                if !self.on.get(&e).is_some_and(|l| *l < no && open(*l)) { self.on.insert(e, no); made += 1; }
                dir = (self.at[next as usize] - here).normalized().unwrap_or(dir);
                v = next;
                if goal == Some(v) { break; }
                if v == first { break 'ends; }
                let sides = self.near(v);
                if shut(self, v, &sides) { break; }
            }
        }
        if made == 0 { return None; }
        self.lines.push(Line { is, sharp: false });
        Some(no)
    }
    /// The sides around a place, with their triangles.
    fn near(&self, v: u32) -> crate::skin::Sides {
        let mut s: crate::skin::Sides = HashMap::new();
        for (i, t) in self.tri.iter().enumerate() { if t.v.contains(&v) { for k in 0..3 { let (a, b) = (t.v[k], t.v[(k + 1) % 3]); if a == v || b == v { let e = s.entry(key(a, b)).or_insert([NONE; 2]); if e[0] == NONE { e[0] = i as u32; } else { e[1] = i as u32; } } } } }
        s
    }
    fn sides_at(&self, i: usize, a: u32, b: u32) -> [u32; 2] { [i as u32, self.tri.iter().enumerate().find(|(j, t)| *j != i && t.v.contains(&a) && t.v.contains(&b)).map_or(NONE, |t| t.0 as u32)] }
    /// The corner at which a plane meets a side; one of its ends if that is all but there.
    fn meet(&mut self, a: u32, b: u32, s: f64, i: usize, sides: &[u32; 2], at: Vec3, up: Vec3) -> u32 {
        if s < 0.002 { return a; }
        if s > 0.998 { return b; }
        let next = self.along_of(a, b);
        let t = self.tri[i];
        let off = |s: f64, me: &Self| (me.mid((a, b), s, &next, Some(&t)) - at).dot(up);
        // the surface is bent between the two
        let (mut lo, mut hi, mut s) = (0.0, 1.0, s);
        let down = off(0.0, self) < 0.0;
        for _ in 0..60 { let f = off(s, self); if (f < 0.0) == down { lo = s; } else { hi = s; } if f.abs() < 1e-10 { break; } let d = (off(s + 1e-4, self) - f) / 1e-4; let n = s - f / d; s = if n > lo && n < hi { n } else { 0.5 * (lo + hi) }; }
        let p = self.mid((a, b), s, &next, Some(&t));
        self.split((a, b), p, s, sides)
    }
    fn part(&mut self, a: u32, b: u32, s: f64, i: usize, sides: &[u32; 2]) -> u32 { let next = self.along_of(a, b); let t = self.tri[i]; let p = self.mid((a, b), s, &next, Some(&t)); self.split((a, b), p, s, sides) }
    fn along_of(&self, a: u32, b: u32) -> HashMap<(u32, u32), Vec<u32>> { if self.on.contains_key(&key(a, b)) { self.along() } else { HashMap::new() } }
}

/// One side of the border of a piece.
#[derive(Clone, Copy, Debug)]
pub struct Rim { /** Its corners in the piece, in the way around it with the piece on the left. */ pub a: u32, pub b: u32, /** The same in the skin. */ pub side: (u32, u32), /** The line it lies on, if there is one. */ pub line: Option<u32>, /** Another piece, or another side of this one, is sewn onto it. */ pub seam: bool }
/// What hangs together once all seams are open.
#[derive(Clone, Debug, Default)]
pub struct Piece { /** Where its corners are in the skin. */ pub of: Vec<u32>, pub tri: Vec<Tri>, /** The ways around it, the longest one first. */ pub rims: Vec<Vec<Rim>>, /** Nothing is wrapped around or closed in it, so that it can lie flat. */ pub open: bool, pub faces: Vec<u32> }

/// Cuts the skin along all lines that are `open`.
pub fn pieces(s: &Skin, open: &[bool]) -> Vec<Piece> {
    let sides = s.sides();
    let cut = |e: &(u32, u32)| s.on.get(e).is_some_and(|l| open.get(*l as usize).copied().unwrap_or(false));
    // corners of triangles that stay together are one corner
    let n = s.tri.len();
    let mut up: Vec<u32> = (0..3 * n as u32).collect();
    fn root(up: &mut [u32], mut i: u32) -> u32 { while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize]; } i }
    let mut whole: Vec<u32> = (0..n as u32).collect();
    for (e, q) in &sides {
        if q[1] == NONE || cut(e) { continue; }
        for v in [e.0, e.1] {
            let at = |i: u32| 3 * i + s.tri[i as usize].v.iter().position(|x| *x == v).unwrap_or(0) as u32;
            let (a, b) = (root(&mut up, at(q[0])), root(&mut up, at(q[1])));
            up[a.max(b) as usize] = a.min(b);
        }
        let (a, b) = (root(&mut whole, q[0]), root(&mut whole, q[1]));
        whole[a.max(b) as usize] = a.min(b);
    }
    let mut of: HashMap<u32, usize> = HashMap::new();
    let mut out: Vec<Piece> = vec![];
    let mut name: Vec<HashMap<u32, u32>> = vec![];
    for i in 0..n as u32 {
        let r = root(&mut whole, i);
        let p = *of.entry(r).or_insert_with(|| { out.push(Piece::default()); name.push(HashMap::new()); out.len() - 1 });
        let t = s.tri[i as usize];
        let v = [0, 1, 2].map(|k| { let c = root(&mut up, 3 * i + k); let q = &mut out[p]; *name[p].entry(c).or_insert_with(|| { q.of.push(t.v[k as usize]); q.of.len() as u32 - 1 }) });
        out[p].tri.push(Tri { v, ..t });
        if !out[p].faces.contains(&t.face) { out[p].faces.push(t.face); }
    }
    for p in &mut out {
        // what has no other triangle beside it is border
        let mut seen: HashMap<(u32, u32), i32> = HashMap::new();
        for t in &p.tri { for k in 0..3 { *seen.entry(key(t.v[k], t.v[(k + 1) % 3])).or_default() += 1; } }
        let edges = seen.len();
        let mut next: HashMap<u32, Vec<Rim>> = HashMap::new();
        for t in &p.tri { for k in 0..3 { let (a, b) = (t.v[k], t.v[(k + 1) % 3]); if seen[&key(a, b)] == 1 { let side = key(p.of[a as usize], p.of[b as usize]); next.entry(a).or_default().push(Rim { a, b, side, line: s.on.get(&side).copied(), seam: sides.get(&side).is_some_and(|q| q[1] != NONE) }); } } }
        let mut first: Vec<u32> = next.keys().copied().collect();
        first.sort_unstable();
        let mut knot = false;
        for a in first {
            while let Some(r) = next.get_mut(&a).and_then(Vec::pop) {
                let mut l = vec![r];
                let mut v = r.b;
                while v != a { let Some(r) = next.get_mut(&v).and_then(|l| { knot |= l.len() > 1; l.pop() }) else { knot = true; break }; l.push(r); v = r.b; }
                p.rims.push(l);
            }
        }
        let long = |l: &[Rim]| l.iter().map(|r| s.at[r.side.0 as usize].dist(s.at[r.side.1 as usize])).sum::<f64>();
        p.rims.sort_by(|a, b| long(b).total_cmp(&long(a)));
        // corners less sides plus triangles: 2 less the openings for everything that is like a sheet with holes
        p.open = !knot && !p.rims.is_empty() && p.of.len() as i64 - edges as i64 + p.tri.len() as i64 == 2 - p.rims.len() as i64;
    }
    out
}

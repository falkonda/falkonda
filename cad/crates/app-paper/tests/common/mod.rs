//! Solids to draw, made without a kernel: flat faces with holes, round walls, turned shapes. And random numbers that are always the same.
#![allow(dead_code)]

use app_paper::*;
use kern_math::{Transform, Vec2, Vec3};
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

pub fn v2(x: f64, y: f64) -> Vec2 { Vec2::new(x, y) }
pub fn v3(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }

pub struct Rnd(pub u64);
impl Rnd {
    pub fn next(&mut self) -> f64 { self.0 = self.0 * 16807 % 2147483647; self.0 as f64 / 2147483647.0 }
    pub fn between(&mut self, a: f64, b: f64) -> f64 { a + (b - a) * self.next() }
    pub fn dir(&mut self) -> Vec3 { loop { let v = v3(self.between(-1.0, 1.0), self.between(-1.0, 1.0), self.between(-1.0, 1.0)); if v.norm() > 0.1 && v.norm() < 1.0 { return v.normalized().unwrap(); } } }
    pub fn look(&mut self) -> Look { loop { let (d, u) = (self.dir(), self.dir()); if let Some(l) = Look::new(d, u) { return l; } } }
}

/// Fails with what is meant when two numbers are further apart than `e`.
#[track_caller]
pub fn near(a: f64, b: f64, e: f64, what: &str) { assert!((a - b).abs() <= e, "{what}: {a} is not {b}"); }

/// A piece of an outline in a plane.
#[derive(Clone, Copy, Debug)]
pub enum Seg { Line(Vec2, Vec2), Arc { c: Vec2, r: f64, from: f64, sweep: f64 } }

impl Seg {
    pub fn ends(&self) -> [Vec2; 2] { match *self { Seg::Line(a, b) => [a, b], Seg::Arc { c, r, from, sweep } => [from, from + sweep].map(|t| c + v2(r * t.cos(), r * t.sin())) } }
    /// Points on it without the last one.
    pub fn points(&self, step: f64) -> Vec<Vec2> {
        match *self {
            Seg::Line(a, _) => vec![a],
            Seg::Arc { c, r, from, sweep } => { let n = (sweep.abs() / step - 1e-9).ceil().max(1.0) as usize; (0..n).map(|i| { let t = from + sweep * i as f64 / n as f64; c + v2(r * t.cos(), r * t.sin()) }).collect() }
        }
    }
    pub fn moved(&self, d: Vec2) -> Seg { match *self { Seg::Line(a, b) => Seg::Line(a + d, b + d), Seg::Arc { c, r, from, sweep } => Seg::Arc { c: c + d, r, from, sweep } } }
}

pub fn circle(x: f64, y: f64, r: f64) -> Vec<Seg> { vec![Seg::Arc { c: v2(x, y), r, from: 0.0, sweep: TAU }] }
pub fn poly(p: &[(f64, f64)]) -> Vec<Seg> { (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); Seg::Line(v2(a.0, a.1), v2(b.0, b.1)) }).collect() }
/// A box with rounded corners, counter-clockwise.
pub fn rounded(x: f64, y: f64, w: f64, h: f64, r: f64) -> Vec<Seg> {
    if r <= 0.0 { return poly(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)]); }
    let mut out = vec![];
    let c = [(x + w - r, y + r), (x + w - r, y + h - r), (x + r, y + h - r), (x + r, y + r)];
    for (i, c) in c.iter().enumerate() {
        let from = -FRAC_PI_2 + FRAC_PI_2 * i as f64;
        let a = Seg::Arc { c: v2(c.0, c.1), r, from, sweep: FRAC_PI_2 };
        if let Some(l) = out.last().map(|s: &Seg| s.ends()[1]) && l.dist(a.ends()[0]) > 1e-9 { out.push(Seg::Line(l, a.ends()[0])); }
        out.push(a);
    }
    let (l, f) = (out[out.len() - 1].ends()[1], out[0].ends()[0]);
    if l.dist(f) > 1e-9 { out.push(Seg::Line(l, f)); }
    out
}
/// A slot between two points.
pub fn slot(a: Vec2, b: Vec2, r: f64) -> Vec<Seg> {
    let w = (b - a).y.atan2((b - a).x);
    let (p, q) = (Seg::Arc { c: b, r, from: w - FRAC_PI_2, sweep: PI }, Seg::Arc { c: a, r, from: w + FRAC_PI_2, sweep: PI });
    vec![p, Seg::Line(p.ends()[1], q.ends()[0]), q, Seg::Line(q.ends()[1], p.ends()[0])]
}

/// Puts a body together from faces. Its edges are found where two faces meet.
pub struct Make { pub b: Body, by: HashMap<[i64; 3], usize>, at: Vec<Vec3>, side: Vec<f64>, /** The largest angle between two points of a circle. */ pub step: f64 }

impl Make {
    pub fn new() -> Self { Self { b: Body { id: 1, part: 1, name: "Part".into(), ..Body::default() }, by: HashMap::new(), at: vec![], side: vec![], step: step() } }
    /// A face; `side` is 1 if the material lies inside of the round shape, -1 around a hole.
    pub fn face(&mut self, sits: Sits, side: f64) -> u32 { self.b.faces.push(Face { id: self.b.faces.len() as u64 + 101, sits, thread: None }); self.side.push(side); self.b.faces.len() as u32 - 1 }
    fn out(&self, f: u32, p: Vec3, flat: Vec3) -> Vec3 {
        let y = |o: Vec3, a: Vec3| { let y = p - o; (y - a * y.dot(a)).normalized() };
        let n = match self.b.faces[f as usize].sits {
            Sits::Plane { n, .. } => Some(n),
            Sits::Cylinder { o, axis, .. } => y(o, axis),
            Sits::Cone { tip, axis, half } => y(tip, axis).map(|e| e * half.cos() - axis * half.sin()),
            Sits::Sphere { o, .. } => (p - o).normalized(),
            Sits::Torus { o, axis, major, .. } => y(o, axis).and_then(|e| (p - o - e * major).normalized()),
            Sits::Other => None,
        };
        n.map_or(flat, |n| n * self.side[f as usize])
    }
    /// A triangle of a face, turned the right way around.
    pub fn tri(&mut self, f: u32, p: [Vec3; 3]) {
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        if n.norm() < 1e-13 { return; }
        let flat = n.normalized().unwrap();
        let o = self.out(f, (p[0] + p[1] + p[2]) / 3.0, flat);
        let p = if o.dot(n) < 0.0 { [p[0], p[2], p[1]] } else { p };
        let k = self.b.at.len() as u32;
        for q in p { let out = self.out(f, q, if o.dot(n) < 0.0 { -flat } else { flat }); self.b.at.push(q); self.b.out.push(out); self.b.face.push(f); }
        self.b.tri.push([k, k + 1, k + 2]);
    }
    /// Triangles with their own normals, for faces that lie on nothing known.
    pub fn free(&mut self, f: u32, p: [Vec3; 3], n: [Vec3; 3]) {
        let k = self.b.at.len() as u32;
        let turn = (p[1] - p[0]).cross(p[2] - p[0]).dot(n[0] + n[1] + n[2]) < 0.0;
        for i in if turn { [0, 2, 1] } else { [0, 1, 2] } { self.b.at.push(p[i]); self.b.out.push(n[i]); self.b.face.push(f); }
        self.b.tri.push([k, k + 1, k + 2]);
    }
    /// The wall between two rows of points.
    pub fn wall(&mut self, f: u32, a: &[Vec3], b: &[Vec3]) { for i in 1..a.len() { self.tri(f, [a[i - 1], a[i], b[i]]); self.tri(f, [a[i - 1], b[i], b[i - 1]]); } }
    /// A flat face inside of the first line, with the others as holes. `put` leads from the plane into space.
    pub fn flat(&mut self, n: Vec3, loops: &[Vec<Vec2>], put: &dyn Fn(Vec2) -> Vec3) -> u32 {
        let f = self.face(Sits::Plane { o: put(loops[0][0]), n }, 1.0);
        self.more(f, loops, put);
        f
    }
    /// Thin triangles without any area stay, as they do in real meshes: without them the sides beside them would be open.
    pub fn more(&mut self, f: u32, loops: &[Vec<Vec2>], put: &dyn Fn(Vec2) -> Vec3) {
        let Sits::Plane { n, .. } = self.b.faces[f as usize].sits else { panic!("not flat") };
        let o = put(v2(0.0, 0.0));
        let turn = (put(v2(1.0, 0.0)) - o).cross(put(v2(0.0, 1.0)) - o).dot(n) < 0.0;
        for t in ears(loops) {
            let k = self.b.at.len() as u32;
            for i in if turn { [0, 2, 1] } else { [0, 1, 2] } { self.b.at.push(put(t[i])); self.b.out.push(n); self.b.face.push(f); }
            self.b.tri.push([k, k + 1, k + 2]);
        }
    }

    /// Finds the edges and gives the body.
    pub fn done(mut self) -> Body {
        let key = |p: Vec3| [p.x, p.y, p.z].map(|x| (x * 1e6 + 0.123).round() as i64);
        let no: Vec<usize> = self.b.at.iter().map(|p| { let n = self.by.len(); let i = *self.by.entry(key(*p)).or_insert(n); if i == self.at.len() { self.at.push(*p); } i }).collect();
        // sides of triangles between two faces
        let mut sides: HashMap<(usize, usize), Vec<u32>> = HashMap::new();
        for t in &self.b.tri { if (0..3).any(|k| no[t[k] as usize] == no[t[(k + 1) % 3] as usize]) { continue; } for k in 0..3 { let (a, b) = (no[t[k] as usize], no[t[(k + 1) % 3] as usize]); sides.entry((a.min(b), a.max(b))).or_default().push(self.b.face[t[0] as usize]); } }
        let mut list: Vec<((usize, usize), [u32; 2])> = sides.into_iter().filter_map(|(k, f)| match f[..] { [a, b] if a != b => Some((k, [a.min(b), a.max(b)])), [a] => Some((k, [a, a])), _ => None }).collect();
        list.sort();
        let mut touch: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, (k, _)) in list.iter().enumerate() { touch.entry(k.0).or_default().push(i); touch.entry(k.1).or_default().push(i); }
        let end = |p: usize| { let l = &touch[&p]; l.len() != 2 || list[l[0]].1 != list[l[1]].1 };
        let mut used = vec![false; list.len()];
        let mut order: Vec<usize> = (0..list.len()).filter(|i| end(list[*i].0.0) || end(list[*i].0.1)).collect();
        order.extend(0..list.len());
        for i in order {
            if used[i] { continue; }
            used[i] = true;
            let ((a, b), f) = list[i];
            let (a, b) = if end(b) && !end(a) { (b, a) } else { (a, b) };
            let mut run = vec![a, b];
            loop {
                let p = run[run.len() - 1];
                if end(p) || p == run[0] { break; }
                let Some(j) = touch[&p].iter().copied().find(|j| !used[*j]) else { break };
                used[j] = true;
                run.push(if list[j].0.0 == p { list[j].0.1 } else { list[j].0.0 });
            }
            let pts: Vec<Vec3> = run.iter().map(|i| self.at[*i]).collect();
            // the same direction of the material on both sides means that one runs into the other
            let m = pts[pts.len() / 2 - 1].lerp(pts[pts.len() / 2], if pts.len() > 2 { 1.0 } else { 0.5 });
            let n = f.map(|f| {
                if self.b.faces[f as usize].sits != Sits::Other { return self.out(f, m, Vec3::Z); }
                let near = (0..self.b.at.len()).filter(|i| self.b.face[*i] == f).min_by(|a, b| self.b.at[*a].dist(m).total_cmp(&self.b.at[*b].dist(m))).unwrap();
                self.b.out[near]
            });
            let bend = if f[0] != f[1] && n[0].cross(n[1]).norm() < 1e-6 && n[0].dot(n[1]) > 0.0 { Bend::Smooth } else { Bend::Sharp };
            let curve = Curve::of(&pts, 1e-7);
            self.b.edges.push(Edge { id: self.b.edges.len() as u64 + 1001, pts, curve, faces: f.map(|f| f as usize), bend });
        }
        self.b
    }
}
impl Default for Make { fn default() -> Self { Self::new() } }

/// Cuts a flat shape with holes into triangles. The first line is the border and goes around counter-clockwise, or it is turned.
pub fn ears(loops: &[Vec<Vec2>]) -> Vec<[Vec2; 3]> {
    let area = |l: &[Vec2]| (0..l.len()).map(|i| l[i].cross(l[(i + 1) % l.len()])).sum::<f64>();
    let mut p = loops[0].clone();
    if area(&p) < 0.0 { p.reverse(); }
    let mut holes: Vec<Vec<Vec2>> = loops[1..].iter().map(|l| { let mut l = l.clone(); if area(&l) > 0.0 { l.reverse(); } l }).collect();
    let far = |l: &[Vec2]| (0..l.len()).max_by(|a, b| l[*a].x.total_cmp(&l[*b].x)).unwrap();
    holes.sort_by(|a, b| b[far(b)].x.total_cmp(&a[far(a)].x));
    // a bridge from every hole to the border
    for h in holes {
        let i = far(&h);
        let m = h[i];
        let free = |q: Vec2| (0..p.len()).all(|k| { let (a, b) = (p[k], p[(k + 1) % p.len()]); let s = |a: Vec2, b: Vec2, c: Vec2| (b - a).cross(c - a); a == q || b == q || !(s(m, q, a) * s(m, q, b) <= 0.0 && s(a, b, m) * s(a, b, q) <= 0.0) });
        let mut order: Vec<usize> = (0..p.len()).filter(|k| p[*k].x >= m.x - 1e-12).collect();
        order.sort_by(|a, b| p[*a].dist(m).total_cmp(&p[*b].dist(m)));
        let looks = |k: usize| { let (a, b, c) = (p[(k + p.len() - 1) % p.len()], p[k], p[(k + 1) % p.len()]); let s = |a: Vec2, b: Vec2, c: Vec2| (b - a).cross(c - a); if s(a, b, c) >= 0.0 { s(a, b, m) > 0.0 && s(b, c, m) > 0.0 } else { s(a, b, m) > 0.0 || s(b, c, m) > 0.0 } };
        let k = order.iter().copied().find(|k| looks(*k) && free(p[*k])).expect("a hole outside of its border");
        let mut q = p[..=k].to_vec();
        q.extend(h[i..].iter().chain(&h[..=i]).copied());
        q.extend_from_slice(&p[k..]);
        p = q;
    }
    let mut out = vec![];
    let mut l: Vec<usize> = (0..p.len()).collect();
    let s = |a: usize, b: usize, c: usize| (p[b] - p[a]).cross(p[c] - p[a]);
    // how round the triangle at a corner is, if it can be cut off
    let good = |l: &[usize], i: usize| -> Option<f64> {
        let n = l.len();
        let (a, b, c) = (l[(i + n - 1) % n], l[i], l[(i + 1) % n]);
        let w = s(a, b, c);
        if w <= 1e-14 { return None; }
        if l.iter().any(|q| ![a, b, c].contains(q) && p[*q] != p[a] && p[*q] != p[b] && p[*q] != p[c] && s(a, b, *q) >= 0.0 && s(b, c, *q) >= 0.0 && s(c, a, *q) >= 0.0) { return None; }
        Some(w / (p[a].dist(p[b]).powi(2) + p[b].dist(p[c]).powi(2) + p[c].dist(p[a]).powi(2)))
    };
    let mut q: Vec<Option<f64>> = (0..l.len()).map(|i| good(&l, i)).collect();
    while l.len() > 3 {
        let n = l.len();
        if q.iter().all(|q| q.is_none()) { q = (0..n).map(|i| good(&l, i)).collect(); }
        // the roundest ear first, so that no thin ones pile up
        let best = (0..n).filter_map(|i| q[i].map(|w| (i, w))).max_by(|a, b| a.1.total_cmp(&b.1));
        let i = match best { Some((i, _)) => i, None => (0..n).min_by(|i, j| s(l[(i + n - 1) % n], l[*i], l[(i + 1) % n]).abs().total_cmp(&s(l[(j + n - 1) % n], l[*j], l[(j + 1) % n]).abs())).unwrap() };
        out.push([p[l[(i + n - 1) % n]], p[l[i]], p[l[(i + 1) % n]]]);
        l.remove(i);
        q.remove(i);
        for k in [(i + n - 2) % (n - 1), i % (n - 1)] { q[k] = good(&l, k); }
    }
    out.push([p[l[0]], p[l[1]], p[l[2]]]);
    out
}

/// What is cut into a pulled shape from above: outlines that follow each other downwards, each with the depth at which it ends.
#[derive(Clone, Debug)]
pub struct Dig { pub steps: Vec<(Vec<Seg>, f64)>, /** A cone at the bottom of a round hole. */ pub tip: bool, /** A cone at the mouth: its radius. */ pub sink: Option<f64> }
pub fn hole(x: f64, y: f64, r: f64, deep: f64) -> Dig { Dig { steps: vec![(circle(x, y, r), deep)], tip: false, sink: None } }
pub fn seat(x: f64, y: f64, r: f64, deep: f64, wide: f64, floor: f64) -> Dig { Dig { steps: vec![(circle(x, y, wide), floor), (circle(x, y, r), deep)], tip: false, sink: None } }

/// Pulls an outline (counter-clockwise) up from 0 to `h` and digs into it from above. A depth of `h` or more goes through.
pub fn pull(outline: &[Seg], h: f64, digs: &[Dig], step: f64) -> Body {
    let mut m = Make::new();
    m.step = step;
    let pts = |l: &[Seg]| l.iter().flat_map(|s| s.points(step)).collect::<Vec<_>>();
    let up = |z: f64| move |p: Vec2| v3(p.x, p.y, z);
    let first = |d: &Dig| match (d.sink, d.steps[0].0[0]) { (Some(r), Seg::Arc { c, .. }) => circle(c.x, c.y, r), _ => d.steps[0].0.clone() };
    let mut top = vec![pts(outline)];
    top.extend(digs.iter().map(|d| pts(&first(d))));
    let mut low = vec![pts(outline)];
    low.extend(digs.iter().filter(|d| d.steps[d.steps.len() - 1].1 >= h).map(|d| pts(&d.steps[d.steps.len() - 1].0)));
    m.flat(-Vec3::Z, &low, &up(0.0));
    m.flat(Vec3::Z, &top, &up(h));
    sides(&mut m, outline, 0.0, h, 1.0);
    for d in digs {
        let mut z = h;
        if let (Some(r), Seg::Arc { c, r: s, .. }) = (d.sink, d.steps[0].0[0]) {
            let low = h - (r - s);
            let f = m.face(Sits::Cone { tip: v3(c.x, c.y, low - s), axis: Vec3::Z, half: PI / 4.0 }, -1.0);
            let ring = |r: f64, z: f64| { let mut v: Vec<Vec3> = pts(&circle(c.x, c.y, r)).into_iter().map(up(z)).collect(); v.push(v[0]); v };
            m.wall(f, &ring(r, h), &ring(s, low));
            z = low;
        }
        for (i, (l, deep)) in d.steps.iter().enumerate() {
            let low = (h - deep).max(0.0);
            sides(&mut m, l, low, z, -1.0);
            z = low;
            if z <= 0.0 { break; }
            if let Some(next) = d.steps.get(i + 1) { m.flat(Vec3::Z, &[pts(l), pts(&next.0)], &up(z)); }
            else if let (true, Seg::Arc { c, r, .. }) = (d.tip, l[0]) {
                let deep = r / (59f64.to_radians()).tan();
                let f = m.face(Sits::Cone { tip: v3(c.x, c.y, z - deep), axis: Vec3::Z, half: 59f64.to_radians() }, -1.0);
                let mut ring: Vec<Vec3> = pts(l).into_iter().map(up(z)).collect();
                ring.push(ring[0]);
                for w in ring.windows(2) { m.tri(f, [v3(c.x, c.y, z - deep), w[0], w[1]]); }
            } else { m.flat(Vec3::Z, &[pts(l)], &up(z)); }
        }
    }
    m.done()
}

/// Upright walls on an outline that goes around counter-clockwise.
pub fn sides(m: &mut Make, l: &[Seg], lo: f64, hi: f64, side: f64) {
    for s in l {
        let mut p = s.points(m.step);
        p.push(if (s.ends()[0] - s.ends()[1]).norm() < 1e-9 { p[0] } else { s.ends()[1] });
        let f = match *s {
            Seg::Line(a, b) => { let d = (b - a).normalized().unwrap(); m.face(Sits::Plane { o: v3(a.x, a.y, lo), n: v3(d.y, -d.x, 0.0) * side }, 1.0) }
            Seg::Arc { c, r, sweep, .. } => m.face(Sits::Cylinder { o: v3(c.x, c.y, lo), axis: Vec3::Z, r }, side * sweep.signum()),
        };
        m.wall(f, &p.iter().map(|p| v3(p.x, p.y, lo)).collect::<Vec<_>>(), &p.iter().map(|p| v3(p.x, p.y, hi)).collect::<Vec<_>>());
    }
}

/// Turns an outline about Z. Its x is the distance from the axis and its y the height; it goes around the material counter-clockwise.
pub fn turned(outline: &[Seg], step: f64) -> Body {
    let mut m = Make::new();
    m.step = step;
    let n = (TAU / step).ceil() as usize;
    let ring = |p: Vec2| -> Vec<Vec3> { (0..=n).map(|i| { let t = TAU * (i % n) as f64 / n as f64; v3(p.x * t.cos(), p.x * t.sin(), p.y) }).collect() };
    for s in outline {
        let [a, b] = s.ends();
        if a.x.abs() < 1e-9 && b.x.abs() < 1e-9 && matches!(s, Seg::Line(..)) { continue; }
        let clean = |p: Vec2| if p.x.abs() < 1e-9 { v2(0.0, p.y) } else { p };
        let (f, mut rows) = match *s {
            Seg::Line(a, b) if (a.x - b.x).abs() < 1e-12 => (m.face(Sits::Cylinder { o: v3(0.0, 0.0, a.y), axis: Vec3::Z, r: a.x }, (b.y - a.y).signum()), vec![a, b]),
            Seg::Line(a, b) if (a.y - b.y).abs() < 1e-12 => (m.face(Sits::Plane { o: v3(0.0, 0.0, a.y), n: Vec3::Z * (a.x - b.x).signum() }, 1.0), vec![a, b]),
            Seg::Line(a, b) => {
                let k = (b.x - a.x) / (b.y - a.y);
                let tip = v3(0.0, 0.0, a.y - a.x / k);
                (m.face(Sits::Cone { tip, axis: Vec3::Z * k.signum(), half: k.abs().atan() }, (b.y - a.y).signum()), vec![a, b])
            }
            Seg::Arc { c, r, sweep, .. } => {
                let mut v = s.points(step);
                v.push(b);
                let sits = if c.x.abs() < 1e-9 { Sits::Sphere { o: v3(0.0, 0.0, c.y), r } } else { Sits::Torus { o: v3(0.0, 0.0, c.y), axis: Vec3::Z, major: c.x, minor: r } };
                (m.face(sits, sweep.signum()), v)
            }
        };
        for p in &mut rows { *p = clean(*p); }
        for w in rows.windows(2) { m.wall(f, &ring(w[0]), &ring(w[1])); }
    }
    m.done()
}

pub fn block(w: f64, d: f64, h: f64) -> Body { pull(&rounded(0.0, 0.0, w, d, 0.0), h, &[], step()) }
pub fn ball(r: f64) -> Body { turned(&[Seg::Arc { c: v2(0.0, 0.0), r, from: -FRAC_PI_2, sweep: PI }], step()) }
pub fn cone(r: f64, h: f64) -> Body { turned(&poly(&[(0.0, 0.0), (r, 0.0), (0.0, h)]), step()) }
pub fn ring(major: f64, minor: f64) -> Body { turned(&circle(major, 0.0, minor), step()) }
pub fn tube(r: f64, wall: f64, h: f64) -> Body { turned(&poly(&[(r - wall, 0.0), (r, 0.0), (r, h), (r - wall, h)]), step()) }
pub fn rod(r: f64, h: f64) -> Body { turned(&poly(&[(0.0, 0.0), (r, 0.0), (r, h), (0.0, h)]), step()) }

/// A block with a through hole, a blind one with a tip, one with a seat, and one with a countersink.
pub fn drilled() -> Body {
    pull(&rounded(0.0, 0.0, 80.0, 50.0, 0.0), 20.0, &[
        hole(15.0, 15.0, 5.0, 20.0),
        Dig { steps: vec![(circle(35.0, 30.0, 4.0), 12.0)], tip: true, sink: None },
        seat(55.0, 25.0, 3.0, 20.0, 6.0, 7.0),
        Dig { steps: vec![(circle(70.0, 38.0, 2.5), 20.0)], tip: false, sink: Some(5.0) },
    ], step())
}
/// A plate with rounded corners, two pockets with rounded corners, a slot, and six holes on a circle with one in the middle.
pub fn plate() -> Body {
    let mut d = vec![Dig { steps: vec![(rounded(62.0, 8.0, 40.0, 20.0, 4.0), 6.0)], tip: false, sink: None }, Dig { steps: vec![(rounded(62.0, 34.0, 40.0, 18.0, 4.0), 6.0)], tip: false, sink: None }, Dig { steps: vec![(slot(v2(110.0, 20.0), v2(110.0, 40.0), 3.0), 10.0)], tip: false, sink: None }, hole(30.0, 30.0, 8.0, 10.0)];
    for i in 0..6 { let t = PI / 3.0 * i as f64; d.push(hole(30.0 + 18.0 * t.cos(), 30.0 + 18.0 * t.sin(), 2.25, 10.0)); }
    pull(&rounded(0.0, 0.0, 120.0, 60.0, 6.0), 10.0, &d, step())
}
/// A turned shaft with shoulders, a groove, a chamfer at one end and a round at a shoulder.
pub fn shaft() -> Body {
    let mut l = poly(&[(0.0, 0.0), (9.0, 0.0), (10.0, 1.0), (10.0, 30.0), (15.0, 30.0), (15.0, 55.0), (12.0, 55.0), (12.0, 58.0), (15.0, 58.0), (15.0, 70.0), (8.0, 70.0)]);
    l.pop();
    // from the last shoulder up with a round in the corner
    l.pop();
    l.push(Seg::Line(v2(15.0, 70.0), v2(10.0, 70.0)));
    l.push(Seg::Arc { c: v2(10.0, 72.0), r: 2.0, from: -FRAC_PI_2, sweep: -FRAC_PI_2 });
    l.push(Seg::Line(v2(8.0, 72.0), v2(8.0, 100.0)));
    l.push(Seg::Line(v2(8.0, 100.0), v2(0.0, 100.0)));
    turned(&l, step())
}
/// An angle with a round inside and outside of its bend, two holes in each leg and rounded ends of the upright one.
pub fn bracket() -> Body {
    let (w, l, h, t, r) = (40.0, 60.0, 50.0, 6.0, 5.0);
    let mut m = Make::new();
    let step = m.step;
    let side = [
        Seg::Line(v2(r + t, 0.0), v2(l, 0.0)), Seg::Line(v2(l, 0.0), v2(l, t)), Seg::Line(v2(l, t), v2(t + r, t)),
        Seg::Arc { c: v2(t + r, t + r), r, from: -FRAC_PI_2, sweep: -FRAC_PI_2 },
        Seg::Line(v2(t, t + r), v2(t, h)), Seg::Line(v2(t, h), v2(0.0, h)), Seg::Line(v2(0.0, h), v2(0.0, r + t)),
        Seg::Arc { c: v2(t + r, t + r), r: t + r, from: PI, sweep: FRAC_PI_2 },
    ];
    let pts: Vec<Vec2> = side.iter().flat_map(|s| s.points(step)).collect();
    m.flat(-Vec3::Y, std::slice::from_ref(&pts), &|p| v3(p.x, 0.0, p.y));
    m.flat(Vec3::Y, &[pts], &|p| v3(p.x, w, p.y));
    let round = |x: f64, y: f64, r: f64| circle(x, y, r)[0].points(step);
    let holes = |a: f64| [round(a, 10.0, 3.0), round(a, 30.0, 3.0)];
    for s in &side {
        let [a, b] = s.ends();
        match *s {
            Seg::Line(..) => {
                let d = (b - a).normalized().unwrap();
                let n = v3(d.y, 0.0, -d.x);
                let len = a.dist(b);
                let put = |p: Vec2| { let q = a + d * p.x; v3(q.x, p.y, q.y) };
                let mut loops = vec![vec![v2(0.0, 0.0), v2(len, 0.0), v2(len, w), v2(0.0, w)]];
                // holes through the lying leg at x = 45 and through the upright one at z = 35
                if n.z.abs() > 0.5 && len > 20.0 { loops.extend(holes((45.0 - a.x) * d.x)); }
                if n.x.abs() > 0.5 && len > 20.0 { loops.extend(holes((35.0 - a.y) * d.y)); }
                m.flat(n, &loops, &put);
            }
            Seg::Arc { c, r, sweep, .. } => {
                let f = m.face(Sits::Cylinder { o: v3(c.x, 0.0, c.y), axis: Vec3::Y, r }, sweep.signum());
                let mut p = s.points(step);
                p.push(b);
                m.wall(f, &p.iter().map(|p| v3(p.x, 0.0, p.y)).collect::<Vec<_>>(), &p.iter().map(|p| v3(p.x, w, p.y)).collect::<Vec<_>>());
            }
        }
    }
    for y in [10.0, 30.0] {
        let f = m.face(Sits::Cylinder { o: v3(45.0, y, 0.0), axis: Vec3::Z, r: 3.0 }, -1.0);
        let around = |x: f64, y: f64| { let mut p = round(x, y, 3.0); p.push(p[0]); p };
        m.wall(f, &around(45.0, y).iter().map(|p| v3(p.x, p.y, 0.0)).collect::<Vec<_>>(), &around(45.0, y).iter().map(|p| v3(p.x, p.y, t)).collect::<Vec<_>>());
        let f = m.face(Sits::Cylinder { o: v3(0.0, y, 35.0), axis: Vec3::X, r: 3.0 }, -1.0);
        m.wall(f, &around(35.0, y).iter().map(|p| v3(0.0, p.y, p.x)).collect::<Vec<_>>(), &around(35.0, y).iter().map(|p| v3(t, p.y, p.x)).collect::<Vec<_>>());
    }
    m.done()
}
/// A block 40 deep whose upper right corner is cut off at an angle, with a blind hole of 10, 12 deep, and a pin hole of 5 square to that face.
pub fn wedge(turn: f64) -> Body { wedge_of(turn, 36.0, 40.0, [(v2(18.0, 20.0), 5.0, 12.0), (v2(8.0, 8.0), 2.5, 6.0)]) }
/// The same with a slanted face `len` long and `w` wide, and two holes in it: where from its lower corner, radius and depth.
pub fn wedge_of(turn: f64, len: f64, w: f64, holes: [(Vec2, f64, f64); 2]) -> Body {
    let mut m = Make::new();
    let step = m.step;
    let (c, s) = (turn.cos(), turn.sin());
    // the slanted face leads from (60, 20) up to the left, as it leans
    let a = v2(60.0, 20.0);
    let up = v2(-s, c);
    let b = a + up * len;
    let side = [v2(0.0, 0.0), v2(60.0, 0.0), a, b, v2(0.0, b.y)];
    m.flat(-Vec3::Y, &[side.to_vec()], &|p| v3(p.x, 0.0, p.y));
    m.flat(Vec3::Y, &[side.to_vec()], &|p| v3(p.x, w, p.y));
    for i in 0..side.len() {
        let (p, q) = (side[i], side[(i + 1) % side.len()]);
        let d = (q - p).normalized().unwrap();
        let n = v3(d.y, 0.0, -d.x);
        let l = p.dist(q);
        let put = |r: Vec2| { let q = p + d * r.x; v3(q.x, r.y, q.y) };
        let mut loops = vec![vec![v2(0.0, 0.0), v2(l, 0.0), v2(l, w), v2(0.0, w)]];
        if i == 2 {
            loops.extend(holes.iter().map(|(c, r, _)| circle(c.x, c.y, *r)[0].points(step)));
            for (c, r, deep) in holes {
                let f = m.face(Sits::Cylinder { o: put(c), axis: n, r }, -1.0);
                let mut ring = circle(c.x, c.y, r)[0].points(step);
                m.flat(n, std::slice::from_ref(&ring), &|x| put(x) - n * deep);
                ring.push(ring[0]);
                m.wall(f, &ring.iter().map(|x| put(*x)).collect::<Vec<_>>(), &ring.iter().map(|x| put(*x) - n * deep).collect::<Vec<_>>());
            }
        }
        m.flat(n, &loops, &put);
    }
    m.done()
}
/// A round flange of 100, 12 thick, with a bore of 30 and holes of 9 on a circle of 76 at these angles.
pub fn flange(at: &[f64]) -> Body {
    let mut digs = vec![hole(0.0, 0.0, 15.0, 12.0)];
    for (i, a) in at.iter().enumerate() { let p = v2(38.0 * a.to_radians().cos(), 38.0 * a.to_radians().sin()); digs.push(if i % 2 == 0 { hole(p.x, p.y, 4.5, 12.0) } else { seat(p.x, p.y, 4.5, 12.0, 7.5, 5.0) }); }
    pull(&circle(0.0, 0.0, 50.0), 12.0, &digs, step())
}
/// A shaft of 20, 900 long, with a thinner end of 14, 40 long, at both sides.
pub fn axle() -> Body { axle_of(7.0, 10.0, 40.0, 900.0) }
pub fn axle_of(r: f64, big: f64, end: f64, long: f64) -> Body { turned(&poly(&[(0.0, 0.0), (r, 0.0), (r, end), (big, end), (big, long - end), (r, long - end), (r, long), (0.0, long)]), step()) }
/// A hill whose top nobody knows a formula for: only triangles and normals tell its shape.
pub fn hill(n: usize) -> Body {
    let mut m = Make::new();
    let z = |x: f64, y: f64| 10.0 + 4.0 * (x / 6.0).sin() * (y / 5.0).cos();
    let out = |x: f64, y: f64| v3(-4.0 / 6.0 * (x / 6.0).cos() * (y / 5.0).cos(), 4.0 / 5.0 * (x / 6.0).sin() * (y / 5.0).sin(), 1.0).normalized().unwrap();
    let (w, d) = (40.0, 30.0);
    let f = m.face(Sits::Other, 1.0);
    let at = |i: usize, j: usize| (w * i as f64 / n as f64, d * j as f64 / n as f64);
    let p = |(x, y): (f64, f64)| v3(x, y, z(x, y));
    for i in 0..n { for j in 0..n {
        let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
        for t in [[0, 1, 2], [0, 2, 3]] { m.free(f, t.map(|k: usize| p(q[k])), t.map(|k: usize| out(q[k].0, q[k].1))); }
    } }
    m.flat(-Vec3::Z, &[vec![v2(0.0, 0.0), v2(w, 0.0), v2(w, d), v2(0.0, d)]], &|p| v3(p.x, p.y, 0.0));
    for (n3, k) in [(-Vec3::Y, 0), (Vec3::X, 1), (Vec3::Y, 2), (-Vec3::X, 3)] {
        let row: Vec<Vec3> = (0..=n).map(|i| p(match k { 0 => at(i, 0), 1 => at(n, i), 2 => at(i, n), _ => at(0, i) })).collect();
        let f = m.face(Sits::Plane { o: v3(row[0].x, row[0].y, 0.0), n: n3 }, 1.0);
        let (o, d) = (v3(row[0].x, row[0].y, 0.0), (row[n] - row[0]).normalized().map(|d| v3(d.x, d.y, 0.0)).and_then(|d| d.normalized()).unwrap());
        let mut edge: Vec<Vec2> = row.iter().map(|p| v2((*p - o).dot(d), p.z)).collect();
        edge.extend([v2((row[n] - o).dot(d), 0.0), v2(0.0, 0.0)]);
        // by the points themselves, so that they are the same to the last bit
        let back = |q: Vec2| row.iter().copied().find(|p| (*p - o).dot(d) == q.x && p.z == q.y).unwrap_or(o + d * q.x + Vec3::Z * q.y);
        m.more(f, &[edge], &back);
    }
    m.done()
}

pub fn placed(mut b: Body, id: u64, t: Transform) -> Body { b.id = id; b.part = id; b.place = Some(t); b }
/// A shaft in a bearing, in a housing with a cover that four screws hold. The bearing is one piece of two rings.
pub fn unit() -> Vec<Body> {
    let set = |b: Body, id: u64, part: u64, name: &str, kind: &str, x: f64, y: f64, z: f64| { let mut b = placed(b, id, Transform::translation(v3(x, y, z))); b.mass = Some(volume(&b) * if kind == "Steel" { 7.85e-3 } else { 2.7e-3 }); (b.part, b.name, b.material) = (part, name.into(), kind.into()); b };
    let holes = |r: f64, deep: f64| -> Vec<Dig> { [(24.0, 0.0), (0.0, 24.0), (-24.0, 0.0), (0.0, -24.0)].map(|(x, y)| hole(x, y, r, deep)).to_vec() };
    let mut dig = holes(2.0, 12.0);
    dig.push(seat(0.0, 0.0, 8.0, 30.0, 16.0, 11.0));
    let mut lid = holes(2.2, 5.0);
    lid.push(hole(0.0, 0.0, 7.0, 5.0));
    let mut l = vec![set(pull(&circle(0.0, 0.0, 30.0), 30.0, &dig, step()), 1, 1, "Housing", "Aluminium 6082", 0.0, 0.0, 0.0), set(pull(&circle(0.0, 0.0, 30.0), 5.0, &lid, step()), 2, 2, "Cover", "Aluminium 6082", 0.0, 0.0, 30.0)];
    l.push(set(turned(&poly(&[(0.0, -20.0), (6.0, -20.0), (6.0, 50.0), (0.0, 50.0)]), step()), 3, 3, "Shaft", "Steel", 0.0, 0.0, 0.0));
    for (i, (a, b)) in [(6.0, 8.5), (13.0, 16.0)].into_iter().enumerate() { let mut r = set(turned(&poly(&[(a, 0.0), (b, 0.0), (b, 11.0), (a, 11.0)]), step()), 4 + i as u64, 4, "Bearing 12 × 32 × 11", "Steel", 0.0, 0.0, 19.0); r.piece = Some(1); l.push(r); }
    for (i, (x, y)) in [(24.0, 0.0), (0.0, 24.0), (-24.0, 0.0), (0.0, -24.0)].into_iter().enumerate() { l.push(set(turned(&poly(&[(0.0, 0.0), (2.0, 0.0), (2.0, 14.0), (3.5, 14.0), (3.5, 18.0), (0.0, 18.0)]), step()), 6 + i as u64, 5, "Screw M4 × 14", "Steel", x, y, 21.0)); }
    l
}
pub fn tilted(b: Body) -> Body { let t = Transform::rotation(v3(3.0, 4.0, 5.0), v3(0.3, -0.7, 0.5), 0.9).unwrap(); let id = b.id; placed(b, id, t) }

/// Every solid of the tests, with its name.
pub fn zoo() -> Vec<(&'static str, Body)> {
    vec![("block", block(30.0, 20.0, 10.0)), ("drilled", drilled()), ("plate", plate()), ("shaft", shaft()), ("bracket", bracket()), ("ball", ball(10.0)), ("cone", cone(10.0, 24.0)), ("ring", ring(20.0, 5.0)), ("tube", tube(10.0, 0.4, 30.0)), ("hill", hill(40))]
}

/// The size of a body from its triangles; also checks that they close and look outwards.
pub fn volume(b: &Body) -> f64 {
    let key = |p: Vec3| [p.x, p.y, p.z].map(|x| (x * 1e6 + 0.123).round() as i64);
    let mut sides: HashMap<_, i32> = HashMap::new();
    let mut v = 0.0;
    for t in &b.tri {
        let p = t.map(|i| b.at[i as usize]);
        v += p[0].dot(p[1].cross(p[2])) / 6.0;
        for k in 0..3 { let (a, c) = (key(p[k]), key(p[(k + 1) % 3])); if a != c { *sides.entry(if a < c { (a, c) } else { (c, a) }).or_default() += if a < c { 1 } else { -1 }; } }
    }
    assert_eq!(sides.values().filter(|n| **n != 0).count(), 0, "open sides");
    v
}

/// The same solids with many more triangles.
pub fn fine(name: &str) -> Option<Body> {
    STEP.with(|s| s.set(TAU / 144.0));
    let b = zoo().into_iter().find(|b| b.0 == name).map(|b| b.1);
    STEP.with(|s| s.set(TAU / 48.0));
    b
}
thread_local! { static STEP: std::cell::Cell<f64> = const { std::cell::Cell::new(TAU / 48.0) }; }
/// The largest angle between two points of a circle, for the solids made here.
pub fn step() -> f64 { STEP.with(|s| s.get()) }
/// How a solid is called on its drawing.
pub fn title(name: &str) -> &'static str { match name { "block" => "Block", "drilled" => "Drilled block", "plate" => "Motor plate", "shaft" => "Drive shaft", "bracket" => "Angle bracket", "ball" => "Ball", "cone" => "Cone", "ring" => "Ring", "tube" => "Sleeve", "rod" => "Rod", "hill" => "Hill", "dressed" => "Motor plate", "assembly" => "Base plate", _ => "Part" } }

/// A plate full of holes, `k` by `k` of them, made cell by cell so that it is ready quickly: many triangles and many edges.
pub fn sieve(k: usize, points: usize) -> Body {
    let (a, r, h) = (10.0, 3.0, 8.0);
    let n = points / 4 * 4;
    let mut m = Make::new();
    let w = a * k as f64;
    let (top, low) = (m.face(Sits::Plane { o: v3(0.0, 0.0, h), n: Vec3::Z }, 1.0), m.face(Sits::Plane { o: Vec3::ZERO, n: -Vec3::Z }, 1.0));
    let sides = [(-Vec3::Y, Vec3::ZERO), (Vec3::X, v3(w, 0.0, 0.0)), (Vec3::Y, v3(w, w, 0.0)), (-Vec3::X, v3(0.0, w, 0.0))].map(|(n, o)| (m.face(Sits::Plane { o, n }, 1.0), o));
    // around a hole, and where the same direction meets the border of its cell
    let ring: Vec<(Vec2, Vec2)> = (0..=n).map(|i| { let t = TAU * (i % n) as f64 / n as f64 + PI / 4.0; let d = v2(t.cos(), t.sin()); (d * r, d * (0.5 * a / d.x.abs().max(d.y.abs()))) }).collect();
    for j in 0..k { for i in 0..k {
        let c = v2(a * (i as f64 + 0.5), a * (j as f64 + 0.5));
        let at = |p: Vec2, z: f64| v3(c.x + p.x, c.y + p.y, z);
        let f = m.face(Sits::Cylinder { o: at(v2(0.0, 0.0), 0.0), axis: Vec3::Z, r }, -1.0);
        for w in ring.windows(2) {
            let ((p, q), (u, v)) = (w[0], w[1]);
            m.tri(f, [at(p, 0.0), at(u, 0.0), at(u, h)]);
            m.tri(f, [at(p, 0.0), at(u, h), at(p, h)]);
            for (g, z) in [(top, h), (low, 0.0)] { m.tri(g, [at(p, z), at(q, z), at(v, z)]); m.tri(g, [at(p, z), at(v, z), at(u, z)]); }
            // the four sides of the plate, where a cell lies at one
            for (s, (g, _)) in sides.iter().enumerate() {
                let out = match s { 0 => j == 0 && q.y < -0.4999 * a && v.y < -0.4999 * a, 1 => i == k - 1 && q.x > 0.4999 * a && v.x > 0.4999 * a, 2 => j == k - 1 && q.y > 0.4999 * a && v.y > 0.4999 * a, _ => i == 0 && q.x < -0.4999 * a && v.x < -0.4999 * a };
                if out { m.tri(*g, [at(q, 0.0), at(v, 0.0), at(v, h)]); m.tri(*g, [at(q, 0.0), at(v, h), at(q, h)]); }
            }
        }
    } }
    m.done()
}

/// The flat face of a body that looks along `n` and lies `at` far along it.
pub fn plane(b: &Body, n: Vec3, at: f64) -> Ref {
    let f = b.faces.iter().find(|f| matches!(f.sits, Sits::Plane { o, n: m } if m.dist(n) < 1e-9 && (o.dot(n) - at).abs() < 1e-9)).unwrap_or_else(|| panic!("no face at {at} along {n:?}"));
    let Sits::Plane { o, .. } = f.sits else { panic!() };
    Ref::face(b.id, f.id, o)
}
/// The round face of a radius that is nearest to a place.
pub fn round_at(b: &Body, r: f64, p: Vec3) -> Ref {
    let mid = |f: &Face| match f.sits { Sits::Cylinder { o, axis, r: q } if (q - r).abs() < 1e-9 => Some(o + axis * (p - o).dot(axis)), Sits::Sphere { o, r: q } if (q - r).abs() < 1e-9 => Some(o), Sits::Torus { o, minor, .. } if (minor - r).abs() < 1e-9 => Some(o), Sits::Cone { tip, .. } if r == 0.0 => Some(tip), _ => None };
    let f = b.faces.iter().filter(|f| mid(f).is_some()).min_by(|a, c| mid(a).unwrap().dist(p).total_cmp(&mid(c).unwrap().dist(p))).unwrap_or_else(|| panic!("nothing with the radius {r}"));
    Ref::face(b.id, f.id, mid(f).unwrap())
}
/// The edge whose middle is nearest to a place.
pub fn edge_at(b: &Body, p: Vec3) -> Ref {
    let mid = |e: &Edge| match e.curve { Curve::Circle { o, .. } if e.pts[0].dist(e.pts[e.pts.len() - 1]) < 1e-9 => o, _ => { let n = e.pts.len(); if n.is_multiple_of(2) { (e.pts[n / 2 - 1] + e.pts[n / 2]) * 0.5 } else { e.pts[n / 2] } } };
    let e = b.edges.iter().min_by(|a, c| mid(a).dist(p).total_cmp(&mid(c).dist(p))).unwrap();
    Ref::edge(b.id, e.id, mid(e))
}
/// Everything written on a drawing that belongs to a size, from top to bottom.
pub fn words(d: &Drawing, id: SizeId) -> Vec<String> {
    let mut l: Vec<(f64, f64, String)> = d.items.iter().filter(|i| i.of == Tag::Size(id)).filter_map(|i| if let Draw::Text(t) = &i.draw { let (s, c) = t.turn.sin_cos(); let up = v2(-s, -c); Some((-t.at.dot(up), t.at.dot(v2(c, -s)), t.text.clone())) } else { None }).collect();
    l.sort_by(|a, b| ((a.0 * 10.0).round()).total_cmp(&(b.0 * 10.0).round()).then(a.1.total_cmp(&b.1)));
    l.into_iter().map(|x| x.2).collect()
}

//! What a tool, a mould and a wall see of a part: the same facts for every way of making it, measured once.
use app_engine::{Fine, Seen};
use app_stage::{Mesh, Ray};
use kern_math::Vec3;
use kern_occt::Body;
use kern_occt::show::{ShownFace, Sits};
use kern_script::kernel::{Bend, EdgeInfo, EdgeKind};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Rays start this far in front of the skin.
const OFF: f64 = 2e-3;
/// What leans less than this against a direction, as a sine, is upright: a fifth of a degree.
pub const UPRIGHT: f64 = 0.0035;
/// Two sides that lean more than this against each other, as a cosine, are no wall.
const FACING: f64 = 0.75;

/// A round hole: all pieces of one bore.
#[derive(Clone, Debug)]
pub struct Bore { pub faces: Vec<usize>, pub o: Vec3, pub axis: Vec3, pub r: f64, /** How long its side is. */ pub long: f64 }
/// An inner fillet, or the end of a slot.
#[derive(Clone, Debug)]
pub struct Nook { pub face: usize, pub r: f64, /** Its line, and how long it is. None for a ring. */ pub line: Option<(Vec3, f64)>, pub at: Vec3 }
/// The thinnest wall, its two sides, and where.
#[derive(Clone, Copy, Debug)]
pub struct Wall { pub t: f64, pub faces: [usize; 2], pub at: Vec3, /** How much of it is about as thin, in mm². */ pub area: f64 }
impl Wall { /** Only a small place is so thin, as between a hole and the border. */ pub fn small(&self) -> bool { self.area < 50.0 * self.t * self.t } }
/// The faces of one thread, all around one line.
#[derive(Clone, Debug)]
pub struct Thread { pub faces: Vec<usize>, pub o: Vec3, pub axis: Vec3, pub pitch: f64, /** In a hole. */ pub inside: bool }

#[derive(Clone)]
pub struct Look {
    /// Cut into small triangles, so that a face can have more than one colour. The faces are numbered as those of the body.
    pub mesh: Arc<Mesh>,
    rough: Arc<Mesh>,
    pub faces: Vec<ShownFace>, pub edges: Vec<EdgeInfo>,
    /// Of every triangle: its middle, the way out of the material, its size.
    pub mid: Vec<Vec3>, pub out: Vec<Vec3>, pub size: Vec<f64>,
    /// How thick the wall is behind it, where another side lies across.
    pub wall: Vec<Option<f64>>,
    /// How large a ball inside gets that touches it: how thick the material is around there. Small beside outer edges.
    pub ball: Vec<f64>,
    pub thin: Option<Wall>,
    pub area: Vec<f64>, pub whole: f64, pub volume: f64,
    /// Only round or break an edge.
    pub trim: Vec<bool>,
    /// Faces that nothing is known about, because the kernel has no sound triangles for them.
    pub torn: Vec<bool>,
    /// As far as triangles may stand in front of the shape itself.
    slack: f64,
    pub bores: Vec<Bore>, pub nooks: Vec<Nook>, pub threads: Vec<Thread>,
    /// Directions to come from, both ways of every line one after the other, and which triangles are free from there.
    pub ways: Vec<Vec3>, pub free: Vec<Vec<bool>>,
    /// The way out of the material at the corners, by place and face.
    corners: HashMap<([i64; 3], u32), Vec3>,
}

fn key(p: Vec3) -> [i64; 3] { [p.x, p.y, p.z].map(|v| ((v + 0.000_37) * 500.0).round() as i64) }
/// The same line, whichever way it runs.
fn along(a: Vec3, b: Vec3) -> bool { a.dot(b).abs() > 1.0 - 1e-7 }
fn apart(p: Vec3, o: Vec3, axis: Vec3) -> f64 { (p - o).cross(axis).norm() }

/// The closest place on the surface that a face lies on.
fn onto(s: &Sits, p: Vec3) -> Option<Vec3> {
    Some(match *s {
        Sits::Plane { o, n } => p - n * (p - o).dot(n),
        Sits::Cylinder { o, axis, r } => { let q = o + axis * (p - o).dot(axis); q + (p - q).normalized()? * r }
        Sits::Sphere { o, r } => o + (p - o).normalized()? * r,
        Sits::Cone { tip, axis, half } => { let side = p - tip; let up = side.dot(axis); let d = (side - axis * up).normalized()?; let line = axis * half.cos() + d * half.sin(); tip + line * side.dot(line) }
        Sits::Torus { o, axis, major, minor } => { let up = (p - o).dot(axis); let d = (p - o - axis * up).normalized()?; let c = o + d * major; c + (p - c).normalized()? * minor }
        Sits::Other => return None,
    })
}
/// The face is part of something that was turned around this line.
pub fn turned(s: &Sits, o: Vec3, axis: Vec3) -> bool {
    match *s {
        Sits::Plane { n, .. } => along(n, axis),
        Sits::Cylinder { o: p, axis: a, .. } | Sits::Torus { o: p, axis: a, .. } | Sits::Cone { tip: p, axis: a, .. } => along(a, axis) && apart(p, o, axis) < 1e-4,
        Sits::Sphere { o: p, .. } => apart(p, o, axis) < 1e-4,
        Sits::Other => false,
    }
}

impl Look {
    /// `trim` tells which faces only round or break an edge, where that is known. None if it was stopped.
    pub fn new(body: &Body, trim: &[bool], stop: &AtomicBool) -> Result<Option<Self>, String> {
        let info = body.faces().map_err(|e| e.message)?;
        let size = body.bounds().map_err(|e| e.message)?.size().norm();
        // coarser than on the screen: rays go through all of it many times, and what counts is measured on the surfaces
        let chord = (size / 2500.0).clamp(0.004, 0.2);
        let seen = Seen::new(body, Fine { chord, turn: 0.2, small: size / 2500.0 }).map_err(|e| e.message)?;
        // a face that the kernel cuts into triangles that lie over each other many times would stop every ray
        let torn: Vec<bool> = info.iter().enumerate().map(|(f, i)| seen.mesh.triangles_of(f as u32).map(|t| (t[1] - t[0]).cross(t[2] - t[0]).norm() / 2.0).sum::<f64>() > 1.5 * i.area + 1e-3).collect();
        let rough = if torn.contains(&true) { let m = &seen.mesh; let tri = (0..m.tri.len()).filter(|t| !torn[m.face_of(*t) as usize]).map(|t| m.tri[t]).collect(); Arc::new(Mesh::new(m.v.clone(), tri, m.faces, m.edges.clone())) } else { seen.mesh.clone() };
        let edges = body.edges().map_err(|e| e.message)?.to_vec();
        let volume = body.mass().map_err(|e| e.message)?.volume;
        // about 30 000 triangles where the shape itself needs fewer
        let skin: f64 = info.iter().map(|f| f.area).sum();
        let mesh = Arc::new(app_trial::draw::finer(&rough, (skin / 3000.0).sqrt().max(1e-3)));
        let n = mesh.tri.len();
        let (mut mid, mut out, mut size) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
        for t in &mesh.tri {
            let [a, b, c] = t.map(|i| mesh.at(i));
            let x = (b - a).cross(c - a);
            mid.push((a + b + c) / 3.0);
            size.push(x.norm() / 2.0);
            // the corners know how the surface itself looks there; a flat triangle on a round face is off by a degree or two
            let n = t.iter().fold(Vec3::ZERO, |s, i| { let v = mesh.v[*i as usize]; s + Vec3::new(v[3] as f64, v[4] as f64, v[5] as f64) });
            let flat = x.normalized();
            out.push(match (n.normalized(), flat) { (Some(n), Some(f)) if n.dot(f) > 0.9 => n, (Some(n), None) => n, (_, f) => f.unwrap_or(Vec3::Z) });
        }
        let mut corners = HashMap::new();
        for v in &rough.v { corners.insert((key(Vec3::new(v[0] as f64, v[1] as f64, v[2] as f64)), v[6].to_bits()), Vec3::new(v[3] as f64, v[4] as f64, v[5] as f64)); }
        let area: Vec<f64> = info.iter().map(|f| f.area).collect();
        let faces = seen.faces;
        let mut l = Self { wall: vec![None; n], ball: vec![0.0; n], thin: None, whole: area.iter().sum(), volume, trim: vec![false; faces.len()], torn, slack: 1.2 * chord + OFF, bores: vec![], nooks: vec![], threads: vec![], ways: vec![], free: vec![], mesh, rough, faces, edges, mid, out, size, area, corners };
        l.trim = (0..l.faces.len()).map(|f| trim.get(f) == Some(&true) || l.breaks(f)).collect();
        l.rounds();
        l.screws();
        l.walls();
        if stop.load(Relaxed) { return Ok(None); }
        for d in l.lines() { for d in [d, -d] { l.come(d); if stop.load(Relaxed) { return Ok(None); } } }
        Ok(Some(l))
    }
    pub fn face(&self, t: usize) -> usize { self.mesh.face_of(t) as usize }
    pub fn long(&self) -> f64 { self.mesh.bounds.size().norm() }
    /// Triangles of some faces.
    pub fn of(&self, faces: &[usize]) -> impl Iterator<Item = usize> + '_ { let mut on = vec![false; self.faces.len()]; for f in faces { on[*f] = true; } (0..self.mid.len()).filter(move |t| on[self.face(*t)]) }

    /// How far a face reaches along a direction.
    pub fn reach(&self, faces: &[usize], d: Vec3) -> (f64, f64) { faces.iter().flat_map(|f| self.rough.triangles_of(*f as u32)).flatten().map(|p| p.dot(d)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, v| (a.0.min(v), a.1.max(v))) }

    /// A fillet or a chamfer of an outer edge, by its shape: narrow, between two larger faces.
    fn breaks(&self, f: usize) -> bool {
        match self.faces[f].sits {
            Sits::Cylinder { axis, r, .. } => { let (a, b) = self.reach(&[f], axis); let sweep = self.area[f] / (r * (b - a)).max(1e-12); sweep < 2.8 && r < 0.1 * self.long() && self.smooth(f) }
            Sits::Torus { .. } => self.smooth(f),
            Sits::Other => self.smooth(f) && self.area[f] < 0.05 * self.whole,
            _ => false,
        }
    }
    /// It goes over into two other faces without a corner.
    fn smooth(&self, f: usize) -> bool { self.edges.iter().filter(|e| e.bend == Bend::Smooth && e.faces[0] != e.faces[1] && e.faces.contains(&f)).count() >= 2 }

    /// Finds the bores and the inner fillets.
    fn rounds(&mut self) {
        let mut l: Vec<Bore> = vec![];
        for (f, s) in self.faces.iter().enumerate() {
            let Sits::Cylinder { o, axis, r } = s.sits else { continue };
            if !s.hollow { continue; }
            match l.iter_mut().find(|b| (b.r - r).abs() < 1e-5 && along(b.axis, axis) && apart(o, b.o, b.axis) < 1e-4) { Some(b) => b.faces.push(f), None => l.push(Bore { faces: vec![f], o, axis, r, long: 0.0 }) }
        }
        for mut b in l {
            // pieces on one line that are far apart are holes of their own, like those of a hinge
            let mut by: Vec<(f64, f64, usize)> = b.faces.iter().map(|f| { let (x, y) = self.reach(&[*f], b.axis); (x, y, *f) }).collect();
            by.sort_by(|p, q| p.0.total_cmp(&q.0));
            let mut runs: Vec<(f64, f64, Vec<usize>)> = vec![];
            for (x, y, f) in by { match runs.last_mut() { Some(l) if x < l.1 + 1e-4 => { l.1 = l.1.max(y); l.2.push(f); } _ => runs.push((x, y, vec![f])) } }
            for (x, y, faces) in runs {
                let turn = faces.iter().map(|f| self.area[*f]).sum::<f64>() / (b.r * (y - x)).max(1e-12);
                if turn > 5.2 { b.long = y - x; b.o = b.o + b.axis * ((x + y) / 2.0 - b.o.dot(b.axis)); b.faces = faces; self.bores.push(b.clone()); }
                else { for f in faces { let (x, y) = self.reach(&[f], b.axis); if y - x > 1e-3 { self.nooks.push(Nook { face: f, r: b.r, line: Some((b.axis, y - x)), at: self.faces[f].spot }); } } }
            }
        }
        for (f, s) in self.faces.iter().enumerate() { if let (Sits::Torus { minor, .. }, true) = (s.sits, s.hollow) { self.nooks.push(Nook { face: f, r: minor, line: None, at: s.spot }); } }
    }

    /// Finds the threads. A screw that turns into itself moves every place of its skin along the skin, and by the same way for one turn.
    fn screws(&mut self) {
        let mut lines: Vec<(Vec3, Vec3)> = vec![];
        for s in &self.faces { let (o, a) = match s.sits { Sits::Cylinder { o, axis, .. } => (o, axis), Sits::Cone { tip, axis, .. } => (tip, axis), _ => continue }; if !lines.iter().any(|l| along(l.1, a) && apart(o, l.0, l.1) < 1e-3) { lines.push((o, a)); } }
        let mut points: HashMap<usize, Vec<(Vec3, Vec3)>> = HashMap::new();
        for v in &self.rough.v { let f = v[6].to_bits() as usize; if matches!(self.faces[f].sits, Sits::Other) { points.entry(f).or_default().push((Vec3::new(v[0] as f64, v[1] as f64, v[2] as f64), Vec3::new(v[3] as f64, v[4] as f64, v[5] as f64))); } }
        let mut out: Vec<Thread> = vec![];
        let mut all: Vec<_> = points.into_iter().filter(|p| p.1.len() > 8).collect();
        all.sort_by_key(|p| p.0);
        for (f, p) in all {
            let fits = lines.iter().find_map(|(o, a)| {
                let mut h: Vec<f64> = p.iter().filter(|(_, n)| n.dot(*a).abs() > 0.1).map(|(q, n)| -n.dot(a.cross(*q - *o)) / n.dot(*a)).collect();
                // the round ground and top of it only have to go around the line
                if h.len() * 2 < p.len() { return None; }
                h.sort_by(f64::total_cmp);
                let m = h[h.len() / 2];
                let near = h.iter().filter(|v| (**v - m).abs() < 0.05 * m.abs() + 1e-3).count();
                (m.abs() > 5e-3 && near * 10 >= h.len() * 9).then_some((*o, *a, m.abs() * std::f64::consts::TAU))
            });
            let Some((o, axis, pitch)) = fits else { continue };
            let inside = { let (q, n) = p[p.len() / 2]; let r = q - o - axis * (q - o).dot(axis); n.dot(r) < 0.0 };
            match out.iter_mut().find(|t| along(t.axis, axis) && apart(o, t.o, axis) < 1e-3 && (t.pitch - pitch).abs() < 0.1 * pitch) { Some(t) => t.faces.push(f), None => out.push(Thread { faces: vec![f], o, axis, pitch, inside }) }
        }
        // its ground and its top, and the small faces where it ends
        for t in &mut out {
            let mut i = 0;
            while i < t.faces.len() {
                for e in &self.edges { if e.faces.contains(&t.faces[i]) { for g in e.faces { if !t.faces.contains(&g) && self.edges.iter().filter(|e| e.faces.contains(&g) && e.faces.iter().any(|f| t.faces.contains(f))).count() >= 2 && self.area[g] < self.area[t.faces[0]].max(1.0) * 2.0 { let (s, r) = (&self.faces[g].sits, self.reach(&[g], t.axis)); if matches!(s, Sits::Other) || r.1 - r.0 < 3.0 * t.pitch || turned(s, t.o, t.axis) && !matches!(s, Sits::Plane { .. }) { t.faces.push(g); } } } } }
                i += 1;
            }
        }
        self.threads = out;
    }
    /// The face belongs to a thread.
    pub fn thread(&self, f: usize) -> bool { self.threads.iter().any(|t| t.faces.contains(&f)) }

    /// How thick the material is everywhere, and where it is thinnest.
    fn walls(&mut self) {
        let hits: Vec<Option<(f64, usize)>> = (0..self.mid.len()).into_par_iter().map(|t| {
            let (p, n) = (self.mid[t], self.out[t]);
            let h = self.rough.ray(Ray { o: p - n * OFF, d: -n }, None)?;
            let (c, l) = (-h.normal.dot(n), h.t + OFF);
            // the largest ball that touches this side here and the other one
            (c > FACING).then(|| (2.0 * l * c / (1.0 + c), h.face as usize))
        }).collect();
        let mut pairs: HashMap<[usize; 2], Vec<(f64, usize)>> = HashMap::new();
        for (t, h) in hits.iter().enumerate() {
            let Some((d, g)) = *h else { continue };
            let f = self.face(t);
            // rounded edges are no walls, and a sliver at the end of a wedge is one only if it has some size
            if self.trim[f] || self.trim[g] || self.size[t] < 1e-9 { continue; }
            if self.thread(f) || self.thread(g) { continue; }
            pairs.entry([f, g]).or_default().push((d, t));
        }
        // where two sides meet in a sharp edge everything gets thin: a wall has some size
        let best = pairs.into_iter().filter_map(|(k, mut l)| {
            l.sort_by(|a, b| a.0.total_cmp(&b.0));
            let most = l.iter().map(|x| self.size[x.1]).sum::<f64>();
            let mut sum = 0.0;
            let first = *l.iter().find(|x| { sum += self.size[x.1]; sum >= (0.3f64).min(0.2 * most) && x.0 > 0.02 })?;
            let much = l.iter().filter(|x| x.0 < 1.25 * first.0).map(|x| self.size[x.1]).sum::<f64>();
            Some((k, (first.0, first.1, much)))
        });
        self.ball = (0..self.mid.len()).into_par_iter().map(|t| {
            let (p, n) = (self.mid[t], self.out[t]);
            // it shrinks until nothing of the skin is inside of it: each time to the ball that goes through what was closest to its middle
            let mut r = self.rough.ray(Ray { o: p - n * OFF, d: -n }, None).map_or(0.0, |h| (h.t + OFF) / 2.0);
            for _ in 0..12 {
                let Some((_, q)) = self.rough.near(p - n * r, r * 0.98 - OFF) else { break };
                let v = p - q;
                let k = v.dot(n);
                if k < 1e-9 { break; }
                let s = v.norm2() / (2.0 * k);
                if s > 0.995 * r { break; }
                r = s;
            }
            2.0 * r
        }).collect();
        self.wall = hits.into_iter().map(|h| h.map(|h| h.0)).collect();
        let mut all: Vec<([usize; 2], (f64, usize, f64))> = best.collect();
        all.sort_by(|a, b| a.1.0.total_cmp(&b.1.0).then(a.0.cmp(&b.0)));
        // the triangles are only close to the shape, so the first few are measured on the surfaces themselves
        self.thin = all.into_iter().take(12).map(|(faces, (d, t, area))| self.exact(faces, self.mid[t], d).filter(|w| w.t > 0.5 * d).map_or(Wall { t: d, faces, at: self.mid[t], area }, |w| Wall { area, ..w })).min_by(|a, b| a.t.total_cmp(&b.t));
    }
    /// From one surface to the other and back until nothing gets shorter. None if that leaves the faces.
    fn exact(&self, faces: [usize; 2], p: Vec3, d: f64) -> Option<Wall> {
        let [a, b] = faces.map(|f| &self.faces[f].sits);
        let mut p = onto(a, p)?;
        let mut q = onto(b, p)?;
        for _ in 0..5000 { let r = onto(a, q)?; let s = onto(b, r)?; let done = r.dist(p) < 1e-10; (p, q) = (r, s); if done { break; } }
        let t = p.dist(q);
        if t < 1e-6 || t > d + 2.0 * self.slack { return None; }
        // straight through the material, from the one face to the other
        let n = (q - p) / t;
        let h = self.rough.ray(Ray { o: p + n * (t / 2.0), d: n }, None)?;
        let k = self.rough.ray(Ray { o: p + n * (t / 2.0), d: -n }, None)?;
        let near = 0.05 * t + self.long() * 1e-3;
        (h.face as usize == faces[1] && k.face as usize == faces[0] && (h.t - t / 2.0).abs() < near && (k.t - t / 2.0).abs() < near).then_some(Wall { t, faces, at: p, area: 0.0 })
    }

    /// The lines a part is likely made along: the main ones, square to its large flat faces, and along its bores.
    fn lines(&self) -> Vec<Vec3> {
        let mut l: Vec<(Vec3, f64)> = [Vec3::X, Vec3::Y, Vec3::Z].map(|d| (d, 0.0)).into();
        let mut add = |d: Vec3, a: f64| match l.iter_mut().find(|k| k.0.dot(d).abs() > 0.999_994) { Some(k) => k.1 += a, None => l.push((d, a)) };
        for (f, s) in self.faces.iter().enumerate() { match s.sits { Sits::Plane { n, .. } => add(n, self.area[f]), Sits::Cylinder { axis, .. } | Sits::Cone { axis, .. } | Sits::Torus { axis, .. } => add(axis, self.area[f]), _ => {} } }
        let mut more = l.split_off(3);
        more.retain(|k| k.1 > 0.004 * self.whole);
        more.sort_by(|a, b| b.1.total_cmp(&a.1));
        more.truncate(8);
        l.into_iter().chain(more).map(|k| k.0).collect()
    }
    /// Which triangles are free when somebody comes from `d`; upright ones count, a tool or a mould slides along them.
    pub fn sees(&self, d: Vec3) -> Vec<bool> { (0..self.mid.len()).into_par_iter().map(|t| self.open(self.mid[t], self.out[t], d)).collect() }
    /// The same for one place with the way out there.
    pub fn open(&self, p: Vec3, n: Vec3, d: Vec3) -> bool {
        let k = n.dot(d);
        if k < -UPRIGHT { return false; }
        let d = if k < UPRIGHT { (d - n * k).normalized().unwrap_or(d) } else { d };
        self.clear(p + n * self.slack, d)
    }
    /// It lies in the corner where a round side touches another one: closer to it than anything can be measured, and wide open right beside it.
    pub fn pinched(&self, t: usize) -> bool {
        let (p, n) = (self.mid[t], self.out[t]);
        let p = p + n * 1e-4;
        let Some(g) = self.far(p, n).filter(|g| *g < 3.0 * self.slack) else { return false };
        let Some(x) = n.cross(if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }).normalized() else { return false };
        let y = n.cross(x);
        [x, -x, y, -y].iter().any(|d| self.far(p + *d * (4.0 * g.max(self.slack)), n).is_none_or(|h| h > 1.5 * g))
    }
    pub fn clear(&self, p: Vec3, d: Vec3) -> bool { self.rough.ray(Ray { o: p, d }, None).is_none() }
    pub fn far(&self, p: Vec3, d: Vec3) -> Option<f64> { self.rough.ray(Ray { o: p, d }, None).map(|h| h.t) }
    /// One more direction, if it is new. Says which it is.
    pub fn come(&mut self, d: Vec3) -> usize {
        if let Some(i) = self.ways.iter().position(|w| w.dot(d) > 0.99999) { return i; }
        let s = self.sees(d);
        self.ways.push(d);
        self.free.push(s);
        self.ways.len() - 1
    }

    /// The way out of the material on a face at the end of an edge.
    pub fn normal(&self, face: usize, p: Vec3) -> Option<Vec3> {
        match self.faces[face].sits {
            Sits::Plane { n, .. } => Some(n),
            Sits::Cylinder { o, axis, .. } => { let d = (p - o - axis * (p - o).dot(axis)).normalized()?; Some(if self.faces[face].hollow { -d } else { d }) }
            _ => self.corners.get(&(key(p), face as u32)).copied(),
        }
    }
    /// Places along an edge, never its ends if it has more than two.
    pub fn places(&self, edge: usize) -> Vec<Vec3> {
        let Some(l) = self.rough.edges.get(edge) else { return vec![] };
        match (&self.edges[edge].kind, &l.pts[..]) {
            (EdgeKind::Line { .. }, [a, .., b]) => [0.1, 0.5, 0.9].iter().map(|k| *a + (*b - *a) * *k).collect(),
            (_, p) if p.len() > 4 => [1, p.len() / 2, p.len() - 2].iter().map(|i| p[*i]).collect(),
            (_, p) => p.to_vec(),
        }
    }
    /// The faces a share of whose triangles is marked, each with the marked area.
    pub fn marked(&self, on: impl Fn(usize) -> bool) -> Vec<(usize, f64)> {
        let mut by = vec![0.0; self.faces.len()];
        for t in 0..self.mid.len() { if on(t) { by[self.face(t)] += self.size[t]; } }
        by.into_iter().enumerate().filter(|(f, a)| *a > 0.05 && *a > 0.02 * self.area[*f]).collect()
    }
    /// The line that most of the part turns around, if it is a part for a lathe: at least nine tenths of its skin.
    pub fn lathe(&self) -> Option<(Vec3, Vec3)> {
        let mut l: Vec<(Vec3, Vec3, f64)> = vec![];
        for (f, s) in self.faces.iter().enumerate() {
            let (o, a) = match s.sits { Sits::Cylinder { o, axis, .. } | Sits::Torus { o, axis, .. } => (o, axis), Sits::Cone { tip, axis, .. } => (tip, axis), _ => continue };
            match l.iter_mut().find(|k| along(k.1, a) && apart(o, k.0, k.1) < 1e-4) { Some(k) => k.2 += self.area[f], None => l.push((o, a, self.area[f])) }
        }
        let (o, a, _) = l.into_iter().max_by(|a, b| a.2.total_cmp(&b.2))?;
        let on: f64 = self.faces.iter().enumerate().filter(|(_, s)| turned(&s.sits, o, a)).map(|(f, _)| self.area[f]).sum();
        // a hole in a plate does not make it round: what turns has to be its outside
        let wide = |f: usize| self.rough.triangles_of(f as u32).flatten().map(|p| apart(p, o, a)).fold(0.0, f64::max);
        let all = (0..self.faces.len()).map(wide).fold(0.0, f64::max);
        let round = self.faces.iter().enumerate().filter(|(_, s)| !s.hollow && !matches!(s.sits, Sits::Plane { .. }) && turned(&s.sits, o, a)).map(|(f, _)| wide(f)).fold(0.0, f64::max);
        (on > 0.9 * self.whole && round > 0.7 * all).then_some((o, a))
    }
}

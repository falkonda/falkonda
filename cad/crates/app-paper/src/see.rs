//! What is seen of bodies from somewhere. Every line is as exact as the shape it comes from, what lies behind something is told apart,
//! and a section takes away what is nearer to the eye than it cuts.

use crate::cells::Cells;
use crate::known::{Line, Solid};
use crate::once::{Ink, Kind, Of, Raw, once};
use crate::outline::{FLAT, outlines};
use crate::slice::slice;
use crate::solid::{Bend, Sits};
use crate::space::{Look, Space};
use crate::tools::{root, spread, tidy};
use crate::trace::{Border, Rect, Trace, area};
use kern_math::{Aabb3, Vec2, Vec3};

/// How deep a section cuts, by the place along one direction of the view. Between the pieces nothing is taken away.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cut { pub along: Vec2, pub runs: Vec<Run> }
/// From one place to another everything nearer to the eye than `near` is gone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Run { pub from: f64, pub to: f64, pub near: f64 }

impl Cut {
    fn limit(&self, p: Vec2) -> f64 { let x = self.along.dot(p); self.runs.iter().find(|r| x >= r.from && x < r.to).map_or(f64::INFINITY, |r| r.near) }
}

pub(crate) struct Ask<'a> {
    pub look: Look,
    pub cut: Option<&'a Cut>,
    pub hidden: bool,
    /// Bodies, by their numbers, that are cut although they would stay whole, or the other way round.
    pub turned: &'a [u64],
    /// Pieces shorter than this take the look of their neighbours, in millimetres of the part.
    pub crumb: f64,
}

/// The cut through one body: the lines around it and around the holes in it. The material lies to their left.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    /// The body's place in the list.
    pub body: u32,
    pub loops: Vec<Vec<Trace>>,
    /// Only the part between two places along a direction belongs to it, where a section has steps.
    pub part: Option<(Vec2, f64, f64)>,
    /// What bodies that are left whole cover of it, each by itself: a thread is larger than the hole it is cut into.
    pub over: Vec<Vec<Vec<Trace>>>,
}

impl Patch {
    /// How much material is cut, in square millimetres.
    pub fn area(&self) -> f64 {
        let Some((d, from, to)) = self.part else { return self.loops.iter().map(|l| area(l)).sum() };
        // along the borders of the part nothing changes in the direction it runs, so they add nothing to this sum
        let side = d.perp();
        let one = |t: &Trace| -> f64 {
            let slope = |k: f64| { let p = t.at(k); -p.dot(side) * t.speed(k).dot(d) };
            match t {
                Trace::Line { a, b } => -0.5 * (a.dot(side) + b.dot(side)) * (*b - *a).dot(d),
                Trace::Run(l) => l.windows(2).map(|w| -0.5 * (w[0].dot(side) + w[1].dot(side)) * (w[1] - w[0]).dot(d)).sum(),
                _ => { let n = 128; (0..=n).map(|i| slope(i as f64 / n as f64) * if i == 0 || i == n { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 }).sum::<f64>() / (3 * n) as f64 }
            }
        };
        self.clipped(d, from, to).iter().map(one).sum()
    }
    fn clipped(&self, d: Vec2, from: f64, to: f64) -> Vec<Trace> { self.loops.iter().flatten().flat_map(|t| t.within(&[from, to].map(|at| Border::Straight { n: d, at }), |p| (from..to).contains(&p.dot(d)))).collect() }
    pub fn bounds(&self) -> Rect {
        match self.part { None => self.loops.iter().flatten().map(|t| t.bounds()).fold(Rect::EMPTY, |a, b| a.with(&b)), Some((d, a, b)) => self.clipped(d, a, b).iter().map(|t| t.bounds()).fold(Rect::EMPTY, |a, b| a.with(&b)) }
    }
}

/// A view: its lines and what is cut in it, in the millimetres of the part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flat { pub lines: Vec<Ink>, pub cuts: Vec<Patch>, pub bounds: Option<Rect>, /** What the section does with each body. Empty without one. */ pub stays: Vec<Stays> }
/// What a section does with a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stays { /** It is cut where the cut runs through it. */ Cut, /** The cut runs through it, but it is left whole. */ Whole, /** It would be left whole, and all of it lies behind the cut. */ Behind }

/// A line in space: one of a body, or one that only this view has.
enum Held<'a> { Known(&'a Space), New(Space) }
impl std::ops::Deref for Held<'_> { type Target = Space; fn deref(&self) -> &Space { match self { Held::Known(s) => s, Held::New(s) => s } } }

/// A piece of a line of which everything but what lies in front of it is known.
#[derive(Clone, Copy)]
struct Span { line: u32, a: f64, b: f64, kind: Kind, /** Its own faces leave it in sight. */ near: bool, /** Something may begin to hide behind it. */ edge: bool, body: u32, of: Of }

fn class(v: f64) -> i32 { if v > FLAT { 1 } else if v < -FLAT { -1 } else { 0 } }

/// What an edge looks like by itself: its pieces, and the places where one of its faces turns away from the eye.
fn edge(s: &Solid, e: &Line, l: &Look, size: f64) -> (Vec<(f64, f64, Kind, bool, bool)>, Vec<(u32, Vec3)>) {
    if e.bend == Bend::Seam { return (vec![], vec![]); }
    let sp = &e.space;
    let (mut cuts, mut marks) = (vec![0.0, 1.0], vec![]);
    sp.turning(l, &mut cuts);
    let two = !e.rim && e.faces[0] != e.faces[1];
    for k in 0..if two { 2 } else { 1 } {
        let no = e.faces[k];
        let Some(f) = s.faces.get(no as usize) else { continue };
        if f.sits.is_plane() { continue; }
        let at = |t: f64| e.normal(s, k, t, sp.at(t)).dot(l.to);
        let ts: Vec<f64> = match sp {
            Space::Line { .. } => match &e.out[k] { Some((n, _)) => (0..n.len()).map(|i| i as f64 / (n.len() - 1).max(1) as f64).collect(), None => vec![0.0, 1.0] },
            Space::Round { sweep, .. } => { let n = (sweep.abs() / 0.2).ceil().max(4.0) as usize; (0..=n).map(|i| i as f64 / n as f64).collect() }
            Space::Run { .. } => sp.steps(0.0, 1.0, 0.0),
        };
        let v: Vec<f64> = ts.iter().map(|t| at(*t)).collect();
        for i in [0, v.len() - 1] { if class(v[i]) == 0 { marks.push((no, sp.at(ts[i]))); } }
        // the last place where it clearly leaned to one side
        let mut last: Option<usize> = None;
        for i in 0..v.len() {
            if class(v[i]) == 0 { continue; }
            if let Some(j) = last {
                if (v[j] > 0.0) != (v[i] > 0.0) && i - j <= 2 { let t = root(ts[j], ts[i], at); cuts.push(t); marks.push((no, sp.at(t))); }
                else if i - j > 1 { for t in [ts[j + 1], ts[i - 1]] { cuts.push(t); marks.push((no, sp.at(t))); } }
            } else if i > 0 { cuts.push(ts[i - 1]); marks.push((no, sp.at(ts[i - 1]))); }
            last = Some(i);
        }
        if let Some(j) = last && j + 1 < v.len() { cuts.push(ts[j + 1]); marks.push((no, sp.at(ts[j + 1]))); }
        // where the face is edge-on all along the edge, what lies right beside it may still turn from one side to the other
        let beside = |t: f64| { let (p, d) = (sp.at(t), sp.speed(t)); (e.normal(s, k, t, p).cross(d) * e.side[k]).normalized().map_or(0.0, |into| e.deeper(s, k, t, p, into).dot(l.to)) };
        let mut old: Option<(f64, bool)> = None;
        for i in 1..v.len() {
            if class(v[i - 1]) != 0 || class(v[i]) != 0 { old = None; continue; }
            let t = 0.5 * (ts[i - 1] + ts[i]);
            let now = beside(t) > 0.0;
            if let Some((o, was)) = old && was != now { cuts.push(root(o, t, beside)); }
            old = Some((t, now));
        }
    }
    tidy(&mut cuts, 1e-12);
    // a smooth edge inside of one surface is as good as a seam
    let dull = e.bend == Bend::Smooth && two && match (s.faces.get(e.faces[0] as usize), s.faces.get(e.faces[1] as usize)) { (Some(a), Some(b)) => a.sits.same(&b.sits, 1e-6 * size), _ => false };
    let mut out: Vec<(f64, f64, Kind, bool, bool)> = vec![];
    for w in cuts.windows(2) {
        let t = w[0] + 0.47 * (w[1] - w[0]);
        let (kind, near, contour) = if e.rim || e.side[0] == 0.0 || (two && e.side[1] == 0.0) { (Kind::Visible, true, true) } else {
            let (p, d) = (sp.at(t), sp.speed(t));
            let n = [0, 1].map(|k| e.normal(s, k, t, p));
            let into = [0, 1].map(|k| (n[k].cross(d) * e.side[k]).normalized().unwrap_or(Vec3::ZERO));
            let lean = n.map(|n| n.dot(l.to));
            // a round face may be seen edge-on here and still turn to the eye right beside the edge
            let c = [0, 1].map(|k| match class(lean[k]) {
                0 if !s.faces.get(e.faces[k] as usize).is_some_and(|f| f.sits.is_plane()) => { let v = e.deeper(s, k, t, p, into[k]).dot(l.to); if v > 1e-11 { 1 } else if v < -1e-11 { -1 } else { 0 } }
                c => c,
            });
            let contour = (c[0] > 0) != (c[1] > 0);
            let fold = n[1].dot(into[0]);
            if e.bend == Bend::Smooth {
                let near = if class(lean[0]) != 0 && class(lean[1]) != 0 { lean[0] > 0.0 } else if contour { into[if c[0] > 0 { 0 } else { 1 }].dot(l.to) > 0.0 } else { c[0] > 0 };
                (if contour { Kind::Visible } else { Kind::Thin }, near, contour)
            } else if fold < 1e-9 { (Kind::Visible, c[0] > 0 || c[1] > 0, contour) } else { (Kind::Visible, c[0] >= 0 && c[1] >= 0 && c[0] + c[1] > 0, contour) }
        };
        if kind == Kind::Thin && (!near || dull) { continue; }
        match out.last_mut() { Some(o) if o.1 == w[0] && (o.2, o.3, o.4) == (kind, near, contour) => o.1 = w[1], _ => out.push((w[0], w[1], kind, near, contour)) }
    }
    (out, marks)
}

/// How deep a face lies behind a place of the view.
enum Deep {
    /// Seen edge-on: it hides nothing.
    Edge,
    Flat { c: f64, x: f64, y: f64, steep: f64 },
    Round,
    /// Only the triangles know.
    Rough,
}
/// What the view knows about a face.
struct Shade<'a> { deep: Deep, sits: &'a Sits, tol: f64, /** The section takes away what is in front of it. */ cut: bool }

impl Shade<'_> {
    /// The exact depth near to what the triangle says, and how much the face leans to the eye there.
    fn at(&self, l: &Look, q: Vec2, w: f64) -> Option<(f64, f64)> {
        let two = |a: f64, b: f64, c: f64| {
            if a.abs() < 1e-14 { return (b != 0.0).then(|| -0.5 * c / b); }
            let d = b * b - a * c;
            if d < 0.0 { return None; }
            let (x, y) = ((-b - d.sqrt()) / a, (-b + d.sqrt()) / a);
            Some(if (x - w).abs() < (y - w).abs() { x } else { y })
        };
        let from = l.right * q.x + l.up * q.y;
        let x = match *self.sits {
            Sits::Cylinder { o, axis, r } => { let m = from - o; let (m, d) = (m - axis * m.dot(axis), l.to - axis * l.to.dot(axis)); two(d.norm2(), m.dot(d), m.norm2() - r * r)? }
            Sits::Sphere { o, r } => { let m = from - o; two(1.0, m.dot(l.to), m.norm2() - r * r)? }
            Sits::Cone { tip, axis, half } => { let m = from - tip; let (a, b, c) = (l.to.dot(axis), m.dot(axis), half.cos().powi(2)); two(a * a - c, b * a - c * m.dot(l.to), b * b - c * m.norm2())? }
            Sits::Torus { .. } => {
                let mut x = w;
                for _ in 0..8 {
                    let p = from + l.to * x;
                    let (f, g) = (self.sits.off(p), self.sits.away(p).dot(l.to));
                    if f.abs() < 1e-12 { break; }
                    if g.abs() < 1e-5 { return None; }
                    x -= f / g;
                }
                if !x.is_finite() { return None; }
                x
            }
            Sits::Plane { .. } | Sits::Other => w,
        };
        Some((x, self.sits.away(from + l.to * x).dot(l.to).abs()))
    }
}

/// A triangle as it is seen.
struct Veil {
    p: [Vec2; 3],
    /// The nearest it gets to the eye.
    top: f64,
    /// Its depth at the first corner and how that changes.
    w: f64, gx: f64, gy: f64, steep: f64,
    face: u32,
    /// Round borders, by the body's list.
    body: u32,
    rim: [u32; 3],
}

struct Scene<'a> { all: &'a [Solid], l: Look, cut: Option<&'a Cut>, eps: f64, shades: Vec<Shade<'a>>, veils: Vec<Veil>, cells: Cells }

impl Scene<'_> {
    /// Whether something lies between a point and the eye.
    fn hides(&self, q: Vec2, w: f64) -> bool {
        let limit = self.cut.map_or(f64::INFINITY, |c| c.limit(q)) + self.eps;
        let e = self.eps * 1e-3;
        self.cells.at(q).iter().any(|i| {
            let v = &self.veils[*i as usize];
            if v.top < w { return false; }
            let [a, b, c] = v.p;
            let side = |a: Vec2, b: Vec2| { let d = b - a; (d.cross(q - a), d) };
            let s = [side(a, b), side(b, c), side(c, a)];
            let out = s.map(|(x, d)| x < 0.0 && x < -e * d.norm());
            let rough = v.rim != [crate::known::NONE; 3];
            if out != [false; 3] && !rough { return false; }
            if rough {
                // between a chord and its circle: the triangle says one thing and the real border the other
                let p = self.l.space(q, v.w + v.gx * (q.x - a.x) + v.gy * (q.y - a.y));
                let mut held = true;
                for k in 0..3 {
                    let Some(r) = self.all[v.body as usize].rims.get(v.rim[k] as usize) else { if out[k] { return false; } continue };
                    let within = p.dist(r.o) < r.r;
                    if out[k] { if !(r.inside && within) { return false; } } else if !r.inside && within { held = false; }
                }
                if !held { return false; }
            }
            let f = &self.shades[v.face as usize];
            let (x, steep) = match f.deep {
                Deep::Edge => return false,
                Deep::Flat { c, x, y, steep } => (c + x * q.x + y * q.y, steep),
                Deep::Rough => (v.w + v.gx * (q.x - a.x) + v.gy * (q.y - a.y), v.steep),
                Deep::Round => match f.at(&self.l, q, v.w + v.gx * (q.x - a.x) + v.gy * (q.y - a.y)) { Some(x) => x, None => return false },
            };
            (x - w) * steep > f.tol && !(f.cut && x > limit)
        })
    }
}

pub(crate) fn see(all: &[Solid], ask: &Ask) -> Flat {
    let l = ask.look;
    let bounds = all.iter().fold(Aabb3::EMPTY, |b, s| b.union(s.bounds));
    if bounds.is_empty() || !l.sound() { return Flat::default(); }
    let size = bounds.size().norm().max(1e-6);
    let (eps, tiny, fine) = ((1e-7 * size).max(2e-7), (1e-7 * size).max(1e-9), 1e-4 * size);

    // what every edge and every round face shows by itself
    let jobs: Vec<(u32, u32)> = all.iter().enumerate().flat_map(|(b, s)| (0..s.edges.len() as u32).map(move |e| (b as u32, e))).collect();
    let made = spread(jobs.len(), 128, |i| { let (b, e) = jobs[i]; let s = &all[b as usize]; edge(s, &s.edges[e as usize], &l, size) });
    let first: Vec<u32> = all.iter().scan(0, |n, s| { let k = *n; *n += s.faces.len() as u32; Some(k) }).collect();
    let mut marks: Vec<Vec<Vec3>> = vec![vec![]; all.iter().map(|s| s.faces.len()).sum()];
    let (mut lines, mut spans): (Vec<Held>, Vec<Span>) = (vec![], vec![]);
    for ((b, e), (pieces, m)) in jobs.iter().zip(made) {
        for (f, p) in m { marks[(first[*b as usize] + f) as usize].push(p); }
        if pieces.is_empty() { continue; }
        let line = lines.len() as u32;
        lines.push(Held::Known(&all[*b as usize].edges[*e as usize].space));
        spans.extend(pieces.into_iter().map(|(a, b2, kind, near, edge)| Span { line, a, b: b2, kind, near, edge, body: *b, of: Of::Edge { body: *b, edge: *e } }));
    }
    let round: Vec<(u32, u32)> = all.iter().enumerate().flat_map(|(b, s)| s.faces.iter().enumerate().filter(|(_, f)| !f.sits.is_plane() && !f.tris.is_empty()).map(move |(f, _)| (b as u32, f as u32))).collect();
    let made = spread(round.len(), 16, |i| { let (b, f) = round[i]; outlines(&all[b as usize], f as usize, &marks[(first[b as usize] + f) as usize], &l, 0.2 * fine) });
    let new = |space: Space, kind: Kind, near: bool, body: u32, of: Of, lines: &mut Vec<Held>, spans: &mut Vec<Span>| {
        let mut cuts = vec![0.0, 1.0];
        space.turning(&l, &mut cuts);
        tidy(&mut cuts, 1e-12);
        let line = lines.len() as u32;
        lines.push(Held::New(space));
        spans.extend(cuts.windows(2).map(|w| Span { line, a: w[0], b: w[1], kind, near, edge: true, body, of }));
    };
    for ((b, f), made) in round.iter().zip(made) { for (space, near) in made { new(space, Kind::Visible, near, *b, Of::Outline { body: *b, face: *f }, &mut lines, &mut spans); } }

    // a shaft or a screw that the cut runs through stays whole, one that lies all of it in front goes like everything else there
    let stays: Vec<Stays> = all.iter().map(|s| {
        let whole = if ask.turned.contains(&s.id) { !s.stays(&l) } else { s.stays(&l) };
        let near = ask.cut.map_or(f64::INFINITY, |c| c.limit(l.at(s.bounds.center())));
        let (lo, hi) = s.at.iter().map(|p| l.near(*p)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, x| (a.0.min(x), a.1.max(x)));
        if !whole || lo >= near - eps { Stays::Cut } else if hi > near + eps { Stays::Whole } else { Stays::Behind }
    }).collect();
    let stay: Vec<bool> = stays.iter().map(|s| *s != Stays::Cut).collect();
    // a section takes away what is in front of it and adds the line in which it cuts
    let mut cuts = vec![];
    if let Some(cut) = ask.cut {
        let along = l.right * cut.along.x + l.up * cut.along.y;
        let borders = |sp: &Space, out: &mut Vec<f64>| for r in &cut.runs { for x in [r.from, r.to] { if x.is_finite() { sp.crossings(along, x, out); } } };
        let old = std::mem::take(&mut spans);
        let kept = spread(old.len(), 256, |i| {
            let s = old[i];
            if stay[s.body as usize] { return vec![s]; }
            let sp = &lines[s.line as usize];
            let mut t = vec![];
            borders(sp, &mut t);
            for r in &cut.runs { if r.near.is_finite() { sp.crossings(l.to, r.near, &mut t); } }
            t.retain(|t| *t > s.a && *t < s.b);
            t.extend([s.a, s.b]);
            tidy(&mut t, 1e-12);
            let mut v: Vec<Span> = vec![];
            for w in t.windows(2) {
                let p = sp.at(w[0] + 0.47 * (w[1] - w[0]));
                if l.near(p) > cut.limit(l.at(p)) + eps { continue; }
                match v.last_mut() { Some(o) if o.b == w[0] => o.b = w[1], _ => v.push(Span { a: w[0], b: w[1], ..s }) }
            }
            v
        });
        spans = kept.into_iter().flatten().collect();
        let jobs: Vec<(usize, usize)> = (0..all.len()).filter(|b| !stay[*b]).flat_map(|b| (0..cut.runs.len()).map(move |r| (b, r))).filter(|(_, r)| cut.runs[*r].near.is_finite()).collect();
        let made = spread(jobs.len(), 1, |i| slice(&all[jobs[i].0], &l, cut.runs[jobs[i].1].near, eps, 0.2 * fine));
        let over: Vec<Vec<Vec<Vec<Trace>>>> = cut.runs.iter().map(|r| all.iter().zip(&stays).filter(|(_, k)| **k == Stays::Whole && r.near.is_finite()).filter_map(|(s, _)| {
            // where it is widest in front of the cut
            let at = slice(s, &l, r.near.max(l.near(s.bounds.center())), eps, 0.2 * fine);
            let l: Vec<Vec<Trace>> = at.into_iter().map(|p| p.pieces.iter().filter_map(|(s, _)| s.seen(&l, 0.0, 1.0, tiny)).collect()).collect();
            (!l.is_empty()).then_some(l)
        }).collect()).collect();
        for ((b, r), loops) in jobs.into_iter().zip(made) {
            let run = cut.runs[r];
            let part = (run.from.is_finite() || run.to.is_finite()).then_some((cut.along, run.from, run.to));
            let mut patch = Patch { body: b as u32, loops: vec![], part, over: over[r].clone() };
            for lp in loops {
                let closed = lp.closed;
                let traces: Vec<Trace> = lp.pieces.iter().filter_map(|(s, _)| s.seen(&l, 0.0, 1.0, tiny)).collect();
                for (space, face) in lp.pieces {
                    let from = spans.len();
                    let mut t = vec![0.0, 1.0];
                    borders(&space, &mut t);
                    tidy(&mut t, 1e-12);
                    let of = Of::Cut { body: b as u32, face };
                    let inside: Vec<(f64, f64)> = t.windows(2).map(|w| (w[0], w[1])).filter(|w| part.is_none_or(|_| { let x = cut.along.dot(l.at(space.at(0.5 * (w.0 + w.1)))); x >= run.from && x < run.to })).collect();
                    if inside.is_empty() { continue; }
                    new(space, Kind::Visible, true, b as u32, of, &mut lines, &mut spans);
                    let (line, one) = (spans[from].line, spans[from]);
                    if inside != [(0.0, 1.0)] { spans.truncate(from); spans.extend(inside.into_iter().map(|(a, b)| Span { line, a, b, ..one })); }
                }
                if closed && !traces.is_empty() { patch.loops.push(traces); }
            }
            if !patch.loops.is_empty() && patch.part.is_none_or(|_| patch.area().abs() > 0.0) { cuts.push(patch); }
        }
    }

    // everything that can hide something
    let mut shades = Vec::with_capacity(marks.len());
    for (b, s) in all.iter().enumerate() {
        for f in &s.faces {
            let deep = match f.sits {
                Sits::Plane { o, n } => { let k = n.dot(l.to); if k.abs() <= FLAT { Deep::Edge } else { Deep::Flat { c: n.dot(o) / k, x: -n.dot(l.right) / k, y: -n.dot(l.up) / k, steep: k.abs() } } }
                Sits::Cylinder { axis, .. } if axis.cross(l.to).norm() <= FLAT => Deep::Edge,
                Sits::Other => Deep::Rough,
                _ => Deep::Round,
            };
            shades.push(Shade { tol: if matches!(deep, Deep::Rough) { eps + 2.0 * f.sag } else { eps }, deep, sits: &f.sits, cut: ask.cut.is_some() && !stay[b] });
        }
    }
    let top = ask.cut.map_or(f64::INFINITY, |c| c.runs.iter().map(|r| r.near).fold(f64::NEG_INFINITY, f64::max));
    let top = if ask.cut.is_some_and(|c| c.runs.iter().any(|r| r.from.is_finite() || r.to.is_finite())) { f64::INFINITY } else { top };
    let mut veils: Vec<Veil> = vec![];
    for (b, s) in all.iter().enumerate() {
        let (both, gone) = (s.open || (ask.cut.is_some() && !stay[b]), !stay[b] && top.is_finite());
        let q: Vec<(Vec2, f64)> = spread(s.at.len(), 8192, |i| (l.at(s.at[i]), l.near(s.at[i])));
        let bite = 1024;
        let made = spread(s.tri.len().div_ceil(bite), 2, |k| {
            let mut v = Vec::with_capacity(bite);
            for t in &s.tri[k * bite..((k + 1) * bite).min(s.tri.len())] {
                let face = first[b] + t.face;
                if matches!(shades[face as usize].deep, Deep::Edge) { continue; }
                let [x, y, z] = t.p.map(|i| q[i as usize]);
                let (d, e) = (y.0 - x.0, z.0 - x.0);
                let turn = d.cross(e);
                // seen from behind it hides no more than its front does
                if (turn < 0.0 && !both) || (gone && x.1.min(y.1).min(z.1) > top + eps) { continue; }
                if turn.abs() <= 1e-14 * (d.norm2() + e.norm2()) { continue; }
                let (dw, ew) = (y.1 - x.1, z.1 - x.1);
                let (gx, gy) = ((dw * e.y - ew * d.y) / turn, (ew * d.x - dw * e.x) / turn);
                let steep = 1.0 / (1.0 + gx * gx + gy * gy).sqrt();
                let sag = s.faces[t.face as usize].sag;
                let (p, rim) = if turn > 0.0 { ([x.0, y.0, z.0], t.rim) } else { ([x.0, z.0, y.0], [t.rim[2], t.rim[1], t.rim[0]]) };
                v.push(Veil { p, top: x.1.max(y.1).max(z.1) + 8.0 * sag + (8.0 * sag / steep).min(d.norm() + e.norm()), w: x.1, gx, gy, steep, face, body: b as u32, rim });
            }
            v
        });
        for m in made { veils.extend(m); }
    }
    let flat = Rect::of((0..8).map(|k| l.at(Vec3::new(if k & 1 == 0 { bounds.min.x } else { bounds.max.x }, if k & 2 == 0 { bounds.min.y } else { bounds.max.y }, if k & 4 == 0 { bounds.min.z } else { bounds.max.z })))).grown(10.0 * eps);
    let mut cells = Cells::new(&flat, veils.len() / 2);
    cells.put(veils.len(), |c, i, f| {
        let v = &veils[i];
        // a disc reaches past the straight sides of its triangles
        let more = v.rim.iter().enumerate().filter_map(|(k, r)| all[v.body as usize].rims.get(*r as usize).filter(|r| r.inside).map(|r| { let h = 0.5 * v.p[k].dist(v.p[(k + 1) % 3]) / v.steep; h * h / r.r })).fold(eps, f64::max);
        c.fill(&v.p, more, f);
    });
    let scene = Scene { all, l, cut: ask.cut, eps, shades, veils, cells };

    // where one line passes behind another it may begin to hide
    struct Seg { a: Vec2, b: Vec2, wa: f64, wb: f64, ta: f64, tb: f64, span: u32 }
    let chop = |i: usize| -> Vec<Seg> {
        let s = &spans[i];
        let sp = &lines[s.line as usize];
        let t = sp.steps(s.a, s.b, fine);
        let p: Vec<(Vec2, f64)> = t.iter().map(|t| { let p = sp.at(*t); (l.at(p), l.near(p)) }).collect();
        (1..t.len()).map(|k| Seg { a: p[k - 1].0, b: p[k].0, wa: p[k - 1].1, wb: p[k].1, ta: t[k - 1], tb: t[k], span: i as u32 }).collect()
    };
    let borders: Vec<Seg> = spread(spans.len(), 256, |i| if spans[i].edge { chop(i) } else { vec![] }).into_iter().flatten().collect();
    let mut net = Cells::new(&flat, borders.len() * 2);
    net.put(borders.len(), |c, i, f| c.walk(borders[i].a, borders[i].b, eps, f));
    // bodies that run into each other hide in places no line tells of
    let mixed: Vec<bool> = (0..all.len()).map(|i| (0..all.len()).any(|j| i != j && all[i].bounds.inflate(-10.0 * eps).intersects(&all[j].bounds.inflate(-10.0 * eps)))).collect();

    let states = spread(spans.len(), 64, |i| {
        let s = &spans[i];
        if !s.near { return if ask.hidden && s.kind == Kind::Visible { vec![(s.a, s.b, false)] } else { vec![] }; }
        let sp: &Space = &lines[s.line as usize];
        let mut cuts = vec![s.a, s.b];
        for g in chop(i) {
            let r = g.b - g.a;
            let len = r.norm();
            if len <= 0.0 { continue; }
            net.walk(g.a, g.b, 0.0, |c| for j in net.of(c) {
                let k = &borders[*j as usize];
                if k.span == i as u32 || (spans[k.span as usize].line == s.line && !matches!(sp, Space::Run { .. })) { continue; }
                let e = k.b - k.a;
                let (den, far) = (r.cross(e), e.norm());
                if den.abs() <= 1e-9 * len * far { continue; }
                let (t, u) = ((k.a - g.a).cross(e) / den, (k.a - g.a).cross(r) / den);
                let (dt, du) = (eps / len, eps / far);
                if t < -dt || t > 1.0 + dt || u < -du || u > 1.0 + du { continue; }
                if k.wa + (k.wb - k.wa) * u < g.wa + (g.wb - g.wa) * t - 3.0 * fine { continue; }
                let (mut x, mut y) = (g.ta + (g.tb - g.ta) * t.clamp(0.0, 1.0), k.ta + (k.tb - k.ta) * u.clamp(0.0, 1.0));
                let other: &Space = &lines[spans[k.span as usize].line as usize];
                if !(matches!(sp, Space::Line { .. }) && matches!(other, Space::Line { .. })) {
                    // from the chords to the lines themselves
                    let (x0, p0) = (x, l.at(sp.at(x)));
                    for _ in 0..6 {
                        let (p, q) = (l.at(sp.at(x)), l.at(other.at(y)));
                        let (v, w) = (l.at(sp.speed(x)), l.at(other.speed(y)));
                        let det = v.cross(w);
                        if det.abs() <= 1e-9 * v.norm() * w.norm() { break; }
                        let d = q - p;
                        x += d.cross(w) / det;
                        y = (y + d.cross(v) / det).clamp(0.0, 1.0);
                        if !(s.a..=s.b).contains(&x) { x = x.clamp(s.a, s.b); }
                        if d.norm() < 1e-3 * tiny { break; }
                    }
                    if !x.is_finite() || l.at(sp.at(x)).dist(p0) > 20.0 * fine { x = x0; }
                }
                if x > s.a && x < s.b { cuts.push(x); }
            });
        }
        tidy(&mut cuts, 1e-11);
        let open = |t: f64| { let p = sp.at(t); !scene.hides(l.at(p), l.near(p)) };
        let many = if mixed[s.body as usize] { 7 } else { 2 };
        let mut out: Vec<(f64, f64, Option<bool>)> = vec![];
        for w in cuts.windows(2) {
            let d = w[1] - w[0];
            if l.at(sp.at(w[0])).dist(l.at(sp.at(w[0] + 0.5 * d))) + l.at(sp.at(w[0] + 0.5 * d)).dist(l.at(sp.at(w[1]))) <= 2.0 * tiny { out.push((w[0], w[1], None)); continue; }
            // odd places, so that a corner that only touches the middle of a line is not taken for a cover
            let at: Vec<f64> = if many == 2 { vec![w[0] + 0.387 * d, w[0] + 0.731 * d] } else { (0..many).map(|k| w[0] + d * (k as f64 + 0.387) / many as f64).collect() };
            let mut free: Vec<bool> = at.iter().map(|t| open(*t)).collect();
            if free.iter().any(|f| *f != free[0]) {
                for k in 0..at.len() { if !free[k] && open(at[k] - 2e-3 * d) && open(at[k] + 2e-3 * d) { free[k] = true; } }
            }
            let mut from = w[0];
            for k in 1..at.len() {
                if free[k] == free[k - 1] { continue; }
                let (mut a, mut b) = (at[k - 1], at[k]);
                for _ in 0..44 { let m = 0.5 * (a + b); if open(m) == free[k - 1] { a = m } else { b = m } }
                out.push((from, a, Some(free[k - 1])));
                from = a;
            }
            out.push((from, w[1], Some(free[free.len() - 1])));
        }
        settle(out, sp, &l, ask.crumb.max(4.0 * tiny))
    });

    let raw: Vec<Raw> = states.iter().zip(&spans).flat_map(|(v, s)| {
        let (l, sp) = (&l, &lines[s.line as usize]);
        v.iter().filter_map(move |(a, b, free)| {
            let kind = match (free, s.kind) { (true, k) => k, (false, Kind::Visible) if ask.hidden => Kind::Hidden, _ => return None };
            Some(Raw { kind, trace: sp.seen(l, *a, *b, tiny)?, of: s.of })
        })
    }).collect();
    let rough = if raw.iter().any(|r| matches!(r.trace, Trace::Run(_))) { all.iter().flat_map(|s| s.faces.iter().map(|f| if f.sits.known() { 0.0 } else { f.sag })).fold(0.0, f64::max).clamp(0.5 * fine, 10.0 * fine) } else { fine };
    let lines = once(raw, l.at(bounds.center()), (1e-6 * size).max(1e-7), rough, ask.crumb);
    let bounds = lines.iter().map(|i| i.trace.bounds()).fold(Rect::EMPTY, |a, b| a.with(&b));
    Flat { lines, cuts, bounds: (!bounds.is_empty()).then_some(bounds), stays: if ask.cut.is_some() { stays } else { vec![] } }
}

/// Joins neighbours that look the same. Crumbs, and pieces too short to be judged, take the look of what is beside them.
fn settle(list: Vec<(f64, f64, Option<bool>)>, sp: &Space, l: &Look, crumb: f64) -> Vec<(f64, f64, bool)> {
    let len = |a: f64, b: f64| { let m = 0.5 * (a + b); l.at(sp.at(a)).dist(l.at(sp.at(m))) + l.at(sp.at(m)).dist(l.at(sp.at(b))) };
    let mut v: Vec<(f64, f64, bool)> = vec![];
    let mut lost: Option<f64> = None;
    for (a, b, f) in list {
        match (f, v.last_mut()) {
            (None, Some(o)) => o.1 = b,
            (None, None) => lost = lost.or(Some(a)),
            (Some(f), Some(o)) if o.2 == f => o.1 = b,
            (Some(f), _) => v.push((lost.take().unwrap_or(a), b, f)),
        }
    }
    loop {
        if v.len() < 2 { return v; }
        let Some((i, _)) = v.iter().enumerate().map(|(i, p)| (i, len(p.0, p.1))).filter(|p| p.1 < crumb).min_by(|a, b| a.1.total_cmp(&b.1)) else { return v };
        let p = v.remove(i);
        if i == 0 { v[0].0 = p.0; } else { v[i - 1].1 = p.1; if i < v.len() && v[i].2 == v[i - 1].2 { v[i - 1].1 = v[i].1; v.remove(i); } }
    }
}

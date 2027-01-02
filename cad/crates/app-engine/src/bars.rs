//! Bars along lines: which lines become one bar, how its profile stands, and where its ends are cut so that it fits to the others.
//! All of this is worked out with numbers, before there is anything solid. The cut list reads the same numbers.
use ecad_say::{Said, say};
use crate::run::curve::{backwards, length, round};
use crate::shape::{Shape, extent};
use app_doc::frames::{Joint, Meet, mixed};
use app_sketch::{Piece, Point2};
use kern_math::{Frame, Vec2, Vec3};
use kern_script::kernel::{Path, Seg3};
use std::collections::BTreeSet;
use std::f64::consts::TAU;
use std::sync::Arc;

/// Places closer than this are the same.
const SAME: f64 = 1e-3;
/// Two lines that turn less than this at a point go straight on: a twentieth of a degree.
const ON: f64 = 0.999_999_6;

/// What a profile looks like after it was turned about its middle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Even { /** Any way round. */ All, /** By a quarter turn. */ Square, /** By half a turn, and in a mirror. */ Both, /** In a mirror along its diagonal. */ Slant, No }

/// A profile, standing as it does on its bar: the line of the bar goes through zero.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    /// `Square tube 40 × 40 × 3`.
    pub name: String,
    /// Of which family it is, and its size. Both are empty for a profile of somebody's own.
    pub of: String,
    pub size: String,
    pub material: Option<&'static str>,
    pub shape: Shape,
    /// A line around all of it, and the box around that.
    pub hull: Vec<Point2>,
    pub lo: Point2,
    pub hi: Point2,
    /// Round outside: how thick.
    pub round: Option<f64>,
    pub even: Even,
    /// How far it was turned, in radians, and where its middle came to lie.
    pub turn: f64,
    pub core: Point2,
}
impl Section {
    pub fn new(name: String, of: &str, size: &str, material: Option<&'static str>, shape: Shape, even: Even) -> Self {
        let round = if let [(_, Piece::Arc { r, full: true, .. })] = shape.outer[..] { Some(2.0 * r) } else { None };
        let (lo, hi) = extent(std::slice::from_ref(&shape));
        let hull = around(&shape);
        Self { name, of: of.into(), size: size.into(), material, shape, hull, lo, hi, round, even, turn: 0.0, core: lo.lerp(hi, 0.5) }
    }
    /// Another shape that is drawn about the middle of this profile, as it stands here.
    pub fn along(&self, s: &Shape) -> Shape { let (k, c) = self.turn.sin_cos(); s.moved(1.0, |p| self.core + Vec2::new(p.x * c - p.y * k, p.x * k + p.y * c)) }
    pub fn mid(&self) -> Point2 { self.lo.lerp(self.hi, 0.5) }
    /// How far it reaches from its middle.
    pub fn reach(&self) -> f64 { self.hull.iter().map(|p| p.norm()).fold(0.0, f64::max) }
    /// Turned about its middle, and moved so that this place of its box lies at zero: 0 for the side below, 1 for the middle, 2 for the one above.
    pub fn placed(&self, turn: f64, col: u32, row: u32) -> Self {
        let m = self.mid();
        let (s, c) = turn.sin_cos();
        let turned = if turn == 0.0 { self.shape.clone() } else { self.shape.moved(1.0, |p| { let d = p - m; m + Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c) }) };
        let (lo, hi) = extent(std::slice::from_ref(&turned));
        let at = |k: u32, lo: f64, hi: f64| match k { 0 => lo, 1 => 0.5 * (lo + hi), _ => hi };
        let by = Vec2::new(at(col, lo.x, hi.x), at(row, lo.y, hi.y));
        let shape = turned.moved(1.0, |p| p - by);
        Self { turn: self.turn + turn, core: m - by, ..Self::new(self.name.clone(), &self.of, &self.size, self.material, shape, self.even) }
    }
    /// How far its outline reaches in a direction, which need not be of length one.
    pub fn far(&self, g: Vec2) -> f64 {
        let n = g.norm();
        self.shape.outer.iter().map(|(_, p)| {
            let ends = p.start().dot(g).max(p.end().dot(g));
            match *p {
                Piece::Arc { c, r, .. } if n > 0.0 => { let q = c + g * (r / n); if p.distance(q) < 1e-7 * r.max(1.0) { ends.max(q.dot(g)) } else { ends } }
                Piece::Free(_) => (0..=64).map(|i| p.at(i as f64 / 64.0).0.dot(g)).fold(ends, f64::max),
                _ => ends,
            }
        }).fold(f64::NEG_INFINITY, f64::max)
    }
}
/// The smallest line without dents around a shape, to the left.
fn around(s: &Shape) -> Vec<Point2> {
    let mut p: Vec<Point2> = vec![];
    for (_, q) in &s.outer { let n = if q.is_line() { 1 } else if matches!(q, Piece::Arc { full: true, .. }) { 32 } else { 8 }; for i in 0..n { p.push(q.at(i as f64 / n as f64).0); } }
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup_by(|a, b| a.dist(*b) < 1e-9);
    if p.len() < 3 { return p; }
    let half = |it: &mut dyn Iterator<Item = Point2>| {
        let mut h: Vec<Point2> = vec![];
        for q in it { while h.len() > 1 && (h[h.len() - 1] - h[h.len() - 2]).cross(q - h[h.len() - 1]) <= 1e-9 { h.pop(); } h.push(q); }
        h.pop();
        h
    };
    let mut h = half(&mut p.iter().copied());
    h.extend(half(&mut p.iter().rev().copied()));
    h
}

/// Something that cuts the end of a bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trim {
    /// The plane through `o`; `k` leads into what stays.
    Flat { o: Vec3, k: Vec3 },
    /// The outside of a round bar.
    Round { o: Vec3, axis: Vec3, r: f64 },
}
/// Where a bar ends: the place on its line, the way into the bar, and where the two directions of its profile lead here.
#[derive(Clone, Debug, PartialEq)]
pub struct End { pub at: Vec3, pub into: Vec3, pub x: Vec3, pub y: Vec3, pub trims: Vec<Trim>, /** Nothing is there. */ pub free: bool }
impl End {
    fn on(&self, p: Point2) -> Vec3 { self.at + self.x * p.x + self.y * p.y }
    /// How far into the bar its line through `p` begins.
    pub fn begins(&self, p: Point2) -> f64 { self.trims.iter().map(|t| self.cut(t, p)).fold(f64::NEG_INFINITY, f64::max).max(if self.trims.is_empty() { 0.0 } else { f64::NEG_INFINITY }) }
    /// The same for one cut.
    pub fn cut(&self, t: &Trim, p: Point2) -> f64 {
        let q = self.on(p);
        match *t {
            Trim::Flat { o, k } => (o - q).dot(k) / self.into.dot(k),
            // out of the round bar for the last time, or beside it, then as far as its middle
            Trim::Round { o, axis, r } => {
                let across = |v: Vec3| v - axis * v.dot(axis);
                let (d, w) = (across(self.into), across(q - o));
                let (a, b, c) = (d.norm2(), d.dot(w), w.norm2() - r * r);
                let root = b * b - a * c;
                (-b + root.max(0.0).sqrt()) / a
            }
        }
    }
    /// The cuts that take something away which no other one takes.
    pub fn flats(&self, s: &Section) -> Vec<(Vec3, Vec3)> {
        let all: Vec<(Vec3, Vec3)> = self.trims.iter().filter_map(|t| if let Trim::Flat { o, k } = t { Some((*o, *k)) } else { None }).collect();
        // how far in each begins in the middle, and how that changes over the profile. Its round corners count as they are
        let at: Vec<(f64, Vec2)> = all.iter().map(|(o, k)| { let c = k.dot(self.into); ((*o - self.at).dot(*k) / c, Vec2::new(-k.dot(self.x) / c, -k.dot(self.y) / c)) }).collect();
        let under = |i: usize, j: usize| at[i].0 - at[j].0 + s.far(at[i].1 - at[j].1) <= 1e-6;
        (0..all.len()).filter(|i| !(0..all.len()).any(|j| j != *i && under(*i, j) && (!under(j, *i) || j < *i))).map(|i| all[i]).collect()
    }
    pub fn rounds(&self) -> impl Iterator<Item = (Vec3, Vec3, f64)> { self.trims.iter().filter_map(|t| if let Trim::Round { o, axis, r } = t { Some((*o, *axis, *r)) } else { None }) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub key: u32,
    pub section: Arc<Section>,
    pub path: Path,
    /// At the beginning, along the bar.
    pub frame: Frame,
    pub len: f64,
    /// `None` for a ring.
    pub ends: Option<[End; 2]>,
    /// One of its corners could not be solved, so its length is not certain.
    pub doubt: bool,
}
impl Bar {
    pub fn is_straight(&self) -> bool { matches!(self.path.segs[..], [Seg3::Line { .. }]) }
    /// Where a place of its line is, seen from its beginning.
    fn dir(&self) -> Vec3 { self.frame.z() }
}

/// A line that gets a bar.
#[derive(Clone, Debug)]
pub struct Leg { pub key: u32, pub path: Path, pub section: Arc<Section>, pub turn: f64 }

pub struct Wish<'a> { pub spot: u32, pub meet: &'a Meet, pub gap: f64, pub cope: bool, pub whole: bool, pub joints: &'a [Joint], /** The bars of frames that came before. */ pub there: &'a [&'a Bar] }

/// Something to tell, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Note { pub why: Said, pub at: Vec3, /** Bars whose length is not certain because of it. */ pub doubt: Vec<u32> }
impl Note { pub fn new(why: Said, at: Vec3) -> Self { Self { why, at, doubt: vec![] } } }
/// A place where bars meet: the bars, the ones that run through there, and how they are joined. For each bar the end that is here, by the line it was made from.
#[derive(Clone, Debug, PartialEq)]
pub struct Corner { pub at: Vec3, pub ends: Vec<(u32, bool)>, pub bars: Vec<u32>, pub past: Vec<u32>, pub how: Meet, pub first: u32 }

struct Line { key: u32, kin: Vec<u32>, names: [(u32, bool); 2], path: Path, section: Arc<Section>, turn: f64, closed: bool }
impl Line {
    fn end(&self, side: usize) -> (Vec3, Vec3) { let (p, d) = crate::run::path_end(&self.path, side == 1); (p, if side == 1 { -d } else { d }) }
    fn straight(&self) -> Option<(Vec3, Vec3)> { if let [Seg3::Line { a, b }] = self.path.segs[..] { Some((a, b)) } else { None } }
    fn turn_round(&mut self) { if let Some(p) = backwards(&self.path) { self.path = p; self.names.swap(0, 1); } }
}
struct Node { at: Vec3, ends: Vec<(usize, usize)> }

fn nodes(lines: &[Line]) -> Vec<Node> {
    let mut out: Vec<Node> = vec![];
    for (i, l) in lines.iter().enumerate() {
        if l.closed { continue; }
        for side in 0..2 {
            let p = l.end(side).0;
            match out.iter_mut().find(|n| n.at.dist(p) < SAME) { Some(n) => n.ends.push((i, side)), None => out.push(Node { at: p, ends: vec![(i, side)] }) }
        }
    }
    out
}
fn joint<'a>(all: &'a [Joint], names: &[(u32, bool)]) -> Option<&'a Joint> { all.iter().find(|j| names.contains(&(j.bar, j.last))) }

/// Lines that go on into each other become one.
fn joined(mut lines: Vec<Line>, w: &Wish<'_>) -> Vec<Line> {
    let mut all = nodes(&lines);
    let mut gone = BTreeSet::new();
    for n in 0..all.len() {
        let ends = all[n].ends.clone();
        let names: Vec<(u32, bool)> = ends.iter().map(|(i, s)| lines[*i].names[*s]).collect();
        let own = joint(w.joints, &names);
        let mut best: Option<((bool, f64), (usize, usize), (usize, usize))> = None;
        for (k, a) in ends.iter().enumerate() {
            for b in &ends[k + 1..] {
                let ((_, d), (_, e)) = (lines[a.0].end(a.1), lines[b.0].end(b.1));
                if d.dot(e) > -ON || lines[a.0].section != lines[b.0].section || lines[a.0].turn != lines[b.0].turn { continue; }
                let bent = |i: usize| lines[i].straight().is_none();
                if (!w.whole || own.is_some_and(|j| j.how == Meet::Square)) && !bent(a.0) && !bent(b.0) { continue; }
                let first = own.is_some_and(|j| j.first != 0 && (lines[a.0].kin.contains(&j.first) || lines[b.0].kin.contains(&j.first)));
                let score = (first, length(&lines[a.0].path) + if a.0 == b.0 { 0.0 } else { length(&lines[b.0].path) });
                if best.is_none_or(|q| score.0 > q.0.0 || score.0 == q.0.0 && score.1 > q.0.1 + SAME) { best = Some((score, *a, *b)); }
            }
        }
        let Some((_, (i, s), (j, t))) = best else { continue };
        all[n].ends.retain(|e| *e != (i, s) && *e != (j, t));
        if i == j { lines[i].closed = true; continue; }
        let swap = |all: &mut Vec<Node>, i: usize| for e in all.iter_mut().flat_map(|n| &mut n.ends) { if e.0 == i { e.1 = 1 - e.1; } };
        if s == 0 { lines[i].turn_round(); swap(&mut all, i); }
        if t == 1 { lines[j].turn_round(); swap(&mut all, j); }
        let (more, name, kin, key) = (lines[j].path.segs.clone(), lines[j].names[1], lines[j].kin.clone(), lines[j].key);
        let l = &mut lines[i];
        for q in more {
            // two straight pieces are one
            if let (Some(Seg3::Line { a, b }), Seg3::Line { b: c, .. }) = (l.path.segs.last_mut(), &q) && (*b - *a).normalized().zip((*c - *b).normalized()).is_some_and(|(u, v)| u.dot(v) > ON) { *b = *c; } else { l.path.segs.push(q); }
        }
        l.names[1] = name;
        l.kin.extend(kin);
        l.key = l.key.min(key);
        gone.insert(j);
        for e in all.iter_mut().flat_map(|n| &mut n.ends) { if e.0 == j { *e = (i, 1); } }
    }
    let mut k = 0..;
    lines.retain(|_| !gone.contains(&k.next().unwrap_or(0)));
    lines
}

/// Where two lines cross, the shorter one is cut in two.
fn crossed(mut lines: Vec<Line>, w: &Wish<'_>) -> Vec<Line> {
    let mut i = 0;
    while i < lines.len() {
        let mut j = 0;
        while j < lines.len() {
            if i != j && let (Some((a, b)), Some((c, d))) = (lines[i].straight(), lines[j].straight()) && let Some(p) = cross(a, b, c, d) {
                let (l, m) = (a.dist(b), c.dist(d));
                let wanted = |x: usize, y: usize| w.joints.iter().any(|q| q.first != 0 && lines[x].kin.contains(&q.first) && lines[y].kin.contains(&q.bar));
                // i is the one that is cut
                let cut = if wanted(j, i) { true } else if wanted(i, j) { false } else { l < m - SAME || (l - m).abs() <= SAME && lines[i].key > lines[j].key };
                if cut {
                    let (key, by) = (mixed(lines[i].key, lines[j].key), lines[i].key);
                    let q = &lines[i];
                    let far = Line { key, kin: q.kin.iter().copied().chain([key]).collect(), names: [(key, false), q.names[1]], path: Path { segs: vec![Seg3::Line { a: p, b }] }, section: q.section.clone(), turn: q.turn, closed: false };
                    lines[i].path = Path { segs: vec![Seg3::Line { a, b: p }] };
                    lines[i].names[1] = (by, true);
                    lines.push(far);
                }
            }
            j += 1;
        }
        i += 1;
    }
    lines
}
/// Where two lines cross somewhere between their ends.
fn cross(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> Option<Vec3> {
    let (u, v, w) = (b - a, d - c, a - c);
    let (uu, uv, vv, uw, vw) = (u.dot(u), u.dot(v), v.dot(v), u.dot(w), v.dot(w));
    let k = uu * vv - uv * uv;
    if k < 1e-8 * uu * vv { return None; }
    let (s, t) = ((uv * vw - vv * uw) / k, (uu * vw - uv * uw) / k);
    let (p, q) = (a + u * s, c + v * t);
    let inside = |s: f64, l: f64| s * l > SAME && (1.0 - s) * l > SAME;
    (p.dist(q) < SAME && inside(s, uu.sqrt()) && inside(t, vv.sqrt())).then_some(p)
}

/// The direction square to all of these lines, if there is one.
fn level(lines: &[Line]) -> Option<Vec3> {
    let mut at: Vec<Vec3> = vec![];
    for l in lines { for s in &l.path.segs { match s { Seg3::Line { a, b } => at.extend([*a, *b]), Seg3::Arc { a, mid, b } => at.extend([*a, *mid, *b]), Seg3::Nurbs(c) => at.extend(&c.poles), Seg3::Spline(p) | Seg3::Through(p) => at.extend(p), Seg3::Helix { .. } => return None } } }
    let o = *at.first()?;
    let far = at.iter().copied().max_by(|a, b| a.dist(o).total_cmp(&b.dist(o)))?;
    let u = (far - o).normalized()?;
    let off = |p: &Vec3| { let d = *p - o; d - u * d.dot(u) };
    let v = at.iter().map(off).max_by(|a, b| a.norm().total_cmp(&b.norm()))?;
    if v.norm() < SAME { return None; }
    let n = u.cross(v).normalized()?;
    if at.iter().any(|p| (*p - o).dot(n).abs() > SAME) { return None; }
    // the same way for the same plane
    let k = if n.z.abs() > 1e-6 { n.z } else if n.y.abs() > 1e-6 { -n.y } else { n.x };
    Some(if k < 0.0 { -n } else { n })
}
fn square(v: Vec3, d: Vec3) -> Option<Vec3> { (v - d * v.dot(d)).normalized() }
/// Turns `v` as a line along `p` turns.
pub(crate) fn carried(p: &Path, mut v: Vec3) -> Vec3 {
    let turn = |v: Vec3, n: Vec3, w: f64| { let (s, c) = w.sin_cos(); v * c + n.cross(v) * s + n * (n.dot(v) * (1.0 - c)) };
    for s in &p.segs {
        match s {
            Seg3::Line { .. } => {}
            Seg3::Arc { a, mid, b } => { let (_, x, y, w) = round(*a, *mid, *b); if let Some(n) = x.cross(y).normalized() { v = turn(v, n, w); } }
            _ => { let q = Path { segs: vec![s.clone()] }; let (d, e) = (crate::run::path_end(&q, false).1, crate::run::path_end(&q, true).1); if let Some(n) = d.cross(e).normalized() { v = turn(v, n, d.angle(e)); } }
        }
    }
    v
}

/// Another bar as something to end at: a place on its line, its direction, and its profile there.
struct Past<'a> { p: Vec3, d: Vec3, x: Vec3, y: Vec3, s: &'a Section }
impl Past<'_> {
    fn flat(&self, v: Vec3) -> Vec2 { Vec2::new(v.dot(self.x), v.dot(self.y)) }
    fn up(&self, n: Vec2) -> Vec3 { self.x * n.x + self.y * n.y }
    /// The side of the line around it where a ray from inside leaves: its normal, how far it is from the line of the bar, and how far the ray goes.
    fn leaves(&self, from: Vec2, d: Vec2) -> Option<(Vec2, f64, f64)> {
        if let Some(w) = self.s.round { let (n, m) = (d.normalized()?, self.s.mid()); let e = m.dot(n) + w / 2.0; return Some((n, e, (e - from.dot(n)) / d.dot(n))); }
        let h = &self.s.hull;
        (0..h.len()).filter_map(|i| { let (a, b) = (h[i], h[(i + 1) % h.len()]); let n = -(b - a).normalized()?.perp(); let c = n.dot(d); let e = a.dot(n); (c > 1e-9).then(|| (n, e, (e - from.dot(n)) / c)) }).min_by(|a, b| a.2.total_cmp(&b.2)).and_then(|(n, e, t)| {
            // a side that the ray only grazes makes an endless point. Then it is cut square to the ray, where the other bar ends
            if n.dot(d) > 0.25 * d.norm() { return Some((n, e, t)); }
            let n = d.normalized()?;
            let e = self.s.hull.iter().map(|p| p.dot(n)).fold(f64::NEG_INFINITY, f64::max);
            Some((n, e, (e - from.dot(n)) / d.dot(n)))
        })
    }
    /// The flat side that something of this width really comes to, coming from far away against `d`. `None` if that is not one side.
    fn meets(&self, from: &[Vec2], d: Vec2) -> Option<(Vec2, f64)> {
        let mut is: Option<(Vec2, f64)> = None;
        for (k, q) in from.iter().enumerate() {
            let hit = self.s.shape.outer.iter().filter_map(|(_, p)| {
                match *p {
                    Piece::Line { a, b } => {
                        let (u, w) = (b - a, a - *q);
                        let c = d.cross(u);
                        if c.abs() < 1e-12 { return None; }
                        let (t, s) = (w.cross(u) / c, w.cross(d) / c);
                        (-1e-9..=1.0 + 1e-9).contains(&s).then(|| { let mut n = -u.perp() / u.norm(); if n.dot(d) < 0.0 { n = -n; } (t, Some((n, a.dot(n)))) })
                    }
                    Piece::Arc { c, r, .. } => { let w = *q - c; let (a, b) = (d.norm2(), w.dot(d)); let k = b * b - a * (w.norm2() - r * r); if k < 0.0 { return None; } let t = (-b + k.sqrt()) / a; (p.distance(*q + d * t) < 1e-7).then_some((t, None)) }
                    Piece::Free(_) => Some((f64::INFINITY, None)),
                }
            }).max_by(|a, b| a.0.total_cmp(&b.0));
            match (hit, is) {
                (None, _) => if k == 0 { return None; },
                (Some((_, None)), _) => return None,
                (Some((_, Some(n))), None) => is = Some(n),
                (Some((_, Some(n))), Some(m)) => if n.0.dist(m.0) > 1e-6 || (n.1 - m.1).abs() > 1e-6 { return None; },
            }
        }
        is
    }
}

/// Where the middle of a bar at its end is, and its corners a little inside.
fn rays(e: &End, s: &Section, o: &Past<'_>) -> Vec<Vec2> {
    let m = s.mid();
    [m].into_iter().chain(s.hull.iter().map(|p| m + (*p - m) * 0.999)).map(|p| o.flat(e.on(p) - o.p)).collect()
}
/// How `e` is cut so that it ends at another bar.
fn butt(e: &End, s: &Section, o: &Past<'_>, w: &Wish<'_>) -> Option<Trim> {
    let d = o.flat(e.into);
    if d.norm() < 0.05 { return None; }
    if w.cope && let Some(q) = o.s.round { return Some(Trim::Round { o: o.p + o.up(o.s.mid()), axis: o.d, r: q / 2.0 + w.gap }); }
    let from = rays(e, s, o);
    // which side it comes to is told by its direction, not by how far beside the middle it lies
    let (n, far, _) = o.leaves(o.s.core, d)?;
    // over its whole width, and just beside every corner of the other one
    let side = d.perp() / d.norm();
    let (lo, hi) = from.iter().map(|q| q.dot(side)).fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| (s.0.min(v), s.1.max(v)));
    let corners = o.s.shape.outer.iter().flat_map(|p| { let c = p.1.start().dot(side); [c - 1e-3, c + 1e-3] }).filter(|c| *c > lo && *c < hi);
    let across: Vec<Vec2> = [from[0]].into_iter().chain([lo, hi].into_iter().chain(corners).map(|c| side * c)).collect();
    let (n, far) = o.meets(&across, d).unwrap_or((n, far));
    let k = o.up(n);
    Some(Trim::Flat { o: o.p + k * (far + w.gap), k })
}
/// How `e` is cut so that it goes as far as the outer side of another bar.
fn flush(e: &End, s: &Section, o: &Past<'_>) -> Option<(Trim, f64)> {
    let d = o.flat(-e.into);
    if d.norm() < 0.2 { return None; }
    let (n, far, t) = o.leaves(rays(e, s, o)[0], d)?;
    let k = o.up(n);
    Some((Trim::Flat { o: o.p + k * far, k: -k }, t))
}
/// The slanted cut between two bars: through the corner inside and the one outside, so that it fits also where they are not of the same size.
fn mitre(a: (&End, &Section), b: (&End, &Section), gap: f64) -> Option<[Trim; 2]> {
    let (d, e) = (a.0.into, b.0.into);
    let n = d.cross(e).normalized()?;
    // outwards, away from the other bar
    let (u, v) = (-square(e, d)?, -square(d, e)?);
    let far = |q: (&End, &Section), g: Vec3| q.1.far(Vec2::new(g.dot(q.0.x), g.dot(q.0.y)));
    let (ao, ai, bo, bi) = (far(a, u), -far(a, -u), far(b, v), -far(b, -v));
    // the place in the plane of both that is this far out from each
    let c = u.dot(v);
    let k = 1.0 - c * c;
    if k < 1e-9 { return None; }
    let at = |p: f64, q: f64| u * ((p - c * q) / k) + v * ((q - c * p) / k);
    let (out, inn) = (at(ao, bo), at(ai, bi));
    let k = (out - inn).cross(n).normalized()?;
    let k = if k.dot(d) < 0.0 { -k } else { k };
    // too flat a cut on one of them
    if k.dot(d) < 0.1 || -k.dot(e) < 0.1 { return None; }
    let o = a.0.at + inn;
    Some([Trim::Flat { o: o + k * (gap / 2.0), k }, Trim::Flat { o: o - k * (gap / 2.0), k: -k }])
}

/// The corners of the first piece of a bar, and the directions that tell whether two of them touch.
fn block(e: &End, s: &Section, len: f64, wide: f64) -> (Vec<Vec3>, Vec<Vec3>, Vec<Vec3>) {
    let begin = |p: Point2| if e.trims.is_empty() { -wide } else { e.begins(p) };
    let most = s.hull.iter().map(|p| begin(*p)).fold(f64::NEG_INFINITY, f64::max);
    let to = (most + 4.0 * wide).min(len.max(most + SAME));
    let near: Vec<Vec3> = s.hull.iter().map(|p| e.on(*p) + e.into * begin(*p)).collect();
    // between its corners a bar that is cut more than once reaches farther than at them
    let tips: Vec<Point2> = if e.rounds().next().is_some() {
        let c = s.mid();
        s.hull.iter().enumerate().flat_map(|(i, p)| [*p, p.lerp(s.hull[(i + 1) % s.hull.len()], 0.5)]).flat_map(|p| [0.98, 0.9, 0.75, 0.5, 0.25].map(|k| c.lerp(p, k))).collect()
    } else {
        let flats: Vec<(f64, Vec2)> = e.trims.iter().filter_map(|t| if let Trim::Flat { o, k } = t { let c = k.dot(e.into); Some(((*o - e.at).dot(*k) / c, Vec2::new(-k.dot(e.x) / c, -k.dot(e.y) / c))) } else { None }).collect();
        // the piece of the profile where this cut is the deepest
        (0..if flats.len() > 1 { flats.len() } else { 0 }).flat_map(|i| {
            let mut ring = s.hull.clone();
            for (j, f) in flats.iter().enumerate() { if j != i { ring = clipped(&ring, |p| flats[i].0 - f.0 + (flats[i].1 - f.1).dot(p)); } }
            ring
        }).collect()
    };
    let tips: Vec<Vec3> = tips.into_iter().map(|p| e.on(p) + e.into * begin(p)).collect();
    let n = near.len();
    let mut edges = vec![e.into];
    let mut faces = vec![];
    for i in 0..n {
        if let Some(q) = (near[(i + 1) % n] - near[i]).normalized() { edges.push(q); }
        let q = (s.hull[(i + 1) % n] - s.hull[i]).perp();
        if let Some(q) = (e.x * q.x + e.y * q.y).normalized() { faces.push(q); }
    }
    for t in &e.trims { faces.push(match t { Trim::Flat { k, .. } => *k, Trim::Round { axis, .. } => square(e.into, *axis).unwrap_or(e.into) }); }
    faces.push(e.into);
    let all = near.into_iter().chain(tips).chain(s.hull.iter().map(|p| e.on(*p) + e.into * to)).collect();
    (all, faces, edges)
}
/// The piece of a shape without dents where something that changes evenly is not below zero.
fn clipped(ring: &[Point2], v: impl Fn(Point2) -> f64) -> Vec<Point2> {
    let mut out = vec![];
    for (i, p) in ring.iter().enumerate() {
        let q = ring[(i + 1) % ring.len()];
        let (a, b) = (v(*p), v(q));
        if a >= 0.0 { out.push(*p); }
        if (a >= 0.0) != (b >= 0.0) { out.push(p.lerp(q, a / (a - b))); }
    }
    out
}
/// Whether two bars are in the same place at their ends.
fn touch(a: (&End, &Section, f64), b: (&End, &Section, f64), wide: f64) -> bool {
    let (p, q) = (block(a.0, a.1, a.2, wide), block(b.0, b.1, b.2, wide));
    let apart = |n: Vec3| {
        let span = |l: &[Vec3]| l.iter().map(|p| p.dot(n)).fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| (s.0.min(v), s.1.max(v)));
        let ((a, b), (c, d)) = (span(&p.0), span(&q.0));
        b.min(d) - a.max(c) < 0.01
    };
    !(p.1.iter().chain(&q.1).any(|n| apart(*n)) || p.2.iter().any(|a| q.2.iter().any(|b| a.cross(*b).normalized().is_some_and(apart))))
}

/// All bars of these lines, the corners where they meet, and what is worth telling.
pub fn lay(legs: Vec<Leg>, w: &Wish<'_>) -> Result<(Vec<Bar>, Vec<Corner>, Vec<Note>), Note> {
    let mut notes = vec![];
    let mut lines: Vec<Line> = vec![];
    for l in legs {
        let q = Line { key: l.key, kin: vec![l.key], names: [(l.key, false), (l.key, true)], path: l.path, section: l.section, turn: l.turn, closed: false };
        let twice = q.straight().is_some_and(|(a, b)| lines.iter().any(|o| o.straight().is_some_and(|(c, d)| a.dist(c) < SAME && b.dist(d) < SAME || a.dist(d) < SAME && b.dist(c) < SAME)));
        if twice { notes.push(Note::new(say!("Two lines lie on each other. They get one bar"), q.end(0).0)); } else { lines.push(q); }
    }
    let flat = level(&lines);
    let lines = crossed(joined(lines, w), w);
    // the middle of all of it, from where outside and inside are told apart
    let mut lo = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut hi = -lo;
    for p in lines.iter().flat_map(|l| [l.end(0).0, l.end(1).0]) { lo = lo.min(p); hi = hi.max(p); }
    let (mid, wide) = (lo.lerp(hi, 0.5), lo.dist(hi));
    let mut bars: Vec<Bar> = vec![];
    for l in &lines {
        let ((a, d), (b, back)) = (l.end(0), l.end(1));
        let up = flat.or_else(|| square(Vec3::Z, d).filter(|_| d.z.abs() < 0.999)).unwrap_or(Vec3::Y);
        let up = square(up, d).or_else(|| d.any_perp()).unwrap_or(Vec3::X);
        let side = if flat.is_none() && d.z.abs() >= 0.999 { square(Vec3::X, d) } else { up.cross(d).normalized() }.unwrap_or(Vec3::X);
        // the same side for the same line, however it was drawn
        let side = { let k = [side.x, side.y, side.z].into_iter().find(|v| v.abs() > 1e-6).unwrap_or(1.0); if k < 0.0 { -side } else { side } };
        // inwards, where there is an inside; a bar in the middle stands in its own middle
        let c = mid - a.lerp(b, 0.5);
        let (col, row) = (w.spot % 3, w.spot / 3 % 3);
        let inwards = |v: Vec3, k: u32, free: bool| { let s = c.dot(v); if free || s.abs() < 0.02 * wide { (v, if free { k } else { 1 }) } else { (if s < 0.0 { -v } else { v }, k) } };
        let ((x, col), (y, row)) = (inwards(side, col, false), inwards(up, row, flat.is_some()));
        let section = Arc::new(l.section.placed(l.turn, col, row));
        // the line is followed the way that makes its profile stand like this
        let round = x.cross(y).dot(d) < 0.0;
        let path = if round { backwards(&l.path).unwrap_or_else(|| l.path.clone()) } else { l.path.clone() };
        let (at, z, to, end) = if round { (b, back, a, d) } else { (a, d, b, back) };
        let Some(frame) = Frame::new(at, z, x) else { return Err(Note::new(say!("A line has no direction"), at)) };
        let ends = [End { at, into: z, x: frame.x(), y: frame.y(), trims: vec![], free: true }, End { at: to, into: end, x: carried(&path, frame.x()), y: carried(&path, frame.y()), trims: vec![], free: true }];
        let len = if l.straight().is_some() { a.dist(b) } else { path.segs.iter().map(|s| match s { Seg3::Line { a, b } => a.dist(*b), Seg3::Arc { a, mid, b } => { let q = crate::run::curve::round(*a, *mid, *b); q.1.norm() * q.3 } _ => length(&Path { segs: vec![s.clone()] }) }).sum() };
        bars.push(Bar { key: l.key, section, path, frame, len, ends: (!l.closed).then_some(ends), doubt: false });
    }
    let mut corners = vec![];
    for n in nodes(&lines) {
        let names: Vec<(u32, bool)> = n.ends.iter().map(|(i, s)| lines[*i].names[*s]).collect();
        // which end of the bar that is, after it was turned round
        let here: Vec<(usize, usize)> = n.ends.iter().map(|(i, _)| (*i, usize::from(bars[*i].ends.as_ref().is_some_and(|e| e[1].at.dist(n.at) < e[0].at.dist(n.at))))).collect();
        let past = passing(&n, &here, &bars, w.there);
        let own = joint(w.joints, &names);
        let how = own.map_or(w.meet, |j| &j.how);
        let first = own.map_or(0, |j| j.first);
        let lead = |i: usize| first != 0 && lines[i].kin.contains(&first);
        let cut = fit(&n, &here, &past, &bars, how, &lead, w, &mut notes);
        let lone = here.len() + past.len() < 2;
        let past_keys: Vec<u32> = past.iter().map(|p| p.1).collect();
        drop(past);
        for ((i, s), t) in here.iter().zip(cut) { if let Some(e) = &mut bars[*i].ends { e[*s].trims = t; e[*s].free = lone; } }
        if !lone { corners.push(Corner { at: n.at, ends: names, bars: here.iter().map(|h| bars[h.0].key).collect(), past: past_keys, how: how.clone(), first }); }
    }
    for b in &mut bars { b.doubt = notes.iter().any(|n| n.doubt.contains(&b.key)); }
    for b in &bars {
        let Some([s, e]) = &b.ends else { continue };
        let m = b.section.mid();
        if s.begins(m) + e.begins(m) > b.len - 0.1 { return Err(Note::new(say!("A line of {} is too short for its corners", super::run::mm((b.len * 100.0).round() / 100.0)), s.at.lerp(e.at, 0.5))); }
    }
    Ok((bars, corners, notes))
}

/// The bars that run through a place without ending there.
fn passing<'a>(n: &Node, here: &[(usize, usize)], bars: &'a [Bar], there: &'a [&'a Bar]) -> Vec<(Past<'a>, u32)> {
    let mut out = vec![];
    let within = |b: &Bar, over: f64| -> bool {
        if !b.is_straight() { return false; }
        let (t, q) = ((n.at - b.frame.origin()).dot(b.dir()), n.at - b.frame.origin());
        let p = Point2::new(q.dot(b.frame.x()), q.dot(b.frame.y()));
        // on its line, or somewhere inside of its profile
        let h = &b.section.hull;
        t > -over + SAME && t < b.len + over - SAME && (p.norm() < SAME || here.len() == 1 && (0..h.len()).all(|i| (h[(i + 1) % h.len()] - h[i]).cross(p - h[i]) > -SAME * h[i].dist(h[(i + 1) % h.len()])))
    };
    let past = |b: &'a Bar| Past { p: b.frame.origin() + b.dir() * (n.at - b.frame.origin()).dot(b.dir()), d: b.dir(), x: b.frame.x(), y: b.frame.y(), s: &b.section };
    for (i, b) in bars.iter().enumerate() { if !here.iter().any(|h| h.0 == i) && within(b, 0.0) { out.push((past(b), b.key)); } }
    for b in there {
        let over = b.section.reach();
        // also at its end, where it was made longer
        let q = n.at - b.frame.origin();
        let near = Point2::new(q.dot(b.frame.x()), q.dot(b.frame.y())).norm() < SAME || here.len() == 1;
        if near && within(b, over) { out.push((past(b), b.key)); }
    }
    out
}

/// How the bars that end in a place are cut.
#[allow(clippy::too_many_arguments)]
fn fit(n: &Node, here: &[(usize, usize)], past: &[(Past<'_>, u32)], bars: &[Bar], how: &Meet, lead: &dyn Fn(usize) -> bool, w: &Wish<'_>, notes: &mut Vec<Note>) -> Vec<Vec<Trim>> {
    let mut e: Vec<End> = here.iter().filter_map(|(i, s)| bars[*i].ends.as_ref().map(|e| e[*s].clone())).collect();
    let none = |e: Vec<End>| e.into_iter().map(|e| e.trims).collect();
    let k = e.len();
    if k != here.len() || k + past.len() < 2 { return none(e); }
    let sec = |i: usize| &*bars[here[i].0].section;
    let len = |i: usize| bars[here[i].0].len;
    let straight = |e: &End, gap: f64| Trim::Flat { o: e.at + e.into * gap, k: e.into };
    if *how == Meet::Square { for q in &mut e { let t = straight(q, w.gap / 2.0); q.trims.push(t); } return none(e); }
    let wide = 2.0 * (0..k).map(|i| sec(i).reach()).chain(past.iter().map(|p| p.0.s.reach())).fold(0.0, f64::max);
    let aligned = |a: &End, b: &End| a.into.dot(b.into) < -ON;
    fn other<'b>(e: &End, s: &'b Section) -> Past<'b> { Past { p: e.at, d: e.into, x: e.x, y: e.y, s } }
    let mut done: Vec<usize> = vec![];
    let mut order: Vec<usize> = (0..k).collect();
    if !past.is_empty() {
        // what stands up straight on the bar that runs through comes first
        let lean = |i: &usize| past.iter().map(|p| e[*i].into.dot(p.0.d).abs()).fold(0.0, f64::max);
        order.sort_by(|a, b| lead(here[*b].0).cmp(&lead(here[*a].0)).then(((lean(a) * 1e6) as i64).cmp(&((lean(b) * 1e6) as i64))).then(bars[here[*a].0].key.cmp(&bars[here[*b].0].key)));
        for i in &order {
            let cuts: Vec<Trim> = past.iter().filter_map(|p| butt(&e[*i], sec(*i), &p.0, w)).collect();
            if cuts.is_empty() { notes.push(Note { doubt: vec![bars[here[*i].0].key], ..Note::new(say!("A bar ends inside of one that runs the same way. Its length is not certain"), n.at) }); }
            e[*i].trims = cuts;
        }
    } else {
        let mut pair = None;
        if *how == Meet::Mitre {
            let mut best: Option<((bool, bool, bool, bool, i64), usize, usize)> = None;
            for a in 0..k { for b in a + 1..k {
                if k > 2 && (lead(here[a].0) || lead(here[b].0)) { continue; }
                let lies = |i: usize| e[i].into.z.abs() < 0.1;
                // two in a row that were left in two pieces run through together
                let row = k > 2 && aligned(&e[a], &e[b]) && sec(a).name == sec(b).name;
                let score = (row, row || !aligned(&e[a], &e[b]), lies(a) && lies(b), sec(a).name == sec(b).name, -((e[a].into.dot(e[b].into).abs() * 1e6) as i64));
                if best.as_ref().is_none_or(|q| score > q.0) { best = Some((score, a, b)); }
            } }
            pair = best.map(|b| (b.1, b.2));
        }
        if let Some((a, b)) = pair {
            let cut = if aligned(&e[a], &e[b]) { Some([straight(&e[a], w.gap / 2.0), straight(&e[b], w.gap / 2.0)]) } else { mitre((&e[a], sec(a)), (&e[b], sec(b)), w.gap) };
            match cut { Some([p, q]) => { e[a].trims.push(p); e[b].trims.push(q); done = vec![a, b]; } None => notes.push(Note::new(say!("This corner is too sharp for slanted cuts. One bar runs through"), n.at)) }
        }
        // what stands upright runs through, then what is longest
        let rank = |i: &usize| (lead(here[*i].0), e[*i].into.z.abs() > 0.9, (len(*i) * 100.0).round() as i64);
        order.sort_by(|a, b| rank(b).cmp(&rank(a)).then(bars[here[*a].0].key.cmp(&bars[here[*b].0].key)));
        order.retain(|i| !done.contains(i));
        if done.is_empty() {
            let i = order.remove(0);
            let far = if (0..k).any(|j| j != i && aligned(&e[i], &e[j])) { None } else { (0..k).filter(|j| *j != i).filter_map(|j| flush(&e[i], sec(i), &other(&e[j], sec(j)))).max_by(|a, b| a.1.total_cmp(&b.1)) };
            let t = far.map_or_else(|| straight(&e[i], 0.0), |f| f.0);
            e[i].trims.push(t);
            done.push(i);
        }
    }
    for i in order {
        for j in &done {
            if !touch((&e[i], sec(i), len(i)), (&e[*j], sec(*j), len(*j)), wide) { continue; }
            if aligned(&e[i], &e[*j]) {
                let t = straight(&e[i], 0.0);
                e[i].trims.push(t);
                // at a slanted side of the bar between them the other one can reach over the middle as well
                if !past.is_empty() && sec(*j).hull.iter().any(|p| e[*j].begins(*p) < -SAME) { let t = straight(&e[*j], 0.0); e[*j].trims.push(t); }
                continue;
            }
            match butt(&e[i], sec(i), &other(&e[*j], sec(*j)), w) { Some(t) => e[i].trims.push(t), None => notes.push(Note { doubt: vec![bars[here[i].0].key, bars[here[*j].0].key], ..Note::new(say!("Two bars lie in each other here, as they run nearly the same way. Their lengths are not certain"), n.at) }) }
        }
        if e[i].trims.is_empty() { let t = straight(&e[i], 0.0); e[i].trims.push(t); }
        done.push(i);
    }
    none(e)
}

/// How a bar is cut from a longer one.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    /// Along the side that stays the longest: what is measured on the bar.
    pub len: f64,
    /// Along the shortest one.
    pub least: f64,
    /// From its first point to its last, which is more where both ends lean the same way. This is what it takes from a longer bar.
    pub whole: f64,
    pub ends: [Slant; 2],
    /// How the second cut is turned against the first, in degrees from 0 to 180: 0 where the longest side is the same for both, 180 where they lie
    /// parallel. `None` where one of them is square.
    pub twist: Option<f64>,
    pub bent: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slant {
    /// How far the cut is from a square one, in degrees.
    pub angle: f64,
    /// Which side of the profile is the longest there, as an angle in radians, seen in the profile as it is drawn in its table.
    pub toward: f64,
    /// It has the shape of a round bar.
    pub coped: bool,
    /// It is cut twice.
    pub twice: bool,
}

/// Places inside the profile, close together near its sides: for cuts that reach farthest between them.
fn inner(s: &Section) -> Vec<Point2> {
    let line = |l: &[(u32, Piece)]| -> Vec<Point2> { l.iter().flat_map(|(_, p)| { let n = if matches!(p, Piece::Arc { full: true, .. }) { 120 } else { 16 }; (0..n).map(move |i| p.at(i as f64 / n as f64).0) }).collect() };
    let size = s.lo.dist(s.hi);
    std::iter::once(&s.shape.outer).chain(&s.shape.holes).flat_map(|l| {
        let l = line(l);
        let n = l.len();
        (0..n).flat_map(|i| {
            let d = (l[(i + 1) % n] - l[(i + n - 1) % n]).normalized().unwrap_or(Vec2::ZERO).perp();
            let p = l[i];
            [0.002, 0.005, 0.01, 0.02, 0.03, 0.05, 0.08, 0.12, 0.18, 0.25, 0.35, 0.5].into_iter().flat_map(move |k| [p + d * (k * size), p - d * (k * size)])
        }).collect::<Vec<_>>()
    }).collect()
}
/// Whether a place lies in the material of a profile.
struct Within { rings: Vec<Vec<Point2>> }
impl Within {
    fn new(s: &Section) -> Self { Self { rings: std::iter::once(&s.shape.outer).chain(&s.shape.holes).map(|l| l.iter().flat_map(|(_, p)| { let n = match p { Piece::Line { .. } => 1, Piece::Arc { full: true, .. } => 360, _ => 45 }; (0..n).map(move |i| p.at(i as f64 / n as f64).0) }).collect()).collect() } }
    fn has(&self, q: Point2) -> bool {
        self.rings.iter().flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()]))).filter(|(a, b)| (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x)).count() % 2 == 1
    }
}
impl Bar {
    pub fn cut(&self) -> Cut {
        let Some(ends) = &self.ends else { let q = Slant { angle: 0.0, toward: 0.0, coped: false, twice: false }; return Cut { len: self.len, least: self.len, whole: self.len, ends: [q; 2], twist: None, bent: true } };
        let slant = |e: &End| {
            let flats = e.flats(&self.section);
            let lean = |k: &Vec3| k.dot(e.into).clamp(-1.0, 1.0).acos().to_degrees();
            let round = e.rounds().next();
            // the direction in which the cut comes nearer
            let k = flats.iter().map(|f| f.1).max_by(|a, b| lean(a).total_cmp(&lean(b))).or_else(|| round.and_then(|(_, axis, _)| square(e.into, axis))).unwrap_or(e.into);
            let g = Vec2::new(k.dot(e.x), k.dot(e.y));
            Slant { angle: if lean(&k) < 1e-4 { 0.0 } else { lean(&k) }, toward: if g.norm() < 1e-9 { 0.0 } else { g.y.atan2(g.x) - self.section.turn }, coped: round.is_some(), twice: flats.len() > 1 }
        };
        let two = [slant(&ends[0]), slant(&ends[1])];
        // where the cuts of both ends cross inside the profile, nothing is left of that piece of it
        let gone = { let s = &self.section; s.hull.iter().any(|p| ends[0].begins(*p) + ends[1].begins(*p) > self.len) };
        let flat = two.iter().all(|s| !s.coped && !s.twice) && !gone;
        // the most of something over all the material that stays: along every side, and between them where a cut is not one flat one
        let deep = two.iter().any(|s| s.coped) || ends.iter().any(|e| e.trims.len() > 2);
        let (within, inside) = if deep && !flat { (Some(Within::new(&self.section)), inner(&self.section)) } else { (None, vec![]) };
        let peak = |f: &dyn Fn(&(f64, f64)) -> f64| {
            let v = |q: Point2| { let p = (ends[0].begins(q), ends[1].begins(q)); if p.0 + p.1 > self.len { f64::NEG_INFINITY } else { f(&p) } };
            let sides = self.section.shape.all().map(|(_, p)| {
                let n = match p { Piece::Line { .. } => 48, Piece::Arc { full: true, .. } => 720, _ => 90 };
                let (mut t, mut most) = (0..=n).map(|i| i as f64 / n as f64).map(|t| (t, v(p.at(t).0))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0.0, f64::NEG_INFINITY));
                let mut step = 1.0 / n as f64;
                while step > 1e-10 {
                    match [(t - step).max(0.0), (t + step).min(1.0)].map(|t| (t, v(p.at(t).0))).into_iter().max_by(|a, b| a.1.total_cmp(&b.1)) { Some((u, x)) if x > most => { most = x; t = u; } _ => step /= 2.0 }
                }
                most
            }).fold(f64::NEG_INFINITY, f64::max);
            let Some(w) = &within else { return sides };
            // from the best few places inside on, in all directions
            let mut l: Vec<(f64, Point2)> = inside.iter().map(|q| (v(*q), *q)).collect();
            l.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut from: Vec<(f64, Point2)> = vec![];
            for q in l { if from.len() == 6 { break; } if from.iter().all(|o| o.1.dist(q.1) > 0.5) && w.has(q.1) { from.push(q); } }
            from.into_iter().map(|(mut most, mut q)| {
                let mut step = 0.5;
                while step > 1e-6 {
                    let next = (0..32).map(|i| { let a = TAU * i as f64 / 32.0; q + Vec2::new(a.cos(), a.sin()) * step }).map(|q| (v(q), q)).filter(|n| n.0 > most + 1e-9).max_by(|a, b| a.0.total_cmp(&b.0)).filter(|n| w.has(n.1));
                    match next { Some(n) => (most, q) = n, None => step /= 2.0 }
                }
                most
            }).fold(sides, f64::max)
        };
        // one straight cut on each end: exact also for round bars
        let line = |e: &End| { let f = e.flats(&self.section); let (o, k) = f.first().copied().unwrap_or((e.at, e.into)); let c = k.dot(e.into); ((o - e.at).dot(k) / c, Vec2::new(-k.dot(e.x) / c, -k.dot(e.y) / c)) };
        let (len, least, whole) = if flat {
            let ((a, g), (b, h)) = (line(&ends[0]), line(&ends[1]));
            let s = &self.section;
            (self.len - a - b + s.far(-(g + h)), self.len - a - b - s.far(g + h), self.len - a - b + s.far(-g) + s.far(-h))
        } else { (self.len + peak(&|p| -p.0 - p.1), (self.len - peak(&|p| p.0 + p.1)).max(0.0), self.len + peak(&|p| -p.0) + peak(&|p| -p.1)) };
        let twist = (two[0].angle > 0.0 && two[1].angle > 0.0).then(|| { let d = (two[0].toward - two[1].toward).rem_euclid(TAU).to_degrees(); let d = if d > 180.0 { 360.0 - d } else { d }; if d < 1e-6 { 0.0 } else { d } });
        Cut { len, least, whole, ends: two, twist, bent: !self.is_straight() }
    }
}

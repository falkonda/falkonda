//! The order in which a sheet is bent, and what is in the way. Every stroke of the press is gone through with the part as it stands then: the
//! upper tool comes down between its sides, the lower tool and the table stand under it. The order is looked for from the end, by taking back
//! one bend after the other, for what stands in the way of the last one stands in the way for sure.
use crate::metal::{Bend, Blank, area, die};
use kern_math::{Point2, Vec2, Vec3};
use ecad_say::{Said, say, word};
use rayon::prelude::*;
use std::collections::HashMap;
use std::f64::consts::PI;

/// An upper tool: its outline from the tip on, to the front and up, and the sharpest angle between two sides it bends, in degrees.
pub struct Punch { pub id: &'static str, pub name: &'static str, pub tip: f64, pub about: &'static str, line: &'static [(f64, f64)] }
/// Usual forms. Each maker has his own, so what just fits here has to be looked at with the real tool.
pub const PUNCHES: [Punch; 4] = [
    Punch { id: "straight", name: word!("Straight punch"), tip: 85.0, about: word!("The usual one, for everything that leaves it room"), line: &[(0.0, 0.0), (6.5, 7.1), (6.5, TALL), (-6.5, TALL), (-6.5, 7.1)] },
    Punch { id: "goose", name: word!("Gooseneck punch"), tip: 85.0, about: word!("It steps back, so that a side that is bent already has room"), line: &[(0.0, 0.0), (4.0, 4.4), (4.0, 11.0), (-15.0, 32.0), (-15.0, 62.0), (6.5, 84.0), (6.5, TALL), (-6.5, TALL), (-35.0, 70.0), (-35.0, 39.0)] },
    Punch { id: "deep", name: word!("Deep gooseneck punch"), tip: 85.0, about: word!("For long sides that reach back over the sheet"), line: &[(0.0, 0.0), (3.0, 3.3), (3.0, 7.0), (-30.0, 52.0), (-30.0, 88.0), (-20.0, TALL), (-50.0, TALL), (-57.0, 92.0), (-57.0, 64.0)] },
    Punch { id: "acute", name: word!("Acute punch"), tip: 30.0, about: word!("For bends that go further than a right angle, and before a hem is pressed flat"), line: &[(0.0, 0.0), (6.5, 24.3), (6.5, TALL), (-6.5, TALL), (-6.5, 24.3)] },
];
/// How far the holder of the upper tool is above its tip, and how high the lower tool is.
pub const TALL: f64 = 105.0;
pub const UNDER: f64 = 80.0;
/// How high the windows of a punch begin, how long one may be, and how much of the punch has to stay.
const SILL: f64 = 25.0;
const OPEN: f64 = 150.0;
const STAYS: f64 = 0.4;
/// Half of how wide the holder and the beam above it are, and the table below.
const HOLDER: f64 = 25.0;
const BEAM: f64 = 40.0;
const TABLE: f64 = 45.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Thing { Punch, Beam, Die, Table }
impl Thing { pub fn name(self) -> Said { match self { Thing::Punch => say!("the upper tool"), Thing::Beam => say!("the beam of the press"), Thing::Die => say!("the lower tool"), Thing::Table => say!("the table of the press") } } }

/// One stroke of the press.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    /// What is bent by it: more than one if they lie in one line.
    pub bends: Vec<usize>,
    /// The same as numbers of the sheet whose bends are taken apart, see [`apart`], and as faces of the body.
    pub parts: Vec<usize>, pub faces: Vec<usize>,
    /// Which of [`PUNCHES`], and whether it looks to the other side.
    pub punch: usize, pub back: bool,
    /// Where along the bend it needs windows, for sides that stand across it: how long each is.
    pub windows: Vec<f64>,
    /// The pieces of the upper tool, along the bend from where the first line of it begins.
    pub pieces: Vec<(f64, f64)>,
    /// The opening of the lower tool.
    pub die: f64,
    /// The sheet is turned over before, and turned round by so many degrees.
    pub over: bool, pub spin: f64,
    /// Where it leans on: how far the stop at the back is from the bend. `None` if nothing flat is left to lean on.
    pub stop: Option<f64>,
    /// What gets in the way, with the face of the body and at how much of the bend.
    pub hits: Vec<(Thing, usize, f64)>,
    /// It is pressed flat afterwards, for no tool reaches so far.
    pub flat: bool,
}
/// All strokes, from the flat sheet to the part.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Plan { pub strokes: Vec<Stroke> }
impl Plan {
    pub fn fits(&self) -> bool { self.strokes.iter().all(|s| s.hits.is_empty()) }
    pub fn order(&self) -> Vec<usize> { self.strokes.iter().flat_map(|s| s.bends.iter().copied()).collect() }
    /// How many different upper tools it takes.
    pub fn tools(&self) -> usize { let mut p: Vec<usize> = self.strokes.iter().map(|s| s.punch).collect(); p.sort_unstable(); p.dedup(); p.len() }
    /// The warning of a stroke, in words.
    pub fn say(&self, i: usize) -> Option<Said> {
        let s = &self.strokes[i];
        let mut things: Vec<Thing> = s.hits.iter().map(|h| h.0).collect();
        things.sort_unstable(); things.dedup();
        if let Some(first) = things.first() {
            let all = if let [a, .., b] = things[..] { say!("{} and {}", a.name(), b.name()) } else { first.name() };
            return Some(match first {
                Thing::Punch => say!("The part runs into {all} here. Make this bend earlier, or the side that is in the way shorter"),
                Thing::Beam => say!("The part runs into {all} here. The side is higher than the tool. Bend it later"),
                _ => say!("The part runs into {all} here. A side hangs down here. Bend it later"),
            });
        }
        if s.stop.is_none() { return Some(say!("No straight edge is left to lean against the stop at the back. Mark the line on the sheet first")); }
        None
    }
}
/// How hard the press has to push, in kilonewtons, for a bend of this length. The usual rule for bending over an open die.
pub fn force(t: f64, v: f64, long: f64, strength: f64) -> f64 { 1.42 * strength * t * t * long / v / 1000.0 }

/// What is known of a line of bends once: where it lies in the flat sheet and what is on its sides. Several bends lie in one line, and go in
/// one stroke, until one `between` them is made; after that each goes by itself (`parts`).
struct Line { bends: Vec<usize>, mask: u64, between: u64, parts: Vec<usize>, mid: Point2, x: Vec2, y: Vec2, zones: Vec<usize>, spans: Vec<(f64, f64)>, long: f64 }
struct Bench<'a> { b: &'a Blank, /** How many of the lines hold all bends; behind them are the parts. */ whole: usize, lines: Vec<Line>, near: Vec<Vec<usize>> }
/// What one stroke comes to, apart from what was before it.
#[derive(Clone)]
struct Try { punch: usize, back: bool, windows: Vec<(f64, f64)>, hits: Vec<(Thing, usize, f64)>, stops: [Option<(f64, bool)>; 2] }

fn inside(p: &[Point2], q: Point2) -> bool { crate::metal::within(p, q) }
/// How near a stretch comes to a closed line; nothing if it lies in it.
fn gap(a: Point2, b: Point2, p: &[Point2]) -> f64 {
    if inside(p, a) || inside(p, b) { return 0.0; }
    let mut best = f64::INFINITY;
    for i in 0..p.len() {
        let (c, d) = (p[i], p[(i + 1) % p.len()]);
        let side = |u: Point2, v: Point2, w: Point2| (v - u).cross(w - u);
        if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 { return 0.0; }
        for q in [crate::metal::apart(a, b, c), crate::metal::apart(a, b, d), crate::metal::apart(c, d, a), crate::metal::apart(c, d, b)] { best = best.min(q); }
    }
    best
}

impl Line {
    /// How much of the tool each window takes.
    fn wide(&self, holes: &[(f64, f64)]) -> Vec<f64> { holes.iter().map(|h| self.spans.iter().map(|s| (h.1.min(s.1) - h.0.max(s.0)).max(0.0)).sum()).collect() }
    /// What is left of the tool beside them.
    fn pieces(&self, holes: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let mut out = vec![];
        for s in &self.spans { let mut at = s.0; for h in holes.iter().filter(|h| h.1 > s.0 && h.0 < s.1) { if h.0 > at { out.push((at, h.0)); } at = at.max(h.1); } if at < s.1 { out.push((at, s.1)); } }
        out
    }
}
impl<'a> Bench<'a> {
    fn new(b: &'a Blank) -> Self {
        let mut near = vec![vec![]; b.zones.len()];
        for (i, z) in b.zones.iter().enumerate() { if let Some(u) = z.hangs() { near[i].push(u); near[u].push(i); } }
        let root = |i: usize| { let mut z = b.zones.iter().position(|z| z.bend == Some(i)).unwrap_or(0); let mut v = vec![z]; while let Some(u) = b.zones[z].hangs() { v.push(u); z = u; } v };
        let mut groups: Vec<Vec<usize>> = vec![];
        for (i, q) in b.bends.iter().enumerate() {
            let a = q.at[0];
            let d = (a.1 - a.0).normalized().unwrap_or(Vec2::new(1.0, 0.0));
            let same = |j: usize| { let o = &b.bends[j]; o.up == q.up && (o.th - q.th).abs() < 1e-3 && (o.r - q.r).abs() < 1e-3 && [o.at[0].0, o.at[0].1].iter().all(|p| (*p - a.0).cross(d).abs() < 0.05) };
            match groups.iter_mut().find(|g| same(g[0])) { Some(g) => g.push(i), None => groups.push(vec![i]) }
        }
        let whole = groups.len();
        let singles: Vec<Vec<usize>> = groups.iter().filter(|g| g.len() > 1).flatten().map(|i| vec![*i]).collect();
        let mut at = whole;
        let parts: Vec<Vec<usize>> = groups.iter().map(|g| if g.len() > 1 { at += g.len(); (at - g.len()..at).collect() } else { vec![] }).collect();
        let lines = groups.into_iter().chain(singles).enumerate().map(|(n, g)| {
            let (p, r) = b.bends[g[0]].at[0];
            let x = (r - p).normalized().unwrap_or(Vec2::new(1.0, 0.0));
            let on = |v: Point2| (v - p).dot(x);
            let mut spans: Vec<(f64, f64)> = g.iter().flat_map(|i| &b.bends[*i].at).map(|l| { let (a, b) = (on(l.0), on(l.1)); (a.min(b), a.max(b)) }).collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            // one tool goes over what lies close together
            let mut all: Vec<(f64, f64)> = vec![];
            for s in spans { match all.last_mut().filter(|l| s.0 - l.1 < 8.0 * b.metal.t) { Some(l) => l.1 = l.1.max(s.1), None => all.push(s) } }
            let mut between = 0u64;
            let u = root(g[0]);
            for j in &g[1..] { let v = root(*j); for z in u.iter().filter(|z| !v.contains(z)).chain(v.iter().filter(|z| !u.contains(z))) { if let Some(k) = b.zones[*z].bend.filter(|k| !g.contains(k)) { between |= 1 << k; } } }
            Line { mask: g.iter().fold(0, |m, j| m | 1 << j), between, parts: parts.get(n).cloned().unwrap_or_default(), mid: p, x, y: x.perp(), zones: (0..b.zones.len()).filter(|z| b.zones[*z].bend.is_some_and(|k| g.contains(&k))).collect(), spans: all, long: g.iter().map(|i| b.bends[*i].long()).sum(), bends: g }
        }).collect();
        Self { b, whole, lines, near }
    }
    fn bend(&self, l: usize) -> &Bend { &self.b.bends[self.lines[l].bends[0]] }
    /// The strokes a line takes once `done` is bent.
    fn needs(&self, l: usize, done: u64) -> Vec<usize> { if self.lines[l].between & done == 0 { vec![l] } else { self.lines[l].parts.clone() } }
    /// The part while line `i` is at `k` of its way and `done` are finished, as pieces across the bend: where along it, both ends, and the zone.
    /// Across runs to the front, up to the upper tool. The inner side of the bend is at the height 0.
    fn cuts(&self, i: usize, done: u64, k: f64) -> Vec<(f64, Point2, Point2, usize)> {
        let (b, l) = (self.b, &self.lines[i]);
        let how = move |j: usize| if l.mask >> j & 1 == 1 { k } else if done >> j & 1 == 1 { 1.0 } else { 0.0 };
        let stands = b.stands(&how);
        let Some(&z0) = l.zones.first() else { return vec![] };
        let up = if self.bend(i).up { 1.0 } else { -1.0 };
        let t = b.metal.t;
        let skin = if self.bend(i).up { 0.0 } else { -t };
        let o = b.place(z0, &stands[z0], &how, l.mid, skin);
        let w = b.normal(z0, &stands[z0], &how, l.mid) * up;
        let e = b.way(z0, &stands[z0], &how, l.mid, l.x);
        let v = w.cross(e) * up;
        let local = |p: Vec3| { let d = p - o; (d.dot(e), Vec2::new(d.dot(v), d.dot(w))) };
        // every zone as flat pieces, half way through the sheet
        let mut out = vec![];
        for (zi, z) in b.zones.iter().enumerate() {
            let n = z.bend.map_or(1, |q| (b.bends[q].th.abs() * how(q) / 0.35).ceil().max(1.0) as usize);
            let (from, way, _) = z.across();
            let long = b.long(z);
            for s in 0..n {
                let rings: Vec<Vec<Point2>> = z.rings.iter().map(|r| if n == 1 { r.clone() } else { let r = half(r, from + way * (long * s as f64 / n as f64), way); half(&r, from + way * (long * (s + 1) as f64 / n as f64), -way) }).filter(|r| r.len() > 2 && area(r).abs() > 1e-9).collect();
                let pts: Vec<Vec<(f64, Point2)>> = rings.iter().map(|r| r.iter().map(|p| local(b.place(zi, &stands[zi], &how, *p, -0.5 * t))).collect()).collect();
                let (lo, hi) = pts.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p.0), a.1.max(p.0)));
                if !lo.is_finite() { continue; }
                if hi - lo < 1e-6 { continue; }
                // where the section is looked at: close to both ends of it, close to the ends of the tool, and between
                let mut at = vec![lo + 0.02 * (hi - lo), 0.5 * (lo + hi), hi - 0.02 * (hi - lo)];
                for p in &l.spans { for q in [p.0 + 0.6, p.1 - 0.6, 0.5 * (p.0 + p.1), p.0 + 0.25 * (p.1 - p.0), p.0 + 0.75 * (p.1 - p.0)] { if q > lo && q < hi { at.push(q); } } }
                for u in at {
                    let mut x: Vec<Point2> = vec![];
                    for r in &pts { for j in 0..r.len() { let (a, c) = (r[j], r[(j + 1) % r.len()]); if (a.0 > u) != (c.0 > u) { x.push(a.1 + (c.1 - a.1) * ((u - a.0) / (c.0 - a.0))); } } }
                    if x.len() < 2 { continue; }
                    // all of them lie in one line
                    let far = (x[0], *x.iter().max_by(|a, b| a.dist(x[0]).total_cmp(&b.dist(x[0]))).unwrap_or(&x[0]));
                    let d = (far.1 - far.0).normalized().unwrap_or(Vec2::new(1.0, 0.0));
                    x.sort_by(|a, b| a.dot(d).total_cmp(&b.dot(d)));
                    for c in x.chunks_exact(2) { out.push((u, c[0], c[1], zi)); }
                }
            }
        }
        out
    }
    /// The straight edges that the sheet can lean on, to both sides of a bend: how far away, and whether it is an edge that runs along the bend.
    fn stops(&self, i: usize, done: u64) -> [Option<(f64, bool)>; 2] {
        let (b, l) = (self.b, &self.lines[i]);
        [1.0, -1.0].map(|s| {
            let on = |p: Point2| (p - l.mid).dot(l.y) * s;
            let mut seen: Vec<usize> = l.zones.iter().flat_map(|z| &self.near[*z]).copied().filter(|z| !l.zones.contains(z)).filter(|z| { let r = &b.zones[*z].rings[0]; r.iter().map(|p| on(*p)).sum::<f64>() > 0.0 }).collect();
            let mut k = 0;
            while k < seen.len() { for n in &self.near[seen[k]] { if !seen.contains(n) && !l.zones.contains(n) && b.zones[*n].bend.is_none_or(|q| done >> q & 1 == 0) { seen.push(*n); } } k += 1; }
            let pts = || seen.iter().filter(|z| b.zones[**z].bend.is_none()).flat_map(|z| { let r = &b.zones[*z].rings[0]; (0..r.len()).map(move |j| (r[j], r[(j + 1) % r.len()])) });
            let far = pts().map(|p| on(p.0)).fold(0.0, f64::max);
            if far < 1e-6 { return None; }
            // an edge where a side stands up already is none
            let taken = |p: Point2, q: Point2| b.bends.iter().enumerate().any(|(j, c)| l.mask >> j & 1 == 0 && done >> j & 1 == 1 && c.at.iter().any(|m| { let d = (q - p).normalized().unwrap_or(l.x); let w = (m.1 - m.0).normalized().unwrap_or(l.x); d.cross(w).abs() < 1e-3 && (m.0 - p).dot(d.perp()).abs() < 0.5 * c.takes + 1e-3 && { let (x, y) = ((m.0 - p).dot(d), (m.1 - p).dot(d)); x.min(y) < p.dist(q) && x.max(y) > 0.0 } }));
            let best = pts().filter(|(p, q)| (on(*p) - on(*q)).abs() < 1e-3 && p.dist(*q) > 5.0 && on(*p) > 0.5 * self.bend(i).takes + 1e-3 && !taken(*p, *q)).map(|p| on(p.0)).fold(0.0, f64::max);
            if best > 0.0 { Some((best, best > far - 1e-3)) } else { None }
        })
    }
    /// The best tool for a stroke, and what is in its way.
    fn stroke(&self, i: usize, done: u64, only: Option<usize>) -> Try {
        let b = self.b;
        let (q, l, t) = (self.bend(i), &self.lines[i], b.metal.t);
        // further than this it is pressed flat
        let most = 0.83 * PI;
        let end = (q.th.abs().min(most)) / q.th.abs().max(1e-9);
        let steps: Vec<f64> = [0.02, 0.35, 0.6, 0.8, 1.0].iter().map(|k| k * end).collect();
        let v = die(t, q.r).0;
        let cuts: Vec<(f64, Vec<(f64, Point2, Point2, usize)>)> = steps.iter().map(|k| (*k, self.cuts(i, done, *k))).collect();
        let free = 0.5 * t - 0.15 * t.min(1.0);
        let close: Vec<usize> = l.zones.iter().flat_map(|z| self.near[*z].iter().copied().chain([*z])).collect();
        let in_tool = |u: f64| l.spans.iter().any(|s| u > s.0 + 0.5 && u < s.1 - 0.5);
        let boxed = |x0: f64, x1: f64, y0: f64, y1: f64| [Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)];
        // the press itself, whatever the tool
        let mut always = vec![];
        for (k, c) in &cuts {
            // both sides lean on the edges of the lower tool: how deep it stands then
            let h = 0.5 * q.th.abs() * k;
            let down = c.iter().filter(|(_, a, z, zone)| close.contains(zone) && !l.zones.contains(zone) && (a.x - z.x).abs() > 1e-6).map(|(_, a, z, _)| { let x = 0.5 * v * (a.x + z.x).signum(); a.y + (z.y - a.y) * (x - a.x) / (z.x - a.x) }).fold(f64::INFINITY, f64::min);
            let down = if down.is_finite() { down } else { -0.5 * t + 0.5 * v * h.tan() } - 0.5 * t / h.cos();
            let things = [(Thing::Beam, boxed(-HOLDER, HOLDER, TALL, TALL + 60.0), true), (Thing::Beam, boxed(-BEAM, BEAM, TALL + 60.0, 3000.0), true), (Thing::Die, boxed(-0.5 * v - 7.0, 0.5 * v + 7.0, down - UNDER, down), false), (Thing::Table, boxed(-TABLE, TABLE, down - 2000.0, down - UNDER), true)];
            for (u, a, z, zone) in c {
                let leans = close.contains(zone);
                for (what, p, wide) in &things {
                    if !wide && !in_tool(*u) || leans && *what != Thing::Beam { continue; }
                    let r = gap(*a, *z, p);
                    if r < free && !always.iter().any(|h: &(Thing, usize, f64)| h.0 == *what && h.1 == *zone) { always.push((*what, *zone, *k)); }
                }
            }
        }
        // the angle between both sides at the end
        let open = 180.0 - (q.th.abs() * end).to_degrees();
        let mut best: Option<Try> = None;
        'all: for windows in [false, true] { for (n, p) in PUNCHES.iter().enumerate() {
            if only.is_some_and(|o| o != n) || p.tip > open + 1e-6 && only.is_none() { continue; }
            for back in [false, true] {
                if back && !matches!(p.id, "goose" | "deep") { continue; }
                let line: Vec<Point2> = p.line.iter().map(|q| Vec2::new(if back { -q.0 } else { q.0 }, q.1)).collect();
                let low = half(&line, Vec2::new(0.0, SILL), Vec2::new(0.0, -1.0));
                let mut hits = always.clone();
                let mut holes: Vec<(f64, f64)> = vec![];
                if p.tip > open + 1e-6 { hits.push((Thing::Punch, l.zones[0], end)); }
                for (k, c) in &cuts { for (u, a, z, zone) in c {
                    if !in_tool(*u) || l.zones.contains(zone) { continue; }
                    // what is bent lies against the tip
                    let (mut a, mut z) = (*a, *z);
                    if close.contains(zone) {
                        let near = 4.0 * (q.r + t);
                        if a.norm().max(z.norm()) < near { continue; }
                        let d = (z - a).normalized().unwrap_or(Vec2::new(1.0, 0.0));
                        if a.norm() < near { a = a + d * (near - a.norm()); }
                        if z.norm() < near { z = z - d * (near - z.norm()); }
                    }
                    if gap(a, z, &line) >= free { continue; }
                    if windows && !close.contains(zone) && gap(a, z, &low) >= free {
                        let (lo, hi) = c.iter().filter(|q| q.3 == *zone).fold((f64::INFINITY, f64::NEG_INFINITY), |m, q| (m.0.min(q.0), m.1.max(q.0)));
                        holes.push((lo - 3.0, hi + 3.0));
                    } else if !hits.iter().any(|h| h.0 == Thing::Punch && h.1 == *zone) { hits.push((Thing::Punch, *zone, *k)); }
                } }
                holes.sort_by(|a, b| a.0.total_cmp(&b.0));
                holes.dedup_by(|b, a| if b.0 <= a.1 { a.1 = a.1.max(b.1); true } else { false });
                let wide = l.wide(&holes);
                if wide.iter().any(|h| *h > OPEN) || wide.iter().sum::<f64>() > (1.0 - STAYS) * l.long { continue; }
                if best.as_ref().is_none_or(|b| hits.len() < b.hits.len()) { best = Some(Try { punch: n, back, windows: holes, hits, stops: [None; 2] }); }
                if best.as_ref().is_some_and(|b| b.hits.is_empty()) { break 'all; }
            }
        } }
        let mut best = best.unwrap_or(Try { punch: 0, back: false, windows: vec![], hits: always, stops: [None; 2] });
        best.stops = self.stops(i, done);
        for h in &mut best.hits { h.1 = b.zones[h.1].face; }
        best
    }
    /// How the sheet lies for a stroke: which way is up, and the direction that looks to the back.
    fn lies(&self, i: usize, side: usize) -> (bool, Vec2) { let y = self.lines[i].y * if side == 0 { 1.0 } else { -1.0 }; (self.bend(i).up, y) }
    fn turn(&self, a: (bool, Vec2), b: (bool, Vec2)) -> (bool, f64) { (a.0 != b.0, (a.1.cross(b.1)).atan2(a.1.dot(b.1)).to_degrees().abs()) }
    /// What a stroke costs by itself.
    fn cost(&self, t: &Try, side: usize) -> f64 {
        let size = self.b.size.norm().max(1e-9);
        1000.0 * t.hits.len() as f64 + [0.0, 0.6, 1.2, 0.3][t.punch] + if t.windows.is_empty() { 0.0 } else { 2.0 } + match t.stops[side] { None => 6.0, Some((d, last)) => 0.5 * d / size + if last { 0.0 } else { 1.0 } }
    }
}
fn half(p: &[Point2], o: Point2, n: Vec2) -> Vec<Point2> {
    let mut out = Vec::with_capacity(p.len() + 2);
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (x, y) = ((a - o).dot(n), (b - o).dot(n));
        if x >= 0.0 { out.push(a); }
        if x > 0.0 && y < 0.0 || x < 0.0 && y > 0.0 { out.push(a + (b - a) * (x / (x - y))); }
    }
    out
}

/// So many ways are followed at once. With up to seven bends that is every one of them.
const WIDE: usize = 96;
/// The most bends an order is looked for.
pub const MOST: usize = 60;

/// The way a punch is known by in a file.
pub fn punch(id: &str) -> Option<usize> { PUNCHES.iter().position(|p| p.id == id) }

impl Punch { /** Its outline across the bend, with the tip at 0, 0. */ pub fn outline(&self, back: bool) -> Vec<Point2> { self.line.iter().map(|q| Vec2::new(if back { -q.0 } else { q.0 }, q.1)).collect() } }
/// Where a sheet stands in the press while a stroke is made: the place where the tip of the upper tool touches it, the way along the bend, the way
/// to the front and the way up, and how far below the tip the lower tool begins.
#[derive(Clone, Copy, Debug)]
pub struct Pose { pub o: Vec3, pub x: Vec3, pub y: Vec3, pub z: Vec3, pub low: f64 }
/// The sheet with its bends [`apart`]. `done` are the numbers of those that are finished, `k` how far this one is.
pub fn pose(b: &Blank, s: &Stroke, done: &[usize], k: f64) -> Option<Pose> {
    let how = |j: usize| if s.parts.contains(&j) { k } else if done.contains(&j) { 1.0 } else { 0.0 };
    let q = b.bends.get(*s.parts.first()?)?;
    let (from, to) = *q.at.first()?;
    let z0 = b.zones.iter().position(|z| z.bend == s.parts.first().copied())?;
    let st = b.stands(&how);
    let (up, t) = (if q.up { 1.0 } else { -1.0 }, b.metal.t);
    let o = b.place(z0, &st[z0], &how, from, if q.up { 0.0 } else { -t });
    let z = b.normal(z0, &st[z0], &how, from) * up;
    let x = b.way(z0, &st[z0], &how, from, (to - from).normalized()?);
    // both sides lean on the edges of the lower tool
    let h = 0.5 * q.th.abs() * k;
    let low = if h < 1e-3 { -t } else { let r = (q.long_of(t) / (2.0 * h) - q.k * t).max(0.0); ((0.5 * s.die) * h.sin() + r * h.cos() - r - t) / h.cos() };
    Some(Pose { o, x, y: z.cross(x) * up, z, low: low.min(0.5 * s.die * h.tan()) })
}

fn able(b: &Blank) -> bool { !b.bends.is_empty() && b.bends.len() <= MOST && b.bends.iter().all(|q| !q.at.is_empty()) }
/// The same sheet where every bend is by itself. What lies in one line is one bend elsewhere; here it may have to go one after the other.
/// With it, which bend of the sheet each was.
pub fn apart(b: &Blank) -> (Blank, Vec<usize>) {
    let mut out = b.clone();
    let mut of: Vec<usize> = vec![];
    let mut all: Vec<Bend> = vec![];
    let mut home = vec![usize::MAX; b.zones.len()];
    let mut nth = vec![0; b.bends.len()];
    for (i, z) in b.zones.iter().enumerate() {
        let Some(k) = z.bend else { continue };
        let q = &b.bends[k];
        if let Some(u) = z.hangs().filter(|u| b.zones[*u].bend == Some(k)) { home[i] = home[u]; if q.r > 0.0 { all[home[u]].faces.push(z.face); } } else {
            home[i] = all.len();
            of.push(k);
            all.push(Bend { at: vec![], faces: if q.r > 0.0 { vec![z.face] } else { q.faces.get(nth[k]).copied().into_iter().collect() }, ..q.clone() });
            if q.r == 0.0 { all[home[i]].at.extend(q.at.get(nth[k])); }
            nth[k] += 1;
        }
        out.zones[i].bend = Some(home[i]);
    }
    for (k, q) in b.bends.iter().enumerate().filter(|q| q.1.r > 0.0) { for l in &q.at {
        let m = l.0 + (l.1 - l.0) * 0.5;
        // where a bend goes on in a second face the line may lie on the seam
        let Some(i) = (0..b.zones.len()).filter(|i| b.zones[*i].bend == Some(k)).min_by(|x, y| { let d = |i: usize| gap(m, m, &b.zones[i].rings[0]); d(*x).total_cmp(&d(*y)) }) else { continue };
        all[home[i]].at.push(*l);
    } }
    // a bend that is nothing but holes in its middle still has a place
    for (i, q) in all.iter_mut().enumerate() { if q.at.is_empty() { q.at.extend(b.bends[of[i]].at.first()); } }
    out.bends = all;
    (out, of)
}
/// Finds an order in which nothing is in the way, with little turning and few tools. If there is none, the one with the fewest places in the way.
pub fn order(b: &Blank, only: Option<usize>) -> Plan {
    let (b, of) = apart(b);
    if !able(&b) { return Plan::default(); }
    let bench = Bench::new(&b);
    let n = bench.whole;
    let longest = bench.lines[..n].iter().map(|l| l.long).fold(1e-9, f64::max);
    // short ones first, for what is long goes round the part
    let early = |i: usize, left: usize| 0.05 * bench.lines[i].long / longest * (n - left) as f64;
    // the row goes from the end: which line, and which side is at the back
    #[derive(Clone)]
    struct Way { done: u64, cost: f64, last: Option<(bool, Vec2, usize)>, row: Vec<(usize, usize)> }
    let all = bench.lines[..n].iter().fold(0, |m, l| m | l.mask);
    let mut tries: HashMap<(u64, usize), Try> = HashMap::new();
    let mut ways = vec![Way { done: all, cost: 0.0, last: None, row: vec![] }];
    for left in (0..n).rev() {
        // everything that one line more takes, in parts where it has to be
        let steps = |done: u64| (0..n).filter(|i| done & bench.lines[*i].mask != 0).map(|i| { let mut d = done; let v: Vec<(u64, usize)> = bench.needs(i, done & !bench.lines[i].mask).into_iter().map(|k| { d &= !bench.lines[k].mask; (d, k) }).collect(); (i, v) }).collect::<Vec<_>>();
        let mut want: Vec<(u64, usize)> = ways.iter().flat_map(|w| steps(w.done)).flat_map(|s| s.1).filter(|k| !tries.contains_key(k)).collect();
        want.sort_unstable(); want.dedup();
        let got: Vec<_> = want.into_par_iter().map(|(d, i)| ((d, i), bench.stroke(i, d, only))).collect();
        tries.extend(got);
        let mut next: HashMap<(u64, usize, usize), Way> = HashMap::new();
        for w in &ways { for (i, v) in steps(w.done) { for side in 0..2 {
            let mut w = Way { cost: w.cost + early(i, left) + 2.0 * (v.len() - 1) as f64, ..w.clone() };
            for (d, k) in &v {
                let t = &tries[&(*d, *k)];
                let lies = bench.lies(*k, side);
                w.cost += bench.cost(t, side);
                if let Some((up, y, p)) = w.last { let (over, spin) = bench.turn(lies, (up, y)); w.cost += if over { 1.5 } else { 0.0 } + if spin > 1.0 { 1.0 } else { 0.0 } + if p != t.punch { 1.0 } else { 0.0 }; }
                w.last = Some((lies.0, lies.1, t.punch));
                w.row.push((*k, side));
                w.done = *d;
            }
            let old = next.get(&(w.done, i, side));
            if old.is_none_or(|o| w.cost < o.cost - 1e-12) { next.insert((w.done, i, side), w); }
        } } }
        ways = next.into_values().collect();
        ways.sort_by(|a, b| a.cost.total_cmp(&b.cost).then_with(|| a.row.cmp(&b.row)));
        ways.truncate(WIDE);
    }
    let Some(best) = ways.into_iter().next() else { return Plan::default() };
    bench.told(best.row.into_iter().rev().map(|(i, s)| (i, Some(s))).collect(), only, &tries, &of)
}
/// Goes through an order that somebody chose, as faces of the body. Bends that it does not name come last. Those in one line go together at the first of them.
pub fn follow(b: &Blank, order: &[usize], only: Option<usize>) -> Plan {
    let (b, of) = apart(b);
    if !able(&b) { return Plan::default(); }
    let bench = Bench::new(&b);
    let mut done = 0u64;
    let mut row = vec![];
    for i in order.iter().filter_map(|f| b.bends.iter().position(|q| q.faces.contains(f))).chain(0..b.bends.len()) {
        if done >> i & 1 == 1 { continue; }
        let Some(l) = bench.lines[..bench.whole].iter().position(|l| l.mask >> i & 1 == 1) else { continue };
        let l = if bench.lines[l].between & done == 0 { l } else { bench.lines.iter().position(|q| q.bends == [i]).unwrap_or(l) };
        done |= bench.lines[l].mask;
        row.push((l, None));
    }
    bench.told(row, only, &HashMap::new(), &of)
}
impl Bench<'_> {
    fn told(&self, row: Vec<(usize, Option<usize>)>, only: Option<usize>, had: &HashMap<(u64, usize), Try>, of: &[usize]) -> Plan {
        let t = self.b.metal.t;
        let mut done = 0u64;
        let mut before = vec![];
        for (i, _) in &row { before.push(done); done |= self.lines[*i].mask; }
        let all: Vec<Try> = row.par_iter().zip(&before).map(|((i, _), d)| had.get(&(*d, *i)).cloned().unwrap_or_else(|| self.stroke(*i, *d, only))).collect();
        let mut last: Option<(bool, Vec2)> = None;
        let mut strokes = vec![];
        for ((i, side), q) in row.into_iter().zip(all) {
            let side = side.unwrap_or_else(|| { let c = |s: usize| self.cost(&q, s) + last.map_or(0.0, |l| if self.turn(l, self.lies(i, s)).1 > 1.0 { 1.0 } else { 0.0 }); usize::from(c(1) < c(0)) });
            let lies = self.lies(i, side);
            let (over, spin) = last.map_or((!lies.0, 0.0), |l| self.turn(l, lies));
            last = Some(lies);
            let parts = self.lines[i].bends.clone();
            let mut bends: Vec<usize> = parts.iter().map(|p| of[*p]).collect();
            bends.sort_unstable(); bends.dedup();
            strokes.push(Stroke { bends, faces: parts.iter().flat_map(|p| self.b.bends[*p].faces.iter().copied()).collect(), parts, punch: q.punch, back: q.back, windows: self.lines[i].wide(&q.windows), pieces: self.lines[i].pieces(&q.windows), die: die(t, self.bend(i).r).0, over, spin: if spin < 1.0 { 0.0 } else { spin.round() }, stop: q.stops[side].map(|s| s.0), hits: q.hits, flat: self.bend(i).th.abs() > 0.83 * PI });
        }
        Plan { strokes }
    }
}

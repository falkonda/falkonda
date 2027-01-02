//! What a workshop sees in a solid: holes with their seats and tips, shafts, rounds, chamfers, holes on a circle, and what looks the
//! same on both sides.

use crate::known::{Line, NONE, Solid};
use crate::solid::{Bend, Curve, Sits, Thread};
use crate::tools::Map;
use kern_math::Vec3;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

/// Sizes closer together than this are equal on paper.
pub(crate) const SAME: f64 = 1e-4;

/// Faces that together lie on one round surface.
#[derive(Clone, Debug)]
pub(crate) struct Wall {
    pub faces: Vec<u32>,
    pub sits: Sits,
    pub hollow: bool,
    /// The axis: its place nearest to the origin, its direction, and from where to where the wall reaches along it.
    pub o: Vec3,
    pub axis: Vec3,
    pub lo: f64,
    pub hi: f64,
    /// How much of a turn it covers, and from which angle on (against [`crate::outline::across`]).
    pub sweep: f64,
    pub from: f64,
    /// Of a ring only the inner side is there, or only the outer one.
    pub inner: bool,
}

/// A part of a hole, from the mouth inwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Step {
    pub wall: usize,
    /// The diameter where it begins and where it ends, and how deep below the mouth that is.
    pub d: f64,
    pub e: f64,
    pub from: f64,
    pub to: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Hole {
    /// The middle of its mouth.
    pub o: Vec3,
    /// Leads out of the mouth.
    pub axis: Vec3,
    pub steps: Vec<Step>,
    pub through: bool,
    pub thread: Option<Thread>,
}

/// Round walls one after the other on one axis, on the outside of a body.
#[derive(Clone, Debug)]
pub(crate) struct Shaft { pub o: Vec3, pub axis: Vec3, pub walls: Vec<usize> }

/// An edge that was rounded, inside or outside.
#[derive(Clone, Debug)]
pub(crate) struct Round { pub wall: usize, pub r: f64, pub hollow: bool, pub touch: Vec<u32> }

/// An edge that was cut off: how far it goes back on both sides, and the angle to the first.
#[derive(Clone, Debug)]
pub(crate) struct Bevel { pub face: u32, pub size: f64, pub angle: f64, /** Along the edge, or the axis of a round one. */ pub axis: Vec3 }

/// Two half round walls that face each other, with flat ones between them: an oblong hole, or a bar with round ends.
#[derive(Clone, Debug)]
pub(crate) struct Slot { pub walls: [usize; 2], pub o: [Vec3; 2], pub axis: Vec3, pub r: f64, pub hollow: bool, pub through: bool }

/// Equal holes that lie evenly on a circle.
#[derive(Clone, Debug)]
pub(crate) struct Ring { pub holes: Vec<usize>, pub o: Vec3, pub axis: Vec3, pub r: f64 }

#[derive(Clone, Debug, Default)]
pub(crate) struct Features {
    pub walls: Vec<Wall>,
    /// The wall a face belongs to.
    pub of: Vec<u32>,
    pub holes: Vec<Hole>,
    pub shafts: Vec<Shaft>,
    pub rounds: Vec<Round>,
    pub bevels: Vec<Bevel>,
    pub slots: Vec<Slot>,
    pub rings: Vec<Ring>,
    /// The axis nearly everything turns about, for a part from a lathe.
    pub turned: Option<(Vec3, Vec3)>,
    /// Along which of the three main directions it is the same on both sides.
    pub even: [bool; 3],
}

impl Wall {
    /// Its radius at a place along the axis.
    pub(crate) fn r(&self, at: f64) -> f64 { match self.sits { Sits::Cone { tip, half, .. } => (at - tip.dot(self.axis)).abs() * half.tan(), Sits::Cylinder { r, .. } | Sits::Sphere { r, .. } => r, Sits::Torus { o, major, minor, .. } => { let h = at - o.dot(self.axis); let x = (minor * minor - h * h).max(0.0).sqrt(); if self.inner { major - x } else { major + x } } _ => 0.0 } }
    pub(crate) fn full(&self) -> bool { self.sweep >= TAU - 1e-6 }
    pub(crate) fn at(&self, h: f64) -> Vec3 { self.o + self.axis * h }
    pub(crate) fn mid(&self) -> Vec3 { self.at(0.5 * (self.lo + self.hi)) }
    /// Where along the axis the middle of a ball lies.
    pub(crate) fn sits_mid(&self) -> f64 { match self.sits { Sits::Sphere { o, .. } | Sits::Torus { o, .. } => o.dot(self.axis), _ => 0.5 * (self.lo + self.hi) } }
    fn is_cylinder(&self) -> bool { matches!(self.sits, Sits::Cylinder { .. }) }
    fn is_cone(&self) -> bool { matches!(self.sits, Sits::Cone { .. }) }
}

/// The same line always gets the same direction and the same place.
pub(crate) fn plain_axis(o: Vec3, d: Vec3) -> (Vec3, Vec3) {
    let s = [d.z, d.x, d.y].into_iter().find(|x| x.abs() > 1e-7).unwrap_or(1.0);
    let d = if s < 0.0 { -d } else { d };
    (o - d * o.dot(d), d)
}
pub(crate) fn coaxial(a: (Vec3, Vec3), b: (Vec3, Vec3), e: f64) -> bool { a.1.cross(b.1).norm() < 1e-6 && (b.0 - a.0).cross(a.1).norm() < e }

/// Above zero if the material goes on around the corner, as at the floor of a pocket; below zero at an outer edge.
pub(crate) fn fold(s: &Solid, e: &Line) -> f64 {
    if e.rim || e.side[0] == 0.0 || e.side[1] == 0.0 { return 0.0; }
    let t = 0.37;
    let (p, d) = (e.space.at(t), e.space.speed(t));
    let n = [0, 1].map(|k| e.normal(s, k, t, p));
    (n[0].cross(d) * e.side[0]).normalized().map_or(0.0, |into| n[1].dot(into))
}

fn root(up: &mut [u32], mut i: u32) -> u32 { while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize]; } i }
fn join(up: &mut [u32], a: u32, b: u32) { let (a, b) = (root(up, a), root(up, b)); if a != b { up[a.max(b) as usize] = a.min(b); } }

fn walls(s: &Solid, size: f64) -> (Vec<Wall>, Vec<u32>) {
    let round = |f: u32| s.faces.get(f as usize).is_some_and(|f| !f.sits.is_plane() && f.sits.known() && !f.tris.is_empty());
    let mut up: Vec<u32> = (0..s.faces.len() as u32).collect();
    for e in &s.edges {
        let [a, b] = e.faces;
        if a != b && round(a) && round(b) && s.faces[a as usize].hollow == s.faces[b as usize].hollow && s.faces[a as usize].sits.same(&s.faces[b as usize].sits, 1e-6 * size) { join(&mut up, a, b); }
    }
    let (mut out, mut of): (Vec<Wall>, Vec<u32>) = (vec![], vec![NONE; s.faces.len()]);
    for f in 0..s.faces.len() as u32 {
        if !round(f) { continue; }
        let r = root(&mut up, f);
        if of[r as usize] == NONE { of[r as usize] = out.len() as u32; let k = &s.faces[r as usize]; out.push(Wall { faces: vec![], sits: k.sits, hollow: k.hollow, o: Vec3::ZERO, axis: Vec3::Z, lo: f64::INFINITY, hi: f64::NEG_INFINITY, sweep: 0.0, from: 0.0, inner: false }); }
        let w = of[r as usize];
        of[f as usize] = w;
        out[w as usize].faces.push(f);
    }
    for w in &mut out {
        let (o, d) = plain_axis(match w.sits { Sits::Sphere { o, .. } => o, s => s.axis().map_or(Vec3::ZERO, |a| a.0) }, w.sits.axis().map_or(Vec3::Z, |a| a.1));
        (w.o, w.axis) = (o, d);
        // how much of a turn, by degrees
        let (e, g) = crate::outline::across(d);
        let mut hit = [false; 360];
        let mut sides = (0, 0);
        for f in &w.faces {
            for t in &s.tri[s.faces[*f as usize].tris.clone()] {
                let p = t.p.map(|i| s.at[i as usize]);
                if let Sits::Torus { major, .. } = w.sits { if ((p[0] + p[1] + p[2]) / 3.0 - o).cross(d).norm() < major { sides.0 += 1 } else { sides.1 += 1 } }
                for p in p { let h = p.dot(d); (w.lo, w.hi) = (w.lo.min(h), w.hi.max(h)); }
                let a: Vec<f64> = p.iter().filter(|p| ((**p - o) - d * (**p - o).dot(d)).norm() > 1e-6 * size).map(|p| (*p - o).dot(g).atan2((*p - o).dot(e))).collect();
                let Some(first) = a.first() else { continue };
                let turn = |x: f64| { let y = (x - first).rem_euclid(TAU); if y > PI { y - TAU } else { y } };
                let (lo, hi) = a.iter().fold((0f64, 0f64), |b, x| (b.0.min(turn(*x)), b.1.max(turn(*x))));
                let (i, j) = (((first + lo).to_degrees() + 1e-6).floor() as i64, ((first + hi).to_degrees() - 1e-6).ceil() as i64);
                for k in i..j { hit[k.rem_euclid(360) as usize] = true; }
            }
        }
        w.inner = sides.1 == 0 && sides.0 > 0;
        let n = hit.iter().filter(|h| **h).count();
        if n == 360 { w.sweep = TAU; continue; }
        // the part that is there begins after the largest gap
        let (mut best, mut run) = ((0, 0), 0);
        for k in 0..720 { if hit[k % 360] { run = 0; } else { run += 1; if run > best.0 && run <= 360 { best = (run, k + 1); } } }
        (w.sweep, w.from) = (((360 - best.0) as f64).to_radians(), ((best.1 % 360) as f64).to_radians());
    }
    (out, of)
}

impl Features {
    pub(crate) fn of(s: &Solid) -> Self {
        let size = if s.bounds.is_empty() { return Self::default() } else { s.bounds.size().norm().max(1e-6) };
        let (walls, of) = walls(s, size);
        let tol = 1e-5 * size + 1e-6;
        let mut out = Self { of, ..Self::default() };
        let line = |w: &Wall| (w.o, w.axis);
        let other = |e: &Line, f: u32| if e.faces[0] == f { e.faces[1] } else { e.faces[0] };
        let wall_of = |f: u32| out.of.get(f as usize).copied().filter(|w| *w != NONE);
        let turns = |w: &Wall| matches!(w.sits, Sits::Cylinder { .. } | Sits::Cone { .. } | Sits::Torus { .. });

        // round walls on one axis that lead into each other, or that a ring between them joins; hollow ones and others by themselves
        let tube = |w: &Wall| w.is_cylinder() || w.is_cone();
        let beside = |i: usize| -> Vec<u32> {
            let w = &walls[i];
            let mut out = vec![];
            for f in &w.faces { for e in &s.faces[*f as usize].edges {
                let g = other(&s.edges[*e as usize], *f);
                let mut take = |h: u32| if let Some(j) = wall_of(h) && j != i as u32 && !out.contains(&j) { let v = &walls[j as usize]; if if turns(v) { coaxial(line(w), line(v), tol) } else { (v.o - w.o).cross(w.axis).norm() < tol } { out.push(j); } };
                take(g);
                let Some(p) = s.faces.get(g as usize) else { continue };
                if let Sits::Plane { n, .. } = p.sits && n.cross(w.axis).norm() < 1e-6 {
                    for e in &p.edges { let e = &s.edges[*e as usize]; if matches!(e.curve, Curve::Circle { o, .. } if (o - w.o).cross(w.axis).norm() < tol) { take(other(e, g)); } }
                }
            } }
            out
        };
        let mut up: Vec<u32> = (0..walls.len() as u32).collect();
        for (i, w) in walls.iter().enumerate() {
            if !turns(w) { continue; }
            let near = beside(i);
            if tube(w) { for j in near { let v = &walls[j as usize]; if v.hollow == w.hollow && !matches!(v.sits, Sits::Torus { .. }) { join(&mut up, i as u32, j); } } continue; }
            // a round between two of them belongs to neither side by itself: it goes with what it joins
            for hollow in [false, true] { let l: Vec<u32> = near.iter().copied().filter(|j| tube(&walls[*j as usize]) && walls[*j as usize].hollow == hollow).collect(); for j in l.iter().skip(1) { join(&mut up, l[0], *j); } }
            let l: Vec<u32> = near.iter().copied().filter(|j| tube(&walls[*j as usize])).collect();
            if let Some(j) = l.first() && l.iter().all(|k| walls[*k as usize].hollow == walls[*j as usize].hollow) { join(&mut up, i as u32, *j); }
        }
        let mut chains: Vec<Vec<usize>> = vec![];
        let mut no: Map<u32, usize> = Map::default();
        for i in 0..walls.len() { let r = root(&mut up, i as u32); let k = *no.entry(r).or_insert_with(|| { chains.push(vec![]); chains.len() - 1 }); chains[k].push(i); }

        for mut c in chains {
            if !c.iter().any(|i| walls[*i].full() && turns(&walls[*i])) { continue; }
            c.sort_by(|a, b| (walls[*a].lo + walls[*a].hi).total_cmp(&(walls[*b].lo + walls[*b].hi)));
            let first = &walls[*c.iter().find(|i| tube(&walls[**i])).or_else(|| c.iter().find(|i| turns(&walls[**i]))).unwrap_or(&c[0])];
            let (o, axis) = (first.o, first.axis);
            if !first.hollow { out.shafts.push(Shaft { o, axis, walls: c }); continue; }
            if !tube(first) { continue; }
            // whether a hole is open at an end tells the edge there: at a mouth the material ends, at a floor it goes on
            let open = |i: usize, up: bool| -> bool {
                let w = &walls[i];
                let end = if up { w.hi } else { w.lo };
                if w.is_cone() && w.r(end) < 1e-3 * size.min(1.0) { return false; }
                let m = 0.5 * (w.lo + w.hi);
                let mut sum = 0.0;
                for f in &w.faces { for e in &s.faces[*f as usize].edges {
                    let e = &s.edges[*e as usize];
                    let g = other(e, *f);
                    if g == *f || w.faces.contains(&g) || e.bend == Bend::Seam { continue; }
                    let at = (0..8).map(|k| e.space.at(k as f64 / 8.0).dot(axis)).sum::<f64>() / 8.0;
                    if (at > m) == up { sum += fold(s, e).signum() * e.space.at(0.0).dist(e.space.at(0.4)); if e.bend == Bend::Smooth { sum += 1.0; } }
                } }
                sum < 0.0
            };
            let (a, b) = (open(c[0], false), open(c[c.len() - 1], true));
            if !a && !b { continue; }
            let (ra, rb) = (walls[c[0]].r(walls[c[0]].lo), walls[c[c.len() - 1]].r(walls[c[c.len() - 1]].hi));
            let toward = |d: Vec3| d.dot(Vec3::new(0.1, -0.2, 1.0));
            let from_top = if a && b { if (ra - rb).abs() > SAME { rb > ra } else { toward(axis) > 0.0 } } else { b };
            if from_top { c.reverse(); }
            let (d, mouth) = if from_top { (axis, walls[c[0]].hi) } else { (-axis, -walls[c[0]].lo) };
            let steps: Vec<Step> = c.iter().filter(|i| turns(&walls[**i])).map(|i| {
                let w = &walls[*i];
                let (x, y) = if from_top { (w.hi, w.lo) } else { (w.lo, w.hi) };
                let deep = |h: f64| (mouth - h * d.dot(axis)).max(0.0);
                Step { wall: *i, d: 2.0 * w.r(x), e: 2.0 * w.r(y), from: deep(x), to: deep(y) }
            }).collect();
            let thread = c.iter().flat_map(|i| &walls[*i].faces).find_map(|f| s.faces[*f as usize].thread.clone());
            out.holes.push(Hole { o: o + d * mouth, axis: d, steps, through: a && b, thread });
        }
        out.holes.sort_by(|a, b| a.steps.first().map(|s| s.wall).cmp(&b.steps.first().map(|s| s.wall)));

        // edges that were rounded
        for (i, w) in walls.iter().enumerate() {
            let r = match w.sits { Sits::Cylinder { r, .. } if !w.full() => r, Sits::Torus { minor, .. } => minor, _ => continue };
            let (mut touch, mut smooth) = (vec![], false);
            for f in &w.faces { for e in &s.faces[*f as usize].edges {
                let e = &s.edges[*e as usize];
                let g = other(e, *f);
                if e.bend == Bend::Seam || w.faces.contains(&g) { continue; }
                if e.bend == Bend::Smooth { smooth = true; if !touch.contains(&g) { touch.push(g); } }
            } }
            if matches!(w.sits, Sits::Torus { .. }) && !smooth { continue; }
            out.rounds.push(Round { wall: i, r, hollow: w.hollow, touch });
        }

        // edges that were cut off: a narrow plane between two others, or a short cone at the end of a round wall
        for (i, f) in s.faces.iter().enumerate() {
            let Sits::Plane { n, .. } = f.sits else { continue };
            let straight: Vec<(&Line, u32, Vec3, Vec3)> = f.edges.iter().filter_map(|e| { let e = &s.edges[*e as usize]; let g = other(e, i as u32); let (a, b) = (e.space.at(0.0), e.space.at(1.0)); (matches!(e.curve, Curve::Line) && e.bend == Bend::Sharp && fold(s, e) < -1e-9 && s.faces.get(g as usize).is_some_and(|g| g.sits.is_plane())).then(|| (b - a).normalized().map(|d| (e, g, a, d)))? }).collect();
            let mut best: Option<Bevel> = None;
            for (k, (e, g, a, d)) in straight.iter().enumerate() { for (h, q, b, f) in &straight[k + 1..] {
                if g == q || d.cross(*f).norm() > 1e-6 { continue; }
                let wide = (*b - *a).cross(*d).norm();
                let (m, p) = (s.faces[*g as usize].normal(*a), s.faces[*q as usize].normal(*b));
                let long = |e: &Line| e.space.at(0.0).dist(e.space.at(1.0));
                if m.dot(p).abs() > 0.94 || wide < 1e-9 { continue; }
                // and it leans to both: the end of a slanted block stands square on its bottom
                if [m, p].iter().any(|q| !(0.08..0.997).contains(&n.dot(*q))) { continue; }
                // it is only an edge if it is narrow beside the faces it joins
                let room = |g: u32, along: Vec3| { let g = &s.faces[g as usize]; let across = g.normal(*a).cross(along); let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY); for t in &s.tri[g.tris.clone()] { for i in t.p { let x = s.at[i as usize].dot(across); (lo, hi) = (lo.min(x), hi.max(x)); } } hi - lo };
                if wide > 0.4 * room(*g, *d).min(room(*q, *d)) || wide > 0.6 * long(e).max(long(h)) { continue; }
                let angle = n.dot(m).clamp(-1.0, 1.0).acos().to_degrees();
                let size = wide * angle.to_radians().cos();
                if best.as_ref().is_none_or(|b| size < b.size) { best = Some(Bevel { face: i as u32, size, angle, axis: *d }); }
            } }
            out.bevels.extend(best);
        }
        for w in &walls {
            let Sits::Cone { half, .. } = w.sits else { continue };
            let (a, b) = (w.r(w.lo), w.r(w.hi));
            let (small, large) = (a.min(b), a.max(b));
            if !w.full() || large - small > 0.3 * small { continue; }
            // on one side a flat face, on the other a round wall on the same axis, and both edges stand out
            let (mut flat, mut round) = (false, false);
            for f in &w.faces { for e in &s.faces[*f as usize].edges {
                let e = &s.edges[*e as usize];
                let g = other(e, *f);
                if fold(s, e) >= 0.0 { continue; }
                match s.faces.get(g as usize).map(|g| g.sits) { Some(Sits::Plane { n, .. }) if n.cross(w.axis).norm() < 1e-6 => flat = true, Some(Sits::Cylinder { o, axis, .. }) if coaxial((o, axis), line(w), tol) => round = true, _ => {} }
            } }
            if flat && round { out.bevels.push(Bevel { face: w.faces[0], size: w.hi - w.lo, angle: half.to_degrees(), axis: w.axis }); }
        }

        out.slots = slots(s, &walls, tol);
        out.walls = walls;
        out.turned = turned(s, &out, tol);
        out.rings = rings(&out, tol, size);
        out.even = even(s, size, [Vec3::X, Vec3::Y, Vec3::Z]);
        out
    }

    /// Holes that are the same: equal sizes, side by side, seen from the same side.
    pub(crate) fn alike(&self, a: usize, b: usize) -> bool {
        let (a, b) = (&self.holes[a], &self.holes[b]);
        a.axis.dist(b.axis) < 1e-6 && a.through == b.through && a.thread.as_ref().map(|t| (&t.name, t.depth)) == b.thread.as_ref().map(|t| (&t.name, t.depth)) && a.steps.len() == b.steps.len()
            && a.steps.iter().zip(&b.steps).all(|(x, y)| [(x.d, y.d), (x.e, y.e), (x.from, y.from), (x.to, y.to)].iter().all(|(p, q)| (p - q).abs() < SAME))
    }
    /// The hole a face belongs to.
    pub(crate) fn hole(&self, face: u32) -> Option<usize> { let w = *self.of.get(face as usize)? as usize; self.holes.iter().position(|h| h.steps.iter().any(|s| s.wall == w)) }
    /// The first step of a hole that is not an edge taken off, the one that gives it its name: the narrowest cylinder.
    pub(crate) fn core(&self, h: &Hole) -> Option<Step> { h.steps.iter().filter(|s| self.walls[s.wall].is_cylinder()).min_by(|a, b| a.d.total_cmp(&b.d)).copied() }
}

/// The axis of a part from a lathe: nearly all of its surface turns about it and nothing sticks out further than the largest round wall.
fn turned(s: &Solid, f: &Features, tol: f64) -> Option<(Vec3, Vec3)> {
    let all: f64 = s.faces.iter().map(|f| f.area).sum();
    let mut best: Option<(f64, Vec3, Vec3)> = None;
    for shaft in &f.shafts {
        let (o, d) = (shaft.o, shaft.axis);
        if best.is_some_and(|b| coaxial((b.1, b.2), (o, d), tol)) { continue; }
        let on = |k: &crate::known::Skin| match k.sits {
            Sits::Plane { n, .. } => n.cross(d).norm() < 1e-6 && k.edges.iter().any(|e| matches!(s.edges[*e as usize].curve, Curve::Circle { o: c, .. } if (c - o).cross(d).norm() < tol)),
            Sits::Sphere { o: c, .. } => (c - o).cross(d).norm() < tol,
            sits => sits.axis().is_some_and(|a| coaxial(a, (o, d), tol)),
        };
        let area: f64 = s.faces.iter().filter(|k| on(k)).map(|k| k.area).sum();
        let most = shaft.walls.iter().map(|w| { let w = &f.walls[*w]; w.r(w.lo).max(w.r(w.hi)) }).fold(0.0, f64::max);
        let far = s.at.iter().map(|p| (*p - o).cross(d).norm()).fold(0.0, f64::max);
        if area > 0.75 * all && far <= most + tol && best.is_none_or(|b| area > b.0) { best = Some((area, o, d)); }
    }
    best.map(|b| (b.1, b.2))
}

/// Pairs of half round walls that flat ones lead into from both sides.
fn slots(s: &Solid, walls: &[Wall], tol: f64) -> Vec<Slot> {
    let half: Vec<(usize, f64)> = walls.iter().enumerate().filter_map(|(i, w)| match w.sits { Sits::Cylinder { r, .. } if (w.sweep - PI).abs() < 0.04 => Some((i, r)), _ => None }).collect();
    // the flat faces a wall runs into
    let flat = |i: usize| -> Vec<u32> { walls[i].faces.iter().flat_map(|f| s.faces[*f as usize].edges.iter().map(move |e| (f, e))).filter_map(|(f, e)| { let e = &s.edges[*e as usize]; let g = if e.faces[0] == *f { e.faces[1] } else { e.faces[0] }; (e.bend == Bend::Smooth && matches!(e.curve, Curve::Line) && s.faces.get(g as usize).is_some_and(|g| g.sits.is_plane())).then_some(g) }).collect() };
    let mut out: Vec<Slot> = vec![];
    for (k, (i, r)) in half.iter().enumerate() {
        if out.iter().any(|s| s.walls.contains(i)) { continue; }
        let (a, f) = (&walls[*i], flat(*i));
        for (j, q) in &half[k + 1..] {
            let b = &walls[*j];
            if (r - q).abs() > tol || a.hollow != b.hollow || a.axis.cross(b.axis).norm() > 1e-6 || a.o.dist(b.o) < tol || out.iter().any(|s| s.walls.contains(j)) { continue; }
            let g = flat(*j);
            if f.len() < 2 || !f.iter().all(|x| g.contains(x)) { continue; }
            // open at both ends if the edges there stand out
            let ends = |up: bool| a.faces.iter().flat_map(|f| s.faces[*f as usize].edges.iter()).map(|e| &s.edges[*e as usize]).filter(|e| e.bend != Bend::Seam && matches!(e.curve, Curve::Circle { .. })).filter(|e| (e.mid.dot(a.axis) > 0.5 * (a.lo + a.hi)) == up).map(|e| fold(s, e)).sum::<f64>() < 0.0;
            let (up, down) = (ends(true), ends(false));
            let h = if up || !down { a.hi } else { a.lo };
            out.push(Slot { walls: [*i, *j], o: [a.at(h), b.o + b.axis * h], axis: if up || !down { a.axis } else { -a.axis }, r: *r, hollow: a.hollow, through: up && down });
            break;
        }
    }
    out
}

fn rings(f: &Features, tol: f64, size: f64) -> Vec<Ring> {
    let mut out: Vec<Ring> = vec![];
    let mut used = vec![false; f.holes.len()];
    for i in 0..f.holes.len() {
        if used[i] { continue; }
        let mut like: Vec<usize> = (i..f.holes.len()).filter(|j| !used[*j] && f.alike(i, *j) && (f.holes[*j].o - f.holes[i].o).dot(f.holes[i].axis).abs() < tol).collect();
        // hundreds of equal holes are a sieve, not circles
        if like.len() < 3 || like.len() > 200 { continue; }
        let axis = f.holes[i].axis;
        // around an axis that is there anyway, or around the middle of all of them
        let own: Vec<usize> = like.iter().flat_map(|j| f.holes[*j].steps.iter().map(|s| s.wall)).collect();
        let mut mids: Vec<(Vec3, bool)> = vec![];
        for (k, w) in f.walls.iter().enumerate() { if w.full() && !own.contains(&k) && w.axis.cross(axis).norm() < 1e-6 && !matches!(w.sits, Sits::Sphere { .. }) && mids.len() < 64 && !mids.iter().any(|m| m.0.dist(w.o) < tol) { mids.push((w.o, true)); } }
        mids.push((like.iter().map(|j| f.holes[*j].o).fold(Vec3::ZERO, |a, b| a + b) / like.len() as f64, false));
        for (m, there) in mids {
            let mut left = like.clone();
            loop {
                let r = |j: usize| (f.holes[j].o - m).cross(axis).norm();
                let Some(at) = left.iter().map(|j| r(*j)).filter(|r| *r > 10.0 * tol).find(|a| left.iter().filter(|j| (r(**j) - a).abs() < tol).count() >= 3) else { break };
                let mut on: Vec<usize> = left.iter().copied().filter(|j| (r(*j) - at).abs() < tol).collect();
                let (e, g) = crate::outline::across(axis);
                let turn = |j: usize| (f.holes[j].o - m).dot(g).atan2((f.holes[j].o - m).dot(e));
                on.sort_by(|a, b| turn(*a).total_cmp(&turn(*b)));
                let n = on.len();
                let even = (0..n).all(|k| ((turn(on[(k + 1) % n]) - turn(on[k])).rem_euclid(TAU) - TAU / n as f64).abs() * at < 4.0 * tol);
                // four corners of an upright square are a square, unless the part around them is round
                let corners = (turn(on[0]).rem_euclid(FRAC_PI_2) - FRAC_PI_4).abs() * at < 4.0 * tol;
                let square = n == 4 && !(there && (!corners || f.shafts.iter().any(|s| coaxial((s.o, s.axis), (m, axis), tol))));
                left.retain(|j| !on.contains(j));
                if !even || square || at > size { continue; }
                like.retain(|j| !on.contains(j));
                for j in &on { used[*j] = true; }
                let o = m - axis * (m - f.holes[i].o).dot(axis);
                out.push(Ring { holes: on, o, axis, r: at });
            }
        }
    }
    out
}

/// Which mirrors in the middle of the body leave it as it is, told by its edges, or by its faces where it has none.
pub(crate) fn even(s: &Solid, size: f64, axes: [Vec3; 3]) -> [bool; 3] {
    let m = s.bounds.center();
    let e = 2e-6 * size + 1e-7;
    let key = |p: Vec3| [p.x, p.y, p.z].map(|x| (x / (8.0 * e)).floor() as i64);
    let mut pts: Vec<Vec3> = s.edges.iter().filter(|l| l.bend != Bend::Seam && !l.bounds.is_empty()).flat_map(|l| {
        // places that do not depend on where the edge begins
        if l.space.is_closed() && let Curve::Circle { o, axis, r } = l.curve { let a = plain_axis(o, axis).1; vec![o, o + a * r, o - a * r] } else { vec![l.space.at(0.0), l.space.at(0.5), l.space.at(1.0)] }
    }).collect();
    for f in &s.faces { match f.sits { Sits::Sphere { o, r } => pts.extend([o, o + Vec3::X * r, o - Vec3::X * r, o + Vec3::Y * r, o - Vec3::Y * r, o + Vec3::Z * r, o - Vec3::Z * r]), Sits::Torus { o, axis, major, minor } => pts.extend([o + axis * (major + minor), o - axis * (major + minor)]), Sits::Other => return [false; 3], _ => {} } }
    if pts.is_empty() { return [false; 3]; }
    let mut by: Map<[i64; 3], Vec<u32>> = Map::default();
    for (i, p) in pts.iter().enumerate() { by.entry(key(*p)).or_default().push(i as u32); }
    let there = |p: Vec3| {
        let k = key(p);
        (0..27).any(|n| by.get(&[k[0] + n % 3 - 1, k[1] + n / 3 % 3 - 1, k[2] + n / 9 - 1]).is_some_and(|l| l.iter().any(|i| pts[*i as usize].dist(p) < e)))
    };
    axes.map(|d| pts.iter().all(|p| there(*p - d * (2.0 * (*p - m).dot(d)))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::*;
    use crate::solids::Solids;

    fn of(b: &crate::Body) -> Features { let s = Solids::new(std::slice::from_ref(b)); assert!(s.faults().is_empty()); s.features(0).clone() }

    #[test]
    fn holes_are_read_from_their_mouths() {
        for lies in [false, true] {
            let b = if lies { tilted(drilled()) } else { drilled() };
            let f = of(&b);
            assert_eq!(f.holes.len(), 4, "{:#?}", f.holes);
            assert!(f.shafts.is_empty() && f.turned.is_none() && f.rounds.is_empty());
            let steps: Vec<Vec<[i64; 4]>> = f.holes.iter().map(|h| h.steps.iter().map(|s| [s.d, s.e, s.from, s.to].map(|x| (x * 1000.0).round() as i64)).collect()).collect();
            assert!(steps.contains(&vec![[10000, 10000, 0, 20000]]), "{steps:?}");
            assert!(steps.contains(&vec![[8000, 8000, 0, 12000], [8000, 0, 12000, 14403]]), "{steps:?}");
            assert!(steps.contains(&vec![[12000, 12000, 0, 7000], [6000, 6000, 7000, 20000]]), "{steps:?}");
            assert!(steps.contains(&vec![[10000, 5000, 0, 2500], [5000, 5000, 2500, 20000]]), "{steps:?}");
            assert_eq!(f.holes.iter().filter(|h| h.through).count(), 3);
            if !lies { for h in &f.holes { assert!(h.axis.dist(Vec3::Z) < 1e-9 && (h.o.z - 20.0).abs() < 1e-9); } }
        }
    }

    #[test]
    fn a_plate_has_a_bolt_circle_and_rounds() {
        let f = of(&plate());
        assert_eq!((f.holes.len(), f.rings.len()), (7, 1));
        let r = &f.rings[0];
        assert!((r.r - 18.0).abs() < 1e-9 && r.holes.len() == 6 && r.o.dist(Vec3::new(30.0, 30.0, 10.0)) < 1e-9);
        // four at the outside, eight in the pockets, two ends of the slot
        let n = |r: f64, hollow: bool| f.rounds.iter().filter(|x| (x.r - r).abs() < 1e-9 && x.hollow == hollow).count();
        assert_eq!((n(6.0, false), n(4.0, true), n(3.0, true)), (4, 8, 2));
        assert!(f.rounds.iter().all(|r| r.touch.len() == 2));
        assert_eq!(f.slots.len(), 1);
        let s = &f.slots[0];
        assert!((s.r - 3.0).abs() < 1e-9 && s.through && s.hollow && (s.o[0].dist(s.o[1]) - 20.0).abs() < 1e-9);
        assert_eq!(f.even, [false, false, false]);
    }

    #[test]
    fn a_shaft_turns_about_its_axis() {
        for b in [shaft(), tilted(shaft())] {
            let f = of(&b);
            assert!(f.turned.is_some() && f.holes.is_empty() && f.shafts.len() == 1, "{f:#?}");
            assert_eq!(f.shafts[0].walls.len(), 7);
            assert_eq!(f.bevels.len(), 1);
            assert!((f.bevels[0].size - 1.0).abs() < 1e-9 && (f.bevels[0].angle - 45.0).abs() < 1e-6);
            assert!(f.rounds.len() == 1 && (f.rounds[0].r - 2.0).abs() < 1e-9 && f.rounds[0].hollow);
        }
        assert_eq!(of(&shaft()).even, [true, true, false]);
        assert!(of(&tube(10.0, 0.4, 30.0)).turned.is_some() && of(&ring(20.0, 5.0)).walls.len() == 1);
    }

    #[test]
    fn a_bracket_has_holes_in_two_directions() {
        let f = of(&bracket());
        assert_eq!((f.holes.len(), f.rounds.len()), (4, 2));
        assert!(f.holes.iter().all(|h| h.through && h.steps.len() == 1 && (h.steps[0].d - 6.0).abs() < 1e-9 && (h.steps[0].to - 6.0).abs() < 1e-9));
        assert_eq!(f.holes.iter().filter(|h| h.axis.dot(Vec3::Z).abs() > 0.9).count(), 2);
        assert_eq!(f.even, [false, true, false]);
        assert_eq!(of(&block(30.0, 20.0, 10.0)).even, [true; 3]);
        assert_eq!(of(&ball(10.0)).even, [true; 3]);
    }
}

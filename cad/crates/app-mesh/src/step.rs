//! Faces as a solid in a STEP file: every face with its rims, every edge once, as the line, the circle or the ellipse in which its two faces meet.
use crate::net::{self, Net, Side, inside};
use crate::surf::{Surf, meet, square};
use kern_math::Vec3;
use rayon::prelude::*;
use std::collections::{HashMap, hash_map::DefaultHasher};
use std::f64::consts::TAU;
use std::fmt::Write;
use std::hash::{Hash, Hasher};

/// Which face each triangle belongs to, and the surface of every face.
#[derive(Clone)]
pub struct Faces {
    pub of: Vec<usize>,
    pub on: Vec<Surf>,
    /// How far the corners of the triangles may lie beside the round faces.
    pub tol: f64,
    /// The first so many surfaces are the flat faces as they were before any round ones were found.
    pub planes: usize,
}

#[derive(Clone, Copy, Debug)]
enum Curve { Line, /** Round `n`, against the clock. */ Circle { c: Vec3, n: Vec3, r: f64 }, /** The longer half goes along `x`. */ Ellipse { c: Vec3, n: Vec3, x: Vec3, a: f64, b: f64 } }
struct Edge { a: u32, b: u32, curve: Curve }
/// The rims of a face: edges, each along its way or against it.
type Rims = Vec<Vec<(usize, bool)>>;
struct Plan { p: HashMap<u32, Vec3>, edges: Vec<Edge>, rims: Vec<Rims>, /** The axis on which a ball is laid out, from one pole to the other. */ poles: HashMap<usize, Vec3> }
/// The number of a corner that is in none of the triangles: the pole of a ball.
const POLE: u32 = u32::MAX;

impl Faces {
    pub fn flat(net: &Net, of: Vec<usize>, planes: &[(Vec3, Vec3)]) -> Self { let mut f = Self { of, on: planes.iter().map(|(o, n)| Surf::Plane { o: *o, n: *n }).collect(), tol: 0.0, planes: planes.len() }; f.unpinched(net); f }
    /// How many faces have any triangles.
    pub fn count(&self) -> usize { let mut l = vec![false; self.on.len()]; for f in &self.of { l[*f] = true; } l.iter().filter(|b| **b).count() }
    pub fn round(&self) -> usize { let mut l = vec![false; self.on.len()]; for f in &self.of { l[*f] = self.on[*f].curved(); } l.iter().filter(|b| **b).count() }
    /// How much more or less room the round faces take than the triangles did, at most.
    pub fn slack(&self, net: &Net) -> f64 {
        (0..self.of.len()).map(|t| { let r = match self.on[self.of[t]] { Surf::Plane { .. } => return 0.0, Surf::Cylinder { r, .. } | Surf::Ball { r, .. } | Surf::Ring { r, .. } => r, Surf::Cone { o, d, t: k, .. } => ((net.at(net.t[t][0]) - o).dot(d) * k).abs() }; let big = if let Surf::Ring { big, .. } = self.on[self.of[t]] { big } else { 0.0 }; net.across(t).norm() * 0.5 * 0.045 * (r + big) }).sum()
    }
    /// A flat face whose rim comes back to a corner it had before is none for the kernel. Its triangles are.
    pub fn unpinched(&mut self, net: &Net) {
        let rings = net.rings(&self.of, self.on.len());
        let pinched: Vec<bool> = rings.iter().zip(&self.on).map(|(l, s)| !s.curved() && l.iter().any(|r| twice(net, r))).collect();
        if !pinched.contains(&true) { return; }
        for (t, f) in self.of.iter_mut().enumerate() { if pinched[*f] { *f = self.on.len(); self.on.push(Surf::Plane { o: net.at(net.t[t][0]), n: net.across(t).normalized().unwrap_or(Vec3::Z) }); } }
    }

    /// The axis round which all rims of a ball go, towards the middle of the face if it has only one.
    fn pole(&self, net: &Net, f: usize, l: &[Vec<Side>]) -> Option<Vec3> {
        let Surf::Ball { o, out, .. } = self.on[f] else { return None };
        let up = |r: &Vec<Side>| r.iter().fold(Vec3::ZERO, |s, e| { let (a, b) = net.ends(*e); s + (net.at(a) - o).cross(net.at(b) - o) });
        let d = l.iter().filter(|r| !r.is_empty()).map(up).max_by(|a, b| a.norm2().total_cmp(&b.norm2()))?.normalized()? * if out { 1.0 } else { -1.0 };
        let level = |r: &Vec<Side>| { let h = |s: &Side| (net.at(net.ends(*s).0) - o).dot(d); let first = h(&r[0]); r.iter().all(|s| (h(s) - first).abs() < 5.0 * self.tol) };
        // more than half a ball has a pole in it, wherever it is seen from
        let wide = || { let m = (0..self.of.len()).filter(|t| self.of[*t] == f); let p: Vec<Vec3> = m.flat_map(|t| net.t[t]).map(|c| net.at(c) - o).collect(); let mid = p.iter().fold(Vec3::ZERO, |s, v| s + *v).normalized().unwrap_or(d); p.iter().any(|v| v.dot(mid) < 0.17 * v.norm()) };
        (l.len() < 3 && l.iter().all(level) || wide()).then_some(d)
    }
    /// The edges and rims of all faces, or the round face that can't be one.
    fn plan(&self, net: &Net) -> Result<Plan, usize> { self.planned(net, &mut vec![]) }
    /// As [`Faces::plan`], and `bad` gets all the round faces whose rims are not to be had.
    fn planned(&self, net: &Net, bad: &mut Vec<usize>) -> Result<Plan, usize> {
        let rings = net.rings(&self.of, self.on.len());
        let round = |f: usize| self.on[f].curved();
        let face = |s: Side| self.of[s / 3];
        let across = |s: Side| net.twin[s].map(|o| face(o));
        for (f, l) in rings.iter().enumerate() { if round(f) && l.iter().any(|r| twice(net, r) || r.iter().any(|s| net.twin[*s].is_none())) { return Err(f); } }
        // A corner goes if only two faces meet there and the edge runs on straight, or round as it did before.
        let mut out: Vec<Vec<Side>> = vec![vec![]; net.p.len()];
        for s in rings.iter().flatten().flatten() { out[net.ends(*s).0 as usize].push(*s); }
        let plain = |c: u32| match out[c as usize][..] { [a, b] => across(a) == Some(face(b)) && across(b) == Some(face(a)), _ => false };
        let mut keep: Vec<bool> = (0..net.p.len() as u32).map(|c| !plain(c)).collect();
        // faces all the way round get a seam from one rim to the other
        let mut seams: Vec<Option<Seam>> = vec![None; rings.len()];
        let mut poles: HashMap<usize, Vec3> = HashMap::new();
        let mut used = vec![false; self.on.len()];
        for f in &self.of { used[*f] = true; }
        for (f, l) in rings.iter().enumerate() {
            if !used[f] { continue; }
            if let Some(d) = self.pole(net, f, l) { poles.insert(f, d); }
            let Some((o, d)) = self.on[f].axis().or_else(|| if let Surf::Ball { o, .. } = self.on[f] { Some((o, *poles.get(&f)?)) } else { None }) else { continue };
            let turns: Vec<i32> = l.iter().map(|r| { let v: f64 = r.iter().map(|s| { let (a, b) = net.ends(*s); angle(o, d, net.at(a), net.at(b)) }).sum(); (v / TAU).round() as i32 }).collect();
            let all: Vec<usize> = (0..l.len()).filter(|i| turns[*i] != 0).collect();
            let corners = |i: usize| l[i].iter().map(|s| net.ends(*s).0).collect::<Vec<_>>();
            seams[f] = match (all[..].to_vec().as_slice(), self.on[f]) {
                ([], s) => if l.is_empty() && !matches!(s, Surf::Ring { .. } | Surf::Ball { .. }) { return Err(f) } else { None },
                ([i, j], s) => {
                    let (x, y) = (corners(*i), corners(*j));
                    // both ends at the same angle, where there are corners already if possible
                    let turn = |v: u32| angle(o, d, square_from(o, d, net.at(x[0])), net.at(v));
                    let mut ys: Vec<(f64, u32)> = y.iter().map(|v| (turn(*v), *v)).collect();
                    ys.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let best = x.iter().filter_map(|u| {
                        let t = turn(*u);
                        let k = ys.partition_point(|q| q.0 < t);
                        let v = [k + ys.len() - 1, k, k + 1].map(|k| ys[k % ys.len()]).into_iter().min_by(|a, b| apart(a.0, t).total_cmp(&apart(b.0, t)))?;
                        let wide = apart(v.0, t) * (net.at(*u) - o).cross(d).norm().max((net.at(v.1) - o).cross(d).norm());
                        (wide < 4.0 * self.tol).then(|| (usize::from(!keep[*u as usize]) + usize::from(!keep[v.1 as usize]), *u, v.1))
                    }).min();
                    let Some((_, u, v)) = best else { return Err(f) };
                    let _ = s;
                    Some(Seam { first: *i, second: Some(*j), u, v })
                }
                ([i], Surf::Ball { .. }) => {
                    // straight on to the pole from where no rim is in the way
                    let h = |p: Vec3| (p - o).dot(d) / p.dist(o).max(1e-12);
                    let free = |u: u32| { let (p, mine) = (net.at(u), h(net.at(u))); !l.iter().flatten().any(|s| { let (a, b) = net.ends(*s); if a == u || b == u { return false; } let (x, y) = (angle(o, d, p, net.at(a)), angle(o, d, p, net.at(b))); x * y <= 0.0 && (x - y).abs() < 3.0 && h(net.at(a)).max(h(net.at(b))) > mine }) };
                    let x = corners(*i);
                    let Some((_, u)) = x.iter().map(|c| (!keep[*c as usize], *c)).filter(|c| free(c.1)).min() else { return Err(f) };
                    Some(Seam { first: *i, second: None, u, v: POLE - f as u32 })
                }
                ([i], Surf::Cone { o, .. }) => {
                    // the tip lies in the middle of the face
                    let tip = (0..self.of.len()).filter(|t| self.of[*t] == f).flat_map(|t| net.t[t]).min_by(|a, b| net.at(*a).dist(o).total_cmp(&net.at(*b).dist(o))).filter(|c| net.at(*c).dist(o) < 8.0 * self.tol && out[*c as usize].is_empty());
                    let Some(tip) = tip else { return Err(f) };
                    let x = corners(*i);
                    let u = x.iter().copied().filter(|c| keep[*c as usize]).min().or(x.iter().copied().min()).unwrap_or(0);
                    Some(Seam { first: *i, second: None, u, v: tip })
                }
                _ => return Err(f),
            };
            if let Some(s) = &seams[f] { keep[s.u as usize] = true; if s.second.is_some() { keep[s.v as usize] = true; } }
        }
        for r in rings.iter().flatten() {
            let p = |i: usize| { let c = net.ends(r[i % r.len()]).0; (c, net.at(c)) };
            let first = match (0..r.len()).find(|i| keep[p(*i).0 as usize]) { Some(i) => i, None => {
                // A ring without a corner gets one, or two as far apart as they can be if it is not round.
                if !round(face(r[0])) && !across(r[0]).is_some_and(round) {
                    let far = (0..r.len()).max_by(|a, b| p(*a).1.dist(p(0).1).total_cmp(&p(*b).1.dist(p(0).1))).unwrap_or(0);
                    keep[p(far).0 as usize] = true;
                }
                keep[p(0).0 as usize] = true;
                0
            } };
            let mut line = vec![p(first)];
            for i in first + 1..=first + r.len() {
                line.push(p(i));
                if keep[p(i).0 as usize] {
                    let s = r[(i - 1) % r.len()];
                    if !round(face(s)) && !across(s).is_some_and(round) { net::needed(&line, &mut keep); }
                    line = vec![p(i)];
                }
            }
        }
        // A flat face needs three corners. A thin one may have lost some.
        loop {
            let straight = |r: &[Side]| r.iter().all(|s| !round(face(*s)) && !across(*s).is_some_and(round));
            let thin: Vec<u32> = rings.iter().flatten().filter(|r| straight(r) && r.iter().filter(|s| keep[net.ends(**s).0 as usize]).count() < 3).flatten().map(|s| net.ends(*s).0).filter(|c| !keep[*c as usize]).collect();
            if thin.is_empty() { break; }
            for c in thin { keep[c as usize] = true; }
        }
        // Where round faces meet others, the corner lies exactly on all of them.
        let mut plan = Plan { p: HashMap::new(), edges: vec![], rims: vec![], poles };
        let place = |plan: &mut Plan, c: u32| { plan.p.entry(c).or_insert_with(|| {
            let mut l: Vec<usize> = out[c as usize].iter().map(|s| face(*s)).collect();
            l.sort_unstable();
            l.dedup();
            let (was, on) = (net.at(c), l.iter().map(|f| self.on[*f]).collect::<Vec<_>>());
            if self.tol == 0.0 { was } else { Some(meet(was, &on)).filter(|q| q.dist(was) < 20.0 * self.tol).unwrap_or(was) }
        }); };
        let mut known: HashMap<Side, usize> = HashMap::new();
        for (f, l) in rings.iter().enumerate() {
            let mut rims: Rims = vec![];
            for (n, r) in l.iter().enumerate() {
                let seam = seams[f].filter(|s| s.first == n || s.second == Some(n));
                let begin = |s: &Side| { let c = net.ends(*s).0; match seam { Some(q) => c == if q.first == n { q.u } else { q.v }, None => keep[c as usize] } };
                let Some(from) = r.iter().position(begin) else { rims.push(vec![]); continue };
                let (mut rim, mut i) = (vec![], 0);
                while i < r.len() {
                    let at = |i: usize| r[(from + i) % r.len()];
                    let (start, mut line) = (at(i), vec![net.ends(at(i)).0]);
                    // The edge is told by the first of all sides along it: the face on the other side finds the same one.
                    let mut id = usize::MAX;
                    loop { let s = at(i); id = id.min(net.twin[s].map_or(s, |o| o.min(s))); i += 1; line.push(net.ends(s).1); if keep[net.ends(s).1 as usize] || i >= r.len() { break; } }
                    let e = if let Some(e) = known.get(&id) { (*e, false) } else {
                        let (a, b) = (line[0], line[line.len() - 1]);
                        place(&mut plan, a);
                        place(&mut plan, b);
                        let g = across(start).unwrap_or(f);
                        let curve = if !round(f) && !round(g) { Curve::Line } else {
                            let mut q: Vec<Vec3> = line.iter().map(|c| net.at(*c)).collect();
                            let k = q.len() - 1;
                            (q[0], q[k]) = (plan.p[&a], plan.p[&b]);
                            match curve(&q, &self.on[f], &self.on[g], self.tol) { Some(c) => c, None => { let many = |f: usize| self.of.iter().filter(|q| **q == f).count(); bad.push(if !round(g) || round(f) && many(f) <= many(g) { f } else { g }); Curve::Line } }
                        };
                        plan.edges.push(Edge { a, b, curve });
                        known.insert(id, plan.edges.len() - 1);
                        (plan.edges.len() - 1, true)
                    };
                    rim.push(e);
                }
                rims.push(rim);
            }
            if let Some(s) = seams[f] {
                let on = self.on[f];
                place(&mut plan, s.u);
                if s.second.is_none() && let Surf::Cone { o, .. } = on { plan.p.insert(s.v, o); }
                if s.second.is_none() && let Surf::Ball { o, r, .. } = on { let d = plan.poles[&f]; plan.p.insert(s.v, o + d * r); }
                let (a, b) = (plan.p[&s.u], plan.p[&s.v]);
                let curve = if let Surf::Ball { o, r, .. } = on { (a - o).cross(b - o).normalized().map(|n| Curve::Circle { c: o, n, r }) } else if let Surf::Ring { .. } = on { round_tube(&on, a).map(|(c, n, r)| Curve::Circle { c, n: if way(c, n, &[a, self.near_middle(net, f, a, b), b]) < 0.0 { n * -1.0 } else { n }, r }) } else { Some(Curve::Line) };
                let Some(curve) = curve else { return Err(f) };
                plan.edges.push(Edge { a: s.u, b: s.v, curve });
                let e = plan.edges.len() - 1;
                let second = s.second.map_or(vec![], |j| std::mem::take(&mut rims[j]));
                let rim = &mut rims[s.first];
                rim.push((e, true));
                rim.extend(second);
                rim.push((e, false));
                rims.retain(|r| !r.is_empty());
            }
            // a whole ball: from pole to pole and back
            if l.is_empty() && let Surf::Ball { o, r, .. } = self.on[f] && self.of.contains(&f) {
                let (a, b) = (POLE - f as u32, POLE - (self.on.len() + f) as u32);
                plan.p.extend([(a, o - Vec3::Z * r), (b, o + Vec3::Z * r)]);
                plan.edges.push(Edge { a, b, curve: Curve::Circle { c: o, n: -Vec3::Y, r } });
                plan.poles.insert(f, Vec3::Z);
                rims.push(vec![(plan.edges.len() - 1, true), (plan.edges.len() - 1, false)]);
            }
            // a whole ring: once round its axis and once round its tube
            if l.is_empty() && let Surf::Ring { o, d, big, r, .. } = self.on[f] && self.of.contains(&f) {
                let (c, x) = (POLE - f as u32, square(d));
                plan.p.insert(c, o + x * (big + r));
                plan.edges.push(Edge { a: c, b: c, curve: Curve::Circle { c: o, n: d, r: big + r } });
                plan.edges.push(Edge { a: c, b: c, curve: Curve::Circle { c: o + x * big, n: x.cross(d), r } });
                let e = plan.edges.len();
                rims.push(vec![(e - 2, true), (e - 1, true), (e - 2, false), (e - 1, false)]);
            }
            plan.rims.push(rims);
        }
        if let Some(f) = bad.first() { return Err(*f); }
        Ok(plan)
    }
    /// A corner of this face about half way between two places, near the plane through its axis in which both lie.
    fn near_middle(&self, net: &Net, f: usize, a: Vec3, b: Vec3) -> Vec3 {
        let Surf::Ring { o, d, .. } = self.on[f] else { return (a + b) * 0.5 };
        // the one farthest from the line between both, at any angle, turned to where they are
        let at = |p: Vec3| { let v = p - o; let h = v.dot(d); ((v - d * h).norm(), h) };
        let e = { let v = a - o; (v - d * v.dot(d)).normalized().unwrap_or(square(d)) };
        let (p, q) = (at(a), at(b));
        let far = |c: (f64, f64)| ((c.0 - p.0) * (q.1 - p.1) - (c.1 - p.1) * (q.0 - p.0)).abs();
        let m = (0..self.of.len()).filter(|t| self.of[*t] == f).flat_map(|t| net.t[t]).map(|c| at(net.at(c))).max_by(|x, y| far(*x).total_cmp(&far(*y))).unwrap_or(p);
        o + e * m.0 + d * m.1
    }

    /// The STEP file, with fewer and fewer round faces if some can't be. How many are left stands in [`Faces::round`].
    pub fn text(&self, net: &Net, closed: bool) -> Option<String> { let mut t = Text::default(); let l = t.items(net, self, closed)?; Some(t.end(&l, closed)) }
    /// Checks the solid with the kernel, and gives up those of its faces that it does not take: round ones for flat ones, and flat ones for their
    /// triangles. False if that is no use, or if it comes to more than `most` faces.
    pub fn held(&mut self, net: &Net, of: &[usize], size: f64, round: bool, most: usize) -> bool {
        let (volume, room) = (crate::volume(net), crate::area(net) * size * 1e-5);
        let mut fine = Fine::default();
        for turn in 0..10 {
            if self.count() > most { return false; }
            let Some(text) = self.text(net, true) else { return false };
            if let Some(l) = crate::sound(&text) {
                let is: f64 = l.iter().filter_map(|b| if b.sheet { None } else { Some(b.mass().ok()?.volume) }).sum();
                if (is - volume).abs() <= self.slack(net) + room { return true; }
            }
            let mut bad = self.broken(net, &mut fine);
            // a single triangle has nothing left to give up: it is the round face next to it whose edge spoils it
            let mut size = vec![0; self.on.len()];
            for f in &self.of { size[*f] += 1; }
            let mut last = vec![false; self.on.len()];
            for f in &bad { last[*f] = size[*f] == 1 && !self.on[*f].curved(); }
            if last.contains(&true) {
                let mut next: Vec<usize> = (0..net.twin.len()).filter(|s| last[self.of[s / 3]]).filter_map(|s| Some(self.of[net.twin[s]? / 3])).filter(|f| self.on[*f].curved()).collect();
                next.sort_unstable();
                next.dedup();
                bad.retain(|f| !last[*f] && !next.contains(f));
                bad.extend(next);
                if bad.is_empty() && !round { return false; }
            }
            // each of them is fine, but not all together
            if bad.is_empty() { bad = (0..self.on.len()).filter(|f| match self.on[*f] { Surf::Plane { .. } => false, Surf::Cylinder { .. } => turn > 5, _ => true }).collect(); }
            if bad.is_empty() { return false; }
            self.given_up(net, of, &bad);
            if round { self.settle(net, of); if self.round() == 0 { return false; } } else { self.unpinched(net); }
        }
        false
    }
    /// The faces that the kernel finds something wrong with when each is alone. What it said about a face stays in `fine`, as most of them are the
    /// same the next time.
    fn broken(&self, net: &Net, fine: &mut Fine) -> Vec<usize> {
        let Ok(plan) = self.plan(net) else { return vec![] };
        let ground = Ground::of(net, self);
        let mut area = vec![0.0; self.on.len()];
        for (t, f) in self.of.iter().enumerate() { area[*f] += net.across(t).norm() * 0.5; }
        let known = &*fine;
        let said: Vec<(usize, u64, bool)> = (0..self.on.len()).into_par_iter().filter(|f| area[*f] > 0.0).map(|f| {
            let mut t = Text::default();
            let l = t.skins(self, &plan, &ground, false, Some(f));
            let l: Vec<usize> = l.into_iter().filter(|s| *s > 0).collect();
            let i = t.put(format_args!("SHELL_BASED_SURFACE_MODEL('',({}))", list(&l)));
            let text = t.end(&[i], false);
            let key = { let mut h = DefaultHasher::new(); text.hash(&mut h); h.finish() };
            if let Some(ok) = known.get(&key) { return (f, key, *ok); }
            let ok = crate::sound(&text).is_some_and(|b| {
                let is: f64 = b.iter().filter_map(|b| Some(b.mass().ok()?.area)).sum();
                // the other side of a ball is as sound as the one that was meant
                (is - area[f]).abs() <= 0.1 * area[f] + 1e-9
            });
            (f, key, ok)
        }).collect();
        fine.extend(said.iter().map(|s| (s.1, s.2)));
        said.into_iter().filter(|s| !s.2).map(|s| s.0).collect()
    }
    /// Round faces become the flat ones they were found in, and flat ones single triangles.
    fn given_up(&mut self, net: &Net, of: &[usize], bad: &[usize]) {
        let mut is = vec![false; self.on.len()];
        for f in bad { is[*f] = true; }
        let mut to: HashMap<usize, usize> = HashMap::new();
        for t in 0..self.of.len() {
            let f = self.of[t];
            if !is[f] { continue; }
            let one = Surf::Plane { o: net.at(net.t[t][0]), n: net.across(t).normalized().unwrap_or(Vec3::Z) };
            self.of[t] = if self.on[f].curved() { *to.entry(of[t]).or_insert_with(|| { self.on.push(if of[t] < self.planes { self.on[of[t]] } else { one }); self.on.len() - 1 }) } else { self.on.push(one); self.on.len() - 1 };
        }
    }
    /// Gives up round faces until the rest fits together: their triangles are flat faces again, as `of` and the first of the surfaces have them.
    pub fn settle(&mut self, net: &Net, of: &[usize]) {
        for round in 0..2000 {
            self.unpinched(net);
            let mut bad = vec![];
            let Err(f) = self.planned(net, &mut bad) else { return };
            // one after the other, as one that goes can let another stay, but not for ever
            if bad.is_empty() || round < 30 { bad = vec![f]; }
            self.given_up(net, of, &bad);
        }
    }
}

/// Where the seam of a face lies that goes all the way round: from a corner of its first rim to one of its second, or to its tip.
#[derive(Clone, Copy)]
struct Seam { first: usize, second: Option<usize>, u: u32, v: u32 }

/// Whether a rim comes back to a corner it had before.
fn twice(net: &Net, r: &[Side]) -> bool { let mut c: Vec<u32> = r.iter().map(|s| net.ends(*s).0).collect(); c.sort_unstable(); c.windows(2).any(|w| w[0] == w[1]) }
/// How far it is round an axis from one place to another, to the left more than nothing.
fn angle(o: Vec3, d: Vec3, a: Vec3, b: Vec3) -> f64 { let (u, v) = (a - o, b - o); let (u, v) = (u - d * u.dot(d), v - d * v.dot(d)); u.cross(v).dot(d).atan2(u.dot(v)) }
fn apart(a: f64, b: f64) -> f64 { let d = (a - b).rem_euclid(TAU); d.min(TAU - d) }
/// A place beside the axis, on the side of `p`.
fn square_from(o: Vec3, d: Vec3, p: Vec3) -> Vec3 { let v = p - o; let v = v - d * v.dot(d); o + if v.norm() > 1e-9 { v } else { square(d) } }
/// The sum of the turns round an axis along these places.
fn way(c: Vec3, n: Vec3, p: &[Vec3]) -> f64 { p.windows(2).map(|w| angle(c, n, w[0], w[1])).sum() }
/// The circle round the tube of a ring that goes through this place.
fn round_tube(s: &Surf, p: Vec3) -> Option<(Vec3, Vec3, f64)> { let Surf::Ring { o, d, big, r, .. } = *s else { return None }; let v = p - o; let e = (v - d * v.dot(d)).normalized()?; Some((o + e * big, d.cross(e), r)) }

/// The line in which two surfaces meet along these places. None if it is none of those a STEP file knows.
fn curve(p: &[Vec3], a: &Surf, b: &Surf, tol: f64) -> Option<Curve> {
    let near = 5.0 * tol;
    let on = |q: Vec3| a.off(q).abs() <= near && b.off(q).abs() <= near;
    let (first, last) = (p[0], p[p.len() - 1]);
    let shut = first.dist(last) < 1e-12;
    if !shut {
        let d = last - first;
        let straight = p.iter().all(|q| (*q - first).cross(d).norm() <= near * d.norm());
        if straight && (1..8).all(|i| on(first + d * (f64::from(i) / 8.0))) { return Some(Curve::Line); }
    }
    // circles round the axis of one of them, round the middle of a ball, or round the tube of a ring
    let mut l: Vec<(Vec3, Vec3)> = vec![];
    for (s, o) in [(a, b), (b, a)] {
        if let Some((c, d)) = s.axis() { l.push((c + d * (first - c).dot(d), d)); }
        if let Some((c, n, _)) = round_tube(s, first) { l.push((c, n)); }
        if let Surf::Ball { o: c, .. } = *s { match *o { Surf::Plane { n, .. } => l.push((c + n * (first - c).dot(n), n)), Surf::Ball { o: e, .. } => if let Some(n) = (e - c).normalized() { l.push((c + n * (first - c).dot(n), n)); }, _ => {} } }
    }
    for (c, n) in l {
        let r = p.iter().map(|q| (*q - c).cross(n).norm()).sum::<f64>() / p.len() as f64;
        if r < 2.0 * near || !p.iter().all(|q| (*q - c).dot(n).abs() <= near && ((*q - c).norm() - r).abs() <= near) { continue; }
        // it has to lie in both between the corners too, and go on in one direction
        let turn = way(c, n, p);
        if turn.abs() < 1e-9 || p.windows(2).any(|w| angle(c, n, w[0], w[1]) * turn <= 0.0) || turn.abs() > TAU + 1e-6 { continue; }
        if !p.windows(2).all(|w| { let m = (w[0] + w[1]) * 0.5 - c; let m = m - n * m.dot(n); on(c + m * (r / m.norm().max(1e-300))) }) { continue; }
        return Some(Curve::Circle { c, n: if turn < 0.0 { n * -1.0 } else { n }, r: if shut { r } else { ((first - c).norm() + (last - c).norm()) / 2.0 } });
    }
    let (Surf::Cylinder { o, d, r, .. }, Surf::Plane { o: q, n }) = (match (a, b) { (Surf::Plane { .. }, _) => (*b, *a), _ => (*a, *b) }) else { return None };
    let k = d.dot(n);
    if !(1e-3..0.9999).contains(&k.abs()) { return None; }
    let c = o + d * ((q - o).dot(n) / k);
    let x = (d - n * k).normalized()?;
    let turn = way(c, n, p);
    if turn.abs() < 1e-9 || !p.windows(2).all(|w| angle(c, n, w[0], w[1]) * turn > 0.0) { return None; }
    Some(Curve::Ellipse { c, n: if turn < 0.0 { n * -1.0 } else { n }, x, a: r / k.abs(), b: r })
}

/// Whether the kernel takes a face, by what stands in the file for it.
type Fine = HashMap<u64, bool>;
/// What is the same for every face that is written.
struct Ground { /** The piece of each triangle. */ piece: Vec<usize>, count: usize, /** One triangle of each face. */ some: Vec<usize>, middle: Vec<Vec3>, size: Vec<f64> }
impl Ground {
    fn of(net: &Net, faces: &Faces) -> Self {
        let (piece, count) = net.pieces();
        let mut some = vec![usize::MAX; faces.on.len()];
        let (mut middle, mut size) = (vec![Vec3::ZERO; faces.on.len()], vec![0.0; faces.on.len()]);
        for (t, f) in faces.of.iter().enumerate() { some[*f] = some[*f].min(t); let k = net.across(t).norm(); let [a, b, c] = net.t[t].map(|c| net.at(c)); middle[*f] = middle[*f] + (a + b + c) * (k / 3.0); size[*f] += k; }
        Self { piece, count, some, middle, size }
    }
}

#[derive(Default)]
pub struct Text { out: String, last: usize }
impl Text {
    fn put(&mut self, what: std::fmt::Arguments<'_>) -> usize { self.last += 1; let _ = writeln!(self.out, "#{}={what};", self.last); self.last }
    fn triple(&mut self, what: &str, v: Vec3) -> usize { self.put(format_args!("{what}('',({:?},{:?},{:?}))", v.x, v.y, v.z)) }
    fn place(&mut self, o: Vec3, z: Vec3, x: Vec3) -> usize {
        let (p, z, x) = (self.triple("CARTESIAN_POINT", o), self.triple("DIRECTION", z), self.triple("DIRECTION", x));
        self.put(format_args!("AXIS2_PLACEMENT_3D('',#{p},#{z},#{x})"))
    }
    /// `from` is a corner of the face, `to` its other corners on the whole.
    fn surface(&mut self, s: &Surf, from: Option<Vec3>, middle: Vec3, seam: bool, pole: Option<Vec3>) -> usize {
        // where counting round it begins: at the seam, or else across from where the face is
        let x = |o: Vec3, d: Vec3| { let v = match from { Some(p) if seam => p - o, _ => o - middle }; (v - d * v.dot(d)).normalized().filter(|_| (v - d * v.dot(d)).norm() > 1e-6).unwrap_or(square(d)) };
        match *s {
            Surf::Plane { o, n } => { let a = self.place(o, n, n.cross(if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Y }).normalized().unwrap_or(Vec3::X)); self.put(format_args!("PLANE('',#{a})")) }
            Surf::Cylinder { o, d, r, .. } => { let a = self.place(o + d * (middle - o).dot(d), d, x(o, d)); self.put(format_args!("CYLINDRICAL_SURFACE('',#{a},{r:?})")) }
            Surf::Cone { o, d, t, .. } => { let h = (middle - o).dot(d).max(1e-3); let a = self.place(o + d * h, d, x(o, d)); self.put(format_args!("CONICAL_SURFACE('',#{a},{:?},{:?})", h * t, t.atan())) }
            Surf::Ball { o, r, .. } => { let d = pole.filter(|_| seam).unwrap_or_else(|| square(middle - o)); let a = self.place(o, d, x(o, d)); self.put(format_args!("SPHERICAL_SURFACE('',#{a},{r:?})")) }
            Surf::Ring { o, d, big, r, .. } => { let a = self.place(o, d, x(o, d)); self.put(format_args!("TOROIDAL_SURFACE('',#{a},{big:?},{r:?})")) }
        }
    }
    /// The solids or skins of this, as items of the file.
    pub fn items(&mut self, net: &Net, faces: &Faces, closed: bool) -> Option<Vec<usize>> {
        let plan = faces.plan(net).ok()?;
        let ground = Ground::of(net, faces);
        let whole = self.skins(faces, &plan, &ground, closed, None);
        let piece = &ground.piece;
        Some(if closed { self.solids(net, piece, &whole) } else { let l = list(&whole); vec![self.put(format_args!("SHELL_BASED_SURFACE_MODEL('',({l}))"))] })
    }
    /// A shell for each piece. With `only`, nothing but this face, and only the shell it is in.
    fn skins(&mut self, faces: &Faces, plan: &Plan, ground: &Ground, closed: bool, only: Option<usize>) -> Vec<usize> {
        let Ground { piece, count, some, middle, size } = ground;
        let mut points: HashMap<u32, usize> = HashMap::new();
        let mut ids: HashMap<usize, usize> = HashMap::new();
        let mut shells: Vec<Vec<usize>> = vec![vec![]; if only.is_some() { 1 } else { *count }];
        for f in only.map_or(0..faces.on.len(), |f| f..f + 1).filter(|f| some[*f] != usize::MAX) {
            let s = &faces.on[f];
            let middle = middle[f] * (1.0 / size[f].max(1e-300));
            let mut bounds = vec![];
            let mut seam = None;
            for rim in &plan.rims[f] {
                let (mut ring, mut area, mut o) = (vec![], Vec3::ZERO, None);
                for (n, (e, along)) in rim.iter().enumerate() {
                    if rim.iter().enumerate().any(|(m, q)| m != n && q.0 == *e) { seam = Some(plan.edges[*e].a); }
                    if !ids.contains_key(e) {
                        let Edge { a, b, curve } = &plan.edges[*e];
                        let ends = [a, b].map(|c| if let Some(i) = points.get(c) { *i } else { let p = self.triple("CARTESIAN_POINT", plan.p[c]); let v = self.put(format_args!("VERTEX_POINT('',#{p})")); points.insert(*c, v); v });
                        let (x, y) = (plan.p[a], plan.p[b]);
                        let l = match *curve {
                            Curve::Line => {
                                let (p, d) = (self.triple("CARTESIAN_POINT", x), self.triple("DIRECTION", (y - x).normalized().unwrap_or(Vec3::X)));
                                let v = self.put(format_args!("VECTOR('',#{d},1.)"));
                                self.put(format_args!("LINE('',#{p},#{v})"))
                            }
                            Curve::Circle { c, n, r } => { let v = x - c; let g = self.place(c, n, (v - n * v.dot(n)).normalized().unwrap_or(square(n))); self.put(format_args!("CIRCLE('',#{g},{r:?})")) }
                            Curve::Ellipse { c, n, x, a, b } => { let g = self.place(c, n, x); self.put(format_args!("ELLIPSE('',#{g},{a:?},{b:?})")) }
                        };
                        ids.insert(*e, self.put(format_args!("EDGE_CURVE('',#{},#{},#{l},.T.)", ends[0], ends[1])));
                    }
                    let e = &plan.edges[*e];
                    // how much the rim goes round, with the bow of its arcs
                    let (x, y) = if *along { (plan.p[&e.a], plan.p[&e.b]) } else { (plan.p[&e.b], plan.p[&e.a]) };
                    let o = *o.get_or_insert(x);
                    area = area + (x - o).cross(y - o);
                    if let Curve::Circle { c, n, r } | Curve::Ellipse { c, n, a: r, .. } = e.curve {
                        let t = if e.a == e.b { TAU } else { angle(c, n, plan.p[&e.a], plan.p[&e.b]).rem_euclid(TAU) };
                        area = area + n * (r * r * (t - t.sin()) * if *along { 1.0 } else { -1.0 });
                    }
                }
                if rim.is_empty() { continue; }
                for (e, along) in rim { ring.push((ids[e], *along)); }
                let ring: Vec<usize> = ring.into_iter().map(|(e, along)| self.put(format_args!("ORIENTED_EDGE('',*,*,#{e},{})", if along { ".T." } else { ".F." }))).collect();
                let l = self.put(format_args!("EDGE_LOOP('',({}))", list(&ring)));
                bounds.push((if let Surf::Plane { n, .. } = s { area.dot(*n) } else { area.norm() }, l));
            }
            bounds.sort_by(|a, b| b.0.total_cmp(&a.0));
            let bounds: Vec<usize> = bounds.iter().enumerate().map(|(i, b)| self.put(format_args!("{}('',#{},.T.)", if i == 0 { "FACE_OUTER_BOUND" } else { "FACE_BOUND" }, b.1))).collect();
            let u = self.surface(s, seam.map(|c| plan.p[&c]), middle, seam.is_some(), plan.poles.get(&f).copied());
            shells[if only.is_some() { 0 } else { piece[some[f]] }].push(self.put(format_args!("ADVANCED_FACE('',({}),#{u},{})", list(&bounds), if s.out() { ".T." } else { ".F." })));
        }
        let kind = if closed { "CLOSED_SHELL" } else { "OPEN_SHELL" };
        shells.iter().map(|f| if f.is_empty() { 0 } else { self.put(format_args!("{kind}('',({}))", list(f))) }).collect()
    }
    /// A solid for every skin, and the hollows in the solid around them.
    fn solids(&mut self, net: &Net, piece: &[usize], shells: &[usize]) -> Vec<usize> {
        let mut volume = vec![0.0; shells.len()];
        let mut first = vec![0; shells.len()];
        for t in (0..net.t.len()).rev() { let [a, b, c] = net.t[t].map(|c| net.at(c)); volume[piece[t]] += a.dot(b.cross(c)) / 6.0; first[piece[t]] = t; }
        // What has no volume is a scrap of the program that made the triangles.
        for v in &mut volume { if v.abs() < 1e-6 { *v = 0.0; } }
        let mut hollows: Vec<Vec<usize>> = vec![vec![]; shells.len()];
        for (i, v) in volume.iter().enumerate().filter(|v| *v.1 < 0.0) {
            let p = net.at(net.t[first[i]][0]);
            let around = (0..shells.len()).filter(|j| volume[*j] > v.abs() && inside(net, p, |t| piece[t] == *j)).min_by(|a, b| volume[*a].total_cmp(&volume[*b]));
            if let Some(j) = around { hollows[j].push(i); }
        }
        let mut out = vec![];
        for i in 0..shells.len() {
            // A hollow in nothing is a solid that was turned inside out.
            if volume[i] < 0.0 && !hollows.iter().any(|h| h.contains(&i)) { let s = self.put(format_args!("ORIENTED_CLOSED_SHELL('',*,#{},.F.)", shells[i])); out.push(self.put(format_args!("MANIFOLD_SOLID_BREP('',#{s})"))); }
            if volume[i] <= 0.0 { continue; }
            if hollows[i].is_empty() { out.push(self.put(format_args!("MANIFOLD_SOLID_BREP('',#{})", shells[i]))); continue; }
            let inner: Vec<usize> = hollows[i].iter().map(|h| self.put(format_args!("ORIENTED_CLOSED_SHELL('',*,#{},.T.)", shells[*h]))).collect();
            out.push(self.put(format_args!("BREP_WITH_VOIDS('',#{},({}))", shells[i], list(&inner))));
        }
        out
    }
    pub fn end(mut self, items: &[usize], closed: bool) -> String {
        let l = self.put(format_args!("(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))"));
        let a = self.put(format_args!("(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))"));
        let s = self.put(format_args!("(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT())"));
        let u = self.put(format_args!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-04),#{l},'distance_accuracy_value','')"));
        let c = self.put(format_args!("(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{u})) GLOBAL_UNIT_ASSIGNED_CONTEXT((#{l},#{a},#{s})) REPRESENTATION_CONTEXT('',''))"));
        let shape = self.put(format_args!("{}('',({}),#{c})", if closed { "ADVANCED_BREP_SHAPE_REPRESENTATION" } else { "MANIFOLD_SURFACE_SHAPE_REPRESENTATION" }, list(items)));
        let app = self.put(format_args!("APPLICATION_CONTEXT('automotive design')"));
        let pc = self.put(format_args!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
        let p = self.put(format_args!("PRODUCT('Mesh','Mesh','',(#{pc}))"));
        let f = self.put(format_args!("PRODUCT_DEFINITION_FORMATION('','',#{p})"));
        let dc = self.put(format_args!("PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"));
        let d = self.put(format_args!("PRODUCT_DEFINITION('design','',#{f},#{dc})"));
        let ds = self.put(format_args!("PRODUCT_DEFINITION_SHAPE('','',#{d})"));
        self.put(format_args!("SHAPE_DEFINITION_REPRESENTATION(#{ds},#{shape})"));
        format!("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n", self.out)
    }
}
fn list(l: &[usize]) -> String { l.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",") }

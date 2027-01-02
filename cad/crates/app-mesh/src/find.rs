//! Finds the round faces that triangles stand for. A program that writes a cylinder as triangles puts their corners exactly on it, so a face is
//! only taken for round if all of its corners lie on the same surface, as exactly as the file has them.
use crate::net::{Net, Side};
use crate::step::Faces;
use crate::surf::{Surf, ball, circle, square, tip};
use kern_math::Vec3;
use std::collections::{HashMap, HashSet, VecDeque};

/// Two flat faces that stand for one round face are not bent more than this against each other, in radians: 32 degrees.
const BEND: f64 = 0.56;

struct Facet { corners: Vec<u32>, n: Vec3, mid: Vec3, area: f64, beside: Vec<(usize, Side)> }
/// Surfaces with the flat faces that stand for them.
type Found = Vec<(Surf, Vec<usize>)>;
struct Look<'a> { net: &'a Net, of: &'a [usize], l: Vec<Facet>, tol: f64, taken: Vec<bool>, /** How many facets go round each corner. */ round: Vec<u32> }

/// What the flat faces of a net are behind the triangles.
pub fn find(net: &Net, of: &[usize], planes: &[(Vec3, Vec3)]) -> Faces {
    let size = net.p.iter().flat_map(|p| [p.x.abs(), p.y.abs(), p.z.abs()]).fold(0.0, f64::max);
    // files have about seven digits, and those written as text often no more than four after the point
    let tol = 2.4e-6 * size + (6e-5f64).min(1e-5 * size);
    let mut l: Vec<Facet> = planes.iter().map(|p| Facet { corners: vec![], n: p.1, mid: Vec3::ZERO, area: 0.0, beside: vec![] }).collect();
    for (t, f) in of.iter().enumerate() { l[*f].area += net.across(t).norm() * 0.5; l[*f].corners.extend(net.t[t]); }
    for s in 0..net.twin.len() {
        let Some(g) = net.twin[s].map(|o| of[o / 3]) else { continue };
        let f = of[s / 3];
        if f != g && l[f].n.dot(l[g].n) > BEND.cos() && !l[f].beside.iter().any(|b| b.0 == g) { l[f].beside.push((g, s)); }
    }
    let mut round = vec![0; net.p.len()];
    for f in &mut l { f.corners.sort_unstable(); f.corners.dedup(); f.mid = f.corners.iter().fold(Vec3::ZERO, |s, c| s + net.at(*c)) * (1.0 / f.corners.len().max(1) as f64); for c in &f.corners { round[*c as usize] += 1; } }
    let taken = vec![false; l.len()];
    let mut k = Look { net, of, l, tol, taken, round };
    let mut found: Found = vec![];
    k.balls(&mut found);
    k.cylinders(&mut found);
    k.bent(&mut found);
    k.rings(&mut found);
    k.turned(&mut found);
    k.any(&mut found);
    k.bent(&mut found);
    k.rings(&mut found);
    k.rest(&mut found);
    let mut all = Faces { of: of.to_vec(), on: planes.iter().map(|(o, n)| Surf::Plane { o: *o, n: *n }).collect(), tol, planes: planes.len() };
    let mut to: HashMap<usize, usize> = HashMap::new();
    for (s, l) in &found { all.on.push(*s); for f in l { to.insert(*f, all.on.len() - 1); } }
    for f in &mut all.of { if let Some(n) = to.get(f) { *f = *n; } }
    if !found.is_empty() { neat(net, &mut all); }
    all
}

impl Look<'_> {
    fn at(&self, c: u32) -> Vec3 { self.net.at(c) }
    fn points(&self, l: &[usize]) -> Vec<Vec3> { let mut c: Vec<u32> = l.iter().flat_map(|f| self.l[*f].corners.iter().copied()).collect(); c.sort_unstable(); c.dedup(); c.into_iter().map(|c| self.at(c)).collect() }
    /// Whether a flat face stands for a piece of this.
    fn fits(&self, f: usize, s: &Surf, tol: f64) -> bool {
        let q = &self.l[f];
        let side = if s.out() { 1.0 } else { -1.0 };
        if !q.corners.iter().all(|c| { let p = self.at(*c); s.off(p).abs() <= tol && s.up(p).dot(q.n) * side > BEND.cos() }) { return false; }
        // it is no wide piece either: the triangles of a pyramid are none of a cone
        let Some((o, d)) = s.axis() else { return true };
        let v = |p: Vec3| { let v = p - o; v - d * v.dot(d) };
        let m = v(q.mid);
        q.corners.iter().all(|c| { let w = v(self.at(*c)); w.norm() < 4.0 * self.tol || m.cross(w).norm().atan2(m.dot(w)) < BEND * 0.6 })
    }
    /// All around this one that fit, no more than `most`.
    fn flood(&self, from: usize, s: &Surf, tol: f64, most: usize) -> Vec<usize> {
        let mut seen: HashSet<usize> = [from].into();
        let (mut out, mut open) = (vec![], VecDeque::from([from]));
        while let Some(f) = open.pop_front() {
            if !self.fits(f, s, tol) { continue; }
            out.push(f);
            if out.len() >= most { break; }
            for (g, _) in &self.l[f].beside { if !self.taken[*g] && seen.insert(*g) { open.push_back(*g); } }
        }
        out
    }
    /// From a first guess at a few faces to all that belong to it, with the surface fitted better the more there are.
    fn grown(&self, from: usize, mut s: Surf, least: usize) -> Option<(Surf, Vec<usize>)> {
        let mut last = 0;
        let mut l = vec![];
        for round in 0..14u32 {
            let most = if round < 9 { 10 << (2 * round.min(9)) } else { usize::MAX };
            let near = self.l[from].corners.iter().map(|c| self.at(*c).dist(self.l[from].mid)).fold(0.0, f64::max);
            let loose = match round { 0 => (20.0 * self.tol).max(4e-3 * near), 1 => 6.0 * self.tol, _ => 2.0 * self.tol };
            l = self.flood(from, &s, loose, most);
            if l.len() < least { return None; }
            s = s.fitted(&self.points(&l))?;
            if round > 1 && l.len() == last && l.len() < most { break; }
            last = l.len();
        }
        let l2 = self.flood(from, &s, 2.0 * self.tol, usize::MAX);
        (l2.len() >= least && l2.len() * 10 >= l.len() * 9).then_some((s, l2))
    }
    /// Takes these for a surface, and with a ball or a ring everything else that lies on it: a flat strip can lie between its parts.
    fn add(&mut self, out: &mut Found, s: Surf, l: Vec<usize>) {
        self.take(&l);
        if !matches!(s, Surf::Ball { .. } | Surf::Ring { .. }) { out.push((s, l)); return; }
        // strips of it that were taken for cylinders before
        for (c, l) in out.iter_mut() { if matches!(c, Surf::Cylinder { .. } | Surf::Cone { .. }) && l.iter().all(|f| self.fits(*f, &s, 2.0 * self.tol)) { for f in std::mem::take(l) { self.taken[f] = false; } } }
        out.push((s, l));
        for f in 0..self.l.len() {
            if self.taken[f] || !self.fits(f, &s, 2.0 * self.tol) { continue; }
            let l = self.flood(f, &s, 2.0 * self.tol, usize::MAX);
            if l.len() > 1 { self.take(&l); out.push((s, l)); }
        }
    }
    fn take(&mut self, l: &[usize]) { for f in l { self.taken[*f] = true; } }
    /// How many corners have only these faces around them.
    fn inner(&self, l: &[usize]) -> usize { let mut n: HashMap<u32, u32> = HashMap::new(); for f in l { for c in &self.l[*f].corners { *n.entry(*c).or_default() += 1; } } n.iter().filter(|(c, n)| self.round[**c as usize] == **n).count() }
    /// Whether the steps from each face to the next are alike, as programs make them. Few faces could also have been meant as they are.
    fn even(&self, l: &[usize], s: &Surf) -> bool {
        if l.len() >= 7 { return true; }
        // and equally wide round the axis: a flat face between two bevels is none of a cylinder
        if let Some((o, d)) = s.axis() {
            let v = |p: Vec3| { let v = p - o; v - d * v.dot(d) };
            let wide: Vec<f64> = l.iter().map(|f| { let m = v(self.l[*f].mid); let a = self.l[*f].corners.iter().map(|c| v(self.at(*c))).filter(|w| w.norm() > 4.0 * self.tol).map(|w| m.cross(w).dot(d).atan2(m.dot(w))).fold((0.0f64, 0.0f64), |s, a| (s.0.min(a), s.1.max(a))); a.1 - a.0 }).collect();
            let (lo, hi) = wide.iter().fold((f64::INFINITY, 0.0f64), |s, v| (s.0.min(*v), s.1.max(*v)));
            if hi > 1.06 * lo + 2e-3 { return false; }
        }
        let own: HashSet<usize> = l.iter().copied().collect();
        let b: Vec<f64> = l.iter().flat_map(|f| self.l[*f].beside.iter().filter(|g| own.contains(&g.0) && g.0 > *f).map(|g| self.l[*f].n.angle(self.l[g.0].n))).collect();
        // two triangles that lie as good as flat beside each other are one step
        let most = b.iter().copied().fold(0.0, f64::max);
        let b: Vec<f64> = b.into_iter().filter(|v| *v > 0.03 * most).collect();
        let (lo, hi) = b.iter().fold((f64::INFINITY, 0.0f64), |s, v| (s.0.min(*v), s.1.max(*v)));
        b.len() >= 2 && hi < 1.04 * lo + 2e-4
    }

    fn balls(&mut self, out: &mut Found) {
        for f in 0..self.l.len() {
            if self.taken[f] || self.l[f].beside.len() < 3 || self.l[f].corners.len() > 4 { continue; }
            let l: Vec<usize> = std::iter::once(f).chain(self.l[f].beside.iter().map(|b| b.0)).filter(|g| !self.taken[*g]).collect();
            let p = self.points(&l);
            let Some(s) = (if p.len() > 4 { ball(&p) } else { None }) else { continue };
            let Surf::Ball { r, .. } = s else { continue };
            // a first look, so that not every flat place is gone through
            if r > 40.0 * p.iter().map(|q| q.dist(self.l[f].mid)).fold(0.0, f64::max) || p.iter().any(|q| s.off(*q).abs() > 40.0 * self.tol + 4e-3 * r) { continue; }
            let s = s.turned(s.up(self.l[f].mid).dot(self.l[f].n) > 0.0);
            if let Some((s, mut l)) = self.grown(f, s, 8) {
                // a flat end lies with its rim on a ball too, and one strip round it with both of its rims: what is much wider than the others is meant flat
                let wide = |f: usize| self.l[f].corners.iter().map(|c| self.at(*c).dist(self.l[f].mid)).fold(0.0, f64::max);
                let mut w: Vec<f64> = l.iter().map(|f| wide(*f)).collect();
                w.sort_by(f64::total_cmp);
                let most = 3.0 * w[w.len() / 2];
                l.retain(|f| self.l[*f].corners.len() <= 4 || wide(*f) <= most);
                if l.len() >= 8 && self.inner(&l) >= 4 && !self.two_rims(&s, &l) { self.add(out, s, l); }
            }
        }
    }
    /// Whether all corners lie on two circles round the same axis. Through such a pair there is always a ball: a flat end and the first strip of
    /// the round beside it are none.
    fn two_rims(&self, s: &Surf, l: &[usize]) -> bool {
        let Surf::Ball { o, .. } = s else { return false };
        let Some(end) = l.iter().max_by_key(|f| self.l[**f].corners.len()).filter(|f| self.l[**f].corners.len() > 4) else { return false };
        self.levels(*o, self.l[*end].n, l) < 3
    }
    /// Whether the faces lie side by side along the axis, as programs write a cylinder.
    fn staves(&self, d: Vec3, l: &[usize]) -> bool {
        let own: HashSet<usize> = l.iter().copied().collect();
        let (mut along, mut all) = (0.0, 0.0);
        for f in l { for (g, s) in &self.l[*f].beside { if own.contains(g) {
            let (a, b) = self.net.ends(*s);
            let v = self.at(b) - self.at(a);
            // the bend counts, by how much there is of it: thin triangles look anywhere
            let is = self.l[*f].n.angle(self.l[*g].n) * self.l[*f].area.min(self.l[*g].area);
            all += is;
            if v.cross(d).norm() <= 3.0 * self.tol + 1e-3 * v.norm() { along += is; }
        } } }
        along >= 0.9 * all
    }
    /// How far the faces are turned against each other at most, seen from the first.
    fn bend(&self, l: &[usize]) -> f64 { l.iter().map(|f| self.l[*f].n.angle(self.l[l[0]].n)).fold(0.0, f64::max) }
    /// Pieces of cylinders side by side, equally thick but turned against each other, are a ring.
    fn bent(&mut self, out: &mut Found) {
        let mut i = 0;
        while i < out.len() {
            if let Some((t, l)) = self.ring_of(out, i) { let k: HashSet<usize> = l.iter().copied().collect(); for f in out.iter_mut() { f.1.retain(|f| !k.contains(f)); } self.add(out, t, l); }
            i += 1;
        }
        out.retain(|f| !f.1.is_empty());
    }
    fn ring_of(&mut self, out: &Found, i: usize) -> Option<(Surf, Vec<usize>)> {
        let (Surf::Cylinder { o, d, r, out: is }, l) = (out[i].0, &out[i].1) else { return None };
        let middle = |o: Vec3, d: Vec3, l: &[usize]| { let m = l.iter().fold(Vec3::ZERO, |s, f| s + self.l[*f].mid) * (1.0 / l.len().max(1) as f64); o + d * (m - o).dot(d) };
        let next: HashSet<usize> = l.iter().flat_map(|f| self.l[*f].beside.iter().map(|b| b.0)).collect();
        let (t, all) = out.iter().enumerate().filter(|(k, f)| *k != i && f.1.iter().any(|f| next.contains(f))).find_map(|(_, (s, m))| {
            let Surf::Cylinder { o: p, d: e, r: q, out: so } = *s else { return None };
            if so != is || (r - q).abs() > 0.03 * r || d.cross(e).norm() < 1e-4 || d.dot(e).abs() < BEND.cos() { return None; }
            let n = d.cross(e).normalized()?;
            let (p, q) = (middle(o, d, l), middle(p, e, m));
            // where the lines square to both axes meet
            let (a, b) = (n.cross(d), n.cross(e));
            let h = (q - p).cross(b).dot(n) / a.cross(b).dot(n);
            let c = p + a * h;
            let both: Vec<usize> = l.iter().chain(m).copied().collect();
            let at = self.points(&both);
            let t = Surf::Ring { o: c, d: n, big: h.abs(), r, out: is }.fitted(&at)?;
            at.iter().all(|p| t.off(*p).abs() <= 2.0 * self.tol).then_some((t, both))
        })?;
        // all that lies on it is free for it
        let mine: Vec<usize> = out.iter().filter(|(s, l)| matches!(s, Surf::Cylinder { .. }) && l.iter().all(|f| self.fits(*f, &t, 4.0 * self.tol))).flat_map(|f| f.1.iter().copied()).collect();
        for f in &mine { self.taken[*f] = false; }
        let new = self.grown(all[0], t, all.len());
        for f in &mine { self.taken[*f] = true; }
        let (t, m) = new?;
        let (o, d) = t.axis()?;
        if self.levels(o, d, &m) < 3 { return None; }
        for f in &mine { if !m.contains(f) && !self.fits(*f, &t, 2.0 * self.tol) { self.taken[*f] = true; } else { self.taken[*f] = false; } }
        Some((t, m))
    }
    /// Cylinders made of any triangles, not of staves.
    fn any(&mut self, out: &mut Found) {
        for f in 0..self.l.len() {
            if self.taken[f] { continue; }
            let mut l = vec![f];
            for _ in 0..3 { let more: Vec<usize> = l.iter().flat_map(|f| self.l[*f].beside.iter().map(|b| b.0)).filter(|g| !self.taken[*g]).collect(); l.extend(more); l.sort_unstable(); l.dedup(); }
            // all of them look away from the axis
            let mut d = Vec3::ZERO;
            for g in &l { for h in &l { let c = self.l[*g].n.cross(self.l[*h].n); d = d + if c.dot(d) < 0.0 { c * -1.0 } else { c }; } }
            let Some(d) = d.normalized() else { continue };
            let p = self.points(&l);
            let n = self.l[f].n;
            let Some(n) = (n - d * n.dot(d)).normalized() else { continue };
            let y = d.cross(n);
            let o = self.l[f].mid;
            let mut q: Vec<[f64; 2]> = p.iter().map(|p| [(*p - o).dot(n), (*p - o).dot(y)]).collect();
            q.sort_by(|a, b| a[1].total_cmp(&b[1]));
            if q.len() < 8 { continue; }
            let Some((c, r)) = circle(q[0], q[q.len() / 2], q[q.len() - 1]) else { continue };
            let s = Surf::Cylinder { o: o + n * c[0] + y * c[1], d, r, out: true };
            let Some(s) = s.turned(s.up(o).dot(self.l[f].n) > 0.0).fitted(&p) else { continue };
            if p.iter().any(|p| s.off(*p).abs() > 20.0 * self.tol) { continue; }
            let Some((s, l)) = self.grown(f, s, 7) else { continue };
            if self.points(&l).len() >= 12 && self.bend(&l) > 0.3 { self.take(&l); out.push((s, l)); }
        }
    }
    /// Cylinders made of staves.
    fn cylinders(&mut self, out: &mut Found) {
        for f in 0..self.l.len() {
            for b in 0..self.l[f].beside.len() {
                let (g, side) = self.l[f].beside[b];
                if self.taken[f] { break; }
                if self.taken[g] || g < f { continue; }
                let (a, e) = self.net.ends(side);
                let (a, e) = (self.at(a), self.at(e));
                let Some(d) = (e - a).normalized() else { continue };
                let (x, y) = { let x = square(d); (x, d.cross(x)) };
                let flat = |p: Vec3| [(p - a).dot(x), (p - a).dot(y)];
                // the corner of each that is farthest from the side between them
                let far = |f: usize| self.l[f].corners.iter().map(|c| flat(self.at(*c))).max_by(|p, q| p[0].hypot(p[1]).total_cmp(&q[0].hypot(q[1]))).unwrap_or([0.0; 2]);
                let Some((c, r)) = circle(far(f), [0.0, 0.0], far(g)) else { continue };
                let s = Surf::Cylinder { o: a + x * c[0] + y * c[1], d, r, out: true };
                let s = s.turned(s.up(self.l[f].mid).dot(self.l[f].n) > 0.0);
                let Some((s, l)) = self.grown(f, s, 3) else { continue };
                if !self.staves(s.axis().map_or(d, |a| a.1), &l) || !self.even(&l, &s) { continue; }
                // a piece of a ring, cut off where one face ends beside the next, is as straight as a cylinder
                let more = [0, l.len() / 2, l.len() - 1].into_iter().find_map(|k| self.turned_at(l[k]).filter(|(_, m)| m.len() > l.len()));
                let (s, l) = more.unwrap_or((s, l));
                self.add(out, s, l);
            }
        }
    }
    /// What is left between them: thin triangles that lie on a face beside them, so thin that nobody can tell where they look.
    fn rest(&mut self, out: &mut Found) {
        let mut of: Vec<Option<usize>> = vec![None; self.l.len()];
        for (k, (_, l)) in out.iter().enumerate() { for f in l { of[*f] = Some(k); } }
        let mut next: Vec<Vec<usize>> = vec![vec![]; self.l.len()];
        for s in 0..self.net.twin.len() { if let Some(o) = self.net.twin[s] { let (f, g) = (self.of[s / 3], self.of[o / 3]); if f != g { next[f].push(g); } } }
        let mut own: Vec<Vec<usize>> = vec![vec![]; self.l.len()];
        for (t, f) in self.of.iter().enumerate() { own[*f].push(t); }
        // a strip round the top of a ring is flat, but only a little away from it everywhere
        let like = |s: &Surf, f: usize| s.curved() && own[f].iter().all(|t| { let p = self.net.t[*t].map(|c| self.at(c)); let m = (p[0] + p[1] + p[2]) * (1.0 / 3.0); let far = p.iter().map(|q| q.dist(m)).fold(0.0, f64::max); s.off(m).abs() < 0.12 * far && s.outward(m).dot(self.l[f].n) > 0.93 });
        // but a flat end is meant flat: its middle lies in it, and it is much wider than what is round it
        let wide = |f: usize| self.l[f].corners.iter().map(|c| self.at(*c).dist(self.l[f].mid)).fold(0.0, f64::max);
        let most: Vec<f64> = out.iter().map(|(_, l)| { let mut w: Vec<f64> = l.iter().map(|f| wide(*f)).collect(); w.sort_by(f64::total_cmp); w.get(w.len() / 2).map_or(0.0, |w| 3.0 * w) }).collect();
        let flat = |f: usize, k: usize| self.l[f].corners.len() > 4 && wide(f) > most[k] && { let (m, n) = (self.l[f].mid, self.l[f].n); own[f].iter().any(|t| { let p = self.net.t[*t].map(|c| self.at(c)); (0..3).all(|i| (p[(i + 1) % 3] - p[i]).cross(m - p[i]).dot(n) >= 0.0) }) };
        // but a flat end that the axis goes through is no strip, however small it is
        let end = |s: &Surf, f: usize| s.axis().is_some_and(|(o, d)| own[f].iter().any(|t| {
            let p = self.net.t[*t].map(|c| self.at(c) - o);
            let w = [0, 1, 2].map(|i| p[i].cross(p[(i + 1) % 3]).dot(d));
            w.iter().all(|w| *w >= -1e-12) || w.iter().all(|w| *w <= 1e-12)
        }));
        let mut taken = vec![];
        for _ in 0..3 {
            let mut any = false;
            for f in 0..self.l.len() {
                if of[f].is_some() { continue; }
                let p: Vec<Vec3> = self.l[f].corners.iter().map(|c| self.at(*c)).collect();
                let (a, b) = { let m = p[0]; let b = p.iter().copied().max_by(|x, y| x.dist(m).total_cmp(&y.dist(m))).unwrap_or(m); (m, b) };
                let wide = match (b - a).normalized() { Some(d) => p.iter().map(|q| (*q - a).cross(d).norm()).fold(0.0, f64::max), None => 0.0 };
                let Some(k) = next[f].iter().filter_map(|g| of[*g]).find(|k| { let s = &out[*k].0; p.iter().all(|q| s.off(*q).abs() <= 2.0 * self.tol) && (wide < 30.0 * self.tol || wide < 0.01 * a.dist(b) || like(s, f) && !end(s, f) && !flat(f, *k)) }) else { continue };
                of[f] = Some(k);
                out[k].1.push(f);
                taken.push(f);
                any = true;
            }
            if !any { break; }
        }
        self.take(&taken);
        // what was in two parts because of them is one
        loop {
            let two = (0..self.l.len()).find_map(|f| { let a = of[f]?; next[f].iter().find_map(|g| { let b = of[*g]?; (a != b && out[b].1.len() <= out[a].1.len() && out[a].0.out() == out[b].0.out() && std::mem::discriminant(&out[a].0) == std::mem::discriminant(&out[b].0) && self.points(&out[b].1).iter().all(|p| out[a].0.off(*p).abs() <= 2.0 * self.tol)).then_some((a, b)) }) });
            let Some((a, b)) = two else { break };
            let l = std::mem::take(&mut out[b].1);
            for f in &l { of[*f] = Some(a); }
            out[a].1.extend(l);
        }
        out.retain(|f| !f.1.is_empty());
    }
    /// The rounds where a cylinder goes over into another face: rings with the same axis.
    fn rings(&mut self, out: &mut Found) {
        for k in 0..out.len() {
            let (s, l) = out[k].clone();
            let Surf::Cylinder { o, d, .. } = s else { continue };
            let next: Vec<usize> = l.iter().flat_map(|f| self.l[*f].beside.iter().map(|b| b.0)).collect();
            for f in next {
                if self.taken[f] { continue; }
                let Some((t, mut l)) = self.ring(f, o, d, Some(&s)) else { continue };
                // the middle strip of a ring is a cylinder too, but there is more to a ring
                if out[k].1.iter().all(|f| self.fits(*f, &t, 2.0 * self.tol)) { l.append(&mut out[k].1); out[k] = (t, l.clone()); self.take(&l); break; }
                self.add(out, t, l);
            }
        }
        out.retain(|f| !f.1.is_empty());
    }
    /// How many different heights and widths the corners of these faces have, seen from the side of an axis.
    fn levels(&self, o: Vec3, d: Vec3, l: &[usize]) -> usize {
        let mut q: Vec<[f64; 2]> = vec![];
        for p in self.points(l) { let v = p - o; let h = v.dot(d); let a = [(v - d * h).norm(), h]; if q.len() < 6 && !q.iter().any(|b| (a[0] - b[0]).hypot(a[1] - b[1]) < 10.0 * self.tol) { q.push(a); } }
        q.len()
    }
    /// The ring round this axis that one face stands for, next to a cylinder if there is one.
    fn ring(&self, f: usize, o: Vec3, d: Vec3, beside: Option<&Surf>) -> Option<(Surf, Vec<usize>)> {
                // seen from the side, half a cut through it: how far from the axis and how high
                let side = |p: Vec3| { let v = p - o; let h = v.dot(d); [(v - d * h).norm(), h] };
                let mut l: Vec<usize> = vec![f];
                for _ in 0..2 { let more: Vec<usize> = l.iter().flat_map(|f| self.l[*f].beside.iter().map(|b| b.0)).filter(|g| !self.taken[*g]).collect(); l.extend(more); l.sort_unstable(); l.dedup(); }
                let mut p: Vec<[f64; 2]> = vec![];
                let start = self.l[f].corners.iter().map(|c| side(self.at(*c))).min_by(|a, b| { let k = |q: &[f64; 2]| beside.map_or(0.0, |s| s.off(o + square(d) * q[0] + d * q[1]).abs()); k(a).total_cmp(&k(b)) }).unwrap_or([0.0; 2]);
                let mut q: Vec<[f64; 2]> = l.iter().flat_map(|f| self.l[*f].corners.iter()).map(|c| side(self.at(*c))).collect();
                q.push(start);
                q.sort_by(|a, b| { let k = |q: &[f64; 2]| (q[0] - start[0]).hypot(q[1] - start[1]); k(a).total_cmp(&k(b)) });
                for v in q { if p.last().is_none_or(|w| (v[0] - w[0]).hypot(v[1] - w[1]) > 10.0 * self.tol) { p.push(v); } if p.len() == 3 { break; } }
                let [a, b, c] = p[..] else { return None };
                let (m, r) = circle(a, b, c)?;
                if m[0] < 10.0 * self.tol { return None; }
                let t = Surf::Ring { o: o + d * m[1], d, big: m[0], r, out: true };
                let t = t.turned(t.up(self.l[f].mid).dot(self.l[f].n) > 0.0);
                let (t, l) = self.grown(f, t, 4)?;
                // two strips fit many rings
                let (o, d) = t.axis()?;
                (self.levels(o, d, &l) >= if beside.is_some() { 3 } else { 4 }).then_some((t, l))
    }
    /// Cones, and rings that no cylinder goes over into. Of both, faces beside each other round the axis are like a piece of a cone.
    fn turned(&mut self, out: &mut Found) {
        for f in 0..self.l.len() { if !self.taken[f] && let Some((s, l)) = self.turned_at(f) { self.add(out, s, l); } }
    }
    fn turned_at(&self, f: usize) -> Option<(Surf, Vec<usize>)> {
            let near: Vec<usize> = self.l[f].beside.iter().map(|b| b.0).collect();
            for (i, g) in near.iter().enumerate() { for h in &near[i + 1..] {
                if self.taken[f] || self.taken[*g] || self.taken[*h] { continue; }
                let n = [*g, f, *h].map(|f| self.l[f].n);
                // the same step from the first to the second and from there to the third
                let (u, v) = (n[1] - n[0], n[2] - n[1]);
                if (u.norm() - v.norm()).abs() > 0.05 * u.norm() { continue; }
                let Some(d) = u.cross(v).normalized() else { continue };
                if u.cross(v).norm() < 1e-7 { continue; }
                let Some(o) = tip([*g, f, *h].map(|f| (self.l[f].mid, self.l[f].n))) else { continue };
                let v = self.l[f].mid - o;
                let d = if v.dot(d) < 0.0 { d * -1.0 } else { d };
                let k = self.l[f].corners.iter().map(|c| self.at(*c) - o).max_by(|a, b| a.norm().total_cmp(&b.norm())).unwrap_or(v);
                let t = (k - d * k.dot(d)).norm() / k.dot(d);
                if !(1e-3..1e3).contains(&t) { continue; }
                let s = Surf::Cone { o, d, t, out: true };
                let s = s.turned(s.up(self.l[f].mid).dot(self.l[f].n) > 0.0);
                let Some((s, l)) = self.grown(f, s, 4) else { continue };
                if !self.even(&l, &s) { continue; }
                let (o, d) = s.axis().unwrap_or((o, d));
                if let Some((t, m)) = self.ring(f, o, d, None) && m.len() > l.len() { return Some((t, m)); }
                return Some((s, l));
            } }
        None
    }
}

/// The roundest number that is no farther away than this.
fn even_number(v: f64, tol: f64) -> f64 { for k in [1.0, 2.0, 10.0, 20.0, 100.0, 1000.0, 10_000.0] { let r = (v * k).round() / k; if (r - v).abs() <= tol { return r; } } v }

/// Files have few digits, so nothing in them is quite straight and no hole quite 6 mm wide. What comes as near to such a number or a direction as
/// the file is exact, is made so.
fn neat(net: &Net, f: &mut Faces) {
    let mut corners: Vec<Vec<u32>> = vec![vec![]; f.on.len()];
    for (t, k) in f.of.iter().enumerate() { corners[*k].extend(net.t[t]); }
    let points: Vec<Vec<Vec3>> = corners.into_iter().map(|mut c| { c.sort_unstable(); c.dedup(); c.into_iter().map(|c| net.at(c)).collect() }).collect();
    let tol = f.tol;
    // directions in use, the straight ones first
    let mut ways: Vec<Vec3> = vec![Vec3::Z, Vec3::X, Vec3::Y];
    // so much a direction may turn if the points of the face are as far apart as this
    let along = |ways: &mut Vec<Vec3>, d: Vec3, size: f64| {
        let give = (4.0 * tol / size.max(1e-9)).min(2e-3);
        for w in ways.iter() { if w.cross(d).norm() < give { return if w.dot(d) < 0.0 { *w * -1.0 } else { *w }; } }
        ways.push(d);
        d
    };
    // the largest first: the others go by them
    let size = |p: &[Vec3]| { let m = p.iter().fold(Vec3::ZERO, |a, b| a + *b) * (1.0 / p.len().max(1) as f64); p.iter().map(|q| q.dist(m)).fold(0.0, f64::max) };
    let mut order: Vec<(f64, usize)> = (0..f.on.len()).filter(|k| !points[*k].is_empty()).map(|k| (size(&points[k]), k)).collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let good = |s: &Surf, p: &[Vec3], tol: f64| p.iter().all(|q| s.off(*q).abs() <= tol);
    let place = |o: Vec3| Vec3::new(even_number(o.x, tol), even_number(o.y, tol), even_number(o.z, tol));
    let mut axes: Vec<(Vec3, Vec3)> = vec![];
    for (size, k) in order {
        let (p, was) = (&points[k], f.on[k]);
        let best = if let Surf::Plane { .. } = was { if p.len() > 3 { was.fitted(p).unwrap_or(was) } else { was } } else { was };
        let straight = |d: Vec3| d.x.abs().max(d.y.abs()).max(d.z.abs()) == 1.0;
        let axis = |axes: &mut Vec<(Vec3, Vec3)>, o: Vec3, d: Vec3| -> Vec3 {
            for (a, e) in axes.iter() { if e.cross(d).norm() < 1e-12 { let v = o - *a; let v = v - d * v.dot(d); if v.norm() < 3.0 * tol { let (o, h) = (o - v, (o - v).dot(d)); return if straight(d) { o + d * (even_number(h.abs(), tol) * h.signum() - h) } else { o }; } } }
            let o = if straight(d) { place(o) } else { o };
            axes.push((o, d));
            o
        };
        let new = match best {
            Surf::Plane { o, n } => { let n = along(&mut ways, n, size); let h = o.dot(n); Surf::Plane { o: if straight(n) { o + n * (even_number(h.abs(), tol) * h.signum() - h) } else { o }, n } }
            Surf::Cylinder { o, d, r, out } => { let d = along(&mut ways, d, size); Surf::Cylinder { o: axis(&mut axes, o, d), d, r: even_number(r, tol), out } }
            Surf::Cone { o, d, t, out } => { let d = along(&mut ways, d, size); let a = t.atan().to_degrees(); let t = (even_number(a, 40.0 * tol / size.max(tol)).to_radians()).tan(); Surf::Cone { o: axis(&mut axes, o, d), d, t, out } }
            Surf::Ball { o, r, out } => Surf::Ball { o: place(o), r: even_number(r, tol), out },
            Surf::Ring { o, d, big, r, out } => { let d = along(&mut ways, d, size); Surf::Ring { o: axis(&mut axes, o, d), d, big: even_number(big, tol), r: even_number(r, tol), out } }
        };
        f.on[k] = if good(&new, p, 4.0 * tol) { new } else { best };
    }
}

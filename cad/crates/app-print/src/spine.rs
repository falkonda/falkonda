//! The middle of thin places. Cuts the area into triangles, joins the middles of the inner edges, and reads the thickness there.
use crate::area::{Area, Ring, islands};
use crate::fill::{P2, dist};
use crate::near::Near;
use spade::{ConstrainedDelaunayTriangulation as Cdt, HasPosition, Point2, Triangulation};
use std::collections::{BTreeMap, VecDeque};

/// The middle line of one thin place.
#[derive(Clone, Debug, Default)]
pub struct Spine {
    pub p: Vec<P2>,
    /// How thick it is at every point.
    pub t: Vec<f64>,
    pub closed: bool,
    /// Which island it belongs to.
    pub isl: usize,
    /// How much to leave free at the start and at the end, where it meets another line. 0 = nothing in the way.
    pub a: f64, pub b: f64,
}

struct Spot(Point2<f64>);
impl HasPosition for Spot { type Scalar = f64; fn position(&self) -> Point2<f64> { self.0 } }

/// Triangles of one island. `t` = the corners, three for each triangle; edge e goes from t[e] to the next corner of its triangle; `b` = the same
/// edge seen from the other side, or -1 on the outline.
struct Net { p: Vec<P2>, t: Vec<usize>, b: Vec<i32> }
fn next(e: usize) -> usize { if e % 3 == 2 { e - 2 } else { e + 1 } }
fn prev(e: usize) -> usize { if e.is_multiple_of(3) { e + 2 } else { e - 1 } }

fn net(isl: &[Ring], fine: f64) -> Net {
    // all points at once: one after the other along a long straight side takes the square of their number
    let (mut all, mut sides): (Vec<Spot>, Vec<[usize; 2]>) = (vec![], vec![]);
    for r in isl {
        let from = all.len();
        for i in 0..r.len() {
            let (p, q) = (r[i].map(|v| v as f64), r[(i + 1) % r.len()].map(|v| v as f64));
            let m = (dist(p, q) / fine).ceil().max(1.0);
            for k in 0..m as usize { let f = k as f64 / m; all.push(Spot(Point2::new(p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f))); }
        }
        let n = all.len() - from;
        sides.extend((0..n).map(|i| [from + i, from + (i + 1) % n]).filter(|[a, b]| all[*a].0 != all[*b].0));
    }
    let Ok(c) = Cdt::<Spot>::try_bulk_load_cdt(all, sides, |_| {}) else { return Net { p: vec![], t: vec![], b: vec![] } };
    // inside is what can only be reached by crossing the outline an odd number of times
    let n = c.num_all_faces();
    let mut seen = vec![None; n];
    let outer = c.outer_face();
    seen[outer.index()] = Some(false);
    let mut todo = VecDeque::new();
    for e in c.convex_hull() { let (f, wall) = (e.rev().face(), e.is_constraint_edge()); if let Some(f) = f.as_inner() && seen[f.index()].is_none() { seen[f.index()] = Some(wall); todo.push_back(f); } }
    while let Some(f) = todo.pop_front() {
        let here = seen[f.index()] == Some(true);
        for e in f.adjacent_edges() { if let Some(g) = e.rev().face().as_inner() && seen[g.index()].is_none() { seen[g.index()] = Some(here != e.is_constraint_edge()); todo.push_back(g); } }
    }
    let mut id = vec![usize::MAX; n];
    let mut m = 0;
    for f in c.inner_faces() { if seen[f.index()] == Some(true) { id[f.index()] = m; m += 1; } }
    let mut s = Net { p: c.vertices().map(|v| { let p = v.position(); [p.x, p.y] }).collect(), t: vec![0; 3 * m], b: vec![-1; 3 * m] };
    for f in c.inner_faces() {
        let i = id[f.index()];
        if i == usize::MAX { continue; }
        for (j, e) in f.adjacent_edges().into_iter().enumerate() {
            s.t[3 * i + j] = e.from().index();
            if e.is_constraint_edge() { continue; }
            let Some(g) = e.rev().face().as_inner() else { continue };
            let k = id[g.index()];
            if k == usize::MAX { continue; }
            if let Some(q) = g.adjacent_edges().iter().position(|x| x.fix() == e.rev().fix()) { s.b[3 * i + j] = (3 * k + q) as i32; }
        }
    }
    s
}

/// A line from triangle to triangle. `a`, `b` = the triangle at each end where three lines meet; `ta`, `tb` = the corner a free end points to.
#[derive(Clone, Default)]
struct Way { p: Vec<P2>, closed: bool, a: Option<usize>, b: Option<usize>, ta: Option<P2>, tb: Option<P2>, ca: f64, cb: f64, gone: bool }
impl Way { fn turn(&mut self) { self.p.reverse(); std::mem::swap(&mut self.a, &mut self.b); std::mem::swap(&mut self.ta, &mut self.tb); std::mem::swap(&mut self.ca, &mut self.cb); } }

/// The middle lines of all thin places, and the islands they lie in. `fine` = how close the points on the outline stand, `stub` = side branches
/// shorter than this belong to a corner.
pub fn spines(l: &[Ring], fine: f64, stub: f64) -> (Vec<(Area, Near)>, Vec<Spine>) {
    let (mut all, mut out) = (vec![], vec![]);
    for isl in islands(l) { let near = Near::new(&isl); one(&net(&isl, fine), &near, all.len(), stub, &mut out); all.push((isl, near)); }
    (all, out)
}

fn one(n: &Net, near: &Near, isl: usize, stub: f64, out: &mut Vec<Spine>) {
    let nt = n.t.len() / 3;
    let thick = |c: P2| 2.0 * near.far(c[0], c[1]);
    let corner = |e: usize| n.p[n.t[e]];
    let mid = |e: usize| { let (a, b) = (corner(e), corner(next(e))); [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0] };
    let centre = |i: usize| { let (a, b, c) = (corner(3 * i), corner(3 * i + 1), corner(3 * i + 2)); [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0] };
    let inner = |i: usize| (3 * i..3 * i + 3).filter(|e| n.b[*e] >= 0).collect::<Vec<_>>();
    let mut done = vec![false; 3 * nt];
    let mut ways: Vec<Way> = vec![];
    let walk = |first: usize, done: &mut [bool]| {
        let (mut w, mut e) = (Way::default(), first);
        loop {
            let f = n.b[e] as usize;
            (done[e], done[f]) = (true, true);
            w.p.push(mid(e));
            let o: Vec<usize> = [next(f), prev(f)].into_iter().filter(|g| n.b[*g] >= 0).collect();
            if o.len() != 1 { if o.is_empty() { w.tb = Some(corner(prev(f))); } else { w.b = Some(f / 3); w.p.push(centre(f / 3)); } break; }
            e = o[0];
            if e == first { w.closed = true; break; }
            if done[e] { break; }
        }
        w
    };
    for i in 0..nt {
        let m = inner(i);
        if m.len() != 1 && m.len() != 3 { continue; }
        for e in &m { if !done[*e] { let mut w = walk(*e, &mut done); if m.len() == 3 { w.p.insert(0, centre(i)); w.a = Some(i); } else { w.ta = Some(corner(prev(*e))); } ways.push(w); } }
    }
    for e in 0..3 * nt { if n.b[e] >= 0 && !done[e] { ways.push(walk(e, &mut done)); } }
    if nt == 1 { let c = centre(0); ways.push(Way { p: vec![c, [c[0] + 1.0, c[1]]], ..Way::default() }); }
    // which lines meet in which triangle
    let mut at: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (k, w) in ways.iter().enumerate() { if w.closed { continue; } if let Some(j) = w.a { at.entry(j).or_default().push(k); } if let Some(j) = w.b && w.b != w.a { at.entry(j).or_default().push(k); } }

    // branches into the corners of a blunt end are no walls of their own, nor are those that reach less than `stub` further than the round at their root
    let spots: Vec<usize> = at.keys().copied().collect();
    for _ in 0..5 {
        let mut go = false;
        for j in &spots {
            let q = at[j].clone();
            if q.len() < 2 { continue; }
            let c = centre(*j);
            let mut big = thick(c);
            for k in &q {
                let (p, r) = (&ways[*k].p, 0.8 * big);
                let first = ways[*k].a == Some(*j);
                for i in 1..p.len() { let v = p[if first { i } else { p.len() - 1 - i }]; if dist(v, c) > r { break; } big = big.max(thick(v)); }
            }
            let long = |k: usize| {
                let w = &ways[k];
                if w.a == w.b { return f64::INFINITY; }
                let (o, tip) = if w.a == Some(*j) { (w.b, w.tb) } else { (w.a, w.ta) };
                match o { None => tip.map_or(f64::INFINITY, |t| dist(t, c)), Some(o) if at.get(&o).is_some_and(|q| q.len() > 1) => f64::INFINITY, Some(o) => { let d = centre(o); dist(d, c) + thick(d) / 2.0 } }
            };
            let mut keep: Vec<usize> = q.iter().copied().filter(|k| long(*k) >= (1.02 * big).max(big / 2.0 + stub)).collect();
            if keep.is_empty() { keep = q.clone(); keep.sort_by(|u, v| long(*v).total_cmp(&long(*u))); keep.truncate(2); }
            if keep.len() == q.len() { continue; }
            for k in &q { if !keep.contains(k) { ways[*k].gone = true; } }
            at.insert(*j, keep);
            go = true;
        }
        if !go { break; }
    }

    // where lines meet, the two that go on straightest become one, the others end at its side
    for j in &spots {
        let q = at[j].clone();
        let ring = q.iter().copied().find(|k| !ways[*k].closed && ways[*k].a == ways[*k].b);
        if q.len() < 2 && ring.is_none() { continue; }
        let c = centre(*j);
        let big = thick(c);
        let rest: Vec<usize> = q.iter().copied().filter(|k| Some(*k) != ring).collect();
        // the place where they meet: carry both lines on until they cross, or leave it out if they run on straight
        let joint = |a2: P2, a1: P2, b1: P2, b2: P2| {
            let (u, v) = ([a1[0] - a2[0], a1[1] - a2[1]], [b1[0] - b2[0], b1[1] - b2[1]]);
            let s = u[0] * v[1] - u[1] * v[0];
            if s.abs() < 0.2 * dist(a1, a2) * dist(b1, b2) { return (u[0] * v[0] + u[1] * v[1] >= 0.0).then_some(c); }
            let f = ((b1[0] - a1[0]) * v[1] - (b1[1] - a1[1]) * v[0]) / s;
            let q = [a1[0] + u[0] * f, a1[1] + u[1] * f];
            Some(if dist(q, c) < 0.6 * big { q } else { c })
        };
        let mut pair = None;
        if let Some(k) = ring {
            let w = &mut ways[k];
            w.closed = true;
            w.p.pop();
            let m = w.p.len();
            if m > 4 { match joint(w.p[m - 2], w.p[m - 1], w.p[1], w.p[2]) { Some(q) => w.p[0] = q, None => { w.p.remove(0); } } }
        } else {
            let way = |k: usize| {
                let p = &ways[k].p;
                let first = ways[k].a == Some(*j);
                let of = |i: usize| p[if first { i } else { p.len() - 1 - i }];
                let e = (0..p.len()).map(of).find(|v| dist(*v, c) > 0.7 * big).unwrap_or(of(p.len() - 1));
                let l = dist(e, c).max(1e-9);
                [(e[0] - c[0]) / l, (e[1] - c[1]) / l]
            };
            let dir: Vec<P2> = rest.iter().map(|k| way(*k)).collect();
            let mut best = f64::INFINITY;
            for u in 0..rest.len() { for v in u + 1..rest.len() { let d = dir[u][0] * dir[v][0] + dir[u][1] * dir[v][1]; if d < best { best = d; pair = Some((rest[u], rest[v])); } } }
            if let Some((u, v)) = pair {
                if ways[u].b != Some(*j) { ways[u].turn(); }
                if ways[v].a != Some(*j) { ways[v].turn(); }
                let mut b = std::mem::take(&mut ways[v]);
                ways[v].gone = true;
                let a = &mut ways[u];
                let m = a.p.len();
                if m > 2 && b.p.len() > 2 { match joint(a.p[m - 3], a.p[m - 2], b.p[1], b.p[2]) { Some(q) => a.p[m - 1] = q, None => { a.p.pop(); } } }
                a.p.extend(b.p.drain(1..));
                (a.b, a.tb, a.cb) = (b.b, b.tb, b.cb);
                if let Some(o) = b.b && let Some(l) = at.get_mut(&o) { if l.contains(&u) { l.retain(|k| *k != v); } else { for k in l.iter_mut() { if *k == v { *k = u; } } } }
            }
        }
        for k in rest { if pair.is_none_or(|(u, v)| k != u && k != v) { if ways[k].a == Some(*j) { ways[k].ca = big / 2.0; } else { ways[k].cb = big / 2.0; } } }
        at.insert(*j, vec![]);
    }

    for w in ways {
        if w.gone || w.p.is_empty() { continue; }
        let n = w.p.len();
        let p = if n == 1 {
            let o = w.p[0];
            let (a, b) = (w.ta.unwrap_or([o[0] - 1.0, o[1]]), w.tb.unwrap_or([o[0] + 1.0, o[1]]));
            let l = dist(a, b).max(1e-9);
            let d = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            vec![[o[0] - d[0], o[1] - d[1]], [o[0] + d[0], o[1] + d[1]]]
        } else if n == 2 { w.p } else {
            // the triangles alternate from side to side, this evens it out
            (0..n).map(|i| {
                let v = w.p[i];
                if !w.closed && (i == 0 || i == n - 1) { return v; }
                let (a, b) = (w.p[(i + n - 1) % n], w.p[(i + 1) % n]);
                let c = (v[0] - a[0]) * (b[0] - v[0]) + (v[1] - a[1]) * (b[1] - v[1]);
                if c < 0.75 * dist(v, a) * dist(v, b) { v } else { [(a[0] + 2.0 * v[0] + b[0]) / 4.0, (a[1] + 2.0 * v[1] + b[1]) / 4.0] }
            }).collect()
        };
        out.push(Spine { t: p.iter().map(|v| thick(*v)).collect(), p, closed: w.closed, isl, a: w.ca, b: w.cb });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::area::{U, or};
    fn bar(x0: f64, y0: f64, x1: f64, y1: f64) -> Area { let m = |x: f64, y: f64| [(x * U) as i64, (y * U) as i64]; vec![vec![m(x0, y0), m(x1, y0), m(x1, y1), m(x0, y1)]] }
    fn long(s: &Spine) -> f64 { (s.p.windows(2).map(|w| dist(w[0], w[1])).sum::<f64>() + if s.closed { dist(s.p[0], s.p[s.p.len() - 1]) } else { 0.0 }) / U }

    #[test]
    fn middles() {
        // a bar has one line, a cross two that do not end in its corners, a ring one that is closed
        let (_, s) = spines(&bar(0.0, 0.0, 30.0, 0.8), 3500.0, 5000.0);
        assert_eq!(s.len(), 1);
        assert!(!s[0].closed && long(&s[0]) > 28.5, "{}", long(&s[0]));
        let t = s[0].t[s[0].t.len() / 2] / U;
        assert!((t - 0.8).abs() < 0.01, "{t}");
        assert!(s[0].p.iter().all(|p| (p[1] / U - 0.4).abs() < 0.12));
        let (_, s) = spines(&or(&[&bar(0.0, 10.0, 20.8, 10.8), &bar(10.0, 0.0, 10.8, 20.8)]), 3500.0, 5000.0);
        let mut l: Vec<f64> = s.iter().map(long).collect();
        l.sort_by(f64::total_cmp);
        assert!(l.len() <= 3 && (l.iter().sum::<f64>() - 40.6).abs() < 2.0, "{l:?}");
        let tau = std::f64::consts::TAU;
        let c = |r: f64| -> Ring { (0..120).map(|i| { let a = i as f64 / 120.0 * tau; [(r * a.cos() * U) as i64, (r * a.sin() * U) as i64] }).collect() };
        let mut h = c(9.4); h.reverse();
        let (_, s) = spines(&[c(10.0), h], 3500.0, 5000.0);
        assert_eq!(s.len(), 1);
        assert!(s[0].closed && (long(&s[0]) - 9.7 * tau).abs() < 0.2, "{}", long(&s[0]));
    }
    #[test]
    fn any_shape_gives_lines_inside_it() {
        let mut s = 11u64;
        let mut r = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s % 100_000) as f64 / 1e5 };
        for _ in 0..200 {
            let bars: Vec<Area> = (0..2 + (r() * 5.0) as usize).map(|_| { let (x, y, w) = (r() * 20.0, r() * 20.0, 0.3 + r()); if r() < 0.5 { bar(x, y, x + 3.0 + r() * 15.0, y + w) } else { bar(x, y, x + w, y + 3.0 + r() * 15.0) } }).collect();
            let l = or(&bars.iter().map(|a| a.as_slice()).collect::<Vec<_>>());
            let (isl, sp) = spines(&l, 3500.0, 5000.0);
            assert!(!sp.is_empty());
            for q in &sp { assert!(q.p.len() == q.t.len() && q.p.len() > 1 && q.t.iter().all(|t| t.is_finite())); for p in &q.p { assert!(crate::area::has(&isl[q.isl].0, p[0], p[1]) || isl[q.isl].1.far(p[0], p[1]) < 5.0); } }
        }
    }
}

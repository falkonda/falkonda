//! Lines that fill an area, in steps of the grid: rows side by side and waves, joined into long runs along the outline.
use crate::area::{Ring, box_of, far};
use std::f64::consts::{PI, TAU};

pub type P2 = [f64; 2];
pub fn dist(a: P2, b: P2) -> f64 { let (x, y) = (a[0] - b[0], a[1] - b[1]); (x * x + y * y).sqrt() }
pub fn points(r: &Ring) -> Vec<P2> { r.iter().map(|p| [p[0] as f64, p[1] as f64]).collect() }

/// Fewer points: keeps the line within `tol`.
pub fn thin(r: &[P2], closed: bool, tol: f64) -> Vec<P2> {
    let n = r.len();
    let keep = marks(n, closed, tol * tol, |i| { let p = [r[i][0] - r[0][0], r[i][1] - r[0][1]]; p[0] * p[0] + p[1] * p[1] }, |a, b, i| {
        let (d, p) = ([r[b][0] - r[a][0], r[b][1] - r[a][1]], [r[i][0] - r[a][0], r[i][1] - r[a][1]]);
        let (l, t) = (d[0] * d[0] + d[1] * d[1], p[0] * d[0] + p[1] * d[1]);
        if t <= 0.0 { p[0] * p[0] + p[1] * p[1] } else if t < l { (p[0] * d[1] - p[1] * d[0]).powi(2) / l } else { (p[0] - d[0]).powi(2) + (p[1] - d[1]).powi(2) }
    });
    if closed && keep.iter().filter(|k| **k).count() < 3 { return r.to_vec(); }
    r.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}
/// The same for a line that knows its width at every point.
pub fn slim(q: &[(P2, f64)], closed: bool, tol: f64) -> Vec<(P2, f64)> {
    let keep = marks(q.len(), closed, tol, |i| dist(q[i].0, q[0].0), |a, b, i| {
        let (a, b, i) = (q[a], q[b], q[i]);
        let (d, p) = ([b.0[0] - a.0[0], b.0[1] - a.0[1]], [i.0[0] - a.0[0], i.0[1] - a.0[1]]);
        let l = d[0] * d[0] + d[1] * d[1];
        let t = if l > 0.0 { ((p[0] * d[0] + p[1] * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
        dist(p, [d[0] * t, d[1] * t]).max((i.1 - a.1 - (b.1 - a.1) * t).abs())
    });
    if closed && keep.iter().filter(|k| **k).count() < 3 { return q.to_vec(); }
    q.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}
/// Which points stay: between two that stay the one that is furthest off stays too, if it is off by more than `tol`.
fn marks(n: usize, closed: bool, tol: f64, from_first: impl Fn(usize) -> f64, off: impl Fn(usize, usize, usize) -> f64) -> Vec<bool> {
    if n < 3 || (closed && n < 4) { return vec![true; n]; }
    let mut keep = vec![false; n];
    keep[0] = true;
    let mut todo = if closed { let m = (1..n).max_by(|a, b| from_first(*a).total_cmp(&from_first(*b))).unwrap_or(1); keep[m] = true; vec![(0, m), (m, n)] } else { keep[n - 1] = true; vec![(0, n - 1)] };
    while let Some((a, b)) = todo.pop() {
        let e = if b == n { 0 } else { b };
        let (mut d, mut m) = (tol, n);
        for i in a + 1..b { let q = off(a, e, i); if q > d { (d, m) = (q, i); } }
        if m < n { keep[m] = true; todo.push((a, m)); todo.push((m, b)); }
    }
    keep
}

/// A line across the area. Both ends know on which loop they lie and how far along it.
#[derive(Clone, Debug)]
pub struct Piece { pub p: Vec<P2>, pub a: (usize, f64), pub b: (usize, f64) }

/// Rows side by side, `gap` apart, in the direction `ang`. `shift` = where the first lies, in rows. Pieces shorter than `min` are left out.
pub fn hatch(l: &[Ring], ang: f64, gap: f64, shift: f64, min: f64) -> Vec<Piece> {
    let (s, c) = ang.sin_cos();
    let turn = |p: P2| [p[0] * c + p[1] * s, p[1] * c - p[0] * s];
    let (lo, hi) = l.iter().flatten().map(|p| turn([p[0] as f64, p[1] as f64])[1]).fold((f64::INFINITY, f64::NEG_INFINITY), |a, v| (a.0.min(v), a.1.max(v)));
    if hi <= lo || gap <= 0.0 { return vec![]; }
    let (k0, k1) = ((lo / gap - shift).ceil() as i64, (hi / gap - shift).floor() as i64);
    if k1 < k0 { return vec![]; }
    let mut rows: Vec<Vec<(f64, usize, f64)>> = vec![vec![]; (k1 - k0 + 1) as usize];
    for (li, r) in l.iter().enumerate() {
        let (mut p, mut pos) = (turn([r[0][0] as f64, r[0][1] as f64]), 0.0);
        for i in 1..=r.len() {
            let (o, w) = (r[i - 1], r[i % r.len()]);
            let q = turn([w[0] as f64, w[1] as f64]);
            let len = far(o, w);
            let (a, b) = (p[1].min(q[1]), p[1].max(q[1]));
            let mut k = (a / gap - shift).ceil() as i64;
            loop {
                let y = (k as f64 + shift) * gap;
                if y >= b { break; }
                if y >= a && k >= k0 && k <= k1 { let t = (y - p[1]) / (q[1] - p[1]); rows[(k - k0) as usize].push((p[0] + (q[0] - p[0]) * t, li, pos + t * len)); }
                k += 1;
            }
            pos += len;
            p = q;
        }
    }
    let mut out = vec![];
    for (i, r) in rows.iter_mut().enumerate() {
        r.sort_by(|a, b| a.0.total_cmp(&b.0));
        let y = ((i as i64 + k0) as f64 + shift) * gap;
        for q in r.chunks_exact(2) { if q[1].0 - q[0].0 > min { out.push(Piece { p: vec![[q[0].0 * c - y * s, q[0].0 * s + y * c], [q[1].0 * c - y * s, q[1].0 * s + y * c]], a: (q[0].1, q[0].2), b: (q[1].1, q[1].2) }); } }
    }
    out
}

/// Joins pieces into long runs by following the outline from one end to the next, where that is at most `gap`.
pub fn link(pieces: &[Piece], l: &[Ring], gap: f64) -> Vec<Vec<P2>> {
    const NO: usize = usize::MAX;
    let n = pieces.len();
    // the ends of piece i are 2i and 2i + 1
    let end = |e: usize| if e & 1 == 0 { pieces[e / 2].a } else { pieces[e / 2].b };
    let mut at: Vec<Vec<usize>> = vec![vec![]; l.len()];
    for e in 0..2 * n { at[end(e).0].push(e); }
    let run: Vec<Vec<f64>> = l.iter().map(|r| { let mut c = vec![0.0]; for i in 0..r.len() { c.push(c[i] + far(r[i], r[(i + 1) % r.len()])); } c }).collect();
    let (mut to, mut on, mut dad) = (vec![NO; 2 * n], vec![false; 2 * n], (0..n).collect::<Vec<_>>());
    fn root(dad: &mut [usize], mut i: usize) -> usize { while dad[i] != i { dad[i] = dad[dad[i]]; i = dad[i]; } i }
    for (li, e) in at.iter_mut().enumerate() {
        e.sort_by(|x, y| end(*x).1.total_cmp(&end(*y).1).then(x.cmp(y)));
        let m = e.len();
        for i in 0..m {
            let (a, b) = (e[i], e[(i + 1) % m]);
            if a == b || to[a] != NO || to[b] != NO { continue; }
            if end(b).1 - end(a).1 + if i + 1 == m { run[li][l[li].len()] } else { 0.0 } > gap { continue; }
            let (p, q) = (root(&mut dad, a / 2), root(&mut dad, b / 2));
            if p == q { continue; }
            dad[p] = q;
            (to[a], to[b], on[a]) = (b, a, true);
        }
    }
    let (mut used, mut out) = (vec![false; n], vec![]);
    for s in 0..2 * n {
        if used[s / 2] || to[s] != NO { continue; }
        let (mut o, mut e): (Vec<P2>, usize) = (vec![], s);
        loop {
            let p = &pieces[e / 2].p;
            used[e / 2] = true;
            if e & 1 == 1 { o.extend(p.iter().rev()); } else { o.extend(p); }
            let a = e ^ 1;
            let b = to[a];
            if b == NO { break; }
            // the corners of the outline in between, in the direction the link was found
            let li = end(a).0;
            let (r, c) = (&l[li], &run[li]);
            let (k, long) = (r.len(), c[r.len()]);
            let (x, mut y) = if on[a] { (end(a).1, end(b).1) } else { (end(b).1, end(a).1) };
            if y < x { y += long; }
            let from = c[..k].partition_point(|v| *v <= x + 1.0);
            let mid: Vec<P2> = (from..from + k).map(|i| (c[i % k] + if i >= k { long } else { 0.0 }, r[i % k])).take_while(|(at, _)| *at < y - 1.0).map(|(_, p)| [p[0] as f64, p[1] as f64]).collect();
            if on[a] { o.extend(mid); } else { o.extend(mid.iter().rev()); }
            e = b;
        }
        out.push(o);
    }
    out
}

/// Cuts any curve at an outline. A coarse grid of the edges makes it quick.
pub struct Cutter { cell: f64, b: [f64; 4], n: [usize; 2], first: Vec<u32>, list: Vec<u32>, e: Vec<Side> }
#[derive(Clone, Copy)]
struct Side { a: P2, b: P2, l: usize, at: f64 }
impl Cutter {
    pub fn new(l: &[Ring], cell: f64) -> Self {
        let b = box_of(l).map(|v| v as f64);
        let n = [((b[2] - b[0]) / cell) as usize + 1, ((b[3] - b[1]) / cell) as usize + 1];
        let mut e = vec![];
        for (li, r) in l.iter().enumerate() { let mut at = 0.0; for i in 0..r.len() { let (p, q) = (r[i], r[(i + 1) % r.len()]); e.push(Side { a: [p[0] as f64, p[1] as f64], b: [q[0] as f64, q[1] as f64], l: li, at }); at += far(p, q); } }
        let mut s = Self { cell, b, n, first: vec![0; n[0] * n[1] + 1], list: vec![], e };
        let all: Vec<[usize; 4]> = s.e.iter().map(|e| s.cells(e.a, e.b)).collect();
        for c in &all { for y in c[1]..=c[3] { for x in c[0]..=c[2] { s.first[y * n[0] + x + 1] += 1; } } }
        for i in 1..s.first.len() { s.first[i] += s.first[i - 1]; }
        let mut to = s.first.clone();
        s.list = vec![0; s.first[n[0] * n[1]] as usize];
        for (i, c) in all.iter().enumerate() { for y in c[1]..=c[3] { for x in c[0]..=c[2] { let k = &mut to[y * n[0] + x]; s.list[*k as usize] = i as u32; *k += 1; } } }
        s
    }
    fn cells(&self, p: P2, q: P2) -> [usize; 4] { let f = |v: f64, k: usize| (((v - self.b[k]) / self.cell).max(0.0) as usize).min(self.n[k] - 1); [f(p[0].min(q[0]), 0), f(p[1].min(q[1]), 1), f(p[0].max(q[0]), 0), f(p[1].max(q[1]), 1)] }
    /// Adds the pieces of the curve that lie inside. It has to start outside.
    pub fn cut(&self, p: &[P2], out: &mut Vec<Piece>) {
        let mut cur: Option<Piece> = None;
        let mut hits: Vec<(f64, u32)> = vec![];
        for w in p.windows(2) {
            let (p, q) = (w[0], w[1]);
            let d = [q[0] - p[0], q[1] - p[1]];
            if p[0].max(q[0]) >= self.b[0] && p[0].min(q[0]) <= self.b[2] && p[1].max(q[1]) >= self.b[1] && p[1].min(q[1]) <= self.b[3] {
                hits.clear();
                let c = self.cells(p, q);
                for y in c[1]..=c[3] { for x in c[0]..=c[2] { let k = y * self.n[0] + x; for i in &self.list[self.first[k] as usize..self.first[k + 1] as usize] {
                    let e = &self.e[*i as usize];
                    let of = |v: P2| d[0] * (v[1] - p[1]) - d[1] * (v[0] - p[0]) >= 0.0;
                    if of(e.a) == of(e.b) { continue; }
                    let f = [e.b[0] - e.a[0], e.b[1] - e.a[1]];
                    let g = |v: P2| f[0] * (v[1] - e.a[1]) - f[1] * (v[0] - e.a[0]);
                    let (d0, d1) = (g(p), g(q));
                    if (d0 >= 0.0) != (d1 >= 0.0) { hits.push((d0 / (d0 - d1), *i)); }
                } } }
                hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                hits.dedup_by_key(|h| h.1);
                for (t, i) in &hits {
                    let e = &self.e[*i as usize];
                    let x = [p[0] + d[0] * t, p[1] + d[1] * t];
                    let on = (e.l, e.at + dist(x, e.a));
                    match cur.take() { Some(mut c) => { c.p.push(x); c.b = on; out.push(c); } None => cur = Some(Piece { p: vec![x], a: on, b: on }) }
                }
            }
            if let Some(c) = &mut cur { c.p.push(q); }
        }
    }
}

/// Mean length of the lines of a gyroid per area, times its period.
pub const GYROID: f64 = 2.4277;
/// The gyroid cut at height z: waves that swing from one direction to the other as z grows. `a` = one full period, `b` = the box to cover.
pub fn waves(z: f64, a: f64, b: [f64; 4], tol: f64, mut take: impl FnMut(&[P2])) {
    const N: usize = 48;
    let (sz, cz) = (z / a * TAU).sin_cos();
    let (k, along) = (a / TAU, sz.abs() <= cz.abs());
    for side in [1.0, -1.0] {
        let one: Vec<P2> = (0..=N).map(|i| {
            let q = i as f64 / N as f64 * TAU;
            let w = if along { let (s, c) = q.sin_cos(); let r = s.hypot(cz); cz.atan2(s) + side * (-sz * c / r).clamp(-1.0, 1.0).acos() } else { let (s, c) = q.sin_cos(); let r = c.hypot(sz); let h = (-s * cz / r).clamp(-1.0, 1.0).asin(); -sz.atan2(c) + if side > 0.0 { h } else { PI - h } };
            [q * k, w * k]
        }).collect();
        // where the turn of atan2 falls inside the period the line jumps by whole periods
        let mut one = one;
        for i in 1..one.len() { let d = one[i][1] - one[i - 1][1]; one[i][1] -= (d / a).round() * a; }
        let c = thin(&one, false, tol);
        let (lo, hi, s0, s1) = if along { (b[1], b[3], b[0], b[2]) } else { (b[0], b[2], b[1], b[3]) };
        let (mn, mx) = c.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, p| (m.0.min(p[1]), m.1.max(p[1])));
        let rise = c[c.len() - 1][1] - c[0][1];
        let (p0, p1) = ((s0 / a).floor() as i64 - 1, (s1 / a).ceil() as i64 + 1);
        let mut line = vec![];
        for j in ((lo - mx) / a).floor() as i64..=((hi - mn) / a).ceil() as i64 {
            line.clear();
            for p in p0..p1 { for q in &c[if p == p0 { 0 } else { 1 }..] { let (u, v) = (q[0] + p as f64 * a, q[1] + j as f64 * a + (p - p0) as f64 * rise); line.push(if along { [u, v] } else { [v, u] }); } }
            take(&line);
        }
    }
}

/// Visits runs in a short order: always on to the nearest end. Each has where it begins and where it ends, and whether it may be turned round. Gives their numbers, and which are turned.
pub fn tour(ends: &[([f32; 2], [f32; 2], bool)], from: [f32; 2]) -> Vec<(usize, bool)> {
    let (mut left, mut out, mut at): (Vec<usize>, _, _) = ((0..ends.len()).collect(), vec![], from);
    let gap = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
    while !left.is_empty() {
        let mut best = (f32::INFINITY, 0, false);
        for (i, k) in left.iter().enumerate() {
            let e = &ends[*k];
            let d = gap(e.0, at);
            if d < best.0 { best = (d, i, false); }
            if e.2 { let d = gap(e.1, at); if d < best.0 { best = (d, i, true); } }
        }
        let k = left.swap_remove(best.1);
        at = if best.2 { ends[k].0 } else { ends[k].1 };
        out.push((k, best.2));
    }
    if ends.len() > 3 && ends.len() <= 240 && ends.iter().all(|e| e.2 || e.0 == e.1) { shorter(ends, from, &mut out); }
    out
}
/// Turns round stretches of a way as long as that makes it shorter.
fn shorter(ends: &[([f32; 2], [f32; 2], bool)], from: [f32; 2], l: &mut [(usize, bool)]) {
    let gap = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let first = |q: (usize, bool)| if q.1 { ends[q.0].1 } else { ends[q.0].0 };
    let last = |q: (usize, bool)| if q.1 { ends[q.0].0 } else { ends[q.0].1 };
    let n = l.len();
    for _ in 0..8 {
        let mut better = false;
        for i in 0..n {
            let before = if i == 0 { from } else { last(l[i - 1]) };
            for j in i + 1..n {
                let (a, b) = (first(l[i]), last(l[j]));
                let after = l.get(j + 1).map(|q| first(*q));
                let (was, now) = (gap(before, a) + after.map_or(0.0, |q| gap(b, q)), gap(before, b) + after.map_or(0.0, |q| gap(a, q)));
                if now < was - 0.05 { l[i..=j].reverse(); for q in &mut l[i..=j] { q.1 = !q.1; } better = true; }
            }
        }
        if !better { break; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::area::{Area, U, has, offset, total};
    fn plate() -> Area { let mm = |x: f64, y: f64| [(x * U) as i64, (y * U) as i64]; vec![vec![mm(0.0, 0.0), mm(40.0, 0.0), mm(40.0, 30.0), mm(0.0, 30.0)], (0..60).rev().map(|i| { let a = i as f64 / 60.0 * TAU; mm(20.0 + 6.0 * a.cos(), 15.0 + 6.0 * a.sin()) }).collect()] }
    fn long(p: &[P2]) -> f64 { p.windows(2).map(|w| dist(w[0], w[1])).sum() }

    #[test]
    fn rows_cover_the_area() {
        let l = plate();
        for ang in [0.0, 0.7, 1.5707, 2.4] {
            let r = hatch(&l, ang, 0.4 * U, 0.5, 0.0);
            let s: f64 = r.iter().map(|p| long(&p.p)).sum::<f64>() * 0.4 * U;
            assert!((s / total(&l) - 1.0).abs() < 0.003, "{ang}: {}", s / total(&l));
            assert!(r.iter().all(|p| { let m = [(p.p[0][0] + p.p[1][0]) / 2.0, (p.p[0][1] + p.p[1][1]) / 2.0]; has(&l, m[0], m[1]) }));
            // joined there are few left, every row is still there, and nothing leaves the area
            let j = link(&r, &l, 1.6 * U);
            assert!(j.len() <= 4, "{ang}: {}", j.len());
            assert!(j.iter().map(|p| long(p)).sum::<f64>() >= r.iter().map(|p| long(&p.p)).sum::<f64>());
            let wide = offset(&l, 3.0, 1.0);
            for p in &j { for w in p.windows(2) { for i in 0..=10 { let t = i as f64 / 10.0; assert!(has(&wide, w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t)); } } }
        }
    }
    #[test]
    fn waves_have_the_length_they_should() {
        let l = plate();
        let (a, c, b) = (6.0 * U, Cutter::new(&l, 2.0 * U), box_of(&l).map(|v| v as f64));
        let mut sum = 0.0;
        for i in 0..60 {
            let z = i as f64 / 60.0 * a;
            let mut out = vec![];
            waves(z, a, b, 100.0, |p| c.cut(p, &mut out));
            for p in &out { sum += long(&p.p); for w in p.p.windows(2) {
                let m = [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0];
                assert!(has(&offset(&l, 5.0, 1.0), m[0], m[1]));
                // it lies on the surface sin x cos y + sin y cos z + sin z cos x = 0
                let t = |v: f64| v / a * TAU;
                assert!((t(w[0][0]).sin() * t(w[0][1]).cos() + t(w[0][1]).sin() * t(z).cos() + t(z).sin() * t(w[0][0]).cos()).abs() < 0.05);
            } }
        }
        let got = sum / 60.0 * a / total(&l);
        assert!((got / GYROID - 1.0).abs() < 0.02, "{got}");
    }
    #[test]
    fn fewer_points_stay_close() {
        let p: Vec<P2> = (0..500).map(|i| { let a = i as f64 / 500.0 * TAU; [a.cos() * 1e5, a.sin() * 1e5] }).collect();
        let t = thin(&p, true, 50.0);
        assert!(t.len() <= 128 && t.len() > 40, "{}", t.len());
        for q in &p { assert!((0..t.len()).any(|i| { let (a, b) = (t[i], t[(i + 1) % t.len()]); let l = dist(a, b); let s = (((q[0] - a[0]) * (b[0] - a[0]) + (q[1] - a[1]) * (b[1] - a[1])) / l / l).clamp(0.0, 1.0); dist(*q, [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s]) <= 50.1 })); }
    }
}

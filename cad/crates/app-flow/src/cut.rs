//! Where the surfaces of the bodies cut the lines of the grid, and how much of each side of a cell they leave open.
use crate::P;
use crate::grid::{EDGE, Grid};
use app_solve::cells::Skin;
use rayon::prelude::*;

/// A piece of a line that is inside of a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span { pub a: f64, pub b: f64, pub body: u16 }

/// Many lines side by side in one direction, and what lies on each of them.
pub struct Lines { wide: usize, start: Vec<u32>, spans: Vec<Span> }
impl Lines {
    pub fn on(&self, u: usize, v: usize) -> &[Span] { let i = v * self.wide + u; &self.spans[self.start[i] as usize..self.start[i + 1] as usize] }
}

/// Which side of the line from a to b a place is on. Both triangles at an edge get the very same number.
fn side(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    let turned = (a[0], a[1]) > (b[0], b[1]);
    let (q, r) = if turned { (b, a) } else { (a, b) };
    let s = (r[0] - q[0]) * (p[1] - q[1]) - (r[1] - q[1]) * (p[0] - q[0]);
    // a place exactly on the line belongs to one side only
    let s = if s == 0.0 { f64::MIN_POSITIVE } else { s };
    if turned { -s } else { s }
}

/// What the lines along `axis` through all pairs of `us` (the next direction) and `vs` (the one after it) meet. Both are sorted.
pub fn lines(skins: &[&Skin], axis: usize, us: &[f64], vs: &[f64], near: f64) -> Lines {
    let (a1, a2) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut hits: Vec<(u32, u16, f64, i8)> = skins.par_iter().enumerate().flat_map_iter(|(b, s)| {
        let mut out = vec![];
        for t in 0..s.tri.len() {
            let c = s.corners(t);
            let q = c.map(|p| [p[a1], p[a2]]);
            let (lo, hi) = ([0, 1].map(|k| q.iter().map(|p| p[k]).fold(f64::MAX, f64::min)), [0, 1].map(|k| q.iter().map(|p| p[k]).fold(f64::MIN, f64::max)));
            let (u0, u1) = (us.partition_point(|x| *x < lo[0]), us.partition_point(|x| *x <= hi[0]));
            let (v0, v1) = (vs.partition_point(|x| *x < lo[1]), vs.partition_point(|x| *x <= hi[1]));
            if u0 >= u1 || v0 >= v1 { continue; }
            let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[1][1] - q[0][1]) * (q[2][0] - q[0][0]);
            if area == 0.0 { continue; }
            for v in v0..v1 { for u in u0..u1 {
                let p = [us[u], vs[v]];
                let e = [side(q[1], q[2], p), side(q[2], q[0], p), side(q[0], q[1], p)];
                if !(e.iter().all(|x| *x > 0.0) || e.iter().all(|x| *x < 0.0)) { continue; }
                let w = e[0] + e[1] + e[2];
                let x = if w.abs() > 1e-300 { (e[0] * c[0][axis] + e[1] * c[1][axis] + e[2] * c[2][axis]) / w } else { c[0][axis] };
                // the surface looks along the line where the line leaves the body
                out.push(((v * us.len() + u) as u32, b as u16, x, if area > 0.0 { -1 } else { 1 }));
            } }
        }
        out.into_iter()
    }).collect();
    hits.par_sort_unstable_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)).then(b.3.cmp(&a.3)));
    let n = us.len() * vs.len();
    let (mut start, mut spans) = (vec![0u32; n + 1], Vec::<Span>::with_capacity(hits.len() / 2));
    let mut i = 0;
    for line in 0..n {
        start[line] = spans.len() as u32;
        let first = spans.len();
        while i < hits.len() && hits[i].0 as usize == line {
            let body = hits[i].1;
            let (mut deep, mut from) = (0i32, 0.0);
            while i < hits.len() && hits[i].0 as usize == line && hits[i].1 == body {
                let before = deep;
                deep += hits[i].3 as i32;
                if before <= 0 && deep > 0 { from = hits[i].2; }
                if before > 0 && deep <= 0 && hits[i].2 > from { spans.push(Span { a: from, b: hits[i].2, body }); }
                i += 1;
            }
        }
        spans[first..].sort_by(|a, b| a.a.total_cmp(&b.a));
        // bodies that touch leave no gap between them
        for k in first + 1..spans.len() { let end = spans[first..k].iter().map(|s| s.b).fold(f64::MIN, f64::max); if spans[k].a > end && spans[k].a - end < near { spans[k].a = end; } }
    }
    start[n] = spans.len() as u32;
    Lines { wide: us.len(), start, spans }
}

/// How far it is from `x` to the first solid thing on the way to `to`.
pub fn first(l: &[Span], x: f64, to: f64) -> Option<f64> {
    let (lo, hi) = (x.min(to), x.max(to));
    l.iter().filter(|s| s.b > lo && s.a < hi).map(|s| if to > x { (s.a - x).max(0.0) } else { (x - s.b).max(0.0) }).min_by(f64::total_cmp)
}
pub fn inside(l: &[Span], x: f64) -> Option<u16> { l.iter().rev().find(|s| s.a <= x && x <= s.b).map(|s| s.body) }
/// How much of the way from `a` to `b` is solid, 0 to 1.
fn filled(l: &[Span], a: f64, b: f64) -> f64 {
    let (mut sum, mut end) = (0.0, a);
    for s in l { let (x, y) = (s.a.max(end), s.b.min(b)); if y > x { sum += y - x; end = y; } }
    sum / (b - a)
}

/// The grid as the bodies cut it.
pub struct Cut {
    /// For each direction and cell: how much of the side towards the cell before it is open, 0 to 1.
    pub open: [Vec<f32>; 3],
    /// The same before sides with a solid middle counted as shut.
    pub bare: [Vec<f32>; 3],
    /// Which body the middle of a cell is in, counted from one. 0: none.
    pub body: Vec<u16>,
    /// How much of the cell is free of bodies, 0 to 1, from the lines through its middle.
    pub free: Vec<f32>,
    /// The lines through the middles of the cells, one set for each direction.
    pub mid: [Lines; 3],
    /// Lines through the middles of the sides: `side[c][a]` runs along `a` through the sides that lie across `c`.
    pub side: [[Option<Lines>; 3]; 3],
}

impl Cut {
    pub fn new(g: &Grid, skins: &[&Skin], near: f64) -> Self {
        let small = [0, 1, 2].map(|a: usize| (0..g.row[a].c.len()).map(|i| g.row[a].wide(i)).fold(f64::MAX, f64::min) * 1e-3);
        // a plane may lie exactly on a face: then what is solid on either side of it is solid in it
        let twice = |a: usize| -> Vec<f64> { g.row[a].f.iter().flat_map(|f| [f - small[a], f + small[a]]).collect() };
        const SUB: usize = 4;
        let sub = |a: usize| -> Vec<f64> { (0..g.row[a].c.len()).flat_map(|i| (0..SUB).map(move |k| (i, k))).map(|(i, k)| g.row[a].f[i] + g.row[a].wide(i) * (k as f64 + 0.5) / SUB as f64 + small[a] * 0.0117).collect() };
        // lines along `a` where direction `c` stands on its planes and the third direction is `other`
        let both = |a: usize, c: usize, other: &[f64]| -> Lines {
            let f = twice(c);
            let first = (a + 1) % 3 == c;
            let l = if first { lines(skins, a, &f, other, near) } else { lines(skins, a, other, &f, near) };
            let (m, n) = (g.row[c].f.len(), other.len());
            let (nu, nv) = if first { (m, n) } else { (n, m) };
            let (mut start, mut spans) = (Vec::with_capacity(nu * nv + 1), vec![]);
            for v in 0..nv { for u in 0..nu {
                start.push(spans.len() as u32);
                let from = spans.len();
                for k in 0..2 { spans.extend_from_slice(if first { l.on(2 * u + k, v) } else { l.on(u, 2 * v + k) }); }
                spans[from..].sort_by(|a: &Span, b| a.a.total_cmp(&b.a));
            } }
            start.push(spans.len() as u32);
            Lines { wide: nu, start, spans }
        };
        // lines run a hair beside the middles: what is laid out evenly has its corners and edges exactly there, and rounding would decide
        let row = [0, 1, 2].map(|a: usize| g.row[a].c.iter().map(|c| c + small[a] * [0.0131, 0.0173, 0.0157][a]).collect::<Vec<f64>>());
        let mid = [0, 1, 2].map(|a: usize| lines(skins, a, &row[(a + 1) % 3], &row[(a + 2) % 3], near));
        let side = [0, 1, 2].map(|c: usize| [0, 1, 2].map(|a: usize| (a != c).then(|| both(a, c, &row[3 - a - c]))));
        let mut body = vec![0u16; g.all];
        let mut free = vec![1f32; g.all];
        let l = [0, 1, 2].map(|a: usize| g.row[a].c.len());
        for k in 0..l[2] { for j in 0..l[1] {
            let s = mid[0].on(j, k);
            if s.is_empty() { continue; }
            for i in 0..l[0] { let n = g.at([i, j, k]); body[n] = inside(s, g.row[0].c[i]).map_or(0, |b| b + 1); free[n] = 1.0 - filled(s, g.row[0].f[i], g.row[0].f[i + 1]) as f32; }
        } }
        // a wall thinner than its cell with the middle in it: the cell belongs to the wall, or the fluid would get through
        let thin = |i: [usize; 3]| body[g.at(i)] > 0 && (0..3).any(|a| mid[a].on(i[(a + 1) % 3], i[(a + 2) % 3]).iter().any(|s| s.a > g.row[a].f[i[a]] && s.b < g.row[a].f[i[a] + 1] && s.a <= g.row[a].c[i[a]] && s.b >= g.row[a].c[i[a]]));
        let both_kinds = [0, 1, 2].map(|c: usize| {
            // across `c`, in slices along `b`, with lines along `a`
            let (a, b) = ((c + 1) % 3, (c + 2) % 3);
            let fine = both(a, c, &sub(b));
            let (mut o, mut bare) = (vec![1f32; g.all], vec![1f32; g.all]);
            for ib in 0..l[b] { for ic in 0..l[c] {
                let s: [&[Span]; SUB] = std::array::from_fn(|k| if (a + 1) % 3 == c { fine.on(ic, ib * SUB + k) } else { fine.on(ib * SUB + k, ic) });
                for ia in 0..l[a] {
                    let mut i = [0; 3];
                    (i[a], i[b], i[c]) = (ia, ib, ic);
                    let mut v = 1.0 - s.iter().map(|s| if s.is_empty() { 0.0 } else { filled(s, g.row[a].f[ia], g.row[a].f[ia + 1]) }).sum::<f64>() / SUB as f64;
                    // a wall thinner than a cell that stands between the two middles
                    if v > 0.0 && ic > 0 { let m = mid[c].on(i[(c + 1) % 3], i[(c + 2) % 3]); let (p, q) = (g.row[c].c[ic - 1], g.row[c].c[ic]); if m.iter().any(|s| s.a > p && s.b < q) { v = 0.0; } }
                    let shut = v < 0.05 || thin(i) || ic > 0 && thin({ let mut o = i; o[c] -= 1; o }) || side[c][a].as_ref().is_some_and(|l| inside(if (a + 1) % 3 == c { l.on(ic, ib) } else { l.on(ib, ic) }, g.row[a].c[ia]).is_some());
                    bare[g.at(i)] = v as f32;
                    o[g.at(i)] = if shut { 0.0 } else { v as f32 };
                }
            } }
            (o, bare)
        });
        let [(a, x), (b, y), (c, z)] = both_kinds;
        let (open, bare) = ([a, b, c], [x, y, z]);
        Self { open, bare, body, free, mid, side }
    }
    /// The spans on the line along `a` through the place where the speed along `c` of cell `i` is kept.
    pub fn through(&self, c: usize, a: usize, i: [usize; 3]) -> &[Span] { let (u, v) = (i[(a + 1) % 3], i[(a + 2) % 3]); if a == c { self.mid[a].on(u, v) } else { self.side[c][a].as_ref().map_or(&[], |l| l.on(u, v)) } }
}
/// The flat faces that lie across a direction: where, and how large.
pub fn flats(skins: &[&Skin]) -> [Vec<(f64, f64)>; 3] {
    let mut out = [vec![], vec![], vec![]];
    for s in skins { for t in 0..s.tri.len() {
        let [a, b, c] = s.corners(t);
        let n: P = app_solve::cells::cross(app_solve::cells::sub(b, a), app_solve::cells::sub(c, a));
        let l = app_solve::cells::dot(n, n).sqrt();
        for k in 0..3 { if n[k].abs() > 0.9999 * l && l > 0.0 { out[k].push((a[k], l / 2.0)); } }
    } }
    out.map(|mut l| {
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut m: Vec<(f64, f64)> = vec![];
        for (x, w) in l { match m.last_mut() { Some(q) if x - q.0 < 1e-7 => q.1 += w, _ => m.push((x, w)) } }
        m
    })
}
/// Which cells can be reached from those that are marked, through sides that are open.
pub fn reached(g: &Grid, open: &[Vec<f32>; 3], stop: &[u8], from: Vec<usize>) -> Vec<bool> {
    let mut ok = vec![false; g.all];
    let n = g.n();
    let inner = |i: usize| { let p = [i % g.step[1], i / g.step[1] % (g.step[2] / g.step[1]), i / g.step[2]]; (0..3).all(|a| p[a] >= EDGE && p[a] < EDGE + n[a]) };
    let mut todo: Vec<usize> = from.into_iter().filter(|i| inner(*i) && stop[*i] == 0).collect();
    for i in &todo { ok[*i] = true; }
    while let Some(i) = todo.pop() { for a in 0..3 { for (o, s) in [(i - g.step[a], i), (i + g.step[a], i + g.step[a])] { if !ok[o] && inner(o) && stop[o] == 0 && open[a][s] > 0.0 { ok[o] = true; todo.push(o); } } } }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Row;
    use app_solve::cells::made;
    #[test]
    fn a_block_on_the_planes_and_a_ball_across_them() {
        let g = Grid::new([0; 3].map(|_| Row::even(0.0, 1.0, 10)));
        let s = made::block([0.2, 0.3, 0.4], [0.5, 0.6, 0.7]);
        let c = Cut::new(&g, &[&s], 0.0);
        let mut n = 0;
        for i in g.inside() {
            let at = g.at(i);
            if c.body[at] > 0 { n += 1; }
            for a in 0..3 { let p: P = std::array::from_fn(|k| if k == a { g.row[k].f[i[k]] } else { g.row[k].c[i[k]] }); let solid = (0..3).all(|k| p[k] > [0.2, 0.3, 0.4][k] - 1e-9 && p[k] < [0.5, 0.6, 0.7][k] + 1e-9); assert_eq!(c.open[a][at], if solid { 0.0 } else { 1.0 }, "{i:?} {a}"); }
        }
        assert_eq!(n, 27);
        // a ball: the open sides across x at its middle leave out a circle
        let ball = { let r = 0.3; made::warp([24, 24, 24], |q| { let p = q.map(|v| 2.0 * v - 1.0); let m = p.iter().fold(0.0f64, |a, b| a.max(b.abs())); let l = p.iter().map(|v| v * v).sum::<f64>().sqrt(); if l == 0.0 { [0.5; 3] } else { p.map(|v| 0.5 + r * v * m / l) } }) };
        let c = Cut::new(&g, &[&ball], 0.0);
        let hole: f64 = g.inside().filter(|i| i[0] == EDGE + 5).map(|i| (1.0 - c.bare[0][g.at(i)] as f64) * 0.01).sum();
        assert!((hole / (std::f64::consts::PI * 0.09) - 1.0).abs() < 0.02, "{hole}");
        let v: f64 = g.inside().map(|i| (1.0 - c.free[g.at(i)] as f64) * 1e-3).sum();
        assert!((v / (4.0 / 3.0 * std::f64::consts::PI * 0.027) - 1.0).abs() < 0.05, "{v}");
        assert!(first(c.through(0, 1, [EDGE + 5, EDGE, EDGE + 5]), 0.05, 0.95).is_some_and(|d| (d - 0.15).abs() < 0.01));
    }
}

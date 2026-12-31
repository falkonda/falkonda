//! Finds places for sizes: no text on another one or on a line, no line through a text, and as few crossings as possible.
//!
//! Everything that makes a place worse has a price. What cannot be read, a text with a line through it, two texts on each other or
//! something outside of the frame, costs so much more than everything that is only not beautiful that it can be told by the price.

use crate::figure::{Figure, Ready, Slab};
use crate::tools::spread;
use crate::trace::Rect;
use kern_math::Vec2;

/// What a line on the paper is, for those that have to stay away from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sort { /** A line of the part. */ Hard, /** A centre line. */ Soft, /** Hatching. */ Fill, /** Cutting lines and rings of details. */ Mark }

/// What a text costs that cannot be read, and what is worth a look at places further away.
pub(crate) const CLASH: f64 = 100.0;
const WORSE: f64 = 5.0;
const CELL: f64 = 8.0;

/// Everything that is on the paper before the sizes are.
pub(crate) struct Room {
    lines: Vec<(Vec2, Vec2, Sort)>,
    cells: Vec<Vec<u32>>,
    nx: usize,
    ny: usize,
    /// Where sizes may be, and boxes in it that are taken.
    wall: Rect,
    keep: Vec<Rect>,
    slabs: Vec<Slab>,
    k: f64,
    /// Small squares over the paper with one more row all around, and which of them a part covers: all that its lines enclose.
    step: f64,
    sx: usize,
    sy: usize,
    solid: Vec<bool>,
}

pub(crate) fn crossing(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    let (x, u) = (b - a, d - c);
    let z = x.cross(u);
    if z.abs() < 1e-9 { return false; }
    let p = c - a;
    let (t, s) = (p.cross(u) / z, p.cross(x) / z);
    // a corner belongs to one of its lines, so that nothing slips through between them
    t > 1e-3 && t < 0.999 && s >= 0.0 && s < 1.0
}

/// How long a line runs upon another one, or closer beside it than one can tell.
fn beside(a: Vec2, b: Vec2, p: Vec2, q: Vec2) -> f64 {
    let (l, m) = (a.dist(b), p.dist(q));
    if l < 1e-9 || m < 1e-9 { return 0.0; }
    let e = (b - a) * (1.0 / l);
    if (q - p).cross(e).abs() > 0.035 * m || (0.5 * (p + q) - a).cross(e).abs() > 1.6 { return 0.0; }
    let (x, y) = ((p - a).dot(e), (q - a).dot(e));
    (x.max(y).min(l) - x.min(y).max(0.0)).max(0.0)
}

/// The box around an arrow.
fn tip(t: Vec2, d: Vec2, k: f64) -> Slab { Slab { c: t - d * (1.5 * k), w: 1.5 * k, h: 0.8 * k, turn: d.y.atan2(d.x) } }

impl Room {
    /// `k` is how much larger everything is than for lines of 0.5 mm.
    pub(crate) fn new(paper: Vec2, wall: Rect, keep: Vec<Rect>, k: f64) -> Self {
        let (nx, ny) = ((paper.x / CELL).ceil().max(1.0) as usize, (paper.y / CELL).ceil().max(1.0) as usize);
        let step = (paper.x * paper.y / 260_000.0).sqrt().max(1.0);
        let (sx, sy) = ((paper.x / step).ceil().max(1.0) as usize + 2, (paper.y / step).ceil().max(1.0) as usize + 2);
        Self { lines: vec![], cells: vec![vec![]; nx * ny], nx, ny, wall, keep, slabs: vec![], k, step, sx, sy, solid: vec![false; sx * sy] }
    }
    pub(crate) fn word(&mut self, s: Slab) { self.slabs.push(s); }
    fn range(&self, r: &Rect) -> (usize, usize, usize, usize) { let f = |v: f64, n: usize| (v / CELL).floor().clamp(0.0, n as f64 - 1.0) as usize; (f(r.min.x, self.nx), f(r.max.x, self.nx), f(r.min.y, self.ny), f(r.max.y, self.ny)) }
    pub(crate) fn line(&mut self, a: Vec2, b: Vec2, sort: Sort) {
        // what is not on the paper is in nobody's way
        if !Rect::of([a, b]).meets(&self.wall.grown(4.0 * CELL)) { return; }
        if sort == Sort::Hard { let n = (a.dist(b) / (0.45 * self.step)).ceil().clamp(1.0, 20_000.0) as usize; for i in 0..=n { if let Some(c) = self.square(a.lerp(b, i as f64 / n as f64)) { self.solid[c] = true; } } }
        // long ones in pieces, so that they are not in cells they never touch
        let n = (a.dist(b) / (2.0 * CELL)).ceil().clamp(1.0, 400.0) as usize;
        for i in 0..n {
            let (p, q) = (a.lerp(b, i as f64 / n as f64), a.lerp(b, (i + 1) as f64 / n as f64));
            let no = self.lines.len() as u32;
            self.lines.push((p, q, sort));
            let (x0, x1, y0, y1) = self.range(&Rect::of([p, q]));
            for y in y0..=y1 { for x in x0..=x1 { self.cells[y * self.nx + x].push(no); } }
        }
    }
    /// The small square a place is in.
    fn square(&self, p: Vec2) -> Option<usize> {
        let (x, y) = ((p.x / self.step).floor() + 1.0, (p.y / self.step).floor() + 1.0);
        (x >= 1.0 && y >= 1.0 && x < (self.sx - 1) as f64 && y < (self.sy - 1) as f64).then(|| y as usize * self.sx + x as usize)
    }
    /// When all lines are there: everything one cannot get to from the border of the paper is covered.
    pub(crate) fn close(&mut self) {
        let mut free = vec![false; self.solid.len()];
        let mut next = vec![0];
        free[0] = true;
        while let Some(c) = next.pop() {
            let (x, y) = (c % self.sx, c / self.sx);
            for (ok, d) in [(x > 0, c.wrapping_sub(1)), (x + 1 < self.sx, c + 1), (y > 0, c.wrapping_sub(self.sx)), (y + 1 < self.sy, c + self.sx)] { if ok && !free[d] && !self.solid[d] { free[d] = true; next.push(d); } }
        }
        for (s, f) in self.solid.iter_mut().zip(free) { *s = !f; }
    }
    /// Whether a part covers a place.
    pub(crate) fn over(&self, p: Vec2) -> bool { self.square(p).is_some_and(|c| self.solid[c]) }
    /// How much of a line runs over a part.
    fn covered(&self, a: Vec2, b: Vec2) -> f64 { let n = (a.dist(b) / self.step).ceil().clamp(1.0, 2000.0) as usize; (0..n).filter(|i| self.over(a.lerp(b, (*i as f64 + 0.5) / n as f64))).count() as f64 * a.dist(b) / n as f64 }

    fn near(&self, r: &Rect, out: &mut Vec<u32>) {
        out.clear();
        let (x0, x1, y0, y1) = self.range(r);
        for y in y0..=y1 { for x in x0..=x1 { out.extend_from_slice(&self.cells[y * self.nx + x]); } }
        out.sort_unstable();
        out.dedup();
    }

    /// How many lines another one crosses or runs upon.
    pub(crate) fn touches(&self, a: Vec2, b: Vec2) -> f64 {
        let mut near = vec![];
        self.near(&Rect::of([a, b]), &mut near);
        near.iter().map(|i| { let (p, q, sort) = self.lines[*i as usize]; if sort == Sort::Fill { 0.0 } else if beside(a, b, p, q) > 0.5 { 4.0 } else if crossing(a, b, p, q) { 1.0 } else { 0.0 } }).sum()
    }

    /// What a word costs that is not a size: the letter of a section.
    pub(crate) fn letter(&self, s: &Slab) -> f64 {
        let mut near = vec![];
        let b = Rect::of(s.corners());
        self.near(&b, &mut near);
        let lines: f64 = near.iter().map(|i| { let (a, b, sort) = self.lines[*i as usize]; if s.inside(a, b) > 0.0 { match sort { Sort::Hard | Sort::Mark => 10.0, Sort::Soft => 4.0, Sort::Fill => 1.0 } } else { 0.0 } }).sum();
        lines + self.keep.iter().filter(|k| b.meets(k)).count() as f64 * 50.0 + self.slabs.iter().filter(|o| s.meets(o)).count() as f64 * 50.0 + if self.wall.has(b.min) && self.wall.has(b.max) { 0.0 } else { 50.0 }
    }

    /// What a size costs where it stands, against everything but the other sizes.
    pub(crate) fn cost(&self, f: &Figure) -> f64 {
        let (mut c, mut near) = (f.cost, vec![]);
        // sizes stand better beside the part than on it, and lines that run over all of it are hard to follow
        if f.main {
            let (a, b) = f.lines[0];
            if self.over(a.lerp(b, 0.5)) { c += 3.0; }
            for (a, b) in &f.lines[1..] { c += 0.035 * self.covered(*a, *b); }
        } else if let Some(s) = f.slabs.first() && [s.c].into_iter().chain(s.corners().map(|p| s.c.lerp(p, 0.7))).any(|p| self.over(p)) { c += 5.0; }
        for s in &f.slabs {
            let corners = s.corners();
            self.near(&Rect::of(corners).grown(1.0), &mut near);
            for i in &near {
                let (a, b, sort) = self.lines[*i as usize];
                let l = s.inside(a, b);
                if l > 0.0 { let (base, per) = match sort { Sort::Hard => (CLASH + 16.0, 4.0), Sort::Soft => (CLASH, 1.5), Sort::Mark => (CLASH + 10.0, 3.0), /* it is left out around words */ Sort::Fill => (0.6, 0.15) }; c += base + per * l; }
                // a little air around it reads better
                else if sort == Sort::Hard && (Slab { w: s.w + 1.0, h: s.h + 0.7, ..*s }).inside(a, b) > 0.0 { c += 2.0; }
            }
            for p in corners { let (w, d) = (&self.wall, Vec2::new((self.wall.min.x - p.x).max(p.x - self.wall.max.x).max(0.0), (self.wall.min.y - p.y).max(p.y - self.wall.max.y).max(0.0))); if !w.has(p) { c += CLASH + 12.0 * (d.x + d.y); } }
            for k in &self.keep { if Rect::of(corners).meets(k) { c += CLASH + 20.0; } }
            for o in &self.slabs { if s.meets(o) { c += CLASH + 20.0; } }
            for (i, (a, b)) in f.lines.iter().enumerate() { if if f.main { i > 0 } else { i == 0 } { let l = s.inside(*a, *b); /* one that ends on the frame reaches into the air around it */ if l > 1.5 * self.k { c += CLASH + 3.0 * l; } } }
            for a in &f.arcs { for w in a.points(0.3).windows(2) { if s.inside(w[0], w[1]) > 0.0 { c += CLASH; } } }
        }
        // an arrow on the end of a cutting line looks like one of its own
        for (t, d) in &f.arrows {
            let h = tip(*t, *d, self.k);
            self.near(&Rect::of(h.corners()), &mut near);
            if near.iter().any(|i| { let (a, b, sort) = self.lines[*i as usize]; sort == Sort::Mark && h.inside(a, b) > 0.0 }) { c += 10.0; }
        }
        for (i, (a, b, _)) in f.strokes().iter().enumerate() {
            let thin = f.main && i > 0;
            self.near(&Rect::of([*a, *b]), &mut near);
            for j in &near {
                let (p, q, sort) = self.lines[*j as usize];
                // upon a line of the part, or right beside it, it cannot be told from it
                if sort == Sort::Hard { let l = beside(*a, *b, p, q); if l > 1.0 { c += if thin { 0.3 } else { 3.0 } + 0.2 * l.min(20.0); } }
                if sort != Sort::Fill && crossing(*a, *b, p, q) { c += match (sort, thin) { (Sort::Hard, true) => 0.15, (Sort::Hard, false) => 1.5, (Sort::Mark, _) => 6.0, (_, true) => 0.1, _ => 0.8 }; }
            }
            for k in &self.keep { let s = Slab { c: k.mid(), w: 0.5 * k.w(), h: 0.5 * k.h(), turn: 0.0 }; if s.inside(*a, *b) > 0.0 { c += CLASH; } }
            for s in &self.slabs { let l = s.inside(*a, *b); if l > 0.0 { c += CLASH + 3.0 * l; } }
        }
        c
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Line { Ext, Main, Lead, Arc }

impl Figure {
    /// All its lines as straight pieces.
    pub(crate) fn ways(&self) -> Vec<(Vec2, Vec2)> { self.strokes().into_iter().map(|s| (s.0, s.1)).collect() }
    /// All its lines as straight pieces, each with what it is.
    fn strokes(&self) -> Vec<(Vec2, Vec2, Line)> {
        let mut out: Vec<(Vec2, Vec2, Line)> = self.lines.iter().enumerate().map(|(i, l)| (l.0, l.1, if self.main { if i == 0 { Line::Main } else { Line::Ext } } else if self.arcs.is_empty() { Line::Lead } else { Line::Ext })).collect();
        for a in &self.arcs { out.extend(a.points(0.3).windows(2).map(|w| (w[0], w[1], Line::Arc))); }
        out
    }
}

/// A figure with what is asked about it again and again.
struct Known { at: Vec2, fig: Figure, own: f64, on: Rect, strokes: Vec<(Vec2, Vec2, Line)> }

/// How much two sizes are in each other's way.
fn among(a: &Known, b: &Known, k: f64) -> f64 {
    let far = 6.4 * k;
    if !a.on.grown(far).meets(&b.on) { return 0.0; }
    let mut c = 0.0;
    for s in &a.fig.slabs { for o in &b.fig.slabs { if s.meets(o) { c += CLASH + 20.0; } } }
    for (x, y) in [(a, b), (b, a)] {
        for s in &x.fig.slabs { for (p, q, _) in &y.strokes { let l = s.inside(*p, *q); if l > 0.0 { c += CLASH + 3.0 * l; } } }
        // a line through an arrow
        for (t, d) in &x.fig.arrows { let h = tip(*t, *d, k); for (p, q, _) in &y.strokes { if h.inside(*p, *q) > 0.0 { c += 4.0; } } }
    }
    const COST: [[f64; 4]; 4] = [[0.5, 5.0, 2.0, 2.5], [5.0, 8.0, 6.0, 6.0], [2.0, 6.0, 8.0, 6.0], [2.5, 6.0, 6.0, 8.0]];
    for (p, q, s) in &a.strokes { for (u, v, t) in &b.strokes { 
        if crossing(*p, *q, *u, *v) { c += COST[*s as usize][*t as usize]; }
        // a line to a note that runs along another line looks like one with it
        if (*s == Line::Lead) != (*t == Line::Lead) || (*s == Line::Lead && *t == Line::Lead) { let l = beside(*p, *q, *u, *v); if l > 1.0 { c += 8.0 + 0.3 * l; } }
    } }
    if a.fig.main && b.fig.main {
        let ((p, q), (u, v)) = (a.fig.lines[0], b.fig.lines[0]);
        let (l, m) = (p.dist(q), u.dist(v));
        let e = (q - p) * (1.0 / l.max(1e-9));
        if (v - u).cross(e).abs() < 0.02 * m {
            let (x, y) = ((u - p).dot(e), (v - p).dot(e));
            let off = (u - p).cross(e).abs();
            if x.max(y) > -k && x.min(y) < l + k { if off < far { c += 30.0; } } else if off < 0.05 { c -= 2.0; }
        }
    }
    c
}

/// The places all sizes may take, and what each pair of them costs, worked out once.
struct Pool { all: Vec<Vec<Known>>, first: Vec<usize>, table: Vec<std::cell::Cell<f32>>, k: f64, fixed: Vec<bool> }

impl Pool {
    fn new(all: Vec<Vec<Known>>, k: f64, fixed: &[bool]) -> Self {
        let first: Vec<usize> = all.iter().scan(0, |n, l| { let f = *n; *n += l.len(); Some(f) }).collect();
        let n: usize = all.iter().map(|l| l.len()).sum();
        Self { all, first, table: vec![std::cell::Cell::new(f32::NAN); if n <= 4000 { n * n } else { 0 }], k, fixed: fixed.to_vec() }
    }
    fn len(&self) -> usize { self.all.len() }
    fn pair(&self, i: usize, c: usize, j: usize, d: usize) -> f64 {
        let work = || among(&self.all[i][c], &self.all[j][d], self.k);
        if self.table.is_empty() { return work(); }
        let n = (self.table.len() as f64).sqrt() as usize;
        let (x, y) = (self.first[i] + c, self.first[j] + d);
        let cell = &self.table[x.min(y) * n + x.max(y)];
        if cell.get().is_nan() { cell.set(work() as f32); }
        f64::from(cell.get())
    }
    /// What a size costs at one of its places, against all others but those in `out`. Stops when it gets worse than `best`.
    fn one(&self, now: &[Option<usize>], i: usize, c: usize, out: &[usize], best: f64) -> f64 {
        let mut s = self.all[i][c].own;
        for (j, d) in now.iter().enumerate() { if j != i && let Some(d) = d && !out.contains(&j) { s += self.pair(i, c, j, *d); if s > best + 8.0 { break; } } }
        s
    }
    fn best(&self, now: &[Option<usize>], i: usize, most: usize) -> (f64, usize) {
        let mut best = (f64::INFINITY, 0);
        for c in 0..self.all[i].len().min(most) {
            // the places are in the order of what they cost by themselves
            if self.all[i][c].own - 2.0 * self.len() as f64 > best.0 { break; }
            let s = self.one(now, i, c, &[], best.0);
            if s < best.0 - 1e-9 { best = (s, c); }
        }
        best
    }

    fn settle(&self, now: &mut [Option<usize>], order: &[usize], rounds: usize) {
        for _ in 0..rounds {
            let mut moved = false;
            for &i in order { let b = self.best(now, i, usize::MAX).1; if now[i] != Some(b) { now[i] = Some(b); moved = true; } }
            if !moved { break; }
        }
    }

    /// A size that touches something may push others away, if all of them together stand better then.
    fn push(&self, now: &mut [Option<usize>]) {
        let n = self.len();
        for _ in 0..4 {
            let mut moved = false;
            for i in 0..n {
                let Some(c0) = now[i].filter(|_| !self.fixed[i]) else { continue };
                let cost = self.one(now, i, c0, &[], f64::INFINITY);
                if cost < 2.0 { continue; }
                // the places with the fewest others in the way, and there the cheapest first
                let mut tries: Vec<(usize, f64, usize, Vec<usize>)> = (0..self.all[i].len().min(80)).filter(|c| *c != c0 && self.all[i][*c].own < cost - 0.5).map(|c| { let hit: Vec<usize> = (0..n).filter(|j| *j != i && now[*j].is_some_and(|d| self.pair(i, c, *j, d) > 1.5)).collect(); (hit.len(), self.all[i][c].own, c, hit) }).filter(|t| t.0 > 0 && t.0 < 5 && !t.3.iter().any(|j| self.fixed[*j])).collect();
                tries.sort_by(|a, b| (a.1 + 1.5 * a.0 as f64).total_cmp(&(b.1 + 1.5 * b.0 as f64)));
                for (_, _, c, hit) in tries.into_iter().take(24) {
                    // all that would change, before and after
                    let mut set = hit.clone();
                    set.push(i);
                    let sum = |now: &[Option<usize>]| -> f64 { set.iter().enumerate().map(|(x, j)| self.one(now, *j, now[*j].unwrap_or(0), &set[..x], f64::INFINITY)).sum() };
                    let before = sum(now);
                    let old: Vec<Option<usize>> = set.iter().map(|j| now[*j]).collect();
                    now[i] = Some(c);
                    for _ in 0..2 { for j in &hit { now[*j] = Some(self.best(now, *j, usize::MAX).1); } }
                    if sum(now) < before - 0.1 { moved = true; break; }
                    for (j, o) in set.iter().zip(old) { now[*j] = o; }
                }
            }
            if !moved { return; }
        }
    }
    fn costs(&self, now: &[Option<usize>]) -> Vec<f64> { (0..self.len()).map(|i| self.one(now, i, now[i].unwrap_or(0), &[], f64::INFINITY)).collect() }
}

/// Where the text of every size goes, and what that costs. `fixed` ones stay; the others like their old place better than another one
/// that is as good.
pub(crate) fn place(room: &Room, list: &[Ready], on: &[Rect], fixed: &[bool], old: &[Option<Vec2>]) -> Vec<(Vec2, f64)> {
    let n = list.len();
    if n == 0 { return vec![]; }
    let known = |r: &Ready, at: Vec2, more: f64| { let fig = r.figure(at); let own = room.cost(&fig) + more; Known { at, on: fig.bounds(), strokes: fig.strokes(), own, fig } };
    let tries = |i: usize, more: bool| -> Vec<Known> {
        let r = &list[i];
        if fixed[i] { return vec![known(r, old[i].unwrap_or_default(), 0.0)]; }
        let mut v: Vec<Known> = r.seats(&on[i], more).into_iter().filter(|a| a.is_finite()).map(|a| known(r, a, 0.0)).collect();
        v.extend(old[i].filter(|a| a.is_finite()).map(|a| known(r, a, -4.0)));
        if v.is_empty() { v.push(known(r, Vec2::ZERO, 0.0)); }
        v.sort_by(|a, b| a.own.total_cmp(&b.own));
        v.truncate(if more { 160 } else { 80 });
        v
    };
    // short sizes stand close to the part and long ones further out
    let mut order: Vec<usize> = (0..n).collect();
    let long = |r: &Ready| match &r.shape { crate::figure::Shape::Straight { a, b, .. } => b.x - a.x, crate::figure::Shape::Angle { .. } => 1e3, crate::figure::Shape::Row { .. } => 1.5e3, _ => 2e3 };
    order.sort_by(|a, b| fixed[*b].cmp(&fixed[*a]).then(long(&list[*a]).total_cmp(&long(&list[*b]))));
    let k = list[0].k;
    let mut now: Vec<Option<usize>> = vec![None; n];
    let mut pool = Pool::new(spread(n, 2, |i| tries(i, false)), k, fixed);
    pool.settle(&mut now, &order, 5);
    pool.push(&mut now);
    let first = pool.costs(&now);
    let bad: Vec<usize> = (0..n).filter(|i| !fixed[*i] && first[*i] >= WORSE).collect();
    if !bad.is_empty() {
        let more = spread(bad.len(), 1, |i| tries(bad[i], true));
        let mut all = pool.all;
        for (i, mut l) in bad.into_iter().zip(more) {
            // the place it has now stays among them
            if let Some(c) = now[i] { let keep = all[i].swap_remove(c); let at = l.iter().position(|x| x.own >= keep.own).unwrap_or(l.len()); l.insert(at, keep); now[i] = Some(at); }
            all[i] = l;
        }
        pool = Pool::new(all, k, fixed);
        pool.settle(&mut now, &order, 4);
        pool.push(&mut now);
        pool.settle(&mut now, &order, 2);
    }
    let last = pool.costs(&now);
    (0..n).map(|i| (pool.all[i][now[i].unwrap_or(0)].at, last[i])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::v2;

    fn room(lines: &[(f64, f64, f64, f64)]) -> Room {
        let mut r = Room::new(v2(210.0, 297.0), Rect::new(22.0, 12.0, 176.0, 273.0), vec![], 1.0);
        for (a, b, c, d) in lines { r.line(v2(*a, *b), v2(*c, *d), Sort::Hard); }
        r.close();
        r
    }

    #[test]
    fn what_lines_enclose_is_covered() {
        // a square with a slanted side, and beside it a corner that is open
        let r = room(&[(50.0, 50.0, 90.0, 50.0), (90.0, 50.0, 100.0, 90.0), (100.0, 90.0, 50.0, 90.0), (50.0, 90.0, 50.0, 50.0), (130.0, 50.0, 130.0, 90.0), (130.0, 90.0, 170.0, 90.0)]);
        for (x, y, on) in [(70.0, 70.0, true), (52.0, 52.0, true), (91.0, 70.0, true), (97.0, 55.0, false), (45.0, 70.0, false), (110.0, 70.0, false), (150.0, 70.0, false), (0.5, 0.5, false), (209.0, 296.0, false), (-5.0, 70.0, false), (500.0, 70.0, false)] { assert_eq!(r.over(v2(x, y)), on, "{x}, {y}"); }
        // a line right through it, to within a square at each end
        let l = r.covered(v2(20.0, 70.0), v2(120.0, 70.0));
        assert!((l - 45.0).abs() < 2.5, "{l}");
        assert_eq!(r.covered(v2(20.0, 20.0), v2(120.0, 20.0)), 0.0);
    }

    #[test]
    fn a_price_tells_what_cannot_be_read() {
        let mut r = room(&[(50.0, 50.0, 90.0, 50.0)]);
        r.word(Slab { c: v2(150.0, 150.0), w: 10.0, h: 4.0, turn: 0.0 });
        let at = |x: f64, y: f64| r.cost(&Figure { slabs: vec![Slab { c: v2(x, y), w: 6.0, h: 2.0, turn: 0.0 }], ..Figure::default() });
        // on a line, on a word, outside of the frame; and right beside a line, which is only not beautiful
        for (x, y) in [(70.0, 51.0), (140.0, 150.0), (20.0, 100.0)] { assert!(at(x, y) >= CLASH, "{x}, {y}: {}", at(x, y)); }
        assert!(at(70.0, 47.5) > 0.0 && at(70.0, 47.5) < CLASH);
        assert_eq!(at(70.0, 100.0), 0.0);
    }
}

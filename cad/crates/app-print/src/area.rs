//! Flat areas. An area is a list of closed loops with the material on the left: outer loops turn left, holes turn right.
//! Corners sit on a grid of 0.1 µm, so every question "left or right of" has an exact answer and loops can never cross because of rounding.
use std::cmp::Ordering;
use std::collections::HashSet;

/// Steps of the grid in a millimetre.
pub const U: f64 = 1e4;
pub type Pt = [i64; 2];
pub type Ring = Vec<Pt>;
pub type Area = Vec<Ring>;

/// An edge always points up, or right when it is level. `wa` and `wb` say how often it was drawn that way in the first and the second area.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Edge { a: Pt, b: Pt, wa: i32, wb: i32 }

/// Twice the area of the triangle a, b, p: above 0 when p lies left of the line from a to b.
fn side(a: Pt, b: Pt, p: Pt) -> i64 { (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) }
fn cross(u: Pt, v: Pt) -> i64 { u[0] * v[1] - u[1] * v[0] }
fn less(a: Pt, b: Pt) -> Pt { [a[0] - b[0], a[1] - b[1]] }

fn put(e: &mut Vec<Edge>, a: Pt, b: Pt, wa: i32, wb: i32) {
    if a == b { return; }
    e.push(if (a[1], a[0]) < (b[1], b[0]) { Edge { a, b, wa, wb } } else { Edge { a: b, b: a, wa: -wa, wb: -wb } });
}
fn put_all(e: &mut Vec<Edge>, l: &[Ring], wa: i32, wb: i32) { for r in l { if let Some(last) = r.last() { let mut p = *last; for q in r { put(e, p, *q, wa, wb); p = *q; } } } }

/// Sorts by start (up, then right), then by direction from left to right. Equal edges become one, and those that cancel out go away.
fn order(e: &mut Vec<Edge>) {
    e.sort_unstable_by(|i, j| (i.a[1], i.a[0]).cmp(&(j.a[1], j.a[0])).then_with(|| cross(less(i.b, i.a), less(j.b, j.a)).cmp(&0)).then_with(|| (i.b[1], i.b[0]).cmp(&(j.b[1], j.b[0]))));
    let mut k = 0;
    for i in 0..e.len() {
        let p = e[i];
        if k > 0 && e[k - 1].a == p.a && e[k - 1].b == p.b { e[k - 1].wa += p.wa; e[k - 1].wb += p.wb; continue; }
        if k > 0 && e[k - 1].wa == 0 && e[k - 1].wb == 0 { k -= 1; }
        e[k] = p;
        k += 1;
    }
    if k > 0 && e[k - 1].wa == 0 && e[k - 1].wb == 0 { k -= 1; }
    e.truncate(k);
}

const BANDS: usize = 48;

/// Whether an edge passes through the grid cell of a corner: `s` = twice how far left of it the corner lies, `t` = the sum of both its sides, `ex` = how far it
/// goes to the right. A cell owns its left and lower rim only, so that a line through the point where four cells meet belongs to one of them.
fn through(s: i64, t: i64, ex: i64) -> bool { s.abs() < t || s == -t && ex < 0 }
/// a + e × d / m, rounded to the cell it lies in.
fn meet(a: i64, e: i64, d: i64, m: i64) -> i64 { let (n, m) = if m < 0 { (-(e as i128 * d as i128), -(m as i128)) } else { (e as i128 * d as i128, m as i128) }; a + (2 * n + m).div_euclid(2 * m) as i64 }

/// Makes edges meet only at corners. Crossings are rounded to the grid, and every edge that passes through the grid cell of any corner is
/// led through that corner (snap rounding): after one pass nothing crosses, however many outlines lie almost on top of each other.
/// False when there was nothing to do. A sweep along the longer side; across it edges wait in bands, so each one only meets those close by.
fn snap(e: &mut Vec<Edge>) -> bool {
    let n = e.len();
    if n == 0 { return false; }
    let (mut x0, mut x1, mut y1) = (i64::MAX, i64::MIN, i64::MIN);
    for q in e.iter() { x0 = x0.min(q.a[0]).min(q.b[0]); x1 = x1.max(q.a[0]).max(q.b[0]); y1 = y1.max(q.b[1]); }
    let y0 = e[0].a[1];
    // m, o = where an edge begins and ends along the sweep; l, h = across it
    let flat = x1 - x0 > y1 - y0;
    #[derive(Clone, Copy)]
    struct Reach { m: i64, o: i64, l: i64, h: i64, first: usize }
    let mut at: Vec<Reach> = e.iter().map(|q| { let (l, h) = (q.a[0].min(q.b[0]), q.a[0].max(q.b[0])); if flat { Reach { m: l, o: h, l: q.a[1], h: q.b[1], first: 0 } } else { Reach { m: q.a[1], o: q.b[1], l, h, first: 0 } } }).collect();
    let mut turn: Vec<u32> = (0..n as u32).collect();
    if flat { turn.sort_unstable_by_key(|i| (at[*i as usize].m, *i)); }
    let (base, wide) = if flat { (y0 - 1, y1 - y0) } else { (x0 - 1, x1 - x0) };
    let inv = (if n < 40 { 1.0 } else { BANDS as f64 - 0.001 }) / (wide + 3) as f64;
    let band_of = |v: i64| ((v - base) as f64 * inv) as usize;
    let mut bands: Vec<Vec<u32>> = vec![vec![]; BANDS];
    let mut cuts: Vec<(u32, Pt)> = vec![];
    let mut hot: Vec<Pt> = vec![];
    let mut cut = |i: u32, q: &Edge, p: Pt| if p != q.a && p != q.b { cuts.push((i, p)); };
    let within = |p: Pt, q: &Edge| p[1] >= q.a[1] && p[1] <= q.b[1] && p[0] >= q.a[0].min(q.b[0]) && p[0] <= q.a[0].max(q.b[0]);
    for &i in &turn {
        let (q, r) = (e[i as usize], at[i as usize]);
        let (ex, ey) = (q.b[0] - q.a[0], q.b[1] - q.a[1]);
        let t = ex.abs() + ey;
        let (b0, b1) = (band_of(r.l - 1), band_of(r.h + 1));
        at[i as usize].first = b0;
        for b in b0..=b1 {
            let list = &mut bands[b];
            let mut k = 0;
            for s in 0..list.len() {
                let j = list[s];
                let g = at[j as usize];
                if g.o < r.m - 1 { continue; }
                list[k] = j;
                k += 1;
                // two that share several bands meet only in the first of them
                if g.h < r.l - 1 || g.l > r.h + 1 || (b != b0 && b != g.first) { continue; }
                let f = e[j as usize];
                let (c0, c1) = (2 * side(q.a, q.b, f.a), 2 * side(q.a, q.b, f.b));
                if (c0 > t && c1 > t) || (c0 < -t && c1 < -t) { continue; }
                let u = (f.b[0] - f.a[0]).abs() + f.b[1] - f.a[1];
                let (d0, d1) = (2 * side(f.a, f.b, q.a), 2 * side(f.a, f.b, q.b));
                if (d0 > u && d1 > u) || (d0 < -u && d1 < -u) { continue; }
                // corners of one in the cells the other passes through
                if through(c0, t, ex) && within(f.a, &q) { cut(i, &q, f.a); }
                if through(c1, t, ex) && within(f.b, &q) { cut(i, &q, f.b); }
                if through(d0, u, f.b[0] - f.a[0]) && within(q.a, &f) { cut(j, &f, q.a); }
                if through(d1, u, f.b[0] - f.a[0]) && within(q.b, &f) { cut(j, &f, q.b); }
                if (c0 > 0) != (c1 > 0) && c0 != 0 && c1 != 0 && (d0 > 0) != (d1 > 0) && d0 != 0 && d1 != 0 {
                    let p = [meet(q.a[0], ex, d0, d0 - d1), meet(q.a[1], ey, d0, d0 - d1)];
                    cut(i, &q, p);
                    cut(j, &f, p);
                    hot.push(p);
                }
            }
            list.truncate(k);
            list.push(i);
        }
    }
    if cuts.is_empty() && hot.is_empty() { return false; }
    // new corners attract the edges that pass through their cells
    let along = |p: &Pt| if flat { p[0] } else { p[1] };
    hot.sort_unstable_by_key(|p| (along(p), p[0], p[1]));
    hot.dedup();
    for b in &mut bands { b.clear(); }
    let mut s = 0;
    for p in &hot {
        let here = along(p);
        while s < n {
            let i = turn[s];
            let r = at[i as usize];
            if r.m > here { break; }
            if r.o >= here { for b in &mut bands[band_of(r.l - 1)..=band_of(r.h + 1)] { b.push(i); } }
            s += 1;
        }
        bands[band_of(if flat { p[1] } else { p[0] })].retain(|i| {
            if at[*i as usize].o < here { return false; }
            let q = &e[*i as usize];
            if within(*p, q) && through(2 * side(q.a, q.b, *p), (q.b[0] - q.a[0]).abs() + q.b[1] - q.a[1], q.b[0] - q.a[0]) && *p != q.a && *p != q.b { cuts.push((*i, *p)); }
            true
        });
    }
    if cuts.is_empty() { return false; }
    cuts.sort_unstable_by(|(i, p), (j, q)| i.cmp(j).then_with(|| { let d = less(e[*i as usize].b, e[*i as usize].a); ((p[0] - q[0]) * d[0] + (p[1] - q[1]) * d[1]).cmp(&0) }).then_with(|| p.cmp(q)));
    let mut k = 0;
    while k < cuts.len() {
        let i = cuts[k].0 as usize;
        let q = e[i];
        let mut p = q.a;
        while k < cuts.len() && cuts[k].0 as usize == i { let c = cuts[k].1; put(e, p, c, q.wa, q.wb); p = c; k += 1; }
        put(e, p, q.b, q.wa, q.wb);
        e[i] = Edge { a: [0, 0], b: [0, 0], wa: 0, wb: 0 };
    }
    e.retain(|q| q.a != q.b);
    true
}

/// How many times each side of every edge is wound around, by a sweep from below: left a, left b, right a, right b.
fn wind(e: &[Edge]) -> Vec<[i32; 4]> {
    let mut w = vec![[0; 4]; e.len()];
    let mut act: Vec<u32> = vec![];
    let mut i = 0;
    while i < e.len() {
        let p = e[i].a;
        let mut g = i + 1;
        while g < e.len() && e[g].a == p { g += 1; }
        // walk from the left past everything left of this point, dropping what has ended
        let (mut r, mut k) = (0, 0);
        while r < act.len() {
            let f = &e[act[r] as usize];
            if !(f.b[1] < p[1] || f.b[1] == p[1] && f.b[0] <= p[0]) {
                if side(f.a, f.b, p) > 0 { break; }
                act[k] = act[r];
                k += 1;
            }
            r += 1;
        }
        let (mut a, mut b) = if k > 0 { let v = w[act[k - 1] as usize]; (v[2], v[3]) } else { (0, 0) };
        act.splice(k..r, i as u32..g as u32);
        for j in i..g { let (a0, b0) = (a, b); a -= e[j].wa; b -= e[j].wb; w[j] = [a0, b0, a, b]; }
        i = g;
    }
    w
}

/// Gives every corner a number.
struct Corners { hash: Vec<u32>, mask: usize, p: Vec<Pt> }
impl Corners {
    fn new(n: usize) -> Self { let size = (n * 4).max(64).next_power_of_two(); Self { hash: vec![u32::MAX; size], mask: size - 1, p: vec![] } }
    fn id(&mut self, q: Pt) -> u32 {
        let mut h = ((q[0] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (q[1] as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).wrapping_mul(0xFF51_AFD7_ED55_8CCD) as usize >> 20;
        loop {
            h &= self.mask;
            let v = self.hash[h];
            if v == u32::MAX { self.hash[h] = self.p.len() as u32; self.p.push(q); return self.p.len() as u32 - 1; }
            if self.p[v as usize] == q { return v; }
            h += 1;
        }
    }
}

/// Which of two directions comes first when one turns right from `from`; `from` itself comes last.
fn sooner(from: Pt, u: Pt, v: Pt) -> Ordering {
    let half = |w: Pt| { let c = cross(from, w); if c < 0 { 0 } else if c == 0 && from[0] * w[0] + from[1] * w[1] < 0 { 1 } else if c > 0 { 2 } else { 3 } };
    half(u).cmp(&half(v)).then_with(|| cross(u, v).cmp(&0))
}

const NONE: u32 = u32::MAX;

/// The loops around everything the rule calls inside.
fn trace(e: &[Edge], w: &[[i32; 4]], tol: f64, inside: impl Fn(i32, i32) -> bool) -> Area {
    let mut ids = Corners::new(e.len());
    let (mut from, mut to, mut next, mut head): (Vec<u32>, Vec<u32>, Vec<u32>, Vec<u32>) = (vec![], vec![], vec![], vec![]);
    for (q, w) in e.iter().zip(w) {
        let l = inside(w[0], w[1]);
        if l == inside(w[2], w[3]) { continue; }
        let (p, r) = (ids.id(q.a), ids.id(q.b));
        head.resize(ids.p.len(), NONE);
        let (p, r) = if l { (p, r) } else { (r, p) };
        next.push(head[p as usize]);
        head[p as usize] = from.len() as u32;
        from.push(p);
        to.push(r);
    }
    let p = &ids.p;
    let mut out = vec![];
    let mut line: Vec<Pt> = vec![];
    for s in 0..from.len() {
        if from[s] == NONE { continue; }
        let start = from[s];
        let mut k = s as u32;
        line.clear();
        loop {
            let (u, v) = (from[k as usize] as usize, to[k as usize] as usize);
            line.push(p[u]);
            // take k off the list of its corner
            if head[u] == k { head[u] = next[k as usize]; } else { let mut q = head[u]; while next[q as usize] != k { q = next[q as usize]; } next[q as usize] = next[k as usize]; }
            from[k as usize] = NONE;
            let mut f = head[v];
            if f == NONE { break; }
            let came = less(p[u], p[v]);
            let way = |q: u32| less(p[to[q as usize] as usize], p[v]);
            // several ways on: the first one to the right of where we came from keeps areas apart that touch
            let mut q = next[f as usize];
            while q != NONE { if sooner(came, way(q), way(f)) == Ordering::Less { f = q; } q = next[q as usize]; }
            // a pinched corner: closing here is right when the first edge of this loop would be the next one
            if v as u32 == start && line.len() > 1 && sooner(came, less(line[1], p[v]), way(f)) != Ordering::Greater { break; }
            k = f;
        }
        if let Some(r) = tidy(&line, tol) { out.push(r); }
    }
    out
}

/// Whether the corner b between a and c does not bend.
fn straight(a: Pt, b: Pt, c: Pt, tol: f64) -> bool {
    let (d, e, f) = (less(c, a), less(b, a), less(b, c));
    if d == [0, 0] { return true; }
    let l = ((d[0] * d[0] + d[1] * d[1]) as f64).sqrt();
    cross(e, d).abs() as f64 <= tol * l && e[0] * d[0] + e[1] * d[1] > 0 && f[0] * d[0] + f[1] * d[1] < 0
}
/// Drops corners that do not bend.
fn tidy(p: &[Pt], tol: f64) -> Option<Ring> {
    if p.len() < 3 { return None; }
    let mut keep: Ring = Vec::with_capacity(p.len());
    for q in p {
        while keep.len() >= 2 && straight(keep[keep.len() - 2], keep[keep.len() - 1], *q, tol) { keep.pop(); }
        // a way there and back leaves its foot twice: an edge without a length has no side, and a move would tear the outline open there
        if keep.last() != Some(q) { keep.push(*q); }
    }
    // the same at the joint
    let mut s = 0;
    while keep.len() - s >= 3 {
        let k = keep.len();
        if keep[k - 1] == keep[s] || straight(keep[k - 2], keep[k - 1], keep[s], tol) { keep.pop(); } else if straight(keep[k - 1], keep[s], keep[s + 1], tol) { s += 1; } else { break; }
    }
    if keep.len() - s < 3 { return None; }
    keep.drain(..s);
    keep.shrink_to_fit();
    Some(keep)
}

fn finish(mut e: Vec<Edge>, tol: f64, inside: impl Fn(i32, i32) -> bool) -> Area {
    order(&mut e);
    if snap(&mut e) { order(&mut e); }
    let w = wind(&e);
    trace(&e, &w, tol, inside)
}
fn edges(l: &[Ring]) -> usize { l.iter().map(Vec::len).sum() }

/// Everything that lies in any of them.
pub fn or(l: &[&[Ring]]) -> Area { let mut e = Vec::with_capacity(l.iter().map(|a| edges(a)).sum()); for a in l { put_all(&mut e, a, 1, 0); } finish(e, 0.75, |p, _| p >= 1) }
/// A raw section: loops that overlap become one, and corners that only rounding made go away.
pub fn clean(l: &[Ring]) -> Area { let mut e = Vec::with_capacity(edges(l)); put_all(&mut e, l, 1, 0); finish(e, 2.0, |p, _| p >= 1) }
/// What lies in both.
pub fn and(p: &[Ring], q: &[Ring]) -> Area { if p.is_empty() || q.is_empty() { return vec![]; } let mut e = Vec::with_capacity(edges(p) + edges(q)); put_all(&mut e, p, 1, 0); put_all(&mut e, q, 0, 1); finish(e, 0.75, |p, q| p >= 1 && q >= 1) }
/// The first without the second.
pub fn sub(p: &[Ring], q: &[Ring]) -> Area { lack(p, &[q]) }
/// The first without the part that every one of the others covers.
pub fn lack(p: &[Ring], l: &[&[Ring]]) -> Area {
    if p.is_empty() || l.is_empty() || l.iter().any(|q| q.is_empty()) { return p.to_vec(); }
    let mut e = Vec::with_capacity(edges(p) + l.iter().map(|q| edges(q)).sum::<usize>());
    put_all(&mut e, p, 1, 0);
    for q in l { put_all(&mut e, q, 0, 1); }
    let m = l.len() as i32;
    finish(e, 0.75, move |p, q| p >= 1 && q < m)
}

/// Narrower than twice the move in any direction: the loop closes up completely. Moving it would only turn it inside out, with every edge crossing every other.
fn closes(r: &[Pt], d: f64) -> bool {
    if size(r) * d > 0.0 { return false; }
    let w = 2.0 * d.abs();
    let b = bounds(r);
    if ((b[2] - b[0]) as f64) < w || ((b[3] - b[1]) as f64) < w { return true; }
    let mut long = (0, [1, 0]);
    let mut p = r[r.len() - 1];
    for q in r { let v = less(*q, p); let l = v[0] * v[0] + v[1] * v[1]; if l > long.0 { long = (l, v); } p = *q; }
    if long.0 == 0 { return true; }
    let (mut lo, mut hi) = (i64::MAX, i64::MIN);
    for q in r { let h = cross(less(*q, p), long.1); lo = lo.min(h); hi = hi.max(h); }
    ((hi - lo) as f64) < w * (long.0 as f64).sqrt()
}

/// How the corners of a moved outline look.
#[derive(Clone, Copy)]
enum Corner<'a> { /** Round, following the true distance. */ Round, /** Sharp where the tip lands on a corner of that other outline, else round. */ Sharp(&'a HashSet<Pt>) }
const LIMIT: f64 = 3.0;
fn cell(x: f64, y: f64) -> Pt { [(x / 256.0).floor() as i64, (y / 256.0).floor() as i64] }

/// Grows by d, or shrinks when it is negative. `tol` = how far a round corner may be off.
pub fn offset(l: &[Ring], d: f64, tol: f64) -> Area { shift(l, d, tol, Corner::Round) }
/// The same, but corners stay sharp whose tip lands on a corner of `only`: what was shrunk from it before gets its corners back.
pub fn back_to(l: &[Ring], d: f64, only: &[Ring]) -> Area { let spots = only.iter().flatten().map(|p| cell(p[0] as f64, p[1] as f64)).collect(); shift(l, d, 50.0, Corner::Sharp(&spots)) }

fn shift(l: &[Ring], d: f64, tol: f64, corner: Corner) -> Area {
    if d == 0.0 { return l.to_vec(); }
    let far = d.abs();
    let step = 2.0 * (1.0 - tol.min(far) / far).max(0.0).acos();
    let known = |x: f64, y: f64| match corner { Corner::Round => false, Corner::Sharp(s) => [-128.0, 128.0].iter().any(|i| [-128.0, 128.0].iter().any(|j| s.contains(&cell(x + i, y + j)))) };
    let mut e = Vec::with_capacity(edges(l) * 2);
    let mut n: Vec<([f64; 2], f64)> = vec![];
    let mut hard: Vec<bool> = vec![];
    let mut out: Ring = vec![];
    let mut once: Ring = vec![];
    for r in l {
        once.clear();
        once.extend((0..r.len()).filter(|i| r[*i] != r[(i + 1) % r.len()]).map(|i| r[i]));
        let r = &once;
        let k = r.len();
        if k < 3 || closes(r, d) { continue; }
        n.clear();
        n.extend((0..k).map(|i| { let v = less(r[(i + 1) % k], r[i]); let l = ((v[0] * v[0] + v[1] * v[1]) as f64).sqrt().max(1e-9); ([v[1] as f64 / l, -v[0] as f64 / l], l) }));
        hard.clear();
        hard.resize(k, false);
        // where the moved edges overlap they meet in one point, if both are long enough for it
        let trim = |i: usize| { let (u, v) = (n[(i + k - 1) % k].0, n[i].0); let (s, c) = (u[0] * v[1] - u[1] * v[0], u[0] * v[0] + u[1] * v[1]); if s * d >= 0.0 { 0.0 } else if c < -0.95 { f64::INFINITY } else { far * s.abs() / (1.0 + c) } };
        let mut t0 = trim(0);
        for i in 0..k { let t1 = trim((i + 1) % k); if t0 + t1 > n[i].1 * 0.98 { hard[i] = true; hard[(i + 1) % k] = true; } t0 = t1; }
        out.clear();
        let mut go = |x: f64, y: f64| out.push([x.round() as i64, y.round() as i64]);
        for i in 0..k {
            let (x, y) = (r[i][0] as f64, r[i][1] as f64);
            let (u, v) = (n[(i + k - 1) % k].0, n[i].0);
            let (s, c) = (u[0] * v[1] - u[1] * v[0], u[0] * v[0] + u[1] * v[1]);
            let tip = d / (1.0 + c);
            let tip = [x + (u[0] + v[0]) * tip, y + (u[1] + v[1]) * tip];
            if s * d < 0.0 { if hard[i] { go(x + u[0] * d, y + u[1] * d); go(x, y); go(x + v[0] * d, y + v[1] * d); } else { go(tip[0], tip[1]); } continue; }
            let w = s.abs().atan2(c);
            if w < 1e-9 { go(x + v[0] * d, y + v[1] * d); continue; }
            if w < step || 2.0 / (1.0 + c) <= LIMIT * LIMIT && known(tip[0], tip[1]) { go(tip[0], tip[1]); continue; }
            let m = (w / step).ceil().max(1.0);
            let (sa, ca) = (w / m * if s == 0.0 { d } else { s }.signum()).sin_cos();
            let mut a = u;
            go(x + a[0] * d, y + a[1] * d);
            for _ in 1..m as usize { a = [a[0] * ca - a[1] * sa, a[0] * sa + a[1] * ca]; go(x + a[0] * d, y + a[1] * d); }
            go(x + v[0] * d, y + v[1] * d);
        }
        put_all(&mut e, std::slice::from_ref(&out), 1, 0);
    }
    if e.is_empty() { vec![] } else { finish(e, 0.75, |p, _| p >= 1) }
}
/// Shrinks and grows back (d above 0): what is narrower than twice as much goes away. The other way round small gaps close.
pub fn open(l: &[Ring], d: f64, tol: f64) -> Area { offset(&offset(l, -d, tol), d, tol) }

/// Square grid steps, below 0 for a hole.
pub fn size(r: &[Pt]) -> f64 { let Some(o) = r.last() else { return 0.0 }; let mut p = [0, 0]; let mut s = 0i128; for q in r { let q = less(*q, *o); s += cross(p, q) as i128; p = q; } s as f64 / 2.0 }
pub fn total(l: &[Ring]) -> f64 { l.iter().map(|r| size(r)).sum() }
/// The way around it.
pub fn around(r: &[Pt]) -> f64 { (0..r.len()).map(|i| far(r[i], r[(i + 1) % r.len()])).sum() }
pub fn far(a: Pt, b: Pt) -> f64 { let v = less(a, b); ((v[0] * v[0] + v[1] * v[1]) as f64).sqrt() }
pub fn bounds(r: &[Pt]) -> [i64; 4] { let mut b = [i64::MAX, i64::MAX, i64::MIN, i64::MIN]; for p in r { b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]; } b }
/// Left, front, right and back of everything. Turned inside out when it is empty.
pub fn box_of(l: &[Ring]) -> [i64; 4] { l.iter().map(|r| bounds(r)).fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]) }
/// Whether the place lies inside.
pub fn has(l: &[Ring], x: f64, y: f64) -> bool {
    let mut c = false;
    for r in l {
        let Some(q) = r.last() else { continue };
        let (mut u, mut v) = (q[0] as f64, q[1] as f64);
        for p in r { let (a, b) = (p[0] as f64, p[1] as f64); if (b > y) != (v > y) && x < (u - a) * (y - b) / (v - b) + a { c = !c; } (u, v) = (a, b); }
    }
    c
}
/// Outer loops, the smallest first, each with the holes that belong to it.
pub fn islands(l: &[Ring]) -> Vec<Area> {
    let mut outer: Vec<(f64, &Ring, [i64; 4])> = l.iter().map(|r| (size(r), r, bounds(r))).filter(|r| r.0 > 0.0).collect();
    outer.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Area> = outer.iter().map(|r| vec![r.1.clone()]).collect();
    for h in l {
        let s = -size(h);
        if s <= 0.0 { continue; }
        let (x, y) = ((h[0][0] + h[1][0]) as f64 / 2.0, (h[0][1] + h[1][1]) as f64 / 2.0);
        if let Some(i) = outer.iter().position(|o| o.0 > s && x >= o.2[0] as f64 && x <= o.2[2] as f64 && y >= o.2[1] as f64 && y <= o.2[3] as f64 && has(std::slice::from_ref(o.1), x, y)) { out[i].push(h.clone()); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    pub fn rnd(seed: &mut u64) -> f64 { *seed ^= *seed << 13; *seed ^= *seed >> 7; *seed ^= *seed << 17; (*seed % 1_000_000) as f64 / 1e6 }
    fn mm(p: &[(f64, f64)]) -> Ring { p.iter().map(|p| [(p.0 * U).round() as i64, (p.1 * U).round() as i64]).collect() }
    fn round(x: f64, y: f64, r: f64, n: usize) -> Ring { (0..n).map(|i| { let a = i as f64 / n as f64 * std::f64::consts::TAU; [((x + a.cos() * r) * U).round() as i64, ((y + a.sin() * r) * U).round() as i64] }).collect() }
    /// How often a loop winds around a place, looked up by brute force.
    fn winds(l: &[Ring], x: f64, y: f64) -> i32 { let mut w = 0; for r in l { for i in 0..r.len() { let (a, b) = (r[i], r[(i + 1) % r.len()]); let (ay, by) = (a[1] as f64, b[1] as f64); if (ay > y) != (by > y) { let at = a[0] as f64 + (y - ay) / (by - ay) * (b[0] - a[0]) as f64; if at > x { w += if by > ay { 1 } else { -1 }; } } } } w }
    fn crosses(l: &[Ring]) -> bool {
        let e: Vec<(Pt, Pt)> = l.iter().flat_map(|r| (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()]))).collect();
        e.iter().enumerate().any(|(i, a)| e[i + 1..].iter().any(|b| { let s = |x: i64| x.signum(); s(side(a.0, a.1, b.0)) * s(side(a.0, a.1, b.1)) < 0 && s(side(b.0, b.1, a.0)) * s(side(b.0, b.1, a.1)) < 0 }))
    }

    /// A splinter that hangs on a corner, as rounding makes them, doesn't open the outline when it moves.
    #[test]
    fn splinters() {
        let plate = mm(&[(0.0, 0.0), (17.0, 0.0), (17.6, 0.4), (17.6, 60.0), (0.0, 60.0)]);
        let hung = vec![plate.clone(), vec![[176000, 4000], [175990, 3990], [176000, 4001]]];
        let twice = vec![vec![plate[0], plate[1], plate[2], plate[2], plate[3], plate[4], plate[0]]];
        let spike = vec![vec![plate[0], plate[1], plate[2], [180000, 4500], plate[2], plate[3], plate[4]]];
        for l in [clean(&hung), twice.clone(), clean(&twice), clean(&spike)] {
            assert!(l.iter().all(|r| (0..r.len()).all(|i| r[i] != r[(i + 1) % r.len()])) || l == twice, "{l:?}");
            for d in [0.2, 3.2, 6.2] { for tol in [20.0, 200.0] {
                let g = offset(&l, d * U, tol);
                assert_eq!(g.len(), 1, "{d}: {g:?}");
                assert!((total(&g) - total(&offset(&[plate.clone()], d * U, tol))).abs() < 0.01 * U * U);
                assert!(total(&sub(&l, &g)).abs() < 1.0);
            } }
        }
    }
    #[test]
    fn squares() {
        let (a, b) = (vec![mm(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)])], vec![mm(&[(5.0, 5.0), (15.0, 5.0), (15.0, 15.0), (5.0, 15.0)])]);
        let of = |l: Area| total(&l) / U / U;
        assert_eq!((of(and(&a, &b)), of(sub(&a, &b)), of(or(&[&a, &b]))), (25.0, 75.0, 175.0));
        assert_eq!((of(sub(&a, &[])), of(and(&a, &[])), of(sub(&[], &a))), (100.0, 0.0, 0.0));
        // side by side they share an edge, which goes away
        let c = vec![mm(&[(10.0, 0.0), (20.0, 0.0), (20.0, 10.0), (10.0, 10.0)])];
        assert_eq!(or(&[&a, &c]).iter().map(Vec::len).collect::<Vec<_>>(), [4]);
        // two that touch in one corner stay two
        let d = vec![mm(&[(10.0, 10.0), (20.0, 10.0), (20.0, 20.0), (10.0, 20.0)])];
        assert_eq!(or(&[&a, &d]).len(), 2);
        assert_eq!(of(offset(&a, 1.0 * U, 5.0)).round(), (100.0 + 40.0 + std::f64::consts::PI).round());
        assert_eq!(of(offset(&a, -1.0 * U, 5.0)), 64.0);
        assert!(offset(&a, -5.0 * U, 5.0).is_empty());
        // shrunk and grown back with its own corners it is what it was
        assert_eq!(of(back_to(&offset(&a, -1.0 * U, 50.0), 1.0 * U, &a)), 100.0);
        let ring = vec![round(0.0, 0.0, 10.0, 90), { let mut h = round(0.0, 0.0, 5.0, 60); h.reverse(); h }];
        assert_eq!((islands(&ring).len(), islands(&ring)[0].len()), (1, 2));
        assert!(has(&ring, 7.0 * U, 0.0) && !has(&ring, 0.0, 0.0) && !has(&ring, 11.0 * U, 0.0));
    }

    #[test]
    fn random_areas_against_brute_force() {
        let mut seed = 99u64;
        for round_no in 0..1500 {
            let s = &mut seed;
            // small grids make corners fall on edges and on each other all the time
            let span = [6.0, 40.0, 3000.0, 2e5][round_no % 4];
            let any = |s: &mut u64| -> Area { (0..1 + (rnd(s) * 3.0) as usize).map(|_| (0..3 + (rnd(s) * 9.0) as usize).map(|_| [(rnd(s) * span) as i64, (rnd(s) * span) as i64]).collect()).collect() };
            let (a, b, c) = (any(s), any(s), any(s));
            let (ca, cb, cc) = (clean(&a), clean(&b), clean(&c));
            let all = [(and(&ca, &cb), 0), (sub(&ca, &cb), 1), (or(&[&ca, &cb]), 2), (lack(&ca, &[&cb, &cc]), 3), (finish({ let mut e = vec![]; put_all(&mut e, &a, 1, 0); e }, 0.0, |p, _| p >= 1), 4)];
            for (l, op) in &all {
                // leaving out corners that hardly bend may cross loops by a step, so this looks at the one that keeps them all
                if *op == 4 { assert!(!crosses(l), "{round_no}: loops cross"); }
                for _ in 0..60 {
                    let (x, y) = (rnd(s) * span, rnd(s) * span);
                    // rounding moves an outline by up to a step or two, so places right beside one say nothing
                    let near = |l: &[Ring]| l.iter().any(|r| (0..r.len()).any(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); let (ex, ey, px, py) = ((b[0] - a[0]) as f64, (b[1] - a[1]) as f64, x - a[0] as f64, y - a[1] as f64); let t = ((px * ex + py * ey) / (ex * ex + ey * ey).max(1e-9)).clamp(0.0, 1.0); (px - ex * t).hypot(py - ey * t) < 3.2 }));
                    if near(&a) || near(&ca) || near(&cb) || near(&cc) { continue; }
                    let (p, q, r) = (winds(&ca, x, y) > 0, winds(&cb, x, y) > 0, winds(&cc, x, y) > 0);
                    let want = match op { 0 => p && q, 1 => p && !q, 2 => p || q, 3 => p && !(q && r), _ => winds(&a, x, y) > 0 };
                    assert_eq!(winds(l, x, y), want as i32, "{round_no} {op} at {x} {y}");
                }
            }
        }
    }

    #[test]
    fn moved_outlines_keep_their_distance() {
        let mut s = 5u64;
        for i in 0..300 {
            let n = 5 + (rnd(&mut s) * 60.0) as usize;
            let a = clean(&[(0..n).map(|i| { let (a, r) = (i as f64 / n as f64 * std::f64::consts::TAU, (4.0 + rnd(&mut s) * 8.0) * U); [(a.cos() * r) as i64, (a.sin() * r) as i64] }).collect()]);
            let d = (rnd(&mut s) * 4.0 - 2.0) * U;
            let o = offset(&a, d, 20.0);
            assert!(!crosses(&o), "{i}");
            let near = |x: f64, y: f64| a.iter().flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()]))).map(|(a, b)| { let (ex, ey, px, py) = ((b[0] - a[0]) as f64, (b[1] - a[1]) as f64, x - a[0] as f64, y - a[1] as f64); let t = ((px * ex + py * ey) / (ex * ex + ey * ey).max(1e-9)).clamp(0.0, 1.0); (px - ex * t).hypot(py - ey * t) }).fold(f64::INFINITY, f64::min);
            for _ in 0..200 {
                let (x, y) = ((rnd(&mut s) * 30.0 - 15.0) * U, (rnd(&mut s) * 30.0 - 15.0) * U);
                let signed = near(x, y) * if has(&a, x, y) { -1.0 } else { 1.0 };
                if (signed - d).abs() < 60.0 { continue; }
                assert_eq!(has(&o, x, y), signed < d, "{i}: {signed} {d}");
            }
        }
    }
}

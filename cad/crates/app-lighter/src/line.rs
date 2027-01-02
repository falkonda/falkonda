//! From a picture of what goes to outlines that a hand would have drawn: few straight sides, and corners with a round.

pub type Q = [f64; 2];
fn sub(a: Q, b: Q) -> Q { [a[0] - b[0], a[1] - b[1]] }
fn dot(a: Q, b: Q) -> f64 { a[0] * b[0] + a[1] * b[1] }
fn cross(a: Q, b: Q) -> f64 { a[0] * b[1] - a[1] * b[0] }
fn len(a: Q) -> f64 { a[0].hypot(a[1]) }
fn unit(a: Q) -> Q { let l = len(a); if l > 0.0 { [a[0] / l, a[1] / l] } else { [1.0, 0.0] } }
fn along(a: Q, d: Q, t: f64) -> Q { [a[0] + d[0] * t, a[1] + d[1] * t] }

/// A closed outline: its corners against the clock, each with the radius of its round. 0: sharp.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Loop { pub at: Vec<Q>, pub r: Vec<f64> }

/// Values at places in rows: `n` of them along each direction, `h` apart, the first one at `from`.
pub struct Sheet<'a> { pub n: [usize; 2], pub h: Q, pub from: Q, pub v: &'a [f64] }

impl Sheet<'_> {
    /// The lines around everything that is below a half, against the clock. The border of the sheet counts as above.
    pub fn outlines(&self) -> Vec<Vec<Q>> {
        let [nu, nv] = self.n;
        // a hair away from a half, so that no corner of a cell lies exactly on the line
        let at = |i: i64, j: i64| -> f64 { if i < 0 || j < 0 || i >= nu as i64 || j >= nv as i64 { 0.5 } else { let v = 0.5 - self.v[i as usize + nu * j as usize]; if v.abs() < 1e-9 { -1e-9 } else { v } } };
        let val = |i: i64, j: i64| if i < 0 || j < 0 || i >= nu as i64 || j >= nv as i64 { -0.5 } else { at(i, j) };
        // where the line crosses the side from a corner to the next one: named by the lower corner and the direction
        type Key = (i64, i64, u8);
        let place = |k: Key| -> Q { let (i, j) = (k.0, k.1); let (a, b) = (val(i, j), if k.2 == 0 { val(i + 1, j) } else { val(i, j + 1) }); let t = a / (a - b); [self.from[0] + self.h[0] * (i as f64 + if k.2 == 0 { t } else { 0.0 }), self.from[1] + self.h[1] * (j as f64 + if k.2 == 1 { t } else { 0.0 })] };
        let mut next: std::collections::BTreeMap<Key, Key> = Default::default();
        for j in -1..nv as i64 { for i in -1..nu as i64 {
            let c = [val(i, j), val(i + 1, j), val(i + 1, j + 1), val(i, j + 1)];
            let side: [Key; 4] = [(i, j, 0), (i + 1, j, 1), (i, j + 1, 0), (i, j, 1)];
            // the line comes in where, against the clock, inside turns to outside, and goes out where it turns back
            let (mut ins, mut outs) = (vec![], vec![]);
            for k in 0..4 { let (a, b) = (c[k] > 0.0, c[(k + 1) % 4] > 0.0); if a && !b { outs.push(k); } if !a && b { ins.push(k); } }
            match (&outs[..], &ins[..]) {
                ([a], [b]) => { next.insert(side[*a], side[*b]); }
                ([a, b], [p, q]) => {
                    // two opposite corners: together or apart, as the middle says
                    let joined = c.iter().sum::<f64>() > 0.0;
                    let after = |k: usize| [*p, *q].into_iter().min_by_key(|m| (m + 4 - k) % 4).unwrap_or(*p);
                    let before = |k: usize| [*p, *q].into_iter().min_by_key(|m| (k + 4 - m) % 4).unwrap_or(*p);
                    for k in [*a, *b] { next.insert(side[k], side[if joined { after(k) } else { before(k) }]); }
                }
                _ => {}
            }
        } }
        let mut out = vec![];
        while let Some((&start, _)) = next.iter().next() {
            let (mut k, mut l) = (start, vec![]);
            while let Some(n) = next.remove(&k) { l.push(place(k)); k = n; }
            if l.len() > 2 { if area(&l) < 0.0 && !hole(&l, self) { l.reverse(); } out.push(l); }
        }
        out
    }
    /// The value at any place, straight between the known ones.
    pub fn value(&self, p: Q) -> f64 {
        let g: Q = std::array::from_fn(|c| ((p[c] - self.from[c]) / self.h[c]).clamp(0.0, (self.n[c] - 1) as f64));
        let i = g.map(|v| v as usize);
        let (u, v) = (g[0] - i[0] as f64, g[1] - i[1] as f64);
        let at = |a: usize, b: usize| self.v[a.min(self.n[0] - 1) + self.n[0] * b.min(self.n[1] - 1)];
        (at(i[0], i[1]) * (1.0 - u) + at(i[0] + 1, i[1]) * u) * (1.0 - v) + (at(i[0], i[1] + 1) * (1.0 - u) + at(i[0] + 1, i[1] + 1) * u) * v
    }
}
/// Whether a line runs around material: then it goes with the clock, and what goes lies outside of it.
fn hole(l: &[Q], s: &Sheet) -> bool { let (a, b) = (l[0], l[1]); let d = unit(sub(b, a)); let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]; let e = s.h[0].min(s.h[1]) * 0.2; s.value([m[0] - d[1] * e, m[1] + d[0] * e]) < s.value([m[0] + d[1] * e, m[1] - d[0] * e]) }

pub fn area(l: &[Q]) -> f64 { (0..l.len()).map(|i| cross(l[i], l[(i + 1) % l.len()])).sum::<f64>() / 2.0 }

/// A straight side: a place on it, its direction, and which of the points it stands for.
#[derive(Clone, Copy, Debug)]
struct Side { o: Q, d: Q, from: usize, many: usize }
fn middle(many: usize) -> (usize, usize) { let e = if many > 5 { many / 5 } else { 0 }; (e, many.max(1) - e) }
fn fitted(p: &[Q], from: usize, many: usize) -> Side {
    let n = p.len();
    let at = |i: usize| p[(from + i) % n];
    // its ends may belong to the rounds beside it, so only the middle says where it lies
    let (lo, hi) = middle(many);
    let k = (hi - lo) as f64;
    let m = (lo..hi).map(at).fold([0.0; 2], |a, b| [a[0] + b[0] / k, a[1] + b[1] / k]);
    let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
    for i in lo..hi { let q = sub(at(i), m); a += q[0] * q[0]; b += q[0] * q[1]; c += q[1] * q[1]; }
    let w = 0.5 * (2.0 * b).atan2(a - c);
    let mut d = [w.cos(), w.sin()];
    if dot(d, sub(at(many.max(2) - 1), at(0))) < 0.0 { d = [-d[0], -d[1]]; }
    Side { o: m, d, from, many }
}
fn meet(a: &Side, b: &Side) -> Option<Q> { let k = cross(a.d, b.d); if k.abs() < 0.03 { return None; } Some(along(a.o, a.d, cross(sub(b.o, a.o), b.d) / k)) }

/// How far a place is from a corner with a round: `v` the corner, `a` the way in, `b` the way out.
fn off(p: Q, v: Q, a: Q, b: Q, r: f64) -> f64 {
    let turn = cross(a, b).atan2(dot(a, b));
    let t = r * (turn.abs() / 2.0).tan();
    let q = sub(p, v);
    let (x, y) = (-dot(q, a), dot(q, b));
    if r > 0.0 && x < t && y < t { let s = turn.signum(); let c = along(along(v, a, -t), [-a[1] * s, a[0] * s], r); return (len(sub(p, c)) - r).abs(); }
    if x >= y { cross(q, a).abs() } else { cross(q, b).abs() }
}

/// Fits the fewest straight sides whose line stays within `eps` of the points. Rounds have at least the radius `least`.
pub fn fit(p: &[Q], eps: f64, least: f64) -> Option<Loop> {
    let n = p.len();
    if n < 8 { return None; }
    // begins with many short sides
    let many = (n / 3).clamp(4, 160);
    let mut l: Vec<Side> = (0..many).map(|i| { let (a, b) = (i * n / many, (i + 1) * n / many); fitted(p, a, b - a) }).collect();
    // the points of a corner lie between the last one of a side and the first one of the next
    let gap = |a: &Side, b: &Side| -> (usize, usize) { let s = (a.from + a.many) % n; (s, (b.from + n - s) % n) };
    // the best round for a corner, and how far the points are from it
    let corner = |a: &Side, b: &Side| -> Option<(Q, f64, f64)> {
        let v = meet(a, b)?;
        if dot(a.d, b.d) < -0.995 { return None; }
        let (s, m) = gap(a, b);
        // with the points of both sides beside it: the round takes some of them
        let (ka, kb) = (a.many / 2, b.many / 2);
        let list: Vec<Q> = (0..m + ka + kb).map(|i| p[(s + n - ka + i) % n]).collect();
        let far = |r: f64| list.iter().map(|q| off(*q, v, a.d, b.d, r)).fold(0.0, f64::max);
        let turn = cross(a.d, b.d).atan2(dot(a.d, b.d)).abs();
        // as large as both sides allow
        let room = |s: &Side, w: f64| { let e = (0..s.many).map(|i| dot(sub(p[(s.from + i) % n], v), s.d) * w).fold(0.0, f64::max); e * 0.75 };
        let most = (room(a, -1.0).min(room(b, 1.0)) / (turn / 2.0).tan()).max(0.0);
        let mut best = (0.0, far(0.0));
        for i in 1..=24 { let r = most * i as f64 / 24.0; let f = far(r); if f < best.1 { best = (r, f); } }
        Some((v, best.0, best.1))
    };
    let flat = |s: &Side| { let (lo, hi) = middle(s.many); (lo..hi).map(|i| cross(sub(p[(s.from + i) % n], s.o), s.d).abs()).fold(0.0, f64::max) };
    while l.len() > 3 {
        let k = l.len();
        let mut best: Option<(f64, usize, Option<Side>)> = None;
        for i in 0..k {
            let (a, b, c, z) = (&l[(i + k - 1) % k], &l[i], &l[(i + 1) % k], &l[(i + 2) % k]);
            let mut offer = |cost: f64, s: Option<Side>| if cost <= eps && best.as_ref().is_none_or(|q| cost < q.0) { best = Some((cost, i, s)); };
            // this side and the next as one
            let one = { let (_, g) = gap(b, c); fitted(p, b.from, b.many + g + c.many) };
            if k > 3 { let f = flat(&one); if f <= eps && let (Some(x), Some(y)) = (corner(a, &one), corner(&one, z)) { offer(f.max(x.2).max(y.2) * 0.8, Some(one)); } }
            // without this side: the neighbours meet
            if k > 3 && let Some(x) = corner(a, c) { offer(x.2, None); }
        }
        let Some((_, i, s)) = best else { break };
        match s { Some(s) => { l[i] = s; let j = (i + 1) % k; l.remove(j); } None => { l.remove(i); } }
    }
    let k = l.len();
    if k < 3 { return None; }
    let c: Vec<(Q, f64, f64)> = (0..k).map(|i| corner(&l[(i + k - 1) % k], &l[i])).collect::<Option<_>>()?;
    let mut o = Loop { at: c.iter().map(|c| c.0).collect(), r: c.iter().map(|c| c.1.max(least)).collect() };
    if area(&o.at).abs() < 1e-9 || area(&o.at).signum() != area(p).signum() || o.crosses() { return None; }
    o.make_room();
    Some(o)
}

/// The same with corners that are points of the line itself. Needs more sides, but always finds some.
pub fn plain(p: &[Q], eps: f64, least: f64) -> Option<Loop> {
    let n = p.len();
    if n < 3 { return None; }
    // begins with the two that are furthest apart
    let a = (0..n).max_by(|i, j| len(sub(p[*i], p[0])).total_cmp(&len(sub(p[*j], p[0]))))?;
    let b = (0..n).max_by(|i, j| len(sub(p[*i], p[a])).total_cmp(&len(sub(p[*j], p[a]))))?;
    let mut keep = vec![a, b];
    let mut open = vec![(a, (b + n - a) % n), (b, (a + n - b) % n)];
    while let Some((s, m)) = open.pop() {
        let (u, v) = (p[s], p[(s + m) % n]);
        let d = unit(sub(v, u));
        let Some((k, f)) = (1..m).map(|k| (k, cross(sub(p[(s + k) % n], u), d).abs())).max_by(|a, b| a.1.total_cmp(&b.1)) else { continue };
        if f > eps { keep.push((s + k) % n); open.extend([(s, k), ((s + k) % n, m - k)]); }
    }
    keep.sort_unstable();
    keep.dedup();
    let o = Loop { r: vec![least; keep.len()], at: keep.into_iter().map(|i| p[i]).collect() };
    if o.at.len() < 3 || o.crosses() || area(&o.at).signum() != area(p).signum() { return None; }
    Some(o.tidied(eps * 2.0, least, |_| false))
}

impl Loop {
    fn turn(&self, i: usize) -> f64 { let n = self.at.len(); let (a, b) = (unit(sub(self.at[i], self.at[(i + n - 1) % n])), unit(sub(self.at[(i + 1) % n], self.at[i]))); cross(a, b).atan2(dot(a, b)) }
    /// How far the round at a corner reaches into both sides.
    fn reach(&self, i: usize) -> f64 { self.r[i] * (self.turn(i).abs() / 2.0).tan() }
    /// Where the round of a corner comes closest to it.
    fn apex(&self, i: usize) -> Q { let n = self.at.len(); let v = self.at[i]; let (a, b) = (unit(sub(v, self.at[(i + n - 1) % n])), unit(sub(self.at[(i + 1) % n], v))); along(v, unit(sub(b, a)), self.r[i] * self.sting(i)) }
    /// How much further a corner reaches for each mm its round is smaller.
    pub fn sting(&self, i: usize) -> f64 { 1.0 / (self.turn(i) / 2.0).cos().max(0.05) - 1.0 }
    pub fn crosses(&self) -> bool {
        let n = self.at.len();
        let side = |i: usize| (self.at[i], self.at[(i + 1) % n]);
        (0..n).any(|i| (i + 2..n).any(|j| { if i == 0 && j == n - 1 { return false; } let ((a, b), (c, d)) = (side(i), side(j)); let (r, s) = (sub(b, a), sub(d, c)); let k = cross(r, s); if k.abs() < 1e-12 { return false; } let (t, u) = (cross(sub(c, a), s) / k, cross(sub(c, a), r) / k); (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) }))
    }
    /// Makes rounds smaller until they fit beside each other.
    pub fn make_room(&mut self) {
        let n = self.at.len();
        for _ in 0..8 {
            let t: Vec<f64> = (0..n).map(|i| self.reach(i)).collect();
            let mut k = vec![1.0f64; n];
            for i in 0..n { let j = (i + 1) % n; let l = len(sub(self.at[j], self.at[i])) * 0.96; if t[i] + t[j] > l { let q = l / (t[i] + t[j]); k[i] = k[i].min(q); k[j] = k[j].min(q); } }
            if k.iter().all(|k| *k >= 1.0) { break; }
            for i in 0..n { self.r[i] *= k[i]; }
        }
    }
    /// Without sides too short for anybody to see: their neighbours meet instead. Every round is `least` again where there is room; a corner
    /// for which `sharp` says so stays sharp.
    pub fn tidied(mut self, short: f64, least: f64, sharp: impl Fn(Q) -> bool) -> Loop {
        while self.at.len() > 3 {
            let n = self.at.len();
            let Some((i, l)) = (0..n).map(|i| (i, len(sub(self.at[(i + 1) % n], self.at[i])))).min_by(|a, b| a.1.total_cmp(&b.1)).filter(|s| s.1 < short) else { break };
            let (o, a, b, z) = (self.at[(i + n - 1) % n], self.at[i], self.at[(i + 1) % n], self.at[(i + 2) % n]);
            let side = |p: Q, q: Q| Side { o: p, d: unit(sub(q, p)), from: 0, many: 0 };
            let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            let at = meet(&side(o, a), &side(b, z)).filter(|v| len(sub(*v, mid)) < 0.5 * l + short).unwrap_or(mid);
            let j = (i + 1) % n;
            let mut new = self.clone();
            new.at[i] = at;
            new.r[i] = self.r[i].max(self.r[j]);
            new.at.remove(j);
            new.r.remove(j);
            if new.crosses() || area(&new.at).signum() != area(&self.at).signum() { break; }
            self = new;
        }
        for i in 0..self.at.len() { if !sharp(self.at[i]) { self.r[i] = self.r[i].max(least); } }
        self.make_room();
        self
    }
    /// The outline as points, no further from the true one than `eps`.
    pub fn points(&self, eps: f64) -> Vec<Q> {
        let n = self.at.len();
        let mut out = vec![];
        for i in 0..n {
            let (v, r, w) = (self.at[i], self.r[i], self.turn(i));
            let a = unit(sub(v, self.at[(i + n - 1) % n]));
            let t = self.reach(i);
            if r <= 0.0 || w.abs() < 1e-4 { out.push(v); continue; }
            let s = w.signum();
            let begin = along(v, a, -t);
            let c = along(begin, [-a[1] * s, a[0] * s], r);
            let m = (w.abs() / (2.0 * (1.0 - (eps / r).min(0.5)).acos())).ceil().max(1.0) as usize;
            let q = sub(begin, c);
            for k in 0..=m { let b = w * k as f64 / m as f64; out.push([c[0] + q[0] * b.cos() - q[1] * b.sin(), c[1] + q[0] * b.sin() + q[1] * b.cos()]); }
        }
        out
    }
    /// Every side moved outwards by `d` at its two ends, inwards if it is less than nothing.
    pub fn moved(&self, d: impl Fn(usize) -> (f64, f64)) -> Option<Loop> {
        let n = self.at.len();
        let w = area(&self.at).signum();
        let ends: Vec<Q> = (0..n).map(|i| { let (a, b) = (self.at[i], self.at[(i + 1) % n]); let u = unit(sub(b, a)); along(b, [u[1] * w, -u[0] * w], d(i).1) }).collect();
        let side: Vec<Side> = (0..n).map(|i| { let (a, b) = (self.at[i], self.at[(i + 1) % n]); let u = unit(sub(b, a)); let (out, (p, q)) = ([u[1] * w, -u[0] * w], d(i)); let (a, b) = (along(a, out, p), along(b, out, q)); Side { o: a, d: unit(sub(b, a)), from: 0, many: 0 } }).collect();
        let at: Vec<Q> = (0..n).map(|i| {
            let k = (i + n - 1) % n;
            // sides that go on almost straight would meet anywhere: there the end that moved further counts
            let far = d(k).1.abs().max(d(i).0.abs());
            let (p, q) = (self.at[i], if d(k).1.abs() > d(i).0.abs() { ends[k] } else { side[i].o });
            meet(&side[k], &side[i]).filter(|m| len(sub(*m, p)) <= 3.0 * far + 1e-6).unwrap_or(q)
        }).collect();
        // a side that turned round has gone
        if (0..n).any(|i| dot(sub(at[(i + 1) % n], at[i]), sub(self.at[(i + 1) % n], self.at[i])) <= 0.0) { return None; }
        let mut l = Loop { at, r: self.r.clone() };
        if l.crosses() { return None; }
        l.make_room();
        Some(l)
    }
}
/// Whether a place is inside of a closed line.
pub fn inside(l: &[Q], p: Q) -> bool { let mut o = false; for i in 0..l.len() { let (a, b) = (l[i], l[(i + 1) % l.len()]); if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) { o = !o; } } o }
/// How far a place is from a closed line.
pub fn far(l: &[Q], p: Q) -> f64 { (0..l.len()).map(|i| { let (a, b) = (l[i], l[(i + 1) % l.len()]); let d = sub(b, a); let t = (dot(sub(p, a), d) / dot(d, d).max(1e-300)).clamp(0.0, 1.0); len(sub(p, along(a, d, t))) }).fold(f64::MAX, f64::min) }

/// An outline as it is drawn: some of its sides run around a pad. For each corner the radius of its round, 0 where it is sharp or goes on
/// smoothly; for each side the middle of its circle and whether it runs against the clock.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Drawn { pub at: Vec<Q>, pub r: Vec<f64>, pub arc: Vec<Option<(Q, f64, bool)>> }

impl Loop {
    /// Sides that leave the part go straight on until they are well outside, so that nothing is left standing at the rim. `deep` says how
    /// far inside of the part a place is, `near` what is too close to the rim to have a corner of its own, `out` how far to go on.
    pub fn leave(&self, deep: impl Fn(Q) -> f64, near: f64, out: f64) -> Option<Loop> {
        let n = self.at.len();
        let end = |i: usize| self.at[(i + 1) % n];
        let real: Vec<usize> = (0..n).filter(|i| (1..60).any(|k| { let (a, b) = (self.at[*i], end(*i)); deep(along(a, sub(b, a), k as f64 / 60.0)) > near })).collect();
        if real.is_empty() { return None; }
        let mut l = Loop::default();
        for (q, i) in real.iter().enumerate() {
            let k = real[(q + 1) % real.len()];
            let mut put = |p: Q, r: f64| { l.at.push(p); l.r.push(r); };
            let j = (i + 1) % n;
            // the next one begins where this one ends
            if k == j { put(self.at[j], self.r[j]); continue; }
            // straight on from the last place inside
            let on = |a: Q, b: Q| -> Option<Q> {
                let (d, w) = (unit(sub(b, a)), len(sub(b, a)));
                let last = (0..60).rev().map(|k| w * k as f64 / 60.0).find(|t| deep(along(a, d, *t)) > near)?;
                (0..400).map(|k| last + k as f64 * near.max(out) * 0.05).find(|t| deep(along(a, d, *t)) <= 0.0).map(|t| along(a, d, t + out))
            };
            match (on(self.at[*i], end(*i)), on(end(k), self.at[k])) {
                (Some(a), Some(b)) => {
                    // where they meet outside, one corner is enough
                    let (d, e) = (sub(a, self.at[*i]), sub(b, end(k)));
                    let s = cross(d, e);
                    let t = if s.abs() > 1e-9 { cross(sub(end(k), self.at[*i]), e) / s } else { -1.0 };
                    let u = if s.abs() > 1e-9 { cross(sub(end(k), self.at[*i]), d) / s } else { -1.0 };
                    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) { put(along(self.at[*i], d, t), 0.0); continue; }
                    put(a, 0.0);
                    let mut c = j;
                    while c != (k + 1) % n { if deep(self.at[c]) < -out * 0.5 && len(sub(self.at[c], a)) > out * 0.2 && len(sub(self.at[c], b)) > out * 0.2 { put(self.at[c], 0.0); } if c == k { break; } c = (c + 1) % n; }
                    put(b, 0.0);
                }
                _ => { let mut c = j; loop { put(self.at[c], self.r[c]); if c == k { break; } c = (c + 1) % n; } }
            }
        }
        if l.at.len() < 3 || l.crosses() || area(&l.at).signum() != area(&self.at).signum() { return Some(self.clone()); }
        l.make_room();
        Some(l)
    }
    /// A corner outside of the part has no round: at a pointed one the round would reach far inside and leave a step at the rim. Only where a
    /// whole bar stays between the round and the rim it is meant.
    pub fn sharp_outside(mut self, deep: impl Fn(Q) -> f64, near: f64) -> Loop {
        for i in 0..self.at.len() { if deep(self.at[i]) < 0.0 && deep(self.apex(i)) < near { self.r[i] = 0.0; } }
        self
    }
    /// Draws what runs around a pad as a circle around its middle. `least` is the round where a side meets a pad.
    pub fn around(&self, pads: &[(Q, f64)], tol: f64, least: f64) -> Drawn {
        let mut d = Drawn { at: self.at.clone(), r: self.r.clone(), arc: vec![None; self.at.len()] };
        for (c, r) in pads { if let Some(q) = d.pad(*c, *r, tol.max(0.12 * r), least) { d = q; } }
        d
    }
}
impl Drawn {
    fn turn(&self, i: usize) -> f64 { let n = self.at.len(); let (a, b) = (unit(sub(self.at[i], self.at[(i + n - 1) % n])), unit(sub(self.at[(i + 1) % n], self.at[i]))); cross(a, b).atan2(dot(a, b)) }
    fn pad(&self, c: Q, r: f64, tol: f64, least: f64) -> Option<Drawn> {
        let n = self.at.len();
        // how far from the middle a corner with its round is, if it turns around it
        let apex = |i: usize| -> Option<f64> {
            // what has no round lies outside of the part
            if self.r[i] == 0.0 || self.arc[i].is_some() || self.arc[(i + n - 1) % n].is_some() { return None; }
            let (v, w) = (self.at[i], self.turn(i));
            let a = unit(sub(v, self.at[(i + n - 1) % n]));
            let b = unit(sub(self.at[(i + 1) % n], v));
            if cross(a, sub(c, v)) * w <= 0.0 || cross(b, sub(c, v)) * w <= 0.0 || w.abs() < 0.05 || dot(sub(b, a), sub(c, v)) <= 0.0 { return None; }
            let m = unit(sub(b, a));
            let q = len(sub(along(v, m, self.r[i] * (1.0 / (w / 2.0).cos() - 1.0)), c));
            (q > r - tol && q < r + tol).then_some(q)
        };
        let is: Vec<Option<f64>> = (0..n).map(apex).collect();
        // the longest run of them
        let first = (0..n).find(|i| is[*i].is_none())?;
        let (mut best, mut run): (Vec<usize>, Vec<usize>) = (vec![], vec![]);
        for k in 0..=n { let i = (first + k) % n; if is[i].is_some() && k < n { run.push(i); } else { if run.len() > best.len() { best = std::mem::take(&mut run); } run.clear(); } }
        let (mut a, mut b) = (*best.first()?, *best.last()?);
        if n - best.len() < 2 { return None; }
        let mut l: Vec<f64> = best.iter().filter_map(|i| is[*i]).collect();
        l.sort_by(f64::total_cmp);
        let size = ((l[l.len() / 2] * 2.0).round() / 2.0).max(r);
        let left = self.turn(a) > 0.0;
        // a corner of the neck, which turns the other way, goes where it lies at the circle itself: the side before it meets the circle
        let (mut rest, around) = (n - best.len(), self.turn(a));
        for _ in 0..2 {
            let (p, q) = ((a + n - 1) % n, (b + 1) % n);
            let neck = |i: usize| self.r[i] > 0.0 && self.turn(i) * around < 0.0 && len(sub(self.at[i], c)) < size * 1.15;
            if rest > 3 && neck(p) && self.arc[p].is_none() && self.arc[(p + n - 1) % n].is_none() { a = p; rest -= 1; }
            if rest > 3 && neck(q) && self.arc[b].is_none() && self.arc[q].is_none() { b = q; rest -= 1; }
        }
        let (u, w) = (self.at[(a + n - 1) % n], self.at[(b + 1) % n]);
        // where a side from outside comes to the circle, and whether it only touches it
        let meets = |u: Q, v: Q, left: bool| -> Option<(Q, bool)> {
            let e = unit(sub(v, u));
            let to = sub(c, u);
            let far = len(to);
            if far < size * 1.02 { return None; }
            let h = cross(e, to).abs();
            if h < 0.85 * size { let t = dot(e, to) - (size * size - h * h).sqrt(); return (t > 0.0).then_some((along(u, e, t), false)); }
            let (k, g) = ((far * far - size * size).sqrt(), (size / far).asin() * if left { -1.0 } else { 1.0 });
            let q = unit(to);
            Some((along(u, [q[0] * g.cos() - q[1] * g.sin(), q[0] * g.sin() + q[1] * g.cos()], k), true))
        };
        let (p, smooth_p) = meets(u, self.at[a], left)?;
        let (q, smooth_q) = meets(w, self.at[b], !left)?;
        let (x, y) = (sub(p, c), sub(q, c));
        let mut angle = cross(x, y).atan2(dot(x, y));
        if left && angle < 0.0 { angle += std::f64::consts::TAU; } else if !left && angle > 0.0 { angle -= std::f64::consts::TAU; }
        if angle.abs() < 0.7 || angle.abs() > 6.1 { return None; }
        let mut d = Drawn::default();
        let mut k = (b + 1) % n;
        while k != a { d.at.push(self.at[k]); d.r.push(self.r[k]); d.arc.push(self.arc[k]); k = (k + 1) % n; }
        d.at.extend([p, q]);
        d.r.extend([if smooth_p { 0.0 } else { least }, if smooth_q { 0.0 } else { least }]);
        d.arc.extend([Some((c, size, left)), None]);
        Some(d)
    }
}

/// The same outlines, but exactly alike on both sides of the line where the coordinate `c` is `at`. Corners closer to it than `snap` lie on it.
pub fn mirrored(l: &[Loop], c: usize, at: f64, snap: f64) -> Vec<Loop> {
    let over = |q: Q| { let mut q = q; q[c] = 2.0 * at - q[c]; q };
    let mut out = vec![];
    for o in l {
        let (lo, hi) = o.at.iter().fold((f64::MAX, f64::MIN), |r, q| (r.0.min(q[c] - at), r.1.max(q[c] - at)));
        // on which side most of it lies
        let above = { let p = o.points(0.2); let n = p.len(); let up = |q: Q| (q[c] - at).max(0.0); let e = 1 - c; ((0..n).map(|i| { let (a, b) = (p[i], p[(i + 1) % n]); (up(a) + up(b)) / 2.0 * (b[e] - a[e]) }).sum::<f64>() / area(&o.at)).abs() };
        if above > 0.9 && hi > snap { let mut m = Loop { at: o.at.iter().map(|q| over(*q)).collect(), r: o.r.clone() }; m.at.reverse(); m.r.reverse(); out.extend([o.clone(), m]); continue; }
        if above < 0.1 && lo < -snap { continue; }
        out.push(o.halved(c, at, snap).unwrap_or_else(|| o.clone()));
    }
    out
}
impl Loop {
    fn halved(&self, c: usize, at: f64, snap: f64) -> Option<Loop> {
        let n = self.at.len();
        let q: Vec<Q> = self.at.iter().map(|q| if (q[c] - at).abs() < snap { let mut q = *q; q[c] = at; q } else { *q }).collect();
        let up = |i: usize| q[i % n][c] > at;
        let first: Vec<usize> = (0..n).filter(|i| up(*i) && !up(*i + n - 1)).collect();
        let [s] = first[..] else { return None };
        let mut l = Loop::default();
        let on = |k: usize| q[k % n][c] == at;
        if on(s + n - 1) { l.at.push(q[(s + n - 1) % n]); l.r.push(self.r[(s + n - 1) % n]); }
        let mut k = s;
        while up(k) && k < s + n { l.at.push(q[k % n]); l.r.push(self.r[k % n]); k += 1; }
        if on(k) && k % n != (s + n - 1) % n { l.at.push(q[k % n]); l.r.push(self.r[k % n]); }
        let half = l.clone();
        for (p, r) in half.at.iter().zip(&half.r).rev() { if p[c] != at { let mut p = *p; p[c] = 2.0 * at - p[c]; l.at.push(p); l.r.push(*r); } }
        if l.at.len() < 3 || l.crosses() || (area(&l.at) / area(&self.at) - 1.0).abs() > 0.08 { return None; }
        l.make_room();
        Some(l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Sides that go on almost straight are bent without a fold where they meet.
    #[test]
    fn a_bent_side_has_no_fold() {
        let l = Loop { at: vec![[0.0, 0.0], [20.0, 0.0], [40.0, 0.4], [40.0, 20.0], [0.0, 20.0]], r: vec![0.0; 5] };
        for (p, q) in [(0.0, -1.0), (-1.0, 0.0), (-1.0, -1.0)] {
            let m = l.moved(|i| match i { 0 => (p, q), 1 => (q * 0.3, 0.0), _ => (0.0, 0.0) }).unwrap();
            assert!(m.at[0][0] < 5.0 && (m.at[1][0] - 20.0).abs() < 1.5 && m.at[1][1] > -q - 0.1 && m.at[2][0] > 35.0, "{m:?}");
        }
    }
    /// A cut that runs out of the part at a flat angle leaves no step at the rim.
    #[test]
    fn no_step_where_a_cut_runs_out() {
        // the part ends at y = 40
        let deep = |q: Q| 40.0 - q[1];
        let l = Loop { at: vec![[-12.8, 42.0], [13.4, 38.0], [54.5, 18.0], [73.3, 3.1], [73.3, 44.3]], r: vec![2.1, 16.4, 3.0, 3.0, 4.5] }.sharp_outside(deep, 2.7);
        assert_eq!(l.r, [0.0, 16.4, 3.0, 3.0, 0.0]);
        // an opening whose corner only would reach over the rim keeps its round and the bar beside it
        let l = Loop { at: vec![[0.0, 41.0], [-10.0, 10.0], [10.0, 10.0]], r: vec![3.0; 3] }.sharp_outside(deep, 2.7);
        assert_eq!(l.r, [3.0; 3]);
    }
    /// An eye at the end of a thin arm is a circle, also where the corners of the neck lie at the circle itself.
    #[test]
    fn an_eye_on_a_thin_arm_is_round() {
        let l = Loop { at: vec![[43.5, 33.5], [-33.5, 33.7], [-28.8, 22.4], [0.6, 17.6], [18.2, 16.1], [18.6, 18.2], [21.8, 21.4], [27.6, 21.5], [31.0, 18.2], [32.1, 14.7], [30.9, 11.2], [26.5, 8.0], [21.8, 9.0], [18.5, 12.3], [18.2, 14.4], [-26.5, 14.3], [-31.9, 12.3], [-31.9, -30.0], [43.5, -33.5]], r: vec![2.0; 19] };
        let d = l.around(&[([25.0, 15.0], 7.0)], 1.0, 2.0);
        assert_eq!(d.arc.iter().flatten().count(), 1, "{d:?}");
        assert_eq!(d.at.len(), 10, "{d:?}");
        assert!(d.at.iter().all(|p| len(sub(*p, [25.0, 15.0])) > 6.9));
        // a corner that turns the same way lies outside of the part, and stays
        let l = Loop { at: vec![[35.1, 13.7], [56.2, 8.3], [60.7, 3.6], [62.7, 32.7], [3.5, 32.5]], r: vec![60.0, 7.5, 0.0, 0.0, 0.0] };
        let d = l.around(&[([50.0, 0.0], 10.0)], 1.8, 2.5);
        assert!(d.at.iter().all(|p| p[1] > 6.5 || p[0] > 57.0), "{d:?}");
    }
    /// A star with many arms always gets an outline that lies close to it.
    #[test]
    fn many_arms_have_an_outline_too() {
        let p: Vec<Q> = (0..720).map(|i| { let a = i as f64 * std::f64::consts::TAU / 720.0; let r = 30.0 + 12.0 * (9.0 * a).sin(); [r * a.cos(), r * a.sin()] }).collect();
        let l = plain(&p, 1.0, 1.0).unwrap();
        assert!(l.at.len() < 80 && (area(&l.at) / area(&p) - 1.0).abs() < 0.05, "{} {}", l.at.len(), area(&l.at) / area(&p));
        assert!(l.at.iter().all(|q| far(&p, *q) < 2.5) && !l.crosses());
    }
    /// A triangle with rounds, seen as a picture, is a triangle with rounds again.
    #[test]
    fn a_triangle_comes_back() {
        let want = Loop { at: vec![[10.0, 8.0], [70.0, 12.0], [30.0, 50.0]], r: vec![5.0, 4.0, 6.0] };
        let p = want.points(0.001);
        let n = [90usize, 60];
        let v: Vec<f64> = (0..n[0] * n[1]).map(|i| { let q = [(i % n[0]) as f64, (i / n[0]) as f64]; 0.5 + 0.2 * far(&p, q) * if inside(&p, q) { -1.0 } else { 1.0 } }).collect();
        let l = Sheet { n, h: [1.0; 2], from: [0.0; 2], v: &v }.outlines();
        assert_eq!(l.len(), 1);
        assert!((area(&l[0]) / area(&p) - 1.0).abs() < 0.01, "{} {}", area(&l[0]), area(&p));
        let f = fit(&l[0], 0.5, 1.0).unwrap();
        println!("{f:?}");
        assert_eq!(f.at.len(), 3);
        for q in f.points(0.01) { assert!(far(&p, q) < 0.6); }
    }
    #[test]
    fn a_circle_becomes_a_few_sides_with_large_rounds() {
        let p: Vec<Q> = (0..200).map(|i| { let a = i as f64 / 200.0 * std::f64::consts::TAU; [20.0 * a.cos(), 20.0 * a.sin()] }).collect();
        let f = fit(&p, 0.6, 1.0).unwrap();
        println!("{f:?}");
        assert!(f.at.len() <= 6);
        let q = f.points(0.01);
        for p in &p { assert!(far(&q, *p) < 0.9); }
    }
    #[test]
    fn a_ring_has_two_lines() {
        let n = [40usize, 40];
        let v: Vec<f64> = (0..1600).map(|i| { let r = ((i % 40) as f64 - 19.5).hypot((i / 40) as f64 - 19.5); if (6.0..14.0).contains(&r) { 0.0 } else { 1.0 } }).collect();
        let mut a: Vec<f64> = Sheet { n, h: [1.0; 2], from: [0.0; 2], v: &v }.outlines().iter().map(|l| area(l)).collect();
        a.sort_by(f64::total_cmp);
        assert!(a.len() == 2 && a[0] < 0.0 && a[1] > 0.0, "{a:?}");
    }
}

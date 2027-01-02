//! From flat pieces to what one cuts and sews: smooth outlines, an allowance along the seams, marks that meet, names and the thread.
use crate::cut::Rim;
use crate::lay::Laid;
use crate::skin::{Skin, key};
use app_nest::{Ring, Way};
use app_paper::arcs;
use i_overlay::core::fill_rule::FillRule;
use i_overlay::float::simplify::SimplifyShape;
use kern_math::Vec2;
use std::collections::{HashMap, HashSet};

/// No drawn line is further off than this, mm.
pub const TOL: f64 = 0.01;
/// What goes on around a piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sewing { /** So much is added along seams, and along borders that nothing is sewn to. */ pub allow: f64, pub hem: f64, /** From one mark to the next along a seam. 0: none. */ pub marks: f64 }

/// One side of a seam.
#[derive(Clone, Debug)]
pub struct Side { /** The seam it belongs to, by its place in [`Sewn::seams`]. */ pub seam: usize, /** The line itself, from its first end to its last, for both sides the same way. */ pub at: Vec<Vec2>, pub long: f64 }
#[derive(Clone, Debug)]
pub struct Seam { pub name: String, /** Where it lies in the skin. */ pub sides: Vec<(u32, u32)>, /** The pieces it joins; twice the same one for a dart. */ pub of: [usize; 2], /** Each side of it in the flat. */ pub long: [f64; 2], /** On the shape. */ pub skin: f64 }
/// A word on a piece.
#[derive(Clone, Debug, PartialEq)]
pub struct Word { pub text: String, /** The middle of it. */ pub at: Vec2, pub h: f64, pub turn: f64 }
/// A piece as it is cut out.
#[derive(Clone, Debug)]
pub struct Cloth {
    /// Which of the laid pieces it is.
    pub of: usize,
    pub name: String,
    /// Where it is cut, and its openings.
    pub cut: Ring, pub holes: Vec<Ring>,
    /// Where it is sewn or folded over, if something was added there: outline and openings.
    pub sewn: Vec<Ring>,
    pub sides: Vec<Side>,
    pub marks: Vec<[Vec2; 2]>,
    pub words: Vec<Word>,
    /// The thread runs along this.
    pub thread: [Vec2; 2],
}
#[derive(Clone, Debug, Default)]
pub struct Sewn { pub cloths: Vec<Cloth>, pub seams: Vec<Seam> }
impl Sewn {
    /// The largest difference between the two sides of a seam, mm.
    pub fn uneven(&self) -> f64 { self.seams.iter().map(|s| (s.long[0] - s.long[1]).abs()).fold(0.0, f64::max) }
    pub fn seam_long(&self) -> f64 { self.seams.iter().map(|s| s.skin).sum() }
}
/// A, B, … Z, AA, AB, …; without the letters that look like numbers.
pub fn letter(mut i: usize) -> String {
    const L: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    let mut s = vec![];
    loop { s.push(L[i % L.len()]); if i < L.len() { break; } i = i / L.len() - 1; }
    s.reverse();
    String::from_utf8_lossy(&s).into_owned()
}

/// A smooth closed line through places, straight where nothing bends. `sharp` marks the corners.
struct Smooth { at: Vec<Vec2>, /** The direction in which it leaves every place, and in which it gets there, each as long as the piece. */ to: Vec<[Vec2; 2]> }
impl Smooth {
    fn new(at: Vec<Vec2>, sharp: &[bool]) -> Self {
        let n = at.len();
        let slope = |i: usize| -> Vec2 {
            // the direction of the circle through three places
            let (a, b, c) = (at[(i + n - 1) % n], at[i], at[(i + 1) % n]);
            let (u, v) = (b - a, c - b);
            let (p, q) = (u.norm().max(1e-12), v.norm().max(1e-12));
            (u * (q / p) + v * (p / q)) * (1.0 / (p + q))
        };
        let to = (0..n).map(|i| {
            let j = (i + 1) % n;
            let d = at[j] - at[i];
            let l = d.norm();
            // beside a corner the other end says how it is bent
            let (a, b) = match (sharp[i], sharp[j]) {
                (true, true) => (d, d),
                (true, false) => { let b = slope(j) * l; (mirrored(b, d), b) }
                (false, true) => { let a = slope(i) * l; (a, mirrored(a, d)) }
                (false, false) => (slope(i) * l, slope(j) * l),
            };
            [a, b]
        }).collect();
        Self { at, to }
    }
    fn on(&self, i: usize, t: f64) -> Vec2 {
        let (p, q, [a, b]) = (self.at[i], self.at[(i + 1) % self.at.len()], self.to[i]);
        let (t2, t3) = (t * t, t * t * t);
        p * (2.0 * t3 - 3.0 * t2 + 1.0) + a * (t3 - 2.0 * t2 + t) + q * (3.0 * t2 - 2.0 * t3) + b * (t3 - t2)
    }
    /// Places from `i` on, without its end, close enough together.
    fn run(&self, i: usize, out: &mut Vec<Vec2>) {
        let d = self.at[(i + 1) % self.at.len()] - self.at[i];
        let off = (self.to[i][0] - d).norm().max((self.to[i][1] - d).norm());
        // the middle lies no further off than an eighth of both
        let n = (off / 4.0 / TOL * 2.0).sqrt().ceil().clamp(1.0, 64.0) as usize;
        for k in 0..n { out.push(self.on(i, k as f64 / n as f64)); }
    }
}
fn mirrored(v: Vec2, d: Vec2) -> Vec2 { let Some(u) = d.normalized() else { return v }; let (x, y) = (v.dot(u), u.cross(v)); u * x - u.perp() * y }
fn long(l: &[Vec2]) -> f64 { l.windows(2).map(|w| w[0].dist(w[1])).sum() }

/// The line around, moved out by `d` of each of its pieces. Empty if nothing is left of it.
fn grown(at: &[Vec2], d: &[f64]) -> Vec<Vec<Vec2>> {
    let n = at.len();
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(n + 16);
    let way = |i: usize| (at[(i + 1) % n] - at[i]).normalized();
    let ways: Vec<Vec2> = { let mut last = (0..n).rev().find_map(way).unwrap_or(Vec2::new(1.0, 0.0)); (0..n).map(|i| { last = way(i).unwrap_or(last); last }).collect() };
    for i in 0..n {
        let k = (i + n - 1) % n;
        let (u, v, a, b) = (ways[k], ways[i], d[k], d[i]);
        // what lies on the right is outside
        let (p, q) = (at[i] - u.perp() * a, at[i] - v.perp() * b);
        let s = u.cross(v);
        let most = 2.6 * a.max(b);
        let mut put = |p: Vec2| out.push([p.x, p.y]);
        if s.abs() < 1e-3 { put(p); if (a - b).abs() > 1e-9 { put(q); } continue; }
        // where both moved lines meet
        let m = p + u * ((q - p).cross(v) / s);
        if s < 0.0 || u.dot(v) < -0.9999 { put(p); put(at[i]); put(q); }
        else if m.dist(at[i]) <= most { put(m); }
        else {
            // a very sharp tip is cut off square
            let w = (u - v).normalized().unwrap_or(u);
            let cut = |x: Vec2, d: Vec2| { let k = (most - (x - at[i]).dot(w)) / d.dot(w); x + d * k.max(0.0) };
            put(cut(p, u)); put(cut(q, -v));
        }
    }
    let shapes = vec![out].simplify_shape(FillRule::Positive);
    let mut l: Vec<Vec<Vec2>> = shapes.into_iter().flatten().map(|l| l.into_iter().map(|p| Vec2::new(p[0], p[1])).collect::<Vec<_>>()).filter(|l| area(l) > 1e-6).collect();
    l.sort_by(|a, b| area(b).total_cmp(&area(a)));
    l
}
fn area(l: &[Vec2]) -> f64 { 0.5 * (0..l.len()).map(|i| l[i].cross(l[(i + 1) % l.len()])).sum::<f64>() }
/// Lines and arcs in place of many short lines, corners kept.
pub fn ring(l: &[Vec2]) -> Ring {
    let n = l.len();
    if n < 3 { return Ring::corners(l); }
    // it begins at its sharpest corner, for there no arc goes on
    let bend = |i: usize| { let (a, b, c) = (l[(i + n - 1) % n], l[i], l[(i + 1) % n]); (b - a).cross(c - b).abs().atan2((b - a).dot(c - b)) };
    let s = (0..n).max_by(|a, b| bend(*a).total_cmp(&bend(*b))).unwrap_or(0);
    let corners: Vec<usize> = (0..n).map(|k| (s + k) % n).filter(|i| *i == s || bend(*i) > 0.3).collect();
    let mut out = vec![];
    for (k, c) in corners.iter().enumerate() {
        let to = corners.get(k + 1).copied().unwrap_or(s);
        let mut run = vec![l[*c]];
        let mut i = *c;
        loop { i = (i + 1) % n; run.push(l[i]); if i == to { break; } }
        let a = arcs(&run, TOL);
        out.extend(&a[..a.len() - 1]);
    }
    Ring(out)
}
pub fn way(l: &[Vec2]) -> Way { Way(arcs(l, TOL)) }

/// How a side of the border goes on into a seam: its seam, the place in it, and whether it runs against it.
type Place = (usize, usize, bool);

/// Everything one needs to cut and sew. Pieces that do not lie flat are left out.
pub fn sew(s: &Skin, laid: &[Laid], how: &Sewing) -> Sewn {
    // which pieces meet at each side of the skin
    let mut at: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, p) in laid.iter().enumerate() { for r in p.piece.rims.iter().flatten().filter(|r| r.seam) { at.entry(r.side).or_default().push(i); } }
    let pair = |r: &Rim| { let l = &at[&r.side]; (l[0].min(l[l.len() - 1]), l[0].max(l[l.len() - 1])) };
    // corners of the flat outlines
    let sharp: Vec<Vec<Vec<bool>>> = laid.iter().map(|p| p.piece.rims.iter().map(|r| {
        let n = r.len();
        (0..n).map(|i| {
            let (b, c) = (&r[(i + n - 1) % n], &r[i]);
            if b.side == c.side || b.seam != c.seam || (b.seam && pair(b) != pair(c)) { return true; }
            if !p.lies() { return false; }
            let (x, y, z) = (p.at[b.a as usize], p.at[c.a as usize], p.at[c.b as usize]);
            (y - x).cross(z - y).abs().atan2((y - x).dot(z - y)) > 0.4
        }).collect()
    }).collect()).collect();
    // a seam ends where one of its sides has a corner, or where more than two pieces meet
    let mut ends: HashSet<u32> = HashSet::new();
    for (p, l) in laid.iter().zip(&sharp) { for (r, k) in p.piece.rims.iter().zip(l) { for (r, k) in r.iter().zip(k) { if *k { ends.insert(p.piece.of[r.a as usize]); } } } }
    let mut next: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
    for e in at.keys() { next.entry(e.0).or_default().push(*e); next.entry(e.1).or_default().push(*e); }
    for (v, l) in &next { if l.len() != 2 { ends.insert(*v); } }
    let mut out = Sewn::default();
    let mut place: HashMap<(u32, u32), Place> = HashMap::new();
    let follow = |e: (u32, u32), from: u32, place: &HashMap<(u32, u32), Place>| -> Vec<((u32, u32), bool)> {
        let (mut l, mut e, mut v) = (vec![(e, e.0 != from)], e, if e.0 == from { e.1 } else { e.0 });
        while !ends.contains(&v) { let Some(f) = next[&v].iter().find(|f| **f != e) else { break }; if *f == l[0].0 || place.contains_key(f) { break; } e = *f; l.push((e, e.0 != v)); v = if e.0 == v { e.1 } else { e.0 }; }
        l
    };
    // in the order in which one comes past them, piece after piece
    for p in laid { for r in &p.piece.rims { for q in r.iter().filter(|q| q.seam) {
        if place.contains_key(&q.side) { continue; }
        // back to where it begins
        let (a, b) = (p.piece.of[q.a as usize], p.piece.of[q.b as usize]);
        let back = follow(q.side, b, &place);
        let (e, turned) = back[back.len() - 1];
        let round = back.len() > 1 && { let v = if turned { e.0 } else { e.1 }; v == b };
        let first = if round { (q.side, a) } else { (e, if turned { e.0 } else { e.1 }) };
        let l = follow(first.0, first.1, &place);
        let no = out.seams.len();
        for (k, (e, t)) in l.iter().enumerate() { place.insert(*e, (no, k, *t)); }
        let of = pair(q);
        out.seams.push(Seam { name: letter(no), skin: l.iter().map(|(e, _)| s.at[e.0 as usize].dist(s.at[e.1 as usize])).sum(), sides: l.iter().map(|e| e.0).collect(), of: [of.0, of.1], long: [0.0; 2] });
    } } }
    // the same places along both sides of each seam, as a side and a part of it
    let spots: Vec<Vec<(usize, f64, bool)>> = out.seams.iter().map(|q| {
        if how.marks <= 0.0 || q.skin < 12.0 { return vec![]; }
        let n = (q.skin / how.marks).round().max(1.0) as usize;
        let mut l = vec![];
        let mut put = |d: f64, twin: bool| { let (mut d, mut i) = (d, 0); while i + 1 < q.sides.len() { let w = s.at[q.sides[i].0 as usize].dist(s.at[q.sides[i].1 as usize]); if d <= w { break; } d -= w; i += 1; } let w = s.at[q.sides[i].0 as usize].dist(s.at[q.sides[i].1 as usize]); l.push((i, (d / w).clamp(0.0, 1.0), twin)); };
        // never the same from both ends, so that nobody sews it on upside down: one mark stands off the middle, of several the first is a double one
        if n == 1 { put(0.4 * q.skin, false); } else { for k in 0..n { let d = q.skin * (k as f64 + 0.5) / n as f64; put(d, false); if k == 0 { put(d + 3.0f64.min(0.1 * q.skin), true); } } }
        l
    }).collect();
    let mut told: Vec<usize> = vec![0; out.seams.len()];
    for (i, p) in laid.iter().enumerate().filter(|p| p.1.lies()) {
        let mut c = Cloth { of: i, name: (out.cloths.len() + 1).to_string(), cut: Ring(vec![]), holes: vec![], sewn: vec![], sides: vec![], marks: vec![], words: vec![], thread: [Vec2::ZERO; 2] };
        let adds = how.allow > 0.0 || how.hem > 0.0;
        for (k, (r, sharp)) in p.piece.rims.iter().zip(&sharp[i]).enumerate() {
            let sharp: Vec<bool> = r.iter().zip(sharp).map(|(r, s)| *s || ends.contains(&p.piece.of[r.a as usize])).collect();
            // an opening runs the other way around
            let line = Smooth::new(r.iter().map(|r| p.at[r.a as usize]).collect(), &sharp);
            let (mut all, mut by) = (vec![], vec![]);
            for (j, q) in r.iter().enumerate() { line.run(j, &mut all); by.resize(all.len(), if q.seam { how.allow } else { how.hem }); }
            if k == 0 {
                let l = if adds { grown(&all, &by).into_iter().next().unwrap_or_else(|| all.clone()) } else { all.clone() };
                c.cut = ring(&l);
            } else if adds {
                // what is added there makes the opening smaller, or closes it
                let (l, mut b): (Vec<Vec2>, Vec<f64>) = (all.iter().rev().copied().collect(), by.iter().rev().map(|d| -d).collect());
                b.rotate_left(1);
                c.holes.extend(grown(&l, &b).iter().map(|l| ring(l)));
            } else { c.holes.push(ring(&all)); }
            if adds { c.sewn.push(ring(&all)); }
            // the sides of its seams
            let n = r.len();
            let mut j0 = 0;
            while j0 < n && !(r[j0].seam && { let b = &r[(j0 + n - 1) % n]; !b.seam || sharp[j0] || place[&b.side].0 != place[&r[j0].side].0 }) { j0 += 1; }
            let j0 = if j0 == n { 0 } else { j0 };
            let mut j = 0;
            while j < n {
                let q = &r[(j0 + j) % n];
                if !q.seam { j += 1; continue; }
                let (no, first, _) = place[&q.side];
                let mut pts = vec![];
                let mut last = first;
                let mut m = j;
                let mut up = None;
                while m < n {
                    let q = &r[(j0 + m) % n];
                    if !q.seam || place[&q.side].0 != no || (m > j && sharp[(j0 + m) % n]) { break; }
                    let here = place[&q.side].1;
                    if m > j { up = up.or(Some(here > last)); }
                    last = here;
                    line.run((j0 + m) % n, &mut pts);
                    // its marks
                    for (e, t, twin) in spots[no].iter().filter(|x| x.0 == here) {
                        let side = out.seams[no].sides[*e];
                        let turned = place[&side].2;
                        // `t` runs along the seam; here the side may run the other way
                        let from = if turned { side.1 } else { side.0 };
                        let t = if p.piece.of[q.a as usize] == from { *t } else { 1.0 - t };
                        let jj = (j0 + m) % n;
                        let at = line.on(jj, t);
                        let along = (line.on(jj, (t + 0.01).min(1.0)) - line.on(jj, (t - 0.01).max(0.0))).normalized().unwrap_or(Vec2::new(1.0, 0.0));
                        let out_ = -along.perp();
                        let _ = twin;
                        c.marks.push(if how.allow > 0.0 { [at, at + out_ * how.allow] } else { [at, at - out_ * 4.0] });
                    }
                    m += 1;
                }
                pts.push(line.at[(j0 + m) % n]);
                // both sides are told the same way
                let back = match up { Some(u) => !u, None => place[&q.side].2 == (p.piece.of[q.a as usize] == q.side.0) };
                if back { pts.reverse(); }
                let l = long(&pts);
                out.seams[no].long[told[no].min(1)] = l;
                told[no] += 1;
                c.sides.push(Side { seam: no, at: pts, long: l });
                j = m.max(j + 1);
            }
        }
        words(&mut c, &out.seams);
        out.cloths.push(c);
    }
    let _ = key;
    out
}

/// How far a place is from the lines around, if it lies inside of them.
fn room(c: &Cloth, p: Vec2) -> f64 {
    let l = if c.sewn.is_empty() { std::slice::from_ref(&c.cut) } else { &c.sewn[..1] };
    if !l[0].holds(p) || c.holes.iter().any(|h| h.holds(p)) { return 0.0; }
    l.iter().chain(&c.sewn[c.sewn.len().min(1)..]).chain(&c.holes).map(|r| r.far(p)).fold(f64::INFINITY, f64::min)
}
/// Its number where there is most room, the thread beside it, and the letter of each seam.
fn words(c: &mut Cloth, seams: &[Seam]) {
    let b = c.cut.bounds();
    let (mut lo, mut d) = (b.lo, b.size());
    let mut best = (b.mid(), 0.0);
    for _ in 0..4 {
        for i in 0..=16 { for j in 0..=16 { let q = lo + Vec2::new(d.x * f64::from(i) / 16.0, d.y * f64::from(j) / 16.0); let r = room(c, q); if r > best.1 { best = (q, r); } } }
        d = d * 0.2;
        lo = best.0 - d * 0.5;
    }
    let (at, r) = best;
    let h = (0.5 * r).clamp(2.0, 14.0);
    c.words.push(Word { text: c.name.clone(), at: at + Vec2::new(0.0, 0.0), h, turn: 0.0 });
    // the thread runs up and down beside the number, as far as there is room
    let x = at.x + (0.5 * app_paper::text_width(&c.name, h) + 0.6 * h).min(0.6 * r);
    let reach = |s: f64| { let (mut y, step) = (at.y, (0.05 * b.size().y).max(0.5)); while room(c, Vec2::new(x, y + s * step)) > 0.3 * h && (y - at.y).abs() < 0.3 * b.size().y { y += s * step; } y };
    c.thread = [Vec2::new(x, reach(-1.0).min(at.y - 0.3 * r)), Vec2::new(x, reach(1.0).max(at.y + 0.3 * r))];
    for s in &c.sides {
        // beside its middle, a little away from the mark there
        let (half, mut go) = (0.56 * s.long, 0.0);
        let Some(w) = s.at.windows(2).find(|w| { go += w[0].dist(w[1]); go >= half }) else { continue };
        let Some(u) = (w[1] - w[0]).normalized() else { continue };
        let h = (0.05 * s.long).clamp(2.0, 6.0).min(0.35 * r).max(1.5);
        let p = [1.0, -1.0].map(|k| w[1] + u.perp() * (k * 1.3 * h));
        let p = if room(c, p[0]) >= room(c, p[1]) { p[0] } else { p[1] };
        // it can be read from below or from the right
        let t = u.y.atan2(u.x);
        let t = if t > 1.6 { t - std::f64::consts::PI } else if t <= -1.55 { t + std::f64::consts::PI } else { t };
        c.words.push(Word { text: seams[s.seam].name.clone(), at: p, h, turn: t });
    }
}

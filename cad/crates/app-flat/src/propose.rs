//! Where to cut a skin open: as few and as short seams as the stuff allows. First every face lies by itself, and what still stretches too much
//! is halved; then whatever can hang together is joined again, along the longest lines first.
use crate::cut::{Cut, Piece, pieces};
use crate::lay::{Laid, Stuff, lay, onward, overlaps, strains};
use crate::skin::{Is, Skin};
use kern_math::{Vec2, Vec3};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};

/// Which lines are cut open, and what was cut anew.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proposal { pub edges: Vec<u32>, pub cuts: Vec<Cut> }
/// What is asked of it.
pub struct Wish<'a> { /** How far apart the places of the skin are. */ pub h: f64, pub how: &'a Stuff, /** Sharp edges may be folds. */ pub folds: bool, /** Edges of the shape that are seams whatever happens. */ pub fixed: &'a [u32], /** No more pieces than this come from cutting. */ pub most: usize, pub stop: &'a (dyn Fn() -> bool + Sync) }

struct Try { cost: f64, load: f64, size: f64 }
/// How one piece lies by itself. A piece that cannot lie costs as much as if it were torn.
fn look(s: &Skin, p: &Piece, w: &Wish<'_>) -> Try { gaze(s, p, w, 25, None).0 }
fn gaze(s: &Skin, p: &Piece, w: &Wish<'_>, most: usize, from: Option<Vec<Vec2>>) -> (Try, Vec<Vec2>) {
    let how = w.how;
    let Some((x, t)) = onward(s, p, how.off, most, from, w.stop) else { let size = p.tri.iter().map(|t| { let [a, b, c] = t.v.map(|i| s.at[p.of[i as usize] as usize]); 0.5 * (b - a).cross(c - a).norm() }).sum::<f64>(); return (Try { cost: size, load: f64::INFINITY, size }, vec![]) };
    let size: f64 = t.iter().map(|t| t.area).sum();
    let l = strains(x.len(), &t, &x, &p.rims);
    // what has a thread finds a way around much of it by being pulled slanted, so there it counts as even and its own give does not
    let give = if how.law.even { how.give } else { how.give.max(0.4 * how.lean * how.lean) };
    let load = crate::lay::heavy(x.len(), t.iter().map(|t| (t.v, t.area)), |v| l[v].most.max(-l[v].least) / give);
    let cost = t.iter().map(|t| { let m = t.v.iter().map(|v| { let s = &l[*v as usize]; s.most * s.most + s.least * s.least }).sum::<f64>() / 3.0; m * t.area }).sum();
    if overlaps(p, &x) { return (Try { cost: cost + 0.05 * size, load: load.max(3.0), size }, x); }
    (Try { cost, load, size }, x)
}

/// The three ways in which a piece is spread, the longest one first.
fn axes(s: &Skin, p: &Piece) -> (Vec3, Vec<Vec3>) {
    let (mut all, mut mid) = (0.0, Vec3::ZERO);
    let tri: Vec<(Vec3, f64)> = p.tri.iter().map(|t| { let [a, b, c] = t.v.map(|i| s.at[p.of[i as usize] as usize]); ((a + b + c) / 3.0, 0.5 * (b - a).cross(c - a).norm()) }).collect();
    for (q, a) in &tri { mid += *q * *a; all += a; }
    mid = mid / all.max(1e-300);
    let mul = |d: Vec3, tri: &[(Vec3, f64)]| tri.iter().fold(Vec3::ZERO, |s, (q, a)| { let r = *q - mid; s + r * (r.dot(d) * a) });
    let grow = |start: Vec3, not: Option<Vec3>| { let mut d = start; for _ in 0..60 { let mut e = mul(d, &tri); if let Some(n) = not { e = e - n * e.dot(n); } let Some(e) = e.normalized() else { break }; d = e; } d };
    let x = grow(Vec3::new(0.57, 0.61, 0.55), None);
    let y = grow(x.any_perp().unwrap_or(Vec3::X), Some(x));
    let z = x.cross(y);
    // the middle of the box if that is it but for the last digits: lines of the shape often run through there
    let (lo, hi) = p.of.iter().map(|i| s.at[*i as usize]).fold((Vec3::new(1e300, 1e300, 1e300), Vec3::new(-1e300, -1e300, -1e300)), |b, p| (b.0.min(p), b.1.max(p)));
    let (c, d) = ((lo + hi) * 0.5, 2e-3 * (hi - lo).norm());
    let snap = |a: f64, b: f64| if (a - b).abs() < d { b } else { a };
    let mid = Vec3::new(snap(mid.x, c.x), snap(mid.y, c.y), snap(mid.z, c.z));
    // straight ways look better, so those close to them count as them
    let mut l: Vec<Vec3> = vec![Vec3::X, Vec3::Y, Vec3::Z];
    for d in [x, y, z] { if l.iter().all(|k| k.dot(d).abs() < 0.97) { l.push(d); } }
    (mid, l)
}
/// Cuts pieces along a whole plane, however often it crosses them. `sets` are the places of each. None if that does not divide or open them.
fn halve(s: &Skin, open: &[bool], sets: &[&HashSet<u32>], mid: Vec3, up: Vec3) -> Option<(Skin, Vec<bool>, Vec<Cut>)> {
    let (mut t, mut open, mut cuts) = (s.clone(), open.to_vec(), vec![]);
    let (big, lo, hi) = sets.iter().flat_map(|l| l.iter()).fold((0.0f64, f64::INFINITY, f64::NEG_INFINITY), |a, i| { let d = (s.at[*i as usize] - mid).dot(up); (a.0.max(s.at[*i as usize].dist(mid)), a.1.min(d), a.2.max(d)) });
    if lo > -0.02 * big || hi < 0.02 * big { return None; }
    let n = s.at.len();
    for _ in 0..8 * sets.len() {
        // a side of a triangle that the plane still crosses, the one furthest from where the piece ends: there a cut starts cleanly
        let mut l: Vec<(f64, Vec3)> = vec![];
        for q in pieces(&t, &open).iter().filter(|q| sets.iter().any(|l| part_of(q, l, n))) {
            let edge: HashSet<(u32, u32)> = q.rims.iter().flatten().map(|r| crate::skin::key(r.a, r.b)).collect();
            let rim: Vec<Vec3> = q.rims.iter().flatten().map(|r| t.at[q.of[r.a as usize] as usize]).filter(|p| (*p - mid).dot(up).abs() < 0.3 * big).collect();
            for k in &q.tri { for e in 0..3 {
                let (a, b) = (t.at[q.of[k.v[e] as usize] as usize], t.at[q.of[k.v[(e + 1) % 3] as usize] as usize]);
                let (x, y) = ((a - mid).dot(up), (b - mid).dot(up));
                let tiny = 5e-4 * big;
                // a side that lies in the plane counts too, or a shape whose sides do would not be cut
                let c = if x.abs().max(y.abs()) < 1e-6 * big && !edge.contains(&crate::skin::key(k.v[e], k.v[(e + 1) % 3])) { a.lerp(b, 0.5) } else if x * y < 0.0 && x.abs().min(y.abs()) >= tiny { a.lerp(b, x / (x - y)) } else { continue };
                l.push((rim.iter().map(|r| r.dist(c)).fold(4.0 * big - c.dist(mid), f64::min), c));
            } }
        }
        l.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut made = false;
        for (_, at) in l.into_iter().step_by(7).take(4) {
            let c = Cut { at, up, from: None, to: None, shut: false };
            let Some(no) = t.slice(&c, Is::Cut(u32::MAX), &|l| open.get(l as usize).copied().unwrap_or(false)) else { continue };
            open.resize(no as usize + 1, false);
            open[no as usize] = true;
            cuts.push(c);
            made = true;
            break;
        }
        if !made { break; }
    }
    (!cuts.is_empty()).then_some((t, open, cuts))
}
/// Whether a piece came out of the one with these places, where there were `n` places then.
fn part_of(q: &Piece, set: &HashSet<u32>, n: usize) -> bool { let mut any = false; q.of.iter().filter(|i| (**i as usize) < n).all(|i| { any = true; set.contains(i) }) && any }

/// Two ways are tried, and the one with fewer pieces and shorter seams is taken: halving what is too much again and again, and slices around an
/// axis as those of a beach ball, which is what one would draw by hand.
pub fn propose(skin: &Skin, w: &Wish<'_>) -> Proposal {
    let score = |s: &Skin, open: &[bool], got: f64| {
        let long: f64 = s.on.iter().filter(|(_, l)| open.get(**l as usize).copied().unwrap_or(false)).map(|(e, _)| s.at[e.0 as usize].dist(s.at[e.1 as usize])).sum();
        (got.max(1.0) - 1.0).min(1e3) * 40.0 + long / s.area().max(1e-300).sqrt() + 0.3 * pieces(s, open).len() as f64
    };
    // each piece is looked at by itself, which is quick. Sewn together their borders must be equally long, which costs a little more: where that
    // is too much, all is done again with less allowed
    let (mut limit, mut best) = (0.92f64, None::<(f64, Proposal)>);
    let round = std::cell::OnceCell::new();
    for _ in 0..3 {
        let Some((p, s, open)) = once(skin, w, limit) else { return Proposal::default() };
        let got = load(&lay(&{ let mut s = s.clone(); s.even(w.h); s }, &open, w.how, w.stop), w.how);
        if (w.stop)() { return Proposal::default(); }
        let n = score(&s, &open, got);
        let plain = p.cuts.is_empty();
        if best.as_ref().is_none_or(|b| n < b.0) { best = Some((n, p)); }
        if plain && got <= 1.02 { return best.map(|b| b.1).unwrap_or_default(); }
        // where slices do, the pieces need no second try
        if got <= 1.02 || !got.is_finite() || !round.get_or_init(|| slices(skin, w)).is_empty() { break; }
        limit = (limit / got.min(1.6) * 0.99).max(0.1);
    }
    round.get_or_init(|| slices(skin, w));
    let round = round.into_inner().unwrap_or_default().into_iter().map(|(p, s, open, got)| (score(&s, &open, got), p)).min_by(|a, b| a.0.total_cmp(&b.0));
    if (w.stop)() { return Proposal::default(); }
    if let Some(r) = round && best.as_ref().is_none_or(|b| r.0 < b.0) { best = Some(r); }
    best.map(|b| b.1).unwrap_or_default()
}
/// As few slices as will do, around each of the axes.
fn slices(skin: &Skin, w: &Wish<'_>) -> Vec<(Proposal, Skin, Vec<bool>, f64)> {
    let closed: Vec<bool> = skin.lines.iter().map(|l| matches!(l.is, Is::Edge(n) if w.fixed.contains(&n))).collect();
    let all = pieces(skin, &closed);
    let [p] = all.as_slice() else { return vec![] };
    let set: HashSet<u32> = p.of.iter().copied().collect();
    let (mid, ways) = axes(skin, p);
    let least = std::sync::atomic::AtomicUsize::new(usize::MAX);
    let order = std::sync::atomic::Ordering::Relaxed;
    ways.into_par_iter().filter_map(|axis| {
        let x = [Vec3::X, Vec3::Y, Vec3::Z].into_iter().find(|d| d.dot(axis).abs() < 1e-6).or_else(|| axis.any_perp())?;
        let y = axis.cross(x);
        let mut next = 1;
        while next <= (w.most / 2).min(12) {
            let k = next;
            next += 1;
            if (w.stop)() || k > least.load(order) { return None; }
            let (mut s, mut open, mut cuts) = (skin.clone(), closed.clone(), vec![]);
            let mut whole = true;
            for i in 0..k {
                let (b, a) = (std::f64::consts::PI * i as f64 / k as f64).sin_cos();
                let Some((t, o, c)) = halve(&s, &open, &[&if i == 0 { set.clone() } else { (0..s.at.len() as u32).collect() }], mid, x * a + y * b) else { whole = false; break };
                (s, open) = (t, o);
                cuts.extend(c);
            }
            if !whole { continue; }
            let parts = pieces(&s, &open);
            if parts.iter().any(|p| !p.open) { return None; }
            let small = s.area() * 0.1 / parts.len() as f64;
            let l: Vec<Try> = parts.par_iter().map(|p| look(&s, p, w)).collect();
            let now = l.iter().map(|k| k.load).fold(0.0, f64::max);
            // half as wide stretches a quarter as much: what is sure to be too much is left out
            if k > 1 && now.is_finite() { next = next.max((0.8 * k as f64 * now.sqrt()) as usize); }
            if now > 1.0 || l.iter().any(|k| k.size < small) { continue; }
            let got = load(&lay(&{ let mut s = s.clone(); s.even(w.h); s }, &open, w.how, w.stop), w.how);
            if got <= 1.02 {
                least.fetch_min(k, order);
                // a tube needs one seam and not two halves
                let was = open.clone();
                let l = (skin.lines.len()..s.lines.len()).filter(|l| open[*l]).collect();
                join(&s, &mut open, w, 0.25, l)?;
                let got = if open == was { got } else { load(&lay(&{ let mut s = s.clone(); s.even(w.h); s }, &open, w.how, w.stop), w.how) };
                let (open, got) = if got <= 1.02 { (open, got) } else { (was, got) };
                let (edges, cuts) = (lines(&s, &open), kept(&open, cuts, skin.lines.len()));
                return Some((Proposal { edges, cuts }, s, open, got));
            }
        }
        None
    }).collect()
}
fn lines(s: &Skin, open: &[bool]) -> Vec<u32> { s.lines.iter().zip(open).filter(|l| *l.1).filter_map(|l| match l.0.is { Is::Edge(n) => Some(n), Is::Cut(_) => None }).collect() }
fn once(skin: &Skin, w: &Wish<'_>, limit: f64) -> Option<(Proposal, Skin, Vec<bool>)> {
    let mut s = skin.clone();
    let between = { let sides = s.sides(); let mut l = vec![false; s.lines.len()]; for (e, n) in &s.on { let q = sides[e]; if q[1] != u32::MAX && s.tri[q[0] as usize].face != s.tri[q[1] as usize].face { l[*n as usize] = true; } } l };
    let edges = s.lines.len();
    let fixed = |l: usize, s: &Skin| matches!(s.lines[l].is, Is::Edge(n) if w.fixed.contains(&n)) || !w.folds && l < edges && s.lines[l].sharp && between[l];
    let mut open: Vec<bool> = (0..edges).map(|l| between[l] || fixed(l, &s)).collect();
    let mut cuts: Vec<Cut> = vec![];
    // ---- apart ----
    let mut fine: HashSet<Vec<u32>> = HashSet::new();
    let name = |p: &Piece, s: &Skin| { let mut l: Vec<u32> = p.of.iter().copied().filter(|i| (*i as usize) < s.at.len()).collect(); l.sort_unstable(); l };
    let whole = s.area();
    loop {
        if (w.stop)() { return None; }
        let all = pieces(&s, &open);
        let many = all.len();
        let bad = all.par_iter().filter(|p| !fine.contains(&name(p, &s))).map(|p| (look(&s, p, w), p)).collect::<Vec<_>>();
        for (_, p) in bad.iter().filter(|b| b.0.load <= limit || b.0.size < 0.002 * whole && b.0.load.is_finite()) { fine.insert(name(p, &s)); }
        let mut bad: Vec<(Try, &Piece)> = bad.into_iter().filter(|b| !fine.contains(&name(b.1, &s))).collect();
        bad.sort_by(|a, b| b.0.cost.total_cmp(&a.0.cost));
        let Some((now, p)) = bad.first() else { break };
        if many >= w.most && now.load.is_finite() { break; }
        let sets: Vec<HashSet<u32>> = bad.iter().map(|b| b.1.of.iter().copied().collect()).collect();
        // where its own surface closes there is a line already
        let sides = s.sides();
        let own: Vec<u32> = (0..edges as u32).filter(|l| !open[*l as usize] && !between[*l as usize]).filter(|l| s.on.iter().any(|(e, k)| k == l && sides[e][1] != u32::MAX && sets[0].contains(&e.0) && sets[0].contains(&e.1))).collect();
        let (mid, ways) = axes(&s, p);
        // every way cuts this piece alone, or with it all others that it goes through the middle of
        let mut ask: Vec<(Vec3, Vec<usize>)> = ways.iter().map(|u| (*u, vec![0])).collect();
        for u in &ways {
            let with: Vec<usize> = (0..bad.len()).filter(|i| *i == 0 || { let q = bad[*i].1; let (mut a, mut b) = (0.0, 0.0); for t in &q.tri { let [x, y, z] = t.v.map(|i| s.at[q.of[i as usize] as usize]); let k = (y - x).cross(z - x).norm(); if ((x + y + z) / 3.0 - mid).dot(*u) > 0.0 { a += k; } else { b += k; } } a.min(b) > 0.35 * (a + b) }).collect();
            if with.len() > 1 { ask.push((*u, with)); }
        }
        let mut tries: Vec<(f64, Vec<usize>, (Skin, Vec<bool>, Vec<Cut>))> = ask.into_par_iter().filter_map(|(u, with)| {
            let l: Vec<&HashSet<u32>> = with.iter().map(|i| &sets[*i]).collect();
            let got = halve(&s, &open, &l, mid, u)?;
            // of ways that are as good, the straight one, the one that goes on where another one ended, and the one that does more at once:
            // then the borders that are sewn together want the same
            let same = got.2.iter().any(|a| cuts.iter().any(|b| a.up.dot(b.up).abs() > 0.9999 && (a.at - b.at).dot(b.up).abs() < 1e-3 * now.size.sqrt()));
            let like = [u.x, u.y, u.z].iter().any(|k| k.abs() > 0.9999);
            Some((if like { 0.95 } else { 1.0 } * if same { 0.95 } else { 1.0 } * if with.len() > 1 { 0.85 } else { 1.0 }, with, got))
        }).collect();
        if !own.is_empty() { let mut o = open.clone(); for l in &own { o[*l as usize] = true; } tries.push((0.5, vec![0], (s.clone(), o, vec![]))); }
        let best = tries.into_par_iter().filter_map(|(like, with, (t, o, c))| {
            let before: f64 = with.iter().map(|i| bad[*i].0.cost).sum();
            let parts: Vec<Piece> = pieces(&t, &o).into_iter().filter(|q| with.iter().any(|i| part_of(q, &sets[*i], s.at.len()))).collect();
            let each: Vec<Try> = parts.par_iter().map(|q| look(&t, q, w)).collect();
            // nobody sews slivers
            if each.iter().any(|k| k.size < 0.04 * with.iter().map(|i| bad[*i].0.size).sum::<f64>() / with.len() as f64) { return None; }
            let after: f64 = each.iter().map(|k| k.cost).sum();
            // a little for every seam, so that of two equal ways the shorter one is taken
            let long: f64 = t.on.iter().filter(|(_, l)| o[**l as usize] && open.get(**l as usize).is_none_or(|x| !x)).map(|(e, _)| t.at[e.0 as usize].dist(t.at[e.1 as usize])).sum();
            let give = w.how.give * limit;
            Some((like * (after + 0.05 * give * give * long * now.size.sqrt()) / before.max(1e-300), after / before.max(1e-300), t, o, c))
        }).min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, left, t, o, c)) = best else { fine.insert(name(p, &s)); continue };
        if left > 0.97 && now.load.is_finite() { fine.insert(name(p, &s)); continue; }
        (s, open) = (t, o);
        cuts.extend(c);
    }
    // ---- and together again ----
    let l = (0..s.lines.len()).filter(|l| open[*l] && !fixed(*l, &s)).collect();
    join(&s, &mut open, w, limit, l)?;
    let (edges, cuts) = (lines(&s, &open), kept(&open, cuts, edges));
    Some((Proposal { edges, cuts }, s, open))
}
/// How pieces lie that were laid flat before, by the corners of their triangles.
#[derive(Default)]
struct Lying { at: HashMap<[u32; 3], ([Vec2; 3], u32)>, parts: u32 }
impl Lying {
    fn name(p: &Piece, t: &crate::skin::Tri) -> ([u32; 3], [usize; 3]) { let v = t.v.map(|i| p.of[i as usize]); let mut o = [0, 1, 2]; o.sort_by_key(|i| v[*i]); (o.map(|i| v[i]), o) }
    fn keep(&mut self, p: &Piece, x: &[Vec2]) { self.parts += 1; for t in &p.tri { let (n, o) = Self::name(p, t); self.at.insert(n, (o.map(|i| x[t.v[i] as usize]), self.parts)); } }
    /// A piece that hangs together anew: its parts pushed together where they meet.
    fn glued(&self, p: &Piece) -> Option<Vec<Vec2>> {
        let l: Vec<([Vec2; 3], u32)> = p.tri.iter().map(|t| { let (n, o) = Self::name(p, t); self.at.get(&n).map(|(x, q)| { let mut y = [Vec2::ZERO; 3]; for (k, i) in o.iter().enumerate() { y[*i] = x[k]; } (y, *q) }) }).collect::<Option<_>>()?;
        // each part with the places of its corners
        let mut part: HashMap<u32, (usize, HashMap<u32, Vec2>)> = HashMap::new();
        for (t, (y, q)) in p.tri.iter().zip(&l) { let e = part.entry(*q).or_default(); e.0 += 1; for k in 0..3 { e.1.insert(t.v[k], y[k]); } }
        let mut left: Vec<(usize, HashMap<u32, Vec2>)> = { let mut l: Vec<(u32, (usize, HashMap<u32, Vec2>))> = part.into_iter().collect(); l.sort_by(|a, b| a.1.0.cmp(&b.1.0).then(a.0.cmp(&b.0))); l.into_iter().map(|l| l.1).collect() };
        let mut x: Vec<Option<Vec2>> = vec![None; p.of.len()];
        for (v, q) in left.pop()?.1 { x[v as usize] = Some(q); }
        while !left.is_empty() {
            let met = |m: &HashMap<u32, Vec2>| m.keys().filter(|v| x[**v as usize].is_some()).count();
            let i = (0..left.len()).max_by_key(|i| met(&left[*i].1))?;
            let (_, m) = left.remove(i);
            let both: Vec<(Vec2, Vec2)> = m.iter().filter_map(|(v, q)| Some((*q, x[*v as usize]?))).collect();
            if both.len() < 2 { return None; }
            let k = 1.0 / both.len() as f64;
            let (a, b) = both.iter().fold((Vec2::ZERO, Vec2::ZERO), |s, q| (s.0 + q.0 * k, s.1 + q.1 * k));
            let (c, s) = both.iter().fold((0.0, 0.0), |s, q| (s.0 + (q.0 - a).dot(q.1 - b), s.1 + (q.0 - a).cross(q.1 - b)));
            let w = f64::atan2(s, c);
            for (v, q) in m { let to = b + app_nest::ring::turned(q - a, w); let e = &mut x[v as usize]; *e = Some(e.map_or(to, |o| (o + to) * 0.5)); }
        }
        x.into_iter().collect()
    }
}
/// Closes lines again, where what comes of it still lies well. Lines of equal length are closed together if that goes, else by halves and at
/// last one by one, so that what is alike on a shape comes out alike.
fn join(s: &Skin, open: &mut Vec<bool>, w: &Wish<'_>, limit: f64, l: Vec<usize>) -> Option<()> {
    let sides = s.sides();
    let mut of: HashMap<usize, (f64, Vec3, Vec<(u32, u32)>)> = HashMap::new();
    for (e, n) in &s.on { if sides.get(e).is_some_and(|q| q[1] != u32::MAX) { let (a, b) = (s.at[e.0 as usize], s.at[e.1 as usize]); let d = a.dist(b); let q = of.entry(*n as usize).or_insert((0.0, Vec3::ZERO, vec![])); q.0 += d; q.1 += (a + b) * (0.5 * d); q.2.push(*e); } }
    for k in &l { if !of.contains_key(k) { open[*k] = false; } }
    let mut l: Vec<(f64, Vec3, usize)> = l.into_iter().filter_map(|k| of.get(&k).map(|q| (q.0, q.1 / q.0.max(1e-300), k))).collect();
    l.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.2.cmp(&b.2)));
    let mut todo: Vec<Vec<(f64, Vec3, usize)>> = l.chunk_by(|a, b| a.0 - b.0 < 0.01 * a.0).map(<[_]>::to_vec).collect();
    todo.reverse();
    // what was looked at once stays known
    let mut known: HashMap<u64, bool> = HashMap::new();
    let mut lying = Lying::default();
    for (p, x) in pieces(s, open).par_iter().map(|p| (p, gaze(s, p, w, 25, None).1)).collect::<Vec<_>>() { if !x.is_empty() { lying.keep(p, &x); } }
    while let Some(g) = todo.pop() {
        if (w.stop)() { return None; }
        for q in &g { open[q.2] = false; }
        let on: HashSet<(u32, u32)> = g.iter().flat_map(|q| of[&q.2].2.iter().copied()).collect();
        let all = pieces(s, open);
        let met: Vec<&Piece> = all.iter().filter(|p| p.tri.iter().any(|t| (0..3).any(|i| on.contains(&crate::skin::key(p.of[t.v[i] as usize], p.of[t.v[(i + 1) % 3] as usize]))))).collect();
        let name = |p: &Piece| { use std::hash::{DefaultHasher, Hash, Hasher}; let mut l: Vec<(u32, u32)> = p.rims.iter().flatten().map(|r| r.side).collect(); l.sort_unstable(); let mut h = DefaultHasher::new(); (p.of.len(), p.tri.len(), l).hash(&mut h); h.finish() };
        let fresh: Vec<(u64, bool, Vec<Vec2>)> = if met.iter().all(|p| p.open) { met.par_iter().filter(|p| !known.contains_key(&name(p))).map(|p| {
            // at a glance first: what is far too much is not looked at any longer
            let (now, x) = gaze(s, p, w, 6, lying.glued(p));
            if !now.load.is_finite() || now.load > 4.0 * limit { return (name(p), false, x); }
            let (now, x) = gaze(s, p, w, 20, Some(x));
            (name(p), now.load <= limit, x)
        }).collect() } else { vec![] };
        known.extend(fresh.iter().map(|f| (f.0, f.1)));
        if met.iter().all(|p| p.open && known.get(&name(p)) == Some(&true)) {
            for p in &met { if let Some(f) = fresh.iter().find(|f| f.0 == name(p)) { lying.keep(p, &f.2); } }
            continue;
        }
        for q in &g { open[q.2] = true; }
        if g.len() < 2 { continue; }
        let (lo, hi) = g.iter().fold((g[0].1, g[0].1), |b, q| (b.0.min(q.1), b.1.max(q.1)));
        let d = hi - lo;
        // standing things first: top and bottom are more different than left and right
        let of = |p: Vec3| if d.z > 0.2 * d.x.max(d.y) { (p.z, lo.z + hi.z) } else if d.x >= 0.9 * d.y { (p.x, lo.x + hi.x) } else { (p.y, lo.y + hi.y) };
        let (up, down): (Vec<_>, Vec<_>) = g.iter().copied().partition(|q| { let (v, m) = of(q.1); 2.0 * v > m + 1e-9 * d.norm() });
        if up.is_empty() || down.is_empty() { for q in g.iter().rev() { todo.push(vec![*q]); } } else { todo.push(down); todo.push(up); }
    }
    Some(())
}
/// The cuts as they are kept: those that were closed again stay as what others end at.
fn kept(open: &[bool], mut cuts: Vec<Cut>, edges: usize) -> Vec<Cut> {
    for (k, c) in cuts.iter_mut().enumerate() { c.shut = !open[edges + k]; }
    while cuts.last().is_some_and(|c| c.shut) { cuts.pop(); }
    cuts
}
pub fn load(l: &[Laid], s: &Stuff) -> f64 { l.iter().map(|p| if p.lies() { p.load(s) } else { f64::INFINITY }).fold(0.0, f64::max) }

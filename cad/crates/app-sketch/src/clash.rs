//! Who is in the way: finding the few constraints that cannot all hold, and the gentlest way to make a new one hold.

use crate::equations::{Job, Owner, System, Thing};
use crate::geom::{DEG, round, wrap};
use crate::model::{ConKind as K, Constraint, EntityId, PointId, Sketch, Span};
use crate::reduce::{Part, RADIUS};
use crate::solve::holding;
use crate::state::Analysis;
use crate::words::Refusal;
use ecad_say::say;
use kern_math::Point2;
use std::cell::Cell;
use std::f64::consts::{FRAC_PI_2, PI};

/// Constraints that cannot all hold, by their places in the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Quarrel {
    /// Those in the way.
    pub by: Vec<usize>,
    /// The one that asks for it.
    pub what: Option<usize>,
    /// Only one size is off: it is out of reach.
    pub far: bool,
    /// It would only hold with one of these shrunk to nothing: a line, a circle or an arc.
    pub flat: Option<&'static str>,
}

/// A broken equation that the satisfied ones already decide cannot be mended by moving anything. The elimination says which
/// ones decide it.
pub fn decided(sk: &Sketch, only: Option<&[bool]>, now: Option<&[f64]>) -> Option<Quarrel> {
    let mut s = System::default();
    s.compile(sk, &Job { only, now, ..Job::default() });
    s.look_all(false);
    let late: Vec<bool> = s.eqs.iter().zip(&s.c).map(|(e, c)| matches!(e.owner, Owner::Con(_)) && !(c.abs() <= 1e-7 * s.size)).collect();
    if !late.contains(&true) { return None; }
    let a = Analysis::new(&mut s, Some(&late)); // the equations that hold go first
    let q = a.repeat.iter().find(|q| late[q.eq as usize] && q.real && !q.mix.iter().any(|m| late[m.0 as usize]))?;
    let Owner::Con(what) = s.eqs[q.eq as usize].owner else { return None };
    Some(Quarrel { by: Analysis::because(&s, std::iter::once(q), what as usize), what: Some(what as usize), ..Quarrel::default() })
}

/// Where to begin when constraint number `i` is new. As things stand is one way. The other is to move or turn the second thing to
/// where it is wanted, as it is. So the first one picked stays, and lines and circles keep their size if they can. `last` gives what is
/// only worth a try when nothing else works.
fn starts(sk: &Sketch, s: &System, new: usize, last: bool) -> Vec<Vec<f64>> {
    let c = &sk.cons[new];
    let mut out = vec![];
    let at = |p: u32| s.at(p);
    let fixed = |p: u32| p as usize >= s.np || sk.is_fixed(PointId(p)) || sk.cons.iter().any(|c| !c.driven && c.kind == K::Fix(PointId(p)));
    let thing = |e: EntityId| sk.index(e).unwrap_or(if e == EntityId::Y { s.ne + 1 } else { s.ne });
    let of = |i: usize| s.points_of(i).collect::<Vec<u32>>();
    let dir = |i: usize| match s.things[i] { Thing::Line { a, b } | Thing::Arc { a, b, .. } => { let v = at(b) - at(a); v.y.atan2(v.x) } _ => 0.0 };
    let half = |w: f64| w - PI * round(w / PI);
    let side = |none: i8| f64::from(s.side[new].filter(|&s| s != 0).unwrap_or(none));
    // how many things use a point; a fixed one counts as many more
    let uses = |p: u32| (0..s.ne).filter(|&i| s.points_of(i).any(|q| q == p)).count() + if fixed(p) { 9 } else { 0 };
    let shift = |l: &[u32], d: Point2| {
        let mut y = s.x.clone();
        for &p in l { if !fixed(p) { y[2 * p as usize] += d.x; y[2 * p as usize + 1] += d.y; } }
        y
    };
    let spin = |l: &[u32], o: Point2, w: f64| {
        let (mut y, (z, c)) = (s.x.clone(), w.sin_cos());
        for &p in l { if !fixed(p) { let v = at(p) - o; (y[2 * p as usize], y[2 * p as usize + 1]) = (o.x + c * v.x - z * v.y, o.y + z * v.x + c * v.y); } }
        y
    };
    // the line alone about its busier end, and everything that hangs on it
    let turn = |out: &mut Vec<Vec<f64>>, i: usize, w: f64| {
        let Thing::Line { a, b } = s.things[i] else { return };
        if i >= s.ne || !(w.abs() >= 0.02) { return; }
        let (u, v) = (uses(a), uses(b));
        out.push(spin(&[a, b], if u == v { (at(a) + at(b)) / 2.0 } else if u > v { at(a) } else { at(b) }, w));
        let mut groups: Vec<Vec<u32>> = (0..s.ne).map(of).collect();
        for (j, k) in sk.cons.iter().enumerate() {
            if j != new { groups.push(k.kind.points().map(PointId::number).chain(k.kind.entities().filter_map(|e| sk.index(e)).flat_map(of)).collect()); }
        }
        let (mut hangs, mut l) = (vec![false; s.np], vec![a, b]);
        for p in [a, b] { hangs[p as usize] = true; }
        let mut more = true;
        while more {
            more = false;
            for g in &groups {
                if !g.iter().any(|&p| hangs[p as usize] && !fixed(p)) { continue; }
                for &p in g { if !std::mem::replace(&mut hangs[p as usize], true) { l.push(p); more = true; } }
            }
        }
        let held: Vec<u32> = l.iter().copied().filter(|&p| fixed(p)).collect();
        if l.len() <= 2 || held.len() > 1 { return; }
        let middle = || l.iter().fold(Point2::ZERO, |m, &p| m + at(p) / l.len() as f64);
        out.push(spin(&l, held.first().map_or_else(middle, |&p| at(p)), w));
    };
    let two = |e, f| (thing(e), thing(f));
    let straight = |i| half(if matches!(c.kind, K::Level(_)) { 0.0 } else { FRAC_PI_2 } - dir(i));
    if last {
        // both ends of a line that lies the other way: they would meet in the middle, but the line can turn
        if let K::Level(Span::Points(p, q)) | K::Upright(Span::Points(p, q)) = c.kind {
            for (i, t) in s.things[..s.ne].iter().enumerate() { if let Thing::Line { a, b } = *t && ((a, b) == (p.0, q.0) || (a, b) == (q.0, p.0)) { turn(&mut out, i, straight(i)); } }
        }
        return out;
    }
    match c.kind {
        K::Level(Span::Line(e)) | K::Upright(Span::Line(e)) => { let e = thing(e); turn(&mut out, e, straight(e)); }
        K::Parallel(a, b) | K::Square(a, b) | K::Inline(a, b) | K::Angle(a, b) => {
            let (i, j) = two(a, b);
            let (w, s) = (dir(i) - dir(j), side(1));
            let d = match c.kind {
                K::Square(..) => half(w + FRAC_PI_2),
                K::Angle(..) => wrap(w + if s < 0.0 { -c.value } else { c.value } / DEG + if s.abs() == 2.0 { PI } else { 0.0 }),
                _ => half(w),
            };
            turn(&mut out, j, d);
            turn(&mut out, i, -d);
        }
        K::Together(p, q) => out.push(shift(&[q.0], at(p.0) - at(q.0))),
        // from the far side of the circle a point goes straight to the arc, not round the centre
        K::Middle(p, e) => {
            if let (Thing::Arc { c, .. }, Some(g)) = (s.things[thing(e)], sk.piece(e)) {
                let (o, m) = (at(c), g.at(0.5).0);
                if (at(p.0) - o).dot(m - o) < 0.0 { out.push(shift(&[p.0], m - at(p.0))); }
            }
        }
        K::Concentric(a, b) => {
            let (i, j) = two(a, b);
            if let (Some(o), Some(u)) = (s.things[i].round(), s.things[j].round()) { out.push(shift(&of(j), at(o) - at(u))); }
        }
        K::Equal(a, b) => {
            let (i, j) = two(a, b);
            match (s.things[i], s.things[j]) {
                (Thing::Line { a, b }, Thing::Line { a: p, b: q }) => {
                    let l = at(p).dist(at(q));
                    let (f, u, v) = (at(a).dist(at(b)) / if l == 0.0 { 1.0 } else { l }, uses(p), uses(q));
                    let o = at(p) + (at(q) - at(p)) * if u == v { 0.5 } else if u > v { 0.0 } else { 1.0 };
                    let mut y = s.x.clone();
                    for r in [p, q] { if !fixed(r) { let n = o + (at(r) - o) * f; (y[2 * r as usize], y[2 * r as usize + 1]) = (n.x, n.y); } }
                    out.push(y);
                }
                (_, t) => {
                    let mut y = s.x.clone();
                    let f = s.x[s.r0 + i] / s.x[s.r0 + j];
                    y[s.r0 + j] = s.x[s.r0 + i];
                    if let Thing::Arc { c, a, b } = t { for p in [a, b] { if !fixed(p) { let n = at(c) + (at(p) - at(c)) * f; (y[2 * p as usize], y[2 * p as usize + 1]) = (n.x, n.y); } } }
                    out.push(y);
                }
            }
        }
        // the end of the second one, or else of the first, bends as it has to, and everything else stays
        K::Curvature(a, b) => {
            let (i, j) = two(a, b);
            let Some(h) = s.meet(i as u32, j as u32) else { return out };
            for (i, j) in [(j, i), (i, j)] {
                if let Some(mut x) = s.bent(i, j, h, side(1)) {
                    for p in of(i) { if fixed(p) { for q in [2 * p as usize, 2 * p as usize + 1] { x[q] = s.x[q]; } } }
                    out.push(x);
                    break;
                }
            }
        }
        // the second one slides straight towards the first until they touch
        K::Tangent(a, b) => {
            let (i, j) = two(a, b);
            let line = if s.things[i].is_line() { Some(i) } else if s.things[j].is_line() { Some(j) } else { None };
            let step = if let Some(l) = line {
                let r = if l == i { j } else { i };
                let (Thing::Line { a, .. }, Some(o)) = (s.things[l], s.things[r].round()) else { return out };
                let (y, x) = dir(l).sin_cos();
                let n = Point2::new(-y, x);
                let d = side(1) * s.x[s.r0 + r] - (at(o) - at(a)).dot(n);
                n * if r == j { d } else { -d }
            } else {
                let (Some(o), Some(u)) = (s.things[i].round(), s.things[j].round()) else { return out };
                let (v, r, q) = (at(u) - at(o), s.x[s.r0 + i], s.x[s.r0 + j]);
                let m = v.norm();
                if !(m > 1e-9) { return out; }
                v / m * (if s.side[new].unwrap_or(0) != 0 { (r - q).abs() } else { r + q } - m)
            };
            out.push(shift(&of(j), step));
        }
        _ => {}
    }
    out
}

/// A new number should move one side and leave the rest alone, not shift everything by half. So this solves a few times and makes
/// whatever hardly moved heavier each time, until only the few that have to move do. In doubt the older ones stay, or the younger
/// ones if `young` says so.
fn sparse(sk: &Sketch, only: Option<&[bool]>, x0: &[f64], size: f64, young: bool) -> Option<System> {
    let np = sk.pts.len();
    let (r0, n) = (2 * np + 6, np + sk.ents.len());
    let base = |i: usize| if i < np { 1.0 } else { RADIUS };
    let put = |h: &mut [f64], i: usize, f: f64| if i < np { h[2 * i] = f; h[2 * i + 1] = f; } else { h[r0 + i - np] = f; };
    let measure = |s: &System, way: &mut [f64]| {
        for (i, w) in way.iter_mut().enumerate() { *w = if i < np { Point2::new(s.x[2 * i] - x0[2 * i], s.x[2 * i + 1] - x0[2 * i + 1]).norm() } else { (s.x[r0 + i - np] - x0[r0 + i - np]).abs() }; }
        way.iter().fold(0.0, |m: f64, w| m.max(*w))
    };
    // how young each point and thing is, 0..1
    let mut used = sk.used();
    used.sort_unstable();
    let mut age = vec![1.0_f64; n];
    for (i, p) in used.iter().enumerate() { age[p.0 as usize] = i as f64 / (used.len() - 1).max(1) as f64; }
    for (i, a) in age[np..].iter_mut().enumerate() { *a = i as f64 / (n - np - 1).max(1) as f64; }
    if young { for a in &mut age { *a = 1.0 - *a; } }
    let mut h = vec![1.0; r0 + sk.ents.len()];
    for (i, a) in age.iter().enumerate() { put(&mut h, i, base(i) * (1.0 + 3.0 * (1.0 - a).powi(2))); }
    let (mut way, mut was, mut top) = (vec![0.0; n], vec![0.0; n], 0.0);
    let mut s = System::default();
    for k in 0..9 {
        // the even way may well shrink something to nothing that can stay as it is
        if !(if k > 0 { s.again(sk, x0, &h, true) } else { s.ready(sk, &Job { only, now: Some(x0), heavy: Some(&h), calm: true, stops: &[] }) || s.held }) { return None; }
        top = measure(&s, &mut way);
        if top < 1e-9 * size { return (k == 0).then_some(s); } // later on it only means that this one step found no way
        let mut news: f64 = 0.0;
        for i in 0..n {
            let f = way[i] / top;
            news = news.max((f - was[i]).abs());
            was[i] = f;
            put(&mut h, i, base(i) / (f + 1e-3).powf(2.5));
        }
        if news < 3e-3 { break; }
    }
    let held: Vec<bool> = way.iter().map(|&w| w < 0.02 * top).collect();
    for (i, held) in held.iter().enumerate() { put(&mut h, i, if *held { 1e12 } else { base(i) }); }
    if !s.again(sk, x0, &h, false) { return None; }
    measure(&s, &mut way);
    // if they cannot stay after all, the even way is as good
    if held.iter().zip(&way).any(|(&h, &w)| h && w > 1e-6 * size) { None } else { Some(s) }
}

/// Solves for constraint number `i` from every start and takes the gentlest result: sizes change least, then things move least.
/// If it only does with something shrunk to nothing, the error says what that is. `ask`: it need not be the nicest way.
pub fn best(sk: &Sketch, only: Option<&[bool]>, i: usize, ask: bool) -> Result<System, Option<&'static str>> {
    let mut s0 = System::default();
    s0.compile(sk, &Job { only, ..Job::default() });
    let x0 = &s0.x;
    // a radius changes evenly all round, a length on one side
    let few = matches!(sk.cons[i].kind, K::Len(_) | K::Dist { .. } | K::Gap(..) | K::Apart(..));
    let (mut win, mut low, flat) = (None, f64::INFINITY, Cell::new(None));
    let mut judge = |s: System, first: bool| -> bool {
        if !s.held { return false; }
        if let Some(what) = s.shrunk(sk) { flat.set(flat.get().or(Some(what))); return false; }
        if !s.fit { return false; }
        let len = |x: &[f64], a: u32, b: u32| { let (a, b) = (2 * a as usize, 2 * b as usize); Point2::new(x[b] - x[a], x[b + 1] - x[a + 1]).norm() };
        let mut q = 0.0;
        for (i, t) in s.things[..s.ne].iter().enumerate() {
            q += match *t { Thing::Line { a, b } => (len(&s.x, a, b) - len(x0, a, b)).abs(), Thing::Dot { .. } => 0.0, _ => 2.0 * (s.x[s.r0 + i] - x0[s.r0 + i]).abs() };
        }
        for p in 0..s.np { q += 0.1 * Point2::new(s.x[2 * p] - x0[2 * p], s.x[2 * p + 1] - x0[2 * p + 1]).norm(); }
        // that only the end of one curve bends is worth more than less way for all
        if !first { q *= if matches!(sk.cons[i].kind, K::Curvature(..)) { 1e-3 } else { 0.98 }; }
        if q < low { low = q; win = Some(s); }
        true
    };
    let mut some = judge(System::new(sk, &Job { only, ..Job::default() }), true);
    if few && !ask && let Some(s) = sparse(sk, only, x0, s0.size, false) { some |= judge(s, false); }
    for x in starts(sk, &s0, i, false) { some |= judge(System::new(sk, &Job { only, now: Some(&x), ..Job::default() }), false); }
    // something would shrink to nothing: perhaps not if others give way
    if !some && flat.get().is_some() {
        for young in [false, true] { if few && !some && (ask || young) && let Some(s) = sparse(sk, only, x0, s0.size, young) { some = judge(s, false); } }
        for x in starts(sk, &s0, i, true) { judge(System::new(sk, &Job { only, now: Some(&x), ..Job::default() }), false); }
    }
    win.ok_or(flat.get())
}

/// Can these hold together?
fn holds(sk: &Sketch, set: &[bool], i: usize) -> bool { decided(sk, Some(set), None).is_none() && best(sk, Some(set), i, true).is_ok() }

/// What a constraint touches: the things it names, their points, and its own.
fn touch(sk: &Sketch, c: &Constraint) -> Vec<(bool, u32)> {
    let mut l = vec![];
    for e in c.kind.entities().filter(|e| e.axis().is_none()) {
        l.push((true, e.0));
        l.extend(sk.entity(e).into_iter().flat_map(|e| e.points()).map(|p| (false, p.0)));
    }
    l.extend(c.kind.points().filter(|&p| !sk.is_fixed(p)).map(|p| (false, p.0)));
    l
}

/// The smallest set that quarrels with constraint number `what`. What comes in is a good guess: neighbours are taken in until
/// it is a quarrel, then everything that is not needed goes. Long lists stay as they are, nobody reads them.
///
/// `fixed` asks for less: only what decides the value, not whether the wanted one could be reached some other way.
pub fn smallest(sk: &Sketch, by: &[usize], what: usize, fixed: bool) -> Vec<usize> {
    let clash = |l: &[usize]| {
        let mut set = vec![false; sk.cons.len()];
        for &i in l.iter().chain([&what]) { set[i] = true; }
        if fixed { decided(sk, Some(&set), None).is_some() } else { !holds(sk, &set, what) }
    };
    let mut list: Vec<usize> = by.iter().copied().filter(|&i| i != what).collect();
    if list.len() > 8 { return list; }
    let live: Vec<usize> = (0..sk.cons.len()).filter(|&i| !sk.cons[i].driven && i != what).collect();
    let mut k = 0;
    while !clash(&list) {
        let near: Vec<_> = list.iter().chain([&what]).flat_map(|&i| touch(sk, &sk.cons[i])).collect();
        let more: Vec<usize> = live.iter().copied().filter(|i| list.contains(i) || touch(sk, &sk.cons[*i]).iter().any(|t| near.contains(t))).collect();
        if more.len() == list.len() || k > 6 { list = live; break; }
        list = more;
        k += 1;
    }
    if list.len() > 8 { // halve: which part is needed if the rest stays
        let mut l = needed(&clash, &[], &list, false);
        l.sort_unstable();
        return l;
    }
    for c in list.clone() {
        let l: Vec<usize> = list.iter().copied().filter(|&e| e != c).collect();
        if clash(&l) { list = l; }
    }
    list
}
fn needed(clash: &impl Fn(&[usize]) -> bool, keep: &[usize], l: &[usize], test: bool) -> Vec<usize> {
    if test && clash(keep) { return vec![]; }
    if l.len() < 2 { return l.to_vec(); }
    let (a, b) = l.split_at(l.len() / 2);
    let v = needed(clash, &[keep, a].concat(), b, true);
    [needed(clash, &[keep, &v].concat(), a, !v.is_empty()), v].concat()
}

/// Which constraints cannot all hold. `tried` is the one that was just added.
pub fn quarrel(sk: &Sketch, only: Option<&[bool]>, tried: Option<usize>) -> Quarrel {
    let mut q = suspects(sk, only, tried);
    let Some(what) = q.what else { return q };
    q.by = smallest(sk, &q.by, what, false);
    // if an older one is broken, but only because of the new one, it is the new one that asks for too much
    if let Some((k, new)) = q.by.iter().position(|&i| Some(i) == tried).zip(tried) {
        q.by[k] = what;
        q.by.sort_unstable();
        q.what = Some(new);
    }
    q
}

/// A first guess at it: who decides the broken one, and if nobody does, who pulls against whom in the best compromise.
pub fn suspects(sk: &Sketch, only: Option<&[bool]>, tried: Option<usize>) -> Quarrel {
    if let Some(q) = decided(sk, only, None) { return q; }
    let mut s = System::default();
    s.compile(sk, &Job { only, ..Job::default() });
    s.look_all(false);
    let mut broken = vec![false; sk.cons.len()];
    for (e, c) in s.eqs.iter().zip(&s.c) { if let Owner::Con(i) = e.owner && c.abs() > 1e-7 * s.size { broken[i as usize] = true; } }
    s.n0 = 0; // nothing is taken out before: every equation has to show its force
    s.reduce(None);
    let (mut part, mut most): (Option<Part>, f64) = (None, 0.0);
    for i in 0..s.red.parts.len() {
        let p = s.red.parts[i];
        s.settle(p, false, 80);
        let w = s.worst(p);
        if w > most { most = w; part = Some(p); }
    }
    let Some(p) = part else { return Quarrel { what: tried, ..Quarrel::default() } };
    let pull = |i: usize| s.c[s.red.eq[i] as usize].abs() * s.red.sc[i];
    let top = (p.a..p.b).fold(0.0, |t: f64, i| t.max(pull(i)));
    let mut force = vec![0.0_f64; sk.cons.len()];
    for i in p.a..p.b { if let Owner::Con(c) = s.eqs[s.red.eq[i] as usize].owner { force[c as usize] = force[c as usize].max(pull(i) / top); } }
    let list: Vec<usize> = (0..force.len()).filter(|&c| force[c] > 2e-3).collect();
    let Some(what) = tried.or_else(|| list.iter().rev().find(|&&c| broken[c]).or(list.last()).copied()) else { return Quarrel::default() };
    Quarrel { by: list, what: Some(what), far: broken.iter().filter(|b| **b).count() == 1, flat: None }
}

/// A copy with only these constraints.
fn with(sk: &Sketch, list: &[usize]) -> Sketch {
    let mut t = sk.clone();
    t.cons = list.iter().map(|&k| sk.cons[k].clone()).collect();
    t
}

/// Leaves out whatever is not needed for them to clash, first many at once, in the end one by one.
fn thin(mut list: Vec<usize>, clash: impl Fn(&[usize]) -> bool) -> Vec<usize> {
    let mut n = list.len();
    while n > 1 {
        n = n.div_ceil(2);
        let mut i = 0;
        while i < list.len() {
            let mut rest = list.clone();
            rest.drain(i..(i + n).min(list.len()));
            if clash(&rest) { list = rest; } else { i += n; }
        }
    }
    list
}

/// Makes sure that those who are named do it all by themselves. How they were found leaves room for error: some only count once things
/// move, and what cannot be solved with some constraints sometimes can with a few more. `tried` is the one it is about, or else it is
/// about the whole sketch. `alone` asks whether these constraints do it, whatever it is.
///
/// `None` if the guess is right. Else those that remain when everything is left out that is not needed.
pub fn enough(sk: &Sketch, by: &[usize], tried: Option<usize>, alone: impl Fn(&Sketch, Option<usize>) -> bool) -> Option<Vec<usize>> {
    let alone = |by: &[usize]| {
        let mut l: Vec<usize> = by.iter().copied().chain(tried).collect();
        l.sort_unstable();
        alone(&with(sk, &l), tried.map(|i| l.partition_point(|&k| k < i)))
    };
    if alone(by) { return None; }
    let live: Vec<usize> = (0..sk.cons.len()).filter(|&k| !sk.cons[k].driven && Some(k) != tried).collect();
    alone(&live).then(|| thin(live, alone))
}

/// Names only those who clash all by themselves. `clash` asks whether these constraints do.
pub fn certain(sk: &Sketch, q: Quarrel, tried: Option<usize>, clash: impl Fn(&Sketch, Option<usize>) -> bool) -> Quarrel {
    let named: Vec<usize> = q.by.iter().copied().chain(q.what).filter(|&k| Some(k) != tried).collect();
    let Some(mut by) = enough(sk, &named, tried, clash) else { return q };
    // the older ones may clash already without the new one: then it is about them
    let what = tried.filter(|_| System::new(&with(sk, &by), &Job::default()).fit).or_else(|| {
        let holds = holding(sk);
        let k = by.iter().rposition(|&k| !holds[k]).or(by.len().checked_sub(1))?;
        Some(by.remove(k))
    });
    Quarrel { by, what, ..q }
}

/// A quarrel in words: about the one that was just tried, if it has to do with it, else about the whole sketch.
pub fn cannot(sk: &Sketch, q: &Quarrel, tried: Option<usize>) -> Refusal {
    let tried = tried.is_some() && q.what == tried;
    let by = || q.by.iter().map(|&i| &sk.cons[i]);
    let clash = by().map(|c| c.id).chain(q.what.filter(|_| !tried).map(|i| sk.cons[i].id)).collect();
    let Some(w) = q.what.and_then(|i| sk.cons.get(i)) else { return Refusal { why: say!("No shape was found that fits all of this."), clash, ..Refusal::default() } };
    let (me, rest) = (|| sk.name_of(w).large(), sk.listed(by()));
    let reach = q.far && w.kind.is_size();
    let why = if let Some(what) = q.flat {
        let gone = match what {
            crate::solve::TIGHT => say!("A curve is too tight for this distance."),
            "line" => say!("The line would shrink to nothing."),
            "circle" => say!("The circle would shrink to nothing."),
            "arc" => say!("The arc would shrink to nothing."),
            "ellipse" => say!("The ellipse would shrink to nothing."),
            _ => say!("The curve would shrink to nothing."),
        };
        if q.by.is_empty() { gone } else { say!("This does not fit with {rest}.").then(gone, " ") }
    } else if q.by.is_empty() {
        if tried { say!("This is not possible here.") } else { say!("{} is not possible here.", me()) }
    } else if reach && q.by.len() > 4 {
        if tried { say!("This is out of reach with the other sizes.") } else { say!("{} is out of reach with the other sizes. Change or remove one of them.", me()) }
    } else if !tried {
        say!("These do not fit together: {}. Change or remove one of them.", sk.listed(by().chain([w])))
    } else if reach {
        say!("This is out of reach with {rest}.")
    } else {
        say!("This does not fit with {rest}.")
    };
    Refusal { why, clash, ..Refusal::default() }
}

/// A sketch as far as it can hold.
pub struct View {
    pub system: System,
    /// The constraints that are in, if some had to stay out.
    pub only: Option<Vec<bool>>,
    pub clash: Option<Refusal>,
}

/// With a clash, the constraints that ask for too much stay out.
pub fn view(sk: &Sketch) -> View {
    let mut v = View { system: System::new(sk, &Job::default()), only: None, clash: None };
    for _ in 0..4 {
        if v.system.fit { break; }
        let mut q = quarrel(sk, v.only.as_deref(), None);
        if v.clash.is_none() {
            q = certain(sk, q, None, |t, _| !System::new(t, &Job::default()).fit);
            v.clash = Some(cannot(sk, &q, None));
        }
        let set = v.only.get_or_insert_with(|| vec![true; sk.cons.len()]);
        let Some(what) = q.what else { break };
        set[what] = false;
        v.system.ready(sk, &Job { only: v.only.as_deref(), ..Job::default() });
    }
    v
}

//! Faces that lean: a ball goes over them in rows, a pointed tool along the straight edges.
use crate::form::{Lies, Part, mm};
use crate::tools::{Kind, Run, TIP, Tool};
use crate::way::{Trail, far};
use app_print::Watch;
use app_print::area::{U, offset};
use rayon::prelude::*;

/// An edge at 45° that goes along a rim of one height.
pub struct Bevel { pub tri: Vec<u32>, pub low: f64, pub high: f64, /** Around a hole: its middle and radius below. */ pub round: Option<([f64; 2], f64)> }

/// All edges that a mill of 90° makes.
pub fn bevels(p: &Part) -> Vec<Bevel> {
    let mut by: std::collections::BTreeMap<u32, Vec<u32>> = Default::default();
    for i in 0..p.tri.len() { by.entry(p.face[i]).or_default().push(i as u32); }
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let mut l = vec![];
    for (_, t) in by {
        if t.iter().any(|i| p.lies[*i as usize] != Lies::Slope || (p.n[*i as usize][2] - s).abs() > 0.012) { continue; }
        let z = |f: fn(f64, f64) -> f64, s| t.iter().flat_map(|i| p.t(*i as usize)).map(|q| q[2]).fold(s, f);
        let (low, high) = (z(f64::min, f64::INFINITY), z(f64::max, f64::NEG_INFINITY));
        // a wide one is a face like any other
        if high - low > 4.0 || high - low < 0.02 { continue; }
        // its border runs along one of two heights or down the slope, also slanting as at a mitre. What lies inside may be cut into any triangles
        let at = |k: u32| p.p[k as usize].map(|v| (v * U).round() as i64);
        let own: std::collections::HashSet<[[i64; 3]; 2]> = t.iter().flat_map(|i| { let q = p.tri[*i as usize].map(at); [[q[0], q[1]], [q[1], q[2]], [q[2], q[0]]] }).collect();
        let along = |a: [i64; 3], b: [i64; 3]| { let (a, b) = (a.map(|v| v as f64 / U), b.map(|v| v as f64 / U)); let up = (b[2] - a[2]).abs(); if up < 0.02 { (a[2] - low).min(high - a[2]) < 0.02 } else { up > far([a[0], a[1]], [b[0], b[1]]) * 0.3 } };
        if own.iter().any(|[a, b]| !own.contains(&[*b, *a]) && !along(*a, *b)) { continue; }
        // a cone around a hole
        let round = p.holes.iter().find(|h| (h.top - low).abs() < 0.02 && t.iter().all(|i| { let q = p.t(*i as usize)[0]; let n = p.n[*i as usize]; let v = [q[0] - h.mid[0], q[1] - h.mid[1]]; let d = v[0].hypot(v[1]); d < h.r + (high - low) + 0.05 && (v[0] * n[0] + v[1] * n[1]) < -0.5 * d * s })).map(|h| (h.mid, h.r));
        l.push(Bevel { tri: t, low, high, round });
    }
    l
}

pub fn beveled(p: &Part, t: &mut Trail, tool: &Tool, run: &Run, l: &[Bevel], floor: f64, barred: &(dyn Fn(f64, f64, f64) -> bool + Sync), watch: &Watch) {
    let c = tool.cutter();
    // cones around holes straight down, where the tool is wide enough
    let mut round: Vec<&Bevel> = l.iter().filter(|b| b.round.is_some_and(|(_, r)| r + b.high - b.low <= tool.d / 2.0 - 0.05)).collect();
    crate::plan::order(&mut round, |b| b.round.map_or([0.0; 2], |r| r.0));
    for b in &round {
        let Some((m, r)) = b.round else { continue };
        let z = (b.low - (r - TIP)).max(p.drop(&c, m[0], m[1]).0);
        if barred(m[0], m[1], z) { continue; }
        t.over(m, z);
        t.to([m[0], m[1], z], run.down);
        t.lift();
    }
    let round: Vec<*const Bevel> = round.into_iter().map(std::ptr::from_ref).collect();
    let rest: Vec<&Bevel> = l.iter().filter(|b| !round.contains(&std::ptr::from_ref(*b))).collect();
    let mut lows: Vec<f64> = rest.iter().map(|b| b.low).collect();
    lows.sort_by(|a, b| b.total_cmp(a));
    lows.dedup_by(|a, b| (*a - *b).abs() < 5e-3);
    for low in lows {
        if watch.stopped() { return; }
        let here: Vec<&&Bevel> = rest.iter().filter(|b| (b.low - low).abs() < 6e-3).collect();
        let high = here.iter().map(|b| b.high - b.low).fold(0.0, f64::max);
        // the middle of the edge does the work, if there is room below
        for k in [0.5, 0.25, 0.1, 0.0] {
            let k: f64 = if high + k + TIP > tool.d / 2.0 { (tool.d / 2.0 - TIP - high).max(0.0) } else { k };
            let z = (low - k).max(floor);
            let k = low - z;
            // where the lower rim of the edge is, which is the outline just above it
            let rim = offset(&p.shadow(low + 2e-3), (TIP + k) * U, 20.0);
            let mut ways: Vec<Vec<[f64; 2]>> = vec![];
            for r in &rim {
                // with the material at the right, as with the walls
                let mut q: Vec<[f64; 2]> = r.iter().rev().map(|p| mm(*p)).collect();
                let first = q[0];
                q.push(first);
                let q = fine(&q, 0.4);
                let n = q.len() - 1;
                let on: Vec<bool> = q[..n].par_iter().map(|a| {
                    let (h, tri) = p.drop(&c, a[0], a[1]);
                    // it lies on one of these edges there, and nowhere else
                    h <= z + 0.012 && !barred(a[0], a[1], z) && (tri.is_some_and(|t| here.iter().any(|b| b.tri.contains(&(t as u32)))) || here.iter().any(|b| b.tri.iter().any(|t| near(p, *t as usize, *a, TIP + k + 0.02))))
                }).collect();
                if !on.contains(&true) { continue; }
                match (0..n).find(|i| on[*i] && !on[(i + n - 1) % n]) {
                    None => { let mut o = q.clone(); o.extend_from_slice(&q[1..q.len().min(4)]); ways.push(o); }
                    Some(s) => { let mut now = vec![]; for j in 0..=n { let i = (s + j) % n; if j < n && on[i] { now.push(q[i]); } else { if now.len() > 1 { ways.push(std::mem::take(&mut now)); } now.clear(); } } }
                }
            }
            if ways.is_empty() && k > 0.0 { continue; }
            crate::plan::order(&mut ways, |w| w[0]);
            for w in ways { t.hop(w[0], z); t.to([w[0][0], w[0][1], z], run.down); for q in &w[1..] { t.to([q[0], q[1], z], run.feed); } }
            break;
        }
    }
    t.lift();
}
/// Whether the lower rim of this triangle is about so far from here.
fn near(p: &Part, t: usize, a: [f64; 2], r: f64) -> bool {
    let t = p.t(t);
    (0..3).any(|i| { let (u, v) = (t[i], t[(i + 1) % 3]); let d = [v[0] - u[0], v[1] - u[1]]; let l = d[0] * d[0] + d[1] * d[1]; if l < 1e-12 || (u[2] - v[2]).abs() > 1e-3 { return false; } let k = (((a[0] - u[0]) * d[0] + (a[1] - u[1]) * d[1]) / l).clamp(0.0, 1.0); far([u[0] + d[0] * k, u[1] + d[1] * k], a) <= r })
}
fn fine(l: &[[f64; 2]], step: f64) -> Vec<[f64; 2]> { let mut o = vec![l[0]]; for w in l.windows(2) { let n = (far(w[0], w[1]) / step).ceil().max(1.0) as usize; for k in 1..=n { let t = k as f64 / n as f64; o.push([w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]); } } o }

/// Rows of a ball over everything that leans. The ridges between them are not higher than `ridge`.
#[allow(clippy::too_many_arguments)]
pub fn smooth(p: &Part, t: &mut Trail, tool: &Tool, run: &Run, skip: &[bool], ridge: f64, floor: f64, barred: &(dyn Fn(f64, f64, f64) -> bool + Sync), watch: &Watch) {
    debug_assert_eq!(tool.kind, Kind::Ball);
    let r = tool.d / 2.0;
    let c = tool.cutter();
    let s = (2.0 * (2.0 * r * ridge - ridge * ridge).max(1e-6).sqrt()).clamp(0.03, r);
    // over which ground
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for i in 0..p.tri.len() { if p.lies[i] == Lies::Slope && !skip[i] { for q in p.t(i) { for k in 0..2 { lo[k] = lo[k].min(q[k] - r); hi[k] = hi[k].max(q[k] + r); } } } }
    if lo[0] > hi[0] { return; }
    // along the longer side
    let turn = hi[1] - lo[1] > hi[0] - lo[0];
    let (u, v) = if turn { (1, 0) } else { (0, 1) };
    let at = |a: f64, b: f64| if turn { [b, a] } else { [a, b] };
    // far from all that leans it doesn't matter how high the ball would be
    let around = p.around(r + s, |i| p.lies[i] == Lies::Slope && !skip[i]);
    let look = |a: f64, b: f64| -> (f64, bool) {
        let q = at(a, b);
        if !p.is_near(&around, q[0], q[1]) { return (floor, false); }
        let (z, i) = p.drop(&c, q[0], q[1]);
        let on = i.is_some_and(|i| p.lies[i] == Lies::Slope && !skip[i]);
        let h = z.max(floor);
        (h, on && !barred(q[0], q[1], h))
    };
    let pace = (r / 5.0).clamp(0.08, 0.5);
    let n = ((hi[u] - lo[u]) / pace).ceil().max(1.0) as usize;
    let along = |i: usize| lo[u] + (hi[u] - lo[u]) * i as f64 / n as f64;
    let place = |i: usize, b: f64| look(along(i), b);
    let m = ((hi[v] - lo[v]) / s).ceil().max(1.0) as usize;
    type Row = (f64, Vec<(f64, bool)>);
    let rows: Vec<Row> = (0..=m).into_par_iter().map(|j| { let b = lo[v] + (hi[v] - lo[v]) * j as f64 / m as f64; (b, if watch.stopped() { vec![] } else { (0..=n).map(|i| place(i, b)).collect() }) }).collect();
    if watch.stopped() { return; }
    // where it is steep across the rows, more of them in between
    fn more(a: &Row, b: &Row, s: f64, deep: usize, place: &(dyn Fn(usize, f64) -> (f64, bool) + Sync), out: &mut Vec<Row>) {
        let d = b.0 - a.0;
        let need: Vec<bool> = a.1.iter().zip(&b.1).map(|(p, q)| (p.1 || q.1) && (p.0 - q.0).abs() < 1e6 && d.hypot(p.0 - q.0) > s * 1.35).collect();
        if deep == 0 || !need.contains(&true) { return; }
        // only there, and a little around it. Everywhere else the two rows are close enough, and so is whatever lies between them
        let n = need.len();
        let y = a.0 + d / 2.0;
        let m = (y, (0..n).map(|i| if need[i.saturating_sub(2)..(i + 3).min(n)].contains(&true) { place(i, y) } else { ((a.1[i].0 + b.1[i].0) / 2.0, false) }).collect());
        let mut half = vec![];
        more(a, &m, s, deep - 1, place, &mut half);
        let mut rest = vec![];
        more(&m, b, s, deep - 1, place, &mut rest);
        out.append(&mut half);
        out.push(m);
        out.append(&mut rest);
    }
    let between: Vec<Vec<Row>> = rows.par_windows(2).map(|w| { let mut o = vec![]; if !watch.stopped() { more(&w[0], &w[1], s, 5, &place, &mut o); } o }).collect();
    let mut all: Vec<&Row> = vec![];
    for (i, r) in rows.iter().enumerate() { all.push(r); if let Some(b) = between.get(i) { all.extend(b); } }
    // stretches that are on the faces, cut finely enough
    struct Run1 { b: f64, l: Vec<[f64; 3]> }
    let mut runs: Vec<Run1> = all.par_iter().flat_map_iter(|(b, l)| {
        let mut o = vec![];
        let mut i = 0;
        while i < l.len() {
            if !l[i].1 { i += 1; continue; }
            let mut j = i;
            while j + 1 < l.len() && l[j + 1].1 { j += 1; }
            let mut w = vec![];
            for k in i..=j { let q = at(along(k), *b); w.push([q[0], q[1], l[k].0]); }
            if w.len() == 1 { let e = [0.3, -0.3].iter().map(|k| along(i) + pace * k).find(|a| look(*a, *b).1); if let Some(e) = e { let q = at(e, *b); w.push([q[0], q[1], look(e, *b).0]); } else { i = j + 1; continue; } }
            let mut f = vec![w[0]];
            for k in 1..w.len() { split(p, &c, barred, floor, w[k - 1], w[k], 5, &mut f); }
            o.push(Run1 { b: *b, l: f });
            i = j + 1;
        }
        o
    }).collect();
    if runs.is_empty() || watch.stopped() { return; }
    // from each to the nearest end, to and fro
    let mut left: std::collections::BTreeMap<i64, Vec<Run1>> = Default::default();
    for r in runs.drain(..) { left.entry((r.b * 1e4).round() as i64).or_default().push(r); }
    let mut count: usize = left.values().map(Vec::len).sum();
    while count > 0 {
        if watch.stopped() { return; }
        let here = t.at.map(|a| [a[0], a[1]]);
        let mut best: Option<(f64, i64, usize, bool)> = None;
        if let Some(h) = here {
            let hb = (h[v] * 1e4).round() as i64;
            let mut up = left.range(hb..);
            let mut dn = left.range(..hb).rev();
            let (mut a, mut b) = (up.next(), dn.next());
            loop {
                let da = a.map_or(f64::INFINITY, |q| (*q.0 - hb) as f64 / 1e4);
                let db = b.map_or(f64::INFINITY, |q| (hb - *q.0) as f64 / 1e4);
                if da.min(db) > best.map_or(f64::INFINITY, |b| b.0) || da.min(db) == f64::INFINITY { break; }
                let q = if da <= db { let q = a; a = up.next(); q } else { let q = b; b = dn.next(); q };
                let Some((k, l)) = q else { break };
                for (i, r) in l.iter().enumerate() { for (e, p) in [(false, r.l[0]), (true, r.l[r.l.len() - 1])] { let d = far(h, [p[0], p[1]]); if best.is_none_or(|b| d < b.0) { best = Some((d, *k, i, e)); } } }
            }
        } else if let Some((k, _)) = left.iter().next() { best = Some((0.0, *k, 0, false)); }
        let Some((_, k, i, e)) = best else { break };
        let Some(l) = left.get_mut(&k) else { break };
        let mut w = l.swap_remove(i).l;
        if l.is_empty() { left.remove(&k); }
        count -= 1;
        if e { w.reverse(); }
        // straight over to it, along the part, if it is near
        let linked = t.at.is_some_and(|a| { let d = far([a[0], a[1]], [w[0][0], w[0][1]]); d <= (4.0 * s).max(1.0) && (a[2] - w[0][2]).abs() < r && {
            let mut l = vec![a];
            let n = (d / 0.1).ceil().max(1.0) as usize;
            for j in 1..n { let k = j as f64 / n as f64; let q = [a[0] + (w[0][0] - a[0]) * k, a[1] + (w[0][1] - a[1]) * k]; let z = p.drop(&c, q[0], q[1]).0.max(floor); if barred(q[0], q[1], z) { return false; } l.push([q[0], q[1], z.max(a[2] + (w[0][2] - a[2]) * k)]); }
            // it may not run deep into what is still there
            let ok = l.iter().all(|q| t.block.highest(q[0], q[1], r * 0.5) < q[2] + 1.5 * r);
            if ok { l.push(w[0]); let mut f = vec![a]; for k in l.windows(2) { split(p, &c, barred, floor, k[0], k[1], 5, &mut f); } for q in &f[1..] { t.to(*q, run.feed); } }
            ok
        } });
        if !linked { t.hop([w[0][0], w[0][1]], w[0][2]); t.to(w[0], run.down); }
        for q in &w { t.to(*q, run.feed); }
    }
    t.lift();
}
/// More places between two, where the straight way would leave the part or cut into it.
fn split(p: &Part, c: &crate::cutter::Cutter, barred: &(dyn Fn(f64, f64, f64) -> bool + Sync), floor: f64, a: [f64; 3], b: [f64; 3], deep: usize, out: &mut Vec<[f64; 3]>) {
    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let z = p.drop(c, m[0], m[1]).0.max(floor);
    let way = (a[2] + b[2]) / 2.0;
    // a gap between the two that the holder or the shank can't follow into is passed over
    let shut = z < way - 0.003 && barred(m[0], m[1], z);
    let z = if shut { way } else { z };
    if deep > 0 && (shut || (z - way).abs() > 0.003) { let m = [m[0], m[1], z]; split(p, c, barred, floor, a, m, deep - 1, out); split(p, c, barred, floor, m, b, deep - 1, out); } else { out.push(b); }
}

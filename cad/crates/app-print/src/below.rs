//! What a layer rests on: overhangs, bridges, supports, and which part of a layer has to be solid.
use crate::area::{Area, Ring, U, box_of, has, islands, lack, offset, open, or, size, sub, total};
use crate::fill::{P2, dist, hatch, thin, points};
use crate::settings::{Kind, Settings, pitch};
use crate::walls::{Bench, Run};
use crate::work::Watch;
use rayon::prelude::*;
use std::f64::consts::PI;
use std::sync::Arc;

/// A place that can be printed freely across from one side to the other. Lengths in mm.
pub struct Bridge { pub l: Area, pub ang: f64, pub len: f64, pub at: P2 }
/// What of a layer the one below does not carry.
#[derive(Default)]
pub struct Over { /** Too far out for the angle. */ pub ring: Area, /** More than half a strand out. */ pub loose: Area, pub bridges: Vec<Bridge> }

/// The longest bridge that is printed without support when support is on, mm.
const BRIDGE: f64 = 12.0;

/// `up` = from the middle of the lower layer to that of the upper one. What leans exactly as far as it may is not too far.
pub fn over(a: &[Ring], b: &[Ring], up: f64, o: &Settings) -> Over {
    let bare = sub(a, b);
    if bare.is_empty() { return Over::default(); }
    let ring = sub(a, &offset(b, (up * o.angle.to_radians().tan() + 0.005) * U, 100.0));
    let loose = sub(a, &offset(b, o.width * U * 0.55, 100.0));
    if ring.is_empty() && loose.is_empty() { return Over::default(); }
    let bridges = islands(&open(&bare, 0.3 * U, 100.0)).into_iter().filter(|q| total(q) > 2.0 * U * U).filter_map(|q| span(q, b)).filter(|s| s.len <= BRIDGE || !o.support).collect();
    Over { ring, loose, bridges }
}
/// Can this patch be bridged? Tries directions and looks for solid ground at both ends of every line.
fn span(l: Area, below: &[Ring]) -> Option<Bridge> {
    let mut best: Option<(f64, f64, f64, f64)> = None;
    for k in 0..12 {
        let ang = k as f64 * PI / 12.0;
        let (s, c) = ang.sin_cos();
        let (s, c) = (s * 0.4 * U, c * 0.4 * U);
        let (mut held, mut all, mut len) = (0.0, 0.0, 0.0f64);
        for q in hatch(&l, ang, 0.8 * U, 0.5, 0.0) {
            let (p, r) = (q.p[0], q.p[1]);
            let d = dist(p, r);
            all += d;
            if has(below, p[0] - c, p[1] - s) && has(below, r[0] + c, r[1] + s) { held += d; len = len.max(d); }
        }
        if all == 0.0 { continue; }
        let (f, len) = (held / all, len / U);
        let v = f - len * 0.004;
        if best.is_none_or(|b| v > b.0) { best = Some((v, f, ang, len)); }
    }
    let (_, held, ang, len) = best?;
    if held < 0.9 { return None; }
    let b = box_of(&l);
    Some(Bridge { ang, len, at: [(b[0] + b[2]) as f64 / 2.0 / U, (b[1] + b[3]) as f64 / 2.0 / U], l })
}

/// A piece of support and its number.
pub type Under = Option<(usize, Arc<Area>)>;
/// How many layers stay empty between support and part, so that it comes off.
fn free(o: &Settings) -> usize { (0.2 / o.layer).round().max(1.0) as usize }

/// Everything that hangs too far is carried down until it meets the part or the plate.
pub fn supports(n: usize, gid: &[usize], shapes: &[Area], oid: &[Option<usize>], overs: &[Over], o: &Settings, watch: &Watch) -> Vec<Under> {
    let air = free(o);
    let hangs: Vec<Area> = overs.par_iter().map(|v| if v.bridges.is_empty() { v.ring.clone() } else { let b: Vec<Area> = v.bridges.iter().map(|b| offset(&b.l, 0.4 * U, 50.0)).collect(); sub(&v.ring, &or(&b.iter().map(|b| b.as_slice()).collect::<Vec<_>>())) }).collect();
    // what is still in the air at each layer; the same as in the layer above as long as neither it nor the part changes
    let mut states: Vec<(Arc<Area>, usize, usize)> = vec![];
    let mut at: Vec<Option<usize>> = vec![None; n];
    let mut a: Arc<Area> = Arc::new(vec![]);
    for i in (0..n.saturating_sub(1)).rev() {
        if watch.stopped() { return vec![None; n]; }
        let mut new = i + 2 >= n || gid[i] != gid[i + 1];
        if let Some(v) = oid.get(i + 1 + air).copied().flatten() && !hangs[v].is_empty() {
            // one or two layers on the plate help only below something wide, not below the start of a round
            let h = if i < 2 { open(&hangs[v], 1.5 * U, 200.0) } else { hangs[v].clone() };
            if !h.is_empty() { a = Arc::new(or(&[&a, &h])); new = true; }
        }
        if a.is_empty() { continue; }
        if new { let s = sub(&a, &shapes[gid[i]]); a = Arc::new(s); if a.is_empty() { continue; } }
        // it does not touch the part it stands on either
        let floor = if i > 0 { gid[i - 1] } else { gid[i] };
        match states.last() { Some(s) if !new && Arc::ptr_eq(&s.0, &a) && s.1 == gid[i] && s.2 == floor => {} _ => states.push((a.clone(), gid[i], floor)) }
        at[i] = Some(states.len() - 1);
    }
    let gap = 0.3 * U + o.width * U / 2.0;
    let made: Vec<Arc<Area>> = states.par_iter().map(|(a, g, f)| {
        if watch.stopped() { return Arc::new(vec![]); }
        let mut r = sub(&offset(a, 0.5 * U, 200.0), &offset(&shapes[*g], gap, 200.0));
        if f != g { r = sub(&r, &shapes[*f]); }
        Arc::new(open(&r, 0.75 * U, 200.0))
    }).collect();
    at.into_iter().map(|s| s.filter(|s| !made[*s].is_empty()).map(|s| (s, made[s].clone()))).collect()
}
/// How many layers of support still come above each.
pub fn reach_up(u: &[Under]) -> Vec<usize> { let mut r = vec![0; u.len()]; for i in (0..u.len().saturating_sub(1)).rev() { if u[i].is_some() && u[i + 1].is_some() { r[i] = r[i + 1] + 1; } } r }

/// Splits the room inside the walls: solid where one of the layers near it leaves it open, the rest is filled loosely.
pub fn share(q: &[Ring], near: &[&[Ring]], sp: f64) -> (Area, Area) {
    let s = if near.is_empty() { vec![] } else { offset(&lack(q, near), -0.2 * U, 200.0) };
    if s.is_empty() { return (vec![], q.to_vec()); }
    let mut o = open(&sub(q, &offset(&s, 0.2 * U + 2.5 * sp, 200.0)), 0.6 * U, 200.0);
    o.retain(|r| { let s = size(r); s < 0.0 || s > 6.0 * U * U });
    if o.is_empty() { return (q.to_vec(), vec![]); }
    let f = sub(q, &o);
    // the filling ends beside the solid lines, not on them
    let o = sub(&o, &offset(&f, 0.75 * sp, 200.0));
    (f, o)
}

/// Loops around the part on the first layer.
pub fn brim(l: &[Ring], o: &Settings) -> Vec<Arc<Run>> {
    if o.brim <= 0.0 { return vec![]; }
    let l: Area = l.iter().filter(|r| size(r) > 0.0).cloned().collect();
    let (sp, b) = (pitch(o.width, o.first) * U, Bench { o, first: true });
    let n = (o.brim * U / sp).round().max(1.0) as usize;
    (0..n).rev().flat_map(|k| offset(&l, o.width * U / 2.0 + (k as f64 + 0.15) * sp, 200.0)).filter(|r| size(r) > 0.0).map(|r| Arc::new(b.run(Kind::Brim, &thin(&points(&r), true, 100.0), true))).collect()
}

/// Whether the straight way from one place to another stays inside the outline. Both are in mm.
pub fn within(l: &[Ring], a: [f32; 2], b: [f32; 2]) -> bool {
    let (a, b) = (a.map(|v| v as f64 * U), b.map(|v| v as f64 * U));
    let d = [b[0] - a[0], b[1] - a[1]];
    let of = |p: P2| d[0] * (p[1] - a[1]) - d[1] * (p[0] - a[0]) >= 0.0;
    l.iter().all(|r| {
        let mut p = r[r.len() - 1].map(|v| v as f64);
        r.iter().all(|q| {
            let q = q.map(|v| v as f64);
            let hit = of(p) != of(q) && { let e = [q[0] - p[0], q[1] - p[1]]; let g = |v: P2| e[0] * (v[1] - p[1]) - e[1] * (v[0] - p[0]) >= 0.0; g(a) != g(b) };
            p = q;
            !hit
        })
    })
}

//! What a layer rests on: overhangs, bridges, supports, and which part of a layer has to be solid.
use crate::area::{Area, and, Ring, U, box_of, has, islands, lack, offset, open, or, size, sub, total};
use crate::fill::{P2, dist, hatch, thin, points};
use crate::settings::{Kind, Settings, pitch};
use crate::walls::{Bench, Run, Start};
use crate::work::Watch;
use rayon::prelude::*;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::Arc;

/// A place that can be printed freely across from one side to the other. Lengths in mm.
pub struct Bridge { pub l: Area, pub ang: f64, pub len: f64, pub at: P2 }
/// What of a layer the one below does not carry.
#[derive(Default)]
pub struct Over { /** Walls inside of bridges that go round a corner: nothing holds them but what stands below. */ pub rims: Area, /** Too far out for the angle. */ pub ring: Area, /** More than half a strand out. */ pub loose: Area, pub bridges: Vec<Bridge> }

/// The longest bridge that is printed without support when support is on, mm.
const BRIDGE: f64 = 12.0;

/// `up` = from the middle of the lower layer to that of the upper one. What leans exactly as far as it may is not too far.
pub fn over(a: &[Ring], b: &[Ring], up: f64, o: &Settings) -> Over {
    let bare = sub(a, b);
    if bare.is_empty() { return Over::default(); }
    let ring = sub(a, &offset(b, (up * o.angle.to_radians().tan() + 0.005) * U, 100.0));
    let loose = sub(a, &offset(b, o.width * U * 0.55, 100.0));
    if ring.is_empty() && loose.is_empty() { return Over::default(); }
    let bridges: Vec<Bridge> = islands(&open(&bare, 0.3 * U, 100.0)).into_iter().filter(|q| total(q) > 2.0 * U * U).filter_map(|q| span(q, b)).filter(|s| s.len <= BRIDGE || !o.support).collect();
    let rims = if o.support { rims(a, &bridges, o) } else { vec![] };
    Over { rims, ring, loose, bridges }
}
/// A bridge holds strands that go straight from one side to the other. The wall of a hole in it, or one that bends, has nothing to lie on.
fn rims(a: &[Ring], bridges: &[Bridge], o: &Settings) -> Area {
    let mut out: Vec<Area> = vec![];
    if bridges.is_empty() { return vec![]; }
    let wall = offset(a, -o.width * U / 2.0, 100.0);
    for b in bridges {
        let (near, x) = (offset(&b.l, -0.1 * U, 50.0), box_of(&b.l).map(|v| v as f64));
        let inside = |p: P2| p[0] > x[0] && p[0] < x[2] && p[1] > x[1] && p[1] < x[3] && has(&near, p[0], p[1]);
        for r in &wall {
            // places along the wall, 0.3 mm apart, and whether they hang
            let p: Vec<P2> = (0..r.len()).flat_map(|i| { let (p, q) = (r[i].map(|v| v as f64), r[(i + 1) % r.len()].map(|v| v as f64)); let n = (dist(p, q) / (0.3 * U)).ceil().max(1.0) as usize; (0..n).map(move |k| { let t = k as f64 / n as f64; [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t] }) }).collect();
            let mut hang: Vec<bool> = p.iter().map(|q| inside(*q)).collect();
            if !hang.iter().any(|h| *h) { continue; }
            let mut p = p;
            let whole = hang.iter().all(|h| *h);
            if let Some(k) = hang.iter().position(|h| !*h) { hang.rotate_left(k); p.rotate_left(k); }
            let n = p.len();
            let mut i = 0;
            while i < n {
                if !hang[i] { i += 1; continue; }
                let mut j = i;
                while j < n && hang[j] { j += 1; }
                let s = &p[i..j];
                let long: f64 = s.windows(2).map(|w| dist(w[0], w[1])).sum();
                if whole || long > 1.2 * U && dist(s[0], s[s.len() - 1]) < 0.985 * long { out.push(strip(s, whole, (0.35 + (o.walls - 1) as f64 * pitch(o.width, o.layer)) * U)); }
                i = j;
            }
        }
    }
    if out.is_empty() { return vec![]; }
    and(&or(&out.iter().map(|l| l.as_slice()).collect::<Vec<_>>()), a)
}
/// A band around a line, so far to both sides.
fn strip(p: &[P2], closed: bool, d: f64) -> Area {
    let p = thin(p, closed, 300.0);
    let m = p.len();
    let l: Vec<Area> = (0..if closed { m } else { m.saturating_sub(1) }).map(|i| { let (a, b) = (p[i], p[(i + 1) % m]); let l = dist(a, b).max(1.0); let u = [(b[0] - a[0]) / l * d, (b[1] - a[1]) / l * d]; vec![[[a[0] - u[0] + u[1], a[1] - u[1] - u[0]], [b[0] + u[0] + u[1], b[1] + u[1] - u[0]], [b[0] + u[0] - u[1], b[1] + u[1] + u[0]], [a[0] - u[0] - u[1], a[1] - u[1] + u[0]]].map(|q| q.map(|v| v.round() as i64)).to_vec()] }).collect();
    or(&l.iter().map(|l| l.as_slice()).collect::<Vec<_>>())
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

/// An outline without what is thinner than twice the half.
pub fn stout(l: &[Ring], half: f64) -> Area { let mut n = sub(l, &offset(&open(l, half, 20.0), 60.0, 20.0)); n.retain(|r| size(r) < 0.0 || size(r) > 0.01 * U * U); if n.is_empty() { l.to_vec() } else { sub(l, &n) } }

/// A piece of support and its number.
pub type Under = Option<(usize, Arc<Area>)>;

/// What has to be held from below.
pub fn held(v: &Over) -> Area {
    if v.bridges.is_empty() { return v.ring.clone(); }
    let b: Vec<Area> = v.bridges.iter().map(|b| offset(&b.l, 0.4 * U, 50.0)).collect();
    let l = sub(&v.ring, &or(&b.iter().map(|b| b.as_slice()).collect::<Vec<_>>()));
    if v.rims.is_empty() { l } else { or(&[&l, &v.rims]) }
}
/// Everything that hangs too far is carried down until it meets the part or the plate.
/// `ends` = the layers that are held by support that ends at each layer, `hangs` = what of each layer has to be held.
pub fn supports<'a>(n: usize, gid: &[usize], shapes: &(dyn Fn(usize) -> &'a Area + Sync), ends: &[Vec<usize>], hangs: &[Option<Arc<Area>>], o: &Settings, watch: &Watch) -> Vec<Under> {
    // what is still in the air at each layer; the same as in the layer above as long as neither it nor the part changes
    let mut states: Vec<(Arc<Area>, usize, usize)> = vec![];
    let mut at: Vec<Option<usize>> = vec![None; n];
    let mut a: Arc<Area> = Arc::new(vec![]);
    for i in (0..n.saturating_sub(1)).rev() {
        if watch.stopped() { return vec![None; n]; }
        let mut new = i + 2 >= n || gid[i] != gid[i + 1];
        for h in ends[i].iter().filter_map(|j| hangs[*j].as_ref()) {
            // on the plate nothing is put under a mere line
            let h = if i < 2 { open(h, 0.05 * U, 200.0) } else { h.to_vec() };
            if !h.is_empty() { a = Arc::new(or(&[&a, &h])); new = true; }
        }
        if a.is_empty() { continue; }
        if new { let s = sub(&a, shapes(gid[i])); a = Arc::new(s); if a.is_empty() { continue; } }
        // it does not touch the part it stands on either
        let floor = if i > 0 { gid[i - 1] } else { gid[i] };
        match states.last() { Some(s) if !new && Arc::ptr_eq(&s.0, &a) && s.1 == gid[i] && s.2 == floor => {} _ => states.push((a.clone(), gid[i], floor)) }
        at[i] = Some(states.len() - 1);
    }
    let gap = 0.2 * U + o.width * U / 2.0;
    let made: Vec<Arc<Area>> = states.par_iter().map(|(a, g, f)| {
        if watch.stopped() { return Arc::new(vec![]); }
        let mut r = sub(&offset(a, 0.5 * U, 200.0), &offset(shapes(*g), gap, 200.0));
        if f != g { r = sub(&r, shapes(*f)); }
        Arc::new(open(&r, 0.12 * U, 200.0))
    }).collect();
    at.into_iter().map(|s| s.filter(|s| !made[*s].is_empty()).map(|s| (s, made[s].clone()))).collect()
}
/// Where support ends right above, so that its strands have to lie close there, and where it goes on.
pub fn lids(u: &[Under], all: &mut Vec<(Area, Area)>) -> Vec<Option<usize>> {
    let mut no: HashMap<[usize; 3], usize> = HashMap::new();
    let (mut keys, n) = (vec![], u.len());
    let at = |i: usize| u.get(i).and_then(|s| s.as_ref()).map_or(usize::MAX, |s| s.0);
    let out = (0..n).map(|i| u[i].as_ref().map(|s| *no.entry([s.0, at(i + 1), at(i + 2)]).or_insert_with(|| { keys.push(i); keys.len() - 1 }))).collect();
    *all = keys.par_iter().map(|i| {
        let (Some(s), up) = (&u[*i], [1, 2].map(|k| u.get(i + k).and_then(|s| s.as_ref()).map(|s| s.1.as_slice()))) else { return (vec![], vec![]) };
        let [Some(a), Some(b)] = up else { return (s.1.to_vec(), vec![]) };
        let top = open(&lack(&s.1, &[a, b]), 0.1 * U, 100.0);
        if top.is_empty() { return (vec![], s.1.to_vec()); }
        let top = and(&offset(&top, 0.6 * U, 200.0), &s.1);
        let rest = open(&sub(&s.1, &top), 0.3 * U, 200.0);
        (top, rest)
    }).collect();
    out
}

/// Splits the room inside the walls: solid where one of the layers near it leaves it open, and below the walls of the next one. The rest is filled loosely.
pub fn share(q: &[Ring], near: &[&[Ring]], walls: &[Ring], sp: f64) -> (Area, Area) {
    let mut s = if near.is_empty() { vec![] } else { offset(&lack(q, near), -0.2 * U, 200.0) };
    let w = open(walls, 0.06 * U, 100.0);
    if !w.is_empty() { s = or(&[&s, &w]); }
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
    let (sp, b) = (pitch(o.width, o.first) * U, Bench { o, first: true, h: o.first, seam: Start::Hidden });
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

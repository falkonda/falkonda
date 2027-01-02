//! From the part and its question to the sum: a grid through the part, the flat walls that can be cut, and what has to stay.
use crate::grow::{Boxes, Field, Held, Pull, Setup};
use crate::line::{Drawn, Loop, Q, Sheet, area, far, fit, inside, mirrored, plain};
use crate::multi::even;
use crate::{Made, No, Wish};
use app_doc::Face;
use app_doc::steps::On;
use app_solve::cells::{P, Skin, dot, sub};
use app_trial::{Ask, Body};
use kern_math::{Frame, Vec3};
use kern_occt::show::{ShownFace, Sits};
use rayon::prelude::*;

/// A flat wall of the part that can be cut straight through, or a slice of it.
#[derive(Clone, Debug)]
pub struct Wall {
    pub axis: usize,
    /// From where to where it goes along that axis.
    pub lo: f64, pub hi: f64,
    /// Where the cut is drawn, and the way of the drawing.
    pub on: On, pub frame: Frame,
    /// Nothing else lies behind it, so it can be cut through whatever its thickness is.
    pub open: bool,
    /// How far the cut goes, if it leaves a floor.
    pub deep: Option<f64>,
}

pub struct Plan {
    pub set: Setup,
    pub walls: Vec<Wall>,
    /// For each field and column how far outside of what must stay it is, mm.
    pub near: Vec<Vec<f64>>,
    pub wall: f64, pub corner: f64,
    /// How many pulls are those that were asked for; what comes after them only keeps things together.
    pub asked: usize,
    /// For each wall the pads around the holes that stay: the middle across its axis, and the radius.
    pub pads: Vec<Vec<(Q, f64)>>,
}

/// How much of each box is inside, from 4 x 4 lines through each.
pub fn filled(skin: &Skin, from: P, h: P, n: [usize; 3]) -> Vec<f64> {
    const S: usize = 4;
    let mut hits: Vec<Vec<(f64, f64)>> = vec![vec![]; n[0] * n[1] * S * S];
    for t in 0..skin.tri.len() {
        let c = skin.corners(t).map(|p| -> P { std::array::from_fn(|k| (p[k] - from[k]) / h[k]) });
        let up = (c[1][0] - c[0][0]) * (c[2][1] - c[0][1]) - (c[2][0] - c[0][0]) * (c[1][1] - c[0][1]);
        if up.abs() < 1e-14 { continue; }
        let lim = |k: usize| { let (a, b) = c.iter().fold((f64::MAX, f64::MIN), |r, p| (r.0.min(p[k]), r.1.max(p[k]))); let m = (n[k] * S) as f64; (((a * S as f64 - 0.5).ceil().max(0.0)) as usize, ((b * S as f64 + 0.5).ceil().clamp(0.0, m)) as usize) };
        let (x, y) = (lim(0), lim(1));
        for j in y.0..y.1 { for i in x.0..x.1 {
            // a hair beside the middle, so that no edge is met
            let p = [(i as f64 + 0.5 + 1.37e-4) / S as f64, (j as f64 + 0.5 + 0.83e-4) / S as f64];
            let u = ((p[0] - c[0][0]) * (c[2][1] - c[0][1]) - (c[2][0] - c[0][0]) * (p[1] - c[0][1])) / up;
            let v = ((c[1][0] - c[0][0]) * (p[1] - c[0][1]) - (p[0] - c[0][0]) * (c[1][1] - c[0][1])) / up;
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 { hits[i + n[0] * S * j].push((c[0][2] + u * (c[1][2] - c[0][2]) + v * (c[2][2] - c[0][2]), up.signum())); }
        } }
    }
    let mut out = vec![0.0; n[0] * n[1] * n[2]];
    for (i, l) in hits.iter_mut().enumerate() {
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (x, y) = (i % (n[0] * S) / S, i / (n[0] * S) / S);
        // going up, a face that looks down is the way in
        let (mut deep, mut from) = (0i32, 0.0);
        for (z, s) in l.iter() {
            let was = deep;
            deep += if *s < 0.0 { 1 } else { -1 };
            if was <= 0 && deep > 0 { from = *z; }
            if was > 0 && deep <= 0 { let (a, b) = (from.clamp(0.0, n[2] as f64), z.clamp(0.0, n[2] as f64)); for k in a.floor() as usize..(b.ceil() as usize).min(n[2]) { out[x + n[0] * (y + n[1] * k)] += (b.min(k as f64 + 1.0) - a.max(k as f64)).max(0.0) / (S * S) as f64; } }
        }
    }
    for v in &mut out { *v = if *v < 0.02 { 0.0 } else if *v > 0.995 { 1.0 } else { *v }; }
    out
}

fn vec(p: P) -> Vec3 { Vec3::new(p[0], p[1], p[2]) }
fn along(n: Vec3) -> Option<(usize, bool)> { let v = [n.x, n.y, n.z]; (0..3).find(|a| v[*a].abs() > 1.0 - 1e-7).map(|a| (a, v[a] > 0.0)) }

/// The flat walls between two faces that look away from each other: along which axis, from where to where, and the faces on both ends.
struct Slab { axis: usize, lo: f64, hi: f64, ends: [usize; 2], /** The smaller and the larger one. */ areas: [f64; 2] }
fn slabs(body: &Body, seen: &[ShownFace], skin: &Skin) -> Vec<Slab> {
    let size = { let (a, b) = skin.bounds(); let d = sub(b, a); dot(d, d).sqrt() };
    let mut ends: Vec<(usize, bool, f64, f64, usize)> = vec![];
    for (i, f) in seen.iter().enumerate().take(body.faces.len()) {
        let Sits::Plane { o, n } = f.sits else { continue };
        let Some((a, up)) = along(n) else { continue };
        ends.push((a, up, [o.x, o.y, o.z][a], skin.area(&[i as u32]), i));
    }
    let mut out = vec![];
    for a in 0..3 {
        // faces at one height count together
        let mut at: Vec<(bool, f64, f64, usize, f64)> = vec![];
        for e in ends.iter().filter(|e| e.0 == a) { match at.iter_mut().find(|q| q.0 == e.1 && (q.1 - e.2).abs() < 1e-5 * size) { Some(q) => { q.2 += e.3; if e.3 > q.4 { q.3 = e.4; q.4 = e.3; } } None => at.push((e.1, e.2, e.3, e.4, e.3)) } }
        for lo in at.iter().filter(|q| !q.0) { for hi in at.iter().filter(|q| q.0 && q.1 > lo.1 + 1e-4 * size) { out.push(Slab { axis: a, lo: lo.1, hi: hi.1, ends: [lo.3, hi.3], areas: [lo.2.min(hi.2), lo.2.max(hi.2)] }); } }
    }
    out
}

impl Plan {
    /// `asks` has one question for each load case, all about the same single body, whose faces lie as `seen`.
    pub fn new(asks: &[Ask], seen: &[ShownFace], wish: &Wish, cells: f64) -> Result<Plan, No> {
        let ask = asks.first().ok_or(No::Nothing)?;
        let [body] = &ask.bodies[..] else { return Err(No::Many) };
        let skin = body.skin();
        let (a, b) = skin.bounds();
        let volume = skin.volume().abs();
        if volume <= 0.0 { return Err(No::Nothing); }
        let slabs = slabs(body, seen, &skin);
        // one plate and nothing else: one layer of boxes is enough, and there are more of them across
        let plate = slabs.iter().filter(|s| { let foot: f64 = Boxes::across(s.axis).iter().map(|c| b[*c] - a[*c]).product(); let t = s.hi - s.lo; s.areas[0] * t > 0.85 * volume && s.areas[0] > 0.9 * s.areas[1] && s.lo - a[s.axis] < 1e-6 && b[s.axis] - s.hi < 1e-6 && (s.hi - s.lo) < 0.35 * foot.sqrt() }).min_by(|p, q| (p.hi - p.lo).total_cmp(&(q.hi - q.lo)));
        let mut h = [(volume / cells).cbrt(); 3];
        if let Some(s) = plate { h = [(volume / (s.hi - s.lo) / (cells * 0.4)).sqrt(); 3]; h[s.axis] = s.hi - s.lo; }
        let mut n = [1usize; 3];
        for c in 0..3 { let k = ((b[c] - a[c]) / h[c] - 0.02).ceil().max(1.0); if plate.is_none_or(|s| s.axis != c) { h[c] = (b[c] - a[c]) / k; } n[c] = even(k as usize); }
        // as much room on both sides, so that what is alike on both stays so
        let from: P = std::array::from_fn(|c| (a[c] + b[c]) / 2.0 - n[c] as f64 * h[c] / 2.0);
        let boxes = Boxes { from, h, n, fill: filled(&skin, from, h, n) };
        let flat = (0..3).filter(|c| plate.is_none_or(|s| s.axis != *c)).map(|c| h[c]).fold(0.0, f64::max);

        // which boxes belong to which wall
        let layer = |s: &Slab| -> (usize, usize) { let g = |z: f64| (z - from[s.axis]) / h[s.axis]; let p = ((g(s.lo) + 0.1).floor().max(0.0) as usize).min(n[s.axis] - 1); (p, ((g(s.hi) - 0.1).ceil() as usize).clamp(p + 1, n[s.axis])) };
        let id = |c: [usize; 3]| c[0] + n[0] * (c[1] + n[1] * c[2]);
        let cell = |axis: usize, i: usize, z: usize| { let [u, v] = Boxes::across(axis); let mut c = [0; 3]; (c[axis], c[u], c[v]) = (z, i % n[u], i / n[u]); id(c) };
        // a column is a piece of the wall if it is as high as the wall and ends where the wall ends
        let of_wall = |s: &Slab| -> Vec<bool> {
            let ([u, v], (p, q)) = (Boxes::across(s.axis), layer(s));
            let part = |z: usize| { let a = from[s.axis] + z as f64 * h[s.axis]; ((s.hi.min(a + h[s.axis]) - s.lo.max(a)) / h[s.axis]).max(0.0) };
            let most = (p..q).map(part).fold(1e-9, f64::max);
            (0..n[u] * n[v]).map(|i| {
                let f = |z: usize| boxes.fill[cell(s.axis, i, z)];
                // how much of the column is beside the edge of the part
                let wide = (p..q).map(f).fold(0.0, f64::max) / most;
                let off = (p..q).map(|z| (f(z) / wide.max(1e-9) - part(z)).abs()).sum::<f64>();
                wide > 0.35 && off < 0.5 + 0.12 * (q - p) as f64 && (p == 0 || f(p - 1) < 0.35 * wide) && (q >= n[s.axis] || f(q) < 0.35 * wide)
            }).collect()
        };
        let mut list: Vec<(&Slab, Vec<bool>, f64)> = slabs.iter().map(|s| { let w = of_wall(s); let (p, q) = layer(s); let v = w.iter().enumerate().filter(|w| *w.1).map(|w| (p..q).map(|z| boxes.fill[cell(s.axis, w.0, z)]).sum::<f64>()).sum::<f64>() * h[0] * h[1] * h[2]; (s, w, v) }).filter(|l| l.2 > 0.03 * volume).collect();
        // thin ones first: a wall is cut across its thickness
        list.sort_by(|a, b| (a.0.hi - a.0.lo).total_cmp(&(b.0.hi - b.0.lo)));
        if let Some(axis) = wish.axis { list.retain(|l| l.0.axis == axis); }
        let mut taken = vec![false; boxes.count()];
        let mut walls: Vec<(Wall, usize, usize, Vec<bool>)> = vec![];
        for (s, mut w, _) in list {
            let (p, q) = layer(s);
            if wish.made != Made::Sides { for i in 0..w.len() { if w[i] && (p..q).any(|z| taken[cell(s.axis, i, z)]) { w[i] = false; } } }
            let free = w.iter().filter(|w| **w).count() as f64 * h[0] * h[1] * h[2] * (q - p) as f64;
            if free < 0.025 * volume { continue; }
            for i in 0..w.len() { if w[i] { for z in p..q { taken[cell(s.axis, i, z)] = true; } } }
            // drawn on the end that lies outermost, the upper one if both do
            let up = b[s.axis] - s.hi <= (s.lo - a[s.axis]) + 1e-6;
            let i = s.ends[usize::from(up)];
            let Sits::Plane { o, n: out } = seen[i].sits else { continue };
            let frame = app_engine::flat(o, out);
            let open = if up { s.lo - a[s.axis] < 1e-6 } else { b[s.axis] - s.hi < 1e-6 };
            walls.push((Wall { axis: s.axis, lo: s.lo, hi: s.hi, on: On::Face(body.faces[i]), frame, open, deep: (!open).then_some(s.hi - s.lo) }, p, q, w));
        }
        if walls.is_empty() { return Err(No::Flat); }

        let wide = walls.iter().map(|w| { let [u, v] = Boxes::across(w.0.axis); w.3.iter().filter(|x| **x).count() as f64 * h[u] * h[v] }).fold(0.0, f64::max).sqrt();
        let nice = |v: f64| (v * 2.0).ceil() / 2.0;
        let wall = wish.wall.unwrap_or_else(|| nice((wide * 0.05).max(1.5).max(flat * 2.5)));
        let corner = wish.corner.unwrap_or_else(|| nice((wall * 0.5).max(1.0)));

        // what has to stay, with the room around it
        let held = asks.iter().flat_map(|q| q.trial.holds.iter().flat_map(|h| &h.faces));
        let pushed = asks.iter().flat_map(|q| q.trial.case().into_iter().flat_map(|c| &c.loads).flat_map(|l| &l.faces));
        let named: Vec<Face> = held.chain(pushed).chain(&wish.keep).copied().collect();
        let mut keep: Vec<(u32, f64)> = vec![];
        let used: Vec<u32> = ask.on(&named).into_iter().flat_map(|f| f.faces).collect();
        for (i, r) in body.rounds.iter().enumerate() {
            let i = i as u32;
            match r { Some(r) if r.hollow && (used.contains(&i) || wish.holes) => keep.push((i, (r.r * 0.6).min(wall * 1.5).max(wall))), _ if used.contains(&i) => keep.push((i, wall * 0.75)), _ => {} }
        }
        for i in used { if keep.iter().all(|k| k.0 != i) { keep.push((i, wall * 0.75)); } }
        let mut sets: Vec<(f64, Vec<u32>)> = vec![];
        for (i, r) in keep.iter() { match sets.iter_mut().find(|s| (s.0 - r).abs() < 1e-6) { Some(s) => s.1.push(*i), None => sets.push((*r, vec![*i])) } }
        let only = |l: &[u32]| { let k: Vec<usize> = (0..skin.tri.len()).filter(|t| l.contains(&skin.face[*t])).collect(); Skin { pts: skin.pts.clone(), tri: k.iter().map(|t| skin.tri[*t]).collect(), face: k.iter().map(|t| skin.face[*t]).collect() } };
        let skins: Vec<(f64, Skin)> = sets.iter().map(|(r, l)| (*r, only(l))).collect();
        let reach = wall * 1.5 + 2.0 * flat;
        // some places on faces, seen along an axis: at most a few in each column, and how far above or below a wall they are
        let seeds = |s: &Skin, axis: usize, lo: f64, hi: f64, most: f64| -> Vec<(Q, f64)> {
            let [u, v] = Boxes::across(axis);
            let g = flat * 0.5;
            let mut out: std::collections::HashMap<[i32; 2], (Q, f64)> = Default::default();
            for t in 0..s.tri.len() {
                let c = s.corners(t);
                let side = (0..3).map(|k| { let d = sub(c[(k + 1) % 3], c[k]); dot(d, d).sqrt() }).fold(0.0, f64::max);
                let m = ((side / g).ceil() as usize).clamp(1, 4000);
                for i in 0..=m { for j in 0..=m - i {
                    let (a, b) = (i as f64 / m as f64, j as f64 / m as f64);
                    let p: P = std::array::from_fn(|k| c[0][k] + (c[1][k] - c[0][k]) * a + (c[2][k] - c[0][k]) * b);
                    let off = (lo - p[axis]).max(p[axis] - hi).max(0.0);
                    if off >= most { continue; }
                    let q = [p[u], p[v]];
                    let e = out.entry(q.map(|x| (x / g).round() as i32)).or_insert((q, off));
                    if off < e.1 { *e = (q, off); }
                } }
            }
            out.into_values().collect()
        };

        let round: Vec<(P, P, f64)> = keep.iter().filter_map(|(i, m)| body.rounds[*i as usize].as_ref().filter(|r| r.hollow).map(|r| (r.o, r.axis, r.r + m))).collect();
        let mut pads = vec![];
        let (mut fields, mut near, mut kept) = (vec![], vec![], vec![]);
        for (w, p, q, own) in walls {
            let [u, v] = Boxes::across(w.axis);
            let (nu, nv) = (n[u], n[v]);
            // sides of the wall itself, where the outline has to stay
            let rim = wish.outline.then(|| { let l: Vec<u32> = seen.iter().enumerate().filter(|(i, f)| *i < body.faces.len() && !matches!(f.sits, Sits::Plane { n, .. } if along(n).is_some_and(|k| k.0 == w.axis))).map(|(i, _)| i as u32).collect(); only(&l) });
            let mut sets: Vec<(f64, Vec<(Q, f64)>)> = skins.iter().map(|(r, s)| (*r, seeds(s, w.axis, w.lo, w.hi, r + reach))).collect();
            if let Some(r) = &rim { sets.push((wall, seeds(r, w.axis, w.lo, w.hi, 1e-6 + flat * 0.1))); }
            let d: Vec<f64> = (0..nu * nv).into_par_iter().map(|i| {
                let c = [from[u] + ((i % nu) as f64 + 0.5) * h[u], from[v] + ((i / nu) as f64 + 0.5) * h[v]];
                sets.iter().map(|(r, l)| l.iter().map(|(q, off)| (q[0] - c[0]).hypot(q[1] - c[1]).hypot(*off)).fold(f64::MAX, f64::min) - r).fold(reach, f64::min)
            }).collect();
            // what stands on the wall stays, and a little around it. Beside a pocket a whole bar stays, or a film as thin as paper would be left
            let floor: Vec<bool> = (0..nu * nv).map(|i| !own[i] && (p..q).any(|z| boxes.fill[cell(w.axis, i, z)] > 0.8)).collect();
            let hole: Vec<bool> = (0..nu * nv).map(|i| floor[i] && !solid(&boxes, &w, p, q, i, &cell)).collect();
            let there: Vec<bool> = (0..nu * nv).map(|i| (p..q).any(|z| boxes.fill[cell(w.axis, i, z)] > 0.0)).collect();
            let k = (reach / h[u].min(h[v])).ceil() as i64;
            let d: Vec<f64> = (0..nu * nv).into_par_iter().map(|i| {
                if own[i] || !there[i] {
                    let (x, y) = ((i % nu) as i64, (i / nu) as i64);
                    let mut m = d[i];
                    for b in -k..=k { for a in -k..=k { let (s, t) = (x + a, y + b); if s < 0 || t < 0 || s >= nu as i64 || t >= nv as i64 { continue; } let j = s as usize + nu * t as usize; if floor[j] || there[j] && !own[j] && solid(&boxes, &w, p, q, j, &cell) { m = m.min((a as f64 * h[u]).hypot(b as f64 * h[v]) - flat * 0.5 - wall * if hole[j] { 0.9 } else { 0.25 }); } } }
                    m
                } else { -flat }
            }).collect();
            fields.push(Field { axis: w.axis, from: p, to: q, stays: (0..nu * nv).map(|i| there[i] && d[i] <= 0.0).collect() });
            near.push(d);
            pads.push(round.iter().filter(|r| r.1[w.axis].abs() > 1.0 - 1e-6).map(|r| ([r.0[u], r.0[v]], r.2)).collect());
            kept.push(w);
        }

        let step = flat.max(0.5) * 0.7;
        let mut pulls = vec![];
        let m = body.material;
        for q in asks {
            let l = q.plain(step).map_err(No::Lacks)?;
            pulls.push(Pull { forces: l.forces.iter().map(|f| (f.1, f.2)).collect(), weight: if l.weighs { [0.0, 0.0, -9.81e-6 * m.density] } else { [0.0; 3] }, counts: 1.0 / asks.len() as f64 });
        }
        let first = ask.plain(step).map_err(No::Lacks)?;
        let asked = pulls.len();
        // holes that stay although nothing pulls on them have to hang on to the rest
        let loose: Vec<u32> = { let used: Vec<u32> = ask.on(&named[..named.len() - wish.keep.len()]).into_iter().flat_map(|f| f.faces).collect(); keep.iter().map(|k| k.0).filter(|i| !used.contains(i)).collect() };
        if !loose.is_empty() {
            let mut forces = vec![];
            for (i, f) in loose.iter().enumerate() { let l = app_solve::strength::patches(&skin, &[*f], step); let all: f64 = l.iter().map(|s| s.area).sum(); let w = i as f64 * 2.4; let d = [w.cos() * 0.8, w.sin() * 0.8, 0.6]; for s in l { forces.push((s.place, d.map(|v| v * s.area / all))); } }
            pulls.push(Pull { forces, weight: [0.0; 3], counts: 0.12 });
        }
        // as stiff as a layer of the material as thin as a thirtieth of a box
        let k = 30.0 / flat;
        let held = first.grips.iter().map(|g| Held { at: g.1.at, k: g.1.stops.map(|r| r.map(|v| v * k * g.1.area)) }).collect();
        Ok(Plan { set: Setup { boxes, fields, pulls, held, e: m.stiffness, nu: m.poisson.min(0.45), wall }, walls: kept, near, wall, corner, asked, pads })
    }

    /// For the one who works on this: what it found.
    pub fn tell(&self) {
        note!(ecad_say::plain!("  {:?} boxes of {:.2?}, bars {} rounds {}", self.set.boxes.n, self.set.boxes.h, self.wall, self.corner));
        for (w, f) in self.walls.iter().zip(&self.set.fields) {
            let there = f.size(&self.set.boxes);
            note!(ecad_say::plain!("  wall along {} from {:.2} to {:.2}, deep {:?}, layers {} to {}, {} columns stay of {}", w.axis, w.lo, w.hi, w.deep, f.from, f.to, f.stays.iter().filter(|s| **s).count(), f.stays.len()));
            if crate::talks(2) { for y in (0..there[1]).rev().step_by(2) { note!(ecad_say::plain!("  {}", (0..there[0]).map(|x| { let i = x + there[0] * y; let full = (f.from..f.to).any(|z| { let [u, v] = Boxes::across(f.axis); let mut c = [0; 3]; (c[f.axis], c[u], c[v]) = (z, x, y); self.set.boxes.fill[c[0] + self.set.boxes.n[0] * (c[1] + self.set.boxes.n[1] * c[2])] > 0.3 }); if f.stays[i] { '#' } else if full { '.' } else { ' ' } }).collect::<String>())); } }
        }
    }
    /// The outlines of what goes, for one field, in the drawing of its wall. `planes`: across which directions both sides are alike.
    pub fn outlines(&self, f: usize, soft: &[f64], planes: &[usize]) -> Vec<Drawn> {
        let (b, field, w) = (&self.set.boxes, &self.set.fields[f], &self.walls[f]);
        let [u, v] = Boxes::across(field.axis);
        let (nu, nv) = (b.n[u], b.n[v]);
        let there: Vec<bool> = (0..nu * nv).map(|i| (field.from..field.to).any(|z| { let mut c = [0; 3]; (c[field.axis], c[u], c[v]) = (z, i % nu, i / nu); b.fill[c[0] + b.n[0] * (c[1] + b.n[1] * c[2])] > 0.3 })).collect();
        // a border of three columns all around, and beside the part what is next to it
        const M: usize = 4;
        let (mu, mv) = (nu + 2 * M, nv + 2 * M);
        let mut val = vec![f64::NAN; mu * mv];
        let mut dist = vec![self.wall * 4.0; mu * mv];
        for i in 0..nu * nv { let k = i % nu + M + mu * (i / nu + M); if there[i] { val[k] = soft[i]; } dist[k] = self.near[f][i]; }
        for _ in 0..M - 1 {
            let was = val.clone();
            for i in 0..mu * mv { if was[i].is_nan() {
                let (x, y) = ((i % mu) as i64, (i / mu) as i64);
                let (mut s, mut n) = (0.0, 0.0);
                for (a, c, k) in [(-1, 0, 2.0), (1, 0, 2.0), (0, -1, 2.0), (0, 1, 2.0), (-1, -1, 1.0), (1, -1, 1.0), (-1, 1, 1.0), (1, 1, 1.0)] { let (p, q) = (x + a, y + c); if p < 0 || q < 0 || p >= mu as i64 || q >= mv as i64 { continue; } let o = was[p as usize + mu * q as usize]; if !o.is_nan() { s += k * o; n += k; } }
                if n > 0.0 { val[i] = s / n; }
            } }
        }
        let r = self.wall * 1.5;
        for i in 0..mu * mv { if val[i].is_nan() { val[i] = 1.0; } val[i] = val[i].max((0.5 - dist[i] / r).min(1.0)); }
        let sheet = Sheet { n: [mu, mv], h: [b.h[u], b.h[v]], from: [b.from[u] + (0.5 - M as f64) * b.h[u], b.from[v] + (0.5 - M as f64) * b.h[v]], v: &val };
        let eps = (self.wall * 0.2).max(0.4 * b.h[u].max(b.h[v]));
        let mut out: Vec<Loop> = vec![];
        for l in sheet.outlines() {
            if area(&l) < self.wall * self.wall * 1.5 { continue; }
            // a shape with many arms may need more sides than are allowed at first
            let Some(o) = [1.0, 0.7, 0.5, 0.35, 0.2].iter().find_map(|k| fit(&l, eps * k, self.corner)).or_else(|| plain(&l, eps, self.corner)).or_else(|| plain(&l, eps * 0.4, self.corner)) else { note!(ecad_say::plain!("   no fit for {:.1?}", l.iter().step_by(3).collect::<Vec<_>>())); continue };
            out.push(o);
        }
        self.apart(&mut out);
        // how far inside of the part each column is
        const K: i64 = 9;
        let full: Vec<bool> = (0..mu * mv).map(|i| { let (x, y) = (i % mu, i / mu); x >= M && y >= M && x < nu + M && y < nv + M && there[x - M + nu * (y - M)] }).collect();
        let deep: Vec<f64> = (0..mu * mv).into_par_iter().map(|i| {
            let (x, y) = ((i % mu) as i64, (i / mu) as i64);
            let mut m = K as f64 * b.h[u].min(b.h[v]);
            for q in -K..=K { for p in -K..=K { let (s, t) = (x + p, y + q); let f = s >= 0 && t >= 0 && s < mu as i64 && t < mv as i64 && full[s as usize + mu * t as usize]; if f != full[i] { m = m.min((p as f64 * b.h[u]).hypot(q as f64 * b.h[v])); } } }
            (m - 0.5 * b.h[u].max(b.h[v])) * if full[i] { 1.0 } else { -1.0 }
        }).collect();
        let rim = Sheet { n: [mu, mv], h: sheet.h, from: sheet.from, v: &deep };
        let near = (self.wall * 0.45).max(1.2 * sheet.h[0].max(sheet.h[1]));
        let depth = |q: Q| if (0..2).any(|c| q[c] < rim.from[c] || q[c] > rim.from[c] + rim.h[c] * (rim.n[c] - 1) as f64) { -near } else { rim.value(q) };
        let mut out: Vec<Loop> = out.into_iter().filter_map(|l| l.leave(depth, near, 2.0 * near.min(self.wall))).map(|l| l.tidied(self.wall * 0.4, self.corner, |q| depth(q) < 0.0).sharp_outside(depth, near)).collect();
        // what would hardly save anything only makes the part look torn
        let one = b.h[u] * b.h[v];
        out.retain(|l| { let p = l.points(0.1); (0..mu * mv).filter(|i| full[*i] && inside(&p, [sheet.from[0] + (i % mu) as f64 * sheet.h[0], sheet.from[1] + (i / mu) as f64 * sheet.h[1]])).count() as f64 * one > 3.0 * self.wall * self.wall });
        for m in planes { if let Some(c) = [u, v].iter().position(|a| a == m) { out = mirrored(&out, c, b.from[*m] + b.n[*m] as f64 * b.h[*m] / 2.0, self.wall * 0.4); } }
        self.apart(&mut out);
        // into the drawing
        let flat = |q: Q| -> Q { let mut p = [0.0; 3]; (p[u], p[v], p[field.axis]) = (q[0], q[1], w.lo); let l = w.frame.to_local(vec(p)); [l.x, l.y] };
        for l in &mut out { for q in &mut l.at { *q = flat(*q).map(|v| (v * 100.0).round() / 100.0); } if area(&l.at) < 0.0 { l.at.reverse(); l.r.reverse(); } for i in 0..l.r.len() { let r = l.r[i]; if r > 0.0 { let t = tidy(r, self.corner); // at a pointed corner a smaller round reaches much further
            l.r[i] = if l.sting(i) * (r - t) > eps * 0.5 { ((r * 2.0).floor() / 2.0).max(self.corner) } else { t }; } } l.make_room(); }
        out.retain(|l| l.r.iter().all(|r| *r == 0.0 || *r >= self.corner * 0.5) || area(&l.at) > self.wall * self.wall * 4.0);
        let pads: Vec<(Q, f64)> = self.pads[f].iter().map(|p| (flat(p.0), p.1)).collect();
        let pts: Vec<Vec<Q>> = out.iter().map(|o| o.points(0.05)).collect();
        note!(ecad_say::plain!("   thinnest bar {:.2} of {}", (0..out.len()).flat_map(|i| (0..out[i].at.len()).flat_map(|s| thin(&pts, i, out[i].at[s], out[i].at[(s + 1) % out[i].at.len()], area(&out[i].at).signum(), self.wall)).collect::<Vec<_>>()).map(|q| q.1).fold(f64::MAX, f64::min), self.wall));
        for l in &out { note!(ecad_say::plain!("   loop {l:.1?}\n     -> {:.1?}", l.around(&pads, eps * 2.0, self.corner))); }
        out.iter().map(|l| l.around(&pads, eps * 2.0, self.corner)).collect()
    }
    /// Moves sides back where a bar came out too thin, between two outlines or between two sides of one. Each end of a side by itself, so that an
    /// arm with a thin neck gets a wider neck and not more weight all along.
    fn apart(&self, l: &mut [Loop]) {
        for _ in 0..6 {
            let pts: Vec<Vec<Q>> = l.iter().map(|o| o.points(0.05)).collect();
            let mut any = false;
            for i in 0..l.len() {
                let n = l[i].at.len();
                let back: Vec<(f64, f64)> = (0..n).map(|s| thin(&pts, i, l[i].at[s], l[i].at[(s + 1) % n], area(&l[i].at).signum(), self.wall).into_iter()
                    .filter(|q| q.1 < 0.995 * self.wall).fold((0.0, 0.0), |r, (t, w)| { let d = (1.02 * self.wall - w) / 2.0; if t < 0.5 { (d.max(r.0), r.1) } else { (r.0, d.max(r.1)) } }))
                    // a short side goes as a whole, or it would turn
                    .enumerate().map(|(s, r)| { let (a, b) = (l[i].at[s], l[i].at[(s + 1) % n]); if (b[0] - a[0]).hypot(b[1] - a[1]) < 1.5 * self.wall { (r.0.max(r.1), r.0.max(r.1)) } else { r } }).collect();
                if back.iter().any(|b| b.0 > 0.0 || b.1 > 0.0)
                    && let Some(o) = l[i].moved(|s| (-back[s].0, -back[s].1)).or_else(|| l[i].moved(|s| { let b = back[s].0.max(back[s].1); (-b, -b) })) { l[i] = o; any = true; }
            }
            if !any { break; }
        }
    }
}
/// How wide the bar beside a side is, at places along it: straight across, up to where the next opening begins on the other side.
fn thin(pts: &[Vec<Q>], own: usize, a: Q, b: Q, turn: f64, wall: f64) -> Vec<(f64, f64)> {
    let size = (b[0] - a[0]).hypot(b[1] - a[1]);
    if size < 1e-9 { return vec![]; }
    let d = [(b[0] - a[0]) / size, (b[1] - a[1]) / size];
    let out = [d[1] * turn, -d[0] * turn];
    // how far along its own outline each point is, to tell a bar from the tip of a corner
    let mut way = vec![0.0];
    for i in 0..pts[own].len() { let (u, v) = (pts[own][i], pts[own][(i + 1) % pts[own].len()]); way.push(way[i] + (v[0] - u[0]).hypot(v[1] - u[1])); }
    let all = way[pts[own].len()];
    let at = |q: Q| (0..pts[own].len()).map(|i| { let (u, v) = (pts[own][i], pts[own][(i + 1) % pts[own].len()]); let (e, f) = ([v[0] - u[0], v[1] - u[1]], [q[0] - u[0], q[1] - u[1]]); let t = ((e[0] * f[0] + e[1] * f[1]) / (e[0] * e[0] + e[1] * e[1]).max(1e-300)).clamp(0.0, 1.0); ((f[0] - e[0] * t).hypot(f[1] - e[1] * t), way[i] + t * (way[i + 1] - way[i])) }).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0.0, |q| q.1);
    (0..=16).filter_map(|k| {
        let t = 0.03 + 0.94 * k as f64 / 16.0;
        let q = [a[0] + d[0] * size * t, a[1] + d[1] * size * t];
        // where the round of the corner has already begun there is no side
        if far(&pts[own], q) > 0.05 * wall { return None; }
        let (here, way) = (at(q), &way);
        let w = pts.iter().enumerate().flat_map(|(o, p)| (0..p.len()).filter_map(move |i| {
            let (u, v) = (p[i], p[(i + 1) % p.len()]);
            let e = [v[0] - u[0], v[1] - u[1]];
            let long = e[0].hypot(e[1]).max(1e-12);
            // the sides beside this one are no bar
            if o == own && (e[0] * d[0] + e[1] * d[1]) / long > -0.5 { return None; }
            let k = out[0] * e[1] - out[1] * e[0];
            if k.abs() < 1e-12 { return None; }
            let w = [u[0] - q[0], u[1] - q[1]];
            let (x, s) = ((w[0] * e[1] - w[1] * e[0]) / k, (w[0] * out[1] - w[1] * out[0]) / k);
            if x <= 1e-6 || !(0.0..=1.0).contains(&s) { return None; }
            if o == own { let l = (way[i] + s * (way[i + 1] - way[i]) - here).abs(); if l.min(all - l) < 2.5 * x { return None; } }
            Some(x)
        })).fold(f64::MAX, f64::min);
        let lies = pts.iter().enumerate().any(|(o, p)| o != own && inside(p, q));
        Some((t, if lies { 0.0 } else { w }))
    }).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    /// The neck of an arm between two sides of one outline is as wide as a bar has to be.
    #[test]
    fn a_neck_counts_as_a_bar() {
        // a slot around an arm that gets thinner from 6 to 1.7 mm, its tip left out
        let l = Loop { at: vec![[0.0, 3.0], [30.0, 0.85], [30.0, -0.85], [0.0, -3.0], [0.0, -20.0], [50.0, -20.0], [50.0, 20.0], [0.0, 20.0]], r: vec![0.0; 8] };
        let p = vec![l.points(0.05)];
        let w = thin(&p, 0, l.at[0], l.at[1], area(&l.at).signum(), 3.5);
        assert!(w.first().is_some_and(|q| (q.1 - 5.9).abs() < 0.2) && w[15].1 < 2.2, "{w:?}");
    }
}
fn solid(b: &Boxes, w: &Wall, p: usize, q: usize, i: usize, cell: &impl Fn(usize, usize, usize) -> usize) -> bool { (p..q).map(|z| b.fill[cell(w.axis, i, z)]).sum::<f64>() > 0.5 * (q - p) as f64 }
/// A radius that somebody would have typed.
fn tidy(r: f64, least: f64) -> f64 { [1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0].into_iter().map(|k| k * least).filter(|k| *k <= r * 1.02).fold(least, f64::max) }

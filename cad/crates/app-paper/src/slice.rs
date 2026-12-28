//! Sections: the lines in which a plane across the line of sight cuts a body, with the material always to their left.

use crate::known::{NONE, Skin, Solid};
use crate::outline::{FLAT, across};
use crate::solid::{Bend, Sits};
use crate::space::{Look, Space};
use crate::tools::Map;
use kern_math::Vec3;

/// One line around a cut face or around a hole in it, with the face of the body each piece comes from.
pub(crate) struct Loop { pub pieces: Vec<(Space, u32)>, pub closed: bool }

/// Cuts at the depth `c`. What lies nearer to the eye than that by more than `eps` is taken away; a face exactly there stays.
pub(crate) fn slice(s: &Solid, l: &Look, c: f64, eps: f64, fine: f64) -> Vec<Loop> {
    let high: Vec<bool> = s.at.iter().map(|p| l.near(*p) > c + eps).collect();
    let cut = |i: usize| { let t = s.tri[i].p.map(|p| high[p as usize]); t[0] != t[1] || t[1] != t[2] };
    // the line enters a triangle where its border goes down through the plane, and leaves it where that comes up again
    let side = |i: usize, down: bool| { let p = s.tri[i].p; (0..3).find(|k| high[p[*k] as usize] == down && high[p[(k + 1) % 3] as usize] != down) };
    let place = |i: usize, k: usize| {
        let (a, b) = (s.tri[i].p[k], s.tri[i].p[(k + 1) % 3]);
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        let (p, q) = (s.at[a as usize], s.at[b as usize]);
        let (x, y) = (l.near(p) - c, l.near(q) - c);
        p.lerp(q, (x / (x - y)).clamp(0.0, 1.0))
    };
    let mut seen: Map<u32, bool> = Map::default();
    let list: Vec<usize> = (0..s.tri.len()).filter(|i| cut(*i)).collect();
    for i in &list { seen.insert(*i as u32, false); }
    let mut knots: Map<u32, Vec<Vec3>> = Map::default();
    let mut knot = |e: u32, near: Vec3| -> Vec3 {
        let all = knots.entry(e).or_insert_with(|| { let mut t = vec![]; let sp = &s.edges[e as usize].space; sp.crossings(l.to, c, &mut t); t.into_iter().map(|t| sp.at(t)).collect() });
        let reach = 0.5 * s.edges[e as usize].bounds.size().norm();
        all.iter().copied().min_by(|a, b| a.dist(near).total_cmp(&b.dist(near))).filter(|p| p.dist(near) <= reach).unwrap_or(near)
    };
    let mut out = vec![];
    // first those that begin at an open side, then the closed ones
    let starts = list.iter().copied().filter(|i| side(*i, true).is_none_or(|k| s.tri[*i].next[k] == NONE)).chain(list.iter().copied()).collect::<Vec<_>>();
    for first in starts {
        if seen.insert(first as u32, true) == Some(true) { continue; }
        // the places of the line, each with the face behind it, and whether an edge of the body runs through
        let mut run: Vec<(Vec3, u32, bool)> = vec![];
        let (mut at, mut closed) = (first, false);
        let mut enter = |i: usize, run: &mut Vec<(Vec3, u32, bool)>, down: bool| {
            let Some(k) = side(i, down) else { return };
            let (t, p) = (&s.tri[i], place(i, k));
            let e = t.edge[k];
            let same = t.next[k] != NONE && s.tri[t.next[k] as usize].face == t.face;
            let real = e != NONE && s.edges[e as usize].bend != Bend::Seam;
            run.push((if real { knot(e, p) } else { p }, t.face, real || !same));
        };
        enter(at, &mut run, true);
        loop {
            let Some(k) = side(at, false) else { break };
            let next = s.tri[at].next[k];
            if next == first as u32 { closed = true; break; }
            // the way ends at an open side, or where the triangles do not go around the same way
            if next == NONE || seen.get(&next) != Some(&false) || side(next as usize, true).is_none() { enter(at, &mut run, false); break; }
            seen.insert(next, true);
            at = next as usize;
            enter(at, &mut run, true);
        }
        if closed {
            // begin at an edge, so that no face is split
            if let Some(k) = run.iter().position(|r| r.2) { run.rotate_left(k); let r = run[0]; run.push(r); } else { let r = run[0]; run.push(r); }
        }
        let (mut pieces, mut from) = (vec![], 0);
        for i in 1..run.len() {
            if i + 1 < run.len() && !run[i].2 { continue; }
            let mut pts: Vec<Vec3> = vec![];
            for r in &run[from..=i] { if pts.last().is_none_or(|p| p.dist(r.0) > 1e-12) { pts.push(r.0); } }
            let whole = closed && from == 0 && i + 1 == run.len();
            // through the tip of a cone it goes down one side and up the other
            if let (Sits::Cone { tip, .. }, [a, .., b]) = (s.faces[run[from].1 as usize].sits, &pts[..]) && (c - tip.dot(l.to)).abs() < 1e-9 {
                let near = 1e-6 * (1.0 + a.dist(*b));
                if pts[1..pts.len() - 1].iter().any(|p| p.dist(tip) < near) { for (a, b) in [(*a, tip), (tip, *b)] { if a.dist(b) > near { pieces.push((Space::Line { a, b }, run[from].1)); } } from = i; continue; }
            }
            if pts.len() > 1 && let Some(p) = exact(&s.faces[run[from].1 as usize], l, c, &pts, whole, fine) { pieces.push((p, run[from].1)); }
            from = i;
        }
        if !pieces.is_empty() { out.push(Loop { pieces, closed }); }
    }
    out
}

/// The exact line in which the plane at depth `c` cuts a face, along some points near it. The first and the last one are exact already.
fn exact(f: &Skin, l: &Look, c: f64, pts: &[Vec3], closed: bool, fine: f64) -> Option<Space> {
    let (a, b) = (pts[0], pts[pts.len() - 1]);
    let line = || Some(Space::Line { a, b });
    let plain = |on: Option<[Sits; 2]>| {
        let Some(on) = on else { return Some(Space::Run { pts: pts.into(), on: None }) };
        // the points only lie on the triangles: pull them onto the real thing, all but the two ends
        let k = pts.len() - 1;
        let v: Vec<Vec3> = pts.iter().enumerate().map(|(i, p)| if (i == 0 || i == k) && !closed { *p } else { crate::space::settle(*p, &on) }).collect();
        Space::of(&v, crate::solid::Curve::Other, on, f64::INFINITY, fine).map(|s| s.0)
    };
    let plane = Sits::Plane { o: l.to * c, n: l.to };
    let circle = |o: Vec3, r: f64| Space::round(o, l.right * r, l.up * r, pts, closed);
    match f.sits {
        Sits::Plane { .. } => line(),
        Sits::Cylinder { o, axis, r } => {
            let k = axis.dot(l.to);
            if k.abs() < FLAT { return line(); }
            let o = o + axis * ((c - o.dot(l.to)) / k);
            match (axis - l.to * k).normalized().filter(|_| 1.0 - k.abs() > 1e-14) { Some(p) => Space::round(o, p * (r / k.abs()), l.to.cross(p) * r, pts, closed), None => circle(o, r) }
        }
        Sits::Sphere { o, r } => { let h = c - o.dot(l.to); circle(o + l.to * h, (r * r - h * h).max(0.0).sqrt()) }
        Sits::Cone { tip, axis, half } => {
            let (k, h) = (axis.dot(l.to), c - tip.dot(l.to));
            if h.abs() < 1e-9 { return line(); }
            if 1.0 - k.abs() < 1e-14 { return circle(tip + l.to * h, h.abs() * half.tan()); }
            if k.abs() > half.sin() + 1e-9 && let Some(p) = (axis - l.to * k).normalized() {
                // the two ends of the long axis lie on the steepest lines of the cone
                let e = (l.to - axis * k).normalized()?;
                let end = |s: f64| { let g = axis * half.cos() + e * (s * half.sin()); tip + g * (h / g.dot(l.to)) };
                let (m, n) = (end(1.0), end(-1.0));
                let o = m.lerp(n, 0.5);
                let y = o - tip;
                let wide = ((y.dot(axis) * half.tan()).powi(2) - (y - axis * y.dot(axis)).norm2()).max(0.0).sqrt();
                return Space::round(o, p * (0.5 * m.dist(n)), l.to.cross(p) * wide, pts, closed);
            }
            plain(Some([plane, f.sits]))
        }
        Sits::Torus { o, axis, major, minor } => {
            let (k, h) = (axis.dot(l.to), c - o.dot(l.to));
            let m = pts[pts.len() / 2];
            if 1.0 - k.abs() < 1e-14 {
                let (o, w) = (o + l.to * h, (minor * minor - h * h).max(0.0).sqrt());
                let r = if (m.dist(o) - major - w).abs() < (m.dist(o) - major + w).abs() { major + w } else { major - w };
                return circle(o, r);
            }
            if k.abs() < FLAT && h.abs() < 1e-9 {
                let y = m - o;
                let e = (y - axis * y.dot(axis)).normalized().unwrap_or(across(axis).0);
                let e = axis.cross(l.to).normalized().map_or(e, |x| if x.dot(e) > 0.0 { x } else { -x });
                return circle(o + e * major, minor);
            }
            plain(Some([plane, f.sits]))
        }
        Sits::Other => plain(None),
    }
}

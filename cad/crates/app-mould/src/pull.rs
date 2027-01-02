//! Which way the mould opens, and from where slides have to come.
use crate::see::{Gap, Skin, View};
use kern_math::{Frame, Vec3};
use kern_occt::show::Sits;
use rayon::prelude::*;

/// A place that the halves can't let go of, as a frame sees it, and how much room it stands for.
#[derive(Clone, Copy, Debug)]
pub struct Trap { pub p: Vec3, pub room: f64 }

/// A frame that looks along `d` and lies square to the largest flat sides.
pub fn frame(s: &Skin, d: Vec3) -> Frame {
    let mut l: Vec<(Vec3, f64)> = vec![];
    for t in 0..s.tri.len() {
        let Sits::Plane { n, .. } = s.faces[s.face[t] as usize].sits else { continue };
        if n.dot(d).abs() > 1e-6 { continue; }
        let [a, b, c] = s.corners(t);
        let size = (b - a).cross(c - a).norm();
        match l.iter_mut().find(|k| k.0.dot(n).abs() > 1.0 - 1e-9 || k.0.dot(n).abs() < 1e-9) { Some(k) => k.1 += size, None => l.push((n, size)) }
    }
    let usual = if d.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    let hint = l.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(usual, |k| k.0);
    // the same one whether the normal looks there or back
    let hint = [hint, -hint, d.cross(hint), -d.cross(hint)].into_iter().max_by(|a, b| a.dot(usual).total_cmp(&b.dot(usual))).unwrap_or(usual);
    Frame::new(Vec3::ZERO, d, hint).or_else(|| Frame::from_z(Vec3::ZERO, d)).unwrap_or(Frame::WORLD)
}
/// Frames for slides have the way the mould opens upright.
pub fn beside(up: Vec3, w: Vec3) -> Frame { Frame::new(Vec3::ZERO, w, up.cross(w)).or_else(|| Frame::from_z(Vec3::ZERO, w)).unwrap_or(Frame::WORLD) }

/// The lines a part is likely made along: the main ones, square to its large flat faces, and along its round ones.
pub fn lines(s: &Skin) -> Vec<Vec3> {
    let mut area = vec![0.0; s.faces.len()];
    for t in 0..s.tri.len() { let [a, b, c] = s.corners(t); area[s.face[t] as usize] += (b - a).cross(c - a).norm() / 2.0; }
    let all: f64 = area.iter().sum();
    let mut l: Vec<(Vec3, f64)> = [Vec3::Z, Vec3::Y, Vec3::X].map(|d| (d, 0.0)).into();
    for (f, q) in s.faces.iter().enumerate() {
        let d = match q.sits { Sits::Plane { n, .. } => n, Sits::Cylinder { axis, .. } | Sits::Cone { axis, .. } | Sits::Torus { axis, .. } => axis, _ => continue };
        match l.iter_mut().find(|k| k.0.dot(d).abs() > 0.999_994) { Some(k) => k.1 += area[f], None => l.push((d, area[f])) }
    }
    let mut more = l.split_off(3);
    more.retain(|k| k.1 > 0.004 * all);
    more.sort_by(|a, b| b.1.total_cmp(&a.1));
    more.truncate(8);
    l.into_iter().chain(more).map(|k| k.0).collect()
}

/// Gaps in places that stand together, without single cells.
pub fn sound(v: &View, slack: f64) -> Vec<Gap> {
    let g = v.gaps(slack);
    let mut on = vec![false; v.len()];
    for x in &g { on[x.cell as usize] = true; }
    let (of, n) = v.groups(&on);
    let mut many = vec![0; n];
    for (c, g) in of.iter().enumerate() { if on[c] { many[*g as usize] += 1; } }
    g.into_iter().filter(|x| many[of[x.cell as usize] as usize] > 2).collect()
}
pub fn traps(v: &View, g: &[Gap]) -> Vec<Trap> {
    g.iter().flat_map(|g| {
        let (m, n) = (v.mid(g.cell as usize), ((g.to - g.from) / v.px).round().clamp(1.0, 400.0));
        let step = (g.to - g.from) / n;
        (0..n as usize).map(move |i| Trap { p: v.f.to_world(Vec3::new(m.x, m.y, g.from + step * (i as f64 + 0.5))), room: step * v.px * v.px })
    }).collect()
}

/// A direction from which a slide comes, and what it frees.
pub struct Way { pub view: std::sync::Arc<View>, pub traps: Vec<Trap> }

/// As few slides as possible that free all of it, and what none of them gets to.
pub fn slides(s: &Skin, up: Vec3, lines: &[Vec3], traps: Vec<Trap>, px: f64, most: usize) -> (Vec<Way>, Vec<Trap>) {
    if traps.is_empty() { return (vec![], vec![]); }
    let f = frame(s, up);
    let mut from: Vec<Vec3> = vec![];
    for d in [f.x(), f.y()].into_iter().chain(lines.iter().copied()) {
        // a slide runs square to the way the mould opens, or not too far from that
        if d.dot(up).abs() > 0.5 { continue; }
        for d in [d, -d] { if !from.iter().any(|w| w.dot(d) > 0.999_99) { from.push(d); } }
    }
    let views: Vec<View> = from.par_iter().map(|d| View::new(s, beside(up, *d), px, 2)).collect();
    let free: Vec<Vec<bool>> = views.par_iter().map(|v| traps.iter().map(|t| v.free(t.p)).collect()).collect();
    let mut left: Vec<usize> = (0..traps.len()).collect();
    let all: f64 = traps.iter().map(|t| t.room).sum();
    let size = s.bounds.size().norm();
    let mut out: Vec<(usize, Vec<usize>)> = vec![];
    while !left.is_empty() && out.len() < most {
        // of two that free as much, the one with the shorter way out, and one that is square
        let far = |w: usize| { let e = s.reach(from[w]).1; let l: Vec<f64> = left.iter().filter(|t| free[w][**t]).map(|t| e - traps[*t].p.dot(from[w])).collect(); l.iter().copied().fold(0.0, f64::max) / size };
        let gain = |w: usize| left.iter().filter(|t| free[w][**t]).map(|t| traps[*t].room).sum::<f64>();
        let Some((w, g)) = (0..from.len()).map(|w| { let g = gain(w); (w, g * (1.0 - 0.05 * far(w) - 0.1 * from[w].dot(up).abs())) }).max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0))) else { break };
        if g < 1e-4 * all { break; }
        let (mine, rest): (Vec<usize>, Vec<usize>) = left.iter().partition(|t| free[w][**t]);
        out.push((w, mine));
        left = rest;
    }
    let mut views: Vec<Option<View>> = views.into_iter().map(Some).collect();
    let ways = out.into_iter().filter_map(|(w, t)| Some(Way { view: std::sync::Arc::new(views[w].take()?), traps: t.into_iter().map(|t| traps[t]).collect() })).collect();
    (ways, left.into_iter().map(|t| traps[t]).collect())
}

/// What a line costs: what is trapped, what stays so, and how many slides it takes.
pub struct Cost { pub line: Vec3, pub cost: f64, pub tall: f64 }
/// The lines from best to worst.
pub fn best(s: &Skin, lines: &[Vec3], px: f64) -> Vec<Cost> {
    let whole: f64 = (0..s.tri.len()).map(|t| { let [a, b, c] = s.corners(t); (b - a).cross(c - a).norm() / 2.0 }).sum();
    let mut out: Vec<Cost> = lines.par_iter().map(|d| {
        let v = View::new(s, frame(s, *d), px, 2);
        let g = sound(&v, 2.0 * s.chord + 1e-3);
        let (lo, hi) = s.reach(*d);
        let area = g.len() as f64 * px * px;
        let cost = if g.is_empty() { 0.0 } else {
            let (w, left) = slides(s, *d, lines, traps(&v, &g), px, 4);
            let stuck = left.iter().map(|t| t.room).sum::<f64>() / px;
            area + 20.0 * stuck + 0.05 * whole * w.len() as f64
        };
        Cost { line: *d, cost, tall: hi - lo }
    }).collect();
    let least = out.iter().map(|c| c.cost).fold(f64::INFINITY, f64::min) + 0.002 * whole;
    // of those that are about as good the flattest one
    out.sort_by(|a, b| (a.cost > least).cmp(&(b.cost > least)).then(if a.cost > least { a.cost.total_cmp(&b.cost) } else { a.tall.total_cmp(&b.tall) }));
    out
}

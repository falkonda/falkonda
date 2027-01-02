//! Flat outlines of what goes through a part: as simple as they can be, so that they can be milled and seen through.
use crate::see::View;
use kern_math::{Frame, Vec2, Vec3};
use kern_occt::show::{Way, trace, way};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{Ctx, KResult, Profile, Seg2};

#[derive(Clone, Debug)]
pub enum Outline { Circle { c: Vec2, r: f64 }, Rect { lo: Vec2, hi: Vec2 }, /** With its corners for looking whether something is inside. */ Loop { segs: Vec<Seg2>, pts: Vec<Vec2> } }

impl Outline {
    pub fn holds(&self, p: Vec2) -> bool {
        match self {
            Self::Circle { c, r } => p.dist(*c) < *r,
            Self::Rect { lo, hi } => p.x > lo.x && p.x < hi.x && p.y > lo.y && p.y < hi.y,
            Self::Loop { pts, .. } => { let mut on = false; for i in 0..pts.len() { let (a, b) = (pts[i], pts[(i + 1) % pts.len()]); if (a.y > p.y) != (b.y > p.y) && a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) > p.x { on = !on; } } on }
        }
    }
    pub fn bounds(&self) -> (Vec2, Vec2) {
        match self {
            Self::Circle { c, r } => (*c - Vec2::new(*r, *r), *c + Vec2::new(*r, *r)),
            Self::Rect { lo, hi } => (*lo, *hi),
            Self::Loop { pts, .. } => pts.iter().fold((Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY)), |b, p| (b.0.min(*p), b.1.max(*p))),
        }
    }
    pub fn profile(&self, frame: Frame) -> Profile {
        let outer = match self {
            Self::Circle { c, r } => vec![Seg2::Circle { center: *c, r: *r, ccw: true }],
            Self::Rect { lo, hi } => { let p = [*lo, Vec2::new(hi.x, lo.y), *hi, Vec2::new(lo.x, hi.y)]; (0..4).map(|i| Seg2::Line { a: p[i], b: p[(i + 1) % 4] }).collect() }
            Self::Loop { segs, .. } => segs.clone(),
        };
        Profile { frame, outer, holes: vec![] }
    }
    /// A column between two heights of a frame.
    pub fn column(&self, cx: &Ctx, f: &Frame, from: f64, to: f64) -> KResult<Body> { Occt.extrude(cx, &self.profile(f.with_origin(f.origin() + f.z() * from)), f.z() * (to - from)) }
    fn polygon(mut pts: Vec<Vec2>) -> Option<Self> {
        let turn: f64 = (0..pts.len()).map(|i| pts[i].cross(pts[(i + 1) % pts.len()])).sum();
        if pts.len() < 3 || turn.abs() < 1e-9 { return None; }
        if turn < 0.0 { pts.reverse(); }
        Some(Self::Loop { segs: (0..pts.len()).map(|i| Seg2::Line { a: pts[i], b: pts[(i + 1) % pts.len()] }).collect(), pts })
    }
}

/// Shapes that hold all of these cells with so much room around them, the simplest ones first. `round` are circles of the part that may be meant.
pub fn around(v: &View, cells: &[usize], room: f64, round: &[(Vec2, f64)]) -> Vec<Outline> {
    let mid: Vec<Vec2> = cells.iter().map(|c| v.mid(*c)).collect();
    let Some(first) = mid.first() else { return vec![] };
    let h = v.px / 2.0;
    let (lo, hi) = mid.iter().fold((*first, *first), |b, p| (b.0.min(*p), b.1.max(*p)));
    let area = cells.len() as f64 * v.px * v.px;
    let mut out = vec![];
    let c = (lo + hi) / 2.0;
    let (c, far) = match round.iter().filter(|(q, r)| q.dist(c) < 0.25 * r + 2.0 * v.px && mid.iter().all(|p| p.dist(*q) < r + v.px)).min_by(|a, b| a.1.total_cmp(&b.1)) { Some((q, r)) => (*q, *r), None => (c, mid.iter().map(|p| p.dist(c)).fold(0.0, f64::max) + h) };
    let size = hi - lo + Vec2::new(v.px, v.px);
    if area > 0.55 * std::f64::consts::PI * far * far && size.x.min(size.y) > 0.8 * size.x.max(size.y) { out.push(Outline::Circle { c, r: far + room }); }
    let g = Vec2::new(h + room, h + room);
    out.push(Outline::Rect { lo: lo - g, hi: hi + g });
    if let Some(o) = follow(v, cells, room) { out.push(o); }
    out
}

/// The outline of some cells, with room around it and with few corners.
fn follow(v: &View, cells: &[usize], room: f64) -> Option<Outline> {
    let mut on = vec![false; v.len()];
    for c in cells { on[*c] = true; }
    let on = v.grown(&on, (room / v.px).max(1.0));
    let (w, n) = (v.n[0], v.n[1]);
    let is = |i: i64, j: i64| i >= 0 && j >= 0 && (i as usize) < w && (j as usize) < n && on[j as usize * w + i as usize];
    // along the sides of the cells, with what is on to the left
    let start = (0..on.len()).find(|c| on[*c])?;
    let (mut i, mut j) = ((start % w) as i64, (start / w) as i64);
    let first = (i, j);
    let mut d = (1i64, 0i64);
    let mut pts = vec![];
    for _ in 0..8 * on.len() {
        pts.push(Vec2::new(v.lo.x + v.px * i as f64, v.lo.y + v.px * j as f64));
        (i, j) = (i + d.0, j + d.1);
        // the two cells before this corner
        let cell = |a: (i64, i64)| (i + (a.0 - 1) / 2, j + (a.1 - 1) / 2);
        let left = cell((d.0 - d.1, d.1 + d.0));
        let right = cell((d.0 + d.1, d.1 - d.0));
        if is(right.0, right.1) { d = (d.1, -d.0); } else if !is(left.0, left.1) { d = (-d.1, d.0); }
        if (i, j) == first { break; }
    }
    let p = thin(&pts, 0.75 * v.px);
    Outline::polygon(p)
}
/// Leaves out corners that lie no farther than `off` from the line without them.
fn thin(p: &[Vec2], off: f64) -> Vec<Vec2> {
    if p.len() < 5 { return p.to_vec(); }
    let far = (0..p.len()).max_by(|a, b| p[*a].dist(p[0]).total_cmp(&p[*b].dist(p[0]))).unwrap_or(0);
    fn part(p: &[Vec2], off: f64, out: &mut Vec<Vec2>) {
        let (a, b) = (p[0], p[p.len() - 1]);
        let d = (b - a).normalized().unwrap_or(Vec2::new(1.0, 0.0));
        let best = (1..p.len().saturating_sub(1)).map(|i| ((p[i] - a).cross(d).abs(), i)).max_by(|x, y| x.0.total_cmp(&y.0));
        match best { Some((h, i)) if h > off => { part(&p[..=i], off, out); part(&p[i..], off, out); } _ => out.push(a) }
    }
    let mut out = vec![];
    part(&p[..=far], off, &mut out);
    let back: Vec<Vec2> = p[far..].iter().chain([&p[0]]).copied().collect();
    part(&back, off, &mut out);
    out
}

/// The exact outlines where a solid is cut at a height of a frame: one list for the outside and the inside of each face.
pub fn cut(cx: &Ctx, b: &Body, f: &Frame, h: f64) -> KResult<Vec<Outline>> {
    let plane = f.with_origin(f.origin() + f.z() * h);
    let mut out = vec![];
    for s in Occt.section(cx, b, &plane)? {
        let mut left: Vec<(Vec<Seg2>, Vec<Vec2>)> = vec![];
        for e in 0..s.edges()?.len() {
            let to = |p: Vec3| { let q = f.to_local(p); Vec2::new(q.x, q.y) };
            let flat = |p: Vec3| { let q = f.dir_to_local(p); Vec2::new(q.x, q.y) };
            let mut pts: Vec<Vec2> = trace(&s, e).into_iter().map(to).collect();
            let Some(w) = way(&s, e, 1e-5) else { continue };
            let seg = match w {
                Way::Straight { a, b } => Seg2::Line { a: to(a), b: to(b) },
                Way::Round { c, u, v, sweep } => {
                    let (c, u, v) = (to(c), flat(u), flat(v));
                    let even = (u.norm() - v.norm()).abs() < 1e-7 && u.dot(v).abs() < 1e-7;
                    let whole = sweep > std::f64::consts::TAU - 1e-7;
                    if whole { pts = (0..96).map(|i| { let t = i as f64 / 96.0 * sweep; c + u * t.cos() + v * t.sin() }).collect(); }
                    let end = c + u * sweep.cos() + v * sweep.sin();
                    match (even, whole) { (true, true) => Seg2::Circle { center: c, r: u.norm(), ccw: true }, (true, false) => Seg2::Arc { a: c + u, b: end, center: c, ccw: u.cross(v) > 0.0 }, (false, true) => Seg2::Ellipse { center: c, a: u, b: v }, (false, false) => Seg2::EllipseArc { a: c + u, b: end, center: c, u, v } }
                }
                Way::Free { curve, .. } => { let poles = curve.poles.iter().map(|p| to(*p)).collect(); Seg2::Nurbs(kern_script::kernel::Nurbs { degree: curve.degree, knots: curve.knots, poles, weights: curve.weights }) }
            };
            left.push((vec![seg], pts));
        }
        // rows of them, end to end
        while let Some((mut segs, mut pts)) = left.pop() {
            let near = |a: Vec2, b: Vec2| a.dist(b) < 1e-5;
            loop {
                if segs.len() == 1 && matches!(segs[0], Seg2::Circle { .. } | Seg2::Ellipse { .. }) || pts.len() > 2 && near(pts[0], pts[pts.len() - 1]) { break; }
                let end = pts[pts.len() - 1];
                let Some(i) = left.iter().position(|l| near(l.1[0], end) || near(l.1[l.1.len() - 1], end)) else { break };
                let (s, p) = left.remove(i);
                let back = !near(p[0], end);
                for s in s { segs.push(if back { turned(s) } else { s }); }
                if back { pts.extend(p.into_iter().rev().skip(1)); } else { pts.extend(p.into_iter().skip(1)); }
            }
            if pts.len() < 3 { continue; }
            if near(pts[0], pts[pts.len() - 1]) { pts.pop(); }
            let turn: f64 = (0..pts.len()).map(|i| pts[i].cross(pts[(i + 1) % pts.len()])).sum();
            if turn < 0.0 { pts.reverse(); segs = segs.into_iter().rev().map(turned).collect(); }
            // the ends of neighbours are the same number
            for i in 0..segs.len() { let b = ends(&segs[i]).1; let n = (i + 1) % segs.len(); if segs.len() > 1 { begin(&mut segs[n], b); } }
            out.push(Outline::Loop { segs, pts });
        }
    }
    Ok(out)
}
fn turned(s: Seg2) -> Seg2 {
    match s {
        Seg2::Line { a, b } => Seg2::Line { a: b, b: a },
        Seg2::Arc { a, b, center, ccw } => Seg2::Arc { a: b, b: a, center, ccw: !ccw },
        Seg2::EllipseArc { a, b, center, u, v } => Seg2::EllipseArc { a: b, b: a, center, u, v: -v },
        Seg2::Circle { center, r, .. } => Seg2::Circle { center, r, ccw: true },
        Seg2::Ellipse { center, a, b } => if a.cross(b) < 0.0 { Seg2::Ellipse { center, a, b: -b } } else { Seg2::Ellipse { center, a, b } },
        Seg2::Nurbs(c) => Seg2::Nurbs(c.reversed()),
        Seg2::Spline(mut p) => { p.reverse(); Seg2::Spline(p) }
    }
}
fn ends(s: &Seg2) -> (Vec2, Vec2) {
    match s {
        Seg2::Line { a, b } | Seg2::Arc { a, b, .. } | Seg2::EllipseArc { a, b, .. } => (*a, *b),
        Seg2::Nurbs(c) => (c.poles[0], c.poles[c.poles.len() - 1]),
        Seg2::Spline(p) => (p[0], p[p.len() - 1]),
        Seg2::Circle { center, .. } | Seg2::Ellipse { center, .. } => (*center, *center),
    }
}
fn begin(s: &mut Seg2, p: Vec2) { match s { Seg2::Line { a, .. } | Seg2::Arc { a, .. } | Seg2::EllipseArc { a, .. } => *a = p, Seg2::Nurbs(c) => c.poles[0] = p, Seg2::Spline(l) => l[0] = p, _ => {} } }

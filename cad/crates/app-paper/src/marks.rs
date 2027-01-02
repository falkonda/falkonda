//! Lines that help to read a view: centre lines, crosses in holes, circles of holes, axes of symmetry, and where a view is cut or broken.

use crate::drawing::Dash;
use crate::known::Solid;
use crate::once::Of;
use crate::solid::Sits;
use crate::solids::Solids;
use crate::stand::{Plan, Stand};
use crate::trace::{Rect, Trace};
use kern_math::{Vec2, Vec3};
use std::f64::consts::{PI, TAU};

/// A chain line on the paper.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mark { pub trace: Trace, pub dash: Dash }

/// How far a centre line reaches past a circle of this radius on the paper.
pub(crate) fn past(r: f64) -> f64 { if r > 6.0 { 3.0 } else { 2.0 } }

/// Straight pieces in one line that belong together become one.
fn join(l: &mut Vec<(Vec2, Vec2)>, close: f64) {
    let mut i = 0;
    while i < l.len() {
        let mut j = i + 1;
        while j < l.len() {
            let ((a, b), (c, e)) = (l[i], l[j]);
            let Some(d) = (b - a).normalized() else { break };
            let on = |p: Vec2| d.cross(p - a).abs() < 0.02 * close.min(1.0);
            let (x, y) = ((c - a).dot(d), (e - a).dot(d));
            let len = a.dist(b);
            if on(c) && on(e) && x.min(y) <= len + close && x.max(y) >= -close { let (lo, hi) = (x.min(y).min(0.0), x.max(y).max(len)); l[i] = (a + d * lo, a + d * hi); l.remove(j); j = i + 1; } else { j += 1; }
        }
        i += 1;
    }
}

/// Which faces show any line in a view.
fn seen(all: &Solids, s: &Stand) -> Vec<Vec<bool>> {
    let all = all.at(s.lay);
    let mut out: Vec<Vec<bool>> = all.all.iter().map(|s| vec![false; s.faces.len()]).collect();
    let mut set = |b: u32, f: u32| if let Some(x) = out.get_mut(b as usize).and_then(|l| l.get_mut(f as usize)) { *x = true; };
    for i in &s.flat.lines { for o in &i.of { match *o { Of::Outline { body, face } | Of::Cut { body, face } => set(body, face), Of::Edge { body, edge } => for f in all.all[body as usize].edges[edge as usize].faces { set(body, f); } } } }
    out
}

/// All centre lines of a view, on the paper.
pub(crate) fn centres(all: &Solids, s: &Stand) -> Vec<Mark> {
    if !s.parts.is_empty() {
        let mut out: Vec<Mark> = vec![];
        // an axis right at a bend belongs to both planes
        for m in s.parts.iter().flat_map(|p| centres(all, p)) { if !out.iter().any(|o| m.trace.ends().iter().all(|p| o.trace.nearest(*p).1 < 0.01) && o.trace.nearest(m.trace.at(0.5)).1 < 0.01) { out.push(m); } }
        return out;
    }
    let all = all.at(s.lay);
    let (l, k) = (s.look, s.scale());
    let size = all.bounds().size().norm();
    if !size.is_finite() { return vec![]; }
    let e = 1e-6 * size + 1e-9;
    let (along, across) = (|d: Vec3| d.cross(l.to).norm() < 1e-6, |d: Vec3| d.dot(l.to).abs() < 1e-6);
    let seen = seen(all, s);
    // crosses by their middle and how far the largest circle around it reaches; straight axes
    let mut crosses: Vec<(Vec2, f64)> = vec![];
    let mut lines: Vec<(Vec2, Vec2)> = vec![];
    let mut out: Vec<(Trace, Dash)> = vec![];
    let mut radial: Vec<Vec2> = vec![];
    let mut cross = |c: Vec2, r: f64| match crosses.iter_mut().find(|x| x.0.dist(c) < 1e-3 / k) { Some(x) => x.1 = x.1.max(r), None => crosses.push((c, r)) };
    for (b, body) in all.all.iter().enumerate() {
        let f = all.features(b);
        let shows = |w: usize| f.walls[w].faces.iter().any(|x| seen[b][*x as usize]);
        for r in f.rings.iter().filter(|r| along(r.axis)) {
            if !r.holes.iter().any(|h| f.holes[*h].steps.iter().any(|s| shows(s.wall))) { continue; }
            let c = l.at(r.o);
            for h in &r.holes {
                let (p, hole) = (l.at(f.holes[*h].o), &f.holes[*h]);
                let far = hole.steps.iter().map(|s| s.d.max(s.e) * 0.5).fold(0.0, f64::max);
                let arm = far + past(far * k) / k;
                if let Some(d) = (p - c).normalized() { out.push((Trace::line(p - d * arm, p + d * arm), Dash::Chain(2))); }
                radial.push(p);
            }
            let p = l.at(f.holes[r.holes[0]].o) - c;
            out.push((Trace::Arc { c, r: r.r, from: p.y.atan2(p.x), sweep: TAU }, Dash::Chain(r.holes.len() as u32)));
            // the middle gets its cross as well, so that one sees where the circle is
            cross(c, 0.0);
        }
        for t in &f.slots {
            if !t.walls.iter().any(|w| shows(*w)) { continue; }
            let [p, q] = t.o.map(|o| l.at(o));
            if along(t.axis) {
                let Some(d) = (q - p).normalized() else { continue };
                let arm = t.r + past(t.r * k) / k;
                lines.push((p - d * arm, q + d * arm));
                for c in [p, q] { out.push((Trace::line(c - d.perp() * arm, c + d.perp() * arm), Dash::Chain(2))); radial.push(c); }
            }
        }
        for (i, w) in f.walls.iter().enumerate() {
            if !shows(i) { continue; }
            let r = w.r(w.lo).max(w.r(w.hi));
            match w.sits {
                Sits::Sphere { r, .. } => if w.hi - w.lo > 1.2 * r { cross(l.at(w.o + w.axis * w.sits_mid()), r) },
                Sits::Cylinder { .. } | Sits::Cone { .. } | Sits::Torus { .. } => {
                    // the end of a bar or of a slot has a middle too, a rounded edge has none
                    let half = !w.full() && w.sweep >= PI - 0.04 && matches!(w.sits, Sits::Cylinder { .. });
                    if !w.full() && !half { continue; }
                    if along(w.axis) { let c = l.at(w.o); if !radial.iter().any(|p| p.dist(c) < 1e-3 / k) { cross(c, if let Sits::Torus { major, minor, .. } = w.sits { major + minor } else { r }); } }
                    else if across(w.axis) && (w.full() || f.slots.iter().any(|s| s.walls.contains(&i))) { lines.push((l.at(w.at(w.lo)), l.at(w.at(w.hi)))); }
                }
                _ => {}
            }
        }
        if all.len() == 1 { lines.extend(mirrors(all, body, b, s, e)); }
    }
    // lines in one another become one, then all of them reach a little past the part
    join(&mut lines, 12.0 / k);
    for x in &mut lines { let Some(d) = (x.1 - x.0).normalized() else { continue }; (x.0, x.1) = (x.0 - d * (3.0 / k), x.1 + d * (3.0 / k)); }
    let mut arms: Vec<(Vec2, Vec2)> = vec![];
    for &(c, r) in &crosses {
        let arm = r + past(r * k) / k;
        for d in [s.axis, s.axis.perp()] {
            let (a, b) = (c - d * arm, c + d * arm);
            // an axis that runs through the middle anyway is the arm of the cross
            if lines.iter().any(|(p, q)| { let m = Trace::line(*p, *q); [a, b].iter().all(|x| m.nearest(*x).1 < 0.01 / k) }) { continue; }
            arms.push((a, b));
        }
    }
    let mut list: Vec<(Trace, Dash)> = lines.into_iter().map(|(a, b)| (Trace::line(a, b), Dash::Chain(1))).collect();
    list.extend(out);
    list.extend(arms.into_iter().map(|(a, b)| (Trace::line(a, b), Dash::Chain(2))));
    list.into_iter().filter(|(t, _)| t.is_finite() && !t.is_empty()).flat_map(|(t, dash)| {
        let l = s.lay(&t);
        let whole = l.len() == 1 && (l[0].len() - t.len() * k).abs() < 1e-6;
        l.into_iter().filter(|t| t.len() > 1.0).map(move |trace| Mark { trace, dash: if whole { dash } else { Dash::Chain(1) } }).collect::<Vec<_>>()
    }).collect()
}

/// Axes a part is the same on both sides of, where holes or slots stand on both sides of them.
fn mirrors(all: &Solids, body: &Solid, b: usize, s: &Stand, e: f64) -> Vec<(Vec2, Vec2)> {
    let (f, l) = (all.features(b), s.look);
    let (m, Some(on)) = (body.bounds.center(), s.own.or(s.flat.bounds)) else { return vec![] };
    let mut out = vec![];
    for (i, d) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
        if !f.even[i] || d.dot(l.to).abs() > 1e-6 { continue; }
        let pair = f.holes.iter().filter(|h| h.axis.cross(l.to).norm() < 1e-6).map(|h| h.o).chain(f.slots.iter().filter(|h| h.axis.cross(l.to).norm() < 1e-6).map(|t| (t.o[0] + t.o[1]) * 0.5)).any(|o| (o - m).dot(d).abs() > e);
        if !pair { continue; }
        let (n, c) = (Vec2::new(d.dot(l.right), d.dot(l.up)), l.at(m));
        let (Some(t), corners) = (n.perp().normalized(), [on.min, on.max, Vec2::new(on.min.x, on.max.y), Vec2::new(on.max.x, on.min.y)]) else { continue };
        let x = corners.map(|p| (p - c).dot(t));
        out.push((c + t * x.iter().copied().fold(f64::INFINITY, f64::min), c + t * x.iter().copied().fold(f64::NEG_INFINITY, f64::max)));
    }
    out
}

/// How far a centre line reaches from a place in a direction, on the paper.
pub(crate) fn reach(marks: &[Mark], p: Vec2, d: Vec2) -> f64 {
    marks.iter().filter_map(|m| match m.trace { Trace::Line { a, b } => {
        let n = (b - a).normalized()?;
        if n.cross(d).abs() > 1e-6 || n.cross(p - a).abs() > 0.02 { return None; }
        let (x, y) = ((a - p).dot(d), (b - p).dot(d));
        (x.min(y) <= 0.05).then_some(x.max(y))
    } _ => None }).fold(0.0, f64::max)
}

/// The line that shows where a section cuts, in the view it is taken from.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CutLine {
    /// From one end to the other over all steps.
    pub thin: Vec<(Vec2, Vec2)>,
    /// Ends and corners.
    pub thick: Vec<(Vec2, Vec2)>,
    /// From the end of the shaft to the tip.
    pub arrows: [(Vec2, Vec2); 2],
    /// Where the middle of a letter may stand, the best place first, for both ends, and which of them it is.
    pub letters: [Vec<Vec2>; 2],
    pub at: [usize; 2],
}

impl CutLine {
    /// All of it that lies in one line, as far as it reaches: a size that is taken from a hole on it begins where it ends.
    pub(crate) fn whole(&self) -> Vec<Mark> {
        let n = self.thin.len();
        self.thin.iter().enumerate().map(|(i, (a, b))| Mark { trace: Trace::line(if i == 0 { self.thick[0].1 } else { *a }, if i + 1 == n { self.thick[1].1 } else { *b }), dash: Dash::Chain(1) }).collect()
    }
}

/// Places for a letter beside an arrow: outwards from its tip, and along it to where one stands.
const LETTERS: [(f64, f64); 13] = [(3.6, 6.2), (3.6, 4.6), (3.6, 8.0), (-3.6, 6.2), (-3.6, 8.4), (0.0, 12.2), (3.6, 11.0), (-3.6, 11.0), (7.4, 6.2), (7.4, 9.5), (0.0, 14.5), (7.4, 13.0), (0.0, 17.0)];

/// `on` is the box around the view the line stands in; `k` makes everything larger with the pen.
pub(crate) fn cut_line(p: &Stand, plan: &Plan, k: f64) -> Option<CutLine> {
    let b = p.own?;
    if !plan.way.is_empty() { return bent_line(p, plan, k); }
    let (side, from) = (plan.side, plan.from);
    let corners = [b.min, b.max, Vec2::new(b.min.x, b.max.y), Vec2::new(b.max.x, b.min.y)];
    let ends = |d: Vec2| corners.iter().map(|c| c.dot(d)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, x| (a.0.min(x), a.1.max(x)));
    let ((lo, hi), (_, near)) = (ends(side), ends(from));
    let (first, last) = (plan.runs.first()?, plan.runs.last()?);
    let at = |x: f64, y: f64| side * x + from * y;
    // the way on the paper: past the outline at both ends, over all steps
    let paper = |x: f64, y: f64| p.fold.on(at(x, y));
    let (s, f) = (p.fold.dir(side), p.fold.dir(from));
    let mut way: Vec<Vec2> = vec![];
    if first.from.is_finite() { way.push(paper(first.from, near) + f * (4.0 * k)); } else { way.push(paper(lo, first.near) - s * (4.0 * k)); }
    if first.from.is_finite() { way.push(paper(first.from, first.near)); }
    for w in plan.runs.windows(2) { way.push(paper(w[0].to, w[0].near)); way.push(paper(w[1].from, w[1].near)); }
    if last.to.is_finite() { way.push(paper(last.to, last.near)); way.push(paper(last.to, near) + f * (4.0 * k)); } else { way.push(paper(hi, last.near) + s * (4.0 * k)); }
    way.dedup_by(|a, b| a.dist(*b) < 1e-9);
    if way.len() < 2 { return None; }
    let n = way.len();
    let mut out = CutLine { thin: way.windows(2).map(|w| (w[0], w[1])).collect(), ..CutLine::default() };
    let out_of = |a: Vec2, b: Vec2| (a - b).normalized().unwrap_or(s);
    for (i, (end, next)) in [(way[0], way[1]), (way[n - 1], way[n - 2])].into_iter().enumerate() {
        let d = out_of(end, next);
        // the thick end lies wholly outside of the part
        out.thick.push((end - d * (0.5 * k), end + d * (6.5 * k)));
        let m = end + d * (3.5 * k);
        let down = d.dot(f).abs() > 0.5;
        // where the line itself runs with the arrow it points along it
        let tip = if down { end + d * (6.5 * k) } else { m + f * (0.35 * k) };
        out.arrows[i] = (tip + f * (8.6 * k), tip);
        let o = if down { s * if i == 0 { -1.0 } else { 1.0 } } else { d };
        out.letters[i] = LETTERS.map(|(u, h)| tip + o * (u * k) + f * (h * k)).to_vec();
    }
    bends(&mut out, &way, k);
    Some(out)
}

/// Every corner of a cutting line is thick.
fn bends(out: &mut CutLine, way: &[Vec2], k: f64) {
    for i in 1..way.len() - 1 {
        for q in [way[i - 1], way[i + 1]] { let d = (q - way[i]).normalized().unwrap_or_default(); let l = (3.0 * k).min(0.4 * q.dist(way[i])); out.thick.push((way[i], way[i] + d * l)); }
    }
}

/// The line of a section that is unfolded: each piece as it leans, and the arrow at each end square to its own piece.
fn bent_line(p: &Stand, plan: &Plan, k: f64) -> Option<CutLine> {
    let b = p.own?;
    let mut way: Vec<Vec2> = plan.way.iter().map(|q| p.fold.on(*q)).collect();
    let n = way.len();
    let on = Rect::of([p.fold.on(b.min), p.fold.on(b.max)]);
    let eyes = crate::unfold::eyes(&plan.way);
    // on to where the line leaves the part, and a little further
    let out_of = |a: Vec2, d: Vec2| { let far = |x: f64, d: f64, lo: f64, hi: f64| if d.abs() < 1e-9 { f64::INFINITY } else if d > 0.0 { (hi - x) / d } else { (lo - x) / d }; a + d * (far(a.x, d.x, on.min.x, on.max.x).min(far(a.y, d.y, on.min.y, on.max.y)).max(0.0).min(1e5) + 4.0 * k) };
    let d = [(way[0] - way[1]).normalized()?, (way[n - 1] - way[n - 2]).normalized()?];
    (way[0], way[n - 1]) = (out_of(way[0], d[0]), out_of(way[n - 1], d[1]));
    let mut out = CutLine { thin: way.windows(2).map(|w| (w[0], w[1])).collect(), ..CutLine::default() };
    for (i, (end, f)) in [(way[0], eyes.first()?), (way[n - 1], eyes.last()?)].into_iter().enumerate() {
        let (d, f) = (d[i], p.fold.dir(*f));
        out.thick.push((end - d * (0.5 * k), end + d * (6.5 * k)));
        let tip = end + d * (3.5 * k) + f * (0.35 * k);
        out.arrows[i] = (tip + f * (8.6 * k), tip);
        out.letters[i] = LETTERS.map(|(u, h)| tip + d * (u * k) + f * (h * k)).to_vec();
    }
    bends(&mut out, &way, k);
    Some(out)
}

/// The arrow that shows where one stands for a view from the side, with its letter.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Pointer { /** From the end of the shaft to the tip, the best place first. */ pub ways: Vec<(Vec2, Vec2)>, /** The middle of the letter for each. */ pub letters: Vec<Vec2>, pub at: usize }

/// `d` is the direction on the paper from the part to who looks at it, `at` what is looked at: a line, or all of the view.
pub(crate) fn pointer(p: &Stand, d: Vec2, at: Option<(Vec2, Vec2)>, k: f64) -> Option<Pointer> {
    let b = p.own?;
    let on = Rect::of([p.fold.on(b.min), p.fold.on(b.max)]);
    let n = d.perp();
    let c = [on.min, on.max, Vec2::new(on.min.x, on.max.y), Vec2::new(on.max.x, on.min.y)];
    let span = |v: Vec2| c.iter().map(|c| c.dot(v)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, x| (a.0.min(x), a.1.max(x)));
    // in front of what is looked at, or of the side of the view it is seen from
    let (a, z) = at.unwrap_or_else(|| { let ((lo, hi), (_, far)) = (span(n), span(d)); (n * lo + d * far, n * hi + d * far) });
    let len = a.dist(z);
    let mut out = Pointer::default();
    for lift in [2.5, 9.0, 16.0, 26.0, 40.0] { for t in [0.5, 0.25, 0.75, 0.1, 0.9] {
        if len < 12.0 * k && t != 0.5 { continue; }
        let tip = a.lerp(z, t) + d * (lift * k);
        let end = tip + d * (9.0 * k);
        for s in [1.0, -1.0] { out.ways.push((end, tip)); out.letters.push(end - d * (1.5 * k) + n * (s * 4.6 * k)); }
        out.ways.push((end, tip));
        out.letters.push(end + d * (4.2 * k));
    } }
    Some(out)
}

/// What a view is cut off by, where there is something of the part to cut: wavy, or straight with a zigzag in the middle of each piece.
pub(crate) fn torn(all: &Solids, s: &Stand) -> Vec<Trace> {
    let Some(c) = &s.crop else { return vec![] };
    if s.round.is_some() { return vec![]; }
    let all = all.at(s.lay);
    let lines: Vec<&Trace> = s.flat.lines.iter().filter(|l| l.kind == crate::once::Kind::Visible).map(|l| &l.trace).collect();
    // pieces over the part, each as the places it runs through
    let mut out: Vec<Vec<Vec2>> = vec![];
    for (a, b) in c.sides() {
        let t = Trace::line(a, b);
        let mut k = vec![0.0];
        k.extend(crate::region::crossings(&t, lines.iter().copied()));
        k.push(1.0);
        for w in k.windows(2) {
            let m = a.lerp(b, 0.5 * (w[0] + w[1]));
            let (q, m) = s.part(m);
            let near = q.plan.as_ref().and_then(|l| { let x = m.dot(l.side); l.runs.iter().find(|r| x >= r.from && x < r.to).map(|r| r.near) }).unwrap_or(f64::INFINITY);
            if !crate::region::covered(all, &q.look, near, m) { continue; }
            let (p, z) = (a.lerp(b, w[0]), a.lerp(b, w[1]));
            match out.last_mut() { Some(l) if l[l.len() - 1].dist(p) < 1e-9 => l.push(z), _ => out.push(vec![p, z]) }
        }
    }
    // it goes on over its start
    if out.len() > 1 && out[0][0].dist(out[out.len() - 1][out[out.len() - 1].len() - 1]) < 1e-9 { let first = out.remove(0); if let Some(l) = out.last_mut() { l.extend(first.into_iter().skip(1)); } }
    if !c.wavy { for l in &mut out { zigzag(l, s.scale()); } }
    out.into_iter().flat_map(|l| s.fold.trace(&Trace::Run(l))).flat_map(|t| t.inside(&s.area)).filter(|t| t.len() > 0.4).collect()
}

/// A bend to both sides in the middle of each straight piece that has room for it.
fn zigzag(l: &mut Vec<Vec2>, scale: f64) {
    let k = 1.0 / scale;
    let was = std::mem::take(l);
    let mut i = 0;
    while i + 1 < was.len() {
        let a = was[i];
        let Some(d) = (was[i + 1] - a).normalized() else { i += 1; continue };
        while i + 2 < was.len() && (was[i + 2] - was[i + 1]).normalized().is_none_or(|e| e.dist(d) < 1e-9) { i += 1; }
        let b = was[i + 1];
        l.push(a);
        if a.dist(b) > 8.0 * k { let (m, n) = ((a + b) * 0.5, d.perp()); l.extend([m - d * (1.6 * k), m - d * (0.8 * k) + n * (1.3 * k), m + d * (0.8 * k) - n * (1.3 * k), m + d * (1.6 * k)]); }
        i += 1;
        if i + 1 == was.len() { l.push(b); }
    }
}

/// The lines at both sides of what a broken view leaves out: thin, with a bend in the middle, a little longer than the part.
pub(crate) fn breaks(s: &Stand) -> Vec<Vec<Vec2>> {
    let Some(b) = s.own else { return vec![] };
    let on = Rect::of([s.fold.on(b.min), s.fold.on(b.max)]);
    let mut out = vec![];
    for (up, gaps) in [(false, &s.fold.x), (true, &s.fold.y)] {
        for g in gaps { for x in [g.from, g.to] {
            let q = s.fold.on(if up { Vec2::new(b.min.x, x) } else { Vec2::new(x, b.min.y) });
            if x < (if up { b.min.y } else { b.min.x }) || x > (if up { b.max.y } else { b.max.x }) { continue; }
            let (lo, hi, at) = if up { (on.min.x - 2.5, on.max.x + 2.5, q.y) } else { (on.min.y - 2.5, on.max.y + 2.5, q.x) };
            let put = |along: f64, side: f64| if up { Vec2::new(along, at + side) } else { Vec2::new(at + side, along) };
            let n = (((hi - lo) / 45.0).round() as usize).max(1);
            let mut l = vec![put(lo, 0.0)];
            for i in 0..n { let m = lo + (hi - lo) * (i as f64 + 0.5) / n as f64; l.extend([put(m - 1.6, 0.0), put(m - 0.8, 1.3), put(m + 0.8, -1.3), put(m + 1.6, 0.0)]); }
            l.push(put(hi, 0.0));
            out.push(l);
        } }
    }
    out
}

/// Where a flat sheet is bent and what is pressed into it: thin lines, as ISO 128 has them.
pub(crate) fn creases(all: &Solids, s: &Stand) -> Vec<Trace> {
    if s.lay != crate::solids::Lay::Flat || s.plan.is_some() || s.look.to.cross(Vec3::Z).norm() > 1e-9 { return vec![]; }
    let at = |p: Vec2| s.look.at(Vec3::new(p.x, p.y, 0.0));
    all.at(s.lay).creases.iter().flat_map(|c| &c.at).flat_map(|(a, b)| s.lay(&Trace::line(at(*a), at(*b))))
        .chain(all.at(s.lay).forms.iter().filter(|q| q.ring.len() > 2).flat_map(|q| s.lay(&Trace::Run(q.ring.iter().chain(q.ring.first()).map(|p| at(*p)).collect())))).collect()
}

/// Threads as ISO 6410 shows them: a thin line where the cylinder ends that is not there, as three quarters of a circle from the front.
pub(crate) fn threads(all: &Solids, s: &Stand) -> Vec<Trace> {
    if !s.parts.is_empty() { return s.parts.iter().flat_map(|p| threads(all, p)).collect(); }
    let all = all.at(s.lay);
    let l = s.look;
    let mut out = vec![];
    if !all.all.iter().any(|b| b.faces.iter().any(|f| f.thread.is_some())) { return out; }
    let seen = seen(all, s);
    for (b, body) in all.all.iter().enumerate() {
        let f = all.features(b);
        for w in &f.walls {
            let Some(t) = w.faces.iter().find_map(|i| body.faces[*i as usize].thread.as_ref()) else { continue };
            let Sits::Cylinder { r, .. } = w.sits else { continue };
            if !t.d.is_finite() || t.d <= 0.0 || !w.faces.iter().any(|i| seen[b][*i as usize]) { continue; }
            // of a hole the outer line is thin, of a bolt the inner one
            let pitch = t.name.split(['×', 'x']).nth(1).and_then(|p| p.trim().parse::<f64>().ok()).or_else(|| crate::fits::coarse_pitch(t.d)).unwrap_or(0.15 * t.d);
            let q = if w.hollow { 0.5 * t.d } else { 0.5 * t.d - 0.6134 * pitch };
            if (q - r).abs() * s.scale() < 0.15 || q <= 0.0 { continue; }
            let hole = f.holes.iter().find(|h| h.steps.iter().any(|x| f.walls[x.wall].faces == w.faces));
            if w.axis.cross(l.to).norm() < 1e-6 { out.push(Trace::Arc { c: l.at(w.o), r: q, from: 0.17, sweep: 1.5 * PI }); } else if w.axis.dot(l.to).abs() < 1e-6 {
                // from the mouth as deep as it is cut
                let (mut lo, mut hi) = (w.lo, w.hi);
                if let Some(d) = t.depth.filter(|d| *d < hi - lo) { if hole.is_some_and(|h| h.axis.dot(w.axis) < 0.0) { hi = lo + d; } else { lo = hi - d; } }
                let d = l.at(w.axis).perp().normalized().unwrap_or(Vec2::new(1.0, 0.0));
                for x in [q, -q] { out.push(Trace::line(l.at(w.at(lo)) + d * x, l.at(w.at(hi)) + d * x)); }
                if hi - lo < w.hi - w.lo - 1e-9 { let e = if hole.is_some_and(|h| h.axis.dot(w.axis) < 0.0) { hi } else { lo }; out.push(Trace::line(l.at(w.at(e)) - d * q, l.at(w.at(e)) + d * q)); }
            }
        }
    }
    out.iter().filter(|t| t.is_finite()).flat_map(|t| s.lay(t)).collect()
}

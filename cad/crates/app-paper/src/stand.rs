//! Where every view stands on the paper, what it shows, and how a place on the part gets there.

use crate::refs::{GONE, Spot};
use ecad_say::{Said, Word, say};
use crate::see::Flat;
use crate::sheet::{Cutting, Half, SCALES, Sheet, View, ViewId, What};
use crate::solids::{How, Lay, Slice, Solids};
use crate::space::Look;
use crate::trace::{Border, Put, Rect, Trace};
use kern_math::Vec2;
use std::sync::Arc;

/// Pieces shorter than this on the paper take the look of what is beside them.
const CRUMB: f64 = 0.2;
/// How wide the gap of a broken view is on the paper.
const GAP: f64 = 4.0;

/// A stretch that is left out, and how much shorter the view gets by it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Gap { pub from: f64, pub to: f64, pub less: f64 }

/// From a view to the paper: moved, grown, and shortened where a long part is broken.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fold {
    /// This place of the view lands at `at`.
    pub o: Vec2,
    pub at: Vec2,
    pub scale: f64,
    pub x: Vec<Gap>,
    pub y: Vec<Gap>,
}

impl Fold {
    fn one(x: f64, l: &[Gap]) -> f64 {
        let mut y = x + 0.5 * l.iter().map(|g| g.less).sum::<f64>();
        for g in l { if x >= g.to { y -= g.less; } else if x > g.from { y -= g.less * (x - g.from) / (g.to - g.from); } }
        y
    }
    pub(crate) fn on(&self, p: Vec2) -> Vec2 { Vec2::new(self.at.x + self.scale * (Self::one(p.x, &self.x) - self.o.x), self.at.y - self.scale * (Self::one(p.y, &self.y) - self.o.y)) }
    pub(crate) fn dir(&self, d: Vec2) -> Vec2 { Vec2::new(d.x, -d.y) }
    /// The place of the view that is shown at a place of the paper.
    pub(crate) fn back(&self, q: Vec2) -> Vec2 {
        let one = |y: f64, l: &[Gap]| {
            let mut y = y - 0.5 * l.iter().map(|g| g.less).sum::<f64>();
            for g in l { if y >= g.to - g.less { y += g.less; } else if y > g.from { y = g.from + (y - g.from) / (g.to - g.less - g.from) * (g.to - g.from); } }
            y
        };
        Vec2::new(one(self.o.x + (q.x - self.at.x) / self.scale, &self.x), one(self.o.y - (q.y - self.at.y) / self.scale, &self.y))
    }
    /// The pieces that stay, and how far each moves.
    fn pieces(l: &[Gap]) -> Vec<(f64, f64, f64)> {
        let mut out = vec![];
        let (mut from, mut by) = (f64::NEG_INFINITY, 0.5 * l.iter().map(|g| g.less).sum::<f64>());
        for g in l { out.push((from, g.from, by)); (from, by) = (g.to, by - g.less); }
        out.push((from, f64::INFINITY, by));
        out
    }
    pub(crate) fn trace(&self, t: &Trace) -> Vec<Trace> {
        let put = |dx: f64, dy: f64| Put { o: Vec2::new(self.at.x + self.scale * (dx - self.o.x), self.at.y - self.scale * (dy - self.o.y)), x: self.scale, y: -self.scale };
        if self.x.is_empty() && self.y.is_empty() { return vec![t.moved(&put(0.0, 0.0))]; }
        let b = t.bounds();
        let (xs, ys) = (Self::pieces(&self.x), Self::pieces(&self.y));
        let mut out = vec![];
        for (x0, x1, dx) in &xs { for (y0, y1, dy) in &ys {
            if b.max.x < *x0 || b.min.x > *x1 || b.max.y < *y0 || b.min.y > *y1 { continue; }
            let inside = |p: Vec2| p.x >= *x0 && p.x <= *x1 && p.y >= *y0 && p.y <= *y1;
            let (x, y) = (Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0));
            out.extend(t.within(&[(x, *x0), (x, *x1), (y, *y0), (y, *y1)].map(|(n, at)| Border::Straight { n, at }), inside).iter().map(|t| t.moved(&put(*dx, *dy))));
        } }
        out
    }
}

/// How a section cuts, told in the view it is taken from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plan {
    pub of: ViewId,
    /// Where one stands, and the direction the line runs in.
    pub from: Vec2,
    pub side: Vec2,
    pub runs: Vec<Slice>,
    pub half: bool,
}

/// A view in its place.
pub(crate) struct Stand {
    pub id: ViewId,
    /// Its place in the list of views.
    pub no: usize,
    pub look: Look,
    pub flat: Arc<Flat>,
    pub fold: Fold,
    /// A detail shows only what is inside of a circle.
    pub round: Option<(Vec2, f64)>,
    pub plan: Option<Plan>,
    /// The box around its lines on the paper.
    pub on: Rect,
    /// Around the paper, as far again as it is long. What is further away is not drawn.
    pub area: Rect,
    pub trouble: Option<Said>,
    /// How it has the parts.
    pub lay: Lay,
    /// How thick the sheet is that it shows flat.
    pub thick: Option<f64>,
}

impl Stand {
    pub(crate) fn scale(&self) -> f64 { self.fold.scale }
    /// A line of the view as pieces on the paper.
    pub(crate) fn lay(&self, t: &Trace) -> Vec<Trace> {
        let l: Vec<Trace> = match self.round {
            None => self.fold.trace(t),
            Some((c, r)) if t.bounds().meets(&Rect::of([c]).grown(r)) => t.within(&[Border::Round { c, r }], |p| p.dist(c) <= r).iter().flat_map(|t| self.fold.trace(t)).collect(),
            _ => vec![],
        };
        l.iter().flat_map(|t| t.inside(&self.area)).collect()
    }
    /// What of the view may be on the paper.
    pub(crate) fn field(&self) -> Rect { let a = &self.area; Rect::of([a.min, a.max].map(|q| self.fold.back(q))) }
}

/// No drawing is larger than 10 000:1 or smaller than 1:1 000 000, whatever a number says.
pub(crate) fn sane(s: f64) -> f64 { if s.is_finite() && s > 0.0 { s.clamp(1e-6, 1e4) } else { 1.0 } }
/// Around a paper, as far again as it is long.
pub(crate) fn around(paper: Vec2) -> Rect { Rect::of([Vec2::ZERO, paper]).grown(paper.x.max(paper.y)) }
/// The scale of ISO 5455 that is nearest from below.
pub(crate) fn usual(s: f64) -> f64 { SCALES.into_iter().find(|x| *x <= s * (1.0 + 1e-9)).unwrap_or(s) }

impl Sheet {
    /// The scale of a view, its own or the one it takes over.
    pub fn scale_of(&self, id: ViewId) -> f64 {
        let (mut now, mut times) = (id, 1.0);
        for _ in 0..=self.views.len() {
            let Some(v) = self.view(now) else { break };
            if let Some(s) = v.scale.filter(|s| s.is_finite() && *s > 0.0) { return sane(s * times); }
            if let What::Detail { .. } = v.what { times *= 2.0; }
            match v.what.of() { Some(of) => now = of, None => break }
        }
        sane(self.scale * times)
    }

    /// All views in their places, in the order of the list.
    pub(crate) fn stands(&self, all: &Solids) -> Vec<Stand> {
        let mut out: Vec<Option<Stand>> = self.views.iter().map(|_| None).collect();
        // a view may come before the one it is made from
        for _ in 0..self.views.len() {
            let mut more = false;
            for (no, v) in self.views.iter().enumerate() {
                if out[no].is_some() { continue; }
                let of = match v.what.of() { None => None, Some(id) => match out.iter().flatten().find(|s| s.id == id) { Some(s) => Some(s), None => continue } };
                let s = self.stand(all, no, v, of);
                out[no] = Some(s);
                more = true;
            }
            if !more { break; }
        }
        out.into_iter().flatten().collect()
    }

    fn stand(&self, all: &Solids, no: usize, v: &View, of: Option<&Stand>) -> Stand {
        let scale = self.scale_of(v.id);
        let lay = if v.flat || of.is_some_and(|p| p.lay == Lay::Flat) { Lay::Flat } else if v.apart || of.is_some_and(|p| p.lay == Lay::Apart) { Lay::Apart } else { Lay::Whole };
        let bent = lay == Lay::Flat && !all.unfolds();
        let all = all.at(lay);
        let how = How { hidden: v.hidden, crumb: CRUMB / scale };
        let (mut trouble, mut round, mut plan, mut at) = (bent.then(|| say!("The part can not be laid flat any more, so this view shows it as it is.")), None, None, v.at);
        let (look, flat) = match (&v.what, of) {
            (What::Section { from, cut, .. }, Some(p)) => {
                let look = p.look.beside(*from);
                let (l, lost) = self.plan(all, p, *from, cut);
                if lost { trouble = Some(say!("What section {} cuts through is gone. It stays where it was.", section_name(&v.name))); }
                let along = Vec2::new(l.side.x, l.side.y);
                let flat = all.section_but(&look, along, &l.runs, &v.turned, how);
                plan = Some(l);
                (look, flat)
            }
            (What::Beside { from, .. }, Some(p)) => { let l = p.look.beside(*from); (l, all.view(&l, how)) }
            (What::Detail { at, r, .. }, Some(p)) => {
                let place = place(all, &p.look, at);
                if all.find(at).is_none() { trouble = Some(say!("What detail {} shows is gone. It stays where it was.", v.name)); }
                round = Some((place, r.abs().max(1e-9)));
                // the lines of the view it is taken from, but judged for its own size
                let flat = match &p.plan { Some(l) => all.section_but(&p.look, l.side, &l.runs, self.view(p.id).map_or(&[], |v| &v.turned), how), None => all.view(&p.look, how) };
                (p.look, flat)
            }
            (What::From(l), _) => (*l, all.view(l, how)),
            _ => (Look::FRONT, all.view(&Look::FRONT, how)),
        };
        let mid = all.bounds();
        let mid = if mid.is_empty() { Vec2::ZERO } else { look.at(mid.center()) };
        // in line with the view it belongs to
        let mut gaps = [false, true].map(|up| own_gaps(v, up, scale, mid));
        if let (Some(p), What::Beside { from, .. } | What::Section { from, .. }) = (of, &v.what) && !v.loose {
            let d = from.normalized().unwrap_or(Vec2::new(1.0, 0.0));
            let d = Vec2::new(d.x, -d.y) * if self.third { 1.0 } else { -1.0 };
            at = p.fold.at + d * (v.at - p.fold.at).dot(d).abs();
            if d.x.abs() < 1e-9 { gaps[0] = p.fold.x.clone(); }
            if d.y.abs() < 1e-9 { gaps[1] = p.fold.y.clone(); }
        }
        let o = round.map_or(mid, |r| r.0);
        if round.is_some() { gaps = [vec![], vec![]]; }
        let [x, y] = gaps;
        let fold = Fold { o, at, scale, x, y };
        let on = match (round, flat.bounds) {
            (Some((c, r)), _) => Rect::of([fold.on(c)]).grown(r * scale),
            (None, Some(b)) => Rect::of([fold.on(b.min), fold.on(b.max)]),
            _ => Rect::of([at]),
        };
        Stand { id: v.id, no, look, flat, fold, round, plan, on, area: around(self.size()), trouble, lay, thick: (lay == Lay::Flat && !bent).then(|| all.bounds().size().z) }
    }

    /// The pieces of a section, in the view it is taken from. Tells as well whether something it needs is gone.
    fn plan(&self, all: &Solids, p: &Stand, from: Vec2, cut: &Cutting) -> (Plan, bool) {
        let from = from.normalized().unwrap_or(Vec2::new(1.0, 0.0));
        let side = from.perp();
        let mut lost = false;
        let mut at = |r: &crate::refs::Ref| { lost |= all.find(r).is_none(); place(all, &p.look, r) };
        let mut l: Vec<(f64, f64, Option<f64>, f64)> = cut.through.iter().map(|c| { let q = at(&c.at); (q.dot(side), q.dot(from), c.until.as_ref().map(|u| at(u).dot(side)), wide(all, &p.look, &c.at)) }).collect();
        if l.is_empty() { let m = all.bounds(); let q = if m.is_empty() { Vec2::ZERO } else { p.look.at(m.center()) }; l.push((q.dot(side), q.dot(from), None, 0.0)); }
        let border = l[0].0;
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut runs: Vec<Slice> = vec![];
        let mut start = f64::NEG_INFINITY;
        for (i, (x, near, until, r)) in l.iter().enumerate() {
            // the step stands in the middle of what is between both
            let end = match l.get(i + 1) { None => f64::INFINITY, Some(n) => until.filter(|u| *u > *x && *u < n.0).unwrap_or(if x + r < n.0 - n.3 { 0.5 * (x + r + n.0 - n.3) } else { 0.5 * (x + n.0) }) };
            match runs.last_mut() { Some(r) if (r.near - near).abs() < 1e-7 => r.to = end, _ => runs.push(Slice { from: start, to: end, near: *near }) }
            start = end;
        }
        match cut.half {
            Some(Half::Low) => for r in &mut runs { r.to = r.to.min(border); },
            Some(Half::High) => for r in &mut runs { r.from = r.from.max(border); },
            None => {}
        }
        runs.retain(|r| r.from < r.to);
        (Plan { of: p.id, from, side, runs, half: cut.half.is_some() }, lost)
    }

    /// What is wrong with a sheet as the part is now, in whole sentences: views and sizes that lost what they were taken from.
    pub fn troubles(&self, all: &Solids) -> Vec<Trouble> {
        let stands = self.stands(all);
        let mut out: Vec<Trouble> = stands.iter().filter_map(|s| Some(Trouble { view: Some(s.id), size: None, table: None, why: s.trouble.clone()? })).collect();
        for s in &self.sizes { let all = all.at(self.lay(s.view)); if s.what.refs().iter().any(|r| !all.has(r)) { out.push(Trouble { view: None, size: Some(s.id), table: None, why: say!("{}: {}", Word(s.what.name()), GONE.inside()) }); } }
        out
    }
}

/// Something that no longer works, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble { pub view: Option<ViewId>, pub size: Option<crate::sheet::SizeId>, pub table: Option<crate::sheet::TableId>, pub why: Said }

pub(crate) fn section_name(letter: &str) -> String { if letter.is_empty() { String::new() } else { format!("{letter}-{letter}") } }

/// Where something is in a view, or where it was last seen.
pub(crate) fn place(all: &Solids, l: &Look, r: &crate::refs::Ref) -> Vec2 {
    let Some(f) = all.find(r) else { return l.at(r.near) };
    match all.spot_of(l, f) {
        Ok(Spot::Point(p)) => p,
        Ok(Spot::Round { c, .. }) => c,
        Ok(Spot::Line { a, b } | Spot::Axis { a, b, .. }) => (a + b) * 0.5,
        Err(_) => l.at(all.middle(f)),
    }
}

/// How far a hole reaches around its middle, seen from the front.
fn wide(all: &Solids, l: &Look, r: &crate::refs::Ref) -> f64 {
    let Some(f) = all.find(r) else { return 0.0 };
    match crate::told::hole_of(all, f) {
        Some((b, h)) if all.features(b).holes[h].axis.cross(l.to).norm() < 1e-6 => all.features(b).holes[h].steps.iter().map(|s| 0.5 * s.d.max(s.e)).fold(0.0, f64::max),
        _ => match all.spot_of(l, f) { Ok(Spot::Round { r, .. }) => r, _ => 0.0 },
    }
}

fn own_gaps(v: &View, up: bool, scale: f64, mid: Vec2) -> Vec<Gap> {
    let m = if up { mid.y } else { mid.x };
    let mut l: Vec<(f64, f64)> = v.breaks.iter().filter(|b| b.up == up && b.from.is_finite() && b.to.is_finite()).map(|b| (m + b.from.min(b.to), m + b.from.max(b.to))).collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Gap> = vec![];
    for (from, to) in l {
        if let Some(g) = out.last_mut() && from <= g.to { g.to = g.to.max(to); continue; }
        out.push(Gap { from, to, less: 0.0 });
    }
    for g in &mut out { g.less = g.to - g.from - GAP / scale; }
    // what is no longer than the gap itself stays
    out.retain(|g| g.less > 0.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_view_moves_together() {
        let f = Fold { o: Vec2::new(50.0, 0.0), at: Vec2::new(100.0, 100.0), scale: 2.0, x: vec![Gap { from: 20.0, to: 60.0, less: 38.0 }, Gap { from: 70.0, to: 90.0, less: 18.0 }], y: vec![] };
        // what stays keeps its length, and all of it stands around the middle
        let x = |x: f64| f.on(Vec2::new(x, 0.0)).x;
        assert!((x(20.0) - x(0.0) - 40.0).abs() < 1e-9 && (x(70.0) - x(60.0) - 20.0).abs() < 1e-9 && (x(100.0) - x(90.0) - 20.0).abs() < 1e-9);
        assert!((x(60.0) - x(20.0) - 4.0).abs() < 1e-9 && (x(0.0) + x(100.0) - 200.0).abs() < 1e-9);
        for p in [-5.0, 3.0, 20.0, 40.0, 65.0, 80.0, 99.0] { assert!((f.back(f.on(Vec2::new(p, 7.0))) - Vec2::new(p, 7.0)).norm() < 1e-9, "{p}"); }
        let l = f.trace(&Trace::line(Vec2::new(0.0, 1.0), Vec2::new(100.0, 1.0)));
        assert_eq!(l.len(), 3);
        assert!(l.iter().all(|t| (t.at(0.0).y - 98.0).abs() < 1e-9));
        assert!((l.iter().map(|t| t.len()).sum::<f64>() - 80.0).abs() < 1e-9);
    }

    #[test]
    fn scales_are_rounded_down() { assert_eq!((usual(0.9), usual(1.0), usual(3.3), usual(0.21)), (0.5, 1.0, 2.0, 0.2)); }
}

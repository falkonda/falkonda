//! Where every view stands on the paper, what it shows, and how a place on the part gets there.

use crate::refs::{GONE, Spot};
use ecad_say::{Said, Word, say};
use crate::once::{Ink, Of};
use crate::refs::{Found, Ref};
use crate::region::{Region, wavy};
use crate::see::Flat;
use crate::sheet::{Crop, Cutting, Half, SCALES, Sheet, View, ViewId, What};
use crate::solids::{How, Lay, Slice, Solids};
use crate::solid::Sits;
use crate::space::Look;
use crate::trace::{Border, Put, Rect, Trace};
use crate::unfold::{self, Leaf};
use kern_math::{Vec2, Vec3};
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
    /// Of one that is unfolded: the places it runs through, one after the other. It has no runs then.
    pub way: Vec<Vec2>,
}

/// A view in its place.
pub(crate) struct Stand {
    pub id: ViewId,
    /// Its place in the list of views.
    pub no: usize,
    pub look: Look,
    pub flat: Arc<Flat>,
    /// The box around what is left of it.
    pub own: Option<Rect>,
    pub fold: Fold,
    /// A detail shows only what is inside of a circle.
    pub round: Option<(Vec2, f64)>,
    /// One plane of a section that is unfolded shows only what is between two places along a direction, and in the whole view it stands this much further on.
    pub strip: Option<(Vec2, f64, f64)>,
    pub shift: f64,
    /// Of one that shows nothing but a face: the area of that.
    pub face: Option<Region>,
    /// What it is cut off by.
    pub crop: Option<Region>,
    /// The planes of a section that is unfolded. What is in space is found through these, as each of them looks another way.
    pub parts: Vec<Stand>,
    /// The direction crosses in it stand in.
    pub axis: Vec2,
    /// How far it is turned on the sheet, counter-clockwise.
    pub turn: f64,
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
        let mut l: Vec<Trace> = match self.strip { None => vec![t.clone()], Some((d, lo, hi)) => unfold::strip(t, d, lo, hi) };
        if let Some(c) = &self.crop { l = l.iter().flat_map(|t| c.clip(t)).collect(); }
        if let Some((c, r)) = self.round { let on = Rect::of([c]).grown(r); l = l.iter().filter(|t| t.bounds().meets(&on)).flat_map(|t| t.within(&[Border::Round { c, r }], |p| p.dist(c) <= r)).collect(); }
        let l = l.iter().flat_map(|t| self.fold.trace(t));
        l.flat_map(|t| t.inside(&self.area)).collect()
    }
    /// What of the view may be on the paper.
    /// Whether something is left out of it, other than by a circle.
    pub(crate) fn clipped(&self) -> bool { self.strip.is_some() || self.crop.is_some() }
    /// Whether a place of it is shown.
    pub(crate) fn shows(&self, p: Vec2) -> bool { self.strip.is_none_or(|(d, lo, hi)| { let (x, e) = (p.dot(d), 1e-6 * (1.0 + p.norm())); x >= lo - e && x <= hi + e }) && self.crop.as_ref().is_none_or(|c| c.has(p)) }
    /// The plane of it that shows a place of the whole view, and where that is in there. A view that is not unfolded is its own plane.
    pub(crate) fn part(&self, p: Vec2) -> (&Stand, Vec2) { self.parts.iter().map(|s| (s, s.strip.map_or(p, |(d, ..)| p - d * s.shift))).find(|(s, p)| s.strip.is_none_or(|(d, lo, hi)| { let x = p.dot(d); x >= lo && x <= hi })).unwrap_or((self, p)) }
    /// Where something is in it, or where it was last seen.
    pub(crate) fn find(&self, all: &Solids, r: &Ref) -> Vec2 {
        for s in &self.parts { let p = place(all, &s.look, r); if s.shows(p) { return p + s.strip.map_or(Vec2::ZERO, |x| x.0 * s.shift); } }
        place(all, &self.look, r)
    }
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
        let (mut leaves, mut crop, mut face, mut turn) = (vec![], None, None, 0.0);
        // where one stands in the view it is taken from; straight onto a face that is wherever the face looks
        let mut from = match &v.what { What::Beside { from, .. } | What::Section { from, .. } => from.normalized().unwrap_or(Vec2::new(1.0, 0.0)), _ => Vec2::new(1.0, 0.0) };
        let (look, mut flat) = match (&v.what, of) {
            (What::Section { cut, .. }, Some(p)) => {
                let look = p.look.beside(from);
                let (l, lost) = self.plan(all, p, from, cut);
                if lost { trouble = Some(say!("What section {} cuts through is gone. It stays where it was.", section_name(&v.name))); }
                let flat = if l.way.is_empty() { all.section_but(&look, l.side, &l.runs, &v.turned, how) } else { leaves = unfold::leaves(all, &p.look, from, &l.way, &v.turned, how); Arc::new(unfold::whole(&leaves, l.side)) };
                plan = Some(l);
                (look, flat)
            }
            (What::Beside { onto, .. }, Some(p)) => {
                if let Some(r) = onto {
                    match facing(all, r).map(|n| (n.dot(p.look.to), p.look.at(n))) {
                        Some((deep, d)) if deep.abs() < 1e-6 => from = d.normalized().unwrap_or(from),
                        Some(_) => trouble = Some(say!("The face that view {} looks at leans in the view it is taken from now. It stays as it was.", v.name)),
                        None => trouble = Some(say!("The face that view {} looks at is gone. It stays as it was.", v.name)),
                    }
                }
                let mut look = p.look.beside(from);
                if v.level && v.loose { turn = level(from); look = look.turned(turn); }
                let flat = all.view(&look, how);
                (look, match onto.as_ref().filter(|_| v.only).and_then(|r| all.find(r)) { Some(f) => match alone(all, &flat, &look, f) { Some((l, r)) => { face = Some(r); Arc::new(l) } None => flat }, None => flat })
            }
            (What::Detail { at, r, .. }, Some(p)) => {
                if all.find(at).is_none() { trouble = Some(say!("What detail {} shows is gone. It stays where it was.", v.name)); }
                round = Some((p.find(all, at), r.abs().max(1e-9)));
                // the lines of the view it is taken from, but judged for its own size
                let turned = self.view(p.id).map_or(&[][..], |v| &v.turned);
                let flat = match &p.plan {
                    Some(l) if !p.parts.is_empty() => { leaves = p.parts.iter().filter_map(|q| { let (_, lo, hi) = q.strip?; let near = q.plan.as_ref()?.runs.first()?.near; Some(Leaf { look: q.look, flat: all.section_but(&q.look, l.side, &[Slice { from: f64::NEG_INFINITY, to: f64::INFINITY, near }], turned, how), near, lo, hi, shift: q.shift }) }).collect(); Arc::new(unfold::whole(&leaves, l.side)) }
                    Some(l) => all.section_but(&p.look, l.side, &l.runs, turned, how),
                    None => all.view(&p.look, how),
                };
                (crop, turn) = (p.crop.clone(), p.turn);
                (p.look, flat)
            }
            (What::From(l), _) => (*l, all.view(l, how)),
            _ => (Look::FRONT, all.view(&Look::FRONT, how)),
        };
        let mid = all.bounds();
        let mid = if mid.is_empty() { Vec2::ZERO } else { look.at(mid.center()) };
        // in line with the view it belongs to
        let mut gaps = [false, true].map(|up| own_gaps(v, up, scale, mid));
        if let (Some(p), What::Beside { .. } | What::Section { .. }) = (of, &v.what) && !v.loose {
            let d = Vec2::new(from.x, -from.y) * if self.third { 1.0 } else { -1.0 };
            at = p.fold.at + d * (v.at - p.fold.at).dot(d).abs();
            if d.x.abs() < 1e-9 && leaves.is_empty() { gaps[0] = p.fold.x.clone(); }
            if d.y.abs() < 1e-9 && leaves.is_empty() { gaps[1] = p.fold.y.clone(); }
        }
        if round.is_none() && let Some(c) = &v.crop { crop = c.region(mid); if crop.is_none() && trouble.is_none() { trouble = Some(say!("The line that view {} is cut off by goes around nothing. All of it is shown.", called(v))); } }
        let o = round.map_or(mid, |r| r.0);
        if round.is_some() { gaps = [vec![], vec![]]; }
        let [x, y] = gaps;
        let fold = Fold { o, at, scale, x, y };
        let axis = match &v.what { What::Beside { .. } if turn == 0.0 => from, _ => Vec2::new(1.0, 0.0) };
        // all planes of a section that is unfolded, each with the same paper under it
        let side = plan.as_ref().map_or(Vec2::new(1.0, 0.0), |l| l.side);
        let parts: Vec<Stand> = leaves.iter().map(|l| {
            let by = side * l.shift;
            let less = |g: &[Gap], d: f64| g.iter().map(|g| Gap { from: g.from - d, to: g.to - d, less: g.less }).collect();
            let own = Plan { of: v.id, from, side, runs: vec![Slice { from: f64::NEG_INFINITY, to: f64::INFINITY, near: l.near }], half: false, way: vec![] };
            Stand { id: v.id, no, look: l.look, own: None, flat: l.flat.clone(), fold: Fold { o: o - by, at, scale, x: less(&fold.x, by.x), y: less(&fold.y, by.y) }, round: round.map(|(c, r)| (c - by, r)), strip: Some((side, l.lo, l.hi)), shift: l.shift, crop: crop.as_ref().map(|c| c.moved(-by)), face: None, parts: vec![], axis, turn: 0.0, plan: Some(own), on: Rect::EMPTY, area: around(self.size()), trouble: None, lay, thick: None }
        }).collect();
        if let (Some(c), true) = (&crop, round.is_none()) {
            // what lies outside is nowhere any more
            let on = flat.lines.iter().flat_map(|i| c.clip(&i.trace)).map(|t| t.bounds()).chain(flat.cuts.iter().map(|p| p.bounds()).filter(|b| b.meets(&c.on)).map(|b| Rect { min: b.min.max(c.on.min), max: b.max.min(c.on.max) })).fold(Rect::EMPTY, |a, b| a.with(&b));
            if on.is_empty() && flat.bounds.is_some() && trouble.is_none() { trouble = Some(say!("Nothing of the part lies inside of the line that view {} is cut off by.", called(v))); }
            flat = Arc::new(Flat { bounds: (!on.is_empty()).then_some(on), ..(*flat).clone() });
        }
        let on = match (round, flat.bounds) {
            (Some((c, r)), _) => Rect::of([fold.on(c)]).grown(r * scale),
            (None, Some(b)) => Rect::of([fold.on(b.min), fold.on(b.max)]),
            _ => Rect::of([at]),
        };
        Stand { id: v.id, no, look, own: flat.bounds, flat, fold, round, strip: None, shift: 0.0, crop, face, parts, axis, turn, plan, on, area: around(self.size()), trouble, lay, thick: (lay == Lay::Flat && !bent).then(|| all.bounds().size().z) }
    }

    /// The pieces of a section, in the view it is taken from. Tells as well whether something it needs is gone.
    fn plan(&self, all: &Solids, p: &Stand, from: Vec2, cut: &Cutting) -> (Plan, bool) {
        let from = from.normalized().unwrap_or(Vec2::new(1.0, 0.0));
        let side = from.perp();
        let mut lost = false;
        let mut at = |r: &crate::refs::Ref| { lost |= all.find(r).is_none(); place(all, &p.look, r) };
        if cut.way.len() > 1 {
            let way = unfold::tidy(cut.way.iter().map(&mut at).collect(), side);
            if way.len() > 1 { return (Plan { of: p.id, from, side, runs: vec![], half: false, way }, lost); }
        }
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
        (Plan { of: p.id, from, side, runs, half: cut.half.is_some(), way: vec![] }, lost)
    }

    /// Where one looks from in a view.
    pub(crate) fn stands_look(&self, all: &Solids, id: ViewId) -> Option<Look> { self.stands(all).into_iter().find(|s| s.id == id).map(|s| s.look) }

    /// What is wrong with a sheet as the part is now, in whole sentences: views and sizes that lost what they were taken from.
    pub fn troubles(&self, all: &Solids) -> Vec<Trouble> {
        let stands = self.stands(all);
        let mut out: Vec<Trouble> = stands.iter().filter_map(|s| Some(Trouble { view: Some(s.id), size: None, table: None, why: s.trouble.clone()? })).collect();
        for s in &self.sizes { let all = all.at(self.lay(s.view)); if s.what.refs().iter().any(|r| !all.has(r)) { out.push(Trouble { view: None, size: Some(s.id), table: None, why: say!("{}: {}", Word(s.what.name()), GONE.inside()) }); } }
        out
    }
}

impl Crop {
    /// The area that stays, with the middle of the part at `mid`.
    pub(crate) fn region(&self, mid: Vec2) -> Option<Region> { let l: Vec<Vec2> = self.line.iter().map(|p| *p + mid).collect(); Region::new(if self.wavy { wavy(&l) } else { l }).map(|r| Region { wavy: self.wavy, ..r }) }
}

/// By how much a view from the side is turned so that it stands straight: no more than an eighth of a turn, counter-clockwise.
pub(crate) fn level(from: Vec2) -> f64 { use std::f64::consts::FRAC_PI_2; let w = from.y.atan2(from.x); let d = w - (w / FRAC_PI_2).round() * FRAC_PI_2; if d.abs() < 1e-9 { 0.0 } else { -d } }

/// The direction one looks against to see something straight on: what a flat face looks to, or the way out of a hole.
pub(crate) fn facing(all: &Solids, r: &Ref) -> Option<Vec3> {
    let f = all.find(r)?;
    if let Found::Face(b, i) = f && let Sits::Plane { n, .. } = all.all[b].faces[i].sits { return Some(n); }
    if let Some((b, h)) = crate::told::hole_of(all, f) { return Some(all.features(b).holes[h].axis); }
    let (_, axis, _) = all.round(f)?;
    axis.normalized()
}

/// Only the lines of one face: its border, and what is seen inside of that.
fn alone(all: &Solids, flat: &Flat, look: &Look, f: Found) -> Option<(Flat, Region)> {
    let face = match f { Found::Face(b, i) if all.all[b].faces[i].sits.is_plane() => Some((b, i)), _ => crate::told::hole_of(all, f).and_then(|(b, h)| { let h = &all.features(b).holes[h]; (0..all.all[b].faces.len()).find(|i| matches!(all.all[b].faces[*i].sits, Sits::Plane { o, n } if n.dist(h.axis) < 1e-6 && (h.o - o).dot(n).abs() < 1e-6 && covers(&all.all[b], *i, look, look.at(h.o)))) .map(|i| (b, i)) }) };
    let (b, i) = face?;
    let s = &all.all[b];
    let rings = crate::flat::rings(s, i, look).ok()?;
    let outer = rings.iter().max_by(|a, b| crate::trace::area(a).abs().total_cmp(&crate::trace::area(b).abs()))?;
    let size = s.bounds.size().norm();
    let edge = Region::new(outer.iter().flat_map(|t| { let mut l = t.points(1e-4 * size); l.pop(); l }).collect())?;
    let own = |o: &Of| matches!(*o, Of::Edge { body, edge } if body as usize == b && s.edges[edge as usize].faces.contains(&(i as u32)));
    let near = look.near(s.faces[i].mid);
    // what stands up from it in front is not in it
    let deep = |o: &Of| match *o { Of::Edge { body, edge } => look.near(all.all[body as usize].edges[edge as usize].mid) <= near + 1e-6 * size, Of::Outline { .. } | Of::Cut { .. } => true };
    // its own edges come from the part: on the view they may have become one line with others beside them
    let mut lines: Vec<Ink> = s.faces[i].edges.iter().filter(|e| s.edges[**e as usize].bend != crate::solid::Bend::Seam).filter_map(|e| Some(Ink { kind: crate::once::Kind::Visible, trace: s.edges[*e as usize].space.seen(look, 0.0, 1.0, 1e-9 * size)?, of: vec![Of::Edge { body: b as u32, edge: *e }] })).collect();
    lines.extend(flat.lines.iter().filter(|l| !l.of.iter().any(own) && (l.kind != crate::once::Kind::Hidden && [0.2, 0.5, 0.8].iter().all(|k| edge.has(l.trace.at(*k))) && l.of.iter().all(deep))).cloned());
    let on = lines.iter().map(|l| l.trace.bounds()).fold(Rect::EMPTY, |a, b| a.with(&b));
    (!lines.is_empty()).then(|| (Flat { lines, bounds: Some(on), ..Flat::default() }, edge))
}
/// How a view is called where one talks about it: by its name, else by its number.
fn called(v: &View) -> String { if v.name.is_empty() { v.id.to_string() } else { format!("“{}”", v.name) } }
/// Whether a hole may open in a face: its middle lies inside of the border of it.
fn covers(s: &crate::known::Solid, face: usize, l: &Look, p: Vec2) -> bool {
    crate::flat::rings(s, face, l).is_ok_and(|r| r.iter().max_by(|a, b| crate::trace::area(a).abs().total_cmp(&crate::trace::area(b).abs())).and_then(|o| Region::new(o.iter().flat_map(|t| { let mut l = t.points(0.01); l.pop(); l }).collect())).is_some_and(|r| r.has(p)))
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

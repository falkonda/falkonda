//! Views that need more than a side: straight onto something slanted, along several planes, cut off by a line, and shortened.

use crate::draw::Arrange;
use crate::known::NONE;
use crate::refs::{Found, Ref};
use crate::region::fewer;
use crate::sheet::{Break, Crop, Cutting, Pass, SCALES, Sheet, ViewId, What};
use crate::solid::Sits;
use crate::solids::Solids;
use crate::stand::{Stand, facing, level, place};
use crate::told::hole_of;
use crate::trace::Rect;
use ecad_say::{Said, say};
use kern_math::{Vec2, Vec3};

/// What is left at both sides of something that is left out, on the paper.
pub(crate) const LEFT: f64 = 7.0;

/// Shorter stretches than this part of the whole stay if there is a longer one: one gap is easier to read than three.
pub(crate) const MOST: f64 = 0.25;
/// So much of each end stays beside a gap, as a part of how high the part is there.
pub(crate) const END: f64 = 0.4;

impl Sheet {
    /// What somebody means who clicks on a line to see something straight on: the face or the hole that leans there.
    fn leaning(&self, all: &Solids, s: &Stand, r: &Ref) -> Option<Ref> {
        let plain = |d: Vec2| d.x.abs() < 1e-6 || d.y.abs() < 1e-6;
        let good = |f: Found| { let (b, i) = match f { Found::Face(b, i) => (b, i), _ => return None }; let n = match all.all[b].faces[i].sits { Sits::Plane { n, .. } => n, _ => { let (b, h) = hole_of(all, f)?; all.features(b).holes[h].axis } }; let d = s.look.at(n); (d.norm() > 1e-3 && !(n.dot(s.look.to).abs() < 1e-6 && plain(d))).then(|| all.face_ref(b, i)).flatten() };
        match all.find(r)? {
            f @ Found::Face(..) => good(f).or(Some(*r)),
            Found::Edge(b, e) => {
                let l: Vec<Found> = all.all[b].edges[e].faces.iter().filter(|f| **f != NONE).map(|f| Found::Face(b, *f as usize)).collect();
                // the one that is seen as this line before one that only ends there
                let edge_on = |f: &&Found| all.spot_of(&s.look, **f).is_ok();
                l.iter().filter(edge_on).chain(&l).find_map(|f| good(*f))
            }
            Found::Point(_) => None,
        }
    }

    /// Adds a view straight onto a slanted face or along a slanted hole, whichever a line of a view belongs to. If that leans in this view
    /// too, a view from the side comes first in which it does not. Gives the new views, the wanted one last, and whether there was room.
    pub fn straight_on(&mut self, all: &Solids, of: ViewId, r: &Ref) -> Result<(Vec<ViewId>, bool), Said> { self.straight(all, of, r, false) }
    /// With `only` nothing but the face itself.
    pub(crate) fn straight(&mut self, all: &Solids, of: ViewId, r: &Ref, only: bool) -> Result<(Vec<ViewId>, bool), Said> {
        let gone = say!("This view is gone.");
        let stands = self.stands(all);
        let s = stands.iter().find(|s| s.id == of).ok_or(gone)?;
        if s.plan.is_some() || s.round.is_some() { return Err(say!("A section and a detail show only a piece. Take the view from one that shows the whole part.")); }
        let own = all.at(s.lay);
        let r = self.leaning(own, s, r).ok_or(say!("Click on the line of a slanted face, or of a hole in it."))?;
        let n = facing(own, &r).ok_or(say!("This is not flat, so there is no one direction to look at it from."))?;
        if n.cross(s.look.to).norm() < 1e-6 && n.dot(s.look.to) > 0.0 { return Err(say!("This view looks straight at it already.")); }
        if let Some(v) = self.views.iter().find(|v| matches!(&v.what, What::Beside { onto: Some(o), .. } if facing(own, o).is_some_and(|m| m.dist(n) < 1e-6) && o.body == r.body)) { return Err(say!("View {} looks straight at it already.", v.name)); }
        let d = s.look.at(n);
        if n.dot(s.look.to).abs() < 1e-6 { let (id, room) = self.put_as(all, What::Beside { of, from: d, onto: Some(r) }, only); return Ok((vec![id], room)); }
        // from the side on which the face shows its edge, where there is more room
        let d = if d.norm() > 1e-6 { d.normalized().unwrap_or(Vec2::new(1.0, 0.0)).perp() } else { Vec2::new(1.0, 0.0) };
        let mut best: Option<(bool, Sheet, Vec<ViewId>)> = None;
        for d in [d, -d] {
            // one that is there already will do
            let there = self.views.iter().find(|v| matches!(&v.what, What::Beside { of: o, from, onto: None } if *o == of && from.normalized().is_some_and(|f| f.dist(d) < 1e-6)) && !v.loose).map(|v| v.id);
            let mut t = self.clone();
            let (first, a) = match there { Some(v) => (v, true), None => t.put(all, What::Beside { of, from: d, onto: None }) };
            let Some(l) = t.stands_look(all, first) else { continue };
            let (id, b) = t.put_as(all, What::Beside { of: first, from: l.at(n), onto: Some(r) }, only);
            let ids = if there.is_some() { vec![id] } else { vec![first, id] };
            if best.as_ref().is_none_or(|x| !x.0 && a && b) { best = Some((a && b, t, ids)); }
        }
        let (room, t, ids) = best.ok_or(say!("This view is gone."))?;
        *self = t;
        Ok((ids, room))
    }

    /// Turns a slanted view so that it stands straight on the sheet, or back. What it is cut off by turns with it.
    pub fn set_level(&mut self, all: &Solids, id: ViewId, on: bool) {
        let Some(v) = self.view_mut(id) else { return };
        let What::Beside { from, .. } = v.what else { return };
        if on && !v.loose { v.loose = true; }
        if v.level != on && let Some(c) = &mut v.crop { let w = level(from) * if on { 1.0 } else { -1.0 }; let (s, k) = w.sin_cos(); for p in &mut c.line { *p = Vec2::new(p.x * k - p.y * s, p.x * s + p.y * k); } }
        v.level = on;
        self.name_loose(id);
        self.arrange(all, Arrange::New);
    }
    /// A view that stands somewhere else needs a letter, so that one finds from where it is taken.
    pub fn name_loose(&mut self, id: ViewId) { let l = self.letter(); if let Some(v) = self.view_mut(id) && v.loose && v.name.is_empty() && matches!(v.what, What::Beside { .. }) { v.name = l; } }

    /// A place for the line of a section where somebody clicked in a view: the middle of a hole or of something round if that is near,
    /// else the place itself. `reach` is in millimetres of the part.
    pub fn spot_near(&self, all: &Solids, view: ViewId, at: Vec2, reach: f64) -> Option<Ref> {
        if let Some(h) = self.hole_at(all, view, at) { return Some(h); }
        let stands = self.stands(all);
        let s = stands.iter().find(|s| s.id == view)?;
        let all = all.at(s.lay);
        let mut best: Option<(f64, Ref)> = None;
        for b in 0..all.len() { for w in &all.features(b).walls {
            if w.axis.cross(s.look.to).norm() > 1e-6 || !w.full() { continue; }
            let d = s.look.at(w.o).dist(at);
            if d <= reach && best.as_ref().is_none_or(|x| d < x.0 - 1e-9) && let Some(r) = all.face_ref(b, w.faces[0] as usize) { best = Some((d, r)); }
        } }
        Some(best.map_or_else(|| Ref::place(s.look.space(at, all.bounds().center().dot(s.look.to))), |x| x.1))
    }

    /// Where a place of the part that is clicked with [`Sheet::spot_near`] stands on the paper.
    pub fn spot_on(&self, all: &Solids, view: ViewId, r: &Ref) -> Option<Vec2> { let stands = self.stands(all); let s = stands.iter().find(|s| s.id == view)?; Some(s.fold.on(place(all.at(s.lay), &s.look, r))) }

    /// Cuts a view open along a line from place to place, and turns all of it into one plane.
    pub fn cut_along(&mut self, all: &Solids, of: ViewId, way: &[Ref]) -> Result<(ViewId, bool), Said> {
        let stands = self.stands(all);
        let s = stands.iter().find(|s| s.id == of).ok_or(say!("This view is gone."))?;
        if !s.parts.is_empty() || s.round.is_some() { return Err(say!("This view shows only a piece of the part. Cut one that shows the whole.")); }
        let own = all.at(s.lay);
        let p = crate::unfold::tidy(way.iter().map(|r| place(own, &s.look, r)).collect(), Vec2::new(1.0, 0.0));
        let (Some(a), Some(z)) = (p.first(), p.last()) else { return Err(say!("A cut needs two places at least.")) };
        if p.len() < 2 { return Err(say!("A cut needs two places at least.")); }
        if crosses(&p) { return Err(say!("This line crosses itself, so the cut can not be laid out.")); }
        let chord = *z - *a;
        // straight across both ends if that is level or upright, else the nearest to it
        let straight = p.len() == 2;
        let sides: Vec<Vec2> = if straight { let d = chord.normalized().unwrap_or(Vec2::new(1.0, 0.0)).perp(); vec![d, -d] } else { [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)].map(|(x, y)| Vec2::new(x, y)).into_iter().filter(|d| d.perp().dot(chord).abs() >= 0.7 * chord.norm()).collect() };
        let cut = if straight { Cutting { through: vec![Pass { at: way[0], until: None }], ..Cutting::default() } } else { Cutting { way: way.to_vec(), ..Cutting::default() } };
        let mut first: Option<(Sheet, ViewId)> = None;
        for from in sides {
            let mut t = self.clone();
            let (id, room) = t.put(all, What::Section { of, from, cut: cut.clone() });
            if t.stands(all).iter().any(|s| s.id == id && s.flat.cuts.is_empty()) { return Err(say!("There is nothing to cut here. Click on the part.")); }
            if room { *self = t; return Ok((id, true)); }
            if first.is_none() { first = Some((t, id)); }
        }
        let (t, id) = first.ok_or(say!("This cannot be cut."))?;
        *self = t;
        Ok((id, false))
    }

    /// Cuts a view off by a closed line on the paper: only what lies inside of it stays. A hand that is not steady is smoothed.
    pub fn crop(&mut self, all: &Solids, id: ViewId, line: &[Vec2], wavy: bool) -> Result<(), Said> {
        let stands = self.stands(all);
        let s = stands.iter().find(|s| s.id == id).ok_or(say!("This view is gone."))?;
        if s.round.is_some() { return Err(say!("A detail has its circle already. Cut off another view.")); }
        let few = fewer(line, if wavy { 0.8 } else { 1e-6 });
        let on = Rect::of(few.iter().copied());
        if few.len() < 3 || on.w() < 2.0 || on.h() < 2.0 { return Err(say!("Draw around what shall stay, all the way back to where you began.")); }
        if crosses_closed(&few) { return Err(say!("This line crosses itself. Draw around what shall stay, once.")); }
        // from the middle of the part, so that it stays where it is while the part grows
        let o = s.fold.o;
        let c = Crop { line: few.iter().map(|p| s.fold.back(*p) - o).collect(), wavy };
        let mut t = self.clone();
        if let Some(v) = t.view_mut(id) { v.crop = Some(c); }
        match t.stands(all).iter().find(|s| s.id == id) { Some(s) if s.own.is_some() => {} _ => return Err(say!("There is nothing of the part inside of this line.")) }
        t.arrange(all, Arrange::New);
        *self = t;
        Ok(())
    }

    /// Leaves out what is the same for a long way, so that the rest can be drawn larger. Sizes stay true.
    pub fn shorten(&mut self, all: &Solids, id: ViewId) -> Result<(), Said> {
        let stands = self.stands(all);
        let s = stands.iter().find(|s| s.id == id).ok_or(say!("This view is gone."))?;
        if s.round.is_some() { return Err(say!("A detail shows only a piece, so there is nothing to shorten.")); }
        let own = all.at(s.lay);
        let mut found = vec![];
        for (up, d) in [(false, s.look.right), (true, s.look.up)] {
            let m = if up { s.fold.o.y } else { s.fold.o.x };
            let long = own.reach(d) + own.reach(-d);
            let l = plain_stretches(own, d);
            // enough of each end that it doesn't look like a disc
            let over = if up { s.look.right } else { s.look.up };
            let keep = (LEFT / s.scale()).max(END * (own.reach(over) + own.reach(-over)));
            let most = l.iter().any(|(a, b)| b - a >= MOST * long);
            for (a, b) in l { if most && b - a < MOST * long { continue; } if b - a > 4.0 * keep { found.push((b - a, Break { up, from: a + keep - m, to: b - keep - m })); } }
        }
        // only along the longer side, as in the other direction nothing is won
        let up = found.iter().max_by(|a, b| a.0.total_cmp(&b.0)).map(|f| f.1.up).ok_or(say!("No stretch of it is the same for long enough. Nothing can be left out here."))?;
        let breaks: Vec<Break> = found.into_iter().map(|f| f.1).filter(|b| b.up == up).collect();
        // one in line with another takes its gaps from there
        let mut at = id;
        while let Some(v) = self.view(at) && let What::Beside { of, from, .. } | What::Section { of, from, .. } = &v.what && !v.loose && (if up { from.y.abs() } else { from.x.abs() }) < 1e-9 * from.norm() { at = *of; }
        if let Some(v) = self.view_mut(at) { v.breaks.retain(|b| b.up != up); v.breaks.extend(breaks); }
        self.arrange(all, Arrange::New);
        Ok(())
    }
    /// The view that has the gaps of this one: itself, or the one it is in line with.
    pub fn broken_by(&self, id: ViewId) -> Option<ViewId> {
        let mut at = id;
        for _ in 0..=self.views.len() {
            let v = self.view(at)?;
            if !v.breaks.is_empty() { return Some(at); }
            match &v.what { What::Beside { of, from, .. } | What::Section { of, from, .. } if !v.loose && from.x.abs().min(from.y.abs()) < 1e-9 * from.norm() => at = *of, _ => return None }
        }
        None
    }
    /// Whether all views lie inside of the frame, beside each other and off the title block.
    pub(crate) fn clear(&self, all: &Solids) -> bool {
        let d = self.draw(all);
        let (inner, blocks) = (self.inner().grown(-2.0), self.blocks());
        let meet = |a: &Rect, b: &Rect| a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y;
        d.views.iter().enumerate().all(|(i, v)| v.on.min.x > inner.min.x && v.on.min.y > inner.min.y && v.on.max.x < inner.max.x && v.on.max.y < inner.max.y && !blocks.iter().any(|b| meet(b, &v.on)) && d.views[i + 1..].iter().all(|w| !meet(&v.on, &w.on)))
    }
    /// Shortens a view or shows all of it again, and draws the sheet at the scale that suits it then: a whole shaft is too long for the
    /// paper, and a short one can be larger. Gives the scale if that is another one.
    pub fn shorten_or_not(&mut self, all: &Solids, id: ViewId) -> Result<Option<f64>, Said> {
        let (was, on) = (self.scale, self.broken_by(id).is_none());
        let fitted = self.clear(all);
        let turn = |s: &mut Sheet| if on { s.shorten(all, id) } else { s.whole(all, id); Ok(()) };
        let mut here = self.clone();
        turn(&mut here)?;
        let most = if on { let w = crate::propose::Wish { third: self.third, unit: self.unit, paper: Some(self.paper), upright: Some(self.upright), template: self.template.clone(), rules: self.rules.clone(), ..Default::default() }; Sheet::propose(all, &w).scale } else { was };
        // a sheet on which things lie over each other already is left as it is
        if fitted && (if on { most > was * (1.0 + 1e-9) } else { !here.clear(all) }) {
            for k in SCALES.into_iter().filter(|k| *k <= most * (1.0 + 1e-9) && *k > was * if on { 1.0 + 1e-9 } else { 0.04 }) {
                let mut t = self.clone();
                if !on { t.whole(all, id); }
                t.change(all, self.paper, self.upright, Some(k), self.third);
                // what has a scale of its own, such as the picture of the part, need not move
                for v in self.views.iter().filter(|v| v.scale.is_some() && !matches!(v.what, What::Beside { .. } | What::Section { .. })) { if let Some(w) = t.view_mut(v.id) { w.at = v.at; } }
                if on { t.shorten(all, id)?; }
                if t.clear(all) { *self = t; return Ok(((k / was - 1.0).abs() > 1e-9).then_some(k)); }
            }
        }
        *self = here;
        Ok(None)
    }
    /// Shows all of a view again.
    pub fn whole(&mut self, all: &Solids, id: ViewId) {
        if let Some(b) = self.broken_by(id) && let Some(v) = self.view_mut(b) { v.breaks.clear(); }
        self.arrange(all, Arrange::New);
    }
}

/// Where a part is the same for a while along a direction: from and to, as places along it.
pub(crate) fn plain_stretches(all: &Solids, d: Vec3) -> Vec<(f64, f64)> {
    let mut taken: Vec<(f64, f64)> = vec![];
    for s in &all.all {
        for f in &s.faces {
            let far = |l: &[u32]| l.iter().map(|k| s.at[*k as usize].dot(d)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, x| (a.0.min(x), a.1.max(x)));
            // a wall that runs along it is the same all the way, everything else is not
            let runs = match f.sits { Sits::Plane { n, .. } => n.dot(d).abs() < 1e-6, Sits::Cylinder { axis, .. } => axis.cross(d).norm() < 1e-6, _ => false };
            if !runs { for t in &s.tri[f.tris.clone()] { taken.push(far(&t.p)); } }
        }
        for e in &s.edges {
            let (a, b) = (e.space.at(0.0), e.space.at(1.0));
            let l: Vec<f64> = (0..=8).map(|k| e.space.at(f64::from(k) / 8.0).dot(d)).collect();
            let straight = matches!(e.curve, crate::solid::Curve::Line) && (b - a).cross(d).norm() < 1e-6 * (1.0 + (b - a).norm());
            let (lo, hi) = l.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, x| (a.0.min(*x), a.1.max(*x)));
            if straight { taken.extend([(lo, lo), (hi, hi)]); } else { taken.push((lo, hi)); }
        }
    }
    taken.retain(|t| t.0.is_finite() && t.1.is_finite());
    taken.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = vec![];
    let Some(mut end) = taken.first().map(|t| t.1) else { return out };
    for (a, b) in taken { if a > end + 1e-6 { out.push((end, a)); } end = end.max(b); }
    out
}

fn crosses(p: &[Vec2]) -> bool { (0..p.len().saturating_sub(1)).any(|i| (i + 2..p.len() - 1).any(|j| crate::room::crossing(p[i], p[i + 1], p[j], p[j + 1]))) }
fn crosses_closed(p: &[Vec2]) -> bool { let n = p.len(); (0..n).any(|i| (i + 2..n).any(|j| (i != 0 || j + 1 != n) && crate::room::crossing(p[i], p[(i + 1) % n], p[j], p[(j + 1) % n]))) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines_that_cross() {
        let v = Vec2::new;
        assert!(crosses(&[v(0.0, 0.0), v(10.0, 0.0), v(10.0, 5.0), v(5.0, -5.0)]));
        assert!(!crosses(&[v(0.0, 0.0), v(10.0, 0.0), v(10.0, 5.0), v(5.0, 5.0)]));
        assert!(crosses_closed(&[v(0.0, 0.0), v(10.0, 10.0), v(10.0, 0.0), v(0.0, 10.0)]));
        assert!(!crosses_closed(&[v(0.0, 0.0), v(10.0, 0.0), v(10.0, 10.0), v(0.0, 10.0)]));
    }
}

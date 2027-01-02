//! What somebody does by hand on a sheet: a click on a line asks for a size, a new view needs a free place, other paper moves everything.

use ecad_say::{Said, say, word};
use crate::draw::{Arrange, slab};
use crate::propose::Wish;
use crate::refs::{Found, Ref};
use crate::sheet::{Cutting, Paper, Pass, SCALES, Sheet, ViewId, What};
use crate::size::{Along, Measure, Size, Tolerance};
use crate::solid::Curve;
use crate::solids::Solids;
use crate::stand::{Plan, Stand};
use crate::space::Look;
use crate::told::hole_of;
use crate::trace::Rect;
use kern_math::Vec2;

impl Sheet {
    /// Whether this can be told in this view.
    pub fn can(&self, all: &Solids, view: ViewId, what: &Measure) -> bool { self.why_not(all, view, what).is_ok() }
    fn why_not(&self, all: &Solids, view: ViewId, what: &Measure) -> Result<(), Said> {
        let stands = self.stands(all);
        let s = stands.iter().find(|s| s.id == view).ok_or(say!("This view is gone."))?;
        let q = Size { id: crate::sheet::SizeId(0), view, what: what.clone(), tolerance: Tolerance::None, before: String::new(), after: String::new(), all: true, at: None, held: false, changed: None, places: None };
        self.ready(all, s, &[], &q).map(|_| ())
    }

    /// The hole a place of a view lies in, so that nobody has to hit its line.
    pub fn hole_at(&self, all: &Solids, view: ViewId, at: Vec2) -> Option<Ref> { let s = self.stands(all).into_iter().find(|s| s.id == view)?; hole_around(all.at(s.lay), &s.look, at) }
    /// The size that one line asks for: everything about a hole, the diameter of a circle, the radius of an arc, the length of an edge.
    pub fn guess(&self, all: &Solids, view: ViewId, of: &Ref) -> Result<Measure, Said> {
        let (of, all) = (*of, self.solids_of(all, view));
        let Some(f) = all.find(&of) else { return Err(say!("This is not there any more.")) };
        let full = match f { Found::Edge(b, e) => { let e = &all.all[b].edges[e]; !matches!(e.curve, Curve::Circle { .. }) || e.space.is_closed() } _ => true };
        let hole = hole_of(all, f).filter(|_| full).map(|_| Measure::Hole { of });
        let round = [Measure::Diameter { of }, Measure::Radius { of }];
        let round = if full { round.to_vec() } else { round.into_iter().rev().collect() };
        let mut last = say!("Click a second line to say how far both are apart.");
        for m in hole.into_iter().chain(round).chain([Measure::Distance { a: of, b: of, along: Along::Straight }]) {
            match self.why_not(all, view, &m) { Ok(()) => return Ok(m), Err(e) => if matches!(f, Found::Face(..)) && matches!(m, Measure::Hole { .. }) { last = e; } }
        }
        Err(last)
    }

    /// The size between two lines: an angle if they lean, else how far they are apart. `to` is where on the paper it is to stand:
    /// above or below it is measured level, beside it upright.
    pub fn between(&self, all: &Solids, view: ViewId, a: &Ref, b: &Ref, to: Option<Vec2>) -> Result<Measure, Said> {
        if a == b { return self.guess(all, view, a); }
        let (a, b, all) = (*a, *b, self.solids_of(all, view));
        let far = |along| Measure::Distance { a, b, along };
        let angle = Measure::Angle { a, b };
        let straight = self.why_not(all, view, &far(Along::Straight));
        if straight.is_err() && self.can(all, view, &angle) { return Ok(angle); }
        let (Some(f), Some(g)) = (all.find(&a), all.find(&b)) else { return Err(say!("This is not there any more.")) };
        let stands = self.stands(all);
        let Some(s) = stands.iter().find(|s| s.id == view) else { return Err(say!("This view is gone.")) };
        let (p, q) = (s.fold.on(s.look.at(all.middle(f))), s.fold.on(s.look.at(all.middle(g))));
        let on = Rect::of([p, q]);
        let mut ways = vec![Along::Straight, Along::Across, Along::Up];
        if let Some(t) = to {
            let (x, y) = ((on.min.x - t.x).max(t.x - on.max.x), (on.min.y - t.y).max(t.y - on.max.y));
            if y > 0.0 && y >= x { ways = vec![Along::Across, Along::Straight, Along::Up]; } else if x > 0.0 { ways = vec![Along::Up, Along::Straight, Along::Across]; }
        }
        // nobody wants to read that two things are 0 apart
        let some = |w: &Along| match w { Along::Straight => true, Along::Across => on.w() > 1e-6, Along::Up => on.h() > 1e-6 };
        ways.into_iter().filter(some).map(far).find(|m| self.can(all, view, m)).ok_or_else(|| straight.err().unwrap_or_else(|| say!("Both lie at the same place in this view.")))
    }

    /// Adds a view where there is room for it. The answer also tells whether there was enough.
    pub fn put(&mut self, all: &Solids, what: What) -> (ViewId, bool) { self.put_as(all, what, false) }
    pub(crate) fn put_as(&mut self, all: &Solids, what: What, only: bool) -> (ViewId, bool) {
        let detail = matches!(what, What::Detail { .. });
        let mid = self.inner().mid();
        let id = self.add(what, mid);
        if let Some(v) = self.view_mut(id) { v.only = only; }
        // a detail is there to be larger
        if detail { let k = self.scale; let up = SCALES.iter().rev().copied().find(|s| *s > k * 1.5); if let Some(v) = self.view_mut(id) { v.scale = up; } }
        let mut room = self.seat(all, id);
        // one with an arrow and a letter may stand anywhere, so it goes where there is room
        if !room && let Some(What::Beside { onto: Some(_), .. }) = self.view(id).map(|v| &v.what) {
            let was = self.view(id).map_or(mid, |v| v.at);
            if let Some(v) = self.view_mut(id) { v.loose = true; }
            room = self.seat(all, id);
            if !room && let Some(v) = self.view_mut(id) { (v.loose, v.at) = (false, was); }
        }
        self.arrange(all, Arrange::New);
        (id, room)
    }

    /// Adds the sheet that a bent part is cut from: laid flat, with its bending lines, its size, and a table of the bends.
    pub fn put_flat(&mut self, all: &Solids) -> Result<(ViewId, bool), Said> {
        if !all.unfolds() { return Err(say!("This part is not bent from one sheet, so there is nothing to lay flat.")); }
        if self.views.iter().any(|v| v.flat) { return Err(say!("The flat pattern is on this sheet already.")); }
        let id = self.add(What::From(Look::ABOVE), self.inner().mid());
        if let Some(v) = self.view_mut(id) { (v.flat, v.hidden, v.smooth, v.name) = (true, false, false, word!("Flat pattern").into()); }
        let mut room = self.seat(all, id);
        let stands = self.stands(all);
        let own: Vec<_> = stands.into_iter().filter(|s| s.id == id).collect();
        for l in self.of_blank(all, &own, &[]).unwrap_or_default() { self.cure(&l); }
        self.arrange(all, Arrange::New);
        if let Ok((_, r)) = self.bend_table(all, id) { room &= r; }
        Ok((id, room))
    }

    /// Adds something that needs room, on the next larger paper if this one is full. The answer has that paper, and whether there was
    /// enough room in the end.
    pub fn roomy<T>(&mut self, all: &Solids, add: impl Fn(&mut Sheet) -> Result<(T, bool), Said>) -> Result<(T, Option<Paper>, bool), Said> {
        // a sheet on which sizes get hard to read is full too
        let tight = |s: &Sheet| s.draw(all).sizes.iter().filter(|q| q.tight).count();
        let was = tight(self);
        let mut here = self.clone();
        let (done, room) = add(&mut here)?;
        let room = room && tight(&here) <= was;
        if !room {
            for (paper, upright) in self.paper.kind().into_iter().filter(|p| *p > self.paper).take(2).flat_map(|p| [(p, false), (p, true)]) {
                let mut s = self.clone();
                s.onto(all, paper, upright, None, self.third);
                if let Ok((done, true)) = add(&mut s) && tight(&s) <= was { *self = s; return Ok((done, Some(paper), true)); }
            }
        }
        *self = here;
        Ok((done, None, room))
    }

    /// Looks for a free place for a view, in line with the one it belongs to. Tells whether there was one.
    fn seat(&mut self, all: &Solids, id: ViewId) -> bool {
        let mid = self.inner().mid();
        let Some(v) = self.view(id) else { return false };
        let line = match &v.what { What::Beside { of, from, .. } | What::Section { of, from, .. } if !v.loose => self.view(*of).map(|p| { let d = from.normalized().unwrap_or(Vec2::new(1.0, 0.0)); (p.at, Vec2::new(d.x, -d.y) * if self.third { 1.0 } else { -1.0 }) }), _ => None };
        // one in line with another never crosses over to the other side of it, so it is measured far out
        let start = line.map_or(v.at, |(p, d)| p + d * 1e4);
        if let Some(v) = self.view_mut(id) { v.at = start; }
        let stands = self.stands(all);
        let Some(own) = stands.iter().find(|s| s.id == id) else { return false };
        let with = |s: &Stand| self.names(s).iter().map(slab).fold(s.on, |r, t| r.with(&Rect::of(t.corners())));
        let own = with(own).moved(start * -1.0);
        if own.is_empty() { return false; }
        // sizes stand around the views, so there is some air around each
        let air = 14.0 * self.k();
        let others: Vec<Rect> = stands.iter().filter(|s| s.id != id && !s.on.is_empty()).map(|s| with(s).grown(air)).collect();
        let mut keep: Vec<Rect> = self.frame(all, &[], &mut vec![]);
        keep.extend(self.lay_tables(all, &stands, &keep, None, &mut vec![]).into_iter().filter(|l| self.table(l.id).is_some_and(|t| t.at.is_some())).map(|l| l.on));
        let inner = self.inner();
        let cost = |at: Vec2| {
            let r = own.moved(at);
            let over = |o: &Rect| { let (w, h) = (r.max.x.min(o.max.x) - r.min.x.max(o.min.x), r.max.y.min(o.max.y) - r.min.y.max(o.min.y)); if w > 0.0 && h > 0.0 { w * h } else { 0.0 } };
            others.iter().chain(&keep).map(over).sum::<f64>() + 3.0 * (r.w() * r.h() - over(&inner)).max(0.0)
        };
        let ways: Vec<Vec2> = match line {
            Some((p, d)) => (1..200).map(|i| p + d * (5.0 * i as f64)).collect(),
            None => { let (nx, ny) = ((inner.w() / 6.0) as usize, (inner.h() / 6.0) as usize); (0..=nx).flat_map(|i| (0..=ny).map(move |j| inner.min + Vec2::new(6.0 * i as f64, 6.0 * j as f64))).collect() }
        };
        let near = line.map_or(mid, |l| l.0);
        let Some((c, at)) = ways.into_iter().map(|p| (cost(p), p)).min_by(|a, b| (a.0 + 0.01 * a.1.dist(near)).total_cmp(&(b.0 + 0.01 * b.1.dist(near)))) else { return false };
        if let Some(v) = self.view_mut(id) { v.at = at; }
        c < 1.0
    }

    /// Looks at a section or a view beside another one from this side of it.
    pub fn aim(&mut self, all: &Solids, id: ViewId, side: Vec2) -> bool {
        match self.view_mut(id).map(|v| &mut v.what) { Some(What::Section { from, .. } | What::Beside { from, .. }) => *from = side, _ => return false }
        let room = self.seat(all, id);
        self.arrange(all, Arrange::New);
        room
    }

    /// Cuts a view open at a place of it, through the hole that was clicked if there is one. One looks from the side that has most room.
    pub fn cut_at(&mut self, all: &Solids, of: ViewId, at: Vec2, hole: Option<Ref>) -> Result<(ViewId, bool), Said> {
        let stands = self.stands(all);
        let Some(s) = stands.iter().find(|s| s.id == of) else { return Err(say!("This view is gone.")) };
        let own = all.at(s.lay);
        let near = own.bounds().center().dot(s.look.to);
        let hole = hole.filter(|r| own.find(r).and_then(|f| hole_of(own, f)).is_some());
        let hole = hole.or_else(|| hole_around(own, &s.look, at));
        let at = hole.unwrap_or_else(|| Ref::place(s.look.space(at, near)));
        let mut first = None;
        // along the longer side of the view if there is room for that
        let mut sides = [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)];
        if s.on.h() > 1.2 * s.on.w() { sides.rotate_left(2); }
        // the same cut a second time says nothing new, from the other side neither
        let flat = |p: &Plan| if let [r] = &p.runs[..] && !p.half { Some((p.of, p.from * r.near, p.side)) } else { None };
        let there: Vec<_> = stands.iter().filter_map(|s| flat(s.plan.as_ref()?)).collect();
        for (x, y) in sides {
            let mut t = self.clone();
            let (id, room) = t.put(all, What::Section { of, from: Vec2::new(x, y), cut: Cutting { through: vec![Pass { at, until: None }], ..Cutting::default() } });
            if let Some(w) = t.troubles(all).into_iter().find(|t| t.view == Some(id)) { if first.is_none() { first = Some(Err(w.why)); } continue; }
            let now = t.stands(all);
            if now.iter().find(|s| s.id == id).and_then(|s| flat(s.plan.as_ref()?)).is_some_and(|(o, p, d)| there.iter().any(|(a, b, c)| *a == o && b.dist(p) < 1e-6 && c.cross(d).abs() < 1e-9)) { if first.is_none() { first = Some(Err(say!("This cut is on the sheet already."))); } continue; }
            if now.iter().any(|s| s.id == id && s.flat.cuts.is_empty()) { if first.is_none() { first = Some(Err(say!("There is nothing to cut here. Click on the part."))); } continue; }
            if room { *self = t; return Ok((id, true)); }
            if !matches!(first, Some(Ok(_))) { first = Some(Ok((t, id))); }
        }
        match first { Some(Ok((t, id))) => { *self = t; Ok((id, false)) } Some(Err(e)) => Err(e), None => Err(say!("This cannot be cut.")) }
    }

    /// The same sheet with another paper, scale or angle. A sheet nobody has worked on is laid out anew; on any other everything keeps
    /// its place as well as it can.
    pub fn change(&mut self, all: &Solids, paper: Paper, upright: bool, scale: Option<f64>, third: bool) {
        self.over(all, (self.template.clone(), self.rules.clone()), (paper, upright), scale, third);
    }
    /// The same, and with this template and these rules from then on.
    pub(crate) fn over(&mut self, all: &Solids, (look, rules): (Option<std::sync::Arc<crate::template::Template>>, Option<std::sync::Arc<crate::rules::Rules>>), (paper, upright): (Paper, bool), scale: Option<f64>, third: bool) {
        if self.list > 0 { (self.paper, self.upright, self.third, self.template, self.rules) = (paper, upright, third, look, rules); return; }
        let bare = |s: &Sheet| (s.views.clone(), s.sizes.clone(), s.tables.clone(), s.changes.clone());
        let was = self.again(all, &Wish { paper: Some(self.paper), upright: Some(self.upright), scale: Some(self.scale), third: self.third, flat: false, unit: self.unit, template: self.template.clone(), rules: self.rules.clone() });
        let own = self.again(all, &Wish { third: self.third, unit: self.unit, template: self.template.clone(), rules: self.rules.clone(), ..Wish::default() });
        let mut plain = self.clone();
        plain.follow(all);
        if [&was, &own].iter().any(|w| { let mut w = (*w).clone(); w.follow(all); w.scale == plain.scale && bare(&w) == bare(&plain) }) {
            let new = self.again(all, &Wish { paper: Some(paper), upright: Some(upright), scale, third, flat: false, unit: self.unit, template: look.clone(), rules: rules.clone() });
            (self.template, self.rules) = (look, rules);
            (self.paper, self.upright, self.scale, self.third, self.views, self.sizes, self.last) = (new.paper, new.upright, new.scale, new.third, new.views, new.sizes, new.last);
            return;
        }
        let was = self.inner();
        (self.template, self.rules) = (look, rules);
        self.onto_from(all, was, paper, upright, scale, third);
    }
    fn onto(&mut self, all: &Solids, paper: Paper, upright: bool, scale: Option<f64>, third: bool) { let was = self.inner(); self.onto_from(all, was, paper, upright, scale, third); }
    /// Everything as it is on another sheet, around the same middle.
    fn onto_from(&mut self, all: &Solids, was: Rect, paper: Paper, upright: bool, scale: Option<f64>, third: bool) {
        let mid = was.mid();
        if third != self.third {
            // the views at the sides change places
            let at: Vec<(ViewId, Vec2)> = self.views.iter().filter_map(|v| if let What::Beside { of, .. } | What::Section { of, .. } = &v.what { let p = self.view(*of)?; (!v.loose).then_some((v.id, p.at * 2.0 - v.at)) } else { None }).collect();
            self.third = third;
            for (id, to) in at { self.move_view(id, to); }
        }
        (self.paper, self.upright) = (paper, upright);
        let k = scale.map_or(1.0, |s| s / self.scale);
        if let Some(s) = scale { self.scale = s; }
        let to = self.inner().mid();
        for v in &mut self.views { v.at = to + (v.at - mid) * if k.is_finite() { k } else { 1.0 }; }
        // a table that was put somewhere keeps its way to the nearest corner of the frame, as nothing makes it larger
        let (old, new) = (Rect::new(was.min.x, was.min.y, was.w(), was.h()), self.inner());
        for t in &mut self.tables { if let Some(p) = &mut t.at { let one = |v: f64, a: (f64, f64), b: (f64, f64)| if v - a.0 <= a.1 - v { b.0 + v - a.0 } else { b.1 - (a.1 - v) }; *p = Vec2::new(one(p.x, (old.min.x, old.max.x), (new.min.x, new.max.x)), one(p.y, (old.min.y, old.max.y), (new.min.y, new.max.y))); } }
        self.arrange(all, Arrange::All);
    }
}

/// The smallest hole that a place of a view lies in, by one of its walls.
fn hole_around(all: &Solids, look: &Look, at: Vec2) -> Option<Ref> {
    let mut best: Option<(f64, Ref)> = None;
    for b in 0..all.all.len() {
        let k = all.features(b);
        for h in k.holes.iter().filter(|h| h.axis.dot(look.to).abs() > 1.0 - 1e-6) {
            let d = look.at(h.o).dist(at);
            for f in h.steps.iter().flat_map(|s| &k.walls[s.wall].faces) {
                let Some((_, _, r)) = all.round(Found::Face(b, *f as usize)) else { continue };
                if d < r && best.as_ref().is_none_or(|b| r < b.0) && let Some(w) = all.face_ref(b, *f as usize) { best = Some((r, w)); }
            }
        }
    }
    best.map(|b| b.1)
}

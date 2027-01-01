//! The Text tool in the hand: where letters go, the ink that shows them before they are cut, and the words themselves.
//! The first click puts a text down. Every other one moves it, to another face as well, and so does pulling at it.
use ecad_say::say;
use crate::app::App;
use crate::kit::*;
use crate::theme::T;
use crate::tools::{Ink, Slot, blank, whole};
use crate::work::{Picked, Sel, Work};
use app_doc::steps::*;
use app_engine::sheet::Sheet;
use app_engine::words::Writing;
use app_ui::el::{Drag, Mods, Side, To, key};
use app_ui::geom::{Color, Pt};
use kern_math::{Vec2, Vec3};
use std::sync::Arc;

/// The field of a line of the text.
pub fn line_key(i: usize) -> u64 { key(("words", i)) }

fn inked(q: &Writing) -> Ink { Arc::new(q.ink(app_stage::fill::triangles).into_iter().flat_map(|l| l.1).collect()) }

impl Work {
    // ---- places ----

    /// Where letters can lie: on a plane, or on a flat or a round face.
    pub fn writes_on(&self, s: &Sel) -> Option<On> { self.on_of(s).or_else(|| if let Sel::Face(f) = s { self.sheet_of(&On::Face(*f)).map(|_| On::Face(*f)) } else { None }) }
    /// What a text lies on, measured like the step measures it.
    pub fn sheet_of(&self, on: &On) -> Option<Sheet> {
        let On::Face(f) = on else { return self.frame(on).map(Sheet::Flat) };
        let (s, i) = self.face_was(f)?;
        let q = s.seen.faces.get(i)?;
        Sheet::of(&q.sits, q.hollow)
    }
    /// With nothing solid to write on, and for letters that are a body of their own, a text can stand on a plane.
    pub fn writes_free(&self) -> bool {
        let s = self.tool.as_ref().and_then(|t| t.step).and_then(|id| self.part.step(id));
        let own = s.map_or(0, |s| s.id);
        self.shown.iter().all(|b| b.solid.id.step == own) || s.is_some_and(|s| matches!(&s.does, Does::Letters(l) if l.result == Blend::New && !matches!(l.on, On::Face(_))))
    }
    /// The middle of a face, measured on it. One that goes all around has its middle at the front.
    pub fn middle_on(&self, on: &On, here: &Sheet) -> Vec2 {
        let On::Face(f) = on else { return Vec2::ZERO };
        let Some((s, i)) = self.face_was(f) else { return Vec2::ZERO };
        let c = here.find(s.seen.faces[i].spot);
        let edges = s.solid.body.edges().unwrap_or_default();
        let at = edges.iter().zip(&s.seen.mesh.edges).filter(|(e, _)| e.faces.contains(&i)).flat_map(|(_, l)| &l.pts).map(|p| here.near(here.find(*p), c));
        let Some((lo, hi)) = at.fold(None, |b: Option<(Vec2, Vec2)>, p| Some(b.map_or((p, p), |b| (b.0.min(p), b.1.max(p))))) else { return c };
        let m = (lo + hi) * 0.5;
        // a round edge is only a row of points, so what goes around is never quite closed here
        match here.girth(c) { Some((g, true)) if hi.x - lo.x > 0.9 * g => Vec2::new(0.0, m.y), Some((g, false)) if hi.y - lo.y > 0.9 * g => Vec2::new(m.x, 0.0), _ => m }
    }
    /// Where a text comes to lie: in line with something near, else at whole millimetres. With the lines that show it.
    fn text_at(&self, on: &On, here: &Sheet, p: Vec2, free: bool) -> (Vec2, Vec<Vec<Vec3>>) {
        let p = here.near(p, Vec2::ZERO);
        if free { return (Vec2::new((p.x * 10.0).round() / 10.0, (p.y * 10.0).round() / 10.0), vec![]); }
        if let Sheet::Flat(f) = here { return self.snap(on, f, p, false, None); }
        let Some(f) = here.frame(p) else { return (p, vec![]) };
        let eye = self.eye();
        let (q, line) = here.snap(p, self.middle_on(on, here), eye.pixel(f.origin()) * 9.0);
        let long = here.girth(q).map_or(10.0, |g| g.0 / 5.0);
        let seen = |up: bool| here.through(q, up, long).into_iter().filter(|p| here.out(*p).dot(eye.at - *p) > 0.0).collect::<Vec<_>>();
        (q, line.into_iter().zip([true, false]).filter(|k| k.0).map(|k| seen(k.1)).filter(|l| l.len() > 1).collect())
    }

    // ---- the pointer ----

    /// What can be written on under the pointer, and the point there. The letters themselves count as the face they are on.
    fn text_under(&self, p: Pt) -> Option<(On, Sheet, Vec3)> {
        let own = self.tool.as_ref().and_then(|t| t.step).and_then(|id| self.part.step(id)).and_then(|s| if let Does::Letters(l) = &s.does { Some((s.id, &l.on)) } else { None });
        if let Some(u) = self.under(p, false, false) {
            let on = match (&u.what, own) { (Sel::Face(f), Some((id, on))) if f.step == id => on.clone(), (s, _) => self.writes_on(s)? };
            let here = self.sheet_of(&on)?;
            return Some((on, here, u.at));
        }
        if !self.wants_plane() { return None; }
        let on = self.plane_under(p)?;
        let f = self.frame(&on)?;
        let (q, _) = self.on_flat(p, &f)?;
        Some((on, Sheet::Flat(f), f.to_world(Vec3::new(q.x, q.y, 0.0))))
    }
    /// The pointer is on the text in hand: the place on it, seen from where it stands.
    pub fn text_hold(&self, p: Pt) -> Option<Vec2> {
        let (l, q) = self.writing_of(self.tool.as_ref()?.step?)?;
        let (on, here, at) = self.text_under(p)?;
        if on != l.on || !q.holds(at, self.eye().pixel(at) * 5.0) { return None; }
        let stands = Vec2::new(self.vals.num(&l.x).ok()?, self.vals.num(&l.y).ok()?);
        Some(here.near(here.find(at), stands) - stands)
    }
    /// Shows the text where a click would put it. `last` is what it says before there is a step.
    pub fn hover_text(&mut self, p: Pt, m: Mods, last: &Letters) {
        let hold = self.text_hold(p).is_some();
        let at = if hold { None } else { self.text_under(p) }.map(|(on, here, q)| { let (at, lines) = self.text_at(&on, &here, here.find(q), m.alt); (on, at, lines) });
        let was = self.tool.as_ref();
        let same = match (&at, was.and_then(|t| t.ghost.as_ref())) { (Some(a), Some(b)) => a.0 == b.0 && a.1.dist(b.1) < 1e-9, _ => false };
        let ink = if same { was.and_then(|t| t.ghost_ink.clone()) } else {
            at.as_ref().and_then(|(on, at, _)| {
                let own = was?.step.and_then(|id| self.part.step(id));
                let l = match own.map(|s| &s.does) { Some(Does::Letters(l)) => l, _ => last };
                self.writing(l, on, Some(*at))
            }).map(|q| inked(&q))
        };
        self.hot_plane = at.as_ref().filter(|a| !matches!(a.0, On::Face(_))).map(|a| a.0.clone());
        if let Some(t) = &mut self.tool {
            (t.spot, t.ghost_ink) = (hold.then_some(0), ink);
            (t.ghost, t.guides) = at.map_or((None, vec![]), |(on, at, lines)| (Some((on, at)), lines));
        }
        self.moved = true;
    }
    /// Where the text that was taken goes with the pointer.
    pub fn drag_text(&mut self, d: &Drag, id: u32) -> Option<(f64, f64)> {
        let hand = self.tool.as_ref()?.hand;
        let Does::Letters(l) = &self.part.step(id)?.does else { return None };
        let on = l.on.clone();
        let here = self.sheet_of(&on)?;
        // over the edge of a flat face it still goes on, around a round one only where the face is seen
        let p = match &here { Sheet::Flat(f) => self.on_flat(d.at, f)?.0, Sheet::Round(_) => { let u = self.text_under(d.at).filter(|u| u.0 == on)?; here.find(u.2) } };
        let (q, lines) = self.text_at(&on, &here, p - hand, d.mods.alt);
        if let Some(t) = &mut self.tool { t.guides = lines; }
        Some((q.x, q.y))
    }

    // ---- ink ----

    /// How a text is going to look on a face, at its own place or at another. Without words it says "Text".
    pub fn writing(&self, l: &Letters, on: &On, at: Option<Vec2>) -> Option<Writing> {
        let v = |n: &Num| self.vals.num(n).ok();
        let said = self.part.say(&self.vals, &l.words).unwrap_or_else(|_| l.words.clone());
        let at = match at { Some(p) => p, None => Vec2::new(v(&l.x)?, v(&l.y)?) };
        Writing::new(&self.sheet_of(on)?, if said.trim().is_empty() { "Text" } else { &said }, v(&l.tall)?, (&l.stroke, &l.stand), at, v(&l.turn)?).ok()
    }
    pub fn writing_of(&self, id: u32) -> Option<(&Letters, Writing)> { let Does::Letters(l) = &self.part.step(id)?.does else { return None }; Some((l, self.writing(l, &l.on, None)?)) }
    /// Letters that are not in the part yet, as ink on their face: the text in hand while it is worked out or does not
    /// fit, and the one at the pointer.
    pub fn inks(&mut self, t: T) -> Vec<(Ink, Color)> {
        let mut v = vec![];
        let Some(x) = self.tool.as_ref().filter(|x| x.id == "text3d") else { return v };
        let own = x.step.and_then(|id| self.part.step(id)).cloned();
        if let Some(i) = &x.ghost_ink { v.push((i.clone(), t.blue.fade(if own.is_some() { 0.28 } else { 0.5 }))); }
        let Some(s) = own else { return v };
        let (empty, fresh) = (blank(&s.does), self.have == self.no);
        let bad = fresh && self.built.as_ref().and_then(|b| b.step(s.id)).is_some_and(|d| matches!(d.is, app_engine::Is::Fails(_)));
        if fresh && !bad && !empty { return v; }
        let old = x.ink.as_ref().filter(|i| i.0 == self.no).map(|i| i.1.clone());
        let Some(ink) = old.or_else(|| self.writing_of(s.id).map(|q| inked(&q.1))) else { return v };
        if let Some(x) = &mut self.tool { x.ink = Some((self.no, ink.clone())); }
        v.push((ink, if empty { t.ink3.fade(0.45) } else if bad { t.red.fade(0.6) } else if s.cuts() { t.orange.fade(0.7) } else { t.blue.fade(0.7) }));
        v
    }
}

impl App {
    // ---- putting it down ----

    /// With a face or a plane picked it writes there at once, else the words can be typed first.
    pub fn begin_text(&mut self, one: Option<Picked>) {
        let at = one.and_then(|p| {
            let w = self.work()?;
            let on = w.writes_on(&p.what)?;
            let here = w.sheet_of(&on)?;
            let q = match p.at { Some(q) => w.text_at(&on, &here, here.find(q), false).0, None => w.middle_on(&on, &here) };
            Some((on, q))
        });
        if let Some((on, q)) = at { self.write_on(on, q); return; }
        self.pick_at(None, false);
        self.look_only("text3d", Some(Slot::Write));
        self.focus = Some(line_key(0));
    }
    /// A new text with the settings of the last one and the words that were typed already.
    pub fn write_on(&mut self, on: On, p: Vec2) {
        let l = self.last.letters.clone();
        let empty = l.words.trim().is_empty();
        // on a plane letters are a thing of their own
        let result = if matches!(on, On::Face(_)) { l.result.clone() } else { Blend::New };
        self.open_step("text3d", Does::Letters(Letters { on, x: whole(p.x), y: whole(p.y), result, ..l }), Some(Slot::Write));
        if empty { self.focus = Some(line_key(0)); }
    }
    pub fn write_at(&mut self, p: Pt, m: Mods) {
        let Some(w) = self.work() else { return };
        if w.text_hold(p).is_some() { return; }
        let Some((on, here, q)) = w.text_under(p) else { if w.under(p, false, false).is_some() { self.tell(say!("Letters need a flat or a round face"), None); } return };
        let (at, _) = w.text_at(&on, &here, here.find(q), m.alt);
        if self.tool_step().is_none() { self.write_on(on, at); } else { self.write(move |l| (l.on, l.x, l.y) = (on, whole(at.x), whole(at.y))); }
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.let_go(); }
    }

    // ---- what it says ----

    /// Changes the text in hand, or the one that the next click puts down.
    pub fn write(&mut self, f: impl FnOnce(&mut Letters)) {
        if self.tool_step().is_some() { self.alter_tool(|d| if let Does::Letters(l) = d { f(l) }); } else { f(&mut self.last.letters); }
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.let_go(); }
        // the letters at the pointer follow what is typed
        if let Some(p) = self.at { self.tool_hover(p, self.mods); }
        self.dirty = true;
    }
    pub fn write_line(&mut self, i: usize, s: &str) {
        self.words_do(|w| { let mut v: Vec<&str> = w.split('\n').collect(); while v.len() <= i { v.push(""); } v[i] = s; *w = v.join("\n"); });
    }
    pub fn drop_line(&mut self, i: usize) { self.words_do(|w| { let mut v: Vec<&str> = w.split('\n').collect(); if i < v.len() && v.len() > 1 { v.remove(i); } *w = v.join("\n"); }); }
    /// One more line below the others, and the keyboard goes there.
    pub fn more_lines(&mut self) { let mut n = 0; self.words_do(|w| { w.push('\n'); n = w.matches('\n').count(); }); self.focus = Some(line_key(n)); }
    /// What a line can take over from the part: its name, the variant, every parameter.
    pub fn words_menu(&mut self, i: usize) {
        let Some(w) = self.work() else { return };
        let put = |s: String| act(move |a: &mut App| { a.insert = Some((line_key(i), s.clone())); a.dirty = true; });
        let mut l = vec![entry(None, say!("Name of the part"), put("{part}".into())).value(w.part.name.clone())];
        if let Some(q) = w.part.variant.and_then(|k| w.part.variants.get(k)) { l.push(entry(None, say!("Name of the variant"), put("{variant}".into())).value(q.name.clone())); }
        if !w.part.params.is_empty() { l.push(divider()); }
        for p in &w.part.params { l.push(entry(None, &p.id, put(format!("{{{}}}", p.id))).value(w.vals.get(&p.id).map_or(String::new(), |v| fmt(v, 2)))); }
        self.open_menu(To::Key(key(("values", i))), Side::BelowEnd, l);
    }

    // ---- how it stands ----

    /// Another end of the text stands at its place now. The letters stay where they are if that place is only numbers.
    pub fn stand(&mut self, s: Stand) {
        let next = self.tool_step().and_then(|q| {
            let w = self.work()?;
            let (l, now) = w.writing_of(q.id)?;
            let other = Letters { stand: s.clone(), ..l.clone() };
            if !app_doc::sums::plain(&l.x.0) || !app_doc::sums::plain(&l.y.0) { return Some(other); }
            let by = now.size()?.0.x - w.writing(&other, &l.on, None)?.size()?.0.x;
            let (sin, cos) = now.turn.to_radians().sin_cos();
            let v = |n: &Num, d: f64| w.vals.num(n).map_or_else(|_| n.clone(), |v| whole(((v + d) * 100.0).round() / 100.0));
            Some(Letters { x: v(&l.x, by * cos), y: v(&l.y, by * sin), ..other })
        });
        match next { Some(l) => self.write(move |q| *q = l), None => self.write(move |q| q.stand = s) }
    }
}

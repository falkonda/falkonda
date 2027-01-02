//! A click on a row of the list at the left finds the thing: the view goes there, what covers it turns see-through, and one step leads back.
use crate::app::App;
use crate::asm::On;
use crate::work::{Sel, Work};
use app_doc::app_joint::CompId;
use app_doc::names::Body;
use app_stage::Cam;
use app_stage::cam::corners;
use kern_math::Aabb3;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal { Body(Body), Comp(CompId) }

#[derive(Default)]
pub struct Sight {
    /// What was found. It holds as long as just this is picked.
    pub goal: Option<Goal>,
    /// Something stands before it, so everything else is see-through.
    pub clears: bool,
    /// The view before, and whether the app had chosen that one.
    was: Option<(Cam, bool)>,
    /// Where the list has brought the view.
    at: Option<Cam>,
}

/// So much room is left around what was found, and so far the view stays on the way to it from the whole: one should see where it sits.
const ROOM: f64 = 1.6;
const STAYS: f64 = 0.3;
/// What is at least this large in the view, as a part of its height, needs no closer look.
const LARGE: f64 = 0.12;
/// So many places of its edges say whether it is covered.
const LOOKS: usize = 48;

impl Work {
    /// The things on the stage that a row of the list stands for.
    fn things_of(&self, g: Goal) -> BTreeSet<usize> {
        let mut out: BTreeSet<usize> = match (g, &self.asm) {
            // a board has one row together with all that is on it
            (Goal::Body(b), None) => self.shown.iter().enumerate().filter(|(_, s)| s.solid.id == b || b.piece == 0 && s.solid.id.step == b.step && self.part.circuit(b).is_some()).map(|s| s.0).collect(),
            (Goal::Comp(c), Some(a)) => { let all = a.doc.mech.all_in([c]); a.pieces.iter().enumerate().filter(|(_, p)| all.contains(&p.comp)).map(|p| p.0).collect() }
            _ => return BTreeSet::new(),
        };
        for (i, r) in &self.drawn { if out.contains(i) { out.extend(r.clone()); } }
        for c in &self.coils { if matches!(g, Goal::Body(b) if c.is_on(b)) { out.extend(self.scene.items.iter().position(|i| i.mesh.id == c.mesh.id)); } }
        out
    }
    /// Whether the document shows a body on the stage.
    fn shows(&self, i: usize) -> bool { match self.mounts() { Some(a) => a.howto.as_ref().and_then(|h| h.stands(i)).map_or_else(|| a.pieces.get(i).is_some_and(|p| !p.is().hide && !a.doc.hidden(p.comp)), |s| s.0), None => self.shown.get(i).is_some_and(|s| !self.part.look(s.solid.id).hide) && !self.aside.contains(&i) } }
    /// A component the list was used for shows as picked, also when it runs into something.
    pub fn is_found(&self, c: CompId) -> bool { matches!((self.sight.goal, &self.asm), (Some(Goal::Comp(g)), Some(a)) if a.sel == [On::Comp(g)] && a.doc.mech.is_in(c, g)) }
    fn still_picked(&self, g: Goal) -> bool {
        self.tool.is_none() && !self.drawing() && match (g, &self.asm) { (Goal::Comp(c), Some(a)) => a.sel == [On::Comp(c)], (Goal::Body(b), None) => matches!(self.one().map(|p| &p.what), Some(Sel::Body(q)) if *q == b), _ => false }
    }
    /// Shows what was found, also when it is hidden, and lets the others step back. When something else is picked all is as before.
    pub fn sight_paint(&mut self, at_once: bool) {
        if self.sight.goal.is_some_and(|g| !self.still_picked(g)) { self.sight.goal = None; }
        let own = self.sight.goal.map(|g| self.things_of(g)).unwrap_or_default();
        let clears = self.sight.clears && !own.is_empty();
        let bodies = self.mounts().map_or(self.shown.len(), |a| a.pieces.len());
        for i in 0..self.scene.items.len() {
            let mine = own.contains(&i);
            let shows = i >= bodies || self.shows(i);
            let q = &mut self.scene.items[i];
            if i < bodies { q.visible = shows || mine; if mine && !shows { q.veil = false; } }
            let was = std::mem::replace(&mut q.faint, clears && !mine);
            if q.faint && was || at_once { q.alpha = q.goal(); }
        }
    }
    /// Whether most of these things lies behind others, seen from there.
    fn covered(&self, own: &BTreeSet<usize>, cam: &Cam) -> bool {
        let eye = cam.eye(self.room.w as f64, self.room.h as f64, self.scene.bounds());
        let pts: Vec<_> = own.iter().filter_map(|i| self.scene.items.get(*i)).flat_map(|i| i.mesh.edges.iter().flat_map(|e| e.pts.iter()).map(|p| i.place.point(*p))).collect();
        let some: Vec<_> = pts.iter().step_by(pts.len().div_ceil(LOOKS).max(1)).collect();
        some.iter().filter(|p| self.scene.covered(&eye, ***p, |i| own.contains(&i))).count() * 5 > some.len() * 2
    }
    /// Whether a box is in the view as a whole, and large enough to be seen.
    fn well_seen(&self, b: Aabb3, cam: &Cam) -> bool {
        let (w, h) = (self.room.w as f64, self.room.h as f64);
        let eye = cam.eye(w, h, b);
        let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
        for p in corners(b) { let (x, y, _) = eye.project(p); lo = (lo.0.min(x), lo.1.min(y)); hi = (hi.0.max(x), hi.1.max(y)); }
        lo.0 >= 0.0 && lo.1 >= 0.0 && hi.0 <= w && hi.1 <= h && (hi.0 - lo.0).max(hi.1 - lo.1) >= h * LARGE
    }
    /// The view stands where the list has brought it.
    fn sight_stands(&self) -> bool { self.sight.at == Some(self.flight_end()) }
    pub fn can_go_back(&self) -> bool { self.sight.was.is_some() && self.tool.is_none() && !self.drawing() }
    /// Another view was chosen: there is nothing to go back to any more.
    pub fn sight_over(&mut self) { (self.sight.was, self.sight.at) = (None, None); }
}

impl App {
    /// Goes to what was clicked in the list. It has to be picked already.
    pub fn find_on_stage(&mut self, g: Goal) {
        if self.page().is_some() || self.paper().is_some() || self.test().is_some() || self.makes().is_some() || self.cloths().is_some() || self.laid().is_some() || self.prints().is_some() || self.mills().is_some() || self.nests().is_some() || self.differs().is_some() { return; }
        let (now, ms, t) = (self.clock, self.flight(), self.t);
        let Some(w) = self.work_mut().filter(|w| w.film.is_none() && w.still_picked(g)) else { return };
        let own = w.things_of(g);
        let b = own.iter().filter_map(|i| w.scene.items.get(*i)).fold(Aabb3::EMPTY, |b, i| b.union(i.bounds()));
        if b.is_empty() || w.room.w <= 0.0 { return; }
        let c = w.flight_end();
        let mut to = c;
        if !w.well_seen(b, &c) {
            let all = w.best(c.yaw, c.pitch, c.fov);
            to = c.fit(b, w.room.w as f64, w.room.h as f64, [0.0; 4], ROOM);
            // nearly everything there is: then the whole of it, beside the view tools
            if to.h < all.h { to.h = to.h.powf(1.0 - STAYS) * all.h.powf(STAYS); } else if w.well_seen(b, &all) { to = all; }
        }
        (w.sight.goal, w.sight.clears) = (Some(g), w.covered(&own, &to));
        if to != c {
            if !w.sight_stands() { w.sight.was = Some((c, w.own_view)); }
            w.sight.at = Some(to);
            w.fly(to, now, ms);
            w.own_view = false;
        }
        w.paint(t, false);
        self.dirty = true;
    }
    /// Back to the view from before the list was used, with nothing picked.
    pub fn sight_back(&mut self) {
        let (now, ms) = (self.clock, self.flight());
        let Some(w) = self.work_mut() else { return };
        let Some((cam, own)) = w.sight.was.take() else { return };
        w.sight.at = None;
        w.fly(cam, now, ms);
        w.own_view = own;
        if self.asm().is_some() { self.asm_pick(None, false); } else { self.pick_at(None, false); }
        self.dirty = true;
    }
    /// Escape goes back while the view still stands where the list has brought it. Who has turned it since keeps it.
    pub fn sight_escape(&mut self) -> bool {
        let go = self.work().is_some_and(|w| w.sight.goal.is_some() && w.can_go_back() && w.sight_stands());
        if go { self.sight_back(); }
        go
    }
    /// The eye of a row was clicked: from now on it says alone whether the thing shows.
    pub fn sight_off(&mut self) { if let Some(w) = self.work_mut() { w.sight.goal = None; } }
}

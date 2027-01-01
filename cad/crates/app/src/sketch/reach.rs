//! Ends and corners: a line that goes on to the next one, two that meet, one cut in two, and how a chamfer is measured.
use ecad_say::{Said, say};
use super::alter::{Changer, Job};
use super::flat::{Flat, curve};
use super::hand::{Look4, hit};
use super::panel::small_para;
use super::{Thing, Tone, Tool};
use crate::app::App;
use crate::kit::*;
use crate::num::{How, Info, N};
use crate::theme::T;
use app_doc::app_sketch::{Bevel, EntityId, Other, Point2, Sketch};
use app_doc::steps::Kind;
use app_ui::geom::Pt;

/// How a chamfer is measured. The numbers are those of the last one.
#[derive(Clone, Debug, PartialEq)]
pub struct Slant { pub far: f64, pub by: By, pub other: f64, pub turn: f64 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum By { Same, Two, Angle }
impl Default for Slant { fn default() -> Self { Self { far: 3.0, by: By::Same, other: 5.0, turn: 30.0 } } }
impl Slant {
    pub fn how(&self, far: f64, flip: bool) -> Bevel { Bevel { far, other: match self.by { By::Same => Other::Same, By::Two => Other::Far(self.other), By::Angle => Other::Turn(self.turn) }, flip } }
}
const OTHER: &str = "sk other side";
const ANGLE: &str = "sk angle";

/// A line goes on, or two meet.
#[derive(Default)]
pub struct Reach { /** What is new, and what would be left. */ pub new: Vec<Vec<Point2>>, /** Where the button went down. */ from: Option<(EntityId, Point2)> }
/// A line is cut in two here.
#[derive(Default)]
pub struct Halve { pub at: Option<(EntityId, Point2)> }

fn under(a: &App, f: &Flat, p: Pt) -> Option<EntityId> { a.session().and_then(|s| hit(s, f, p, Look4 { lines: true, axes: Some(false) })).and_then(|q| q.ent()) }

impl Reach {
    pub fn away(&mut self, a: &mut App) { self.new.clear(); if let Some(s) = a.session_mut() { (s.hot, s.word) = (None, None); } }
    /// The other line, when the pointer was pulled from one to another.
    fn second(&self, a: &App, f: &Flat, p: Pt) -> Option<[(EntityId, Point2); 2]> { let from = self.from?; under(a, f, p).filter(|e| *e != from.0).map(|e| [from, (e, f.mm(p))]) }
    pub fn moved(&mut self, a: &mut App, f: &Flat, p: Pt) {
        let (two, one) = (self.second(a, f, p), if self.from.is_some() { None } else { under(a, f, p) });
        let Some(s) = a.session_mut() else { return };
        s.hot = two.map(|l| l[1].0).or(one).or(self.from.map(|l| l.0)).map(Thing::Ent);
        self.new.clear();
        let r = match (two, one) {
            (Some([x, y]), _) => s.sk.corner_preview(x, y).map(Vec::from),
            (None, Some(e)) => s.sk.extend_preview(e, f.mm(p)).map(|l| vec![l]),
            _ => { s.say(if self.from.is_some() { say!("Let go over the line it should meet") } else { Said::default() }, Tone::Plain); return; }
        };
        match r { Ok(l) => { self.new = l; s.say(if two.is_some() { say!("Meet in a corner") } else { Said::default() }, Tone::Plain); } Err(e) => s.say(e.why, Tone::Bad) }
    }
    pub fn down(&mut self, a: &mut App, f: &Flat, p: Pt) { self.from = None; self.from = under(a, f, p).map(|e| (e, f.mm(p))); if self.from.is_none() { a.tell(say!("Click a line near the end that should go on"), None); } }
    pub fn drop(&mut self) -> bool { self.new.clear(); self.from.take().is_some() }
    pub fn up(&mut self, a: &mut App, f: &Flat, p: Pt) {
        let (two, here) = (self.second(a, f, p), under(a, f, p));
        let Some(from) = self.from.take() else { return };
        self.new.clear();
        if two.is_none() && here != Some(from.0) { self.moved(a, f, p); return; }
        let Some(mut t) = a.session().map(|s| s.sk.clone()) else { return };
        match if let Some([x, y]) = two { t.corner(x, y) } else { t.extend(from.0, from.1) } {
            Ok(r) => { a.commit(t, true); lost(a, r.dropped.len()); }
            Err(e) => a.tell(&e.why, None),
        }
        self.moved(a, f, p);
    }
}
/// Says that sizes went which made no sense any more.
fn lost(a: &mut App, n: usize) { if n > 0 { a.tell(&if n == 1 { say!("One constraint or dimension of the old end is gone") } else { say!("{n} constraints and dimensions of the old end are gone") }, App::undo_act()); } }

impl Halve {
    pub fn away(&mut self, a: &mut App) { self.at = None; if let Some(s) = a.session_mut() { (s.hot, s.word) = (None, None); } }
    pub fn moved(&mut self, a: &mut App, f: &Flat, p: Pt) {
        let e = under(a, f, p);
        let Some(s) = a.session_mut() else { return };
        s.hot = e.map(Thing::Ent);
        let place = e.and_then(|e| Some((e, place(&s.sk, e, f.mm(p), 11.0 * f.u)?)));
        self.at = place.as_ref().map(|(e, q)| (*e, q.0));
        s.say(place.map_or(Said::default(), |(_, q)| q.1), Tone::Plain);
    }
    pub fn up(&mut self, a: &mut App, f: &Flat, p: Pt) {
        self.moved(a, f, p);
        let Some((e, at)) = self.at.take() else { a.tell(say!("Click a line where it should be cut in two"), None); return };
        let Some(mut t) = a.session().map(|s| s.sk.clone()) else { return };
        let round = t.entity(e).is_some_and(|e| e.ends().is_none());
        match t.split(e, at) {
            Ok(r) => { if let Some(s) = a.session_mut() { s.tie_halves(&r.ents.iter().map(|two| [e, *two]).collect::<Vec<_>>()); } a.commit(t, true); a.tell(if round { say!("Split in two halves. Drag the new points along it") } else { say!("Split in two. Drag the new point along it") }, App::undo_act()); }
            Err(r) => a.tell(&r.why, None),
        }
        if let Some(s) = a.session_mut() { s.hot = None; }
    }
}
/// Where a line is cut: where another one crosses it or ends on it, in its middle, or where one points.
fn place(sk: &Sketch, e: EntityId, at: Point2, near: f64) -> Option<(Point2, Said)> {
    let g = curve(sk, e)?;
    let best = sk.crossed_at(e).into_iter().map(|p| (p, say!("Where they cross"))).chain((!g.is_full()).then(|| (g.at(g.after(g.length() / 2.0)).0, say!("Middle")))).filter(|q| q.0.dist(at) < near).min_by(|a, b| a.0.dist(at).total_cmp(&b.0.dist(at)));
    Some(best.unwrap_or_else(|| (g.at(g.nearest(at)).0, Said::default())))
}

// ---- how a chamfer is measured, beside it ----
pub fn slant_card(a: &App, t: T) -> Vec<El> {
    let h = &a.habits.slant;
    let one = |n: Said, by: By| (None, n, h.by == by, act(move |a: &mut App| { a.habits.slant.by = by; a.dirty = true; }));
    let mut e = vec![label(t, say!("Measured by")), seg(t, "slant", true, vec![one(say!("One size"), By::Same), one(say!("Two"), By::Two), one(say!("Angle"), By::Angle)])];
    match h.by {
        By::Same => {}
        By::Two => e.push(kv(t, say!("On the second line"), a.num(N::Own(OTHER), "right", How::Plain))),
        By::Angle => e.push(kv(t, say!("Angle to the first line"), a.num(N::Own(ANGLE), "right", How::Plain))),
    }
    if h.by != By::Same { e.push(small_para(t, say!("The first line is the one you point at."))); }
    e
}
impl App {
    fn slants(&self) -> bool { matches!(self.session().and_then(|s| s.tool.as_ref()), Some(Tool::Alter(Changer { job: Job::Round(r), .. })) if r.flat) }
    pub fn slant_info(&self, k: &str) -> Option<Info> {
        if !self.slants() { return None; }
        let i = |value, sign, kind, max, name: Said| Some(Info { value, sign, kind, min: 0.0, max, sum: None, drives: None, name: name.into() });
        match k { OTHER => i(self.habits.slant.other, "", Kind::Length, 10000.0, say!("On the second line")), ANGLE => i(self.habits.slant.turn, "", Kind::Angle, 179.0, say!("Angle to the first line")), _ => None }
    }
    pub fn slant_set(&mut self, k: &str, v: f64) -> bool {
        if v <= 0.0 { return k == OTHER || k == ANGLE; }
        match k { OTHER => self.habits.slant.other = v, ANGLE => self.habits.slant.turn = v, _ => return false }
        self.dirty = true;
        true
    }
    /// Typing in one of these does not put the tool down.
    pub fn stays(k: &str) -> bool { k == OTHER || k == ANGLE || k.starts_with("sk bring") || k.starts_with("sk move") }
}

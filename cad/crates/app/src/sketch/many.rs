//! Patterns in the open sketch: things repeated in rows or in a ring. One is made out of what is picked, and everything about it is changed
//! beside it while it is picked. Its copies are lines like others for the part, but here they only follow.
use ecad_say::{Said, say};
use super::alter::{Changer, Job, run_of};
use super::flat::Flat;
use super::hand::{Look4, hit};
use super::moving::meant;
use super::panel::small_para;
use super::{Session, Thing, Tone, Tool, text};
use crate::app::App;
use crate::kit::*;
use crate::num::{How, doc};
use crate::theme::*;
use crate::view::V;
use app_doc::app_sketch::{Entity, EntityId, Point2, PointId, Region, Regions, Sketch};
use app_doc::steps::{Does, Key, Region as Mark, Repeat, Step};
use app_doc::sums::plain;
use app_doc::Values;
use app_engine::repeat::{self, Copies, copy_of, hub, is_copy, whole};
use app_ui::el::{col, row};
use app_ui::geom::Pt;

/// The patterns of a sketch with their numbers worked out, or why one does not work.
pub type Works = Vec<(u32, Result<Copies, Said>)>;
pub fn repeats_of(s: &Step) -> &[Repeat] { if let Does::Sketch(k) = &s.does { &k.repeats } else { &[] } }
pub fn works(v: &Values, s: &Step) -> Works { let mut l: Works = repeats_of(s).iter().map(|r| (r.id, Copies::new(v, r))).collect(); l.sort_by_key(|r| r.0); l }

/// The drawing with all copies in it, and what is wrong with the patterns that do not work.
pub fn filled(sk: &Sketch, w: &Works) -> (Sketch, Vec<(u32, Said)>) {
    let (mut t, mut bad) = (sk.clone(), vec![]);
    for (id, r) in w { match r.as_ref().map_err(Clone::clone).and_then(|r| repeat::full(&t, std::slice::from_ref(r))) { Ok(n) => t = n, Err(e) => bad.push((*id, e)) } }
    (t, bad)
}
/// The closed shapes of a drawing with its letters and copies.
pub fn regions(full: &Sketch, letters: &text::Written, w: &Works) -> Regions {
    let mut r = text::regions(full, letters);
    let l: Vec<Copies> = w.iter().filter_map(|r| r.1.as_ref().ok().cloned()).collect();
    let sets = repeat::sets(&r, &l);
    r.sets.extend(sets);
    r
}
/// Whether a closed shape is only made of copies.
pub fn of_copies(r: &Region) -> bool { r.outline.sides.iter().all(|s| is_copy(s.from.number())) }

impl Session {
    pub fn repeat(&self, id: u32) -> Option<&Repeat> { self.repeats.iter().find(|r| r.id == id) }
    fn copies(&self, id: u32) -> Option<&Copies> { self.works().iter().find(|w| w.0 == id)?.1.as_ref().ok() }
    /// The pattern whose copy is here, and which copy that is. Also one that was left out, while its pattern is picked.
    pub fn copy_at(&self, f: &Flat, p: Pt) -> Option<(u32, (u32, u32))> {
        let (at, near) = (f.mm(p), 7.0 * f.u);
        let line = |sk: &Sketch| sk.entities().iter().filter(|e| is_copy(e.id.number())).filter_map(|e| { let d = sk.piece(e.id).map_or_else(|| e.what.points().next().and_then(|p| sk.point(p)).map(|q| q.dist(at)), |g| Some(g.distance(at)))?; Some((e.id.number(), d)) }).filter(|q| q.1 < near).min_by(|a, b| a.1.total_cmp(&b.1)).and_then(|q| copy_of(q.0));
        let spot = |id: u32, no: u32| self.copies(id).map(|c| (id, (no % c.many as u32, no / c.many as u32)));
        if let Some((id, no, _)) = line(&self.know.full) { return spot(id, no); }
        if let [Thing::Repeat(id)] = self.sel[..] && let Some(t) = self.left_out(id) && let Some((id, no, _)) = line(&t) { return spot(id, no); }
        let i = self.know.regions.at(at)?;
        let r = self.know.regions.list.get(i).filter(|r| of_copies(r))?;
        copy_of(r.outline.sides.first()?.from.number()).and_then(|(id, no, _)| spot(id, no))
    }
    /// The drawing with the copies of a pattern that are left out, and no others.
    pub fn left_out(&self, id: u32) -> Option<Sketch> {
        let c = self.copies(id).filter(|c| !c.of.skip.is_empty())?;
        let mut t = self.sk.clone();
        let of: Vec<EntityId> = c.of.of.iter().map(|n| EntityId::new(*n)).collect();
        for q in c.list(&self.sk, true).ok()? { if c.of.skip.contains(&q.at) { t.stamp(&of, &q.to, |i| whole(id) | q.no << 10 | i as u32).ok()?; } }
        Some(t)
    }
    /// The closed shapes of a pattern, with those of its original.
    pub fn repeated(&self, id: u32) -> Vec<usize> {
        let Some(r) = self.repeat(id) else { return vec![] };
        let own = |q: &Region| q.outline.sides.iter().all(|s| r.of.contains(&s.from.number()));
        let mut l: Vec<usize> = self.know.regions.list.iter().enumerate().filter(|q| own(q.1)).map(|q| q.0).collect();
        l.extend(self.know.regions.sets.iter().find(|s| s.0 == whole(id)).into_iter().flat_map(|s| &s.1));
        l
    }
    /// The same, as a step remembers them. More copies later on belong to it as well.
    pub fn repeat_marks(&self, id: u32) -> Vec<Mark> {
        let mut out: Vec<Mark> = vec![];
        for i in self.repeated(id) { let m = app_engine::shape::mark(&self.know.regions, i); if !out.contains(&m) { out.push(m); } }
        out
    }
}

/// In a few words what it is.
fn short(r: &Repeat, c: Option<&Copies>) -> Said {
    let n = c.map_or(0, |c| (c.many * c.rows).saturating_sub(r.skip.iter().filter(|s| (s.0 as usize) < c.many && (s.1 as usize) < c.rows).count()));
    match (r.ring, c) { (_, None) => if r.ring { say!("Circular") } else { say!("Rectangular") }, (true, _) => say!("{n} in a circle"), (_, Some(c)) if c.rows > 1 => say!("{n} in {} rows", c.rows), _ => say!("{n} in a row") }
}
/// The rows of the patterns, for the panel when nothing is picked.
pub fn list(v: &V<'_>, s: &Session) -> Option<El> {
    let t = v.t;
    if s.repeats.is_empty() { return None; }
    let rows = s.repeats.iter().map(|r| super::panel::text_row(t, s, Thing::Repeat(r.id), "pattern", short(r, s.copies(r.id)), s.know.wrong.iter().any(|w| w.0 == r.id)));
    Some(section(t, false).kid(head(t, if s.repeats.len() == 1 { say!("Pattern") } else { say!("Patterns") })).kids(rows.collect::<Vec<_>>()))
}

// ---- making one ----

/// What should be repeated is picked.
#[derive(Default)]
pub struct Choose;
/// Something is clicked that a pattern needs: the middle of its ring, or the line it runs along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim { Middle(u32), Along(u32) }

fn under(s: &Session, f: &Flat, p: Pt) -> Option<EntityId> { hit(s, f, p, Look4 { lines: true, axes: Some(false) }).and_then(|q| q.ent()) }
impl Choose {
    pub fn moved(&self, a: &mut App, f: &Flat, p: Pt) { if let Some(s) = a.session_mut() { s.hot = under(s, f, p).map(Thing::Ent); } }
    pub fn up(&self, a: &mut App, f: &Flat, p: Pt) {
        let whole = a.habits.whole;
        let Some(s) = a.session_mut() else { return };
        let Some(e) = under(s, f, p) else { return };
        let row: Vec<Thing> = if whole { run_of(&s.sk, e) } else { vec![e] }.into_iter().map(Thing::Ent).collect();
        if s.sel.contains(&Thing::Ent(e)) { s.sel.retain(|q| !row.contains(q)); } else { for q in row { if !s.sel.contains(&q) { s.sel.push(q); } } }
    }
}
impl Aim {
    pub fn how(self) -> Said { if let Self::Middle(_) = self { say!("**Click** a circle, an arc or a point for the middle of the ring") } else { say!("**Click** the line or the axis that the row should follow") } }
    fn find(self, s: &Session, f: &Flat, p: Pt) -> Option<Thing> {
        let q = hit(s, f, p, Look4 { lines: false, axes: Some(true) })?;
        match (self, &q) {
            (Self::Middle(_), Thing::Point(_)) => Some(q),
            (Self::Middle(_), Thing::Ent(e)) => s.sk.entity(*e).is_some_and(|e| e.centre().is_some() || matches!(e, Entity::Dot { .. })).then_some(q),
            (Self::Along(_), Thing::Ent(e)) => s.sk.entity(*e).is_some_and(|e| e.is_line()).then_some(q),
            _ => None,
        }
    }
    pub fn moved(self, a: &mut App, f: &Flat, p: Pt) { if let Some(s) = a.session_mut() { s.hot = self.find(s, f, p); } }
    /// True if that is done.
    pub fn up(self, a: &mut App, f: &Flat, p: Pt) -> bool {
        let Some(s) = a.session_mut() else { return true };
        let Some(q) = self.find(s, f, p) else { a.tell(if let Self::Middle(_) = self { say!("Click something round or a point") } else { say!("Click a straight line or an axis") }, None); return false };
        let mut sk = s.sk.clone();
        // a point that is not there by itself becomes one
        let on = match q {
            Thing::Point(PointId::ORIGIN) => 0,
            Thing::Point(p) => { let e = sk.entities().iter().find(|e| e.what.centre() == Some(p) || e.what == Entity::Dot { p }).map(|e| e.id); match e.map_or_else(|| sk.dot(p), Ok) { Ok(e) => e.number(), Err(e) => { a.tell(&e.why, None); return false; } } }
            Thing::Ent(EntityId::X) => 0,
            q => q.ent().map_or(0, |e| e.number()),
        };
        s.hot = None;
        let (Self::Middle(id) | Self::Along(id)) = self;
        if let Some(r) = s.repeats.iter_mut().find(|r| r.id == id) { if let Self::Middle(_) = self { r.on = on; } else { r.along = on; r.toward = 0.0.into(); } }
        a.commit(sk, true);
        a.pick_thing(Some(Thing::Repeat(id)), false, None);
        true
    }
}

impl App {
    /// Makes a pattern out of what is picked. True if there is one now.
    pub fn repeat_picked(&mut self) -> bool {
        let Some(s) = self.session_mut() else { return false };
        let of = meant(s);
        if of.is_empty() { return false; }
        if of.len() > repeat::THINGS { self.tell(say!("These are too many things for one pattern"), None); return false; }
        let Some(id) = (1..repeat::PATTERNS).find(|i| s.repeats.iter().all(|r| r.id != *i)) else { self.tell(say!("There are too many patterns in this sketch"), None); return false };
        // far enough apart to stand beside each other
        let (lo, hi) = app_engine::shape::extent(&[app_engine::shape::Shape { outer: of.iter().filter_map(|e| s.sk.piece(*e)).map(|g| (0, g)).collect(), holes: vec![] }]);
        let size = |d: f64| if d.is_finite() && d > 1e-6 { super::alter::nice(d * 1.5) } else { 10.0 };
        let r = Repeat { id, apart: size(hi.x - lo.x).into(), gap: size(hi.y - lo.y).into(), of: of.iter().map(|e| e.number()).collect(), ..Repeat::default() };
        s.repeats.push(r);
        let sk = s.sk.clone();
        self.commit(sk, true);
        self.pick_thing(Some(Thing::Repeat(id)), false, None);
        true
    }
    /// Changes a pattern.
    pub fn change_repeat(&mut self, id: u32, live: bool, f: impl FnOnce(&mut Repeat)) {
        self.change_beside(live, |k| { f(k.repeats.iter_mut().find(|r| r.id == id).ok_or(say!("This pattern is not there any more"))?); Ok(()) });
    }
    /// Something is clicked for a pattern.
    fn aim(&mut self, q: Aim) { self.put_down(); if let Some(s) = self.session_mut() { s.tool = Some(Tool::Alter(Changer::new(Job::Aim(q)))); } self.dirty = true; }
    /// Leaves a copy out, or brings it back.
    pub fn flip_copy(&mut self, id: u32, at: (u32, u32)) { self.change_repeat(id, false, |r| if r.skip.contains(&at) { r.skip.retain(|s| *s != at); } else { r.skip.push(at); }); }
    /// The copies become ordinary lines, with the rules of the original. The first one leads their sizes.
    pub fn repeat_to_lines(&mut self, id: u32) {
        let Some(s) = self.session() else { return };
        let Some(c) = s.copies(id).cloned() else { return };
        let (mut sk, of) = (s.sk.clone(), c.things(&s.sk));
        let l = match c.list(&sk, false) { Ok(l) => l, Err(e) => { self.tell(&e, None); return; } };
        if l.len() * of.len() > 600 { self.tell(say!("These would be too many lines. Repeat fewer of them, or let it stay a pattern"), None); return; }
        for q in l { if let Err(e) = sk.shift(&of, &q.to, true) { self.tell(&e.why, None); return; } }
        if let Some(s) = self.session_mut() { s.repeats.retain(|r| r.id != id); s.sel.clear(); s.hot = None; }
        self.commit(sk, true);
        self.tell(say!("The copies are lines now"), Self::undo_act());
    }

    // ---- pulling at a copy ----
    /// What pulling at a copy changes, if its row can be pulled.
    pub fn grip_copy(&self, id: u32, from: Point2) -> Option<Spread> {
        let (f, s) = (self.flat()?, self.session()?);
        let (_, at) = s.copy_at(&f, f.px(from)).filter(|c| c.0 == id)?;
        let c = s.copies(id)?;
        if c.of.ring { return None; }
        let ways = c.ways(&s.sk).ok()?;
        let side = usize::from(at.0 == 0);
        let (n, all, v, num) = if side == 0 { (at.0, c.many, c.apart, &c.of.apart) } else { (at.1, c.rows, c.gap, &c.of.gap) };
        plain(&num.0).then(|| Spread { id, side, from, way: ways[side], n: if c.of.total { f64::from(n) / (all - 1).max(1) as f64 } else { f64::from(n) }, was: v })
    }
    pub fn spread(&mut self, l: &Spread, f: &Flat, p: Pt) {
        let v = super::draw::evenly(l.was + (f.mm(p) - l.from).dot(l.way) / l.n, super::draw::fine(f.u));
        if v == 0.0 { return; }
        self.change_repeat(l.id, true, |r| if l.side == 0 { r.apart = v.into() } else { r.gap = v.into() });
        if let Some(s) = self.session_mut() { s.say(say!("Distance {}", fmt(v, 3)), Tone::Plain); }
    }
}
/// A copy that is pulled along its row.
pub struct Spread { id: u32, side: usize, from: Point2, way: Point2, n: f64, was: f64 }

// ---- beside it ----

pub fn choose_card(a: &App, t: T, s: &Session) -> Vec<El> {
    let n = meant(s).len();
    let mut e = vec![label(t, say!("One click takes")), super::moving::takes(a, t)];
    if n > 0 { e.push(small_para(t, say!("{n} thing picked.|{n} things picked.")).margin(6.0, 0.0, 0.0, 0.0)); }
    e
}
pub fn foot(t: T, s: &Session) -> Option<El> {
    if !matches!(&s.tool, Some(Tool::Alter(Changer { job: Job::Repeat(_), .. }))) || meant(s).is_empty() { return None; }
    Some(row().kid(btn(t, None, say!("Repeat it"), Look::Main, act(|a| a.tool_enter())).id("repeat it").tip(say!("Repeat it"), "Enter", "").grow(1.0)).kid(btn(t, None, say!("Cancel"), Look::Plain, act(|a| a.pencil(None))).id("repeat leave").tip(say!("Leave it as it is"), "Esc", "")))
}
pub fn card(v: &V<'_>, s: &Session, id: u32) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let Some(r) = s.repeat(id) else { return vec![] };
    let set = |f: fn(&mut Repeat)| act(move |a: &mut App| a.change_repeat(id, false, f));
    let n = |name: Said, k: &'static str| kv(t, name, a.num(doc(s.step, Key(k, id)), "right", How::Plain));
    let c = s.copies(id);
    let mut out = vec![crate::view::right::title(t, Some("pattern"), say!("Pattern"), Some(para(say!("{}. The copies follow the original.", short(r, c)), body(), t.ink2)))];
    let mut e = vec![seg(t, "repeat kind", true, vec![(None, say!("Rectangular"), !r.ring, set(|r| r.ring = false)), (None, say!("Circular"), r.ring, set(|r| r.ring = true))])];
    if let Some((_, why)) = s.know.wrong.iter().find(|w| w.0 == id) { e.push(note(t, Mood::Bad, super::rules::cap(why.clone()), vec![]).margin(8.0, 0.0, 0.0, 0.0)); }
    e.push(n(say!("How many"), "many").margin(6.0, 0.0, 0.0, 0.0));
    let names = |n: u32| super::rules::low(super::rules::of(&s.know.names, EntityId::new(n)));
    if r.ring {
        e.push(n(say!("How far round"), "over"));
        e.push(kv(t, say!("Around"), link(t, &if r.on == 0 { say!("the origin") } else { names(r.on) }, act(move |a| a.aim(Aim::Middle(id))))));
        e.push(switch(t, say!("Copies turn along"), !r.upright, set(|r| r.upright = !r.upright)));
        if c.is_some_and(|c| c.middle(&s.sk).is_ok_and(|m| m.dist(hub(&s.sk, &c.things(&s.sk))) < 1e-6)) { e.push(small_para(t, say!("It lies in the middle of its ring, so the copies lie on it. Click above for another middle.")).margin(4.0, 0.0, 0.0, 0.0)); }
        out.push(section(t, true).kids(e));
    } else {
        e.push(n(if r.total { say!("Whole length") } else { say!("Distance") }, "apart"));
        e.push(n(say!("Direction"), "toward"));
        e.push(kv(t, say!("Along"), link(t, &if r.along == 0 { say!("the X axis") } else { names(r.along) }, act(move |a| a.aim(Aim::Along(id))))));
        e.push(switch(t, say!("First to last"), r.total, set(|r| r.total = !r.total)));
        out.push(section(t, true).kids(e));
        let mut e = vec![n(say!("Rows"), "rows")];
        if r.rows.0.trim() != "1" { e.push(n(if r.total { say!("First to last row") } else { say!("Between the rows") }, "beside")); e.push(n(say!("Direction of the rows"), "across")); }
        out.push(section(t, false).kids(e));
    }
    let mut e = section(t, false).kid(small_para(t, say!("Double click a copy to leave it out, and again to bring it back.")));
    if c.is_some_and(|c| r.skip.iter().any(|s| (s.0 as usize) < c.many && (s.1 as usize) < c.rows)) { e = e.kid(link(t, say!("Bring all back"), set(|r| r.skip.clear()))); }
    out.push(e);
    let mut l = col().pads(6.0, 7.0, 10.0, 7.0).line_top(t.line2);
    if c.is_some() { l = l.kid(action(t, "line", say!("Turn into lines"), "", act(move |a| a.repeat_to_lines(id)))); }
    out.push(l.kid(action(t, "trash", say!("Delete"), "Del", act(|a| a.wipe(None)))));
    out
}
/// What is gone from the drawing leaves its patterns. Those that have nothing left go.
pub fn trimmed(l: &mut Vec<Repeat>, sk: &Sketch) {
    let there = |n: u32| n != 0 && sk.entity(EntityId::new(n)).is_some();
    for r in l.iter_mut() { for n in &mut r.of { if !there(*n) { *n = 0; } } if !there(r.on) { r.on = 0; } if !there(r.along) { r.along = 0; } }
    l.retain(|r| r.of.iter().any(|n| *n != 0));
}

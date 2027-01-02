//! Moving, turning and scaling what is picked in the sketch, or a copy of it. It is pulled in the view, with exact numbers beside it, and
//! stays blue until it is kept.
use ecad_say::{Said, say};
use super::alter::{Changer, Job, run_of};
use super::flat::{Flat, Inks, curve};
use super::hand::{Look4, hit};
use super::panel::small_para;
use super::{Session, Thing, Tone, Tool};
use crate::app::App;
use crate::kit::*;
use crate::num::{How, Info, N};
use crate::theme::*;
use crate::view::V;
use app_doc::app_sketch::{EntityId, FAR, Point2, PointId, Shift, Sketch};
use app_doc::steps::{Kind, Lettering, Num};
use app_engine::lettering::{self, Want};
use app_engine::letters::Letter;
use app_ui::el::row;
use app_ui::geom::{Pt, pt};
use kern_math::Vec2;

const RIGHT: &str = "sk move x";
const UP: &str = "sk move y";
const TURN: &str = "sk move turn";
const SIZE: &str = "sk move size";
/// How far the knob for turning stands from the middle, on the screen.
const ARM: f32 = 74.0;
const NEAR: f32 = 12.0;

/// What the pointer has hold of.
#[derive(Clone, Copy, Debug)]
enum Grab { /** Everything, where it was taken, and whether that is one of its points. */ All { from: Point2, end: bool, was: Vec2 }, /** The knob, and how far it was turned already. */ Knob { was: f64 }, /** The place it turns about. */ Middle { was: Shift } }

#[derive(Default)]
pub struct Moving {
    go: Shift,
    copy: bool,
    /// The place it turns about was chosen. Else it is its middle.
    own: bool,
    grab: Option<Grab>,
    /// What was pressed on, and whether that click picked it.
    press: Option<(Thing, bool)>,
    /// What it would become, or why it cannot.
    seen: Option<Result<(Sketch, Vec<Lettering>, usize, usize), Said>>,
    letters: Vec<Letter>,
}

/// The things of the drawing that are meant by what is picked. A text goes with what it stands on, and a closed shape with its lines.
pub fn meant(s: &Session) -> Vec<EntityId> {
    let mut l: Vec<EntityId> = vec![];
    for q in &s.sel {
        let mut add = |e: EntityId| if s.sk.drawn(e).is_some() && !l.contains(&e) { l.push(e); };
        match q {
            Thing::Ent(e) => add(*e),
            Thing::Text(id) => if let Some(t) = s.text(*id) { add(EntityId::new(t.on)); },
            Thing::Repeat(id) => if let Some(r) = s.repeat(*id) { for n in &r.of { add(EntityId::new(*n)); } },
            q => if let Some(r) = q.shape().and_then(|k| s.know.shape(k)).and_then(|i| s.know.regions.list.get(i)) { for o in std::iter::once(&r.outline).chain(&r.holes) { for g in &o.sides { add(g.from); } } },
        }
    }
    l
}
/// The middle of the box around things.
fn middle(sk: &Sketch, l: &[EntityId]) -> Option<Point2> {
    let mut b: Option<(Point2, Point2)> = None;
    let dots = l.iter().filter(|e| sk.piece(**e).is_none()).filter_map(|e| sk.point(sk.entity(*e)?.points().next()?));
    for p in l.iter().filter_map(|e| curve(sk, *e)).flat_map(|g| g.trace(0.0, 1.0)).chain(dots) {
        let (a, z) = b.unwrap_or((p, p));
        b = Some((Point2::new(a.x.min(p.x), a.y.min(p.y)), Point2::new(z.x.max(p.x), z.y.max(p.y))));
    }
    b.map(|(a, z)| (a + z) * 0.5)
}
/// A number of a text that grows with it.
fn grow(n: &mut Num, k: f64) { if k != 1.0 { *n = match n.0.trim().parse::<f64>() { Ok(v) => (v * k).into(), _ => format!("({})*{}", n.0, crate::kit::fmt(k, 6)).as_str().into() }; } }

impl Session {
    pub fn moving(&self) -> Option<&Moving> { if let Some(Tool::Alter(Changer { job: Job::Move(m), .. })) = &self.tool { Some(m) } else { None } }
}

impl Moving {
    pub fn letters(&self) -> &[Letter] { &self.letters }
    pub fn pending(&self) -> bool { !self.go.is_nothing() }
    pub fn begin(&mut self, a: &mut App) {
        if let Some(s) = a.session_mut() { let l = meant(s); s.sel.retain(|q| matches!(q, Thing::Text(_))); let texts: Vec<u32> = s.sel.iter().filter_map(|q| if let Thing::Text(i) = q { s.text(*i).map(|t| t.on) } else { None }).collect(); s.sel.extend(l.into_iter().filter(|e| !texts.contains(&e.number())).map(Thing::Ent)); }
        self.renew(a);
    }
    pub fn how(&self, a: bool) -> Said { if !a { say!("**Click** what should move, or **pull** it") } else if self.pending() { say!("**Enter** keeps it there. **Pull** on, or type the numbers beside it") } else { say!("**Pull** it to its place, by one of its points to set it down exactly. The knob turns it") } }

    /// What would come of it now.
    fn renew(&mut self, a: &mut App) {
        a.dirty = true;
        self.letters.clear();
        let Some(s) = a.session_mut() else { return };
        let ids = meant(s);
        if ids.is_empty() { (self.go, self.own) = (Shift::default(), false); }
        if !self.own && self.go.is_nothing() { self.go.about = middle(&s.sk, &ids).unwrap_or_default(); }
        (s.ghost, self.seen) = (None, None);
        if ids.is_empty() || !self.pending() { return; }
        let mut t = s.sk.clone();
        let r = t.shift(&ids, &self.go, self.copy).map_err(|e| e.why).and_then(|r| self.reword(&s.texts, &r.all).map(|l| (r, l)));
        self.seen = Some(match r {
            Err(why) => { s.say(why.clone(), Tone::Bad); Err(why) }
            Ok((r, l)) => {
                s.ghost = Some(t.clone());
                let now: Vec<Lettering> = l.iter().filter(|t| r.all.iter().any(|e| e.1.number() == t.on)).cloned().collect();
                if let Some(w) = a.work() { self.letters = now.iter().filter_map(|q| lettering::set(&t, &Want::new(&w.part, &w.vals, q).ok()?).ok()).flatten().collect(); }
                Ok((t, l, r.dropped, r.changed))
            }
        });
    }
    /// The texts that stand on what is moved go along, and are copied with it.
    fn reword(&self, old: &[Lettering], all: &[(EntityId, EntityId)]) -> Result<Vec<Lettering>, Said> {
        let mut out = old.to_vec();
        for t in old {
            let Some((_, to)) = all.iter().find(|e| e.0.number() == t.on) else { continue };
            let mut n = Lettering { on: to.number(), ..t.clone() };
            for v in [&mut n.tall, &mut n.gap, &mut n.lift, &mut n.shift] { grow(v, self.go.size); }
            let w = self.go.turn;
            if w != 0.0 { n.turn = match n.turn.0.trim().parse::<f64>() { Ok(v) => { let v = (v + w).rem_euclid(360.0); (if v > 180.0 { v - 360.0 } else { v }).into() } _ => format!("({})+({})", n.turn.0, fmt(w, 6)).as_str().into() }; }
            if self.copy { n.id = (1..1024).find(|i| out.iter().all(|t| t.id != *i)).ok_or(say!("There are too many texts in this sketch"))?; out.push(n); } else if let Some(o) = out.iter_mut().find(|o| o.id == t.id) { *o = n; }
        }
        Ok(out)
    }

    // ---- the pointer ----
    fn hub(&self) -> Point2 { self.go.at(self.go.about) }
    fn knob(&self, f: &Flat) -> Pt { let (s, c) = (self.go.turn as f32).to_radians().sin_cos(); let (m, d) = (f.px(self.hub()), f.px(self.hub() + Vec2::new(f64::from(c), f64::from(s))) - f.px(self.hub())); let l = d.len().max(1e-6); pt(m.x + d.x * ARM / l, m.y + d.y * ARM / l) }
    fn under(s: &Session, f: &Flat, p: Pt) -> Option<Thing> { hit(s, f, p, Look4 { lines: true, axes: Some(false) }).filter(|q| q.ent().is_some()).or_else(|| s.text_at(f.mm(p), 3.0 * f.u).map(Thing::Text)) }
    pub fn moved(&mut self, a: &mut App, f: &Flat, p: Pt) {
        let Some(s) = a.session_mut() else { return };
        let any = !meant(s).is_empty();
        let own = any && ((self.knob(f) - p).len() < NEAR || (f.px(self.hub()) - p).len() < NEAR);
        s.hot = if own { None } else { Self::under(s, f, p) };
        let word = if !own { Said::default() } else if (self.knob(f) - p).len() < NEAR { say!("Pull to turn it") } else { say!("It turns about this place. Pull it elsewhere") };
        s.say(match &self.seen { Some(Err(w)) if word.is_empty() => w.clone(), _ => word.clone() }, if matches!(&self.seen, Some(Err(_))) && word.is_empty() { Tone::Bad } else { Tone::Plain });
    }
    pub fn away(&mut self, a: &mut App) { if let Some(s) = a.session_mut() { (s.hot, s.word) = (None, None); } }
    pub fn down(&mut self, a: &mut App, f: &Flat, p: Pt) {
        (self.grab, self.press) = (None, None);
        let Some(s) = a.session() else { return };
        let any = !meant(s).is_empty();
        if any && (self.knob(f) - p).len() < NEAR { self.grab = Some(Grab::Knob { was: self.go.turn }); return; }
        if any && (f.px(self.hub()) - p).len() < NEAR { self.grab = Some(Grab::Middle { was: self.go }); return; }
        // pressing on something new picks it, so that it can be pulled at once
        let q = Self::under(s, f, p);
        let new = q.as_ref().is_some_and(|q| !s.sel.contains(q));
        let row: Vec<Thing> = match &q { Some(Thing::Ent(e)) if a.habits.whole => run_of(&s.sk, *e).into_iter().map(Thing::Ent).collect(), Some(q) => vec![q.clone()], None => vec![] };
        if new && !self.pending() { if let Some(s) = a.session_mut() { for q in row { if !s.sel.contains(&q) { s.sel.push(q); } } } self.renew(a); }
        self.press = q.map(|q| (q, new));
        let Some(s) = a.session() else { return };
        let ids = meant(s);
        if ids.is_empty() { return; }
        // a point of it that is taken hold of can be put exactly on something
        let ends = ids.iter().filter_map(|e| s.sk.entity(*e)).flat_map(|e| e.points().collect::<Vec<_>>()).filter_map(|p| Some(self.go.at(s.sk.point(p)?)));
        let end = ends.map(|e| (e, (f.px(e) - p).len())).filter(|e| e.1 < NEAR).min_by(|a, b| a.1.total_cmp(&b.1));
        self.grab = Some(Grab::All { from: end.map_or(f.mm(p), |e| e.0), end: end.is_some(), was: self.go.by });
    }
    pub fn drag(&mut self, a: &mut App, f: &Flat, p: Pt) {
        let (Some(g), Some(s)) = (self.grab, a.session()) else { return };
        let ids = meant(s);
        // points of what stays, and of the original of a copy
        let gone: Vec<PointId> = if self.copy { vec![] } else { ids.iter().filter_map(|e| s.sk.entity(*e)).flat_map(|e| e.points().collect::<Vec<_>>()).filter(|p| *p != PointId::ORIGIN).collect() };
        let near = |all: bool| s.sk.points().iter().enumerate().filter(|(i, _)| all || !gone.iter().any(|g| g.index() == *i)).map(|(_, q)| (*q, (f.px(*q) - p).len())).filter(|e| e.1 < NEAR).min_by(|a, b| a.1.total_cmp(&b.1)).map(|e| e.0);
        let k = super::draw::fine(f.u);
        let calm = |v: f64| if v.abs() < 5.0 * f.u { 0.0 } else { super::draw::evenly(v, k) };
        let mut word = Said::default();
        match g {
            Grab::All { from, end, was } => {
                let d = f.mm(p) - from;
                self.go.by = match near(false).filter(|_| end) { Some(q) => { word = say!("On this point"); was + (q - from) } None => was + Vec2::new(calm(d.x), calm(d.y)) };
                if word.is_empty() { word = say!("{} right, {} up", fmt(self.go.by.x, 3), fmt(self.go.by.y, 3)); }
            }
            Grab::Knob { .. } => {
                let d = f.mm(p) - self.hub();
                if d.norm() < 4.0 * f.u { return; }
                let w = d.y.atan2(d.x).to_degrees();
                let q = (w / 15.0).round() * 15.0;
                self.go.turn = if (w - q).abs() < 2.5 { q } else { w.round() };
                if self.go.turn == -180.0 { self.go.turn = 180.0; }
                word = Said::measure(format!("{}°", fmt(self.go.turn, 2)));
            }
            Grab::Middle { was } => {
                let q = near(true).unwrap_or_else(|| { let q = f.mm(p); Point2::new(super::draw::evenly(q.x, k), super::draw::evenly(q.y, k)) });
                // what is moved already stays where it is
                let (w, d) = ((-was.turn).to_radians(), q - was.about - was.by);
                let (s, c) = if was.turn == 0.0 { (0.0, 1.0) } else { w.sin_cos() };
                let about = was.about + Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c) / was.size;
                (self.go.about, self.go.by, self.own) = (about, if was.is_nothing() { Vec2::ZERO } else { q - about }, true);
            }
        }
        self.renew(a);
        if let Some(s) = a.session_mut() && !matches!(self.seen, Some(Err(_))) { s.hot = None; s.say(word, Tone::Plain); }
    }
    pub fn up(&mut self, a: &mut App, f: &Flat, p: Pt, went: bool) {
        self.grab = None;
        let press = self.press.take();
        // a click on what was picked already lets go of it
        if !went && !self.pending() && let Some((q, false)) = press {
            let row = match (&q, a.session()) { (Thing::Ent(e), Some(s)) if a.habits.whole => run_of(&s.sk, *e).into_iter().map(Thing::Ent).collect(), _ => vec![q] };
            if let Some(s) = a.session_mut() { s.sel.retain(|q| !row.contains(q)); }
            self.renew(a);
        }
        self.moved(a, f, p);
    }
    fn home(&mut self, a: &mut App) { (self.go, self.own, self.press) = (Shift::default(), false, None); self.renew(a); if let Some(s) = a.session_mut() { s.word = None; } }
    /// Esc while it is pulled: it goes back to where it was taken. Else all of it goes back, and then the tool itself may go.
    pub fn escape(&mut self, a: &mut App) -> bool {
        match self.grab.take() {
            Some(Grab::All { was, .. }) => { self.go.by = was; self.renew(a); true }
            Some(Grab::Knob { was }) => { self.go.turn = was; self.renew(a); true }
            Some(Grab::Middle { was }) => { self.go = was; self.renew(a); true }
            None => { let on = self.pending(); if on { self.home(a); } on }
        }
    }
    /// The drawing underneath is another one now.
    pub fn kept(&mut self, a: &mut App) { self.grab = None; self.home(a); }
    /// Keeps it where it is shown. True if something came of it.
    pub fn keep(&mut self, a: &mut App) -> bool {
        if !self.pending() { return false; }
        let (seen, ids) = (self.seen.take(), a.session().map(meant).unwrap_or_default());
        self.letters.clear();
        let Some(Ok((sk, texts, dropped, changed))) = seen else {
            if let Some(Err(why)) = seen { a.tell(&why, None); }
            self.go = Shift::default();
            if let Some(s) = a.session_mut() { (s.ghost, s.word) = (None, None); }
            return false;
        };
        let Some(s) = a.session_mut() else { return false };
        let old = s.sk.entities().iter().map(|e| e.id).max();
        (s.word, s.texts) = (None, texts);
        // the copies are picked, so that they can be used at once
        if self.copy { s.sel = sk.entities().iter().filter(|e| Some(e.id) > old && !e.help).map(|e| Thing::Ent(e.id)).collect(); }
        a.commit(sk, true);
        let mut w = match (ids.len(), self.copy) { (1, true) => say!("It is copied."), (n, true) => say!("{n} things are copied."), (1, false) => say!("It is in the new place."), (n, false) => say!("{n} things are in the new place.") };
        if changed > 0 { w = w.then(say!("{n} size to the rest is another now.|{n} sizes to the rest are others now.", n = changed), " "); }
        if dropped > 0 { w = w.then(say!("{n} rule that no longer fit is gone.|{n} rules that no longer fit are gone.", n = dropped), " "); }
        a.tell(&w, App::undo_act());
        self.go = Shift::default();
        true
    }

    /// The place it turns about, and the knob.
    pub fn paint(&self, s: &Session, f: &Flat, t: T, o: &mut Inks) {
        if meant(s).is_empty() { return; }
        let (m, k) = (f.px(self.hub()), self.knob(f));
        o.line(vec![vec![m, k]], 1.4, t.blue.fade(0.6));
        o.eye(m, 5.0, t.stage, 2.0, t.blue);
        o.eye(k, 6.0, t.blue, 2.0, t.stage);
    }
}

impl App {
    /// Something about the move was changed beside it.
    fn moving_do(&mut self, f: impl FnOnce(&mut Moving)) { self.with_changer(|c, a| if let Job::Move(m) = &mut c.job { f(m); m.renew(a); }); }
    pub fn moving_info(&self, k: &str) -> Option<Info> {
        let g = self.session()?.moving()?.go;
        let i = |value, kind, min, max, name: Said| Some(Info { value, sign: "", kind, min, max, sum: None, drives: None, name: name.into() });
        match k {
            RIGHT => i(g.by.x, Kind::Length, -FAR, FAR, say!("To the right")),
            UP => i(g.by.y, Kind::Length, -FAR, FAR, say!("Up")),
            TURN => i(g.turn, Kind::Angle, -360.0, 360.0, say!("Turned by")),
            SIZE => i(g.size, Kind::Plain, 0.001, 1000.0, say!("Times as large")),
            _ => None,
        }
    }
    pub fn moving_set(&mut self, k: &str, v: f64) -> bool {
        match k { RIGHT => self.moving_do(|m| m.go.by.x = v), UP => self.moving_do(|m| m.go.by.y = v), TURN => self.moving_do(|m| m.go.turn = v), SIZE => self.moving_do(|m| if v > 0.0 { m.go.size = v; }), _ => return false }
        true
    }
    /// A digit goes into the first number.
    pub fn moving_type(&mut self, c: Option<char>) -> bool { let on = self.session().is_some_and(|s| s.moving().is_some() && !meant(s).is_empty()); if on { self.type_own(RIGHT, "right", c); } on }
}

pub fn takes(a: &App, t: T) -> El { seg(t, "takes", true, vec![(None, say!("The whole outline"), a.habits.whole, act(|a| { a.habits.whole = true; a.dirty = true; })), (None, say!("One line"), !a.habits.whole, act(|a| { a.habits.whole = false; a.dirty = true; }))]) }
pub fn card(v: &V<'_>, s: &Session, m: &Moving) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let n = meant(s).len();
    let mut e = vec![label(t, say!("One click takes")), takes(a, t)];
    if n == 0 { return e; }
    e.push(small_para(t, say!("{n} thing picked.|{n} things picked.")).margin(6.0, 0.0, 4.0, 0.0));
    let num = |name: Said, k: &'static str| kv(t, name, a.num(N::Own(k), "right", How::Plain));
    e.extend([num(say!("To the right"), RIGHT), num(say!("Up"), UP), num(say!("Turned by"), TURN), num(say!("Times as large"), SIZE)]);
    e.push(switch(t, say!("Leave a copy"), m.copy, act(|a| a.moving_do(|m| m.copy = !m.copy))));
    if let Some(Err(w)) = &m.seen { e.push(note(t, Mood::Bad, w, vec![]).margin(6.0, 0.0, 0.0, 0.0)); }
    e
}
pub fn foot(t: T, s: &Session) -> Option<El> {
    let m = s.moving()?;
    if meant(s).is_empty() { return None; }
    let ok = matches!(m.seen, Some(Ok(_)));
    Some(row().kid(off(btn(t, None, if m.copy { say!("Copy it") } else { say!("Move it") }, Look::Main, act(|a| a.tool_enter())).id("move keep").tip(say!("Keep it there"), "Enter", ""), !ok).grow(1.0)).kid(btn(t, None, say!("Cancel"), Look::Plain, act(|a| { a.tool_escape(); a.pencil(None); })).id("move leave").tip(say!("Leave it as it was"), "Esc", "")))
}

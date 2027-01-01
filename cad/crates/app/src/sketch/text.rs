//! Texts in the open sketch: put down with one click on an empty place, or on a line or a curve that they follow. After that everything
//! about a text is changed beside it while it is picked.
use ecad_say::{Said, say};
use super::alter::{Changer, Job};
use super::flat::{Flat, is_dot};
use super::hand::{Look4, hit};
use super::panel::small_para;
use super::rules::{cap, of};
use super::{Session, Thing, Tone, Tool};
use crate::app::App;
use crate::kit::*;
use crate::num::doc;
use crate::theme::*;
use crate::view::V;
use crate::work::Work;
use app_doc::app_sketch::{EntityId, Entity, Piece, Point2, PointId, Refusal, Region, Regions, Sketch};
use app_doc::steps::{Does, Key, Lettering, Num, Region as Mark, Stand, Step, Stroke};
use app_doc::sums::plain;
use app_doc::{Part, Values};
use app_engine::lettering::{self, Want, travelled};
use app_engine::letters::Letter;
use app_engine::shape::extent;
use app_ui::el::col;
use app_ui::geom::Pt;

/// The texts of a sketch with their numbers worked out, or why one does not work.
pub type Wants = Vec<(u32, Result<Want, Said>)>;
/// The same with the letters in their places.
pub type Written = Vec<(u32, Result<Vec<Letter>, Said>)>;

pub fn texts_of(s: &Step) -> &[Lettering] { if let Does::Sketch(k) = &s.does { &k.texts } else { &[] } }
pub fn wants(p: &Part, v: &Values, s: &Step) -> Wants { texts_of(s).iter().map(|t| (t.id, Want::new(p, v, t))).collect() }
pub fn written(sk: &Sketch, w: &Wants) -> Written { w.iter().map(|(id, w)| (*id, w.as_ref().map_err(Clone::clone).and_then(|w| lettering::set(sk, w)))).collect() }
pub fn regions(sk: &Sketch, w: &Written) -> Regions { lettering::regions(sk, w.iter().filter_map(|(id, l)| Some((*id, &l.as_ref().ok()?[..])))) }
/// Whether a closed shape is only made of letters.
pub fn of_letters(r: &Region) -> bool { r.outline.sides.iter().all(|s| lettering::is_letter(s.from.number())) }

/// The outlines of letters.
pub fn outlines(l: &[Letter], f: &Flat) -> Vec<Vec<Pt>> {
    let row = |r: &Vec<(u32, Piece)>| { let mut l: Vec<Pt> = r.iter().flat_map(|p| p.1.trace(0.0, 1.0)).map(|p| f.px(p)).collect(); l.extend(l.first().copied()); l };
    l.iter().flat_map(|l| &l.shapes).flat_map(|s| std::iter::once(&s.outer).chain(&s.holes)).map(row).collect()
}

impl Session {
    pub fn text(&self, id: u32) -> Option<&Lettering> { self.texts.iter().find(|t| t.id == id) }
    pub fn letters(&self, id: u32) -> Option<&[Letter]> { self.know.texts.iter().find(|t| t.0 == id)?.1.as_ref().ok().map(|l| &l[..]) }
    /// The only thing that is picked, if it is a text.
    pub fn text_picked(&self) -> Option<u32> { if let [Thing::Text(id)] = self.sel[..] { Some(id) } else { None } }
    /// The text at a place: letters are thin, so the box around each of them counts.
    pub fn text_at(&self, p: Point2, more: f64) -> Option<u32> {
        self.know.texts.iter().find(|(_, l)| l.as_ref().is_ok_and(|l| l.iter().any(|l| { let (a, b) = extent(&l.shapes); p.x > a.x - more && p.x < b.x + more && p.y > a.y - more && p.y < b.y + more }))).map(|t| t.0)
    }
    /// The closed shapes that its letters are.
    pub fn ink(&self, id: u32) -> &[usize] { self.know.regions.sets.iter().find(|s| s.0 == lettering::whole(id)).map_or(&[], |s| &s.1) }
    /// All of its letters, as a step remembers them.
    pub fn text_mark(&self, id: u32) -> Option<Mark> { self.ink(id).first().map(|i| app_engine::shape::mark(&self.know.regions, *i)) }
    /// What it stands on, in a few words.
    pub fn text_on(&self, t: &Lettering) -> Said {
        let on = EntityId::new(t.on);
        if is_dot(&self.sk, on) { say!("Stands on a point") } else if self.sk.drawn(on).is_some() { say!("Goes along the {}", of(&self.know.names, on)) } else { say!("What it stands on is gone") }
    }
    /// The texts of the document again, and all that follows from them. True if they are others now.
    pub fn reword(&mut self, w: Wants, c: super::many::Works) -> bool { let new = self.wants != w || self.works != c; if new { (self.wants, self.works) = (w, c); } new }
}

/// Its first line, short enough for a row.
pub fn short(words: &str) -> String { let l = words.lines().next().unwrap_or(""); let s: String = l.chars().take(28).collect(); if s.len() < words.trim_end().len() { format!("{s}…") } else { s } }

// ---- putting one down ----

/// What the pointer means for a new text.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot { /** A place, and the point that is there already. */ Free(Point2, Option<PointId>), /** Along a line, against its direction or not. */ Along(EntityId, bool) }
#[derive(Default)]
pub struct Write { spot: Option<Spot>, /** What a click would put down, and how it looks. */ next: Option<(Sketch, Lettering)>, pub ghost: Vec<Letter> }

/// Whether a text runs against a line, so that it can be read: to the right, else upwards. Round a closed line it stands on the
/// side of the pointer: outside with its head up at the top, inside at the bottom.
fn against(g: &Piece, at: Point2) -> bool {
    if g.start().dist(g.end()) < 1e-9 {
        let left = app_doc::app_sketch::area([g].into_iter()) > 0.0;
        let inside = app_doc::app_sketch::within([g].into_iter(), at);
        return left != inside;
    }
    let d = g.end() - g.start();
    if d.x.abs() > 1e-3 * d.norm() { d.x < 0.0 } else { d.y < 0.0 }
}

impl Write {
    fn spot(s: &Session, f: &Flat, p: Pt) -> Spot {
        let at = f.mm(p);
        match hit(s, f, p, Look4 { lines: false, axes: Some(false) }) {
            Some(Thing::Point(q)) => Spot::Free(s.sk.point(q).unwrap_or(at), Some(q)),
            Some(Thing::Ent(e)) if let Some(g) = s.sk.piece(e) => Spot::Along(e, against(&g, at)),
            _ => { let k = super::draw::fine(f.u); Spot::Free(Point2::new(super::draw::evenly(at.x, k), super::draw::evenly(at.y, k)), None) }
        }
    }
    pub fn moved(&mut self, a: &mut App, p: Pt) {
        let Some(f) = a.flat() else { return };
        let Some(s) = a.session() else { return };
        let spot = Self::spot(s, &f, p);
        if self.spot == Some(spot) { return; }
        self.spot = Some(spot);
        // like the last one of this sketch, or large enough to be seen well
        let like = s.texts.last();
        let tall = like.map_or_else(|| super::alter::nice(36.0 * f.u).into(), |t| t.tall.clone());
        let id = (1..1024).find(|n| s.texts.iter().all(|t| t.id != *n));
        let mut t = Lettering { id: id.unwrap_or(0), words: ecad_say::code("Text").into(), tall, stroke: like.map_or(Stroke::Normal, |t| t.stroke.clone()), ..Default::default() };
        let mut sk = s.sk.clone();
        let made = match spot {
            Spot::Free(at, own) => match own { Some(p) => sk.entities().iter().find(|e| e.what == Entity::Dot { p }).map(|e| e.id).map_or_else(|| sk.dot(p), Ok), None => sk.dot(at) }.map(|e| t.on = e.number()).map_err(|e| e.why),
            Spot::Along(e, back) => { (t.on, t.back, t.stand) = (e.number(), back, Stand::Middle); Ok(()) }
        };
        let hot = match spot { Spot::Along(e, _) => Some(Thing::Ent(e)), Spot::Free(_, Some(p)) => Some(Thing::Point(p)), _ => None };
        let Some(w) = a.work() else { return };
        // on a small circle it gets smaller until it fits
        let mut res = made.map_err(Said::from).and_then(|()| Want::new(&w.part, &w.vals, &t).map_err(Said::from)).and_then(|w| lettering::set(&sk, &w).map_err(Said::from));
        for _ in 0..8 { if res.is_ok() { break; } let v = super::alter::nice(w.vals.num(&t.tall).unwrap_or(10.0) * 0.6); if v < 0.05 { break; } t.tall = v.into(); res = Want::new(&w.part, &w.vals, &t).map_err(Said::from).and_then(|w| lettering::set(&sk, &w).map_err(Said::from)); }
        (self.next, self.ghost) = match res { Ok(l) => (id.map(|_| (sk, t)), l), Err(_) => (None, vec![]) };
        if let Some(s) = a.session_mut() { s.hot = hot; }
        a.dirty = true;
    }
    /// Puts it down. True if that is done.
    pub fn up(&mut self, a: &mut App, p: Pt) -> bool {
        self.spot = None;
        self.moved(a, p);
        let Some((sk, t)) = self.next.take() else { a.tell(say!("There is no room for a text here"), None); return false };
        self.ghost.clear();
        let id = t.id;
        let Some(s) = a.session_mut() else { return false };
        s.hot = None;
        s.texts.push(t);
        a.commit(sk, true);
        a.pick_thing(Some(Thing::Text(id)), false, None);
        a.write_words();
        true
    }
    pub fn away(&mut self) { (self.spot, self.next) = (None, None); self.ghost.clear(); }
}
impl Session {
    /// The text at the pointer that is not there yet.
    pub fn text_ghost(&self) -> &[Letter] { if let Some(Tool::Alter(Changer { job: Job::Write(w), .. })) = &self.tool { &w.ghost } else { self.moving().map_or(&[], |m| m.letters()) } }
}

// ---- pulling one along its line ----

/// A text that is pulled along its line and away from it.
pub struct Slide { id: u32, from: Point2, was: Lettering, shift: f64, lift: f64 }

impl App {
    /// What pulling at a text does: one on a point goes with its point.
    pub fn grip_text(&self, id: u32, from: Point2) -> Result<Thing, Option<Slide>> {
        let (Some(w), Some(s)) = (self.work(), self.session()) else { return Err(None) };
        let Some(t) = s.text(id) else { return Err(None) };
        if let Some(Entity::Dot { p }) = s.sk.entity(EntityId::new(t.on)) { return Ok(Thing::Point(p)); }
        let v = |n: &Num| w.vals.num(n).ok();
        let (Some(shift), Some(lift)) = (v(&t.shift), v(&t.lift)) else { return Err(None) };
        Err(Some(Slide { id, from, was: t.clone(), shift, lift }))
    }
    pub fn slide_text(&mut self, l: &Slide, f: &Flat, p: Pt) {
        let Some(g) = self.session().and_then(|s| s.sk.piece(EntityId::new(l.was.on))) else { return };
        let (len, way, side) = (g.length(), if l.was.back { -1.0 } else { 1.0 }, |q: Point2| g.left_of(q));
        let at = f.mm(p);
        let mut by = travelled(&g, g.nearest(at), len) - travelled(&g, g.nearest(l.from), len);
        // round a closed line the short way
        if g.start().dist(g.end()) < 1e-9 { by -= (by / len).round() * len; }
        let step = super::draw::fine(f.u);
        // near the place where it would stand by itself it stays there
        let calm = |v: f64| if v.abs() < 4.0 * f.u { 0.0 } else { super::draw::evenly(v, step) };
        let (shift, lift) = (calm(l.shift + by * way), calm(l.lift + (side(at) - side(l.from)) * way));
        let set = |to: &mut Num, v: f64| if plain(&to.0) { *to = v.into(); };
        self.change_text(l.id, true, |t| { set(&mut t.shift, shift); set(&mut t.lift, lift); });
        if let Some(s) = self.session_mut() { s.say(match (shift, lift) { (a, b) if a == 0.0 && b == 0.0 => say!("In its place"), (a, 0.0) => say!("{} along", fmt(a, 2)), (0.0, b) => say!("{} above", fmt(b, 2)), (a, b) => say!("{} along, {} above", fmt(a, 2), fmt(b, 2)) }, Tone::Plain); }
    }

    // ---- changing one ----

    /// Changes a text. While something still moves, or words are typed, all of it stays one step for undo.
    pub fn change_text(&mut self, id: u32, live: bool, f: impl FnOnce(&mut Lettering)) {
        self.change_beside(live, |k| { f(k.texts.iter_mut().find(|t| t.id == id).ok_or(say!("This text is not there any more"))?); Ok(()) });
    }
    /// Changes something in the sketch that is not drawn itself: its texts and its patterns.
    pub fn change_beside(&mut self, live: bool, f: impl FnOnce(&mut app_doc::steps::Sketch) -> Result<(), Said>) {
        let Some(step) = self.session().map(|s| s.step) else { return };
        let r = self.change(live, |p| { let Some(Does::Sketch(k)) = p.step_mut(step).map(|q| &mut q.does) else { return Err(say!("This sketch is not there any more")) }; f(k) });
        if !live { self.settle(); }
        if let Err(e) = r { self.tell(&e, None); return; }
        let Some(w) = self.work_mut() else { return };
        let Some(of) = w.part.step(step).cloned() else { return };
        let (all, more) = (wants(&w.part, &w.vals, &of), super::many::works(&w.vals, &of));
        let Some(s) = &mut w.sketch else { return };
        s.undone = 0;
        s.reread(of);
        if s.reword(all, more) { let whole = !s.holding(); s.learn(whole); }
        self.dirty = true;
    }
    /// The words of the picked text, or of the one that the tool for letters writes.
    pub fn words_do(&mut self, f: impl FnOnce(&mut String)) {
        match self.session().map(Session::text_picked) { Some(Some(id)) => self.change_text(id, true, |t| f(&mut t.words)), Some(None) => {} None => self.write(|l| f(&mut l.words)) }
    }
    /// The keyboard goes into the words of the picked text.
    pub fn write_words(&mut self) { self.focus = Some(crate::words::line_key(0)); self.dirty = true; }
    /// All words are typed: one step for undo.
    pub fn words_done(&mut self) { if self.session().is_some() && self.work().is_some_and(|w| w.past.is_open()) { self.settle(); } }
    /// The letters become ordinary lines of the sketch, which can be changed one by one.
    pub fn text_to_lines(&mut self, id: u32) {
        let Some(s) = self.session() else { return };
        let (Some(l), Some(t)) = (s.letters(id), s.text(id)) else { return };
        let mut sk = s.sk.clone();
        let on = EntityId::new(t.on);
        let made = l.iter().flat_map(|l| &l.shapes).flat_map(|q| std::iter::once(&q.outer).chain(&q.holes)).try_for_each(|row| draw_row(&mut sk, row));
        if let Err(e) = made { self.tell(&e.why, None); return; }
        if lonely(s, id) { sk.remove(&[on], &[]); }
        if let Some(s) = self.session_mut() { s.texts.retain(|t| t.id != id); s.sel.clear(); s.hot = None; }
        self.commit(sk, true);
        self.tell(say!("The letters are lines now"), Self::undo_act());
    }
}
/// A closed row of pieces as lines that hang together.
fn draw_row(sk: &mut Sketch, row: &[(u32, Piece)]) -> Result<(), Refusal> {
    if let [(_, Piece::Arc { c, r, full: true, .. })] = row { return sk.circle(*c, *r).map(|_| ()); }
    let first = sk.add_point(row[0].1.start())?;
    let mut p = first;
    for (i, (_, g)) in row.iter().enumerate() {
        let q = if i + 1 == row.len() { first } else { sk.add_point(g.end())? };
        match g { Piece::Line { .. } => sk.line(p, q)?, Piece::Arc { c, left, .. } => if *left { sk.arc(*c, p, q)? } else { sk.arc(*c, q, p)? }, Piece::Free(_) => return Err(Refusal { why: say!("These letters cannot become lines").into(), ..Default::default() }) };
        p = q;
    }
    Ok(())
}
/// Whether a text stands on a point that is there for nothing else.
pub fn lonely(s: &Session, id: u32) -> bool {
    let Some(on) = s.text(id).map(|t| EntityId::new(t.on)) else { return false };
    let Some(Entity::Dot { p }) = s.sk.entity(on) else { return false };
    s.texts.iter().all(|t| t.id == id || t.on != on.number()) && !s.is_tied(on) && s.sk.entities().iter().all(|e| e.id == on || e.what.points().all(|q| q != p)) && s.sk.constraints().iter().all(|c| c.kind.points().all(|q| q != p))
}

// ---- beside it ----

/// The rows of the texts, for the panel when nothing is picked.
pub fn list(v: &V<'_>, s: &Session) -> Option<El> {
    let t = v.t;
    if s.texts.is_empty() { return None; }
    let rows = s.texts.iter().map(|q| {
        let (id, k) = (q.id, Thing::Text(q.id));
        let bad = s.know.texts.iter().any(|t| t.0 == id && t.1.is_err());
        super::panel::text_row(t, s, k, "text3d", short(&q.words), bad)
    });
    Some(section(t, false).kid(head(t, if s.texts.len() == 1 { say!("Text") } else { say!("Texts") })).kids(rows.collect::<Vec<_>>()))
}

pub fn card(v: &V<'_>, w: &Work, s: &Session, id: u32) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let Some(q) = s.text(id) else { return vec![] };
    let set = |f: fn(&mut Lettering)| act(move |a: &mut App| a.change_text(id, false, f));
    let n = |k: &'static str| a.num(doc(s.step, Key(k, id)), "right", crate::num::How::Plain);
    let mut out = vec![crate::view::right::title(t, Some("text3d"), say!("Text"), Some(para(s.text_on(q).sentence(), body(), t.ink2)))];
    let mut e = crate::view::tool::word_lines(v, w, &q.words);
    if let Some(Err(why)) = s.know.texts.iter().find(|t| t.0 == id).map(|t| &t.1) && !q.words.contains('{') { e = e.kid(note(t, Mood::Bad, cap(why.clone()), vec![]).margin(8.0, 0.0, 0.0, 0.0)); }
    out.push(e.kid(kv(t, say!("Letter height"), n("tall")).margin(8.0, 0.0, 0.0, 0.0)));
    let line = !is_dot(&s.sk, EntityId::new(q.on));
    let b = |name: Said, on: bool, f: fn(&mut Lettering)| (None, name, on, set(f));
    let mut e = section(t, false).kid(label(t, say!("Strokes"))).kid(seg(t, "stroke", true, vec![b(say!("Thin"), q.stroke == Stroke::Thin, |t| t.stroke = Stroke::Thin), b(say!("Normal"), q.stroke == Stroke::Normal, |t| t.stroke = Stroke::Normal), b(say!("Bold"), q.stroke == Stroke::Bold, |t| t.stroke = Stroke::Bold)]))
        .kid(label(t, if line { say!("Place on the line") } else { say!("Alignment") })).kid(seg(t, "stand", true, vec![b(say!("Left"), q.stand == Stand::Left, |t| t.stand = Stand::Left), b(say!("Middle"), q.stand == Stand::Middle, |t| t.stand = Stand::Middle), b(say!("Right"), q.stand == Stand::Right, |t| t.stand = Stand::Right)]));
    let named = |k: &'static str| w.part.step(s.step).map_or(Said::default(), |s| s.about(Key(k, id)).0);
    let mut l: Vec<El> = if line { vec!["lift", "shift"] } else { vec!["turn"] }.into_iter().chain(["space"]).map(|k| kv(t, named(k), n(k))).collect();
    let first = l.remove(0).margin(8.0, 0.0, 0.0, 0.0);
    e = e.kid(first).kids(l);
    if line { e = e.kid(switch(t, say!("On the other side"), q.back, set(|t| t.back = !t.back))); }
    out.push(e.kid(switch(t, say!("Mirrored"), q.mirrored, set(|t| t.mirrored = !t.mirrored))));
    let mut l = col().pads(6.0, 7.0, 10.0, 7.0).line_top(t.line2);
    if s.letters(id).is_some() { l = l.kid(action(t, "line", say!("Turn into lines"), "", act(move |a| a.text_to_lines(id)))); }
    out.push(l.kid(action(t, "trash", say!("Delete"), "Del", act(|a| a.wipe(None)))));
    if q.mirrored { out.push(section(t, false).kid(small_para(t, say!("Mirrored letters are for stamps and moulds.")))); }
    out
}

//! What the pointer does on a drawing while no drawing tool has it: pointing, picking, and pulling. Loose things go
//! along with the hand. Held ones change the size that holds them.
use ecad_say::{Said, say};
use super::flat::{Flat, ahead, curve, is_dot};
use super::rules::{self, Fight, Rule, Tried};
use super::sizes::{self, is_angle, is_size, words};
use super::many::Spread;
use super::text::Slide;
use super::{Session, Slip, Thing, Tone};
use crate::app::App;
use crate::kit::{act, entry};
use crate::num::{Info, N, doc};
use app_doc::app_sketch::{Added, Ask, ConId, ConKind, Constraint, Drag as Pull, Draw, Entity, EntityId, Names, Pen, Point2, PointId, Refusal, Sketch, Snap};
use app_doc::steps::{Key, Kind, Put};
use app_doc::sums::{plain, round4};
use app_doc::{At, Part};
use app_ui::el::{Drag, Mods, Side, To};
use app_ui::geom::{Pt, pt};
use kern_math::Vec2;

/// What the hand holds.
#[derive(Default)]
pub enum Hand {
    #[default]
    Free,
    /// Pressed, but not moved yet.
    Press { at: Point2, what: Option<Thing>, add: bool },
    /// A tool has it.
    Tool,
    /// A frame that picks several things. To the right it takes what is all inside, to the left everything it touches.
    Window { a: Pt, b: Pt, old: Vec<Thing> },
    /// The line of a size, moved aside.
    SizeLine(ConId),
    Carry(Box<Carry>),
    Lever(Box<Lever>),
    /// A text that is pulled along its line.
    Slide(Box<Slide>),
    /// A copy that is pulled along its row.
    Spread(Box<Spread>),
    /// Nothing comes of this one.
    Idle,
}
/// Something loose that goes along.
pub struct Carry { what: Thing, /** Where a point was when the hand took it. */ p0: Option<Point2>, from: Point2, base: Sketch, pull: Pull, skip: (Vec<PointId>, Vec<EntityId>), join: Option<Snap>, /** A later step uses the drawing, so the part follows. */ live: bool }
/// Something held. Pulling at it changes the size that moves it most directly.
pub struct Lever { from: Point2, n: Vec2, by: Option<(ConId, f64, f64)>, name: Said, told: bool }

/// What to look for under the pointer.
#[derive(Clone, Copy, Default)]
pub struct Look4 { /** Only lines, no points, sizes or shapes. */ pub lines: bool, /** The axes too. None: only if something is picked that could go with them. */ pub axes: Option<bool> }

/// The thing under the pointer: points first, then lines, then the lines of sizes, the axes, and closed shapes last.
pub fn hit(s: &Session, f: &Flat, p: Pt, o: Look4) -> Option<Thing> {
    const TOL: f32 = 8.0;
    let sk = &s.sk;
    let far = |q: Point2| (f.px(q) - p).len();
    if !o.lines {
        // of an arc only the ends, unless it is meant or loose: its centre is often far away from it
        let mut shown = vec![PointId::ORIGIN];
        for e in sk.entities() {
            let meant = s.hot == Some(Thing::Ent(e.id)) || s.is_picked(&Thing::Ent(e.id)) || s.know.state.loose.contains(&e.id);
            match &e.what {
                Entity::Arc { a, b, .. } if !meant => shown.extend([*a, *b]),
                // points that only pull a curve are not on it, and those of one that follows something are nobody's to move
                Entity::Spline(q) if (!meant || s.ties.iter().any(|t| t.0 == e.id.number())) && !q.is_through() => shown.extend(e.what.ends().into_iter().flatten()),
                // a copy shows its ends, and what pulls it only if its original is gone
                Entity::Beside(q) if !meant || q.of.is_some() => shown.extend(e.what.ends().into_iter().flatten()),
                w => shown.extend(w.points()),
            }
        }
        let best = shown.into_iter().filter_map(|q| Some((q, far(sk.point(q)?) + if q == PointId::ORIGIN && !s.empty() { 2.0 } else { 0.0 }))).filter(|q| q.1 < TOL).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((q, _)) = best { return Some(Thing::Point(q)); }
    }
    let at = f.mm(p);
    let line = sk.entities().iter().filter_map(|e| { let g = sk.piece(e.id)?; Some((e.id, g.distance(at) / f.u + if e.help { 0.6 } else { 0.0 })) }).filter(|q| q.1 < TOL as f64 - 1.0).min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((id, _)) = line { return Some(Thing::Ent(id)); }
    if !o.lines && let Some(i) = s.items.iter().filter(|i| i.id.is_some() && i.gap(p) < 5.0).min_by(|a, b| a.gap(p).total_cmp(&b.gap(p))) { return i.id.map(Thing::Con); }
    if !o.lines && let Some(id) = s.text_at(at, 3.0 * f.u) { return Some(Thing::Text(id)); }
    if !o.lines && let Some((id, _)) = s.copy_at(f, p) { return Some(Thing::Repeat(id)); }
    if o.axes.unwrap_or_else(|| s.sel.iter().any(|q| !q.solid())) {
        if at.y.abs() / f.u < 6.0 { return Some(Thing::Ent(EntityId::X)); }
        if at.x.abs() / f.u < 6.0 { return Some(Thing::Ent(EntityId::Y)); }
    }
    if o.lines { return None; }
    s.know.regions.at(at).map(|i| Thing::Shape(s.know.keys[i].clone()))
}

/// A place that stands for a thing, for what is written beside it.
pub fn centre(s: &Session, q: &Thing) -> Option<Point2> {
    let sk = &s.sk;
    match q {
        Thing::Point(p) => sk.point(*p),
        Thing::Ent(e) if e.axis().is_some() => Some(Point2::ZERO),
        Thing::Ent(e) => match sk.piece(*e) {
            Some(g) if g.is_full() && g.is_free() => Some(g.at(0.875).0),
            Some(g) if g.is_full() => { let c = sk.point(sk.entity(*e)?.centre()?)?; Some(c + Vec2::new(0.707, -0.707) * sk.radius(*e)?) }
            Some(g) => Some(g.at(0.5).0),
            None => sk.entity(*e)?.points().next().and_then(|p| sk.point(p)),
        },
        Thing::Con(id) => {
            let c = s.con(*id)?;
            if !is_size(c) && let Some(a) = rules::anchors(sk, c, &|_| 1.0).first() { return Some(a.at); }
            c.kind.entities().next().and_then(|e| centre(s, &Thing::Ent(e))).or_else(|| c.kind.points().next().and_then(|p| sk.point(p)))
        }
        Thing::Cons(_) => None,
        Thing::Text(id) => { let l = s.letters(*id)?; let n = l.len(); l.get(n / 2).map(|l| l.mid) }
        Thing::Repeat(id) => { let r = s.repeat(*id)?; r.of.iter().rev().find_map(|n| centre(s, &Thing::Ent(EntityId::new(*n)))) }
        Thing::Shape(m) => Some(s.know.regions.list.get(s.know.shape(m)?)?.point_inside()),
    }
}

/// The first of a few round steps that is not finer than the hand can place it. `px` is how much the pointer moves for one unit.
pub fn step_for(px: f64, least: f64) -> f64 { [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0].into_iter().find(|s| s * px.abs() >= least).unwrap_or(10.0) }

/// A line that ends up the other way round is no answer to a changed number, even if every rule still holds.
fn turned(was: &Sketch, now: &Sketch, n: &Names, c: &Constraint) -> Option<Refusal> {
    let e = was.entities().iter().find(|e| {
        let (Entity::Line { a, b }, Some(Entity::Line { a: x, b: y })) = (&e.what, now.entity(e.id)) else { return false };
        let (Some(a), Some(b), Some(x), Some(y)) = (was.point(*a), was.point(*b), now.point(x), now.point(y)) else { return false };
        a.dist(b) > 1e-6 && ahead(a, b).dot(ahead(x, y)) < -0.2
    })?;
    let name = rules::of(n, e.id);
    Some(Refusal { why: if matches!(c.kind, ConKind::Rad(_)) { say!("There is no room for it, the {name} is too short.") } else { say!("The {name} would turn around.") }.into(), ..Default::default() })
}

/// What a changed number makes of the drawing, and of the parameters behind it.
pub struct Change { pub sk: Sketch, pub part: Option<Part> }

impl Session {
    pub fn why_follows(&self, id: ConId) -> Said {
        let Some(c) = self.con(id) else { return say!("the others") };
        let mut t = self.sk.clone();
        t.remove(&[], &[id]);
        let by = match t.add(c.kind) { Ok(Added::Follows { by, .. }) => by, Err(r) => r.clash, _ => vec![] };
        let l = rules::and_all(by.iter().filter_map(|b| self.con(*b)).filter(|q| is_size(q)).take(2).map(|q| rules::low_name(&self.sk, &self.know.names, q)));
        if l.is_empty() { say!("the others") } else { l }
    }
    /// Everything a thing speaks about, so that all of it can light up.
    pub fn reach(&self, l: &[Thing]) -> Reach {
        let mut r = Reach::default();
        let con = |r: &mut Reach, id: &ConId| if let Some(c) = self.con(*id) { r.ents.extend(c.kind.entities()); r.points.extend(c.kind.points()); };
        for q in l { match q { Thing::Ent(e) => r.ents.push(*e), Thing::Point(p) => r.points.push(*p), Thing::Con(c) => con(&mut r, c), Thing::Cons(l) => l.iter().for_each(|c| con(&mut r, c)), Thing::Shape(m) => r.shapes.extend(self.know.shape(m)), Thing::Text(id) => r.shapes.extend(self.ink(*id)), Thing::Repeat(id) => { r.shapes.extend(self.repeated(*id)); if let Some(q) = self.repeat(*id) { r.ents.extend(q.of.iter().map(|n| EntityId::new(*n))); } } } }
        r
    }
}
#[derive(Default, Clone)]
pub struct Reach { pub ents: Vec<EntityId>, pub points: Vec<PointId>, pub shapes: Vec<usize> }
impl Reach {
    pub fn ent(&self, e: EntityId) -> bool { self.ents.contains(&e) }
    pub fn point(&self, p: PointId) -> bool { self.points.contains(&p) }
}

impl App {
    // ---- pointing and picking ----
    pub fn point_at(&mut self, q: Option<Thing>) { if let Some(s) = self.session_mut() && s.hot != q { s.hot = q; self.dirty = true; } }
    pub fn pick_thing(&mut self, q: Option<Thing>, add: bool, at: Option<Point2>) {
        self.dirty = true;
        self.typing = None;
        let Some(s) = self.session_mut() else { return };
        (s.fight, s.slip, s.ghost, s.at) = (None, None, None, at);
        let Some(q) = q else { if !add { s.sel.clear(); } return };
        // shapes are added one after the other without a key held down
        if add || q.solid() && s.sel.iter().any(|x| x.shape().is_some()) && s.solids() {
            if let Some(i) = s.sel.iter().position(|x| *x == q) { s.sel.remove(i); }
            else { let shape = q.solid(); s.sel.retain(|x| x.solid() == shape && x.con().is_none()); s.sel.push(q); }
        } else { s.sel = vec![q]; }
    }

    /// The pointer moves over the drawing. True if it belongs to the drawing.
    pub fn sketch_hover(&mut self, p: Pt, m: Mods) -> bool {
        if self.session().is_none() { return false; }
        if let Some(s) = self.session_mut() { s.mouse = Some(p); }
        if self.tool_move(p, m) { self.dirty = true; return true; }
        let Some(f) = self.flat() else { return true };
        let Some(s) = self.session_mut() else { return true };
        let q = hit(s, &f, p, Look4::default());
        let word = s.word.take().is_some();
        if s.hot != q || word { s.hot = q; self.dirty = true; } else { self.still = true; }
        true
    }
    pub fn sketch_leave_stage(&mut self) {
        self.tool_away();
        let Some(s) = self.session_mut() else { return };
        (s.mouse, s.word) = (None, None);
        if !s.holding() { s.hot = None; }
        self.dirty = true;
    }
    pub fn sketch_down(&mut self, d: &Drag) -> bool {
        if self.session().is_none() || d.button != 0 { return false; }
        self.dirty = true;
        let Some(f) = self.flat() else { return true };
        let Some(s) = self.session_mut() else { return true };
        s.mouse = Some(d.at);
        s.slip = None;
        s.ways.stop();
        if s.tool.is_some() { s.hand = Hand::Tool; self.pen_down(d.at, d.mods, d.double); return true; }
        let what = hit(s, &f, d.at, Look4::default());
        s.hand = Hand::Press { at: f.mm(d.at), what, add: d.mods.shift || d.mods.ctrl };
        true
    }
    pub fn sketch_drag(&mut self, d: &Drag) {
        self.dirty = true;
        let Some(f) = self.flat() else { return };
        let Some(s) = self.session_mut() else { return };
        s.mouse = Some(d.at);
        if matches!(s.hand, Hand::Tool) { self.tool_drag_to(d.at, d.mods); return; }
        if matches!(s.hand, Hand::Press { .. }) && let Hand::Press { at, what, add } = std::mem::take(&mut s.hand) {
            s.ghost = None;
            let old = if add { s.sel.iter().filter(|q| q.ent().is_some()).cloned().collect() } else { vec![] };
            let hand = match what { Some(q) if q.shape().is_none() => self.grip(q, at, f.mm(d.at)), _ => Hand::Window { a: d.from, b: d.at, old } };
            if let Some(s) = self.session_mut() { s.hand = hand; }
        }
        self.pull_on(&f, d.at, d.mods);
    }
    pub fn sketch_up(&mut self, d: &Drag) {
        self.dirty = true;
        let Some(s) = self.session_mut() else { return };
        s.mouse = Some(d.at);
        match std::mem::take(&mut s.hand) {
            Hand::Free | Hand::Idle => {}
            Hand::Tool => self.pen_up(d.at, d.mods, d.moved),
            Hand::Press { at, what, add } => {
                if d.double && self.open_number(what.as_ref(), at) { return; }
                // a click on nothing closes a refusal and leaves the rest as it was
                if what.is_none() && let Some(s) = self.session_mut() && s.fight.take().is_some() { return; }
                self.pick_thing(what, add, Some(at));
            }
            Hand::Window { .. } => { if let Some(s) = self.session_mut() { s.at = None; } }
            Hand::SizeLine(id) => { let put = self.session().map(|s| s.put_of(id)); if let Some(p) = put { self.put_size(p, true); } }
            Hand::Carry(c) => self.let_go(*c),
            Hand::Lever(l) => self.lever_done(*l),
            Hand::Slide(_) | Hand::Spread(_) => { if let Some(s) = self.session_mut() { s.word = None; } self.settle(); if let Some(s) = self.session_mut() { s.learn(true); } }
        }
    }
    /// The hand is taken away in the middle of it, for example by Escape or because the window lost the pointer.
    pub fn sketch_stop(&mut self) {
        let Some(s) = self.session_mut() else { return };
        match std::mem::take(&mut s.hand) {
            Hand::Window { old, .. } => s.sel = old,
            Hand::Tool => self.tool_stop(),
            Hand::Carry(_) | Hand::Lever(_) | Hand::SizeLine(_) | Hand::Slide(_) | Hand::Spread(_) => { let w = self.work_mut(); if let Some(w) = w && let Some(old) = w.past.cancel() { w.part = old.part; w.changed(); self.ask(false); } if let Some(s) = self.session_mut() { s.word = None; let sk = s.base().clone(); s.show(sk); } }
            _ => {}
        }
        self.dirty = true;
    }
    /// Right button: picks what is there, or ends what is being drawn. True if no ring should open.
    pub fn sketch_right(&mut self, p: Pt) -> bool {
        if self.session().is_none() { return false; }
        if self.tool_right() { return true; }
        let Some(f) = self.flat() else { return true };
        let Some(s) = self.session() else { return false };
        let q = hit(s, &f, p, Look4::default()).filter(|q| q.shape().is_none());
        if let Some(q) = q && !s.is_picked(&q) { self.pick_thing(Some(q), false, Some(f.mm(p))); }
        false
    }
    /// A double click opens the number of a size, or the one a line or a circle has.
    fn open_number(&mut self, q: Option<&Thing>, at: Point2) -> bool {
        let Some(s) = self.session() else { return false };
        match q {
            Some(Thing::Con(id)) if s.con(*id).is_some_and(is_size) => { self.type_size(*id, None); true }
            Some(Thing::Ent(e)) if e.axis().is_none() && !is_dot(&s.sk, *e) => {
                let (e, own) = (*e, rules::size_of(&s.sk, *e).map(|c| c.id));
                if s.sk.entity(e).is_some_and(|e| e.is_curve()) { self.pick_thing(Some(Thing::Ent(e)), false, Some(at)); self.type_curve(None); return true; }
                if let Some(id) = own { self.type_size(id, None); } else { self.pick_thing(Some(Thing::Ent(e)), false, None); self.type_own(ecad_say::code("sk loose"), "bar", None); }
                true
            }
            Some(Thing::Text(id)) => { self.pick_thing(Some(Thing::Text(*id)), false, Some(at)); self.write_words(); true }
            Some(Thing::Repeat(id)) => { let id = *id; let c = self.flat().and_then(|f| s.copy_at(&f, f.px(at))); if let Some((i, at)) = c && i == id { self.flip_copy(id, at); } true }
            _ => false,
        }
    }

    // ---- pulling ----
    /// What pulling at a thing does.
    fn grip(&self, q: Thing, from: Point2, to: Point2) -> Hand {
        if let Thing::Text(id) = q { return match self.grip_text(id, from) { Ok(p) => self.grip(p, from, to), Err(l) => l.map_or(Hand::Idle, |l| Hand::Slide(Box::new(l))) }; }
        if let Thing::Repeat(id) = q { return self.grip_copy(id, from).map_or(Hand::Idle, |l| Hand::Spread(Box::new(l))); }
        let Some(s) = self.session() else { return Hand::Idle };
        let st = &s.know.state;
        let loose = match &q { Thing::Con(id) => return if s.con(*id).is_some_and(is_size) { Hand::SizeLine(*id) } else { Hand::Idle }, Thing::Point(p) => st.loose_points.contains(p), Thing::Ent(e) => st.loose.contains(e), _ => return Hand::Idle };
        if !loose { return Hand::Lever(Box::new(self.lever(&q, from, to))); }
        let (pull, p0, skip) = match &q {
            Thing::Point(p) => (Pull::point(*p), s.sk.point(*p), (vec![*p], s.sk.entities().iter().filter(|e| e.what.points().any(|x| x == *p)).map(|e| e.id).collect())),
            Thing::Ent(e) => (Pull::entity(*e, from), None, (vec![], vec![])),
            _ => return Hand::Idle,
        };
        let live = self.work().is_some_and(|w| !w.part.users(s.step).is_empty());
        Hand::Carry(Box::new(Carry { what: q, p0, from, base: s.sk.clone(), pull, skip, join: None, live }))
    }
    fn pull_on(&mut self, f: &Flat, p: Pt, m: Mods) {
        let at = f.mm(p);
        let Some(s) = self.session_mut() else { return };
        match std::mem::take(&mut s.hand) {
            Hand::Window { a, old, .. } => {
                s.sel = old.clone();
                for e in in_window(&s.sk, f, a, p) { let q = Thing::Ent(e); if !s.sel.contains(&q) { s.sel.push(q); } }
                s.hand = Hand::Window { a, b: p, old };
            }
            Hand::SizeLine(id) => {
                let put = s.con(id).and_then(|c| sizes::placed(c, &s.sk, &s.put_of(id), at, f));
                s.hand = Hand::SizeLine(id);
                if let Some(p) = put { self.put_size(Put { size: id.number(), ..p }, false); }
            }
            Hand::Carry(mut c) => {
                let mut to = at;
                c.join = None;
                s.word = None;
                s.sel.clear();
                s.hot = Some(c.what.clone());
                if let Some(p0) = c.p0 {
                    to = p0 + (at - c.from);
                    // it can be joined to something on the way
                    let pen = Pen { draw: Draw::Line, from: None, chain: None, skip_points: &c.skip.0, skip_ents: &c.skip.1 };
                    let near = if m.alt { None } else { c.base.snap(to, 8.0 * f.u, &pen) };
                    if let Some(q) = near.filter(|q| q.join.is_some() || q.cons.iter().any(|k| matches!(k, ConKind::On(..)))) { to = q.p; s.say(q.say.clone(), Tone::Plain); c.join = Some(q); }
                }
                let mut sk = s.sk.clone();
                c.pull.step(&mut sk, to);
                let live = c.live;
                s.hand = Hand::Carry(c);
                if live { self.commit(sk, false); } else { s.sk = sk; s.learn(false); }
            }
            Hand::Slide(l) => { self.slide_text(&l, f, p); if let Some(s) = self.session_mut() { s.hand = Hand::Slide(l); } }
            Hand::Spread(l) => { self.spread(&l, f, p); if let Some(s) = self.session_mut() { s.hand = Hand::Spread(l); } }
            Hand::Lever(mut l) => {
                if let Some((id, gain, v0)) = l.by {
                    let goal = v0 + (at - l.from).dot(l.n) / gain;
                    let st = step_for(gain / f.u, 4.0);
                    let v = round4(((goal / st).round() * st).max(0.0));
                    let now = s.con(id).map_or(v, |c| c.value);
                    s.hand = Hand::Lever(l);
                    if (v - now).abs() > 1e-9 && self.sk_set(id, v, false).is_ok() && let Some(s) = self.session_mut() && let Hand::Lever(l) = &mut s.hand { l.told = true; }
                    if let Some(s) = self.session_mut() && let Hand::Lever(l) = &s.hand && let Some(c) = s.con(id) { let w = l.name.clone().then(Said::measure(words(&c.kind, c.value)), " "); s.say(w, Tone::Plain); }
                } else {
                    if !l.told { l.told = true; let origin = l.name.is_empty(); s.hand = Hand::Lever(l); self.tell(if origin { say!("The origin stays where it is") } else { say!("This is held in place. No size of this sketch moves it.") }, None); } else { s.hand = Hand::Lever(l); }
                }
            }
            h => s.hand = h,
        }
    }
    /// What was carried is let go: joined to what it was brought to, and kept.
    fn let_go(&mut self, c: Carry) {
        let Some(s) = self.session_mut() else { return };
        s.word = None;
        let mut sk = s.sk.clone();
        let mut fresh = vec![];
        if let (Some(q), Thing::Point(p)) = (&c.join, &c.what) {
            if let Some(o) = q.join { if let Ok(a) = sk.add(ConKind::Together(*p, o)) { fresh.push(a.id()); } } else { fresh = sk.hold(&q.cons, *p, None); }
        }
        self.commit(sk, true);
        self.show_fresh(fresh);
    }

    /// Which size moves this most directly? Each is changed a little on a copy to find out.
    fn lever(&self, q: &Thing, from: Point2, to: Point2) -> Lever {
        let none = |name: &'static str| Lever { from, n: Vec2::ZERO, by: None, name: Said::same(name), told: false };
        let Some(s) = self.session() else { return none("") };
        let sk = &s.sk;
        if *q == Thing::Point(PointId::ORIGIN) { return none(""); }
        let piece = |sk: &Sketch| q.ent().and_then(|e| curve(sk, e));
        let foot = |sk: &Sketch| piece(sk).map(|g| g.foot(from));
        let n = match piece(sk) { Some(g) if g.is_line() => ahead(g.start(), g.end()).perp(), Some(g) if g.is_free() => g.at(g.nearest(from)).1.perp(), Some(g) => { let c = q.ent().and_then(|e| sk.entity(e)?.centre()).and_then(|p| sk.point(p)).unwrap_or(Point2::ZERO); ahead(c, g.foot(from)) } None => ahead(from, to) };
        let mut best: Option<(f64, ConId, f64, f64)> = None;
        for c in sizes::sizes(sk).filter(|c| !c.driven && !(is_angle(&c.kind) && q.ent().is_none())) {
            let w0 = (c.value.abs() * 0.01).max(0.4);
            let Some((t, w)) = [w0, -w0].into_iter().find_map(|w| { let mut t = sk.clone(); t.set(c.id, c.value + w).ok().map(|_| (t, w)) }) else { continue };
            let went = match q { Thing::Point(p) => match (t.point(*p), sk.point(*p)) { (Some(a), Some(b)) => a - b, _ => continue }, _ => match (foot(&t), foot(sk)) { (Some(a), Some(b)) => a - b, _ => continue } };
            let gain = went.dot(n) / w;
            // the one that moves everything else as well is not meant
            let side = t.points().iter().zip(sk.points()).map(|(a, b)| a.dist(*b)).sum::<f64>() / w.abs() / t.points().len() as f64;
            let score = gain.abs().min(1.0) - 0.16 * side;
            if gain.abs() > 0.15 && best.is_none_or(|b| score > b.0 + 1e-6) { best = Some((score, c.id, gain, c.value)); }
        }
        match best {
            Some((_, id, gain, v0)) => Lever { from, n, by: Some((id, gain, v0)), name: s.con(id).map_or(Said::default(), |c| rules::long_name(sk, &s.know.names, c)), told: false },
            None => none("held"),
        }
    }
    fn lever_done(&mut self, l: Lever) {
        if let Some(s) = self.session_mut() { (s.word, s.slip) = (None, None); s.sel.clear(); }
        if !l.told { return; }
        let Some((id, _, _)) = l.by else { return };
        self.settle();
        if let Some(s) = self.session_mut() { s.undone = 0; s.learn(true); }
        let Some(c) = self.session().and_then(|s| s.con(id)).cloned() else { return };
        self.tell(&say!("{} is now {}", l.name, words(&c.kind, c.value)), Self::undo_act());
    }
    /// The size that is being changed by pulling at something, so that it can light up.
    pub fn pulled_size(&self) -> Option<ConId> { if let Hand::Lever(l) = &self.session()?.hand { l.by.map(|b| b.0) } else { None } }

    // ---- sizes ----
    /// The sketch number behind a number of the interface, if it is one.
    pub fn sk_num(&self, n: &N) -> Option<ConId> { if let N::Doc(At::Step(id, Key("size", c))) = n && self.session().is_some_and(|s| s.step == *id) { Some(ConId::new(*c)) } else { None } }
    pub fn size_n(&self, id: ConId) -> N { doc(self.session().map_or(0, |s| s.step), Key("size", id.number())) }
    pub fn sk_info(&self, id: ConId) -> Option<Info> {
        let w = self.work()?;
        let s = w.sketch.as_ref()?;
        let c = s.con(id)?;
        let at = s.posed().unwrap_or(&s.sk);
        let sum = c.text.clone().filter(|t| !plain(t));
        let drives = sum.as_deref().map(str::trim).filter(|t| w.part.named(t).is_some()).map(String::from);
        let angle = is_angle(&c.kind);
        Some(Info { value: sizes::value(at, c, s.posed().is_some()), sign: sizes::sign(&c.kind), kind: if angle { Kind::Angle } else { Kind::Length }, min: 0.0, max: if angle { 360.0 } else { 10000.0 }, sum, drives, name: rules::long_name(&s.sk, &s.know.names, c).into() })
    }
    /// Tries a number on a copy. With a sum typed for it, or with the parameters behind it.
    fn try_size(&self, id: ConId, v: f64, text: Option<&str>) -> Result<Change, Refusal> {
        let no = |why: Said| Refusal { why: why.into(), ..Default::default() };
        let (Some(w), Some(s)) = (self.work(), self.session()) else { return Err(no(say!("Nothing is open"))) };
        let c = s.con(id).ok_or_else(|| no(say!("This size is not there any more")))?;
        let mut sk = s.sk.clone();
        let mut part = None;
        if let Some(t) = text { sk.set_sum(id, v, t)?; }
        else if c.text.as_deref().is_some_and(|t| !plain(t)) && s.base().constraint(id).is_some() {
            // the parameter behind it changes, and with it every other sum
            let mut p = w.part.clone();
            p.set_value(&At::Step(s.step, Key("size", id.number())), v).map_err(|e| no(Said::from(e)))?;
            let vals = p.values();
            let list: Vec<(ConId, f64)> = p.step(s.step).and_then(|q| q.sketch()).map(|k| k.constraints().iter().filter_map(|c| Some((c.id, vals.of(c.text.as_deref()?).ok()?))).collect()).unwrap_or_default();
            if let Some(k) = p.step(s.step).and_then(|q| q.sketch()) { sk = k.clone(); }
            sk.set_all(&list)?;
            part = Some(p);
        } else { sk.set(id, v)?; }
        if let Some(r) = turned(&s.sk, &sk, &s.know.names, c) { return Err(r); }
        Ok(Change { sk, part })
    }
    /// The nearest number that works, on the way from what it is to what was asked for.
    fn nearest_size(&self, id: ConId, v: f64) -> Option<f64> {
        let c = self.session()?.con(id).filter(|c| !c.driven)?;
        let v0 = c.value;
        let (mut a, mut b) = (0.0f64, 1.0f64);
        for _ in 0..9 { let m = (a + b) / 2.0; if self.try_size(id, v0 + (v - v0) * m, None).is_ok() { a = m; } else { b = m; } }
        let best = v0 + (v - v0) * a;
        let q = if is_angle(&c.kind) { 1.0 } else if best.abs() < 10.0 { 0.1 } else { 0.5 };
        let best = round4(if v < v0 { (best / q - 1e-6).ceil() } else { (best / q + 1e-6).floor() } * q);
        ((v < v0) == (best < v0) && (best - v0).abs() > 1e-6 && self.try_size(id, best, None).is_ok()).then_some(best)
    }
    /// Changes a number. What cannot be is refused, with the nearest number that can. While the hand still slides, the
    /// size goes as far as it can and the words come back for the foot of the scale.
    pub fn sk_set(&mut self, id: ConId, v: f64, done: bool) -> Result<Option<String>, Said> { self.sk_change(id, v, None, done) }
    fn sk_change(&mut self, id: ConId, v: f64, text: Option<&str>, done: bool) -> Result<Option<String>, Said> {
        self.dirty = true;
        let Some(c) = self.session().and_then(|s| s.con(id)).cloned() else { return Err(say!("This size is not there any more")) };
        let waits = self.session().and_then(|s| s.tool.as_ref()).and_then(|t| t.got()) == Some(id);
        match self.try_size(id, v, text) {
            Ok(n) => {
                if n.sk.constraint(id).is_some_and(|c| c.driven) { let by = self.session().map_or(Said::default(), |s| s.why_follows(id)); self.tell(&say!("This one only measures. It follows from {by}."), None); return Ok(None); }
                if let Some(s) = self.session_mut() { s.slip = None; }
                if waits { if let Some(s) = self.session_mut() { s.show(n.sk); } self.tool_changed(v); } else { self.commit_all(n, done); }
                Ok(None)
            }
            Err(r) => {
                let best = self.nearest_size(id, v);
                let why = match best {
                    Some(b) if matches!(c.kind, ConKind::Rad(_)) && v > b && b > c.value => say!("There is room for {} at most.", words(&c.kind, b)),
                    Some(b) if v < b => say!("The other sizes allow {} or more.", words(&c.kind, b)),
                    Some(b) => say!("The other sizes allow {} or less.", words(&c.kind, b)),
                    None => r.why.clone(),
                };
                if done {
                    let until = self.clock + super::SLIP;
                    let settled = waits;
                    if !settled { self.settle(); }
                    if let Some(s) = self.session_mut() { s.slip = Some(Slip { con: Some(id), say: say!("{} does not work.", words(&c.kind, v)), why, best, until }); }
                    return Ok(None);
                }
                if let Some(b) = best && let Ok(n) = self.try_size(id, b, None) { if waits { if let Some(s) = self.session_mut() { s.show(n.sk); } self.tool_changed(b); } else { self.commit_all(n, false); } }
                Err(why)
            }
        }
    }
    fn commit_all(&mut self, n: Change, done: bool) {
        let Some(p) = n.part else { self.commit(n.sk, done); return };
        // the parameters first, the drawing in the same step back
        let ok = self.change(true, move |q| { *q = p; Ok(()) }).is_ok();
        if ok { self.commit(n.sk, done); }
    }
    /// A sum that was typed, like width / 2.
    pub fn sk_sum(&mut self, id: ConId, text: &str) -> Result<(), Said> {
        let (Some(w), Some(s)) = (self.work(), self.session()) else { return Ok(()) };
        let v = w.vals.of(text)?;
        // its own name in its own sum would go round in a circle
        if s.base().constraint(id).is_some() { let mut p = w.part.clone(); if let Some(Some(k)) = p.step_mut(s.step).map(|q| q.sketch_mut()) { k.set_text(id, Some(text.trim().to_string())); } if let Some(name) = s.con(id).and_then(|c| c.name.clone()) && let Some(why) = p.values().bad.get(&name) { return Err(Said::from(why.clone())); } }
        if v < 0.0 { return Err(say!("Use 0 or more")); }
        self.sk_change(id, v, Some(text.trim()), true).map(|_| ())
    }
    /// Opens the number of a size where it stands on the drawing.
    pub fn type_size(&mut self, id: ConId, first: Option<char>) { let n = self.size_n(id); let k = crate::num::place("sketch", &n); self.type_into(n, k, first.map(String::from)); }
    /// Opens a number that no size holds yet.
    pub fn type_own(&mut self, k: &'static str, at: &'static str, first: Option<char>) { let n = N::Own(k); let p = crate::num::place(at, &n); self.type_into(n, p, first.map(String::from)); }

    /// Opens the number that tells most about the picked curve. A spline has none.
    pub fn type_curve(&mut self, first: Option<char>) {
        let k = if self.half_kind(super::curves::HALF[0]).is_some() { super::curves::HALF[0] } else if self.full_info().is_some() { super::curves::FULLNESS } else { return };
        self.type_own(k, "right", first);
    }

    /// Adds a size. If the others give it already it only measures, and if it cannot be it says why.
    pub fn hold(&mut self, k: ConKind, v: Option<f64>, text: Option<&str>, done: bool) -> Option<ConId> {
        let s = self.session()?;
        let ask = match (v, text) { (Some(v), Some(t)) => k.sum(v, t), (Some(v), None) => k.value(v), _ => Ask::from(k) };
        let mut t = s.sk.clone();
        match t.add(ask.clone()) {
            Ok(a) => {
                self.commit(t, done);
                if matches!(a, Added::Follows { .. }) { self.tell(say!("This follows from the others already, so it only measures"), None); }
                Some(a.id())
            }
            Err(r) => {
                if !done { return None; }
                let at = s.at.or_else(|| s.sel.last().and_then(|q| centre(s, q))).unwrap_or(Point2::ZERO);
                let f = Fight::new(&s.sk, &s.know.names, Said::measure(words(&k, v.unwrap_or(0.0))), &[ask], &r, at);
                if let Some(s) = self.session_mut() { s.fight = Some(f); }
                self.dirty = true;
                None
            }
        }
    }

    // ---- the numbers that no size holds yet ----
    /// What such a number would measure.
    pub fn loose_kind(&self, k: &str) -> Option<ConKind> {
        let s = self.session()?;
        let one = if let [q] = &s.sel[..] { Some(q) } else { None };
        let mid = || match one? { Thing::Point(p) => Some(*p), Thing::Ent(e) => s.sk.entity(*e)?.centre(), _ => None };
        let along = |a| Some(ConKind::Dist { p: PointId::ORIGIN, q: mid()?, along: Some(a) });
        match k {
            "sk loose" => rules::as_size(&s.sk, one?.ent()?),
            "sk level" => Some(ConKind::Angle(EntityId::X, one?.ent()?)),
            "sk x" => along(app_doc::app_sketch::Axis::X), "sk y" => along(app_doc::app_sketch::Axis::Y),
            _ if k.starts_with("sk half") => self.half_kind(k),
            _ => s.ways.held(k),
        }
    }
    pub fn sk_own_info(&self, k: &str) -> Option<Info> {
        if let Some(i) = self.field_info(k) { return Some(i); }
        if k == super::curves::FULLNESS { return self.full_info(); }
        let s = self.session()?;
        let kind = self.loose_kind(k)?;
        if let Some(c) = rules::there(&s.sk, &kind).filter(|c| is_size(c)) { return self.sk_info(c.id); }
        let v = s.sk.measure(&kind).filter(|v| v.is_finite())?;
        let angle = is_angle(&kind);
        Some(Info { value: v, sign: sizes::sign(&kind), kind: if angle { Kind::Angle } else { Kind::Length }, min: 0.0, max: if angle { 360.0 } else { 10000.0 }, sum: None, drives: None, name: sizes::kind_name(&kind).into() })
    }
    /// The first change makes a size of it, every other changes that one.
    pub fn sk_own_set(&mut self, k: &str, v: f64, text: Option<&str>, done: bool) -> Result<Option<String>, Said> {
        if self.field_set(k, v, text, done) { return Ok(None); }
        if k == super::curves::FULLNESS { return self.full_set(v, done).map(|()| None); }
        let Some(kind) = self.loose_kind(k) else { return Err(say!("This is not there any more")) };
        let there = self.session().and_then(|s| rules::there(&s.sk, &kind)).filter(|c| is_size(c)).map(|c| c.id);
        if let Some(id) = there { return if let Some(t) = text { self.sk_sum(id, t).map(|()| None) } else { self.sk_set(id, v, done) }; }
        if k.starts_with("sk way") { self.keep_would(); }
        if self.hold(kind, Some(v), text, done).is_none() && !done { return Err(say!("This does not fit the other sizes")); }
        Ok(None)
    }
    /// A number of the sketch was typed. Everything that has to be said about it is said here.
    pub fn sk_typed(&mut self, n: &N, v: f64, text: &str) -> Result<(), Said> {
        let sum = !plain(text);
        match n {
            N::Own(k) => { self.sk_own_set(k, v, sum.then_some(text), true)?; }
            N::Trial(..) => {}
            N::Asm(_) => {}
            N::Doc(_) => if let Some(id) = self.sk_num(n) { if sum { self.sk_sum(id, text)?; } else { self.sk_set(id, v, true)?; self.finish_number(n, v); } },
        }
        Ok(())
    }

    // ---- small changes to what is picked ----
    /// Takes things out: what is given, or what is picked.
    pub fn wipe(&mut self, what: Option<Vec<ConId>>) {
        let Some(s) = self.session() else { return };
        let all = what.is_none();
        let (mut ents, cons): (Vec<EntityId>, Vec<ConId>) = match what {
            Some(l) => (vec![], l),
            None => (s.sel.iter().filter_map(Thing::ent).filter(|e| e.axis().is_none()).collect(), s.sel.iter().filter_map(Thing::con).collect()),
        };
        // a text goes with the point that was there only for it
        let texts: Vec<u32> = if all { s.sel.iter().filter_map(Thing::text).collect() } else { vec![] };
        let many: Vec<u32> = if all { s.sel.iter().filter_map(|q| if let Thing::Repeat(id) = q { Some(*id) } else { None }).collect() } else { vec![] };
        ents.extend(texts.iter().filter(|id| super::text::lonely(s, **id)).filter_map(|id| Some(EntityId::new(s.text(*id)?.on))));
        if ents.is_empty() && cons.is_empty() && texts.is_empty() && many.is_empty() {
            if self.drop_curve_points() { return; }
            let Some(s) = self.session() else { return };
            if s.sel.iter().any(|q| q.shape().is_some()) { self.tell(say!("Pick the lines around the shape to delete them"), None); } else if !s.sel.is_empty() { self.tell(say!("Points go with their lines"), None); }
            return;
        }
        let n = ents.len();
        let mut t = s.sk.clone();
        t.remove(&ents, &cons);
        if let Some(s) = self.session_mut() { s.sel.clear(); s.fight = None; s.hot = None; s.texts.retain(|t| !texts.contains(&t.id)); s.repeats.retain(|r| !many.contains(&r.id)); }
        self.commit(t, true);
        if n > 3 { self.tell(&say!("{n} things are gone"), Self::undo_act()); }
    }
    /// Real lines become helper lines and back. With nothing picked it holds for the next ones that are drawn.
    pub fn flip_helper(&mut self) {
        self.dirty = true;
        let Some(s) = self.session_mut() else { return };
        let ids: Vec<EntityId> = s.sel.iter().filter_map(Thing::ent).filter(|e| s.sk.drawn(*e).is_some()).collect();
        if ids.is_empty() {
            s.help = !s.help;
            let (on, quiet) = (s.help, s.tool.as_ref().is_some_and(|t| t.draws()));
            if !quiet { self.tell(if on { say!("New lines are construction lines now") } else { say!("New lines are real lines again") }, None); }
            return;
        }
        let on = !ids.iter().all(|e| s.sk.drawn(*e).is_some_and(|d| d.help));
        let mut t = s.sk.clone();
        for e in ids { t.set_help(e, on); }
        self.commit(t, true);
    }
    /// A size that holds only measures from now on, or the other way round.
    pub fn flip_follow(&mut self, id: ConId) {
        let Some(s) = self.session() else { return };
        let Some(c) = s.con(id) else { return };
        let mut t = s.sk.clone();
        if c.driven {
            let v = s.sk.measure(&c.kind).unwrap_or(c.value);
            if t.set(id, v).is_err() || t.constraint(id).is_some_and(|c| c.driven) { let by = s.why_follows(id); self.tell(&say!("It cannot hold: it follows from {by} already"), None); return; }
        } else { t.let_follow(id); }
        self.commit(t, true);
    }
    pub fn size_menu(&mut self, id: ConId, at: u64) {
        let Some(c) = self.session().and_then(|s| s.con(id)).cloned() else { return };
        let mut l = vec![entry(Some("text"), say!("Change, or type a sum"), act(move |a| a.type_size(id, None)))];
        l.push(entry(Some("params"), if c.name.is_some() { say!("Rename") } else { say!("Give it a name") }, act(move |a| a.name_size(id, at))));
        l.push(entry(Some("measure"), if c.driven { say!("Let it hold") } else { say!("Let it only measure") }, act(move |a| a.flip_follow(id))));
        l.push(crate::kit::divider());
        l.push(entry(Some("trash"), say!("Delete"), act(move |a| a.wipe(Some(vec![id])))).key("Del"));
        self.open_menu(To::Key(at), Side::Below, l);
    }
    /// Opens the small box in which a size gets its name.
    pub fn name_size(&mut self, id: ConId, at: u64) {
        let first = self.session().and_then(|s| s.con(id)).and_then(|c| c.name.clone()).unwrap_or_default();
        self.menu = None;
        if let Some(s) = self.session_mut() { s.naming = Some(super::Baptism { con: id, at, now: first, why: None }); }
        self.focus = Some(app_ui::el::key("size name"));
        self.dirty = true;
    }
    pub fn size_named(&mut self, keep: bool) {
        self.dirty = true;
        let Some(b) = self.session_mut().and_then(|s| s.naming.take()) else { return };
        if !keep { return; }
        let new = b.now.trim().to_string();
        let old = self.session().and_then(|s| s.con(b.con)).and_then(|c| c.name.clone());
        if old.as_deref().unwrap_or("") == new { return; }
        let step = self.session().map_or(0, |s| s.step);
        let r = self.edit(|p| {
            // everything that uses the old name goes along
            if let Some(o) = &old && !new.is_empty() { return p.rename_param(o, &new).map_err(Said::from); }
            if let Some(o) = &old && !p.users_of(o).is_empty() { return Err(say!("{o} is used in other numbers. Give it another name instead.")); }
            if !new.is_empty() { app_doc::sums::good_name(&new)?; if p.named(&new).is_some() { return Err(say!("{new} is taken already.")); } }
            let k = p.step_mut(step).and_then(|q| q.sketch_mut()).ok_or(say!("This sketch is not there any more"))?;
            k.set_name(b.con, (!new.is_empty()).then(|| new.clone()));
            Ok(())
        });
        if let Err(why) = r { if let Some(s) = self.session_mut() { s.naming = Some(super::Baptism { why: Some(why), ..b }); } self.focus = Some(app_ui::el::key("size name")); }
    }

    // ---- rules ----
    /// Makes it so, or says why it cannot be.
    pub fn apply_rule(&mut self, i: usize) {
        self.dirty = true;
        let Some(s) = self.session_mut() else { return };
        s.ghost = None;
        let Some(o) = s.offers.get(i).cloned() else { return };
        match o.how {
            rules::How::Fine(sk, ids) => { self.commit(sk, true); self.show_fresh(ids); }
            rules::How::Has(id) => self.wipe(Some(vec![id])),
            rules::How::No(f) => s.fight = Some(f),
            rules::How::So(by) => {
                let mut l: Vec<Said> = vec![];
                for c in by.iter().filter_map(|id| s.con(*id)) { let t = if is_size(c) { rules::low_name(&s.sk, &s.know.names, c) } else { Rule::of(&c.kind).map_or(Said::default(), |r| r.holds().inside()) }; if !l.contains(&t) && l.len() < 3 { l.push(t); } }
                let name = &o.wish.name;
                self.tell(match &l[..] { [] => say!("{name}: it is so already"), [a] => say!("{name}: it is so already, because of {a}"), [a, b] => say!("{name}: it is so already, because of {a} and {b}"), [a, b, c, ..] => say!("{name}: it is so already, because of {a}, {b} and {c}") }, None);
            }
        }
    }
    /// A way out of a refusal.
    pub fn take_exit(&mut self, i: usize) {
        let Some(f) = self.session_mut().and_then(|s| s.fight.take()) else { return };
        let Some(w) = f.ways.get(i).cloned() else { return };
        self.commit(w.sk, true);
        self.show_fresh(w.ids);
    }
    /// Asks for something by hand, as the rule tool does.
    pub fn ask_for(&mut self, name: Said, cons: &[Ask], at: Point2) -> bool {
        let Some(s) = self.session() else { return false };
        match rules::attempt(&s.sk, cons) {
            Tried::Fine(sk, ids) => { self.commit(sk, true); self.show_fresh(ids); true }
            Tried::Already(_) => { self.tell(&say!("{name}: it is so already"), None); true }
            Tried::No(r) => { let f = Fight::new(&s.sk, &s.know.names, name, cons, &r, at); if let Some(s) = self.session_mut() { s.fight = Some(f); } self.dirty = true; false }
        }
    }
}

/// Lines in a frame between two places of the window.
fn in_window(sk: &Sketch, f: &Flat, a: Pt, b: Pt) -> Vec<EntityId> {
    let touch = b.x < a.x;
    let (lo, hi) = (pt(a.x.min(b.x), a.y.min(b.y)), pt(a.x.max(b.x), a.y.max(b.y)));
    let inside = |p: Point2| { let q = f.px(p); q.x >= lo.x && q.x <= hi.x && q.y >= lo.y && q.y <= hi.y };
    sk.entities().iter().filter(|e| {
        let Some(g) = sk.piece(e.id) else { return false };
        let n = if g.is_line() && !touch { 1 } else { 40 };
        let mut l = (0..=n).map(|i| inside(g.at(i as f64 / n as f64).0));
        if touch { l.any(|x| x) } else { l.all(|x| x) }
    }).map(|e| e.id).collect()
}


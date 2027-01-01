//! The open drawing as it is seen: lines, sizes and rules on the stage, the tools in the strip, the words at the foot.
use ecad_say::{Said, say};
use super::alter::{Job, size_for};
use super::flat::{Flat, Inks, grid, is_dot};
use super::hand::{Hand, Reach, centre};
use super::rules::{self, How as Stand, Offer, Rule, Spot, anchors};
use super::sizes::{self, Item, is_size};
use super::tool::FIELDS;
use super::{Session, Thing, Tone, Tool, pencil};
use crate::app::App;
use crate::kit::*;
use crate::letter;
use crate::num::{How, N, place, shown};
use crate::theme::*;
use crate::view::V;
use crate::view::marks::Plate;
use crate::view::menus::Slice;
use crate::work::Work;
use app_doc::app_sketch::{ConId, ConKind, Constraint, Entity, EntityId, Outline, Point2, PointId, Region, Sketch};
use app_ui::el::{Cursor, Field, Put, Side, To, col, draw, field, icon, key, row, text};
use app_ui::geom::{Color, Pt, Rect, pt, rect, rgba};
use app_ui::scene::Inks as Tint;
use kern_math::{Vec2, Vec3};
use std::cell::Ref;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

// ---- what is lit ----

/// What the pointer, the picks and a fight speak about.
struct Lit { hot: Reach, sel: Reach, bad: Reach, /** Rules in the way. */ clash: Vec<ConId>, /** Sizes in the way. */ wrong: Vec<ConId>, pulled: Option<ConId> }
impl Lit {
    fn of(a: &App, s: &Session) -> Self {
        let all = s.fight.as_ref().map_or_else(|| s.know.state.clash.as_ref().map_or(vec![], |r| r.clash.clone()), |f| f.clash.clone());
        // a number that does not work is meant alone, whatever else may be wrong
        let (clash, wrong) = match (&s.fight, &s.slip) { (None, Some(q)) => (vec![], q.con.into_iter().collect()), _ => (all.clone(), all.clone()) };
        Self { hot: s.reach(s.hot.as_slice()), sel: s.reach(&s.sel), bad: s.reach(&[Thing::Cons(all)]), clash, wrong, pulled: a.pulled_size() }
    }
    /// The colour of a size and of its number. Pale for one that only measures.
    fn size(&self, s: &Session, id: ConId, t: T) -> (Color, Color, bool) {
        let follows = s.con(id).is_some_and(|c| c.driven);
        let q = Thing::Con(id);
        if self.wrong.contains(&id) { (t.red, t.red, follows) } else if self.pulled == Some(id) || s.hot.as_ref() == Some(&q) || s.is_picked(&q) { (t.blue, t.blue_ink, follows) } else if follows { (t.ink3, t.ink3, true) } else { (t.ink2, t.ink, false) }
    }
}

/// A tool that wants clicks everywhere, also where a number or a mark stands.
fn needs_all(s: &Session) -> bool { match &s.tool { Some(Tool::Draw(_)) => true, Some(Tool::Alter(c)) => matches!(c.job, Job::Round(_) | Job::Trim(_) | Job::Offset(_) | Job::Edges(_) | Job::Bring(_) | Job::Write(_) | Job::Reach(_) | Job::Halve(_) | Job::Move(_) | Job::Repeat(_) | Job::Aim(_)), None => false } }

// ---- the drawing ----

/// Everything that lies above the part while a drawing is open. What may hang out over the edge of the stage comes back.
pub fn overlay(v: &mut V<'_>, plate: &mut Plate) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let Some((w, s)) = a.work().and_then(|w| Some((w, w.sketch.as_ref()?))) else { return vec![] };
    let f = Flat::new(w, s.frame);
    // while the view flies only the lines go along; sizes stand still, so they come when it has arrived
    let still = w.flight.is_none() && s.seen;
    let lit = Lit::of(a, s);
    let fields = if still { tool_fields(a) } else { vec![] };
    let inks = paint(a, s, &f, &lit, &fields, still);
    plate.els.push(draw(move |b, _| inks.draw(b)).cover().through());
    if !still { return vec![]; }
    // the number that is being typed lies above all others
    let mut top = vec![];
    for i in &s.items { number(a, s, i, &lit, plate, &mut top); }
    if let Some(i) = &s.would { plate.set(i.tag(), row().round(R1).fill(t.halo.fade(0.84)).through().kid(letter::write(i.text.clone(), t.teal))); }
    for (i, item, open) in &fields { tool_number(a, s, *i, item.as_ref(), *open, plate, &mut top); }
    marks(a, s, &f, &lit, plate);
    beside(v, s, &f, plate);
    plate.els.extend(top);
    words(v, s, plate);
    name_box(v, s)
}

fn paint(a: &App, s: &Session, f: &Flat, lit: &Lit, fields: &[(usize, Option<Item>, bool)], still: bool) -> Inks {
    let t = a.t;
    let mut o = Inks::default();
    let sk = s.posed().unwrap_or(&s.sk);
    if still {
        grid(f, t, &mut o);
        let l: Vec<(&Item, Color, bool)> = s.items.iter().map(|i| { let (c, _, follows) = i.id.map_or((t.teal, t.teal, false), |id| lit.size(s, id, t)); (i, c, follows) }).collect();
        size_lines(&l, t, &mut o);
    }
    // what is meant glows
    let shown = s.ways.shown();
    if let Some((_, way, _)) = &shown { for e in &way.ents { o.line(f.draw(sk, *e), 11.0, t.teal.fade(0.22)); } }
    for e in [EntityId::X, EntityId::Y].into_iter().chain(sk.entities().iter().map(|d| d.id)) {
        let c = if lit.bad.ent(e) { t.red.fade(0.24) } else if lit.sel.ent(e) { t.blue.fade(0.26) } else if lit.hot.ent(e) { t.blue.fade(0.17) } else { continue };
        o.line(f.draw(sk, e), 9.0, c);
    }
    if let Some((_, _, ends)) = &shown { for q in ends.iter() { for d in q.entities() { if moved(q, &s.sk, d.id, f.u) == Some(true) { o.line(f.draw(q, d.id), 1.2, t.teal.fade(0.42)); } } } }
    for help in [true, false] {
        for d in sk.entities().iter().filter(|d| d.help == help && !is_dot(sk, d.id)) {
            let c = if lit.bad.ent(d.id) { t.red } else if lit.sel.ent(d.id) { t.blue } else if s.know.state.loose.contains(&d.id) { t.teal } else if help { t.ink2 } else { t.ink };
            if help { o.dash(f.draw(sk, d.id), 1.3, [7.0, 5.0], c); } else { o.line(f.draw(sk, d.id), 2.0, c); }
        }
    }
    // copies follow what they are made of, also while a way is shown
    if !s.works().is_empty() {
        let posed = s.posed().map(|sk| super::many::filled(sk, s.works()).0);
        let full = posed.as_ref().unwrap_or(&s.know.full);
        for d in full.entities() {
            let Some((id, ..)) = app_engine::repeat::copy_of(d.id.number()) else { continue };
            let (hot, sel) = (s.hot == Some(Thing::Repeat(id)), s.is_picked(&Thing::Repeat(id)));
            if is_dot(full, d.id) { if let Some(p) = d.what.points().next().and_then(|p| full.point(p)) { o.plus(f.px(p), 3.5, 1.3, t.ink); } continue; }
            let c = if hot || sel { t.blue } else if d.help { t.ink2 } else { t.ink };
            if d.help { o.dash(f.draw(full, d.id), 1.3, [7.0, 5.0], c); } else { o.line(f.draw(full, d.id), if hot || sel { 2.4 } else { 2.0 }, c); }
        }
        if let [Thing::Repeat(id)] = s.sel[..] && let Some(g) = s.left_out(id) { for d in g.entities().iter().filter(|d| app_engine::repeat::is_copy(d.id.number())) { o.dash(f.draw(&g, d.id), 1.2, [2.0, 5.0], t.blue.fade(0.55)); } }
    }
    // letters, and those that the next click puts down
    for (w, (id, l)) in s.wants().iter().zip(&s.know.texts) {
        let (hot, sel) = (s.hot == Some(Thing::Text(*id)), s.is_picked(&Thing::Text(*id)));
        // while a way is shown they go along with their line
        let l = if s.posed().is_some() { w.1.as_ref().ok().and_then(|w| app_engine::lettering::set(sk, w).ok()) } else { l.as_ref().ok().cloned() };
        o.line(super::text::outlines(&l.unwrap_or_default(), f), if hot || sel { 2.0 } else { 1.5 }, if sel || hot { t.blue } else { t.ink });
    }
    o.line(super::text::outlines(s.text_ghost(), f), 1.6, t.blue);
    if let Some(g) = &s.ghost { for d in g.entities() { if moved(g, sk, d.id, f.u) != Some(false) { o.dash(f.draw(g, d.id), 1.6, [3.0, 4.0], t.blue); } } }
    super::comb::draw(s, sk, f, t, &mut o);
    dots(s, sk, f, lit, t, &mut o);
    if !still { return o; }
    if let Some(i) = &s.would { size_lines(&[(i, t.teal, false)], t, &mut o); }
    // what the tool in the hand is about to make
    if let Some(Tool::Alter(c)) = &s.tool && let Job::Trim(q) = &c.job { for l in q.gone.iter().chain([&q.piece]).filter(|l| l.len() > 1) { o.line(vec![l.iter().map(|p| f.px(*p)).collect()], 4.0, t.orange); } }
    if let Some(Tool::Alter(c)) = &s.tool && let Job::Reach(q) = &c.job { for l in q.new.iter().filter(|l| l.len() > 1) { o.line(vec![l.iter().map(|p| f.px(*p)).collect()], 3.4, t.blue); } }
    if let Some(Tool::Alter(c)) = &s.tool && let Job::Halve(q) = &c.job && let Some((_, p)) = q.at { o.eye(f.px(p), 5.0, t.stage, 2.0, t.orange); }
    if let Some(Tool::Alter(c)) = &s.tool && let Job::Edges(q) = &c.job {
        let way = |i: usize| q.all[i].lines.iter().map(|l| l.0.trace(0.0, 1.0).iter().map(|p| f.px(*p)).collect::<Vec<_>>()).collect::<Vec<_>>();
        for i in 0..q.all.len() { if !q.hot.contains(&i) { o.line(way(i), 1.4, t.blue.fade(0.42)); } }
        for i in &q.hot { o.line(way(*i), 3.4, t.blue); }
    }
    if let Some((q, by)) = s.bring().and_then(|b| b.seen()) {
        let f = a.work().map_or_else(|| f.clone(), |w| Flat::new(w, s.frame.with_origin(s.frame.to_world(kern_math::Vec3::new(by.x, by.y, 0.0)))));
        for d in q.entities() { if d.help { o.dash(f.draw(q, d.id), 1.3, [7.0, 5.0], t.blue); } else { o.line(f.draw(q, d.id), 2.0, t.blue); } }
    }
    if let Some(m) = s.moving() { m.paint(s, f, t, &mut o); }
    a.see_drawer(|d, c| d.paint(c, t, &mut o));
    let l: Vec<(&Item, Color, bool)> = fields.iter().filter_map(|(_, i, _)| Some((i.as_ref()?, t.blue, false))).collect();
    size_lines(&l, t, &mut o);
    if let Hand::Window { a: p, b: q, .. } = &s.hand {
        let r = rect(p.x.min(q.x), p.y.min(q.y), (p.x - q.x).abs(), (p.y - q.y).abs());
        let l = vec![vec![pt(r.x, r.y), pt(r.right(), r.y), pt(r.right(), r.bottom()), pt(r.x, r.bottom()), pt(r.x, r.y)]];
        // drawn to the left it also takes what it only touches
        if q.x < p.x { o.0.push(super::flat::Ink::Box(r, t.teal.fade(0.08))); o.dash(l, 1.0, [5.0, 4.0], t.teal); } else { o.0.push(super::flat::Ink::Box(r, t.blue.fade(0.08))); o.line(l, 1.0, t.blue); }
    }
    o
}

/// Thin lines with arrows: all rims first, so that no line cuts through another's.
fn size_lines(l: &[(&Item, Color, bool)], t: T, o: &mut Inks) {
    for (i, ..) in l { o.line(i.lines.clone(), 1.0 + t.halo_w, t.halo.fade(0.32)); }
    for (i, c, follows) in l { if *follows { o.dash(i.lines.clone(), 1.0, [3.0, 3.0], *c); } else { o.line(i.lines.clone(), 1.0, *c); } }
    for (i, c, _) in l { for (p, d) in &i.tips { o.tip(*p, *d, *c); } }
}

/// Whether a thing stands elsewhere in another state of the drawing. None if it is only in one of them.
fn moved(a: &Sketch, b: &Sketch, id: EntityId, u: f64) -> Option<bool> {
    let far = 0.1 * u;
    let Some(x) = a.piece(id) else { return Some(false) };
    let y = b.piece(id)?;
    if x.start().dist(y.start()) > far || x.end().dist(y.end()) > far { return Some(true); }
    if x.is_free() { return Some((1..8).any(|i| { let t = i as f64 / 8.0; x.at(t).0.dist(y.at(t).0) > far })); }
    let (Some(r), Some(q)) = (a.radius(id), b.radius(id)) else { return Some(false) };
    let at = |k: &Sketch| k.entity(id).and_then(|e| e.centre()).and_then(|p| k.point(p));
    // the centre of a very flat arc runs far away for next to nothing
    Some((r - q).abs() > far || r < 1e5 && at(a).zip(at(b)).is_some_and(|(p, q)| p.dist(q) > far))
}

/// Corners and ends, centres, and ends that lead nowhere.
fn dots(s: &Session, sk: &Sketch, f: &Flat, lit: &Lit, t: T, o: &mut Inks) {
    let st = &s.know.state;
    let spot = |p: Point2| ((p.x * 1e4).round() as i64, (p.y * 1e4).round() as i64);
    let real = || sk.entities().iter().filter(|d| !d.help).filter_map(|d| d.what.ends());
    let mut ends: HashMap<(i64, i64), u32> = HashMap::new();
    for p in real().flatten() { if let Some(q) = sk.point(p) { *ends.entry(spot(q)).or_default() += 1; } }
    // where two lines run on smoothly there is no corner
    let mut smooth: HashSet<PointId> = HashSet::new();
    for c in sk.constraints() { if let ConKind::Tangent(a, b) | ConKind::Curvature(a, b) = c.kind && let (Some(x), Some(y)) = (sk.entity(a).and_then(|e| e.ends()), sk.entity(b).and_then(|e| e.ends())) { smooth.extend(x.into_iter().filter(|p| y.contains(p))); } }
    for d in sk.entities() {
        let (p, r) = match (d.what.centre(), is_dot(sk, d.id)) {
            (Some(c), false) if d.what.ends().is_none() || lit.hot.ent(d.id) || lit.sel.ent(d.id) || st.loose.contains(&d.id) => (c, 4.0),
            (_, true) => match d.what.points().next() { Some(p) => (p, 3.5), None => continue },
            _ => continue,
        };
        if let Some(q) = sk.point(p) { o.plus(f.px(q), r, 1.3, if st.loose_points.contains(&p) { t.teal } else { t.ink }); }
    }
    // the points of a free curve, and the lines between those that only pull it
    for d in sk.entities() {
        // a copy whose original is gone still has the points of that
        let q = match &d.what { Entity::Spline(q) => q, Entity::Beside(b) if b.of.is_none() && (lit.hot.ent(d.id) || lit.sel.ent(d.id)) => &b.base, _ => continue };
        let meant = lit.hot.ent(d.id) || lit.sel.ent(d.id) || st.loose.contains(&d.id) || q.pts.iter().any(|p| lit.hot.point(*p) || lit.sel.point(*p));
        if !q.is_through() {
            if !meant || s.ties.iter().any(|t| t.0 == d.id.number()) { continue; }
            let mut l: Vec<Pt> = q.pts.iter().filter_map(|p| Some(f.px(sk.point(*p)?))).collect();
            if q.is_closed() { l.extend(l.first().copied()); }
            o.dash(vec![l], 1.0, [3.0, 4.0], t.ink3);
        }
        for p in &q.pts { if let Some(z) = sk.point(*p) { o.eye(f.px(z), 2.6, t.halo, 1.4, if st.loose_points.contains(p) { t.teal } else { t.ink }); } }
    }
    let mut seen: HashSet<(i64, i64)> = HashSet::new();
    let (mut open, mut loose) = (vec![], vec![]);
    for p in real().flatten() {
        let Some(q) = sk.point(p) else { continue };
        if !seen.insert(spot(q)) { continue; }
        if ends.get(&spot(q)) == Some(&1) { open.push(f.px(q)); } else if smooth.contains(&p) { continue; } else if st.loose_points.contains(&p) { loose.push(f.px(q)); } else { o.disc(f.px(q), 2.4, t.ink); }
    }
    for p in loose { o.disc(p, 2.6, t.teal); }
    for p in open { o.eye(p, 4.0, t.halo, 1.8, t.amber); }
    if s.empty() || s.tool.is_some() || lit.hot.point(PointId::ORIGIN) { o.eye(f.px(Point2::ZERO), 3.6, t.halo, 1.6, t.ink); }
    let at = |l: &[PointId]| l.iter().filter_map(|p| Some(f.px(sk.point(*p)?))).collect::<Vec<Pt>>();
    for p in at(&lit.hot.points) { o.eye(p, 5.5, t.halo, 2.0, t.blue); }
    for p in at(&lit.sel.points) { o.disc(p, 4.6, t.blue); }
    for p in at(&lit.bad.points) { o.disc(p, 4.6, t.red); }
}

/// The points along an outline, each once.
pub fn ring(o: &Outline) -> Vec<Vec2> { o.sides.iter().flat_map(|s| { let mut p = s.piece.trace(0.0, 1.0); p.pop(); p }).collect() }
fn mesh(r: &Region) -> Vec<[Vec2; 3]> { let holes: Vec<Vec<Vec2>> = r.holes.iter().map(ring).collect(); app_stage::fill::triangles(&ring(&r.outline), &holes) }
impl Session {
    /// The closed shapes as triangles, made once for each state of the drawing.
    pub fn meshes(&self) -> Ref<'_, Vec<Vec<[Vec2; 3]>>> {
        if self.mesh.borrow().0 != self.rev { let l = self.know.regions.list.iter().map(mesh).collect(); *self.mesh.borrow_mut() = (self.rev, l); }
        Ref::map(self.mesh.borrow(), |m| &m.1)
    }
}
/// The closed shapes. They lie in the picture itself, so that the part stands behind them.
pub fn fills(w: &Work, s: &Session, t: T, put: &mut dyn FnMut(Vec3, Color)) {
    let f = Flat::new(w, s.frame);
    let mut all = |l: &[[Vec2; 3]], c: Color| for q in l.iter().flatten() { put(f.to3(*q), c); };
    if let Some(sk) = s.posed() {
        // worked out anew for every picture, so only while there is little to work out
        if sk.entities().len() < 70 { for r in &sk.regions().list { all(&mesh(r), t.blue.fade(0.1)); } }
        return;
    }
    let which = |l: &[Thing]| -> Vec<usize> { l.iter().flat_map(|q| if let Thing::Repeat(id) = q { s.repeated(*id) } else { q.text().map_or_else(|| q.shape().and_then(|m| s.know.shape(m)).into_iter().collect(), |id| s.ink(id).to_vec()) }).collect() };
    let (hot, sel) = (which(s.hot.as_slice()), which(&s.sel));
    for (i, l) in s.meshes().iter().enumerate() { all(l, t.blue.fade(if sel.contains(&i) { 0.3 } else if hot.contains(&i) { 0.19 } else { 0.1 })); }
}

// ---- numbers ----

/// Lights up a thing while the pointer is on what stands for it.
pub fn points_at(e: El, q: Thing) -> El {
    let p = q.clone();
    // the next one may have been reached before this one is left
    e.enter(act(move |a| a.point_at(Some(q.clone())))).leave(act(move |a| if a.session().is_some_and(|s| s.hot.as_ref() == Some(&p)) { a.point_at(None); } else { a.still = true; }))
}

fn number(a: &App, s: &Session, i: &Item, lit: &Lit, plate: &mut Plate, top: &mut Vec<El>) {
    let Some(id) = i.id else { return };
    let n = a.size_n(id);
    let k = place("sketch", &n);
    let open = a.typing.as_ref().is_some_and(|q| q.place == k);
    let (_, ink, _) = lit.size(s, id, a.t);
    let words = i.text.clone();
    let e = a.num_as(n, "sketch", How::Part, Some(&|_| words.clone().into()), ink);
    if open { let w = a.field_wide(); top.push(plate.place(rect(i.at.x - w / 2.0, i.at.y - 12.5, w, 25.0), e)); return; }
    // the one that is being placed goes with the pointer and must not catch it
    let mine = s.tool.as_ref().and_then(Tool::got) == Some(id);
    let floats = matches!(&s.tool, Some(Tool::Alter(c)) if c.floats());
    let e = points_at(e.h(22.0), Thing::Con(id));
    plate.set(i.tag(), if needs_all(s) && !mine || mine && floats { e.through() } else { e });
}

/// The numbers of the tool in the hand: which one, how it stands, and whether it is being typed.
fn tool_fields(a: &App) -> Vec<(usize, Option<Item>, bool)> {
    a.see_drawer(|d, c| (0..d.fields.len().min(FIELDS.len())).filter_map(|i| {
        let open = c.typing == Some(i);
        let wide = if open { a.field_wide() } else { let (s, u) = shown(&a.info(&N::Own(FIELDS[i]))?); letter::wide(Said::measure(format!("{s}{u}"))) };
        let item = d.item(c, i, wide);
        (open || item.is_some()).then_some((i, item, open))
    }).collect()).unwrap_or_default()
}
fn tool_number(a: &App, s: &Session, i: usize, item: Option<&Item>, open: bool, plate: &mut Plate, top: &mut Vec<El>) {
    let e = a.num_as(N::Own(FIELDS[i]), "sketch", How::Part, None, a.t.blue_ink);
    if open {
        let w = a.field_wide();
        // a number that would say nothing at the line stays beside the pointer while it is typed
        let m = item.map(|i| i.at).or_else(|| s.mouse.map(|p| p + pt(18.0 + w / 2.0, 36.0))).unwrap_or(plate.room.mid());
        top.push(plate.place(rect(m.x - w / 2.0, m.y - 12.5, w, 25.0), e));
    } else if let Some(q) = item {
        let locked = a.see_drawer(|d, _| d.fields.get(i).is_some_and(|f| f.lock.is_some())) == Some(true);
        plate.set(q.tag(), if locked { e.h(22.0).fill(a.t.blue_soft) } else { e.h(22.0) }.through());
    }
}

// ---- rules ----

/// The rules that show: all of them if that is wanted, else only those that say something right now.
fn seen_rules<'a>(s: &'a Session) -> Vec<&'a Constraint> {
    let want: Vec<&Thing> = s.sel.iter().chain(&s.hot).collect();
    let meant = |c: &Constraint| s.fresh.0.contains(&c.id) || s.fight.as_ref().is_some_and(|f| f.clash.contains(&c.id)) || want.iter().any(|q| match q { Thing::Con(id) => *id == c.id, Thing::Cons(l) => l.contains(&c.id), Thing::Shape(_) => false, q => rules::touches(&s.sk, c, q) });
    rules::rules(&s.sk).filter(|c| s.marks || meant(c)).collect()
}
struct Row { key: Spot, at: Point2, n: Vec2, list: Vec<(ConId, Rule)> }
fn rows(s: &Session) -> Vec<Row> {
    let sk = s.posed().unwrap_or(&s.sk);
    // a mark stands on the other side of a line than its size
    let side = |e: EntityId| sizes::sizes(&s.sk).find(|c| c.kind == ConKind::Len(e)).map_or(1.0, |c| if s.put_of(c.id).off.unwrap_or(1.0) > 0.0 { -1.0 } else { 1.0 });
    let mut out: Vec<Row> = vec![];
    for c in seen_rules(s) {
        let Some(r) = Rule::of(&c.kind) else { continue };
        for q in anchors(sk, c, &side) {
            match out.iter_mut().find(|o| o.key == q.key) {
                Some(o) => if matches!(r, Rule::Tangent | Rule::Bend) || o.list.iter().all(|x| x.1 != r) { o.list.push((c.id, r)); },
                None => out.push(Row { key: q.key, at: q.at, n: q.n, list: vec![(c.id, r)] }),
            }
        }
    }
    out
}
fn marks(a: &App, s: &Session, f: &Flat, lit: &Lit, plate: &mut Plate) {
    let t = a.t;
    let quiet = s.tool.as_ref().is_some_and(|t| !t.picks());
    for o in rows(s) {
        let n = o.list.len() as f32;
        let m = f.px(o.at) + f.way(o.at, o.n) * (17.0 + (n - 1.0) * 7.0 * o.n.x.abs() as f32);
        let w = n * 21.0 + (n - 1.0) * 2.0;
        let r = rect((m.x - w / 2.0).round(), (m.y - 10.5).round(), w, 21.0);
        if !plate.room.grow(20.0).has(m) { continue; }
        let e = row().gap(2.0).through().kids(o.list.iter().map(|(id, rule)| {
            let (id, at, q) = (*id, o.at, Thing::Con(*id));
            let on = s.hot.as_ref() == Some(&q) || s.is_picked(&q);
            // a new one grows out of its place
            let age = if s.fresh.0.contains(&id) { ((a.clock - (s.fresh.1 - super::FRESH)) / super::POP).clamp(0.0, 1.0) as f32 } else { 1.0 };
            let k = if a.calm() { 1.0 } else { 1.0 - (1.0 - age).powi(3) };
            let d = 21.0 * (0.4 + 0.6 * k);
            let i = icon(rule.icon(), 16.0 * d / 21.0);
            let e = row().size(d, d).round(R1).justify(Put::Center);
            let e = if lit.clash.contains(&id) { e.fill(t.red_soft).ring(1.0, t.red).kid(i.inks(Tint::one(t.red))) } else if on { e.fill(t.blue_soft).ring(1.0, t.blue_line).kid(i.ink(t.blue_ink)) } else { e.fill(t.float.fade(0.92)).ring(0.5, t.line).shadow(0.0, 1.0, 3.0, rgba(0, 0, 0, 0.1)).kid(i.ink(t.ink2)) };
            let e = row().id(("mark", id.number(), o.key)).size(21.0, 21.0).justify(Put::Center).kid(e.alpha(k)).cursor(Cursor::Hand).tip(rule.holds(), "", "").click(act(move |a| { let add = a.mods.shift; a.pick_thing(Some(q.clone()), add, Some(at)); }));
            let e = points_at(e, Thing::Con(id));
            if quiet { e.through() } else { e }
        }));
        plate.set(r, e);
    }
}

// ---- beside what is picked, and what to do when something cannot be ----

fn beside(v: &mut V<'_>, s: &Session, f: &Flat, plate: &mut Plate) {
    if s.fight.is_some() { fight(v, s, f, plate); } else if s.slip.is_some() { slip(v, s, plate); } else { bar(v, s, f, plate); }
}

/// How large something gets. It is made twice for that.
fn sized(v: &mut V<'_>, most: f32, make: &dyn Fn(&mut V<'_>) -> El) -> (El, f32, f32) {
    let e = make(v);
    let (w, h) = app_ui::layout::measure(e, most, v.f);
    (make(v), w.ceil(), h.ceil())
}

/// Finds the place around `at` that covers the least.
fn clear(s: &Session, f: &Flat, plate: &Plate, at: Point2, w: f32, h: f32) -> Rect {
    const TRY: [(f32, f32, f32, f32); 13] = [(0.0, 0.0, 1.0, 1.0), (0.0, 1.0, 1.0, -1.0), (1.0, 0.0, -1.0, 1.0), (1.0, 1.0, -1.0, -1.0), (0.5, 0.0, 0.0, 1.7), (0.5, 1.0, 0.0, -1.7), (0.0, 0.0, 1.0, 2.8), (0.0, 1.0, 1.0, -2.8), (0.0, 0.5, 2.0, 0.0), (1.0, 0.5, -2.0, 0.0), (0.5, 0.0, 0.0, 5.0), (0.5, 1.0, 0.0, -5.0), (0.5, 0.0, 0.0, 7.5)];
    let (r, p) = (plate.room, f.px(at));
    let (x0, y0) = (r.x + 8.0, r.y + 8.0);
    let (x1, y1) = ((r.right() - 8.0 - w).max(x0), (r.bottom() - 8.0 - h).max(y0));
    let mut dots: Vec<(Pt, f32)> = vec![];
    let along = |a: Pt, b: Pt| (0..25).map(move |n| a.lerp(b, n as f32 / 24.0));
    for i in &s.items { if let [a, .., b] = &i.reach[..] { dots.extend(along(*a, *b).map(|p| (p, 0.9))); } }
    for g in s.sel.iter().filter_map(Thing::ent).filter_map(|e| s.sk.piece(e)) { dots.extend((0..25).map(|n| (f.px(g.at(n as f64 / 24.0).0), 0.7))); }
    let last = s.spot.get();
    let mut best: Option<(f32, usize, Rect)> = None;
    for (n, (ax, ay, dx, dy)) in TRY.into_iter().enumerate() {
        let b = rect((p.x + dx * 20.0 - w * ax).clamp(x0, x1), (p.y + dy * 20.0 - h * ay).clamp(y0, y1), w, h);
        let mut c = n as f32 * 0.6 - if n == last { 4.0 } else { 0.0 };
        if b.grow(5.0).has(p) { c += 40.0; }
        for q in plate.boxes() { let (u, k) = (q.right().min(b.right()) - q.x.max(b.x), q.bottom().min(b.bottom()) - q.y.max(b.y)); if u > -3.0 && k > -3.0 { c += 9.0 + u.min(40.0) * k.min(24.0) / 60.0; } }
        c += dots.iter().filter(|d| b.grow(4.0).has(d.0)).map(|d| d.1).sum::<f32>();
        if best.is_none_or(|q| c < q.0) { best = Some((c, n, b)); }
    }
    let (_, n, b) = best.unwrap_or((0.0, 0, rect(x0, y0, w, h)));
    s.spot.set(n);
    rect(b.x.round(), b.y.round(), w, h)
}

/// The small menu for what is picked.
fn bar(v: &mut V<'_>, s: &Session, f: &Flat, plate: &mut Plate) {
    if s.sel.is_empty() || s.holding() || s.tool.as_ref().is_some_and(|t| !t.picks()) || v.a.ring.is_some() { return; }
    let Some(last) = s.sel.last() else { return };
    let one = s.sel.len() == 1;
    let at = if one && !last.solid() { s.at } else { None }.or_else(|| centre(s, last)).unwrap_or(Point2::ZERO);
    let make = |v: &mut V<'_>| parts(v, s);
    if make(v).is_none() { return; }
    let (e, w, h) = sized(v, 900.0, &|v| make(v).unwrap_or_else(row));
    let r = clear(s, f, plate, at, w, h);
    plate.set(r, e);
}
fn parts(v: &mut V<'_>, s: &Session) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let bar = || row().size(1.0, 22.0).margin(0.0, 4.0, 0.0, 4.0).shrink(0.0).fill(t.line);
    let small_ib = |ic: &'static str, on: bool, name: Said, k: &str, does: Act| ib(t, ic, on, does).w(28.0).id(("bar", ic)).tip(name, k, "");
    let head = |e: Vec<El>| row().gap(7.0).pads(0.0, 5.0, 0.0, 9.0).h(32.0).ink(t.ink2).kids(e);
    let word = |ic: &'static str, name: Said, does: Act| row().id(("word", ic)).h(32.0).pads(0.0, 9.0, 0.0, 7.0).gap(6.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(does).kid(icon(ic, 19.0)).kid(text(name, mid()));
    let whole = |e: El, wide: bool| if wide { e.pad(4.0, 4.0).gap(2.0) } else { e.pad(3.0, 3.0).gap(1.0) }.round(10.0).floats(t).solid();
    let fine = || s.offers.iter().enumerate().filter(|(_, o)| matches!(o.how, Stand::Fine(..)));
    let bin = || small_ib("trash", false, say!("Delete"), "Del", act(|a| a.wipe(None)));
    match &s.sel[..] {
        [Thing::Ent(e)] => {
            let d = s.sk.drawn(*e)?;
            let mut l = row();
            if let Some(k) = rules::as_size(&s.sk, *e) {
                let n = rules::size_of(&s.sk, *e).map_or(N::Own("sk loose"), |c| a.size_n(c.id));
                l = l.kid(head(vec![text(sizes::kind_name(&k), body()), soft_num(a, n, "bar")])).kid(bar());
            }
            l = l.kids(fine().map(|(i, o)| small_rule(t, i, o)));
            Some(whole(l.kid(small_ib("helper", d.help, if d.help { say!("Make it a real line") } else { say!("Make it a construction line") }, "X", act(|a| a.flip_helper()))).kid(bin()), false))
        }
        [Thing::Shape(m)] => { let r = s.know.regions.list.get(s.know.shape(m)?)?; Some(whole(row().kid(head(vec![text(rules::area(r.area), body())])).kid(bar()).kid(word("extrude", say!("Extrude"), act(|a| a.pull_up()))), false)) }
        [Thing::Text(_) | Thing::Repeat(_)] => Some(whole(row().kid(word("extrude", say!("Extrude"), act(|a| a.pull_up()))).kid(bin()), false)),
        [Thing::Con(id)] => {
            let (id, c) = (*id, s.con(*id)?);
            Some(whole(if is_size(c) {
                let k = key(("bar", "text"));
                row().kid(small_ib("text", false, if c.name.is_some() { say!("Rename") } else { say!("Give it a name") }, "", act(move |a| a.name_size(id, k)))).kid(small_ib("measure", c.driven, if c.driven { say!("Let it hold") } else { say!("Let it only measure") }, "", act(move |a| a.flip_follow(id)))).kid(bin())
            } else { row().kid(head(vec![text(Rule::of(&c.kind)?.holds(), body())])).kid(bar()).kid(word("trash", say!("Take it out"), act(|a| a.wipe(None)))) }, false))
        }
        [Thing::Point(_)] => { let l: Vec<El> = fine().map(|(i, o)| small_rule(t, i, o)).collect(); (!l.is_empty()).then(|| whole(row().kids(l), false)) }
        [] | [_] => None,
        _ => { let l = rule_buttons(v, s, false); (!l.is_empty()).then(|| whole(row().kids(l), true)) }
    }
}
/// A number in the small menu or in a panel. One that nothing holds yet looks softer.
pub fn soft_num(a: &App, n: N, at: &'static str) -> El {
    let t = a.t;
    let own = matches!(n, N::Own(_));
    let mut e = a.num_as(n, at, How::Plain, None, if own { t.ink2 } else { t.ink });
    if own && e.s.paint.fill == Some(t.field) && matches!(e.s.paint.ring, Some((w, _)) if w < 1.0) { e.s.paint.fill = None; e = e.ring(1.0, t.line2).hover(t.field).hover_ink(t.ink); }
    e
}
fn tells(o: &Offer) -> Said { match o.how { Stand::Has(_) => say!("Holds already. Click to take it out."), Stand::So(_) => say!("It is so already."), Stand::No(_) => say!("Fights with something that holds already. Click to see why."), Stand::Fine(..) => Said::default() } }
fn full_name(o: &Offer) -> &Said { if o.wish.hint.is_empty() { &o.wish.name } else { &o.wish.hint } }
fn on_rule(e: El, i: usize, o: &Offer) -> El { e.tip(full_name(o), "", tells(o)).click(act(move |a| a.apply_rule(i))).enter(act(move |a| a.show_ghost(Some(i)))).leave(act(|a| a.show_ghost(None))) }
fn small_rule(t: T, i: usize, o: &Offer) -> El { on_rule(ib(t, o.wish.rule.icon(), false, nothing()).w(28.0).id(("rule", i)), i, o) }
/// All that could be true for what is picked, as pictures with words. `full` is the grid in the panel.
pub fn rule_buttons(v: &mut V<'_>, s: &Session, full: bool) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let face = |ic: &'static str, name: Said, on: bool, no: bool| {
        let e = col().align(Put::Center).gap(if full { 3.0 } else { 1.0 }).min_w(60.0).pads(if full { 9.0 } else { 5.0 }, if full { 4.0 } else { 7.0 }, if full { 7.0 } else { 4.0 }, if full { 4.0 } else { 7.0 }).round(R2).cursor(Cursor::Hand)
            .kid(icon(ic, 22.0).ink(if on { t.blue_ink } else { t.ink })).kid(if full { text(name, size(13.0)).put(Put::Center).wrap().high(1.2) } else { text(name, size(13.0)).high(1.2) });
        let e = if on { e.fill(t.blue_soft).ink(t.blue_ink) } else { e.ink(t.ink2).hover(t.hover).hover_ink(t.ink).press(t.press) };
        if no { e.alpha(0.5) } else { e }
    };
    let mut l: Vec<El> = s.offers.iter().enumerate().filter(|(_, o)| full || !matches!(o.how, Stand::So(_))).map(|(i, o)| {
        let e = face(o.wish.rule.icon(), o.wish.name.clone(), matches!(o.how, Stand::Has(_)), matches!(o.how, Stand::No(_))).id((if full { "ask" } else { "asks" }, i));
        let e = if matches!(o.how, Stand::So(_)) { e.kid(icon("check", 13.0).inks(Tint::one(t.green)).abs(None, Some(7.0), Some(18.0), None)) } else { e };
        on_rule(e, i, o)
    }).collect();
    let u = a.flat().map_or(1.0, |f| f.u);
    if let Some(k) = size_for(&s.sk, &s.sel, None, u) { let angle = sizes::is_angle(&k); l.push(face(if angle { "angle" } else { "size" }, if angle { say!("Angle") } else { say!("Distance") }, false, false).id(if full { "ask-size" } else { "asks-size" }).tip(say!("Size"), "D", "").click(act(|a| a.pencil(Some("size"))))); }
    l
}

/// Something that was asked for and cannot be: why, and the ways out.
fn fight(v: &mut V<'_>, s: &Session, f: &Flat, plate: &mut Plate) {
    let t = v.t;
    let Some(q) = &s.fight else { return };
    let make = |_: &mut V<'_>| {
        chip_box(t, 344.0).pad(13.0, 11.0).kid(marked(&say!("**{} is not possible.** {}", q.name, q.why), size(14.5), t.ink, t.red))
            .kid(row().wrap().gap(5.0).margin(7.0, 0.0, 0.0, 0.0).kids(q.ways.iter().enumerate().map(|(i, w)| { let con = Thing::Con(w.con); let e = points_at(chip(t, None, &w.say, act(move |a| a.take_exit(i))).id(("way out", i)), con); if w.hint.is_empty() { e } else { e.tip(&w.say, "", &w.hint) } })).kid(quiet_chip(t, say!("Leave it"), act(|a| { if let Some(s) = a.session_mut() { s.fight = None; } a.dirty = true; }))))
    };
    let (e, w, h) = sized(v, 344.0, &make);
    let r = clear(s, f, plate, q.at, w, h);
    plate.set(r, e);
}
/// A number that was typed and does not work stands below its size, with the nearest one that does.
fn slip(v: &mut V<'_>, s: &Session, plate: &mut Plate) {
    let t = v.t;
    let Some(q) = &s.slip else { return };
    let m = q.con.and_then(|id| s.size_item(id)).map(|i| i.at).or(s.mouse).unwrap_or(plate.room.mid());
    let best = q.con.zip(q.best).and_then(|(id, b)| Some((id, b, sizes::words(&s.con(id)?.kind, b))));
    let make = |_: &mut V<'_>| chip_box(t, 268.0).pad(11.0, 8.0).kid(marked(&say!("**{} does not work.** {}", q.say, q.why), size(14.0), t.ink, t.red))
        .maybe(best.as_ref().map(|(id, b, say)| { let (id, b) = (*id, *b); row().margin(7.0, 0.0, 0.0, 0.0).kid(chip(t, None, &say!("Use {say}"), act(move |a| a.use_size(id, b)))) }));
    let (e, w, h) = sized(v, 268.0, &make);
    let r = plate.room;
    let x = (m.x - w / 2.0).clamp(r.x + 8.0, (r.right() - w - 8.0).max(r.x + 8.0));
    let y = if m.y + 24.0 + h > r.bottom() - 8.0 { m.y - 24.0 - h } else { m.y + 24.0 };
    plate.set(rect(x.round(), y.round(), w, h), e);
}
fn chip_box(t: T, most: f32) -> El { col().max_w(most).round(R2).floats(t).solid() }
fn quiet_chip(t: T, name: impl ecad_say::Say, does: Act) -> El { row().h(28.0).pad(10.0, 0.0).round(R2).justify(Put::Center).ink(t.ink2).hover(t.hover).hover_ink(t.ink).press(t.press).cursor(Cursor::Hand).click(does).kid(text(name, size(14.0).weight(500))) }

/// What a tool snaps to stands beside the pointer, and what the first place holds on to along its guide.
fn words(v: &mut V<'_>, s: &Session, plate: &mut Plate) {
    let (a, t, r) = (v.a, v.t, plate.room);
    let Some(m) = s.mouse else { return };
    let ty = size(13.5);
    if let Some(Some(w)) = a.see_drawer(|d, c| d.guide_word(c, m, 0.0).map(|(_, w)| w)) {
        let k = v.wide(w.clone(), ty) + 10.0;
        if let Some(Some(p)) = a.see_drawer(|d, c| d.guide_word(c, m, k).map(|(p, _)| p)) { plate.els.push(row().abs(Some((p.x - r.x).round()), Some((p.y - r.y).round()), None, None).h(22.0).pad(5.0, 0.0).round(R1).fill(t.halo.fade(0.78)).through().kid(text(w, ty).ink(t.teal))); }
    }
    let Some((w, mood)) = a.pointer_word().filter(|_| r.has(m)) else { return };
    let k = v.wide(w.clone(), ty) + 16.0;
    let x = if m.x + 18.0 + k > r.right() - 6.0 { m.x - 14.0 - k } else { m.x + 18.0 };
    let (bg, ink) = match mood { Tone::Plain => (t.main.fade(0.9), t.main_ink), Tone::Bad => (t.red, if t.dark { t.main_ink } else { rgba(255, 255, 255, 1.0) }), Tone::Warn => (t.amber, if t.dark { t.main_ink } else { rgba(255, 255, 255, 1.0) }) };
    plate.els.push(row().abs(Some((x - r.x).round()), Some(((m.y + 18.0).min(r.bottom() - 34.0) - r.y).round()), None, None).h(26.0).pad(8.0, 0.0).round(R1).fill(bg).through().kid(text(w, ty.even()).ink(ink)));
}

/// The small box in which a size gets its name.
fn name_box(v: &mut V<'_>, s: &Session) -> Vec<El> {
    let t = v.t;
    let Some(b) = &s.naming else { return vec![] };
    let set = |then: Option<bool>| -> Rc<dyn Fn(String) -> Act> { Rc::new(move |w: String| act(move |a| { if let Some(b) = a.session_mut().and_then(|s| s.naming.as_mut()) { b.now = w.clone(); b.why = None; } match then { Some(keep) => a.size_named(keep), None => a.still = true } })) };
    let f = field(Field { text: b.now.clone(), hint: say!("For example width"), ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start, change: Some(set(None)), enter: Some(set(Some(true))), leave: Some(set(None)), cancel: Some(act(|a| a.size_named(false))) })
        .id("size name").h(32.0).pad(10.0, 0.0).round(R2).fill(t.field).ring(2.0, if b.why.is_some() { t.red } else { t.blue });
    let say = match &b.why { Some(w) => para(w.clone(), small(), t.red), None => para(say!("With a name it can be used in every number, like width / 2."), small(), t.ink3) };
    let cover = row().cover().solid().raw(|r, _| matches!(r, app_ui::el::Raw::Down(_)).then(|| act(|a| a.size_named(false))));
    vec![cover, col().w(268.0).pads(8.0, 10.0, 10.0, 10.0).round(R3).floats(t).solid().hang(To::Key(b.at), Side::Below, 6.0)
        .kid(text(say!("Name of this size"), bold()).ink(t.ink).margin(0.0, 0.0, 7.0, 0.0)).kid(f).kid(say.margin(6.0, 0.0, 0.0, 0.0))
        .kid(row().gap(7.0).margin(9.0, 0.0, 0.0, 0.0).kid(btn(t, None, say!("Save"), Look::Main, act(|a| a.size_named(true)))).kid(btn(t, None, say!("Cancel"), Look::Plain, act(|a| a.size_named(false)))))]
}

// ---- around the stage ----

/// The tools in the bar while something is drawn, in groups.
const GROUPS: [&[&str]; 3] = [&["line", "arc", "circle", "rect", "slot", "polygon", "ellipse", "spline", "conic", "text"], &["round", "chamfer", "trim", "extend", "split", "offset", "move", "repeat", "mirror", "edges", "bring"], &["size", "helper"]];
/// Tools that lose their name first when there is little room, so that all of them stay in sight. Their name shows on pointing.
const NAMELESS: &[&str] = &["conic", "bring", "polygon", "ellipse", "split", "extend", "slot", "text", "mirror", "repeat", "chamfer", "spline", "edges", "move", "offset", "helper", "arc", "trim", "round"];
/// The tools of a drawing stand where the tools of the part stood.
pub fn strip(v: &mut V<'_>, s: &Session, mut r: El, tool: &dyn Fn(&'static str, Said, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let (a, t) = (v.a, v.t);
    let on = s.tool.as_ref().map(Tool::id);
    // in a small window the pictures have to do
    let slim = a.size.x < 1300.0;
    let wide = |v: &mut V<'_>, id: &str| (v.wide(pencil(id).name.clone(), size(13.0)) + 12.0).max(52.0) + 1.0;
    let ids = GROUPS.concat();
    let mut need = ids.iter().map(|id| wide(v, id)).sum::<f32>() + GROUPS.len() as f32 * 13.0 + 74.0;
    let room = a.size.x - crate::app::LEFT - 16.0;
    let mut bare: Vec<&str> = vec![];
    for id in NAMELESS { if need <= room { break; } need -= wide(v, id) - 37.0; bare.push(id); }
    for (i, g) in GROUPS.iter().enumerate() {
        if i > 0 { r = r.kid(rule()); }
        for id in g.iter() {
            let q = pencil(id);
            let me = if q.id == "helper" { s.help } else { on == Some(q.id) };
            // the one in the hand is put down by the same click
            let does = act(move |a| { let same = a.session().and_then(|s| s.tool.as_ref()).is_some_and(|t| t.id() == q.id); a.pencil(if same { None } else { Some(q.id) }); });
            let e = if slim { ib_of(t, q.icon, 38.0, 23.0, me, does) } else if bare.contains(id) { ib_of(t, q.icon, 36.0, 23.0, me, does) } else { tool(q.icon, q.name.clone(), me, does) };
            let waits = super::waits(q.id, s);
            let off = waits.is_some();
            let tip = if let Some(w) = waits { w } else if q.also.is_empty() { q.say.clone() } else { q.say.clone().then(say!("Also known as {}", q.also), "\n") };
            r = r.kid(crate::kit::off(e, off).id(("draw", q.id)).tip(&q.name, q.key(), tip));
        }
    }
    let done = act(|a| a.leave_sketch(true));
    let e = if slim { row().size(46.0, 38.0).justify(Put::Center).kid(icon("check", 22.0).inks(Tint::one(t.main_ink))) } else { col().h(50.0).w(74.0).pads(2.0, 6.0, 0.0, 6.0).align(Put::Center).justify(Put::Center).kid(icon("check", 23.0).inks(Tint::one(t.main_ink))).kid(text(say!("Done"), size(13.0).weight(600)).ink(t.main_ink)) };
    r.kid(rule()).kid(e.id("sketch done").shrink(0.0).round(R2).fill(t.main).hover(if t.dark { rgba(0, 0, 0, 0.1) } else { rgba(255, 255, 255, 0.13) }).cursor(Cursor::Hand).click(done).tip(say!("Done"), "Enter", say!("Back to the part")))
}

/// One line that says what can be done next.
pub fn hint(a: &App, w: &Work, s: &Session) -> Said {
    let turned = if s.seen && w.flight.is_none() && !Flat::new(w, s.frame).straight { say!("**F6** looks straight at the drawing again.") } else { Said::default() };
    let line = match &s.tool { Some(Tool::Alter(c)) => c.how(&s.sel), Some(Tool::Draw(d)) => d.how(&a.habits), None => rest(s) };
    turned.then(line, " ")
}
fn rest(s: &Session) -> Said {
    if s.fight.is_some() { return say!("**Choose** what gives way, or **Esc** to leave everything as it was"); }
    let loose = |q: &Thing| match q { Thing::Ent(e) => s.know.state.loose.contains(e), Thing::Point(p) => s.know.state.loose_points.contains(p), _ => false };
    if let Some(q) = &s.hot {
        return match q {
            Thing::Shape(_) => say!("**Click** to pick this shape, **E** pulls it up"),
            Thing::Cons(_) => say!("**Click** the line to see each of them"),
            Thing::Repeat(_) => say!("**Drag** a copy to change the distance, **double click** it to leave it out"),
            Thing::Text(_) => say!("**Drag** the text to move it, **double click** to change its words"),
            Thing::Con(id) if s.con(*id).is_some_and(is_size) => say!("**Drag** the number to change it, the line to move it aside. **Click** to type"),
            Thing::Con(_) => say!("**Click** to pick it, **Delete** takes it away"),
            Thing::Point(PointId::ORIGIN) => say!("**Click** to pick the origin. It never moves"),
            Thing::Ent(e) if e.axis().is_some() => say!("**Click** to pick this axis. It never moves"),
            q if loose(q) => say!("**Drag** it, it is free to move. **Click** to pick it"),
            _ => say!("**Drag** it to change the size that holds it. **Click** to pick it"),
        }.into();
    }
    if s.empty() { return say!("**L** line, **C** circle, **R** rectangle. The wheel zooms, the middle button moves the view"); }
    match &s.sel[..] {
        [] => say!("**Click** to pick, **drag** to pull, drag over empty space to pick several"),
        [Thing::Repeat(_)] => say!("**E** pulls all of them up. **Double click** a copy to leave it out"),
        [Thing::Text(_)] => say!("**E** pulls the letters up. **Drag** the text to move it"),
        [q] if q.solid() => say!("**E** pulls it up. **Click** a shape to add it or take it out"),
        l if l.iter().all(Thing::solid) => say!("**E** pulls them up. **Click** a shape to add it or take it out"),
        [Thing::Con(id)] => if s.con(*id).is_some_and(is_size) { say!("**Type** to change it, **Delete** takes it away") } else { say!("**Delete** takes this constraint away") }.into(),
        [q] if q.ent().is_some_and(|e| e.axis().is_none()) => say!("**Shift click** a second thing for constraints between both. **Type** to change its size"),
        [_] => say!("**Shift click** a second thing for constraints between both"),
        _ => if s.offers.is_empty() { say!("**D** measures between them, **Esc** lets go") } else { say!("**Pick** a constraint beside them, or **D** for the distance") }.into(),
    }
}
/// What the pointer is over, for the foot of the window.
pub fn hovered(s: &Session) -> Option<Said> { let w = rules::say(&s.sk, &s.know.names, &s.know.regions.list, &s.know.keys, s.hot.as_ref()?); (!w.is_empty()).then_some(w) }

/// The ring around the pointer.
pub fn slices(a: &App) -> Vec<Slice> {
    let Some(s) = a.session() else { return vec![] };
    let one = |icon: &'static str, name: Said, does: Act| Slice { icon, name, off: false, does };
    let tool = |id: &'static str| { let q = pencil(id); Slice { off: super::waits(id, s).is_some(), ..one(q.icon, q.name.clone(), act(move |a| a.pencil(Some(id)))) } };
    let done = || one("check", say!("Done"), act(|a| a.leave_sketch(true)));
    if s.tool.is_some() { return vec![tool("line"), tool("circle"), tool("rect"), tool("size"), one("check", say!("Put it down"), act(|a| a.pencil(None))), tool("trim"), tool("round"), tool("arc")]; }
    if s.sel.iter().filter_map(Thing::ent).any(|e| s.sk.drawn(e).is_some()) {
        return vec![tool("size"), tool("move"), tool("mirror"), one("helper", say!("Construction"), act(|a| a.flip_helper())), one("trash", say!("Delete"), act(|a| a.wipe(None))), tool("trim"), tool("round"), done()];
    }
    vec![tool("line"), tool("circle"), tool("rect"), tool("size"), done(), Slice { off: s.know.regions.list.is_empty(), ..one("extrude", say!("Extrude"), act(|a| a.pull_up())) }, tool("trim"), tool("round")]
}

impl App {
    /// While the pointer rests on a rule, the drawing shows what it would make of it.
    pub fn show_ghost(&mut self, i: Option<usize>) {
        let Some(s) = self.session_mut() else { return };
        s.ghost = i.and_then(|i| s.offers.get(i)).and_then(|o| if let Stand::Fine(sk, _) = &o.how { Some(sk.clone()) } else { None });
        self.dirty = true;
    }
    /// The nearest number that works, instead of the one that was typed.
    pub fn use_size(&mut self, id: ConId, v: f64) { if let Some(s) = self.session_mut() { s.slip = None; } if let Err(e) = self.sk_set(id, v, true) { self.tell(&e, None); } }
    /// How the pointer looks over a drawing.
    pub fn sketch_cursor(&self) -> Cursor {
        let Some(s) = self.session() else { return Cursor::Arrow };
        match (&s.hand, &s.hot) {
            _ if s.tool.as_ref().is_some_and(|t| !t.picks()) => Cursor::Cross,
            (Hand::SizeLine(_) | Hand::Carry(_) | Hand::Lever(_), _) => Cursor::Grabbing,
            (Hand::Window { .. }, _) => Cursor::Cross,
            (_, Some(Thing::Con(_))) => Cursor::Move,
            (_, Some(_)) => Cursor::Hand,
            _ => Cursor::Arrow,
        }
    }
}

#[cfg(test)]
mod tests {
    /// Every tool of the strip is one of the list, and none is forgotten.
    #[test]
    fn the_strip_holds_every_pencil() {
        let l = super::GROUPS.concat();
        assert_eq!(l.len(), crate::sketch::DRAW.len());
        for id in l { assert_eq!(super::pencil(id).id, id); }
    }
}

//! Furniture and boxes at the desk: the cards of cabinets, boxes, joints and edge bands, the boards among what is cut, and their files for the
//! drill, the mill and the laser.
use crate::app::App;
use crate::kit::*;
use crate::num::doc;
use crate::theme::*;
use crate::tools::Tool;
use crate::view::V;
use crate::view::marks::{Ink, Plate};
use crate::view::tool::{big, set, small_num};
use crate::work::{Sel, Work};
use app_doc::Step;
use app_doc::materials::{Group, material};
use app_doc::names::{Body, Face};
use app_doc::steps::{Does, Key, Num};
use app_doc::wood::{Banding, Bind, Bond, Cabinet, Chest, Doors, Floor, Grain, Joinery, Lid, Odd, Rear};
use app_engine::boards::{self, Boards, Panel, Row, Side};
use app_engine::cuts::mm;
use app_engine::metal::Bit;
use app_paper::{Bent, lines_dxf};
use app_sketch::Piece;
use app_ui::el::{Cursor, Put, Side as Beside, To, col, draw, row, text};
use app_ui::geom::{Color, Pt, pt, rect};
use ecad_say::{Said, Say, say, word};
use kern_math::{Vec2, Vec3};
use kern_occt::show::Sits;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The joints, what each is called, and what it is good for.
const BINDS: [(Bind, Said, Said); 6] = [
    (Bind::Dowel, say!("Dowels"), say!("Round pegs, glued in. Nothing shows outside")),
    (Bind::Screw, say!("Screws"), say!("Strong, and can be taken apart. Made for chipboard")),
    (Bind::Finger, say!("Fingers"), say!("Square tabs that go through. Made for a laser or a mill")),
    (Bind::Dovetail, say!("Dovetails"), say!("Slanted tabs that hold a pull. Mostly for drawers")),
    (Bind::Groove, say!("Groove"), say!("One board sits in a groove of the other")),
    (Bind::Glue, say!("Only glued"), say!("Nothing is drilled or cut")),
];
fn called(b: &Bind) -> Said { BINDS.iter().find(|q| q.0 == *b).map_or(Said::default(), |q| q.1.clone()) }
/// What furniture and boxes are mostly made of.
const STUFFS: [&str; 7] = ["plywood", "chipboard", "mdf", "beech", "pine", "wood", "pmma"];

/// The boards of a state of the part.
pub type Sawn = std::cell::RefCell<Option<(u64, Rc<Boards>)>>;

fn bond_of(d: &mut Does) -> Option<&mut Bond> { match d { Does::Cabinet(c) => Some(&mut c.bond), Does::Chest(c) => Some(&mut c.bond), Does::Joinery(j) => Some(&mut j.bond), _ => None } }
fn is_ready(d: &Does) -> bool { matches!(d, Does::Cabinet(_) | Does::Chest(_)) }
/// Something of wood is made here.
pub fn is_wood(d: &Does) -> bool { is_ready(d) || matches!(d, Does::Joinery(_) | Does::Banding(_)) }

impl Work {
    /// Boards, by how they were made or by what they are made of.
    pub fn planks(&self) -> Vec<Body> {
        let known = |b: Body| self.built.as_ref().is_some_and(|q| q.boards.contains_key(&b));
        self.shown.iter().filter(|s| !s.solid.body.sheet).map(|s| s.solid.id).filter(|b| known(*b) || material(self.part.material_of(*b)).group == Group::Wood).collect()
    }
    /// The name of a board of a cabinet or a box. Copies of it have the same one.
    pub fn board_name(&self, b: Body) -> Option<Said> {
        let q = self.built.as_ref()?.boards.get(&b)?;
        self.part.step(q.of.0).is_some_and(|s| is_ready(&s.does)).then(|| q.name.clone())
    }
    /// All boards as they are made. Reading them takes a moment, so it is done once for every state of the part.
    pub fn sawn(&self) -> Rc<Boards> {
        if let Some((n, l)) = &*self.sawn.borrow() && *n == self.have { return l.clone(); }
        let l = Rc::new(self.built.as_ref().map_or_else(Boards::default, |b| boards::list(&self.part, b)));
        *self.sawn.borrow_mut() = Some((self.have, l.clone()));
        l
    }
    /// How a body of wood lies as a board, and whether its grain counts on the sheet. `flip` is the other hand of it.
    pub fn wood_of(&self, b: Body, flip: bool) -> Option<(app_wood::Board, bool)> {
        let m = material(self.part.material_of(b));
        let q = self.built.as_ref()?;
        if m.group != Group::Wood && !q.boards.contains_key(&b) { return None; }
        let f = boards::board(&self.part, q, b)?;
        Some((if flip { boards::mirrored(&f)? } else { f }, self.part.look(b).grain != Grain::None && m.care == app_doc::materials::Care::Grain))
    }
    /// The narrow sides of a board that could get a band, each with the way it looks.
    fn edges_of_board(&self, b: Body) -> Vec<(Face, Vec3)> {
        let Some((s, f)) = self.shown.iter().find(|s| s.solid.id == b).zip(self.built.as_ref().and_then(|q| boards::board(&self.part, q, b))) else { return vec![] };
        let ends = [(-f.frame.x(), 0.0), (f.frame.x(), f.l), (-f.frame.y(), 0.0), (f.frame.y(), f.w)];
        s.seen.faces.iter().zip(s.solid.faces.iter()).filter_map(|(q, name)| { let Sits::Plane { o, n } = q.sits else { return None }; let p = f.frame.to_local(o); ends.iter().enumerate().find(|(i, (d, at))| n.dot(*d) > 1.0 - 1e-6 && ((if *i < 2 { p.x } else { p.y }) - at).abs() < 1e-3).map(|_| (*name, n)) }).collect()
    }
    /// Puts something into a field of these tools.
    pub fn put_wood(&self, d: &mut Does, s: &Sel) -> Option<()> {
        match d {
            Does::Cabinet(Cabinet { on, .. }) | Does::Chest(Chest { on, .. }) => *on = self.on_of(s)?,
            Does::Joinery(j) => { let b = self.body_of(s)?; if let Some(i) = j.bodies.iter().position(|q| *q == b) { j.bodies.remove(i); j.odd.retain(|o| o.a != b && o.b != b); } else { j.bodies.push(b); } }
            Does::Banding(q) => { let Sel::Face(f) = s else { return None }; if let Some(i) = q.faces.iter().position(|x| x == f) { q.faces.remove(i); } else { if !self.edges_of_board(self.body_of(s)?).iter().any(|r| r.0 == *f) { return None; } q.faces.push(*f); } }
            _ => return None,
        }
        Some(())
    }
    /// How a field of these tools is filled, in words.
    pub fn holds_wood(&self, d: &Does) -> Option<Said> {
        match d {
            Does::Joinery(j) => match &j.bodies[..] { [] => None, l if l.len() < 3 => Some(Said::join(l.iter().map(|b| self.body_name(*b)), ", ")), l => Some(say!("{n} board|{n} boards", n = l.len())) },
            Does::Banding(q) => (!q.faces.is_empty()).then(|| say!("{n} edge|{n} edges", n = q.faces.len())),
            _ => None,
        }
    }
    /// Where two boards meet that the joints in hand hold together.
    fn meets(&self) -> &[(Body, Body, Vec3, app_wood::Bind)] { self.tool.as_ref().filter(|t| t.id == "joinery").and_then(|t| self.built.as_ref()?.step(t.step?)).map_or(&[], |d| &d.did.meets) }
    fn meet_at(&self, p: Pt) -> Option<usize> { self.meets().iter().enumerate().map(|(i, m)| ((self.seen_at(m.2) - p).len(), i)).filter(|x| x.0 < 11.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1) }
}

/// What a tool for wood begins with.
pub fn begin(a: &App, id: &str, bodies: &[Body], faces: &[Face]) -> Result<Does, Said> {
    let Some(w) = a.work() else { return Err(Said::default()) };
    Ok(match id {
        "cabinet" => Does::Cabinet(a.last.cabinet.clone()),
        "chest" => Does::Chest(a.last.chest.clone()),
        "joinery" => {
            if w.shown.len() < 2 { return Err(say!("A joint needs two boards. Draw them as bodies of their own, or begin with a cabinet or a box")); }
            // what is picked, or all boards, or simply everything
            let all = w.planks();
            let bodies = if bodies.len() > 1 { bodies.to_vec() } else if all.len() > 1 { all } else { w.bodies() };
            Does::Joinery(Joinery { bodies, bond: a.last.bond.clone(), odd: vec![] })
        }
        _ => Does::Banding(Banding { faces: faces.iter().filter(|f| w.body_of(&Sel::Face(**f)).is_some_and(|b| w.edges_of_board(b).iter().any(|r| r.0 == **f))).copied().collect(), t: Num::from(a.last.band) }),
    })
}
/// What the next one begins with: the numbers, without the words that belong to this part.
pub fn keep(last: &mut crate::tools::Last, d: &Does, v: &dyn Fn(&Num) -> f64) {
    let n = |x: &Num| Num::from(v(x));
    let some = |x: &Option<Num>| x.as_ref().map(&n);
    let bond = |b: &Bond| Bond { how: b.how.clone(), play: n(&b.play), mill: n(&b.mill), d: some(&b.d), long: some(&b.long), end: some(&b.end), step: some(&b.step), wide: some(&b.wide), deep: some(&b.deep), stop: n(&b.stop) };
    match d {
        Does::Cabinet(c) => last.cabinet = Cabinet { on: app_doc::steps::On::Top, x: 0.0.into(), y: 0.0.into(), w: n(&c.w), h: n(&c.h), l: n(&c.l), t: n(&c.t), thin: n(&c.thin), side: n(&c.side), bond: bond(&c.bond), base: n(&c.base), cols: n(&c.cols), shelves: n(&c.shelves), drawers: n(&c.drawers), front: n(&c.front), grip: n(&c.grip), band: n(&c.band), ..c.clone() },
        Does::Chest(c) => last.chest = Chest { on: app_doc::steps::On::Top, x: 0.0.into(), y: 0.0.into(), w: n(&c.w), h: n(&c.h), l: n(&c.l), t: n(&c.t), thin: n(&c.thin), bond: bond(&c.bond), nx: n(&c.nx), ny: n(&c.ny), ..c.clone() },
        Does::Joinery(j) => last.bond = bond(&j.bond),
        Does::Banding(b) => last.band = v(&b.t),
        _ => {}
    }
}

impl App {
    /// A click on the mark of a joint goes on to what else could hold it.
    pub fn joint_click(&mut self, p: Pt) -> bool {
        let Some(w) = self.work() else { return false };
        let Some((a, b, at, how)) = w.meet_at(p).map(|i| w.meets()[i].clone()) else { return false };
        let at = w.seen_at(at);
        let Some(Does::Joinery(j)) = self.tool_step().map(|s| &s.does) else { return false };
        let own = j.odd.iter().any(|o| (o.a, o.b) == (a, b));
        let now = from(how);
        let mut l: Vec<Entry> = BINDS.iter().map(|(k, name, say)| { let on = *k == now; let k = k.clone(); entry(None, name.clone(), set(move |d| if let Does::Joinery(j) = d { j.odd.retain(|o| (o.a, o.b) != (a, b)); if j.bond.how != k { j.odd.push(Odd { a, b, how: k.clone() }); } })).hint(say.clone()).on(on) }).collect();
        if own { l.push(divider()); l.push(entry(None, say!("Like the others"), set(move |d| if let Does::Joinery(j) = d { j.odd.retain(|o| (o.a, o.b) != (a, b)); }))); }
        self.open_menu(To::Box(rect(at.x, at.y, 1.0, 1.0)), Beside::Below, l);
        true
    }
    fn bind_menu(&mut self, k: u64) {
        let now = self.tool_step().map(|s| s.does.clone()).as_mut().and_then(bond_of).map(|b| b.how.clone());
        let l = BINDS.iter().map(|(b, name, say)| { let on = now.as_ref() == Some(b); let b = b.clone(); entry(None, name.clone(), set(move |d| if let Some(q) = bond_of(d) { if q.how != b { (q.d, q.long, q.wide, q.deep) = (None, None, None, None); } q.how = b.clone(); })).hint(say.clone()).on(on) }).collect();
        self.open_menu(To::Key(k), Beside::BelowEnd, l);
    }
    fn planks_menu(&mut self, k: u64) {
        let now = match self.tool_step().map(|s| &s.does) { Some(Does::Cabinet(c)) => c.stuff.clone(), Some(Does::Chest(c)) => c.stuff.clone(), _ => return };
        let l = STUFFS.iter().map(|m| entry(None, Said::known(material(m).name), set(move |d| match d { Does::Cabinet(c) => c.stuff = (*m).into(), Does::Chest(c) => c.stuff = (*m).into(), _ => {} })).swatch(crate::work::swatch(m)).on(now == *m)).collect();
        self.open_menu(To::Key(k), Beside::BelowEnd, l);
    }
    /// Which way the grain of these boards goes.
    pub fn set_grain(&mut self, of: &[Body], g: &Grain) {
        let of = of.to_vec();
        let g = g.clone();
        self.change(false, move |p| { for b in &of { let mut l = p.look(*b); l.grain = g.clone(); p.set_look(*b, l); } Ok(()) }).ok();
    }
}
fn from(b: app_wood::Bind) -> Bind { match b { app_wood::Bind::Dowel => Bind::Dowel, app_wood::Bind::Screw => Bind::Screw, app_wood::Bind::Finger => Bind::Finger, app_wood::Bind::Groove => Bind::Groove, app_wood::Bind::Dovetail => Bind::Dovetail, app_wood::Bind::Glue => Bind::Glue } }
fn into(b: &Bind) -> app_wood::Bind { match b { Bind::Dowel => app_wood::Bind::Dowel, Bind::Screw => app_wood::Bind::Screw, Bind::Finger => app_wood::Bind::Finger, Bind::Groove => app_wood::Bind::Groove, Bind::Dovetail => app_wood::Bind::Dovetail, Bind::Glue => app_wood::Bind::Glue } }

// ---- on the stage ----

pub fn overlay(v: &mut V<'_>, plate: &mut Plate, w: &Work, tool: &Tool) {
    let (a, t) = (v.a, v.t);
    if let ("edgeband", Some(Does::Banding(q))) = (tool.id, a.tool_step().map(|s| &s.does)) {
        // the edges that get one, drawn around as the band lies there
        for s in &w.shown { for (i, _) in s.solid.faces.iter().enumerate().filter(|f| q.faces.contains(f.1)) { for e in s.seen.mesh.edges.iter().filter(|e| e.faces.contains(&(i as u32))) { plate.line(e.pts.iter().map(|p| w.seen_at(*p)).collect(), 2.5, t.orange, false); } } }
    }
    if tool.id != "joinery" { return; }
    let hot = a.at.and_then(|p| w.meet_at(p));
    let odd = match a.tool_step().map(|s| &s.does) { Some(Does::Joinery(j)) => &j.odd[..], _ => &[] };
    for (i, m) in w.meets().iter().enumerate() {
        let (p, r) = (w.seen_at(m.2), if hot == Some(i) { 6.5 } else { 4.5 });
        plate.inks.push(Ink::Dot(p, r + 1.5, t.halo));
        plate.inks.push(Ink::Dot(p, r, if odd.iter().any(|o| (o.a, o.b) == (m.0, m.1)) { t.orange } else { t.blue }));
    }
    if let Some(i) = hot && let Some(p) = a.at { let m = &w.meets()[i]; crate::view::stage::tag(v, plate, p + pt(20.0, 24.0), say!("{}: {} on {}", called(&from(m.3)), w.body_name(m.0), w.body_name(m.1))); }
}
/// What the bar at the bottom says.
pub fn hint(id: &str) -> Option<Said> {
    Some(match id {
        "cabinet" | "chest" => say!("Change the three sizes, and every board follows. **Click** a flat face or a plane to stand it there, **Enter** when done"),
        "joinery" => say!("**Click** a dot to choose another joint there, a board to add it or to leave it out, **Enter** when done"),
        "edgeband" => say!("**Click** the narrow sides of boards that get a band, **Enter** when done"),
        _ => return None,
    })
}
pub fn asks(id: &str) -> Option<&'static str> { Some(match id { "joinery" => word!("Click boards that touch each other"), "edgeband" => word!("Click the narrow side of a board"), _ => return None }) }

// ---- the cards ----

fn says(t: T, s: impl Say) -> El { para(s, size(14.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0) }
fn pair(t: T, name: Said, e: El) -> El { row().min_h(38.0).gap(8.0).justify(Put::Between).kid(line(name, body(), t.ink2)).kid(e) }
/// What it is made of.
fn stuff(t: T, now: &str) -> El { pair(t, say!("Material"), select(t, "wood-stuff", Some(crate::work::swatch(now)), Said::known(material(now).name), 30.0, App::planks_menu).max_w(196.0)) }

/// The joint and its numbers. What nobody gave a number for says what it takes by itself, and a click makes it one of its own.
fn bond(v: &V<'_>, w: &Work, s: &Step, b: &Bond, t1: f64, name: Said) -> El {
    let t = v.t;
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let mut e = section(t, false).kid(head(t, name)).kid(pair(t, say!("Held by"), select(t, "wood-bind", None, called(&b.how), 30.0, App::bind_menu).max_w(196.0)));
    e = e.maybe(BINDS.iter().find(|q| q.0 == b.how).map(|q| says(t, q.2.clone().sentence()).margin(0.0, 0.0, 4.0, 0.0)));
    let like = app_wood::usual(into(&b.how), t1, t1);
    let own = |k: &'static str, now: &Option<Num>, usual: f64, put: fn(&mut Bond) -> &mut Option<Num>| -> El {
        let name = match (k, &b.how) { ("wide", Bind::Dovetail) => say!("Tail width"), _ => s.about(Key::new(k)).0 };
        if now.is_some() { row().gap(4.0).kid(small_num(v, name, n(k)).grow(1.0)).kid(ib_small(t, "undo", false, set(move |d| if let Some(b) = bond_of(d) { *put(b) = None; })).tip(say!("As usual again"), "", "")) }
        else { kv(t, name, link(t, say!("{}, as usual", mm(usual)), set(move |d| if let Some(b) = bond_of(d) { *put(b) = Some(Num::from((usual * 100.0).round() / 100.0)); }))) }
    };
    match b.how {
        Bind::Dowel | Bind::Screw => e = e.kid(own("d", &b.d, like.d, |b| &mut b.d)).kid(own("long", &b.long, like.long, |b| &mut b.long)).kid(own("end", &b.end, like.end, |b| &mut b.end)).kid(own("step", &b.step, like.step, |b| &mut b.step)),
        Bind::Finger | Bind::Dovetail => e = e.kid(own("wide", &b.wide, like.wide, |b| &mut b.wide)),
        Bind::Groove => e = e.kid(own("deep", &b.deep, like.deep, |b| &mut b.deep)).kid(small_num(v, say!("Ends before the edge"), n("stop"))),
        Bind::Glue => {}
    }
    if b.has("play") { e = e.kid(small_num(v, say!("Play"), n("play"))); }
    if b.has("mill") {
        e = e.kid(small_num(v, say!("Mill that cuts it"), n("mill"))).kid(says(t, if w.vals.num(&b.mill).unwrap_or(0.0) > 0.0 { say!("The corners get a round notch, so that a square tab goes in.") } else { say!("0 for a laser or a saw. A mill leaves round corners; with its size here they get room.") }));
    }
    e
}
/// What came of it, and the way to the list.
fn outcome(v: &V<'_>, w: &Work, id: u32) -> Option<El> {
    let t = v.t;
    if w.have != w.no { return None; }
    let q = w.built.as_ref()?;
    let n = q.boards.values().filter(|b| b.of.0 == id).count();
    if n == 0 { return None; }
    let mut e = section(t, false).pads(8.0, 16.0, 10.0, 16.0).kid(kv(t, say!("Boards"), value(t, n.to_string())));
    for f in q.fits.get(&id).map_or(&[][..], |f| &f.1) { e = e.kid(kv(t, f.name.clone(), value(t, f.n.to_string()))); }
    Some(e.kid(says(t, say!("With OK it is made. Sizes, holes and files then stand in the Cut list."))))
}

pub fn cabinet(v: &V<'_>, w: &Work, s: &Step, c: &Cabinet, on: El) -> El {
    let t = v.t;
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let num = |k: &'static str| small_num(v, s.about(Key::new(k)).0, n(k));
    let is = |x: &Num| w.vals.num(x).unwrap_or(0.0);
    let (drawers, back) = (is(&c.drawers) >= 1.0, c.rear != Rear::None);
    let e = section(t, true).kid(big(v, say!("Width"), n("w"), None)).kid(big(v, say!("Height"), n("h"), None)).kid(big(v, say!("Depth"), n("l"), None)).kid(stuff(t, &c.stuff)).kid(num("t"));
    let d = |name: Said, q: Doors| { let on = c.doors == q; (None, name, on, set(move |d| if let Does::Cabinet(c) = d { c.doors = q.clone(); })) };
    let mut e2 = section(t, false).kid(head(t, say!("Inside"))).kid(num("cols")).kid(num("shelves")).kid(num("drawers"));
    if is(&c.shelves) >= 1.0 {
        let (fixed, rows) = (c.fixed, c.rows);
        e2 = e2.kid(switch(t, say!("Shelves can be moved"), !fixed, set(move |d| if let Does::Cabinet(c) = d { c.fixed = !fixed; })));
        if !fixed { e2 = e2.kid(switch(t, say!("Holes all the way up"), rows, set(move |d| if let Does::Cabinet(c) = d { c.rows = !rows; })).tip(say!("Holes all the way up"), "", say!("A hole every 32 mm, so that a shelf fits anywhere. Without it there are a few around each shelf"))); }
    }
    e2 = e2.kid(label(t, say!("Doors"))).kid(seg(t, "doors", true, vec![d(say!("Auto"), Doors::Auto), d(say!("None"), Doors::None), d(say!("One"), Doors::One), d(say!("Two"), Doors::Two)]));
    if c.doors == Doors::Auto { e2 = e2.kid(says(t, if is(&c.w) > 600.0 { say!("Two, as it is wider than 600 mm.") } else { say!("One, as it is not wider than 600 mm.") })); }
    if drawers { e2 = e2.kid(num("side").margin(6.0, 0.0, 0.0, 0.0)); if c.doors != Doors::None { e2 = e2.kid(num("front")); } }
    if drawers || c.doors != Doors::None { e2 = e2.kid(num("grip")).kid(says(t, say!("0 drills no holes for handles."))); }
    let r = |name: Said, q: Rear| { let on = c.rear == q; (None, name, on, set(move |d| if let Does::Cabinet(c) = d { c.rear = q.clone(); })) };
    let e3 = section(t, false).kid(head(t, say!("Back, base and edges"))).kid(seg(t, "rear", true, vec![r(say!("In a groove"), Rear::Groove), r(say!("Screwed on"), Rear::On), r(say!("No back"), Rear::None)])).kid(col().h(4.0)).maybe((back || drawers).then(|| num("thin"))).kid(num("base")).kid(num("band"))
        .maybe((!back).then(|| note(t, Mood::Warn, say!("Without a back nothing keeps it from leaning sideways"), vec![]).margin(6.0, 0.0, 0.0, 0.0)));
    let e4 = section(t, false).kid(head(t, say!("Where it stands"))).kid(on).kid(num("x")).kid(num("y"));
    col().kid(e).kid(e2).kid(e3).kid(bond(v, w, s, &c.bond, is(&c.t), say!("Joints"))).maybe(outcome(v, w, s.id)).kid(e4)
}

/// Boxes to begin with. The sizes stay as they are.
fn ready(c: &mut Chest, i: usize) {
    let how = |how: Bind, play: f64| Bond { how, play: play.into(), ..Bond::default() };
    match i {
        0 => { (c.stuff, c.t, c.thin) = ("plywood".into(), 6.0.into(), 6.0.into()); (c.bond, c.floor) = (how(Bind::Finger, 0.1), Floor::Same); }
        1 => { (c.stuff, c.t, c.thin) = ("plywood".into(), 12.0.into(), 8.0.into()); (c.bond, c.floor, c.lid) = (how(Bind::Dowel, 0.2), Floor::Groove, Lid::None); }
        _ => { (c.stuff, c.t, c.thin) = ("beech".into(), 18.0.into(), 8.0.into()); (c.bond, c.floor) = (how(Bind::Dovetail, 0.1), Floor::Groove); }
    }
}
pub fn chest(v: &V<'_>, w: &Work, s: &Step, c: &Chest, on: El) -> El {
    let t = v.t;
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let num = |k: &'static str| small_num(v, s.about(Key::new(k)).0, n(k));
    let is = |x: &Num| w.vals.num(x).unwrap_or(0.0);
    let kind = match (&c.bond.how, &c.floor) { (Bind::Finger, Floor::Same) => 0, (Bind::Dowel, Floor::Groove) => 1, (Bind::Dovetail, _) => 2, _ => 3 };
    let b = |name: Said, i: usize| (None, name, kind == i, set(move |d| if let Does::Chest(c) = d && kind != i { ready(c, i); }));
    let side = |name: Said, q: bool| (None, name, c.inside == q, set(move |d| if let Does::Chest(c) = d { c.inside = q; }));
    let e = section(t, true).kid(seg(t, "chest-kind", true, vec![b(say!("Laser cut"), 0), b(say!("Drawer"), 1), b(say!("Dovetailed"), 2)]))
        .kid(big(v, say!("Width"), n("w"), None).margin(6.0, 0.0, 0.0, 0.0)).kid(big(v, say!("Depth"), n("l"), None)).kid(big(v, say!("Height"), n("h"), None))
        .kid(seg(t, "inside", true, vec![side(say!("Outside sizes"), false), side(say!("Room inside"), true)]).margin(4.0, 0.0, 4.0, 0.0)).kid(stuff(t, &c.stuff)).kid(num("t"));
    let f = |name: Said, q: Floor| { let on = c.floor == q; (None, name, on, set(move |d| if let Does::Chest(c) = d { c.floor = q.clone(); })) };
    let l = |name: Said, q: Lid| { let on = c.lid == q; (None, name, on, set(move |d| if let Does::Chest(c) = d { c.lid = q.clone(); })) };
    let mut e2 = section(t, false).kid(label(t, say!("Bottom"))).kid(seg(t, "floor", true, vec![f(say!("Like the sides"), Floor::Same), f(say!("In a groove"), Floor::Groove), f(say!("None"), Floor::None)]));
    if c.floor == Floor::Groove { e2 = e2.kid(num("thin").margin(4.0, 0.0, 0.0, 0.0)); }
    e2 = e2.kid(label(t, say!("Lid"))).kid(seg(t, "lid", true, vec![l(say!("Open"), Lid::None), l(say!("Laid on"), Lid::Loose), l(say!("Shut"), Lid::Shut)])).kid(label(t, say!("Compartments"))).kid(small_num(v, say!("From left to right"), n("nx"))).kid(small_num(v, say!("From front to back"), n("ny")));
    let e4 = section(t, false).kid(head(t, say!("Where it stands"))).kid(on).kid(num("x")).kid(num("y"));
    col().kid(e).kid(e2).kid(bond(v, w, s, &c.bond, is(&c.t), say!("Joints"))).maybe(outcome(v, w, s.id)).kid(e4)
}

pub fn joinery(v: &V<'_>, w: &Work, s: &Step, j: &Joinery, of: El) -> El {
    let t = v.t;
    let thick = w.built.as_ref().and_then(|q| j.bodies.iter().filter_map(|b| q.boards.get(b)).map(|b| b.t).next()).unwrap_or(18.0);
    let n = w.meets().len();
    let rest: Vec<Body> = w.planks().into_iter().filter(|b| !j.bodies.contains(b)).collect();
    let many = rest.len();
    let mut e = section(t, true).kid(of);
    if many > 0 { e = e.kid(row().margin(6.0, 0.0, 2.0, 0.0).kid(chip(t, None, say!("Add {n} more board|Add {n} more boards", n = many), set(move |d| if let Does::Joinery(j) = d { j.bodies.extend(&rest); })))); }
    if n > 0 { e = e.kid(says(t, if n == 1 { say!("They meet in one place. Click its dot to choose another joint there.") } else { say!("They meet in {n} places. Click a dot to choose another joint there.") })); }
    if !j.odd.is_empty() { e = e.kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(link(t, say!("{n} joint of its own. Make them alike|{n} joints of their own. Make them alike", n = j.odd.len()), set(|d| if let Does::Joinery(j) = d { j.odd.clear(); })))); }
    col().kid(e).kid(bond(v, w, s, &j.bond, thick, say!("Joints")))
}

pub fn banding(v: &V<'_>, w: &Work, s: &Step, b: &Banding, of: El) -> El {
    let t = v.t;
    let mut on: Vec<Body> = vec![];
    for f in &b.faces { if let Some(k) = w.body_of(&Sel::Face(*f)) && !on.contains(&k) { on.push(k); } }
    let of_these: Vec<Face> = on.iter().flat_map(|k| w.edges_of_board(*k)).map(|f| f.0).filter(|f| !b.faces.contains(f)).collect();
    let n = of_these.len();
    let all = (n > 0).then(|| chip(t, None, if on.len() == 1 { say!("All around this board") } else { say!("All around these boards") }, set(move |d| if let Does::Banding(q) = d { q.faces.extend(&of_these); })));
    // all edges that look the same way as the first one, as the fronts of shelves do
    let way = b.faces.first().and_then(|f| w.body_of(&Sel::Face(*f)).and_then(|k| w.edges_of_board(k).into_iter().find(|r| r.0 == *f))).map(|r| r.1);
    let same: Vec<Face> = way.map_or(vec![], |d| w.planks().into_iter().flat_map(|k| w.edges_of_board(k)).filter(|r| r.1.dot(d) > 1.0 - 1e-6 && !b.faces.contains(&r.0)).map(|r| r.0).collect());
    let like = (!same.is_empty()).then(|| chip(t, None, say!("All that look this way"), set(move |d| if let Does::Banding(q) = d { q.faces.extend(&same); })));
    section(t, true).kid(of).kid(row().wrap().gap(6.0).margin(6.0, 0.0, 2.0, 0.0).maybe(all).maybe(like)).kid(big(v, say!("Thickness"), doc(s.id, Key::new("t")), None))
        .kid(says(t, say!("The finished size stays. The board is cut smaller by the band, and the cut list says both.")))
}

/// How the grain of a board runs, in the panel of a body.
pub fn grain_row(t: T, w: &Work, b: Body) -> Option<El> {
    if !w.planks().contains(&b) { return None; }
    let now = w.part.look(b).grain;
    let c = |name: Said, g: Grain| { let on = now == g; (None, name, on, act(move |a: &mut App| a.set_grain(&[b], &g))) };
    Some(col().kid(label(t, say!("Grain"))).kid(seg(t, "grain", true, vec![c(say!("Auto"), Grain::Auto), c(say!("Along"), Grain::Long), c(say!("Across"), Grain::Wide), c(say!("Any way"), Grain::None)])).margin(0.0, 0.0, 6.0, 0.0))
}

// ---- what is cut ----

/// What the page with the cut list shows of a board: its outline, what goes through, what is drilled and milled.
fn drawn(t: T, p: &Panel, big: bool) -> El {
    let lines: Vec<Vec<Vec2>> = std::iter::once(&p.outline).chain(&p.openings).map(|l| app_engine::metal::points(l, 0.1)).collect();
    let pockets: Vec<(Vec<Vec2>, bool)> = p.pockets.iter().map(|q| (app_engine::metal::points(&q.line, 0.1), q.side == Side::Under)).collect();
    let holes: Vec<(Vec2, f64, bool)> = p.holes.iter().filter(|h| matches!(h.side, Side::Top | Side::Under)).map(|h| (h.at, h.d, h.side == Side::Under)).collect();
    let edge: Vec<(u8, f64, f64)> = p.holes.iter().filter_map(|h| if let Side::Edge(e) = h.side { Some((e, h.at.x, h.deep.unwrap_or(0.0))) } else { None }).collect();
    let (l, w, band) = (p.l as f32, p.w as f32, p.band);
    draw(move |b, n| {
        let pad = if big { 10.0 } else { 2.0 };
        let k = ((n.r.w - 2.0 * pad) / l).min((n.r.h - 2.0 * pad) / w);
        let (x0, y0) = (n.r.mid().x - l * k / 2.0, n.r.mid().y + w * k / 2.0);
        let at = |p: Vec2| pt(x0 + p.x as f32 * k, y0 - p.y as f32 * k);
        let ring = |b: &mut app_ui::scene::Brush, r: &[Vec2], wide: f32, c: Color| { let mut q: Vec<Pt> = r.iter().map(|p| at(*p)).collect(); if let Some(f) = q.first().copied() { q.push(f); } b.lines(&q, wide, c); };
        for (r, under) in &pockets { ring(b, r, 1.0, if *under { t.ink3 } else { t.teal }); }
        for r in &lines { ring(b, r, 1.5, t.ink2); }
        for (e, s, deep) in &edge { let (s, d) = (*s, *deep); let (p, q) = match e { 0 => (Vec2::new(0.0, s), Vec2::new(d, s)), 1 => (Vec2::new(f64::from(l), s), Vec2::new(f64::from(l) - d, s)), 2 => (Vec2::new(s, 0.0), Vec2::new(s, d)), _ => (Vec2::new(s, f64::from(w)), Vec2::new(s, f64::from(w) - d)) }; b.line(at(p), at(q), if big { 2.0 } else { 1.0 }, t.orange); }
        for (c, d, under) in &holes { let r = (*d as f32 * k / 2.0).max(if big { 1.5 } else { 0.9 }); if *under { b.disc(at(*c), r, Color::NONE, 1.0, t.ink3); } else { b.disc(at(*c), r, t.blue, 0.0, Color::NONE); } }
        // the bands lie outside along their edges
        let (lo, hi) = (at(Vec2::ZERO), at(Vec2::new(f64::from(l), f64::from(w))));
        let o = if big { 4.0 } else { 1.5 };
        for (i, (p, q)) in [(pt(lo.x - o, lo.y), pt(lo.x - o, hi.y)), (pt(hi.x + o, lo.y), pt(hi.x + o, hi.y)), (pt(lo.x, lo.y + o), pt(hi.x, lo.y + o)), (pt(lo.x, hi.y - o), pt(hi.x, hi.y - o))].into_iter().enumerate() { if band[i] > 0.0 { b.line(p, q, if big { 3.0 } else { 1.5 }, t.orange); } }
    })
}
/// Holes that are alike, in words: how many, how wide, how deep, where and for what.
pub fn holes_told(p: &Panel) -> Vec<Said> {
    let mut l: Vec<(Said, usize)> = vec![];
    for h in &p.holes {
        let wide = match h.deep { None => say!("⌀{} through", mm(h.d)), Some(d) => say!("⌀{} {} deep", mm(h.d), mm(d)) };
        let s = Said::join([Some(wide), h.sink.map(|s| say!("sunk to ⌀{}", mm(s))), Some(h.side.say())].into_iter().flatten(), ", ");
        let s = match h.what { Some(w) => Said::join([s, w.say()], ": "), None => s };
        match l.iter_mut().find(|q| q.0 == s) { Some(q) => q.1 += 1, None => l.push((s, 1)) }
    }
    let mut out: Vec<Said> = l.into_iter().map(|(s, n)| say!("{n} × {s}")).collect();
    for q in &p.pockets { let (a, b) = q.reach(); out.push(say!("Groove {} × {}, {} deep, {}", mm(b.x - a.x), mm(b.y - a.y), mm(q.deep), q.side.say())); }
    if !p.openings.is_empty() { out.push(say!("{n} opening cut through|{n} openings cut through", n = p.openings.len())); }
    out
}
/// The numbers of a hole as a name of a layer can hold them: 4.5 is 4-5 there, as a point is not allowed.
fn plain(v: f64) -> String { mm(v).replace('.', "-") }
fn circle(c: Vec2, d: f64) -> Vec<(Vec2, f64)> { vec![(c - Vec2::new(d / 2.0, 0.0), 1.0), (c + Vec2::new(d / 2.0, 0.0), 1.0)] }

/// A board for the machine, seen from above or from below, measured from its corner before the bands are on. Each depth has a layer of its own.
pub fn dxf(p: &Panel, under: bool) -> String {
    let turned;
    let p = if under { turned = p.under(); &turned } else { p };
    let (mut layers, mut lines): (Vec<(String, u32)>, Vec<Bent>) = (vec![], vec![]);
    let mut add = |name: String, color: u32, at: Vec<(Vec2, f64)>| { let on = layers.iter().position(|l| l.0 == name).unwrap_or_else(|| { layers.push((name, color)); layers.len() - 1 }); lines.push(Bent { on, at, closed: true }); };
    for h in p.holes.iter().filter(|h| h.side == Side::Top || !under && h.side == Side::Under && h.deep.is_none()) {
        let at = p.from_raw(h.at);
        if !under || h.deep.is_some() { add(match h.deep { Some(z) => format!("DRILL_D{}_Z{}", plain(h.d), plain(z)), None => format!("DRILL_D{}_THROUGH", plain(h.d)) }, 5, circle(at, h.d)); }
        if let Some(s) = h.sink.filter(|_| h.side == Side::Top) { add(format!("SINK_D{}", plain(s)), 4, circle(at, s)); }
    }
    for q in p.pockets.iter().filter(|q| q.side == Side::Top) { add(format!("GROOVE_Z{}", plain(q.deep)), 3, crate::nest::ring_of(&p.cut(&q.line)).0); }
    if !under { for l in &p.openings { add("CUT_INSIDE".into(), 6, crate::nest::ring_of(&p.cut(l)).0); } }
    // below it only says where the board lies
    add(if under { "BOARD" } else { "CUT_OUTSIDE" }.into(), if under { 8 } else { 1 }, crate::nest::ring_of(&p.cut(&p.outline)).0);
    lines_dxf(&layers.iter().map(|l| (&l.0[..], l.1)).collect::<Vec<_>>(), &lines)
}
/// A board as it is cut out of a sheet, its grain along x. What is only drilled or milled into it comes afterwards.
pub fn cutout(p: &Panel) -> app_engine::cutout::Cutout {
    let hole = |h: &boards::Hole| { let c = p.from_raw(h.at); let a = c + Vec2::new(h.d / 2.0, 0.0); vec![Bit::One(Piece::Arc { a, b: a, c, r: h.d / 2.0, left: true, full: true })] };
    let later = p.pockets.len() + p.holes.iter().filter(|h| h.deep.is_some() || h.sink.is_some()).count();
    let (l, w) = p.raw();
    app_engine::cutout::Cutout { thick: p.t, outer: p.cut(&p.outline), holes: p.openings.iter().map(|l| p.cut(l)).chain(p.holes.iter().filter(|h| h.deep.is_none()).map(hole)).collect(), marks: vec![], bends: vec![], forms: vec![], size: Vec2::new(l, w), cares: if later > 0 { vec![app_engine::cutout::Care::Milled(later)] } else { vec![] } }
}
/// The files of all kinds of boards, each with its number, its name and how many are cut of it.
pub fn files(l: &Boards, first: usize, to: &Path) -> Vec<(PathBuf, String)> {
    let stem = to.file_stem().map_or("Boards".into(), |s| s.to_string_lossy().into_owned());
    let named = |s: String| to.with_file_name(format!("{}.dxf", crate::files::safe(&s)));
    l.rows.iter().enumerate().flat_map(|(i, q)| {
        let name = format!("{stem} {} {} x{}", first + i, q.name().english().replace(", ", " and "), q.count());
        let mut f = vec![(named(name.clone()), dxf(&q.panel, false))];
        if q.panel.worked(Side::Under) { f.push((named(format!("{name} underside")), dxf(&q.panel, true))); }
        f
    }).collect()
}

/// The boards in words, for a command.
pub fn told(l: &Boards, first: usize) -> Vec<String> {
    let mut out = vec![];
    for (i, q) in l.rows.iter().enumerate() {
        let (p, (a, b)) = (&q.panel, q.panel.raw());
        let band = p.bands_told();
        out.push(format!("{}. {} × {}, {} × {} × {} mm, {}{}", first + i, q.count(), q.name().english(), mm(p.l), mm(p.w), mm(p.t), material(&q.material).name, if band.is_empty() { String::new() } else { format!(", band {}, cut {} × {}", band.english(), mm(a), mm(b)) }));
        for h in holes_told(p) { out.push(format!("   {}", h.english())); }
    }
    for s in l.sheets() { out.push(format!("{} {} mm: {}, {} m²", material(&s.material).name, mm(s.t), say!("{n} board|{n} boards", n = s.count).english(), fmt(s.area, 3))); }
    for (t, m) in l.bands() { out.push(format!("Edge band {} mm: {} m", mm(t), fmt(m, 2))); }
    for f in &l.fits { out.push(format!("To buy: {} × {}", f.n, f.name.english())); }
    out
}

/// The boards on the page with the cut list. `first` is the number of the first one, `open` the one whose holes show.
pub fn page(t: T, l: &Rc<Boards>, first: usize, open: Option<usize>, wide: f32) -> Vec<El> {
    if l.is_empty() { return vec![]; }
    let (roomy, tight) = (wide > 860.0, wide < 640.0);
    let num = |s: Said, w: f32, c| row().w(w).shrink(0.0).justify(Put::End).kid(text(s, body().even()).ink(c));
    let top = |s: Said, w: f32| row().w(w).shrink(0.0).justify(Put::End).kid(line(s, small(), t.ink3));
    let mut out = vec![row().min_h(30.0).margin(10.0, 0.0, 0.0, 0.0).pad(8.0, 0.0).gap(12.0).kid(top(Said::default(), 20.0)).maybe((!tight).then(|| row().w(84.0).shrink(0.0))).kid(line(say!("Board"), small(), t.ink3).grow(1.0)).kid(top(say!("Along × across"), 118.0)).kid(top(say!("Thick"), 44.0)).kid(top(say!("Count"), 46.0)).maybe(roomy.then(|| top(say!("All"), 64.0)))];
    for (i, q) in l.rows.iter().enumerate() { out.push(row_of(t, q, first + i, i, open == Some(i), roomy, tight, &num)); if open == Some(i) { out.push(detail(t, q, i)); } }
    out.push(para(say!("Along is the way of the grain. The sizes are those of the finished board, with its bands and tongues. Click a board for its holes."), small(), t.ink3).margin(8.0, 8.0, 0.0, 8.0));
    if l.odd > 0 { out.push(para(say!("{n} body of wood that no sheet gives: too thick, or not flat.|{n} bodies of wood that no sheet gives: too thick, or not flat.", n = l.odd), small(), t.ink3).margin(4.0, 8.0, 0.0, 8.0)); }
    let mut need = col().margin(22.0, 0.0, 0.0, 0.0).pad(8.0, 0.0).kid(line(say!("Sheets and fittings"), size(18.0).weight(600), t.ink).margin(0.0, 0.0, 6.0, 0.0));
    let one = |a: Said, b: Said| row().min_h(32.0).gap(12.0).justify(Put::Between).line_top(t.line2).kid(para(a, body(), t.ink).grow(1.0)).kid(text(b, body().even()).ink(t.ink));
    for s in l.sheets() { need = need.kid(one(say!("{}, {} mm, {}", Said::known(material(&s.material).name), mm(s.t), say!("{n} board|{n} boards", n = s.count)), Said::measure(format!("{} m²", fmt(s.area, 2))))); }
    for (b, m) in l.bands() { need = need.kid(one(say!("Edge band, {} mm", mm(b)), Said::measure(format!("{} m", fmt(m, 1))))); }
    for f in &l.fits { need = need.kid(one(f.name.clone(), Said::name(f.n.to_string()))); }
    out.push(need.kid(para(say!("The area is that of the boards alone. How many sheets it takes says Nest. Of the band, take some more: each end is cut off."), small(), t.ink3).margin(8.0, 0.0, 0.0, 0.0)).kid(row().margin(10.0, 0.0, 0.0, 0.0).kid(btn(t, Some("nest"), say!("Lay them on sheets"), Look::Plain, act(|a| a.start("nest"))).id("boards-nest"))));
    out
}
#[allow(clippy::too_many_arguments)]
fn row_of(t: T, q: &Row, no: usize, i: usize, open: bool, roomy: bool, tight: bool, num: &dyn Fn(Said, f32, Color) -> El) -> El {
    let p = &q.panel;
    let (a, b) = p.raw();
    let band = p.bands_told();
    let holes = p.holes.len();
    let cut = if band.is_empty() { Said::default() } else { say!("band {band}, cut {} × {}", mm(a), mm(b)) };
    let under = Said::join([Said::known(material(&q.material).name), cut, if holes > 0 { say!("{n} hole|{n} holes", n = holes) } else { Said::default() }, if p.pockets.is_empty() { Said::default() } else { say!("{n} groove|{n} grooves", n = p.pockets.len()) }].into_iter().filter(|s| !s.is_empty()), ", ");
    let e = row().id(("board", i)).min_h(52.0).pad(8.0, 3.0).gap(12.0).round(R2).line_top(t.line2).cursor(Cursor::Hand).click(act(move |a| a.cuts_open(i)))
        .kid(num(Said::name(no.to_string()), 20.0, t.ink3)).maybe((!tight).then(|| drawn(t, p, false).size(84.0, 40.0))).kid(col().grow(1.0).kid(para(q.name(), mid(), t.ink)).kid(para(under, small(), t.ink3)))
        .kid(num(Said::measure(format!("{} × {}", mm(p.l), mm(p.w))), 118.0, t.ink)).kid(num(Said::measure(mm(p.t)), 44.0, t.ink2)).kid(num(Said::name(q.count().to_string()), 46.0, t.ink)).maybe(roomy.then(|| num(q.grams.map_or(Said::same("–"), |g| grams(g * q.count() as f64)), 64.0, t.ink2)));
    if open { e.fill(t.blue_soft) } else { e.hover(t.hover).tip(say!("Its holes and grooves"), "", "") }
}
fn detail(t: T, q: &Row, i: usize) -> El {
    let of = q.bodies.clone();
    let l = holes_told(&q.panel);
    let mut list = col().gap(3.0);
    if l.is_empty() { list = list.kid(line(say!("Nothing is drilled or milled into it"), body(), t.ink3)); }
    for s in l { list = list.kid(para(s, body(), t.ink2)); }
    let _ = i;
    col().id("board-detail").pads(6.0, 16.0, 14.0, 40.0).kid(drawn(t, &q.panel, true).h(220.0).own(Put::Fill)).kid(para(say!("Blue is drilled from above, a ring from below, orange lines go into an edge, an orange band lies on it. The exact places are in the table and in the files."), small(), t.ink3).margin(2.0, 0.0, 8.0, 0.0)).kid(list)
        .kid(row().margin(10.0, 0.0, 0.0, 0.0).kid(chip(t, Some("eye"), say!("Show where they are"), act(move |a: &mut App| a.cuts_show(&of)))))
}

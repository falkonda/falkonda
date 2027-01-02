//! Everything without a mouse, and what screen readers get to know. F10 goes from one part of the window to the next, Tab through the things in it.
//! In the large picture the keyboard has a pointer of its own: the arrows move it, Space clicks, Page Up and Page Down go from one thing to the next.
//! It is the pointer of the mouse that moves, so whatever works with a mouse works with keys, and nothing has to be built twice.
use ecad_say::say;
use crate::app::App;
use crate::front::Front;
use crate::kit::{El, act, entry};
use crate::sketch::draw::{evenly, fine};
use crate::sketch::{Thing as Drawn, hand};
use crate::work::Work;
use app_doc::app_sketch::Point2;
use app_ui::el::{Mods, Side, To, key, stack};
use app_ui::geom::{Pt, pt};
use app_ui::ui::Key;
use ecad_access::{Ask, Is, Loud, Thing};
use std::collections::BTreeMap;

/// The areas of the window in the order in which the keyboard goes through them.
pub const BAR: u8 = 1;
pub const TOOLS: u8 = 2;
pub const LEFT: u8 = 3;
pub const STAGE: u8 = 4;
pub const RIGHT: u8 = 5;
pub const TABLE: u8 = 6;
pub const FILM: u8 = 7;
pub const FOOT: u8 = 8;

/// A quarter of a right angle and a bit: so far one arrow turns the part, in pixels of a hand.
const TURN: f64 = 15.0 * std::f64::consts::PI / 180.0 / 0.0062;
/// What a guest calls its things must not meet our own.
const GUEST: u64 = 0x5bd1_e995_9d1b_54a5;

fn stage() -> u64 { key("stage") }

impl Front {
    /// F10 and the key for menus, which every window of a desktop has. Gives back whether it was one of them.
    pub fn reach(&mut self, name: &str) -> bool {
        match name {
            "F10" | "Ctrl F10" => self.next_area(name != "F10"),
            "Menu" | "Shift F10" if !self.guest_open() || self.ui.walked() => self.menu_here(),
            _ => return false,
        }
        self.stale = true;
        true
    }
    fn next_area(&mut self, back: bool) {
        self.up_to_date();
        // from the bar of the program the keyboard goes back into the circuit board
        if self.guest_open() && self.ui.walked() { self.ui.set_focus(None); self.app.dirty = true; return; }
        let v = self.ui.walk_area(back);
        self.run(v);
        self.at_stage();
        self.app.dirty = true;
    }
    fn menu_here(&mut self) {
        self.up_to_date();
        if self.on_stage() { self.click(2); return; }
        if let Some((m, p)) = self.ui.menu_here() { self.app.pointer = p; self.run(vec![m]); self.app.dirty = true; }
    }
    /// The keyboard stands on the large picture.
    pub fn on_stage(&self) -> bool { self.ui.walked() && self.ui.focused() == Some(stage()) }
    /// The pointer stands where it can be seen as soon as the keyboard comes to the picture.
    fn at_stage(&mut self) {
        self.app.hands = self.on_stage();
        if !self.app.hands { return; }
        let r = self.app.stage();
        if r.inset(app_ui::geom::Edges::all(4.0)).has(self.ui.at) { let p = self.ui.at; self.moved(p); return; }
        // in a drawing it begins where the drawing does
        let p = self.app.flat().map(|f| f.px(Point2::ZERO)).filter(|p| r.has(*p)).unwrap_or(r.mid());
        self.moved(p);
    }
    fn click(&mut self, button: u8) { self.ui_down(button); self.release(button); self.up_to_date(); self.back_to_stage(); }
    fn ui_down(&mut self, button: u8) { let hands = self.app.hands; self.down(button); self.app.hands = hands; self.up_to_date(); self.back_to_stage(); }
    /// A click takes the keyboard from where it was, and a number takes it while it is typed. As long as the keyboard steers the pointer it comes back.
    pub fn back_to_stage(&mut self) {
        if self.app.hands && self.held.is_none() && !self.ui.typing() && !self.on_stage() && self.ui.rect(stage()).is_some() && self.in_front() { self.ui.walk_to(stage()); self.stale = true; }
    }
    fn in_front(&self) -> bool { let a = &self.app; a.menu.is_none() && a.find.is_none() && a.sheet.is_none() && a.ring.is_none() }

    /// Keys while the keyboard is on the picture, or holds something. True if it was one of them.
    pub fn stage_key(&mut self, k: Key) -> bool {
        self.back_to_stage();
        let m = self.ui.mods;
        if self.held.is_some() { return self.held_key(k); }
        if self.ui.typing() || !self.ui.walked() || !self.in_front() { return false; }
        if k == Key::Space && m.ctrl && let Some(p) = if self.on_stage() { Some(self.ui.at) } else { self.ui.can_pull() } { self.take(p); return true; }
        // from here it goes on to the next thing
        if k == Key::Tab && self.on_stage() { self.app.hands = false; return false; }
        let arrow = way(k);
        if self.ui.focused() == Some(key("cube")) && let Some(d) = arrow && !m.ctrl { self.turn(d, if m.alt { 0.1 } else { 1.0 }); return true; }
        if !self.on_stage() { return false; }
        match k {
            _ if let Some(d) = arrow => if m.ctrl && m.shift { self.shove(d * 60.0); } else if m.ctrl { self.turn(d, if m.alt { 0.1 } else { 1.0 }); } else { self.go_by(d, m); },
            Key::Space => self.click(0),
            Key::PageUp | Key::PageDown => self.hop(k == Key::PageUp),
            Key::Char('+' | '=') if m.ctrl => self.near(-100.0),
            Key::Char('-') if m.ctrl => self.near(100.0),
            Key::Escape => if !self.app.key("Esc") { self.ui.set_focus(None); self.app.hands = false; },
            _ => return false,
        }
        self.app.dirty = true;
        self.stale = true;
        true
    }

    // ---- holding something ----
    /// Takes what is there as a hand would, and holds it until Space is pressed again.
    fn take(&mut self, p: Pt) {
        self.held = self.ui.focused();
        let m = std::mem::take(&mut self.ui.mods);
        self.moved(p);
        self.ui_down(0);
        self.mods(m);
        self.app.tell(say!("Held. The arrows move it, Space lets go, Esc puts it back"), None);
        self.stale = true;
    }
    fn held_key(&mut self, k: Key) -> bool {
        match k {
            _ if let Some(d) = way(k) => { let m = self.ui.mods; self.go_by(d, m); }
            Key::Space | Key::Enter => { self.release(0); self.let_go(); }
            Key::Escape => { let v = self.ui.stop(); self.run(v); self.let_go(); }
            _ => {}
        }
        self.app.dirty = true;
        self.stale = true;
        true
    }
    fn let_go(&mut self) {
        let was = self.held.take();
        self.app.say = None;
        self.up_to_date();
        if let Some(k) = was.filter(|k| !self.ui.typing() && self.ui.rect(*k).is_some()) { self.ui.walk_to(k); }
    }

    // ---- moving ----
    /// One step of the pointer: in a drawing from line to line of its finest grid, elsewhere by a few pixels. With Shift ten times as far, with Alt a tenth.
    fn go_by(&mut self, d: Pt, m: Mods) {
        let k: f64 = if m.shift { 10.0 } else if m.alt { 0.1 } else { 1.0 };
        let p = self.ui.at;
        let r = if self.held.is_some() && !self.app.hands { app_ui::geom::rect(0.0, 0.0, self.app.size.x, self.app.size.y) } else { self.app.stage().inset(app_ui::geom::Edges::all(1.0)) };
        let to = self.app.flat().filter(|f| f.straight && self.app.hands).map_or_else(|| p + d * (8.0 * k as f32).max(1.0), |f| {
            let (step, at) = (fine(f.u) * k.min(1.0), f.mm(p));
            // along the axis that lies in the direction of the arrow
            let far = |q: Point2| { let w = f.px(Point2::new(at.x + q.x, at.y + q.y)) - f.px(at); w.dot(d) };
            let by = [Point2::new(1.0, 0.0), Point2::new(-1.0, 0.0), Point2::new(0.0, 1.0), Point2::new(0.0, -1.0)].into_iter().max_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(Point2::ZERO);
            let n = step * k.max(1.0);
            f.px(Point2::new(evenly(at.x, step) + by.x * n, evenly(at.y, step) + by.y * n))
        });
        let at = pt(to.x.clamp(r.x, r.right()), to.y.clamp(r.y, r.bottom()));
        // at the edge the drawing comes along, by more than one step, so that it does not creep
        if at != to && self.app.hands && self.app.flat().is_some_and(|f| f.straight) {
            let far = |o: f32, w: f32| if o == 0.0 { 0.0 } else { -o - o.signum() * w * 0.25 };
            let by = pt(far(to.x - at.x, r.w), far(to.y - at.y, r.h));
            self.ui.at = to + by;
            self.shove(-by);
            return;
        }
        self.moved(at);
    }
    fn turn(&mut self, d: Pt, k: f64) {
        let Some(w) = self.app.work_mut() else { return };
        if w.locked() { return; }
        let c = w.scene.cam.t;
        w.flight = None;
        w.scene.cam.orbit(f64::from(d.x) * TURN * k, f64::from(d.y) * TURN * k, c);
        (w.own_view, w.moved) = (false, true);
        self.seen_anew();
    }
    fn shove(&mut self, d: Pt) {
        let Some(w) = self.app.work_mut() else { return };
        let e = w.eye();
        w.scene.cam.pan(f64::from(-d.x), f64::from(-d.y), &e);
        (w.flight, w.own_view, w.moved) = (None, false, true);
        self.seen_anew();
    }
    fn near(&mut self, by: f32) { let was = std::mem::take(&mut self.ui.mods); self.wheel(if self.app.set.steer.flips() { -by } else { by }); self.ui.mods = was; self.seen_anew(); }
    /// Something else lies under the pointer now.
    fn seen_anew(&mut self) { self.app.sketch_view_moved(); self.app.dirty = true; let p = self.ui.at; self.moved(p); }
    /// On to the next thing in the picture that can be picked.
    fn hop(&mut self, back: bool) {
        let l = self.app.places();
        if l.is_empty() { self.app.tell(say!("There is nothing to pick here"), None); return; }
        let now = self.ui.at;
        let i = match l.iter().position(|p| (*p - now).len() < 1.5) { Some(i) => (i + if back { l.len() - 1 } else { 1 }) % l.len(), None => if back { l.len() - 1 } else { 0 } };
        self.moved(l[i]);
    }

    // ---- screen readers ----
    /// Everything the window shows, and what has the keyboard.
    pub fn things(&mut self) -> (Vec<Thing>, Option<u64>) {
        let mut l = self.ui.things();
        let mut at = self.ui.focused().filter(|_| self.ui.walked() || self.ui.typing());
        l.retain(|t| t.place[2] > 0.0 && t.place[3] > 0.0 || t.loud.is_some());
        let (r, k) = (self.app.guest_room(), self.ui.scale);
        if !self.app.guest_covered() && let Some(s) = self.app.guests.here_mut() {
            let (mut kids, focus) = s.guest.things();
            for t in &mut kids { own(t); *t = std::mem::take(t).moved(r.x, r.y, 1.0 / k); }
            let name = s.guest.name();
            l.push(Thing { place: [r.x, r.y, r.w, r.h], kids, ..Thing::new(key("guest"), Is::Region, name) });
            if at.is_none() { at = focus.map(|f| f ^ GUEST); }
        }
        // what hangs over the picture comes right after it
        l.sort_by_key(|t| if t.is == Is::Region { 2 * order(t.id) } else { 2 * STAGE + 1 });
        (l, at)
    }
    /// Somebody asks for something through a screen reader.
    pub fn asked(&mut self, a: &Ask) {
        self.up_to_date();
        let id = match a { Ask::Press(k) | Ask::Focus(k) | Ask::Menu(k) | Ask::Show(k) | Ask::Write(k, _) | Ask::Insert(k, _) | Ask::Set(k, _) | Ask::More(k) | Ask::Less(k) | Ask::Caret(k, ..) => *k };
        if self.ui.rect(id).is_none() { if let Some(s) = self.app.guests.here_mut() { s.guest.asked(&theirs(a)); } return; }
        let num = self.app.number_at(id);
        let v = match a {
            Ask::Press(k) if num.is_none() => self.ui.press_on(*k),
            Ask::Press(k) | Ask::Focus(k) => self.ui.go_to(*k),
            Ask::Menu(k) => { let v = self.ui.go_to(*k); self.run(v); self.menu_here(); vec![] }
            Ask::Show(k) => { self.ui.reveal(*k); vec![] }
            Ask::Write(k, t) => match num { Some(n) => { self.put(n, *k, t); vec![] } None => self.ui.write_into(*k, t) },
            Ask::Set(k, x) => { if let Some(n) = num { self.put(n, *k, &app_doc::sums::number(*x)); } vec![] }
            Ask::Insert(k, t) => self.ui.insert(*k, t),
            Ask::More(k) | Ask::Less(k) => {
                let up = matches!(a, Ask::More(_));
                match num {
                    Some(n) => { self.app.type_into(n, *k, None); self.app.nudge(if up { "Up" } else { "Down" }); vec![] }
                    None => self.ui.step_on(*k, if up { 1.0 } else { -1.0 }).unwrap_or_default(),
                }
            }
            Ask::Caret(k, a, b) => { let v = self.ui.go_to(*k); self.ui.pick_letters(*b, *a); v }
        };
        self.run(v);
        self.at_stage();
        (self.app.dirty, self.stale) = (true, true);
    }
    /// Another number, as if it had been typed and accepted.
    fn put(&mut self, n: crate::num::N, k: u64, t: &str) { self.app.type_into(n, k, Some(t.trim().to_string())); self.app.typed(true, true, Some(t.trim().to_string())); }
}

fn way(k: Key) -> Option<Pt> { Some(match k { Key::Left => pt(-1.0, 0.0), Key::Right => pt(1.0, 0.0), Key::Up => pt(0.0, -1.0), Key::Down => pt(0.0, 1.0), _ => return None }) }
fn order(id: u64) -> u8 { ["bar", "tools", "left", "stage", "right", "table", "film", "foot"].iter().position(|n| key(("area", *n)) == id).map_or(4, |i| i as u8 + 1) }
fn own(t: &mut Thing) { t.id ^= GUEST; t.kids.iter_mut().for_each(own); }
fn theirs(a: &Ask) -> Ask {
    let mut a = a.clone();
    match &mut a { Ask::Press(k) | Ask::Focus(k) | Ask::Menu(k) | Ask::Show(k) | Ask::Write(k, _) | Ask::Insert(k, _) | Ask::Set(k, _) | Ask::More(k) | Ask::Less(k) | Ask::Caret(k, ..) => *k ^= GUEST }
    a
}
/// An area of the window with its name.
pub fn area(e: El, nr: u8, id: &'static str, name: impl ecad_say::Say) -> El { stack().kid(e).id(("area", id)).area(nr, name) }

impl App {
    /// The Tab key goes through everything instead of hiding the panels.
    pub fn tab_walks(&self) -> bool { self.set.walk || self.listens }

    /// Where the pointer of the keyboard can go from one thing to the next: the middle of what can be picked.
    pub fn places(&self) -> Vec<Pt> {
        let Some(w) = self.work() else { return vec![] };
        let r = self.stage().inset(app_ui::geom::Edges::all(3.0));
        let mut l = if let (Some(s), Some(f)) = (&w.sketch, self.flat()) {
            let sk = &s.sk;
            let mut all: Vec<Drawn> = vec![];
            for e in sk.entities() { all.extend(e.what.points().map(Drawn::Point)); }
            all.extend(sk.entities().iter().map(|e| Drawn::Ent(e.id)));
            all.extend(s.know.keys.iter().map(|k| Drawn::Shape(k.clone())));
            let mut l: Vec<Pt> = vec![f.px(Point2::ZERO)];
            for p in all.iter().filter_map(|t| hand::centre(s, t)).map(|p| f.px(p)) { if l.iter().all(|q| (*q - p).len() > 2.0) { l.push(p); } }
            l
        } else { w.seen_things(r) };
        l.retain(|p| r.has(*p));
        l
    }
    /// What the view cube offers by key: its sides by name.
    pub fn cube_menu(&mut self) {
        let list = crate::view::stage::sides().map(|(n, d)| entry(None, say!("Look at the {}", n.inside()), act(move |a: &mut App| a.look_along(d)))).collect();
        self.open_menu(To::Key(key("cube")), Side::BelowEnd, list);
    }
}

impl Work {
    /// The middle of every part, or of every face and edge, as far as it can be seen: what a net of rays meets.
    fn seen_things(&self, r: app_ui::geom::Rect) -> Vec<Pt> {
        const NET: f32 = 12.0;
        let (nx, ny) = ((r.w / NET) as usize, (r.h / NET) as usize);
        let net = (0..ny).flat_map(|j| (0..nx).map(move |i| pt(r.x + (i as f32 + 0.5) * NET, r.y + (j as f32 + 0.5) * NET)));
        let mut met: BTreeMap<(usize, usize), Vec<Pt>> = BTreeMap::new();
        for p in net {
            let k = if self.asm.is_some() { self.comp_under(p).map(|c| (c.0.number() as usize, 0)) } else { self.under(p, false, false).and_then(|u| Some((u.body, u.face?))) };
            if let Some(k) = k { met.entry(k).or_default().push(p); }
        }
        // a place that surely lies on it, as near to its middle as can be
        let mut l: Vec<Pt> = met.values().filter_map(|v| { let m = v.iter().fold(pt(0.0, 0.0), |a, p| a + *p) * (1.0 / v.len() as f32); v.iter().copied().min_by(|a, b| (*a - m).len().total_cmp(&(*b - m).len())) }).collect();
        if self.asm.is_none() && self.bed.is_none() {
            for (b, s) in self.shown.iter().enumerate() {
                for e in &s.seen.mesh.edges {
                    let Some(p) = e.pts.get(e.pts.len() / 2).map(|q| if e.pts.len() == 2 { (e.pts[0] + e.pts[1]) * 0.5 } else { *q }) else { continue };
                    let p = self.seen_at(p);
                    if r.has(p) && self.under(p, true, false).is_some_and(|u| u.body == b && u.edge.is_some()) && l.iter().all(|q| (*q - p).len() > 2.0) { l.push(p); }
                }
            }
        }
        l
    }
}

/// How soon what the pointer is over is read out: only while the keyboard moves it.
pub fn aloud(a: &App, e: El) -> El { if a.hands { e.loud(Loud::Soon) } else { e } }

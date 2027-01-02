//! Movements of the view that no mouse can make: the cap of a 3D mouse, two fingers on a trackpad or on a touch screen. They all become
//! one `Fly`, and every page and every guest takes that, so the three feel alike wherever they are used.
//!
//! A 3D mouse says how far its cap is pushed and not how far something went, so the view goes on for as long as it is held (`puck_tick`).
//! What a hand does on glass is in `fingers.rs`.
use ecad_say::{Said, say};
use crate::app::App;
use crate::guest::Input;
use crate::paper;
use app_doc::{choice, record};
use app_puck::{Axes, Event, Layout, Why};
use app_ui::geom::{Pt, pt};
use kern_math::{Point3, Vec3};
use std::sync::mpsc::Receiver;

choice! { #[derive(Copy, Eq)] pub enum Fingers { /** With Shift they move. */ Turn = "turn", Move = "move", /** As a wheel does. */ Zoom = "zoom" } }
choice! { #[derive(Copy, Eq)] pub enum Takes { /** All six ways at once. */ All = "all", /** Only what is done most, so that turning does not move a little as well. */ One = "one", Turn = "turn", Move = "move" } }
record! {
    /// How 3D mice, trackpads and touch screens steer.
    pub struct Steering {
        /// How fast a 3D mouse goes, and which of its ways count.
        pub speed: f64 = 1.0,
        pub takes: Takes = Takes::All,
        /// The cap is the one who looks, not the part.
        pub camera: bool = false,
        /// The view can lean to the side and go over the top.
        pub free: bool = false,
        /// Lifting the cap zooms, and pulling it nearer moves up and down.
        pub lift: bool = false,
        /// The ways that go the other way round, by the names in `WAYS`.
        pub against: Vec<String> = vec![],
        /// What buttons do instead of the usual: what stands on them, and what is done. See `DOES`.
        pub buttons: Vec<(String, String)> = vec![],
        /// Two fingers on a trackpad: what they do, how fast, and whether they push what is seen or the one who looks.
        pub fingers: Fingers = Fingers::Turn,
        pub quick: f64 = 1.0,
        pub reverse: bool = false,
    }
}
/// The six ways of a cap, as they are kept in the settings.
pub const WAYS: [&str; 6] = ["right", "up", "toward", "tilt", "twist", "lean"];
/// What a 3D mouse is called: the name its maker gave it, or only what it is.
pub fn called(n: &str) -> Said { if n == "3D mouse" { say!("3D mouse") } else { Said::name(n.to_string()) } }
/// What a button can do: as it is kept, and in words. Some are keys, as the menus write them.
pub static DOES: [(&str, Said); 19] = [
    ("", say!("Nothing")), ("find", say!("Search")), ("fit", say!("Fit to window")), ("top", say!("Look from the top")), ("front", say!("Look from the front")), ("left", say!("Look from the left")), ("right", say!("Look from the right")), ("corner", say!("Look from a corner")),
    ("turns", say!("Turning on and off")), ("level", say!("Leaning on and off")), ("slower", say!("Slower")), ("faster", say!("Faster")), ("esc", say!("Esc")), ("Enter", say!("Enter")), ("Ctrl Z", say!("Undo")), ("Ctrl Y", say!("Redo")), ("Del", say!("Delete")), ("Space", say!("Play, Space")), ("N", say!("Look straight at it")),
];
/// Radians, heights of the picture and powers of e in a second, with the cap as far as it goes.
const TURN: f64 = 2.6;
const GO: f64 = 1.1;
const ZOOM: f64 = 1.5;
/// A hand that only rests on the cap moves nothing.
const REST: f64 = 0.04;
pub const SPEEDS: (f64, f64) = (0.25, 4.0);

/// One step of the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fly {
    /// Around what it turns and zooms, in the window. The middle, if nothing is said.
    pub at: Option<Pt>,
    /// What is seen turns around the right of the picture, its up and the way to the viewer, right-handed, in radians.
    pub turn: [f64; 3],
    /// And moves to the right and down, in units of the window.
    pub go: (f64, f64),
    /// And gets so many times larger.
    pub zoom: f64,
    /// It may lean over.
    pub free: bool,
}
impl Default for Fly { fn default() -> Self { Self { at: None, turn: [0.0; 3], go: (0.0, 0.0), zoom: 1.0, free: false } } }

/// The 3D mouse, if there is one.
#[derive(Default)]
pub struct Puck {
    pub from: Option<Receiver<Event>>,
    pub name: Option<(String, Layout)>, /** One is there and cannot be read. */ pub shut: Option<(String, Why)>,
    pub axes: Axes,
    /// The button pressed last, for the settings.
    pub button: Option<u16>,
    /// The view moves with it just now, around this.
    going: Option<Point3>,
    /** Why it did not get allowed. */ pub asks: Option<app_puck::allow::Denied>, /** The question for the password is open. */ pub asks_now: bool,
    /// Turning is off.
    pub stiff: bool,
    /// Keys that stand on its buttons, for the window to press.
    pub pressed: Vec<String>,
}
impl Puck {
    /// How a button is kept in the settings: by what stands on it, for that is the same on every model that has it.
    pub fn key(layout: Layout, n: u16) -> String { layout.button_name(n).map_or_else(|| format!("Button {n}"), str::to_string) }
}

impl Steering {
    /// What a button does.
    pub fn does(&self, layout: Layout, n: u16) -> &str {
        let k = Puck::key(layout, n);
        self.buttons.iter().find(|b| b.0 == k).map_or_else(|| app_puck::devices::usual(layout, n), |b| &b.1)
    }
    pub fn give(&mut self, layout: Layout, n: u16, does: &str) {
        let k = Puck::key(layout, n);
        self.buttons.retain(|b| b.0 != k);
        if app_puck::devices::usual(layout, n) != does { self.buttons.push((k, does.into())); }
    }
    pub fn swap(&mut self, way: &str) { if let Some(i) = self.against.iter().position(|w| w == way) { self.against.remove(i); } else { self.against.push(way.into()); } }
    /// What the cap asks for in so many milliseconds, in a picture that is `high`.
    pub fn step(&self, a: &Axes, stiff: bool, ms: f64, high: f64) -> Option<Fly> {
        let mut v = a.0;
        for (v, w) in v.iter_mut().zip(WAYS) {
            // a little goes slowly, so that it can be placed well, and all the way is fast
            let far = ((v.abs() - REST) / (1.0 - REST)).clamp(0.0, 1.0);
            *v = v.signum() * (0.3 * far + 0.7 * far * far) * if self.against.iter().any(|q| q == w) { -1.0 } else { 1.0 };
        }
        match self.takes {
            Takes::All => {}
            Takes::One => { let most = (0..6).max_by(|i, j| v[*i].abs().total_cmp(&v[*j].abs())).unwrap_or(0); for (i, v) in v.iter_mut().enumerate() { if i != most { *v = 0.0; } } }
            Takes::Turn => v[..3].fill(0.0), Takes::Move => v[3..].fill(0.0),
        }
        if stiff { v[3..].fill(0.0); }
        if v == [0.0; 6] { return None; }
        let k = ms / 1e3 * self.speed.clamp(SPEEDS.0, SPEEDS.1) * if self.camera { -1.0 } else { 1.0 };
        let (up, near) = if self.lift { (-v[2], v[1]) } else { (v[1], v[2]) };
        Some(Fly { at: None, turn: [v[3] * TURN * k, v[4] * TURN * k, v[5] * TURN * k], go: (v[0] * GO * high * k, -up * GO * high * k), zoom: (near * ZOOM * k).exp(), free: self.free })
    }
}

impl App {
    /// A page that lies flat before the eye: it can be moved and made larger, but there is nothing to turn.
    pub fn lies_flat(&self) -> bool { self.paper().is_some() || self.nests().is_some() || self.work().is_some_and(|w| w.locked()) }

    /// Moves whatever is in front.
    pub fn fly(&mut self, f: &Fly, pivot: Option<Point3>) {
        if !(f.turn.iter().all(|v| v.is_finite()) && f.go.0.is_finite() && f.go.1.is_finite() && f.zoom.is_finite() && f.zoom > 0.0) { return; }
        if self.guests.here.is_some() {
            let (r, k) = (self.guest_room(), f64::from(self.dots));
            let at = f.at.map(|p| (f64::from(p.x - r.x) * k, f64::from(p.y - r.y) * k));
            self.guest_gets(Input::Fly { at, turn: f.turn, go: (f.go.0 * k, f.go.1 * k), zoom: f.zoom, free: f.free });
            return;
        }
        let (mid, go) = (self.stage().mid(), pt(f.go.0 as f32, f.go.1 as f32));
        let at = f.at.unwrap_or(mid);
        if self.paper().is_some() {
            let (e, mm) = (self.paper_eye(), self.paper_at(at));
            let k = (e.k * f.zoom as f32).clamp(0.05, 200.0);
            if let Some(q) = &mut self.paper { q.eye = Some(paper::Eye { k, c: paper::flat(mm) - (at + go - mid) * (1.0 / k) }); }
            self.dirty = true;
            return;
        }
        if self.nests().is_some() {
            let (e, mm) = (self.nest_eye(), self.nest_at(at));
            let k = (e.k * f.zoom as f32).clamp(0.005, 200.0);
            let to = at + go - mid;
            if let Some(q) = &mut self.nest { q.eye = Some(paper::Eye { k, c: pt(mm.x as f32 - to.x / k, mm.y as f32 + to.y / k) }); }
            self.dirty = true;
            return;
        }
        // a picture is kept with a level ground
        let level = self.page().is_some();
        let Some(w) = self.work_mut() else { return };
        let ((x, y), eye, still) = (w.local(at), w.eye(), w.locked());
        let on = pivot.or_else(|| w.scene.touch(&eye, x, y).map(|f| f.p));
        let about = on.unwrap_or(w.scene.cam.t);
        let was = w.scene.cam;
        if !still && f.turn != [0.0; 3] { w.scene.cam.turn(f.turn, about, f.free && !level); }
        if f.go != (0.0, 0.0) {
            let e = w.eye();
            // what lies under the fingers goes with them, also if it is nearer than the middle of the picture or further away
            let k = if f.at.is_some() && on.is_some() && !still { (e.project(about).2 / e.dist).clamp(0.2, 5.0) } else { 1.0 };
            w.scene.cam.pan(f.go.0 * k, f.go.1 * k, &e);
        }
        if f.zoom != 1.0 && f.at.is_some() && !still && let Some(p) = on { w.scene.cam.grow(1.0 / f.zoom, p); }
        else if f.zoom != 1.0 { let e = w.eye(); w.scene.cam.zoom(1.0 / f.zoom, x + f.go.0, y + f.go.1, &e); }
        if w.scene.cam == was { return; }
        (w.flight, w.own_view, w.moved) = (None, false, true);
        self.sketch_view_moved();
    }
    /// What a 3D mouse turns around: the middle of everything as long as all of it is seen, else what stands in the middle of the picture.
    fn middle(&self) -> Option<Point3> {
        let w = self.work()?;
        let (b, e) = (w.in_view(), w.eye());
        if b.is_empty() { return None; }
        let (lo, hi) = (b.min, b.max);
        let all = (0..8).all(|i| { let (x, y, _) = e.project(Point3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z })); x >= 0.0 && y >= 0.0 && x <= e.w && y <= e.high });
        if all { return Some(b.center()); }
        Some(w.scene.touch(&e, e.w / 2.0, e.high / 2.0).map_or(w.scene.cam.t, |f| f.p))
    }

    // ---- 3D mouse ----
    /// Lets the view go on with the cap. True while it is held.
    pub fn puck_tick(&mut self, ms: f64) -> bool {
        while let Some(e) = self.puck.from.as_ref().and_then(|r| r.try_recv().ok()) { self.puck_says(e); }
        // another window has the hands now, or a page lies over what would move. And one that was never touched costs nothing
        if self.puck.axes.rests() && self.puck.going.is_none() { return false; }
        let high = if self.guests.here.is_some() { self.guest_room().h } else { self.stage().h };
        // the first step comes after a rest that says nothing about how long the cap was held
        let ms = if self.puck.going.is_some() { ms } else { ms.min(16.0) };
        let f = if self.active && self.sheet.is_none() && !self.at_home() { self.set.hands.step(&self.puck.axes, self.puck.stiff, ms, f64::from(high)) } else { None };
        let Some(f) = f else {
            // what lies under the pointer now is another thing than before
            if self.puck.going.take().is_some() && let Some(p) = self.at && self.work().is_some() && !self.lies_flat() && self.grab.is_none() { let m = self.mods; self.hover(p, m); self.dirty = true; }
            return false;
        };
        let about = self.puck.going.or_else(|| self.middle()).unwrap_or(Point3::ZERO);
        self.puck.going = Some(about);
        self.film_off();
        self.fly(&f, Some(about));
        true
    }
    pub fn puck_says(&mut self, e: Event) {
        match e {
            Event::Motion(a) => { self.puck.axes = a; if self.sheet.is_some() { self.dirty = true; } }
            Event::Button { number, pressed } => if pressed {
                self.puck.button = Some(number);
                // on the page where its keys are given, they only say which one they are
                if self.sheet.is_some() { self.dirty = true; return; }
                if !self.active { return; }
                let l = self.puck.name.as_ref().map_or(Layout::Unnamed, |n| n.1);
                let does = self.set.hands.does(l, number).to_string();
                self.puck_does(&does);
            }
            Event::Here(n, l) => {
                let new = self.puck.shut.take().is_some() || self.puck.name.is_none();
                (self.puck.name, self.puck.axes, self.puck.asks) = (Some((n.clone(), l)), Axes::default(), None);
                if new { self.tell(say!("{n} is ready. Push, lift, tilt and twist its cap", n = called(&n)), Some((say!("Settings"), crate::kit::act(|a| a.show_hands())))); }
                self.dirty = true;
            }
            Event::Gone => { let keep = self.puck.from.take(); let stiff = self.puck.stiff; self.puck = Puck { from: keep, going: self.puck.going, stiff, ..Puck::default() }; self.dirty = true; }
            Event::Shut(n, why) => {
                self.puck.shut = Some((n.clone(), why));
                self.tell(say!("{n} is there, but it cannot be read yet", n = called(&n)), Some((say!("Settings"), crate::kit::act(|a| a.show_hands()))));
                self.dirty = true;
            }
        }
    }
    pub fn show_hands(&mut self) { self.sheet = Some(crate::app::Sheet::Settings("hands")); self.dirty = true; }
    /// What stands on a button.
    pub fn puck_does(&mut self, does: &str) {
        let along = match does { "top" => Some(Vec3::Z), "front" => Some(-Vec3::Y), "left" => Some(-Vec3::X), "right" => Some(Vec3::X), "corner" => Some(Vec3::new(1.0, -1.0, 1.0)), _ => None };
        let board = self.guests.here.is_some();
        match does {
            "" => return,
            "find" => self.find_here(),
            "turns" => { self.puck.stiff = !self.puck.stiff; let t = if self.puck.stiff { say!("The 3D mouse only moves now") } else { say!("The 3D mouse turns again") }; self.tell(t, None); }
            "level" => { self.set.hands.free = !self.set.hands.free; self.keep_settings(); let t = if self.set.hands.free { say!("The view can lean to the side now") } else { say!("The ground stays level again") }; self.tell(t, None); }
            "slower" | "faster" => { let (now, l) = (self.set.hands.speed, &crate::view::hands::PACES); let s = if does == "faster" { l.iter().map(|p| p.0).find(|p| *p > now + 0.01).unwrap_or(l[4].0) } else { l.iter().rev().map(|p| p.0).find(|p| *p < now - 0.01).unwrap_or(l[0].0) }; self.set.hands.speed = s; self.keep_settings(); self.tell(say!("The 3D mouse goes at {:.0} %", s * 100.0), None); }
            "fit" if board => self.guest_gets(Input::Look(crate::guest::View::All)),
            "fit" => self.see_all(),
            _ if along.is_some() => if let Some(d) = along {
                if board { let v = match does { "top" => crate::guest::View::Top, "corner" => crate::guest::View::Corner, "front" => crate::guest::View::Front, "left" => crate::guest::View::Left, _ => crate::guest::View::Right }; self.guest_gets(Input::Look(v)); } else if self.work().is_some() { self.look_along(d); }
            }
            k => { self.puck.pressed.push(if k == "esc" { "Esc".into() } else { k.into() }); }
        }
        self.dirty = true;
    }
    fn guest_gets(&mut self, i: Input) { self.guests.give(i); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_cap_says_how_fast() {
        let s = Steering::default();
        let one = |a: [f64; 6]| s.step(&Axes(a), false, 1000.0, 800.0);
        assert_eq!(one([0.03; 6]), None);
        let f = one([1.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap();
        assert!((f.go.0 - 880.0).abs() < 1e-9 && f.go.1 == 0.0 && f.turn == [0.0; 3] && f.zoom == 1.0, "{f:?}");
        // lifted it goes up, pulled nearer it gets larger, and with the other choice the two change places
        assert!(one([0.0, 1.0, 0.0, 0.0, 0.0, 0.0]).unwrap().go.1 < -800.0);
        assert!(one([0.0, 0.0, 1.0, 0.0, 0.0, 0.0]).unwrap().zoom > 4.0);
        let l = Steering { lift: true, ..Steering::default() };
        assert!(l.step(&Axes([0.0, 1.0, 0.0, 0.0, 0.0, 0.0]), false, 1000.0, 800.0).unwrap().zoom > 4.0);
        // half the way is much less than half as fast
        let half = one([0.0, 0.0, 0.0, 0.0, 0.5, 0.0]).unwrap().turn[1] / one([0.0, 0.0, 0.0, 0.0, 1.0, 0.0]).unwrap().turn[1];
        assert!((0.2..0.4).contains(&half), "{half}");
        // only the strongest way, only moving, and the other way round
        let o = Steering { takes: Takes::One, against: vec!["twist".into()], ..Steering::default() };
        let f = o.step(&Axes([0.5, 0.0, 0.0, 0.0, 0.9, 0.2]), false, 1000.0, 800.0).unwrap();
        assert!(f.go == (0.0, 0.0) && f.turn[1] < -1.0 && f.turn[2] == 0.0, "{f:?}");
        assert_eq!(s.step(&Axes([0.0, 0.0, 0.0, 0.0, 0.9, 0.2]), true, 1000.0, 800.0), None);
    }
    #[test]
    fn buttons_are_kept_only_where_they_differ() {
        let mut s = Steering::default();
        assert_eq!((s.does(Layout::TwoButton, 1), s.does(Layout::TwoButton, 2)), ("find", "fit"));
        s.give(Layout::TwoButton, 2, "top");
        assert_eq!((s.does(Layout::TwoButton, 2), s.buttons.len()), ("top", 1));
        s.give(Layout::TwoButton, 2, "fit");
        assert!(s.buttons.is_empty());
    }
}

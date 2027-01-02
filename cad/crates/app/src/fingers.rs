//! Fingers: two of them on a trackpad, and any number on a screen that can be touched.
//!
//! On a trackpad two fingers turn what is in front (with Shift they move it), spread apart they come nearer, and over a list they scroll.
//! On a screen one finger is the left button of a mouse: it picks, pulls at arrows and turns the view. Held still it is the right button,
//! and over a list it scrolls. Two fingers move what is in front, spread apart they come nearer, and twisted they turn it.
use crate::fly::{Fingers, Fly};
use crate::front::Front;
use crate::guest::Input;
use app_ui::el::key;
use app_ui::geom::Pt;
use kern_math::Point3;

/// A finger that went no further than this has not gone anywhere.
const STEADY: f32 = 7.0;
/// Held so long without moving, a finger is the right button. In milliseconds.
const LONG: f64 = 550.0;
/// Two fingers twist what is in front once they have done so by this much: hands are never quite straight.
const TWIST: f64 = 0.12;
/// Movements of two fingers that follow each other so closely are one, and turn around the same place.
const TOGETHER: f64 = 250.0;
/// Radians for one unit of the window, as when it is dragged with a mouse.
const TURN: f64 = 0.0062;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tip { Down, Move, Up, /** The system needs the fingers for something of its own. */ Lost }

#[derive(Default)]
pub struct Glass {
    /// Each finger by its number: where it came down and where it is.
    down: Vec<(u64, Pt, Pt)>,
    does: Does,
    since: f64,
    /// How far two fingers twisted so far, and whether that turns already.
    twist: f64, twists: bool,
    pivot: Option<Point3>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Does { #[default] Nothing, /** It is not known yet what it will be. */ Waits, /** The left button. */ Pulls, Scrolls, /** Two fingers have the view. */ View, /** All is done, but fingers still lie there. */ Done }

/// The last movement on a trackpad.
#[derive(Default)]
pub struct Pad { when: f64, pivot: Option<Point3>, /** Ticks of things that count them, such as a slider. */ owed: f32 }

fn away(a: Pt, b: Pt) -> f32 { (a - b).len() }

impl Front {
    // ---- trackpad ----
    /// Two fingers on a trackpad went so far, in units of the window. What they push goes with them.
    pub fn fingers(&mut self, dx: f64, dy: f64) {
        if !(dx.is_finite() && dy.is_finite()) || dx == 0.0 && dy == 0.0 { return; }
        let h = &self.app.set.hands;
        let (does, quick) = (h.fingers, h.quick.clamp(0.25, 4.0) * if h.reverse { -1.0 } else { 1.0 });
        let (m, k) = (self.ui.mods, f64::from(self.ui.scale));
        let does = match does { Fingers::Turn if m.shift => Fingers::Move, Fingers::Move if m.shift => Fingers::Turn, d => d };
        if self.guest_open() {
            if !self.app.guest_inside() { return; }
            let lists = self.app.guests.here().is_some_and(|s| s.guest.lists());
            // without Shift a guest knows best what to do with two fingers: a board in 3D turns, and a flat one moves
            let i = if lists || m.ctrl { Input::Scroll(dx * k, dy * k) } else if does == Fingers::Turn && !m.shift { Input::Scroll(dx * k * quick, dy * k * quick) } else { match does {
                Fingers::Zoom => Input::Wheel(dy * quick / 60.0),
                Fingers::Move => Input::Fly { at: self.in_guest(self.ui.at), turn: [0.0; 3], go: (dx * k * quick, dy * k * quick), zoom: 1.0, free: false },
                Fingers::Turn => Input::Fly { at: self.in_guest(self.ui.at), turn: [dy * TURN * quick, dx * TURN * quick, 0.0], go: (0.0, 0.0), zoom: 1.0, free: false },
            } };
            self.guest(i);
            return;
        }
        let Some((over, list)) = self.ui.over() else { return };
        if over != key("stage") && over != key("cube") {
            if list { self.wheel(-dy as f32); return; }
            // a wheel comes in notches, and those things count them
            self.pad.owed -= dy as f32;
            if self.pad.owed.abs() >= 24.0 { let by = std::mem::take(&mut self.pad.owed); self.wheel(by); }
            return;
        }
        let does = if m.ctrl { Fingers::Zoom } else if does == Fingers::Turn && self.app.lies_flat() { Fingers::Move } else { does };
        if does == Fingers::Zoom { self.wheel((-dy * quick) as f32); return; }
        let at = self.ui.at;
        let pivot = self.pad_pivot(at);
        let (dx, dy) = (dx * quick, dy * quick);
        // on the cube it turns whatever is set
        let f = if does == Fingers::Turn || over == key("cube") { Fly { at: Some(at), turn: [dy * TURN, dx * TURN, 0.0], ..Fly::default() } } else { Fly { at: Some(at), go: (dx, dy), ..Fly::default() } };
        self.flies(f, pivot);
    }
    /// Two fingers on a trackpad moved apart, as a factor.
    pub fn spread(&mut self, by: f64) {
        if !(by.is_finite() && by > 0.0) { return; }
        if self.guest_wheel(Input::Pinch(by)) { return; }
        if !self.ui.over().is_some_and(|o| o.0 == key("stage") || o.0 == key("cube")) { return; }
        let at = self.ui.at;
        self.flies(Fly { at: Some(at), zoom: by, ..Fly::default() }, None);
    }
    fn pad_pivot(&mut self, at: Pt) -> Option<Point3> {
        let now = self.now();
        if now - self.pad.when > TOGETHER || self.pad.pivot.is_none() { self.pad.pivot = self.app.around(at); }
        self.pad.when = now;
        self.pad.pivot
    }
    fn flies(&mut self, f: Fly, pivot: Option<Point3>) {
        self.app.film_off();
        self.app.menu = None;
        self.app.fly(&f, pivot);
        self.stale = true;
    }
    fn in_guest(&self, p: Pt) -> Option<(f64, f64)> { let (r, k) = (self.app.guest_room(), self.ui.scale); Some((f64::from((p.x - r.x) * k), f64::from((p.y - r.y) * k))) }

    // ---- touch screen ----
    /// A finger on the screen, by its number.
    pub fn touch(&mut self, id: u64, tip: Tip, p: Pt) {
        match tip {
            Tip::Down => {
                self.glass.down.retain(|f| f.0 != id);
                self.glass.down.push((id, p, p));
                match self.glass.down.len() {
                    1 => { self.glass = Glass { down: vec![(id, p, p)], does: Does::Waits, since: self.now(), ..Glass::default() }; self.app.still = true; self.moved(p); }
                    2 if matches!(self.glass.does, Does::Waits | Does::Pulls | Does::Scrolls) => self.two(),
                    _ => {}
                }
            }
            Tip::Move => {
                let Some(i) = self.glass.down.iter().position(|f| f.0 == id) else { return };
                let was = self.glass.down[i].2;
                if was == p { return; }
                let old = self.pair();
                self.glass.down[i].2 = p;
                match self.glass.does {
                    Does::Waits if i == 0 && away(p, self.glass.down[0].1) > STEADY => self.begins(),
                    Does::Pulls if i == 0 => self.moved(p),
                    Does::Scrolls if i == 0 => self.scrolls(was, p),
                    Does::View if i < 2 => if let (Some(a), Some(b)) = (old, self.pair()) { self.views(a, b); },
                    _ => {}
                }
            }
            Tip::Up => {
                let Some(i) = self.glass.down.iter().position(|f| f.0 == id) else { return };
                let (_, from, _) = self.glass.down.remove(i);
                match self.glass.does {
                    // where it came down is what it meant
                    Does::Waits if i == 0 => { self.moved(from); self.down(0); self.release(0); self.lifts(); }
                    Does::Pulls if i == 0 => { self.moved(p); self.release(0); self.lifts(); }
                    Does::View if i < 2 => self.glass.does = Does::Done,
                    _ => {}
                }
                if self.glass.down.is_empty() { self.lifts(); self.glass = Glass::default(); }
            }
            Tip::Lost => { self.lets_go(); self.lifts(); self.glass = Glass::default(); }
        }
        self.stale = true;
    }
    /// Nothing lies under a finger that is gone.
    fn lifts(&mut self) { self.glass.does = Does::Done; if self.app.ring.is_none() { self.left(); } }
    /// The button that a finger held is taken away again, as if nothing had been done.
    fn lets_go(&mut self) { if self.glass.does == Does::Pulls { self.guest_drops(); let v = self.ui.stop(); self.run(v); } }

    /// The one finger moves: now it is known what it does.
    fn begins(&mut self) {
        let (_, from, at) = self.glass.down[0];
        let list = if self.guest_open() && self.app.guest_inside() { self.app.guests.here().is_some_and(|s| s.guest.lists()) } else { self.ui.over().is_some_and(|o| o.1) && self.ui.cursor() != app_ui::el::Cursor::SlideUp };
        // a list goes up and down; across it something can be pulled out of it
        let along = (at.y - from.y).abs() > (at.x - from.x).abs();
        if list && along { self.glass.does = Does::Scrolls; self.scrolls(from, at); return; }
        self.glass.does = Does::Pulls;
        self.moved(from);
        self.down(0);
        self.moved(at);
    }
    fn scrolls(&mut self, was: Pt, p: Pt) {
        let k = f64::from(self.ui.scale);
        let (dx, dy) = (f64::from(p.x - was.x), f64::from(p.y - was.y));
        if self.guest_wheel(Input::Scroll(dx * k, dy * k)) { return; }
        // the pointer stays where the finger came down, so that the same list goes on
        self.wheel(-dy as f32);
    }

    /// The middle between the first two fingers, and from one to the other.
    fn pair(&self) -> Option<(Pt, Pt)> { let d = &self.glass.down; if d.len() < 2 { return None; } Some(((d[0].2 + d[1].2) * 0.5, d[1].2 - d[0].2)) }
    /// The second finger came down: both have the view now.
    fn two(&mut self) {
        self.lets_go();
        let Some((mid, _)) = self.pair() else { return };
        self.moved(mid);
        let stage = if self.guest_open() { self.app.guest_inside() && !self.app.guests.here().is_some_and(|s| s.guest.lists()) } else { self.ui.over().is_some_and(|o| o.0 == key("stage") || o.0 == key("cube")) };
        self.glass.does = if stage { Does::View } else { Does::Done };
        self.glass.pivot = self.app.around(mid);
    }
    fn views(&mut self, (a, u): (Pt, Pt), (b, v): (Pt, Pt)) {
        // fingers that touch each other say nothing about a size
        let (l, m) = (f64::from(u.len()).max(20.0), f64::from(v.len()).max(20.0));
        let mut by = f64::from(u.x * v.y - u.y * v.x).atan2(f64::from(u.x * v.x + u.y * v.y));
        self.glass.twist += by;
        if !self.glass.twists { if self.glass.twist.abs() > TWIST { self.glass.twists = true; } else { by = 0.0; } }
        let free = self.app.set.hands.free;
        // clockwise on the glass is a turn away from the viewer. On level ground, seen from above, that is a turn of the ground
        let turn = if free { [0.0, 0.0, -by] } else { [0.0, -by * self.app.from_above(), 0.0] };
        let f = Fly { at: Some(a), turn, go: (f64::from(b.x - a.x), f64::from(b.y - a.y)), zoom: m / l, free };
        let p = self.glass.pivot;
        self.flies(f, p);
    }
    /// Long enough in one place: the right button. Called over and over while time goes by.
    pub fn glass_tick(&mut self) {
        if self.glass.does != Does::Waits || self.glass.down.len() != 1 || self.now() - self.glass.since < LONG { return; }
        self.glass.does = Does::Done;
        let p = self.glass.down[0].1;
        self.moved(p);
        self.down(2);
        self.release(2);
        self.stale = true;
    }
    pub fn glass_wake(&self) -> Option<f64> { (self.glass.does == Does::Waits && self.glass.down.len() == 1).then_some(self.glass.since + LONG + 1.0) }
    /// Whether fingers lie on the screen: what the system makes of them for programs that know only mice is left out then.
    pub fn touched(&self) -> bool { !self.glass.down.is_empty() }
}

impl crate::app::App {
    /// What a place in the window turns around, if something is there.
    fn around(&self, p: Pt) -> Option<Point3> { let w = self.work()?; if self.lies_flat() { return None; } let (x, y) = w.local(p); w.scene.touch(&w.eye(), x, y).map(|f| f.p) }
    /// How much the ground is seen from above, from -1 to 1. A guest says nothing about it, so it is taken to be seen from above.
    fn from_above(&self) -> f64 { self.work().map_or(1.0, |w| w.scene.cam.pitch.sin()) }
}

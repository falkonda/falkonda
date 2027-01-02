//! Tabs that another program draws, such as a circuit board. This program knows nothing about what they show: it gives
//! them the room below the bar, passes on what the hands do there, and does what they ask for. Without a `Maker`
//! there are no such tabs, and nothing of them shows.
use crate::app::{App, BAR};
use crate::files::Old;
use crate::front::Front;
use crate::set::Shade;
use app_draw::{Gpu, Size};
use app_ui::el::{Cursor, Mods};
use app_ui::geom::{Pt, Rect, rect};
use app_ui::ui::Key;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a hand does in the room of a guest. Places are in pixels of that room.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    At(f64, f64), Left, /** 0 is the left button, 1 the middle one, 2 the right one. */ Down(u8), Up(u8),
    /** Notches of a wheel, up is positive. */ Wheel(f64), /** Two fingers, in pixels. */ Scroll(f64, f64), /** Fingers moving apart, as a factor. */ Pinch(f64),
    /** What a 3D mouse, or fingers on glass, do with the view: around which place, turned around the right, the up and the viewer in radians, moved in pixels, and so many times larger. */
    Fly { at: Option<(f64, f64)>, turn: [f64; 3], go: (f64, f64), zoom: f64, free: bool }, /** From one side, from a button of a 3D mouse. */ Look(View),
    Key(Press), KeyUp(Press), Text(String), Mods(Mods),
    /** A file is held over the window, or no longer. */ Over(bool), File(PathBuf),
    /** The keyboard is somewhere else now. */ Away,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View { All, Top, Front, Left, Right, Corner }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press { Key(Key), /** F1 to F12. */ F(u8) }

/// What a guest asks of the program around it.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    /** It is done, and nothing would be lost. */ Close,
    /** The page with all projects. */ Home,
    /** The same colours for the whole window. */ Dress(Dress),
    /** Another file in a tab of its own. True if it was made just now. */ Beside(PathBuf, bool),
    /** Something to be said at the foot of the window. */ Say(String),
    /** The page about new versions of the program. */ Newer,
    /** The page where one tells us about a problem. */ Problem,
    /** Something went wrong beside its window, and its work is still there. */ Fault,
}

/// The colours of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dress { pub dark: bool, pub clear: bool }

pub trait Guest {
    /// What its tab says.
    fn name(&self) -> String;
    fn unsaved(&self) -> bool;
    /// The file it shows, if there is one yet.
    fn path(&self) -> Option<PathBuf>;
    /// Its circuit board as a saved file of KiCad, if a case can be made around it.
    fn board(&self) -> Option<PathBuf> { None }
    /// Whether it shows this file, or one that belongs to it.
    fn shows(&self, p: &Path) -> bool { self.path().as_deref() == Some(p) }
    /// The case around its board asks for changes. They come as soon as the board is read, and can be taken back there.
    fn fit(&mut self, _: &app_case::Order) {}
    /// The room it has, in pixels, and how many of them one unit takes.
    fn room(&mut self, s: Size, scale: f64);
    fn dress(&mut self, d: Dress);
    fn input(&mut self, i: Input);
    /// Lets time go on, in milliseconds. True if it has to be drawn again.
    fn tick(&mut self, now: f64) -> bool;
    /// When to look again although nothing happened, on the same clock.
    fn wake(&self) -> Option<f64>;
    /// Work goes on in the background, for tests that wait for it.
    fn busy(&self) -> bool { false }
    /// Work that ends when the window closes, in a sentence: "The autorouter is still at work. A restart ends that."
    fn at_work(&self) -> Option<String> { None }
    fn wishes(&mut self) -> Vec<Wish>;
    /// Draws into a picture of the size of its room, in `Rgba8Unorm`.
    fn draw(&mut self, g: &Gpu, to: &wgpu::TextureView);
    /// Another graphics card draws from now on.
    fn fresh_card(&mut self);
    fn cursor(&self) -> Cursor;
    /// What it shows, for screen readers: in pixels of its own picture, and what has the keyboard.
    fn things(&mut self) -> (Vec<ecad_access::Thing>, Option<u64>) { (vec![], None) }
    /// Somebody asks for something through a screen reader.
    fn asked(&mut self, _: &ecad_access::Ask) {}
    /// Letters are typed into something.
    fn typing(&self) -> bool;
    /// The pointer is over something that scrolls, so a finger there moves the list.
    fn lists(&self) -> bool { false }
    /// Its own search, which knows everything that can be done there.
    fn find(&mut self);
    /// It is to go. If something would be lost it asks first, and says `Wish::Close` later or never.
    fn leave(&mut self);
    /// It still asks whether it may go.
    fn asks(&self) -> bool;
}

/// Makes guests, and knows which files are theirs.
pub trait Maker {
    /// What the installer was told since the last start: which half of the program somebody wants to see. `Unsaid` if it only put a new
    /// version in the place of an old one, whose people had everything.
    fn told(&mut self) -> Option<crate::set::Uses> { None }
    /// What one of them is called: "circuit board".
    fn what(&self) -> &'static str;
    /// A sign of `assets/icons.txt`.
    fn icon(&self) -> &'static str { "board" }
    fn takes(&self, p: &Path) -> bool;
    /// How such files end, for the file dialog.
    fn ends(&self) -> Vec<String>;
    /// `p` is `None` for one that begins by asking what to make. `ring` may be called from any thread when there is something new.
    fn make(&mut self, p: Option<&Path>, new: bool, ring: Arc<dyn Fn() + Send + Sync>) -> Box<dyn Guest>;
    /// Other ways to begin, for the page with all projects: a sign and the words for each.
    fn starts(&self) -> Vec<(&'static str, &'static str)> { vec![] }
    /// Begins in the way with this number.
    fn start(&mut self, _: usize, ring: Arc<dyn Fn() + Send + Sync>) -> Box<dyn Guest> { self.make(None, false, ring) }
    /// Finds the ones worked on last, for the page with all projects. It runs on a thread of its own, as a disk can be slow.
    fn recent(&self) -> Box<dyn FnOnce() -> Vec<Old> + Send>;
    /// Takes one off that list. The files stay.
    fn forget(&mut self, p: &Path);
    /// Guides of its own, for the page with all guides.
    fn guides(&self) -> Vec<crate::manual::Page> { vec![] }
    /// A picture for the page with all projects, `PIC` large. Runs on a thread of its own.
    fn portrait(&self) -> Option<Portrait> { None }
    /// The window they stand in.
    fn window(&mut self, _: &Arc<winit::window::Window>, _: &wgpu::Instance) {}
    /// The first picture is on the screen.
    fn shown(&mut self) {}
    /// Finds new versions of the whole program. `alone` says whether it may look by itself.
    fn renewal(&mut self, _alone: bool, _ring: Arc<dyn Fn() + Send + Sync>) -> Option<Box<dyn crate::renew::Renewal>> { None }
    /// Work was left behind by a program that ended by itself.
    fn lost(&self) -> bool { false }
}
/// Makes the picture of a file, dark or light.
pub type Portrait = Arc<dyn Fn(&Path, bool) -> Option<Vec<u8>> + Send + Sync>;

pub struct Seat {
    pub id: u32, pub guest: Box<dyn Guest>,
    /// Its picture has to be made again.
    stale: bool,
    pic: Option<(Size, wgpu::TextureView)>,
}

#[derive(Default)]
pub struct Guests {
    pub maker: Option<Box<dyn Maker>>, pub seats: Vec<Seat>,
    /// The one in front.
    pub here: Option<u32>,
    last: u32,
    /// The window closes as soon as each of them has agreed.
    closing: bool,
    /// The pointer is in its room, and a button that went down there is still held.
    inside: bool, held: u8,
    ring: Option<Arc<dyn Fn() + Send + Sync>>,
    /// Pixels of the screen for one unit of the window, and the units the screen itself asks for.
    dots: f32,
}

impl Guests {
    pub fn here(&self) -> Option<&Seat> { let id = self.here?; self.seats.iter().find(|s| s.id == id) }
    pub fn here_mut(&mut self) -> Option<&mut Seat> { let id = self.here?; self.seats.iter_mut().find(|s| s.id == id) }
    pub fn give(&mut self, i: Input) { if let Some(s) = self.here_mut() { s.guest.input(i); s.stale = true; } }
    pub fn takes(&self, p: &Path) -> bool { self.maker.as_ref().is_some_and(|m| m.takes(p)) }
}

impl App {
    /// The page with all projects is in front.
    pub fn at_home(&self) -> bool { self.here.is_none() && self.guests.here.is_none() }
    /// The room of a guest, in units of the window.
    pub fn guest_room(&self) -> Rect { rect(0.0, BAR, self.size.x, (self.size.y - BAR).max(1.0)) }
    /// Something of this program lies above the guest and takes the keys.
    pub fn guest_covered(&self) -> bool { self.menu.is_some() || self.sheet.is_some() || self.find.is_some() || self.naming.is_some() }
    /// The pointer is over the guest and nothing lies between.
    pub fn guest_inside(&self) -> bool { self.guests.inside && !self.guest_covered() }
    /// A file that this program reads itself, also while a guest is in front.
    pub fn own_file(&self, p: &Path) -> bool {
        let end = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        end == crate::files::END || matches!(end.as_str(), "step" | "stp" | "p21") || app_mesh::Kind::of(&end).is_some() || crate::robots::ENDS.contains(&&end[..]) || crate::foreign::comes(&end)
    }

    /// Called from any thread when a guest has something new.
    pub fn guests_ring(&mut self, f: Arc<dyn Fn() + Send + Sync>) { self.guests.ring = Some(f); }
    pub fn ring_of_guests(&self) -> Arc<dyn Fn() + Send + Sync> { self.guests.ring.clone().unwrap_or_else(|| Arc::new(|| ())) }

    /// Opens a file in a tab of its own, or shows the tab that has it already.
    pub fn open_guest(&mut self, p: Option<&Path>, new: bool) {
        if let Some(p) = p && let Some(id) = self.guests.seats.iter().find(|s| s.guest.shows(p)).map(|s| s.id) { self.go_guest(id); return; }
        let ring = self.guests.ring.clone().unwrap_or_else(|| Arc::new(|| ()));
        let Some(m) = &mut self.guests.maker else { return };
        let guest = m.make(p, new, ring);
        self.seat(guest);
    }
    /// Begins in another way than with a new or an old file.
    pub fn start_guest(&mut self, i: usize) {
        let ring = self.guests.ring.clone().unwrap_or_else(|| Arc::new(|| ()));
        let Some(m) = &mut self.guests.maker else { return };
        let guest = m.start(i, ring);
        self.seat(guest);
    }
    fn seat(&mut self, guest: Box<dyn Guest>) {
        self.guests.last += 1;
        let id = self.guests.last;
        self.guests.seats.push(Seat { id, guest, stale: true, pic: None });
        self.dress_guests();
        self.go_guest(id);
    }
    pub fn guest_fits(&mut self, o: &app_case::Order) { if let Some(s) = self.guests.here_mut() { s.guest.fit(o); s.stale = true; } }
    pub fn go_guest(&mut self, id: u32) {
        if self.guests.here == Some(id) { return; }
        self.leave_here();
        (self.here, self.guests.here) = (None, Some(id));
        (self.sheet, self.find) = (None, None);
        self.size_guest();
        self.dirty = true;
    }
    /// Closes the tab, after the guest was asked.
    pub fn close_guest(&mut self, id: u32) {
        let Some(s) = self.guests.seats.iter_mut().find(|s| s.id == id) else { return };
        s.guest.leave();
        s.stale = true;
        self.guest_wishes();
        // it asks something, so it has to be seen
        if self.guests.seats.iter().any(|s| s.id == id) { self.go_guest(id); }
    }
    fn drop_guest(&mut self, id: u32) {
        let Some(i) = self.guests.seats.iter().position(|s| s.id == id) else { return };
        self.guests.seats.remove(i);
        self.dirty = true;
        if self.guests.here != Some(id) { return; }
        self.guests.here = None;
        let next = self.guests.seats.get(i).or_else(|| self.guests.seats.last()).map(|s| s.id);
        match next { Some(id) => self.go_guest(id), None => match self.tabs.last().copied() { Some(t) => self.go(Some(t)), None => self.look_at_shelf() } }
    }
    /// The search of whatever is in front.
    pub fn find_here(&mut self) { match self.guests.here_mut() { Some(s) => { s.guest.find(); s.stale = true; } None => self.open_find() } }
    /// All tabs in the order of the bar: parts first, then guests.
    pub fn next_of_all(&mut self, on: bool) {
        let all: Vec<(bool, u32)> = self.tabs.iter().map(|t| (false, *t)).chain(self.guests.seats.iter().map(|s| (true, s.id))).collect();
        let n = all.len();
        if n == 0 { return; }
        let at = match (self.here, self.guests.here) { (_, Some(g)) => all.iter().position(|q| *q == (true, g)), (Some(h), _) => all.iter().position(|q| *q == (false, h)), _ => None };
        let j = match at { None => if on { 0 } else { n - 1 }, Some(i) => (i + if on { 1 } else { n - 1 }) % n };
        match all[j] { (true, id) => self.go_guest(id), (false, id) => self.go(Some(id)) }
    }

    /// The window is to close. False as long as a guest still asks something.
    pub fn guests_agree(&mut self) -> bool {
        self.guests.closing = false;
        // whatever would be lost is asked about first: as long as somebody can still say no, all other tabs stay
        while let Some(id) = self.guests.seats.iter().find(|s| s.guest.unsaved()).or(self.guests.seats.first()).map(|s| s.id) {
            self.close_guest(id);
            if self.guests.seats.iter().any(|s| s.id == id) { self.guests.closing = true; return false; }
        }
        true
    }

    pub fn dress_guests(&mut self) {
        let d = Dress { dark: self.t.dark, clear: self.clear() };
        for s in &mut self.guests.seats { s.guest.dress(d); s.stale = true; }
    }
    /// The window has another size, or the things in it.
    pub fn guests_sized(&mut self, dots: f32) { self.guests.dots = dots; self.size_guest(); }
    fn size_guest(&mut self) {
        let (r, k) = (self.guest_room(), self.guests.dots.max(0.1));
        if let Some(s) = self.guests.here_mut() { s.guest.room(size_of(r, k), k as f64); s.stale = true; }
    }

    /// Lets time go on for all of them. A tab that is not in front still finishes what it does.
    pub fn guests_tick(&mut self, now: f64) -> bool {
        if self.guests.seats.is_empty() { return false; }
        if self.guests.dots != self.dots { self.guests.dots = self.dots; self.size_guest(); }
        let here = self.guests.here;
        let mut again = false;
        for s in &mut self.guests.seats {
            let was = (s.guest.name(), s.guest.unsaved());
            if s.guest.tick(now) { s.stale = true; again |= here == Some(s.id); }
            if was != (s.guest.name(), s.guest.unsaved()) { self.dirty = true; }
        }
        self.guest_wishes();
        // the person thought better of it
        if self.guests.closing && self.guests.here().is_none_or(|s| !s.guest.asks()) { self.guests.closing = false; }
        again
    }
    fn guest_wishes(&mut self) {
        let all: Vec<(u32, Wish)> = self.guests.seats.iter_mut().flat_map(|s| { let id = s.id; s.guest.wishes().into_iter().map(move |w| (id, w)) }).collect();
        for (id, w) in all {
            match w {
                Wish::Close => { let go_on = self.guests.closing; self.drop_guest(id); if go_on && self.guests_agree() { self.go_close(); } }
                Wish::Home => self.go(None),
                Wish::Dress(d) => { (self.set.shade, self.set.clear) = (if d.dark { Shade::Dark } else { Shade::Light }, d.clear); self.shade(); self.keep_settings(); }
                Wish::Beside(p, new) => self.open_guest(Some(&p), new),
                Wish::Say(t) => self.tell(&t, None),
                Wish::Newer => self.show_new(),
                Wish::Problem => self.open_tells(None),
                Wish::Fault => { let p = crate::fault::elsewhere(); self.stumbled(p); }
            }
        }
    }
    pub fn guests_wake(&self) -> Option<f64> { self.guests.seats.iter().filter_map(|s| s.guest.wake()).reduce(f64::min) }
    pub fn guests_busy(&self) -> bool { self.guests.seats.iter().any(|s| s.guest.busy()) }

    /// Work that a program left behind waits for an answer.
    pub fn guests_lost(&mut self) { if self.guests.seats.is_empty() && self.guests.maker.as_ref().is_some_and(|m| m.lost()) { self.open_guest(None, false); } }
    /// Takes a file off the page with all projects. It stays on the disk.
    pub fn forget_guest(&mut self, p: &Path) { if let Some(m) = &mut self.guests.maker { m.forget(p); } self.look_at_shelf(); }
}
fn size_of(r: Rect, k: f32) -> Size { Size { w: (r.w * k).round().max(1.0) as u32, h: (r.h * k).round().max(1.0) as u32 } }

/// Hands and keys on their way to a guest.
impl Front {
    pub fn guest_open(&self) -> bool { self.app.guests.here.is_some() && !self.app.guest_covered() }
    /// Gives it to the guest in front.
    pub fn guest(&mut self, i: Input) { if let Some(s) = self.app.guests.here_mut() { s.guest.input(i); self.stale = true; } }
    /// The pointer moved. What lies in the room of a guest is its own, and so is a drag that began there.
    pub fn guest_moved(&mut self, p: Pt) {
        let r = self.app.guest_room();
        let inside = self.guest_open() && (self.app.guests.held > 0 || r.has(p) && !self.ui.pressed());
        let k = self.ui.scale;
        if inside { self.guest(Input::At(((p.x - r.x) * k) as f64, ((p.y - r.y) * k) as f64)); } else if self.app.guests.inside { self.guest(Input::Left); }
        self.app.guests.inside = inside;
    }
    pub fn guest_left(&mut self) { if std::mem::take(&mut self.app.guests.inside) { self.guest(Input::Left); } }
    /// True if the guest took it.
    pub fn guest_down(&mut self, b: u8) -> bool {
        if !(self.guest_open() && self.app.guests.inside) { return false; }
        self.app.guests.held |= 1 << b;
        self.guest(Input::Down(b));
        true
    }
    pub fn guest_up(&mut self, b: u8) -> bool {
        if self.app.guests.held & 1 << b == 0 { return false; }
        self.app.guests.held &= !(1 << b);
        self.guest(Input::Up(b));
        true
    }
    /// Turning the wheel and two fingers, if the pointer is over a guest.
    pub fn guest_wheel(&mut self, i: Input) -> bool { let yes = self.guest_open() && self.app.guests.inside; if yes { self.guest(i); } yes }
    /// A key goes to the guest, except those that are about the window and its tabs.
    pub fn guest_key(&mut self, k: Option<Press>, text: Option<&str>) -> bool {
        // the keyboard went to the bar above it with F10
        if !self.guest_open() || self.ui.walked() { return false; }
        let m = self.ui.mods;
        if m.ctrl && !m.alt && matches!(k, Some(Press::Key(Key::Tab | Key::Char('w' | 'q')))) { return false; }
        if let Some(k) = k { self.guest(Input::Key(k)); }
        if let Some(t) = text { self.guest(Input::Text(t.into())); }
        true
    }
    /// Every button it knows of is let go.
    pub fn guest_drops(&mut self) { let held = std::mem::take(&mut self.app.guests.held); for b in 0..3 { if held & 1 << b != 0 { self.guest(Input::Up(b)); } } }
    pub fn guest_let_go(&mut self) { let held = std::mem::take(&mut self.app.guests.held); for b in 0..3 { if held & 1 << b != 0 { self.guest(Input::Up(b)); } } self.guest(Input::Away); }

    /// Draws the guest in front into its own picture, if it changed.
    pub fn guest_picture(&mut self, g: &Gpu) -> Option<wgpu::TextureView> {
        let (r, k) = (self.app.guest_room(), self.ui.scale);
        let s = self.app.guests.here_mut()?;
        let size = size_of(r, k);
        if s.pic.as_ref().is_none_or(|p| p.0 != size) {
            let t = g.texture("guest", size, 1, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
            s.pic = Some((size, t.create_view(&Default::default())));
            s.stale = true;
        }
        let v = s.pic.as_ref()?.1.clone();
        if std::mem::take(&mut s.stale) { s.guest.draw(g, &v); }
        Some(v)
    }
    pub fn guest_fresh_card(&mut self) { for s in &mut self.app.guests.seats { s.guest.fresh_card(); (s.pic, s.stale) = (None, true); } }
}

//! The page for pictures: the part in real light. The picture on it lives: it follows the hand at once, and gets finer for as
//! long as nothing changes. What is chosen belongs to the part, so it is saved and undone like everything else.
use crate::app::App;
use crate::going::Phase;
use crate::num::Info;
use crate::work::{Picked, Sel, Work, vec};
use app_doc::pic::{Coat, Ground, Light, Pic, Size, Skin, Spot, Tint};
use app_doc::steps::Kind;
use app_doc::tables::{Finish, material};
use app_doc::{Body as Name, Face, Side};
use app_picture::film::{self, Far, Turning};
use app_picture::{Activity, Bench, Picture, Progress, Render, Set, Settings, Stand, Stuff, Thing, View, ViewOptions};
use app_stage::Cam;
use app_ui::el::Raw;
use app_ui::geom::{Pt, Rect, rect};
use app_ui::scene::{PIC, Photo};
use kern_math::{Transform, Vec3};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Names of the two sheets with small pictures.
pub const BALLS: u64 = u64::MAX - 7;
pub const SMALL: u64 = u64::MAX - 8;
/// How large a small picture is, and how many lie beside each other.
pub const CELL: (usize, usize) = (240, 160);
const ROW: usize = PIC.0 / CELL.0;
/// Views kept by hand that have room in the sheet.
pub const KEPT: usize = 7;

/// What the next click on the part does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand { /** Puts the lamp where its light shines from this place. */ Shine, /** This place is sharp. */ Sharp }

/// A complete look, chosen with one click.
pub struct Ready { pub name: &'static str, pub say: &'static str, pub coat: Option<Coat>, light: Light, ground: Ground, lens: f64, close: bool }
const fn coat(skin: Skin) -> Option<Coat> { Some(Coat { skin, tint: Tint::Orange }) }
pub const READY: [Ready; 5] = [
    Ready { name: "Catalogue", say: "Blue anodised on white", coat: coat(Skin::Blue), light: Light::Box, ground: Ground::White, lens: 50.0, close: false },
    Ready { name: "Workshop window", say: "Raw metal on grey", coat: coat(Skin::Raw), light: Light::Window, ground: Ground::Grey, lens: 50.0, close: false },
    Ready { name: "Evening", say: "Black anodised, low sun", coat: coat(Skin::Black), light: Light::Evening, ground: Ground::Dark, lens: 50.0, close: false },
    Ready { name: "Close up", say: "Blasted, soft behind", coat: coat(Skin::Blasted), light: Light::Box, ground: Ground::White, lens: 100.0, close: true },
    Ready { name: "Prototype", say: "Plastic in one colour", coat: coat(Skin::Matte), light: Light::Box, ground: Ground::White, lens: 50.0, close: false },
];
impl Ready {
    /// `size` is that of the part, half from corner to corner.
    fn put(&self, p: &mut Pic, size: f64) { (p.coat, p.light, p.ground, p.lens, p.power, p.deep, p.sharp) = (self.coat, self.light, self.ground, self.lens, 100.0, if self.close { nice(size * 0.36) } else { 0.0 }, None); }
    pub fn is(&self, p: &Pic) -> bool { p.coat == self.coat && p.light == self.light && p.ground == self.ground && p.lens == self.lens && (p.deep > 0.0) == self.close && p.power == 100.0 }
}
/// From where the part can be seen with one click: name, turned and tilted in degrees.
pub const VIEWS: [(&str, f64, f64); 4] = [("Three quarter", -58.0, 30.0), ("Low", -52.0, 7.0), ("From above", -90.0, 90.0), ("From the back", 122.0, 30.0)];

/// A number that is easy to read.
/// Seconds for one picture of a file: `light` as fast as on the screen, `clean` for its noise. `spared`: empty places get less
/// work. Measured with one part: a processor of 16 threads, and an RTX 3050 for laptops, which does more at a time when it
/// need not show each pass, but takes a while for each picture.
fn thought(light: f64, clean: f64, spared: bool, card: bool) -> f64 { let light = if spared { light * 0.3 } else { light }; clean + if card { 2.0 + light * 0.5 } else { light } }

fn nice(v: f64) -> f64 { if v < 10.0 { v.round().max(1.0) } else { (v / 5.0).round() * 5.0 } }

/// How fast the renderer is now. Not since the start: then a graphics card was still being made ready.
#[derive(Default)]
pub struct Speed { scene: u64, marks: [(u32, f64); 2], now: (u32, f64) }
impl Speed {
    fn saw(&mut self, g: &Progress) {
        if g.scene != self.scene { *self = Self { scene: g.scene, ..Self::default() }; }
        // the time goes on without passes when the noise is taken out at the end
        if g.samples <= self.now.0 { return; }
        self.now = (g.samples, g.elapsed.as_secs_f64());
        if g.samples >= 2 * self.marks[1].0.max(2) { self.marks = [self.marks[1], self.now]; }
    }
    /// Seconds for a pass, from at least the last half of them.
    pub fn pass(&self) -> Option<f64> { let (n, t) = (self.now.0 - self.marks[0].0, self.now.1 - self.marks[0].1); (self.now.0 >= 4 && n > 0 && t > 0.0).then(|| t / f64::from(n)) }
}

pub struct Page {
    pub work: u32,
    /// The view of the part, for the way back.
    was: (Cam, bool),
    /// The view that was not made by hand, and whether it shows the whole part.
    auto: Cam, whole_part: bool,
    /// How wide the picture is against its height, and how much higher the stage is.
    shape: (f64, f64),
    set: Set,
    things: Vec<Thing>,
    /// Which bodies `things` were made of.
    of: Vec<(u64, Transform, bool)>,
    /// Half from corner to corner, and points of the part to put it into the frame.
    pub size: f64, points: Vec<Vec3>,
    view: Option<View>,
    /// What the renderer was told last.
    told: Option<(Pic, Stand, (u32, u32))>, no: u64,
    seen: Option<(u64, u32, bool, (bool, bool), u64)>,
    pub photo: Option<Photo>, pub fresh: bool,
    pub progress: Option<Progress>, pub speed: Speed,
    pub paused: bool, pub hand: Option<Hand>, /** The surface goes on the whole body, not on the face. */ pub whole: bool,
    pub why: Option<String>,
    /// The chapter of the guide that stands on the left.
    pub guide: Option<usize>,
    /// The balls and the small pictures are not with the graphics card.
    pub sheets: Vec<(u64, Vec<u8>)>,
    small: Vec<u8>, /** What they show, and whether they are more than a first rough one. */ cells: Vec<Option<(u64, bool)>>, /** The one that is being made. */ at_work: Option<usize>, few: bool,
    /** Keeps the renderer ready from one small picture to the next. */ bench: Bench,
    /// Counts what the large picture was told: a small one that is being made then makes room for it, and comes again later.
    turns: Arc<AtomicU64>,
}
impl Page {
    pub fn has(&self, cell: usize) -> bool { self.cells.get(cell).is_some_and(Option::is_some) }
    /// The small picture that is being made.
    #[cfg(test)]
    pub fn makes(&self) -> Option<usize> { self.at_work }
}

/// A picture or a film on its way into a file. It goes on when the page is left.
pub struct Saving { /** When it began, and how long it was thought to take. */ begun: std::time::Instant, thought: Option<f64>, render: Option<Render>, film: Option<Turning>, to: PathBuf, pic: Pic, pub progress: Option<Progress>, pub far: Option<Far> }
impl Saving {
    pub fn phase(&self) -> Phase {
        if self.render.is_none() && self.film.is_none() { return Phase::Write; }
        if let Some(f) = self.far { return if f.share <= 0.0 { Phase::Ready } else if f.done >= f.of { Phase::Film } else { Phase::Light }; }
        match &self.progress { Some(g) if matches!(g.activity, Activity::Cleaning | Activity::Finished) => Phase::Noise, Some(g) if g.samples > 0 => Phase::Light, _ => Phase::Ready }
    }
}

/// What a body is made of in a picture, as long as nothing else is chosen.
fn stuff(w: &Work, b: Name) -> Stuff {
    if let Some(c) = w.part.look(b).rgb() { return Stuff::Paint(c.map(|v| f32::from(v) / 255.0)); }
    let c = |skin, tint| Stuff::Coat(Coat { skin, tint });
    match material(w.part.material_of(b)).finish { Finish::Aluminium => c(Skin::Blasted, Tint::Orange), Finish::Steel => c(Skin::Steel, Tint::Orange), Finish::White => c(Skin::Printed, Tint::White), Finish::Graphite => c(Skin::Matte, Tint::Grey) }
}
/// Bores, seats and what a drill made: kept free when the part is anodised.
fn bare(w: &Work, body: usize) -> Vec<u32> {
    let s = &w.shown[body];
    (0..s.seen.faces.len()).filter(|i| s.solid.faces.get(*i).is_some_and(|f| matches!(f.side, Side::Bore | Side::Tip | Side::Seat | Side::SeatFloor | Side::Sink)) || s.seen.faces[*i].hollow && crate::about::goes_round(&s.seen, *i)).map(|i| i as u32).collect()
}

/// The camera that has all points in a picture with this width against its height. `h` is half the height of the picture.
fn framed(points: &[Vec3], yaw: f64, pitch: f64, lens: f64, aspect: f64) -> Cam {
    let fov = app_picture::opening(lens);
    let tan = (fov / 2.0).tan();
    let b = kern_math::Aabb3::from_points(points.iter().copied());
    let mut c = Cam { yaw, pitch, h: 1.0, t: b.center(), fov };
    if points.is_empty() { return Cam { h: 50.0, ..c }; }
    let e = c.eye(1.0, 1.0, b);
    // how far everything sticks out, with what is nearer looking larger
    let mut most = [f64::MIN; 4];
    for p in points {
        let d = *p - c.t;
        let (x, y, z) = (d.dot(e.x), d.dot(e.y), d.dot(e.z) * tan * 0.80);
        for (m, v) in most.iter_mut().zip([z * aspect + x, z * aspect - x, z + y, z - y]) { *m = m.max(v); }
    }
    let [right, left, up, down] = most;
    c.t = c.t + e.x * ((right - left) / 2.0) + e.y * ((up - down) / 2.0);
    c.h = (((right + left) / 2.0 / aspect).max((up + down) / 2.0) / 0.80).max(0.5);
    c
}
fn spot(c: &Cam, h: f64) -> Spot { let r = |v: f64| (v * 1e4).round() / 1e4; Spot { yaw: r(c.yaw), pitch: r(c.pitch), h: r(h), t: [r(c.t.x), r(c.t.y), r(c.t.z)] } }
fn cam(s: &Spot, lens: f64) -> Cam { Cam { yaw: s.yaw, pitch: s.pitch, h: s.h.max(0.01), t: vec(s.t), fov: app_picture::opening(lens) } }
fn stand(c: &Cam) -> Stand { let e = c.eye(1.0, 1.0, kern_math::Aabb3::EMPTY); Stand { at: e.at, target: c.t, up: e.y } }

/// Colours multiplied with alpha, as the window wants them.
fn soaked(p: &Picture, pic: &Pic) -> Vec<u8> {
    let mut px = app_picture::finished(p, pic);
    if pic.see_through() { for q in px.chunks_exact_mut(4) { let a = u32::from(q[3]); for c in &mut q[..3] { *c = ((u32::from(*c) * a + 127) / 255) as u8; } } }
    px
}
/// The sheet with the balls that stand for the surfaces.
fn balls() -> Option<Vec<u8>> {
    let mut r = png::Decoder::new(std::io::Cursor::new(&include_bytes!("../assets/balls.png")[..])).read_info().ok()?;
    let mut px = vec![0; r.output_buffer_size()?];
    let i = r.next_frame(&mut px).ok()?;
    if i.width as usize != PIC.0 || i.color_type != png::ColorType::Rgba { return None; }
    for q in px.chunks_exact_mut(4) { let a = u32::from(q[3]); for c in &mut q[..3] { *c = ((u32::from(*c) * a + 127) / 255) as u8; } }
    px.resize(PIC.0 * PIC.1 * 4, 0);
    Some(px)
}
/// Which piece of the sheet shows this surface.
pub fn ball(c: Coat) -> Rect { let i = app_picture::skin::ball(c); rect((i % 10 * 96) as f32, (i / 10 * 96) as f32, 96.0, 96.0) }
pub fn cell(i: usize) -> Rect { rect((i % ROW * CELL.0) as f32, (i / ROW * CELL.1) as f32, CELL.0 as f32, CELL.1 as f32) }

impl App {
    /// The page, if it is open for the part that shows.
    pub fn page(&self) -> Option<&Page> { self.page.as_ref().filter(|p| self.here == Some(p.work)) }
    pub fn pic(&self) -> Option<&Pic> { self.page()?; Some(&self.work()?.part.pic) }

    pub fn open_picture(&mut self) {
        if self.page().is_some() { return; }
        if self.work().is_some_and(|w| w.sketch.is_some()) { self.leave_sketch(true); }
        if self.tool().is_some() { self.leave_tool(true); }
        (self.menu, self.ring, self.find, self.sheet, self.export) = (None, None, None, None, None);
        self.dirty = true;
        if self.work().is_none() { self.tell("Open a part first", None); return; }
        self.show_table(false);
        self.close_picture();
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        if w.shown.iter().all(|s| w.part.look(s.solid.id).hide) { self.tell("There is nothing solid to take a picture of yet", None); return; }
        w.film = None;
        w.sel.clear();
        w.cut.open = false;
        w.show_cut();
        w.paint(t, true);
        let was = (w.flight_end(), w.own_view);
        (w.flight, w.own_view) = (None, false);
        let page = Page {
            work: w.id, was, auto: was.0, whole_part: false, shape: (0.0, 0.0), set: Set::default(), things: vec![], of: vec![], size: 1.0, points: vec![], view: None, told: None, no: 0, seen: None, photo: None, fresh: false, progress: None, bench: Bench::default(), speed: Speed::default(), paused: false, hand: None, whole: false, why: None, guide: None,
            sheets: balls().map(|b| (BALLS, b)).into_iter().collect(), small: vec![0; PIC.0 * PIC.1 * 4], cells: vec![None; READY.len() + VIEWS.len() + KEPT], at_work: None, few: false, turns: Arc::default(),
        };
        self.page = Some(page);
        self.pic_card();
        self.sized();
        self.pic_things();
        match self.pic().and_then(|p| p.view) { Some(s) => self.pic_go(&s, true), None => self.pic_look(VIEWS[0].1.to_radians(), VIEWS[0].2.to_radians(), true) }
    }
    /// Shows a chapter of the guide beside the part. Without one the button was used: then it comes with what is chosen, or goes.
    pub fn pic_guide(&mut self, chapter: Option<usize>) {
        self.open_picture();
        let film = self.pic().is_some_and(|p| p.film > 0);
        let Some(p) = &mut self.page else { return };
        p.guide = match (chapter, p.guide) { (None, Some(_)) => None, (None, None) => Some(film as usize), (i, _) => i };
        self.left = true;
        self.dirty = true;
        self.sized();
    }
    pub fn close_picture(&mut self) {
        let Some(p) = self.page.take() else { return };
        self.pic_card();
        self.dirty = true;
        self.pic_keep_view(&p);
        if let Some(w) = self.works.iter_mut().find(|w| w.id == p.work) { (w.scene.cam, w.own_view) = p.was; w.flight = None; w.moved = true; w.sel.clear(); }
        self.sized();
        let t = self.t;
        if let Some(w) = self.work_mut() { w.paint(t, true); }
    }
    /// The graphics card is held only while there is something to render, for it cannot sleep then.
    pub fn pic_card(&self) { app_picture::use_card(self.set.shiny && (self.page.is_some() || self.saving.is_some())); }
    /// The view that was turned by hand is there again the next time. That is no step to undo.
    fn pic_keep_view(&mut self, p: &Page) {
        let clock = self.clock;
        let Some(k) = self.pic_scale(p.work) else { return };
        let Some(w) = self.works.iter_mut().find(|w| w.id == p.work) else { return };
        let c = w.scene.cam;
        if (c.yaw, c.pitch, c.h, c.t) == (p.auto.yaw, p.auto.pitch, p.auto.h, p.auto.t) { return; }
        let s = Some(spot(&c, c.h / k));
        if w.part.pic.view != s { w.part.pic.view = s; self.file.touch(clock); }
    }

    // ---- the frame ----
    /// Where the picture stands on the stage: in its middle, beside the cube and with room for the words above and below.
    pub fn pic_frame(&self) -> Option<Rect> { let w = self.work()?; self.page()?; Some(frame_in(self.stage(), w.part.pic.points())) }
    /// How much higher the stage is than the picture.
    fn pic_scale(&self, id: u32) -> Option<f64> { let w = self.works.iter().find(|w| w.id == id)?; let r = if w.room.h > 0.0 { w.room } else { self.stage() }; Some(f64::from(r.h / frame_in(r, w.part.pic.points()).h)) }

    // ---- changing ----
    /// A change that belongs to the gesture that goes on, until `settle`. The shape of the part stays, so nothing is built.
    pub fn pic_change(&mut self, f: impl FnOnce(&mut Pic)) {
        let Some(w) = self.work_mut() else { return };
        w.past.begin(&w.mark());
        f(&mut w.part.pic);
        self.dirty = true;
    }
    pub fn pic_set(&mut self, f: impl FnOnce(&mut Pic)) { self.pic_change(f); self.settle(); }
    pub fn pic_ready(&mut self, i: usize) {
        let Some(size) = self.page().map(|p| p.size) else { return };
        let r = &READY[i];
        self.pic_set(|p| r.put(p, size));
        if r.close { self.pic_close_up(); }
    }
    /// The surface of what is picked, or of everything.
    pub fn pic_coat(&mut self, c: Option<Coat>) {
        let Some(p) = self.page() else { return };
        let whole = p.whole;
        match self.pic_face() {
            Some((f, b)) if whole => self.pic_set(|p| { p.faces.retain(|k, _| k.step != b.step || *k != f); match c { Some(c) => { p.bodies.insert(b, c); } None => { p.bodies.remove(&b); } } }),
            Some((f, _)) => self.pic_set(|p| match c { Some(c) => { p.faces.remove(&f); p.faces.insert(f, c); } None => { p.faces.remove(&f); } }),
            None => self.pic_set(|p| p.coat = c),
        }
    }
    /// The face that is picked, and its body.
    pub fn pic_face(&self) -> Option<(Face, Name)> { let w = self.work()?; let Sel::Face(f) = w.one()?.what else { return None }; Some((f, w.shown.get(w.find_face(&f)?.0)?.solid.id)) }
    /// What the picked face has on now, or everything if none is picked.
    pub fn pic_coat_now(&self) -> Option<Coat> {
        let p = self.pic()?;
        match self.pic_face() {
            Some((_, b)) if self.page()?.whole => p.bodies.get(&b).copied().or(p.coat),
            Some((f, b)) => p.faces.get(&f).copied().or_else(|| p.bodies.get(&b).copied()).or(p.coat),
            None => p.coat,
        }
    }

    // ---- the view ----
    fn pic_go(&mut self, s: &Spot, at_once: bool) {
        let (now, ms) = (self.clock, if at_once || self.calm() { 0.0 } else { 420.0 });
        let (Some(k), Some(lens)) = (self.here.and_then(|h| self.pic_scale(h)), self.pic().map(|p| p.lens)) else { return };
        let mut c = cam(s, lens);
        c.h *= k;
        if let Some(p) = &mut self.page { (p.auto, p.whole_part) = (c, false); }
        if let Some(w) = self.work_mut() { w.fly(c, now, ms); w.own_view = false; }
        self.dirty = true;
    }
    fn pic_spot(&self, yaw: f64, pitch: f64) -> Option<Spot> { let (w, h) = self.pic()?.points(); let c = framed(&self.page()?.points, yaw, pitch, self.pic()?.lens, f64::from(w) / f64::from(h)); Some(spot(&c, c.h)) }
    /// All of the part in the picture, from this side.
    pub fn pic_look(&mut self, yaw: f64, pitch: f64, at_once: bool) { if let Some(s) = self.pic_spot(yaw, pitch) { self.pic_go(&s, at_once); if let Some(p) = &mut self.page { p.whole_part = true; } } }
    fn close_spot(&self) -> Option<Spot> { let mut s = self.pic_spot(-46f64.to_radians(), 24f64.to_radians())?; s.h *= 0.52; Some(s) }
    /// Near to the corner that is closest to the camera.
    fn pic_close_up(&mut self) { if let Some(s) = self.close_spot() { self.pic_go(&s, false); } }
    pub fn pic_view(&mut self, i: usize) {
        if let Some((_, yaw, pitch)) = VIEWS.get(i) { self.pic_look(yaw.to_radians(), pitch.to_radians(), false); return; }
        if let Some(s) = self.pic().and_then(|p| p.kept.get(i - VIEWS.len()).copied()) { self.pic_go(&s, false); if let Some(p) = &mut self.page { p.auto = Cam::default(); } }
    }
    pub fn pic_keep(&mut self) {
        let (Some(w), Some(k)) = (self.work(), self.here.and_then(|h| self.pic_scale(h))) else { return };
        let (c, full) = (w.flight_end(), w.part.pic.kept.len() >= KEPT);
        if full { self.tell("Seven views are kept already. Delete one first.", None); return; }
        self.pic_set(|p| p.kept.push(spot(&c, c.h / k)));
    }
    pub fn pic_drop(&mut self, i: usize) { self.pic_set(|p| if i < p.kept.len() { p.kept.remove(i); }); self.tell_done("The view is deleted"); }

    // ---- the pointer ----
    /// Clicks on the picture. True if nothing else may happen with it.
    pub fn pic_on_stage(&mut self, r: &Raw) -> bool {
        if self.page().is_none() { return false; }
        match r {
            Raw::Move(p, _) => { self.pic_hover(*p); true }
            Raw::Down(d) if d.button == 0 && self.page().is_some_and(|p| p.hand.is_some()) => { let on = self.pic_place(d.at); if on { self.grab = Some(crate::app::Grab { turn: crate::set::Turn::Orbit, pivot: Vec3::ZERO, moved: false, tool: true }); } on }
            Raw::Drag(d) if self.grab.is_some_and(|g| g.tool) => { self.pic_place(d.at); true }
            Raw::Up(_) if self.grab.is_some_and(|g| g.tool) => { self.grab = None; self.settle(); if let Some(p) = &mut self.page { p.hand = None; } self.dirty = true; true }
            Raw::Up(d) if self.grab.is_some_and(|g| !g.moved) => {
                self.grab = None;
                if d.button != 0 { self.still = true; return true; }
                let (t, at) = (self.t, d.at);
                let Some(w) = self.work_mut() else { return true };
                let new = w.under(at, false, false).map(|u| Picked { what: u.what, at: Some(u.at) });
                // the same face once more lets go of it
                let new = new.filter(|n| !w.one().is_some_and(|o| w.same(&o.what, &n.what)));
                w.pick(new, false);
                w.paint(t, true);
                self.right = true;
                self.sized();
                true
            }
            _ => false,
        }
    }
    fn pic_hover(&mut self, p: Pt) {
        self.at = Some(p);
        self.still = true;
        let Some(w) = self.work_mut() else { return };
        if w.flight.is_some() { return; }
        let now = w.under(p, false, false);
        let key = |u: &Option<crate::work::Under>| u.as_ref().map(|u| (u.body, u.face));
        if key(&w.hot) != key(&now) { w.hot = now; self.still = false; }
    }
    /// The lamp or the sharp place goes where the pointer is on the part.
    fn pic_place(&mut self, at: Pt) -> bool {
        let Some(hand) = self.page().and_then(|p| p.hand) else { return false };
        let Some(w) = self.work() else { return false };
        let Some(u) = w.under(at, false, false) else { return false };
        let (e, size) = (w.eye(), self.page().map_or(1.0, |p| p.size));
        match hand {
            Hand::Sharp => self.pic_change(|p| { p.sharp = Some([u.at.x, u.at.y, u.at.z].map(app_doc::sums::round4)); if p.deep <= 0.0 { p.deep = nice(size * 0.36); } }),
            Hand::Shine => {
                let Some(n) = u.face.and_then(|f| w.skin_at(u.body, f, u.at)) else { return false };
                let see = (e.at - u.at).normalized().unwrap_or(e.z);
                let l = n * (2.0 * n.dot(see)) - see;
                if l.z < 0.06 { self.tell("The lamp would be below the ground. Click a place that looks further up.", None); return false; }
                let (turn, up) = (l.y.atan2(l.x).to_degrees().round(), l.z.clamp(-1.0, 1.0).asin().to_degrees().round().clamp(4.0, 89.0));
                self.pic_change(|p| (p.light, p.turn, p.up) = (Light::Own, turn, up));
            }
        }
        true
    }
    pub fn pic_hand(&mut self, h: Hand) { if let Some(p) = &mut self.page { p.hand = if p.hand == Some(h) { None } else { Some(h) }; } self.dirty = true; }
    pub fn pic_pause(&mut self) { if let Some(p) = &mut self.page { p.paused = !p.paused; let on = p.paused; if let Some(v) = &p.view { v.set_paused(on); } } self.dirty = true; }

    /// Keys on this page. `None`: it is a key as everywhere.
    pub fn pic_key(&mut self, k: &str) -> Option<bool> {
        self.page()?;
        Some(match k {
            "P" => { self.pic_pause(); true }
            "L" => { self.pic_hand(Hand::Shine); true }
            "B" => { self.pic_hand(Hand::Sharp); true }
            "F6" | "Home" | "0" => { self.see_all(); true }
            "?" | "F1" | "Tab" => return None,
            _ => false,
        })
    }
    /// Lets go of one thing after another, at last of the page.
    pub fn pic_escape(&mut self) -> bool {
        if self.page().is_none() { return false; }
        if self.page.as_mut().is_some_and(|p| p.hand.take().is_some()) { return true; }
        if self.work().is_some_and(|w| !w.sel.is_empty()) { self.pick_at(None, false); return true; }
        self.close_picture();
        true
    }

    // ---- numbers ----
    pub fn pic_info(&self, k: &str) -> Option<Info> {
        let p = self.pic()?;
        let i = |value: f64, kind, min, max, name: &str| Some(Info { value, sign: "", kind, min, max, sum: None, drives: None, name: name.into() });
        match k {
            "pic power" => i(p.power, Kind::Count, 5.0, 800.0, "Brightness"),
            "pic turn" => i(p.turn, Kind::Angle, -180.0, 180.0, "Around the part"),
            "pic up" => i(p.up, Kind::Angle, 4.0, 89.0, "Height"),
            "pic lens" => i(p.lens, Kind::Count, 16.0, 300.0, "Focal length"),
            "pic deep" => i(p.deep, Kind::Length, 0.1, 10000.0, "Stays sharp"),
            "pic w" => i(f64::from(p.w), Kind::Count, 16.0, 8192.0, "Width"),
            "pic h" => i(f64::from(p.h), Kind::Count, 16.0, 8192.0, "Height"),
            _ => None,
        }
    }
    pub fn pic_number(&mut self, k: &str, v: f64) {
        self.pic_change(|p| match k {
            "pic power" => p.power = v, "pic turn" => p.turn = v, "pic up" => p.up = v, "pic lens" => p.lens = v, "pic deep" => p.deep = v, "pic w" => p.w = v as u32, "pic h" => p.h = v as u32, _ => {}
        });
    }

    // ---- the renderer ----
    /// The bodies for the renderer, if they are not the same any more.
    fn pic_things(&mut self) {
        let Some(w) = self.work() else { return };
        let Some(p) = self.page() else { return };
        let boards = w.stands();
        let of: Vec<(u64, Transform, bool)> = w.shown.iter().enumerate().map(|(i, s)| (s.seen.mesh.id, w.scene.items.get(i).map_or(Transform::IDENTITY, |q| q.place), w.part.look(s.solid.id).hide)).chain(boards.iter().map(|b| (b.0.id, b.1, false))).collect();
        let same = p.of == of;
        if same && p.things.iter().zip(w.shown.iter().filter(|s| !w.part.look(s.solid.id).hide)).all(|(t, s)| t.stuff == stuff(w, s.solid.id)) { return; }
        let old = |id: u64| p.things.iter().find(|t| t.id == id);
        let mut things = vec![];
        for (i, s) in w.shown.iter().enumerate() {
            if of[i].2 { continue; }
            let stuff = stuff(w, s.solid.id);
            if let Some(t) = old(of[i].0) { things.push(Thing { place: of[i].1, stuff, ..t.clone() }); continue; }
            let m = &s.seen.mesh;
            let Some(shape) = app_picture::shape(&m.v, &m.tri) else { continue };
            things.push(Thing { id: m.id, shape, place: of[i].1, name: Some(s.solid.id), stuff, faces: s.solid.faces.clone(), bare: Arc::new(bare(w, i)) });
        }
        for (m, place, q) in &boards {
            let stuff = Stuff::Plain(q.color, q.metal, q.rough);
            if let Some(t) = old(m.id) { things.push(Thing { place: *place, stuff, ..t.clone() }); continue; }
            if let Some(shape) = app_picture::shape(&m.v, &m.tri) { things.push(Thing { id: m.id, shape, place: *place, name: None, stuff, faces: Arc::default(), bare: Arc::default() }); }
        }
        let mut points = vec![];
        for (s, o) in w.shown.iter().zip(&of) { if !o.2 { let v = &s.seen.mesh.v; points.extend(v.iter().step_by(v.len() / 12_000 + 1).map(|c| o.1.point(Vec3::new(f64::from(c[0]), f64::from(c[1]), f64::from(c[2]))))); } }
        let b = kern_math::Aabb3::from_points(points.iter().copied());
        let few = w.shown.iter().map(|s| s.seen.mesh.tri.len()).sum::<usize>() < 600_000;
        let Some(p) = &mut self.page else { return };
        (p.size, p.points, p.things, p.of, p.few) = (if b.is_empty() { 1.0 } else { b.size().norm() / 2.0 }, points, things, of, few);
        p.told = None;
    }

    /// The picture or the window has another shape: what was in the picture stays in it.
    fn pic_shape(&mut self) {
        let (Some((w, h)), Some(k)) = (self.pic().map(Pic::points), self.here.and_then(|h| self.pic_scale(h))) else { return };
        let new = (f64::from(w) / f64::from(h), k);
        let Some(p) = &mut self.page else { return };
        let old = std::mem::replace(&mut p.shape, new);
        if old == new || old.0 == 0.0 { return; }
        let (auto, whole) = (p.auto, p.whole_part);
        let Some(w) = self.work() else { return };
        let c = w.flight_end();
        if whole && (c.yaw, c.pitch, c.h, c.t) == (auto.yaw, auto.pitch, auto.h, auto.t) { self.pic_look(c.yaw, c.pitch, true); return; }
        let by = new.1 / old.1 * (old.0 / new.0).max(1.0);
        if let Some(p) = &mut self.page { p.auto.h *= by; }
        if let Some(w) = self.work_mut() { w.flight = None; w.scene.cam = Cam { h: c.h * by, ..c }; w.moved = true; }
    }

    /// Keeps the picture going. True while something moves by itself.
    pub fn pic_tick(&mut self) {
        self.pic_saves();
        if self.page.is_none() { return; }
        if self.page().is_none() { self.close_picture(); return; }
        self.pic_things();
        self.pic_shape();
        let (Some(f), Some(pic)) = (self.pic_frame(), self.pic().cloned()) else { return };
        let dots = f64::from(self.dots) * if self.pic_rough { 0.2 } else { 1.0 };
        let ring = self.worker.ringer();
        let most = self.pic_most;
        let quiet = self.saving.is_some();
        let Some(w) = self.work_mut() else { return };
        // the stage has the same perspective as the picture in its middle
        let fov = 2.0 * ((app_picture::opening(pic.lens) / 2.0).tan() * f64::from(w.room.h / f.h)).atan();
        if (w.scene.cam.fov - fov).abs() > 1e-12 { w.scene.cam.fov = fov; w.moved = true; }
        let st = stand(&w.scene.cam);
        let size = ((f64::from(f.w) * dots).round().max(16.0) as u32, (f64::from(f.h) * dots).round().max(16.0) as u32);
        let Some(p) = &mut self.page else { return };
        let look = app_picture::studio::look(&pic);
        let clean = if pic.clean { 1.0 } else { 0.0 };
        if p.view.is_none() && p.why.is_none() {
            match View::new(ViewOptions { samples: most, clean, ..ViewOptions::default() }, ring) { Ok(v) => p.view = Some(v), Err(e) => p.why = Some(e.to_string()) }
        }
        let Some(v) = &p.view else { return };
        let old = p.told.as_ref();
        if old.is_none_or(|o| o.0.power != pic.power) && let Err(e) = v.set_look(look) { p.why = Some(e.to_string()); }
        if old.is_none_or(|o| o.0.clean != pic.clean) && let Err(e) = v.set_clean(clean) { p.why = Some(e.to_string()); }
        let new = (pic, st, size);
        if p.told.as_ref() != Some(&new) {
            match p.set.update(&p.things, &new.0, st).and_then(|s| v.show(s, size.0, size.1)) { Ok(n) => { p.no = n; p.why = None; } Err(e) => p.why = Some(e.to_string()) }
            p.told = Some(new);
            p.turns.fetch_add(1, Ordering::Relaxed);
        }
        v.set_paused(p.paused || quiet);
        let now = v.progress();
        if p.progress.as_ref() != Some(&now) { if let Some(e) = &now.error { p.why = Some(e.to_string()); } p.speed.saw(&now); p.progress = Some(now); self.dirty = true; }
        if let Some(q) = v.picture() {
            let Some(shown) = p.told.as_ref().map(|t| &t.0) else { return };
            let kind = (shown.see_through(), shown.paper());
            let key = (q.scene(), q.samples(), q.cleaned() > 0.0, kind, q.srgb().as_ptr() as u64);
            if p.seen != Some(key) {
                p.photo = Some(Photo { w: q.width() as u32, h: q.height() as u32, px: Arc::new(soaked(&q, shown)) });
                (p.seen, p.fresh) = (Some(key), true);
                self.dirty = true;
            }
        }
        self.pic_small();
    }
    /// The picture has not come as far as it goes.
    pub fn pic_busy(&self) -> bool {
        self.saving.is_some() || self.page().is_some_and(|p| p.at_work.is_some() || !p.paused && p.why.is_none() && p.progress.as_ref().is_none_or(|g| g.scene != p.no || !matches!(g.activity, Activity::Finished | Activity::Failed | Activity::Empty)) || self.pic_next().is_some())
    }

    // ---- small pictures ----
    /// What a small picture shows, and a number that changes with it.
    fn pic_cell(&self, i: usize) -> Option<(Pic, Cam, u64)> {
        use std::hash::{Hash, Hasher};
        let (p, pic) = (self.page()?, self.pic()?);
        let aspect = CELL.0 as f64 / CELL.1 as f64;
        let mut q = Pic { coat: pic.coat, bodies: pic.bodies.clone(), faces: pic.faces.clone(), bare: pic.bare, ..Pic::default() };
        let view = |(_, yaw, pitch): (&str, f64, f64)| framed(&p.points, yaw.to_radians(), pitch.to_radians(), 50.0, aspect);
        let c = if let Some(r) = READY.get(i) {
            r.put(&mut q, p.size);
            if r.close { let mut c = framed(&p.points, -46f64.to_radians(), 24f64.to_radians(), r.lens, aspect); c.h *= 0.52; c } else { view(VIEWS[0]) }
        } else if let Some(v) = VIEWS.get(i - READY.len()) { view(*v) } else { cam(pic.kept.get(i - READY.len() - VIEWS.len())?, pic.lens) };
        let mut h = std::hash::DefaultHasher::new();
        format!("{q:?} {c:?}").hash(&mut h);
        for t in &p.things { (t.id, format!("{:?}", t.stuff)).hash(&mut h); }
        Some((q, c, h.finish()))
    }
    /// This small picture shows what it should, with all its light.
    #[cfg(test)]
    pub fn pic_fresh(&self, i: usize) -> bool { self.pic_cell(i).is_some_and(|c| self.page().is_some_and(|p| p.cells[i] == Some((c.2, true)))) }
    /// The next one, and whether it gets all its light: a rough one of each comes first.
    fn pic_next(&self) -> Option<(usize, bool)> {
        let p = self.page()?;
        if !p.few || self.pic_rough || p.things.is_empty() || self.saving.is_some() { return None; }
        let old = |fine: bool| (0..p.cells.len()).find(|i| self.pic_cell(*i).is_some_and(|c| p.cells[*i].is_none_or(|o| o.0 != c.2 || fine && !o.1))).map(|i| (i, fine));
        old(false).or_else(|| old(true))
    }
    /// Makes the next small picture, once the large one can be looked at.
    fn pic_small(&mut self) {
        let ready = |p: &Page| p.at_work.is_none() && p.progress.as_ref().is_some_and(|g| g.scene == p.no && (g.samples >= 1 || g.activity == Activity::Finished));
        if !self.page().is_some_and(ready) || self.grab.is_some() || self.work().is_some_and(|w| w.flight.is_some()) { return; }
        let Some((i, fine)) = self.pic_next() else { return };
        // shown half as large and with the noise taken out, ten look like many
        let most = self.pic_most.min(if fine { 10 } else { 1 });
        let (Some((q, c, key)), Some(p)) = (self.pic_cell(i), &mut self.page) else { return };
        p.at_work = Some(i);
        let (things, id, bench, turns) = (p.things.clone(), p.work, p.bench.clone(), p.turns.clone());
        let now = turns.load(Ordering::Relaxed);
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).max(1);
        self.worker.quiet(move || {
            let px = || -> app_picture::studio_render::Result<Vec<u8>> {
                let mut set = Set::default();
                let s = set.update(&things, &q, stand(&c))?;
                let r = bench.render(s, &Settings { width: CELL.0 as u32, height: CELL.1 as u32, samples: most, noise: 0.0, quick: !fine, look: app_picture::studio::look(&q), threads, ..Settings::default() }, || ())?;
                while !r.is_finished() {
                    if turns.load(Ordering::Relaxed) != now { r.cancel(); break; }
                    std::thread::sleep(Duration::from_millis(4));
                }
                Ok(soaked(&r.wait()?, &q))
            };
            let px = px();
            let again = matches!(px, Err(app_picture::Error::Cancelled));
            move |a: &mut App| {
                let Some(p) = a.page.as_mut().filter(|p| p.work == id) else { return };
                p.at_work = None;
                if again { return; }
                p.cells[i] = Some((key, fine));
                if let Ok(px) = px {
                    let (x, y) = (i % ROW * CELL.0, i / ROW * CELL.1);
                    for r in 0..CELL.1 { p.small[((y + r) * PIC.0 + x) * 4..][..CELL.0 * 4].copy_from_slice(&px[r * CELL.0 * 4..][..CELL.0 * 4]); }
                    p.sheets.retain(|s| s.0 != SMALL);
                    p.sheets.push((SMALL, p.small.clone()));
                }
                a.dirty = true;
            }
        });
    }
    /// Another graphics card has nothing of it yet.
    pub fn pic_again(&mut self) { if let Some(p) = &mut self.page { p.sheets = balls().map(|b| (BALLS, b)).into_iter().chain([(SMALL, p.small.clone())]).collect(); p.fresh = true; } }

    // ---- a file ----
    /// A photo becomes the light: chosen, or dropped on the window.
    pub fn pic_photo(&mut self, from: PathBuf) {
        let Some(id) = self.page().map(|p| p.work) else { self.tell("A photo can light a part: open Picture first, then drop it there", None); return };
        self.worker.later(move |_| {
            let r = app_picture::photo::read(&from);
            move |a: &mut App| match r {
                Ok(f) if a.page().is_some_and(|p| p.work == id) => a.pic_set(|p| (p.light, p.photo) = (Light::Photo, Some(Arc::new(f)))),
                Ok(_) => {}
                Err(e) => a.tell(&format!("This photo cannot be used: {e}"), None),
            }
        });
    }
    pub fn pic_photo_dialog(&mut self) { crate::dialog::photo(self, |a, p| a.pic_photo(p)); }
    /// What pictures of one kind have in common that says how long they take.
    fn pic_kind(pic: &Pic) -> String { format!("{} {} {}", if matches!(app_picture::card_state(), app_picture::CardState::Ready(_)) { "card" } else { "processor" }, if pic.film > 0 { "film" } else { "picture" }, pic.samples) }
    /// Seconds that the file will take: from how fast the picture on the screen gets better, and from how it went the last time.
    pub fn pic_takes(&self) -> Option<f64> {
        let (p, f, pic) = (self.page()?, self.pic_frame()?, self.pic()?);
        let pass = p.speed.pass()?;
        let ((w, h), pictures) = if pic.film > 0 { let (s, _) = film::size(pic); (s, pic.film * film::RATE) } else { (pic.points(), 1) };
        let samples = if pic.film > 0 { film::size(pic).1 } else { pic.samples };
        let here = f64::from(f.w * self.dots) * f64::from(f.h * self.dots);
        let light = pass / here * f64::from(w) * f64::from(h) * f64::from(samples);
        let clean = if pic.clean { app_picture::cleaning_time(w, h).map_or(0.0, |d| d.as_secs_f64()) } else { 0.0 };
        let kind = Self::pic_kind(pic);
        let last = self.set.paces.iter().find(|k| k.0 == kind).map_or(1.0, |k| k.1);
        Some(thought(light, clean, pic.film == 0 && pic.samples == 256, kind.starts_with("card")) * f64::from(pictures) * last)
    }
    /// A file is ready: the next time it is known better. It counts as much as all before, as other programs may have slowed it down.
    pub fn pic_took(&mut self, pic: &Pic, begun: std::time::Instant, thought: Option<f64>) {
        let Some(thought) = thought.filter(|t| *t > 0.0) else { return };
        let kind = Self::pic_kind(pic);
        let now = begun.elapsed().as_secs_f64() / thought;
        match self.set.paces.iter_mut().find(|k| k.0 == kind) { Some(k) => k.1 = (k.1 * now.sqrt()).clamp(0.05, 20.0), None => self.set.paces.push((kind, now.clamp(0.05, 20.0))) }
        self.keep_settings();
    }
    pub fn pic_save(&mut self) {
        let Some(w) = self.work() else { return };
        if self.saving.is_some() { return; }
        let (title, kind) = if w.part.pic.film > 0 { ("Save video", ("MP4", "mp4")) } else { ("Save picture", ("PNG", "png")) };
        let name = format!("{}.{}", crate::files::safe(&w.part.name), kind.1);
        crate::dialog::save(self, title, &name, kind, |a, p| a.pic_write(p));
    }
    pub fn pic_write(&mut self, to: PathBuf) {
        self.pic_tick();
        let (Some(pic), Some(p)) = (self.pic().cloned(), self.page()) else { return };
        let to = if to.extension().is_some() { to } else { to.with_extension(if pic.film > 0 { "mp4" } else { "png" }) };
        if pic.film > 0 {
            let Some(w) = self.work() else { return };
            let (size, samples) = film::size(&pic);
            let stands = around(&p.points, &Cam { fov: app_picture::opening(pic.lens), ..w.scene.cam }, f64::from(size.0) / f64::from(size.1), self.pic_most.min(pic.film.clamp(1, 60) * film::RATE));
            let order = film::Order { things: p.things.clone(), pic: pic.clone(), stands, size, samples: samples.min(self.pic_most.max(1)) };
            let thought = self.pic_takes();
            self.saving = Some(Saving { begun: std::time::Instant::now(), thought, render: None, film: Some(Turning::start(order, self.worker.ringer())), to, pic, progress: None, far: None });
            self.dirty = true;
            return;
        }
        let (w, h) = pic.points();
        let (begun, thought) = (std::time::Instant::now(), self.pic_takes());
        let set = Settings { width: w, height: h, samples: pic.samples.clamp(1, 4096).min(self.pic_most.max(1)), noise: app_picture::noise(pic.samples), clean: if pic.clean { 1.0 } else { 0.0 }, look: app_picture::studio::look(&pic), ..Settings::default() };
        match app_picture::render_with(p.set.scene(), &set, self.worker.ringer()) {
            Ok(r) => self.saving = Some(Saving { begun, thought, render: Some(r), film: None, to, pic, progress: None, far: None }),
            Err(e) => self.tell(&format!("That did not work: {e}"), None),
        }
        self.dirty = true;
    }
    pub fn pic_stop_saving(&mut self) { if let Some(s) = self.saving.take() { if let Some(r) = &s.render { r.cancel(); } let film = s.film.is_some(); drop(s); self.pic_card(); self.tell(if film { "The video was not saved" } else { "The picture was not saved" }, None); } }
    fn pic_saves(&mut self) {
        let Some(s) = &mut self.saving else { return };
        if let Some(f) = &s.film {
            let far = f.far();
            if s.far != Some(far) { s.far = Some(far); self.dirty = true; }
            if let Some(made) = f.file() {
                let (to, pic, begun, thought) = (s.to.clone(), s.pic.clone(), s.begun, s.thought);
                (s.film, self.dirty) = (None, true);
                self.worker.later(move |_| { let done = made.and_then(|b| app_doc::file::replace(&to, &b)); move |a: &mut App| { a.saving = None; if done.is_ok() { a.pic_took(&pic, begun, thought); } a.pic_card(); a.exported(&to, done); } });
            }
            return;
        }
        let Some(r) = &s.render else { return };
        let now = r.progress();
        if s.progress.as_ref() != Some(&now) { s.progress = Some(now); self.dirty = true; }
        if !r.is_finished() { return; }
        let (Some(r), to, pic, begun, thought) = (s.render.take(), s.to.clone(), s.pic.clone(), s.begun, s.thought) else { return };
        let kept = pic.clone();
        self.worker.later(move |_| {
            let done = r.wait().map_err(|e| e.to_string()).and_then(|p| { let b = written(&p, &pic).ok_or("no picture")?; app_doc::file::replace(&to, &if pic.size == Size::A4 { with_dots(b, 300.0) } else { b }) });
            move |a: &mut App| { a.saving = None; if done.is_ok() { a.pic_took(&kept, begun, thought); } a.pic_card(); a.exported(&to, done); }
        });
    }
}

/// The file. Alpha is only in it when something can be seen through it.
fn written(p: &Picture, pic: &Pic) -> Option<Vec<u8>> {
    let mut px = app_picture::finished(p, pic);
    let clear = pic.see_through();
    if !clear { px = px.chunks_exact(4).flat_map(|q| [q[0], q[1], q[2]]).collect(); }
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, p.width() as u32, p.height() as u32);
    e.set_color(if clear { png::ColorType::Rgba } else { png::ColorType::Rgb });
    e.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    e.write_header().ok()?.write_image_data(&px).ok()?;
    Some(out)
}
/// Tells a printer how large the picture is on paper.
fn with_dots(mut png: Vec<u8>, inch: f64) -> Vec<u8> {
    let n = ((inch / 0.0254).round() as u32).to_be_bytes();
    let body: Vec<u8> = b"pHYs".iter().chain(&n).chain(&n).copied().chain([1]).collect();
    let mut c = 9u32.to_be_bytes().to_vec();
    c.extend(&body);
    c.extend(crate::export::crc(&body).to_be_bytes());
    // right behind the first piece, which has 8 + 25 bytes with the mark of the file
    if png.len() > 33 { png.splice(33..33, c); }
    png
}

/// Places of the camera all around the part, one for each picture of a film, and how far it has gone. A part that is seen whole
/// at the beginning stays in the frame when its long side comes round; a close look stays as close as it is.
fn around(points: &[Vec3], cam: &Cam, aspect: f64, pictures: u32) -> Vec<(Stand, f64)> {
    let middle = kern_math::Aabb3::from_points(points.iter().copied()).center();
    let tan = (cam.fov / 2.0).tan();
    let at = |i: u32| {
        // the camera goes clockwise, so the part turns counterclockwise as on a turntable
        let turn = -std::f64::consts::TAU * f64::from(i) / f64::from(pictures);
        let ((s, c), d) = (turn.sin_cos(), cam.t - middle);
        (Cam { yaw: cam.yaw + turn, t: middle + Vec3::new(d.x * c - d.y * s, d.x * s + d.y * c, d.z), ..*cam }, turn)
    };
    let needs = |c: &Cam| {
        let e = c.eye(1.0, 1.0, kern_math::Aabb3::EMPTY);
        points.iter().map(|p| { let d = *p - c.t; d.dot(e.z) * tan + d.dot(e.y).abs().max(d.dot(e.x).abs() / aspect) }).fold(0.0, f64::max)
    };
    let mut h = cam.h;
    if needs(cam) <= h * 1.001 { for i in 0..pictures { h = h.max(needs(&at(i).0) * 1.05); } }
    (0..pictures).map(|i| { let (c, turn) = at(i); (stand(&Cam { h, ..c }), turn) }).collect()
}

fn frame_in(r: Rect, (w, h): (u32, u32)) -> Rect {
    let aspect = w as f32 / h as f32;
    // either beside the cube, or below it
    let fit = |side: f32, high: f32| { let (a, b) = ((r.w - 2.0 * side).max(60.0), (r.h - 2.0 * high).max(60.0)); if a / b > aspect { (b * aspect, b) } else { (a, a / aspect) } };
    let (a, b) = (fit(122.0, 58.0), fit(28.0, 112.0));
    let (w, h) = if a.0 > b.0 { a } else { b };
    rect((r.x + (r.w - w) / 2.0).round(), (r.y + (r.h - h) / 2.0).round(), w.round(), h.round())
}

/// How long something takes, as people say it.
pub fn lasts(d: Duration) -> String { let s = d.as_secs_f64(); if s < 1.5 { "1 s".into() } else if s < 90.0 { format!("{} s", s.round()) } else if s < 5400.0 { format!("{} min", (s / 60.0).round()) } else { format!("{} h", (s / 360.0).round() / 10.0) } }

impl Work {
    /// Which way the skin of the part looks at a place on a face: outwards.
    fn skin_at(&self, body: usize, face: usize, p: Vec3) -> Option<Vec3> {
        let m = &self.shown.get(body)?.seen.mesh;
        let v = |i: u32| { let c = m.v[i as usize]; (Vec3::new(f64::from(c[0]), f64::from(c[1]), f64::from(c[2])), Vec3::new(f64::from(c[3]), f64::from(c[4]), f64::from(c[5]))) };
        let mut best = (f64::MAX, None);
        for t in m.tri.iter().filter(|t| m.v[t[0] as usize][6].to_bits() as usize == face) {
            let [a, b, c] = t.map(v);
            let n = (b.0 - a.0).cross(c.0 - a.0);
            let l = n.dot(n);
            if l < 1e-18 { continue; }
            // the shares of the three corners, held inside the triangle
            let s = [(b.0 - p).cross(c.0 - p).dot(n) / l, (c.0 - p).cross(a.0 - p).dot(n) / l, (a.0 - p).cross(b.0 - p).dot(n) / l].map(|v| v.clamp(0.0, 1.0));
            let sum = s[0] + s[1] + s[2];
            let q = (a.0 * s[0] + b.0 * s[1] + c.0 * s[2]) * (1.0 / sum);
            let d = q.dist(p);
            if d < best.0 { best = (d, (a.1 * s[0] + b.1 * s[1] + c.1 * s[2]).normalized()); }
        }
        best.1
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_speed_is_that_of_now() {
        let mut v = Speed::default();
        let mut saw = |scene, samples, s: f64| { v.saw(&Progress { activity: Activity::Rendering, scene, samples, of: 24, elapsed: Duration::from_secs_f64(s), left: None, error: None }); v.pass() };
        // 30 s until the card is ready, then half a second for each pass
        assert_eq!(saw(1, 2, 30.0), None);
        for n in [4, 6, 8, 12, 16, 20] { saw(1, n, 30.0 + f64::from(n) / 2.0); }
        assert!((saw(1, 24, 42.0).unwrap() - 0.5).abs() < 1e-9);
        // taking the noise out is no pass
        assert!((saw(1, 24, 60.0).unwrap() - 0.5).abs() < 1e-9);
        // another scene begins anew
        assert_eq!(saw(2, 1, 0.1), None);
        assert!((saw(2, 4, 0.4).unwrap() - 0.1).abs() < 1e-9);
    }

    #[test]
    fn everything_stands_in_the_frame() {
        let p: Vec<Vec3> = (0..8).map(|i| Vec3::new(f64::from(i & 1) * 200.0, f64::from(i >> 1 & 1) * 60.0, f64::from(i >> 2) * 25.0)).collect();
        for lens in [28.0, 50.0, 100.0] { for aspect in [0.6, 1.0, 1.78] { for (n, yaw, pitch) in VIEWS {
            let c = framed(&p, yaw.to_radians(), pitch.to_radians(), lens, aspect);
            let e = c.eye(aspect * 1000.0, 1000.0, kern_math::Aabb3::from_points(p.iter().copied()));
            let mut far = 0.0f64;
            for q in &p { let (x, y, w) = e.project(*q); assert!(w > 0.0); far = far.max((x / (aspect * 500.0) - 1.0).abs()).max((y / 500.0 - 1.0).abs()); }
            assert!((0.6..0.97).contains(&far), "{n}, {lens} mm, {aspect}: {far}");
        } } }
    }
    #[test]
    fn a_turning_part_stays_in_the_frame() {
        // long and thin, seen from its end
        let points: Vec<Vec3> = (0..8).map(|i| Vec3::new([20.0, 220.0][i & 1], [-10.0, 10.0][i >> 1 & 1], [0.0, 15.0][i >> 2])).collect();
        let (aspect, lens) = (16.0 / 9.0, 50.0);
        let start = framed(&points, 0.1, 0.4, lens, aspect);
        let out = |s: &Stand, wide: f64| {
            let z = (s.at - s.target).normalized().unwrap();
            let (x, tan) = (s.up.cross(z), (app_picture::opening(lens) / 2.0).tan());
            points.iter().any(|p| { let d = *p - s.at; let far = -d.dot(z) * tan * wide; d.dot(x).abs() > far * aspect || d.dot(s.up).abs() > far })
        };
        let all = around(&points, &start, aspect, 48);
        assert_eq!(all.len(), 48);
        assert!(all.iter().all(|(s, _)| !out(s, 1.0)));
        // and it is not smaller than it has to be
        assert!(all.iter().any(|(s, _)| out(s, 0.9)));
        // the turn is whole, and the distance stays the same
        assert!((all[47].1 + std::f64::consts::TAU * 47.0 / 48.0).abs() < 1e-9);
        let far = |s: &Stand| (s.at - s.target).norm();
        assert!(all.iter().all(|(s, _)| (far(s) - far(&all[0].0)).abs() < 1e-6));
        // a close look stays close
        let close = around(&points, &Cam { h: start.h * 0.3, ..start }, aspect, 48);
        assert!((far(&close[0].0) / far(&stand(&start)) - 0.3).abs() < 1e-6);
    }
    #[test]
    fn the_frame_leaves_room_for_the_cube() {
        let r = rect(272.0, 102.0, 1040.0, 808.0);
        for s in [(1920, 1080), (1080, 1080), (2480, 3508), (4000, 500)] {
            let f = frame_in(r, s);
            assert!(f.right() < r.right() - 116.0 || f.y >= r.y + 110.0, "{s:?}: {f:?}");
            assert!((f.w / f.h - s.0 as f32 / s.1 as f32).abs() < 0.02 * s.0 as f32 / s.1 as f32 && f.x >= r.x && f.y >= r.y);
            assert!((f.mid().x - r.mid().x).abs() <= 1.0 && (f.mid().y - r.mid().y).abs() <= 1.0);
        }
    }
    #[test]
    fn a_picture_knows_its_size_on_paper() {
        let mut b = vec![];
        { let mut e = png::Encoder::new(&mut b, 2, 2); e.set_color(png::ColorType::Rgb); e.write_header().unwrap().write_image_data(&[9; 12]).unwrap(); }
        let r = png::Decoder::new(std::io::Cursor::new(with_dots(b, 300.0))).read_info().unwrap();
        let d = r.info().pixel_dims.unwrap();
        assert_eq!((d.xppu, d.yppu, d.unit), (11811, 11811, png::Unit::Meter));
    }
}

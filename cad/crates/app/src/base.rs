//! Base pictures: a photo, a scan or a screenshot that lies on a flat place, in its true size, to draw over or to trace.
//! Two points in it with a known distance say how large it is.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::*;
use crate::num::{Info, N, place};
use crate::sketch::bring::{Sheet as Drawn, Trace};
use crate::theme::{T, mid};
use crate::tools::whole;
use crate::view::marks::{Ink, Plate};
use crate::view::{V, stage::tag};
use crate::work::Work;
use app_doc::app_sketch::FAR;
use app_doc::steps::{Does, Image, Kind, Num, On};
use app_picture::base::{Points, pack, unpack};
use app_stage::{Print, Sheet};
use app_ui::el::{Drag, Put, row};
use app_ui::geom::{Color, Pt, pt};
use kern_math::{Frame, Vec2, Vec3};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// What a base picture may be.
pub const ENDS: [&str; 3] = ["png", "jpg", "jpeg"];
/// The real distance between the two points.
pub const DIST: &str = "base far";
pub const HIGH: &str = "base high";
/// How far a new picture reaches, as long as nobody has said more.
const USUAL: f64 = 100.0;
/// How near the pointer has to be to a point or a corner, in pixels of the screen.
const NEAR: f32 = 12.0;

/// What the tool for it holds.
#[derive(Clone, Debug, Default)]
pub struct Hand {
    /// The next clicks set points.
    pub setting: bool,
    /// In the picture: from its middle to the right and up, in parts of its width.
    pub pins: Vec<Vec2>,
    hold: Option<Hold>,
    /// The sketch that was open when it came, to go back to.
    pub back: Option<u32>,
}
#[derive(Clone, Copy, Debug)]
enum Hold { /** The two points are being set, with two clicks or one drag. */ Line, /** One of the two points. */ Pin(usize), /** A corner: the one across stays. */ Corner(usize), /** All of it, from here. */ All { from: Vec2, x: f64, y: f64 } }

/// Where a picture lies on its plane.
#[derive(Clone, Copy, Debug)]
pub struct Laid { pub frame: Frame, pub c: Vec2, pub w: f64, pub h: f64, /** What one to the right and one up in the picture are on the plane. */ pub x: Vec2, pub y: Vec2 }
impl Laid {
    /// A place in the picture on its plane.
    pub fn on(&self, q: Vec2) -> Vec2 { self.c + (self.x * q.x + self.y * q.y) * self.w }
    /// The other way round.
    pub fn of(&self, p: Vec2) -> Vec2 { let d = p - self.c; Vec2::new(d.dot(self.x), d.dot(self.y)) * (1.0 / self.w) }
    pub fn space(&self, q: Vec2) -> Vec3 { let p = self.on(q); self.frame.to_world(Vec3::new(p.x, p.y, 0.0)) }
    /// From the lower left one around to the upper left one, as the picture itself is looked at.
    fn corners(&self) -> [Vec2; 4] { let k = self.h / self.w / 2.0; [(-0.5, -k), (0.5, -k), (0.5, k), (-0.5, k)].map(|(x, y)| Vec2::new(x, y)) }
    fn has(&self, q: Vec2) -> bool { q.x.abs() <= 0.5 && q.y.abs() <= self.h / self.w / 2.0 }
}

/// The points of a picture as the card takes them.
pub fn print(p: Points) -> Print {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let mut levels = vec![];
    let mut p = p;
    while p.w > 1 || p.h > 1 { let q = p.half(); levels.push((p.w as u32, p.h as u32, std::mem::replace(&mut p, q).px)); }
    levels.push((p.w as u32, p.h as u32, p.px));
    Print { id: NEXT.fetch_add(1, Ordering::Relaxed), levels }
}

/// Pictures of a part that are read already. None for one that is being read or cannot be.
pub type Prints = Vec<(Arc<String>, Option<Arc<Print>>)>;

impl Work {
    pub fn image(&self, id: u32) -> Option<&Image> { if let Does::Image(q) = &self.part.step(id)?.does { Some(q) } else { None } }
    pub fn laid(&self, id: u32) -> Option<Laid> {
        let q = self.image(id)?;
        let n = |v: &Num| self.vals.num(v).ok().filter(|v| v.is_finite());
        let (frame, w) = (self.frame(&q.on)?, n(&q.w)?.max(1e-3));
        let (s, c) = n(&q.turn)?.to_radians().sin_cos();
        let x = Vec2::new(c, s);
        Some(Laid { frame, c: Vec2::new(n(&q.x)?, n(&q.y)?), w, h: w * f64::from(q.size.1.max(1)) / f64::from(q.size.0.max(1)), x: if q.flip { x * -1.0 } else { x }, y: Vec2::new(-s, c) })
    }
    /// The pictures that show: up to the step that is looked at, without those that are switched off.
    pub fn images(&self) -> impl Iterator<Item = (u32, &Image)> { self.part.steps.iter().take(self.upto().unwrap_or(self.part.now)).filter(|s| !s.off).filter_map(|s| if let Does::Image(q) = &s.does { Some((s.id, q)) } else { None }) }
    fn print_of(&self, q: &Image) -> Option<&Arc<Print>> { self.prints.iter().find(|p| Arc::ptr_eq(&p.0, &q.data) || p.0 == q.data)?.1.as_ref() }
    /// What the stage shows of them.
    pub fn image_sheets(&self) -> Vec<Sheet> {
        if self.film.is_some() { return vec![]; }
        self.images().filter_map(|(id, q)| {
            let l = self.laid(id)?;
            Some(Sheet { print: self.print_of(q)?.clone(), at: l.corners().map(|c| l.space(c)), alpha: 1.0 - q.clear.min(95) as f32 / 100.0, over: q.over })
        }).collect()
    }
    /// How far they reach, for the view of everything.
    pub fn image_corners(&self) -> Vec<Vec3> { self.images().filter_map(|(id, _)| self.laid(id)).flat_map(|l| l.corners().map(|c| l.space(c))).collect() }
    /// The same of those that lie on this plane, in its numbers.
    pub fn images_on(&self, f: &Frame) -> Vec<(u32, [Vec2; 4])> {
        self.images().filter_map(|(id, _)| { let l = self.laid(id)?; let at = l.corners().map(|c| f.to_local(l.space(c))); at.iter().all(|p| p.z.abs() < 1e-6).then(|| (id, at.map(|p| Vec2::new(p.x, p.y)))) }).collect()
    }
    /// The picture under the pointer that is nearest to the eye.
    pub fn image_under(&self, p: Pt) -> Option<u32> {
        self.images().filter_map(|(id, _)| { let l = self.laid(id)?; let (q, t) = self.on_flat(p, &l.frame)?; l.has(l.of(q)).then_some((t, id)) }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    fn base(&self) -> Option<(u32, &Hand, Laid)> { let t = self.tool.as_ref().filter(|t| t.id == "image")?; let id = t.step?; Some((id, &t.base, self.laid(id)?)) }
    fn near(&self, l: &Laid, all: &[Vec2], p: Pt) -> Option<usize> { all.iter().map(|q| (self.seen_at(l.space(*q)) - p).len()).enumerate().filter(|d| d.1 < NEAR).min_by(|a, b| a.1.total_cmp(&b.1)).map(|d| d.0) }
    pub fn base_grabs(&self, p: Pt) -> bool { self.base().is_some_and(|(_, h, l)| self.near(&l, &h.pins, p).is_some() || !h.setting && self.near(&l, &l.corners(), p).is_some()) }
}

/// Steps that suit the view: a tenth of what a few pixels are.
fn even(v: f64, px: f64) -> f64 { let k = 10f64.powf((px * 2.0).max(1e-9).log10().floor()); (v / k).round() * k }

impl App {
    // ---- in ----
    pub fn image_dialog(&mut self) { crate::dialog::base(self, |a, p| a.bring_image(p, None)); }
    /// Puts a picture on the plane that is picked, on the one of the open sketch, or on the ground. `instead` changes the one of a step.
    pub fn bring_image(&mut self, p: PathBuf, instead: Option<u32>) {
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let hold = self.long(say!("Reading {name}"));
        self.worker.later(move |_| {
            let r = std::fs::metadata(&p).map_err(|e| Said::from(e.to_string())).and_then(|m| if m.len() > 1 << 28 { Err(say!("it is larger than 256 MB")) } else { std::fs::read(&p).map_err(|e| Said::from(e.to_string())) }).and_then(|b| pack(&b)).map(|(t, p)| (t, (p.w as u32, p.h as u32), print(p)));
            move |a: &mut App| {
                drop(hold);
                match r { Ok((data, size, print)) => a.take_image(Image { name, data: Arc::new(data), size, ..Image::default() }, Arc::new(print), instead), Err(e) => a.tell(&say!("{name} cannot be used: {e}"), None) }
            }
        });
    }
    fn take_image(&mut self, q: Image, print: Arc<Print>, instead: Option<u32>) {
        if let Some(id) = instead.filter(|id| self.work().is_some_and(|w| w.image(*id).is_some())) {
            if let Some(w) = self.work_mut() { w.prints.push((q.data.clone(), Some(print))); }
            let f = move |d: &mut Does| if let Does::Image(o) = d { (o.name, o.data, o.size) = (q.name, q.data, q.size); };
            if self.tool().is_some_and(|t| t.step == Some(id)) { self.alter_tool(f); } else { self.alter(|p| if let Some(s) = p.step_mut(id) { f(&mut s.does); }); }
            return;
        }
        if self.work().is_none_or(|w| w.asm.is_some()) { self.new_part(); }
        self.close_picture();
        self.close_paper();
        self.close_trial();
        self.close_make();
        let back = self.session().map(|s| s.step);
        let at = back.and_then(|id| self.work()?.part.step(id)).and_then(|s| if let Does::Sketch(k) = &s.does { Some(k.on.clone()) } else { None });
        if back.is_some() { self.leave_sketch(true); }
        if self.tool().is_some() { self.leave_tool(true); }
        // a sketch that was still empty is gone now
        let back = back.filter(|id| self.work().is_some_and(|w| w.part.step(*id).is_some()));
        let Some(w) = self.work_mut() else { return };
        let on = at.or_else(|| w.sel.first().filter(|_| w.sel.len() == 1).and_then(|p| w.on_of(&p.what))).unwrap_or(On::Top);
        w.prints.push((q.data.clone(), Some(print)));
        // the longer side is as long as usual
        let (a, b) = (f64::from(q.size.0), f64::from(q.size.1));
        let wide = USUAL * (a / a.max(b));
        self.note_used("image");
        self.open_step("image", Does::Image(Image { on, w: whole(wide), ..q }), None);
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.base = Hand { setting: true, back, ..Hand::default() }; }
        self.face_image();
    }
    /// Looks straight at the picture in hand, so that points can be hit.
    pub fn face_image(&mut self) {
        let Some(f) = self.work().and_then(|w| w.base()).map(|b| b.2.frame) else { return };
        let (now, ms) = (self.clock, self.flight());
        let Some(w) = self.work_mut() else { return };
        w.planes.clear();
        let (yaw, pitch) = w.scene.cam.facing(f.z());
        let to = w.best(yaw, pitch, app_stage::cam::FLAT);
        w.fly(to, now, ms);
        w.own_view = false;
    }
    /// Pictures that came with a file are read beside the window.
    pub fn read_images(&mut self) {
        let Some(w) = self.work_mut() else { return };
        // nobody else knows these any more, not even undo
        w.prints.retain(|p| Arc::strong_count(&p.0) > 1);
        let want: Vec<Arc<String>> = w.part.steps.iter().filter_map(|s| if let Does::Image(q) = &s.does { Some(&q.data) } else { None }).filter(|d| !w.prints.iter().any(|p| Arc::ptr_eq(&p.0, d) || p.0 == **d)).cloned().collect();
        let id = w.id;
        for d in want {
            if let Some(w) = self.work_mut() { w.prints.push((d.clone(), None)); }
            self.worker.later(move |_| {
                let r = unpack(&d).map(|p| Arc::new(print(p)));
                move |a: &mut App| match r {
                    Ok(p) => if let Some(w) = a.works.iter_mut().find(|w| w.id == id) { for q in w.prints.iter_mut().filter(|q| Arc::ptr_eq(&q.0, &d)) { q.1 = Some(p.clone()); } w.moved = true; },
                    Err(e) => a.tell(&say!("A canvas cannot be shown: {e}"), None),
                }
            });
        }
    }
    /// The tool is done, whichever it is. The sketch that a picture was called from opens again.
    pub fn image_done(&mut self, keep: bool) {
        let back = self.tool().and_then(|t| t.base.back);
        self.leave_tool(keep);
        if let Some(k) = back && self.work().is_some_and(|w| w.part.step(k).is_some()) { self.open_sketch(k); }
    }

    // ---- the pointer ----
    fn hand(&mut self) -> Option<&mut Hand> { self.work_mut()?.tool.as_mut().filter(|t| t.id == "image").map(|t| &mut t.base) }
    pub fn image_click(&mut self, p: Pt) {
        let Some((_, h, l)) = self.work().and_then(|w| w.base()) else { return };
        if !h.setting { return; }
        let Some(q) = self.work().and_then(|w| w.on_flat(p, &l.frame)).map(|q| l.of(q.0)).filter(|q| l.has(*q)) else { self.tell(say!("Click a point in the picture"), None); return };
        let Some(h) = self.hand() else { return };
        h.pins.push(q);
        let both = h.pins.len() == 2;
        if both { h.setting = false; }
        self.dirty = true;
        if both { let n = N::Own(DIST); let k = place("tool", &n); self.type_into(n, k, None); }
    }
    pub fn image_down(&mut self, d: &Drag) -> bool {
        let Some(w) = self.work() else { return false };
        let Some((id, h, l)) = w.base() else { return false };
        let hold = if let Some(i) = w.near(&l, &h.pins, d.at) { Hold::Pin(i) }
            else if let Some(i) = w.near(&l, &l.corners(), d.at).filter(|_| !h.setting) { Hold::Corner(i) }
            else if h.setting { Hold::Line }
            else { let Some(q) = w.on_flat(d.at, &l.frame).map(|q| q.0).filter(|q| l.has(l.of(*q))) else { return false }; Hold::All { from: q, x: l.c.x, y: l.c.y } };
        let _ = id;
        if let Some(h) = self.hand() { h.hold = Some(hold); }
        true
    }
    pub fn image_drag(&mut self, d: &Drag) {
        let Some(w) = self.work() else { return };
        let Some((id, h, l)) = w.base() else { return };
        let (Some(hold), Some((p, _))) = (h.hold, w.on_flat(d.at, &l.frame)) else { return };
        let px = w.eye().pixel(l.frame.to_world(Vec3::new(p.x, p.y, 0.0)));
        let to = match hold {
            Hold::Line => { if d.moved && h.pins.is_empty() { self.image_click(d.from); } self.dirty = true; return; }
            Hold::Pin(i) => { let q = l.of(p); if l.has(q) && let Some(h) = self.hand() { h.pins[i] = q; } self.dirty = true; return; }
            Hold::All { from, x, y } => Vec3::new(even(x + p.x - from.x, px), even(y + p.y - from.y, px), 0.0),
            Hold::Corner(i) => {
                let c = l.corners();
                let (a, way) = (l.on(c[(i + 2) % 4]), l.on(c[i]) - l.on(c[(i + 2) % 4]));
                let k = ((p - a).dot(way) / way.norm2()).max(1e-3);
                let w = even(l.w * k, px).max(px * 10.0);
                let m = a + way * (w / l.w / 2.0);
                Vec3::new(m.x, m.y, w)
            }
        };
        self.change(true, |p| { if let Some(Does::Image(q)) = p.step_mut(id).map(|s| &mut s.does) { (q.x, q.y) = (whole(to.x), whole(to.y)); if to.z > 0.0 { q.w = whole(to.z); } } Ok(()) }).ok();
    }
    pub fn image_up(&mut self, d: &Drag) { let hold = self.hand().and_then(|h| h.hold.take()); if matches!(hold, Some(Hold::Line)) { self.image_click(d.at); } else { self.settle(); } }
    pub fn image_drop(&mut self) { if let Some(h) = self.hand() { h.hold = None; } self.settle(); }

    // ---- its numbers ----
    pub fn image_info(&self, k: &str) -> Option<Info> {
        let (_, h, l) = self.work()?.base()?;
        let (value, name) = match k { DIST => { let [a, b] = h.pins[..] else { return None }; (a.dist(b) * l.w, say!("Real distance")) } _ => (l.h, say!("Height")) };
        Some(Info { value: (value * 1e4).round() / 1e4, sign: "", kind: Kind::Length, min: 1e-3, max: FAR, sum: None, drives: None, name: name.into() })
    }
    pub fn image_number(&mut self, k: &str, v: f64) {
        let Some((_, h, l)) = self.work().and_then(|w| w.base()) else { return };
        if !(v > 0.0) { return; }
        // the first point stays where it is
        let (now, first) = match k { DIST => { let [a, b] = h.pins[..] else { return }; (a.dist(b) * l.w, a) } _ => (l.h, Vec2::ZERO) };
        if now < 1e-12 { self.tell(say!("Both points are the same"), None); return; }
        let w = l.w * v / now;
        if w > FAR { self.tell(say!("That would make it too large"), None); return; }
        let c = l.on(first) - (l.on(first) - l.c) * (w / l.w);
        self.lay(Some(w), c, None);
        self.face_image();
    }
    fn lay(&mut self, w: Option<f64>, c: Vec2, turn: Option<f64>) {
        self.alter_tool(|d| if let Does::Image(q) = d {
            if let Some(w) = w { q.w = Num::from((w * 1e6).round() / 1e6); }
            (q.x, q.y) = (whole(c.x), whole(c.y));
            if let Some(t) = turn { q.turn = whole(t); }
        });
    }
    /// Turns it so that the line through both points runs level or upright, whichever is nearer.
    pub fn image_level(&mut self) {
        let Some(w) = self.work() else { return };
        let Some((id, h, l)) = w.base() else { return };
        let ([a, b], Some(now)) = (&h.pins[..], w.image(id).and_then(|q| w.vals.num(&q.turn).ok())) else { return };
        let (p, d) = (l.on(*a), l.on(*b) - l.on(*a));
        let is = d.y.atan2(d.x).to_degrees();
        let by = (is / 90.0).round() * 90.0 - is;
        let (s, c) = by.to_radians().sin_cos();
        let m = l.c - p;
        let turn = (now + by + 180.0).rem_euclid(360.0) - 180.0;
        self.lay(None, p + Vec2::new(m.x * c - m.y * s, m.x * s + m.y * c), Some(turn));
    }
    /// The first point comes to the origin.
    pub fn image_origin(&mut self) { let Some((_, h, l)) = self.work().and_then(|w| w.base()) else { return }; let Some(a) = h.pins.first() else { return }; let c = l.c - l.on(*a); self.lay(None, c, None); }
    fn image_points(&mut self) { if let Some(h) = self.hand() { h.setting = true; h.pins.clear(); } self.typing = None; self.dirty = true; }

    // ---- traced ----
    /// The outlines of a picture as a drawing: into the open sketch, or into a new one on the same plane.
    pub fn trace_image(&mut self, id: u32) {
        if self.tool().is_some() && self.session().is_none() { self.image_done(true); }
        let Some(w) = self.work() else { return };
        let (Some(q), Some(l)) = (w.image(id), w.laid(id)) else { return };
        let Some(print) = w.print_of(q).cloned() else { self.tell(say!("The picture is still being read"), None); return };
        let (name, on) = (w.part.step(id).map_or(String::new(), |s| s.name.clone()), q.on.clone());
        let hold = self.long(say!("Tracing {name}"));
        self.worker.later(move |_| {
            let (w, h, px) = &print.levels[0];
            let p = Points { w: *w as usize, h: *h as usize, px: px.clone() };
            let t = Trace::new(app_bring::Grey { w: p.w, h: p.h, v: p.greys() }.even(), [l.x, l.y].map(|v| v * (l.w / p.w as f64)), l.c);
            let r = t.lines();
            move |a: &mut App| {
                drop(hold);
                if a.session().is_none() { a.new_sketch(on); }
                match r { Ok(d) => a.take_sheet(Drawn { name, d: Arc::new(d), trace: Some(t) }), Err(e) => a.tell(&e, None) }
            }
        });
    }
}

// ---- on the stage ----

/// The frame of the picture in hand, its corners, and the two points with the line between them.
pub fn over(v: &mut V<'_>, plate: &mut Plate) {
    let t = v.t;
    let Some(w) = v.a.work() else { return };
    let Some((_, h, l)) = w.base() else {
        // the picture that is picked in the list
        if let Some(l) = w.step_picked().or(w.hot_step).and_then(|id| w.laid(id)) { let c = l.corners(); plate.line([0, 1, 2, 3, 0].map(|i| w.seen_at(l.space(c[i]))).to_vec(), 1.5, t.blue, false); }
        return;
    };
    let c = l.corners().map(|q| w.seen_at(l.space(q)));
    plate.line([0, 1, 2, 3, 0].map(|i| c[i]).to_vec(), 1.5, t.blue, false);
    if !h.setting { for p in c { plate.inks.push(Ink::Dot(p, 4.5, t.blue)); } }
    let at: Vec<Pt> = h.pins.iter().map(|q| w.seen_at(l.space(*q))).collect();
    if let [a, b] = at[..] { plate.line(vec![a, b], 2.0, t.orange, false); }
    if let (true, [a], Some(p)) = (h.setting, &at[..], v.a.at) { plate.line(vec![*a, p], 1.5, t.orange, true); }
    for p in &at { target(plate, *p, t.orange); }
    if let [a, b] = at[..] && let Some(i) = v.a.image_info(DIST) { tag(v, plate, (a + b) * 0.5 + pt(12.0, 10.0), say!("{} mm", fmt(i.value, 2))); }
}
/// A cross with an open middle, so that the point below it can be seen.
fn target(plate: &mut Plate, p: Pt, c: Color) { for d in [pt(1.0, 0.0), pt(-1.0, 0.0), pt(0.0, 1.0), pt(0.0, -1.0)] { plate.line(vec![p + d * 4.0, p + d * 12.0], 2.0, c, false); } }

// ---- its card ----

/// How it gets its true size.
pub fn size_card(v: &V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let Some((_, h, _)) = w.base() else { return row() };
    let e = section(t, true).kid(head(t, say!("True size")));
    let again = |name: Said| chip(t, None, name, act(App::image_points)).id("base points");
    match (h.setting, h.pins.len()) {
        (true, 0) => e.kid(note(t, Mood::Plain, say!("Click two points in the picture whose distance you know. Zoom in to hit them well."), vec![])),
        (true, _) => e.kid(note(t, Mood::Plain, say!("Now the second point."), vec![])),
        (_, 2) => e.kid(row().min_h(40.0).gap(8.0).kid(line(say!("Real distance"), mid(), t.ink).grow(1.0)).kid(a.num(N::Own(DIST), "tool", crate::num::How::Big)))
            .kid(row().wrap().gap(6.0).margin(6.0, 0.0, 0.0, 0.0).align(Put::Start).kid(chip(t, None, say!("Line them up"), act(App::image_level)).tip(say!("Line them up"), "", say!("Turns the picture until the line between both points is level or upright"))).kid(chip(t, None, say!("First to the origin"), act(App::image_origin)).tip(say!("First to the origin"), "", say!("Moves the picture until the first point lies at the origin"))).kid(again(say!("Other points")))),
        _ => e.kid(row().kid(again(say!("Set it with two points")))),
    }
}
/// How much of what is behind it shows.
pub fn clear_seg(t: T, now: u32) -> El {
    let l = [(say!("None"), 0u32), (say!("A little"), 30), (say!("Half"), 55), (say!("Much"), 80)];
    let on = l.iter().min_by_key(|q| q.1.abs_diff(now)).map(|q| q.1);
    seg_words(t, "base clear", l.map(|(n, k)| (None, n.clone(), on == Some(k), crate::view::tool::set(move |d| if let Does::Image(q) = d { q.clear = k; }))).to_vec())
}

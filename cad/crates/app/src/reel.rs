//! The video on the page for pictures: which scenes there are, where it stands, and how they are changed. The stage shows the
//! film at its time until somebody turns the part; then it shows that, and a scene can begin or end there.
use app_ui::tongue::shown;
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::{fmt, grams};
use crate::picture::Page;
use app_doc::pic::{Ground, Light, Pic, Spot};
use app_doc::reel::{Cut, Eye, Move, Reel, Scene, Style};
use app_doc::tables::material;
use app_picture::film;
use app_picture::letters::Pen;
use app_picture::reel::{Facts, Frame, Plan};
use app_ui::el::Phase;
use app_ui::scene::Photo;
use kern_math::{Aabb3, Transform};
use std::sync::Arc;

/// Where the film stands on the page.
#[derive(Default)]
pub struct Stands {
    /// In seconds.
    pub at: f64,
    /// It stands where the part can be seen best, and nobody has chosen that: to play begins at the beginning.
    rests: bool,
    /** The clock when it moved last. */ pub playing: Option<f64>,
    /// The picture shows the film. Not any more once the part was turned by hand.
    pub on: bool,
    pub plan: Option<Arc<Plan>>, key: String,
    pub frame: Option<Frame>, pen: Option<Pen>,
    pub stage: crate::clips::Stage,
    /// The picture of a clip without its words, and with which words it was shown.
    pub last: Option<(u32, u32, Arc<Vec<u8>>)>, pub last_said: Option<u64>,
    /// The movement that is open: its scene, and which one of it.
    part: Option<(usize, usize)>, /** The list of bodies is open, to choose which one moves. */ pub adds: bool,
    /// The times of a movement when somebody took hold of it in the strip.
    held: Option<(f64, f64)>,
}
/// What is pulled at in the strip: a movement, or one of its ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Grip { All, From, To }
/// A ready film: name, and what it shows.
pub const FILMS: [(Style, Said, Said); 5] = [
    (Style::Launch, say!("Launch"), say!("Dark and slow, near first")), (Style::Catalogue, say!("Catalogue film"), say!("On white, from all sides")), (Style::Apart, say!("Comes apart"), say!("Every part on its own, and back")),
    (Style::Turntable, say!("One turn"), say!("Goes round without an end")), (Style::Short, say!("For a phone"), say!("Upright, seven seconds")),
];

fn tenth(v: f64) -> f64 { (v * 10.0).round() / 10.0 }
/// Changes with everything that lies over a picture of the film.
pub fn said_key(f: &Frame) -> u64 { ((f.said.clear * 200.0) as u64) << 32 | ((f.said.rise * 200.0) as u64) << 16 | (f.there * 200.0) as u64 | (f.scene as u64) << 48 ^ if f.said.clear > 0.0 { ((f.said.since.min(f.said.long) * 48.0) as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) } else { 0 } }
/// What a scene shows, in a word or two.
pub fn scene_name(s: &Scene) -> String {
    if let Some(c) = &s.show { return c.clip.clone(); }
    if s.apart[1] > s.apart[0] { say!("Comes apart") } else if s.apart[1] < s.apart[0] { say!("Goes together") } else if s.turn != 0.0 { say!("Turns") } else if !s.moves.is_empty() || !s.drives.is_empty() { say!("Parts move") } else if s.from.zoom > 1.3 || s.to.zoom > 1.3 { say!("Near") } else if s.apart[0] > 0.0 { say!("In parts") } else if s.from.tilt > 50.0 { say!("From above") } else { say!("All of it") }.into()
}

impl Page {
    /// The scene that shows, counted from 0.
    pub fn scene(&self) -> Option<usize> { self.reel.plan.as_ref().map(|p| p.scene_at(self.reel.at).0) }
    pub fn plays(&self) -> bool { self.reel.playing.is_some() }
    /// Where the bodies stand in the picture is not where the part has them.
    pub fn parted(&self) -> bool { self.reel.frame.as_ref().is_some_and(|f| f.places.len() != self.things.len() || f.places.iter().zip(&self.things).any(|(p, t)| p.0 != t.place || !p.1)) }
}

impl App {
    /// What the film says about the part by itself.
    pub fn reel_facts(&self) -> Facts {
        if let Some(f) = self.facts_asm() { return f; }
        let Some(w) = self.work() else { return Facts::default() };
        let seen: Vec<_> = w.shown.iter().enumerate().filter(|(_, s)| !w.part.look(s.solid.id).hide).collect();
        let place = |i: usize| w.scene.items.get(i).map_or(Transform::IDENTITY, |q| q.place);
        let b = seen.iter().fold(Aabb3::EMPTY, |a, (i, s)| { let b = s.seen.mesh.bounds; a.union(Aabb3::from_points((0..8).map(|k| place(*i).point(kern_math::Vec3::new(if k & 1 == 0 { b.min.x } else { b.max.x }, if k & 2 == 0 { b.min.y } else { b.max.y }, if k & 4 == 0 { b.min.z } else { b.max.z }))))) });
        let size = if b.is_empty() { String::new() } else { let s = b.size(); shown(&say!("{} × {} × {} mm", fmt(s.x, 1), fmt(s.y, 1), fmt(s.z, 1))) };
        let of: Vec<_> = seen.iter().map(|(_, s)| material(w.part.material_of(s.solid.id))).collect();
        let g: Option<f64> = seen.iter().zip(&of).map(|((_, s), m)| Some(m.grams(s.solid.body.mass().ok()?.volume)).filter(|_| m.known())).sum();
        let one = of.first().filter(|m| m.known() && of.iter().all(|n| n.id == m.id)).map(|m| m.name);
        let made = match (one, g) { (Some(n), Some(g)) => shown(&Said::known(n).then(grams(g), ", ")), (None, Some(g)) => shown(&grams(g)), (Some(n), None) => shown(&Said::known(n)), _ => String::new() };
        Facts { name: w.part.name.clone(), size, made, bodies: seen.len(), ..Facts::default() }
    }
    /// Joints move in the film.
    pub fn reel_drives(&self) -> bool { self.pic().is_some_and(|p| p.film > 0 && app_picture::reel::scenes(p, &self.reel_facts()).iter().any(|s| !s.drives.is_empty())) }
    /// The film for the file or for the stage.
    pub fn reel_plan(&self) -> Option<Plan> { let (p, pic) = (self.page()?, self.pic()?); if pic.film == 0 || p.things.is_empty() { return None; } self.plan_for(pic, &self.reel_facts(), film::size(pic).0) }

    /// Lets the film go on, and puts the camera where it is. True while it plays.
    pub fn reel_tick(&mut self) -> bool {
        let Some(pic) = self.pic().filter(|p| p.film > 0) else { if let Some(p) = &mut self.page && (p.reel.frame.is_some() || p.reel.plan.is_some()) { p.reel = Stands::default(); self.dirty = true; } return false };
        let key = format!("{} {:?} {} {} {:?} {:?} {:?}", self.asm().and(self.work()).map_or(0, |w| w.no), (pic.reel.style, pic.reel.out, &pic.reel.scenes), pic.film, pic.lens, film::size(pic).0, self.work().map(|w| &w.part.name), self.page().map(|p| p.things.iter().map(|t| (t.id, t.place)).collect::<Vec<_>>()));
        if self.page().is_some_and(|p| p.reel.key != key || p.reel.plan.is_none()) {
            let plan = self.reel_plan().map(Arc::new);
            let Some(p) = &mut self.page else { return false };
            let first = p.reel.plan.is_none();
            (p.reel.key, p.reel.plan) = (key, plan);
            p.reel.on |= first;
            if (first || p.reel.rests) && let Some(q) = &p.reel.plan { (p.reel.at, p.reel.rests) = (best(q), true); }
            self.dirty = true;
        }
        let Some(k) = self.here.and_then(|h| self.pic_scale(h)) else { return false };
        let (clock, cam) = (self.clock, self.work().map(|w| w.scene.cam));
        let (Some(p), Some(cam)) = (&mut self.page, cam) else { return false };
        let Some(plan) = p.reel.plan.clone() else { return false };
        // turned by hand, or flown somewhere: from now on it stands there
        if p.reel.on && p.reel.frame.is_some() && (cam.yaw, cam.pitch, cam.h, cam.t) != (p.auto.yaw, p.auto.pitch, p.auto.h, p.auto.t) { (p.reel.on, p.reel.playing) = (false, None); self.dirty = true; return false; }
        if let Some(was) = p.reel.playing {
            let on = (clock - was).max(0.0) / 1000.0;
            // no more pictures than the film has
            if on >= 1.0 / f64::from(film::RATE) { p.reel.at += if p.reel.stage.out.is_some() { on } else { on.min(0.5) }; p.reel.playing = Some(clock); self.dirty = true; }
            if p.reel.at >= plan.long() { if plan.scenes().len() == 1 && p.reel.stage.speaks.is_none() { p.reel.at = 0.0; p.reel.stage.out = None; } else { (p.reel.at, p.reel.playing) = (plan.long(), None); } }
        }
        p.reel.at = p.reel.at.clamp(0.0, plan.long());
        let f = plan.at(p.reel.at);
        let plays = p.reel.playing.is_some();
        if p.reel.on {
            let c = app_stage::Cam { yaw: f.yaw, pitch: f.pitch, h: f.h * k, t: f.target, fov: cam.fov, roll: 0.0 };
            (p.auto, p.whole_part) = (c, false);
            if (cam.yaw, cam.pitch, cam.h, cam.t) != (c.yaw, c.pitch, c.h, c.t) && let Some(w) = self.work_mut() { w.flight = None; w.scene.cam = c; w.moved = true; self.dirty = true; }
        }
        if let Some(p) = &mut self.page { p.reel.frame = Some(f); }
        plays
    }
    /// Words, and what comes out of the dark, over a picture on the stage.
    pub fn reel_over(p: &mut Page, photo: &mut Photo, pic: &Pic) {
        let (Some(f), true) = (p.reel.frame.clone(), p.reel.on) else { return };
        let pen = p.reel.pen.get_or_insert_with(|| Pen::new(app_film::LETTERS.0, app_film::LETTERS.1));
        // the scene before is not there to melt from
        let f = Frame { before: 0.0, ..f };
        if let Some(px) = Arc::get_mut(&mut photo.px) { film::over(px, (photo.w as usize, photo.h as usize), &f, &[], pen, pic); }
    }

    // ---- where it stands ----
    pub fn reel_play(&mut self) {
        if self.page().is_some_and(|p| p.reel.stage.speaks.is_some()) { return self.voice_speak(); }
        self.film_silent();
        let clock = self.clock;
        let Some(p) = &mut self.page else { return };
        let Some(plan) = &p.reel.plan else { return };
        if p.reel.playing.is_none() && (p.reel.rests || p.reel.at >= plan.long() - 0.05) { p.reel.at = 0.0; }
        p.reel.rests = false;
        p.reel.playing = if p.reel.playing.is_some() { None } else { Some(clock) };
        self.reel_back();
    }
    /// The picture shows the film again.
    pub fn reel_back(&mut self) { if let Some(p) = &mut self.page { p.reel.on = true; p.reel.frame = None; } if let Some(w) = self.work_mut() { w.flight = None; w.sel.clear(); } self.dirty = true; }
    pub fn reel_to(&mut self, at: f64) { if let Some(p) = &mut self.page { p.reel.stage.out = None; (p.reel.at, p.reel.playing, p.reel.rests) = (at, None, false); } self.reel_back(); }
    /// To a scene, where it can be seen best.
    pub fn reel_scene(&mut self, i: usize) {
        let Some(at) = self.page().and_then(|p| p.reel.plan.as_ref()).and_then(|p| Some(p.begins(i) + p.scenes().get(i)?.long() * 0.5)) else { return };
        self.reel_to(at);
    }

    // ---- changing it ----
    pub fn reel_kind(&mut self, film: bool) {
        // a picture that nobody has changed gets the light that goes with the film, any other keeps its own
        let plain = self.pic().is_some_and(|p| (p.light, p.ground, p.power) == (Light::Box, Ground::White, 100.0) && p.coat.is_none());
        let new = self.pic().is_some_and(|p| p.reel == Reel::default());
        self.pic_set(|p| { p.film = if film { 6 } else { 0 }; if film && new { p.reel.style = Some(Style::Launch); if plain { lit(p, Style::Launch); } } });
        if let Some(p) = &mut self.page { p.reel = Stands::default(); if let Some(g) = &mut p.guide { *g = film as usize; } }
    }
    pub fn reel_style(&mut self, s: Style) {
        self.pic_set(|p| { p.reel = Reel { style: Some(s), ..Reel::default() }; if p.film == 0 { p.film = 6; } p.upright = s == Style::Short; lit(p, s); });
        if let Some(p) = &mut self.page { (p.reel.rests, p.reel.playing) = (true, None); }
        self.reel_back();
    }
    /// A change to the scenes that belongs to the gesture that goes on. From then on they are made by hand.
    fn reel_change(&mut self, f: impl FnOnce(&mut Vec<Scene>, usize)) {
        let Some((l, i)) = self.page().and_then(|p| Some((p.reel.plan.as_ref()?.scenes().to_vec(), p.scene()?))) else { return };
        self.pic_change(|p| { if p.reel.scenes.is_empty() { p.reel.scenes = l; } p.reel.style = None; if i < p.reel.scenes.len() { f(&mut p.reel.scenes, i); p.reel.tidy(); } });
    }
    /// The same for what lies in the film beside its scenes.
    pub fn reel_media_now(&mut self, f: impl FnOnce(&mut Reel, usize)) {
        let Some((l, i)) = self.page().and_then(|p| Some((p.reel.plan.as_ref()?.scenes().to_vec(), p.scene()?))) else { return };
        self.pic_change(|p| { if p.reel.scenes.is_empty() { p.reel.scenes = l; } p.reel.style = None; if i < p.reel.scenes.len() { f(&mut p.reel, i); } });
    }
    pub fn reel_media(&mut self, f: impl FnOnce(&mut Reel)) { self.reel_media_now(|r, _| f(r)); }
    pub fn reel_set(&mut self, f: impl FnOnce(&mut Scene)) { self.reel_change(|l, i| f(&mut l[i])); self.settle(); }
    /// While somebody types.
    pub fn reel_say(&mut self, f: impl FnOnce(&mut Scene)) { self.reel_change(|l, i| f(&mut l[i])); }
    pub fn reel_now(&self) -> Option<&Scene> { let p = self.page()?; p.reel.plan.as_ref()?.scenes().get(p.scene()?) }
    /// The scene begins or ends with what is on the stage now.
    pub fn reel_here(&mut self, end: bool) {
        let Some(k) = self.here.and_then(|h| self.pic_scale(h)) else { return };
        let Some(cam) = self.work().map(|w| w.flight_end()) else { return };
        let Some((plan, i)) = self.page().and_then(|p| Some((p.reel.plan.clone()?, p.scene()?))) else { return };
        let e = plan.eye(i, end, (cam.yaw, cam.pitch), cam.h / k, cam.t);
        self.reel_set(|s| if end { s.to = app_doc::reel::Eye { blur: s.to.blur, ..e }; } else { s.from = app_doc::reel::Eye { blur: s.from.blur, ..e }; if s.cut == Cut::On { s.cut = Cut::Hard; } });
        let at = plan.begins(i) + if end { plan.scenes()[i].long() - 0.02 } else { 0.0 };
        self.reel_to(at);
        self.tell_done(if end { say!("The scene ends here") } else { say!("The scene begins here") });
    }
    pub fn reel_add(&mut self) {
        let Some(i) = self.page().and_then(Page::scene) else { return };
        self.reel_change(|l, i| { let s = &l[i]; let new = Scene { from: s.to, to: s.to, cut: Cut::On, apart: [s.apart[1]; 2], hide: s.hide.clone(), ..Scene::default() }; l.insert(i + 1, new); });
        self.settle();
        self.reel_tick();
        self.reel_scene(i + 1);
    }
    pub fn reel_drop(&mut self) {
        let Some(i) = self.page().and_then(Page::scene) else { return };
        self.reel_change(|l, i| if l.len() > 1 { l.remove(i); });
        self.settle();
        self.reel_tick();
        self.reel_scene(i.saturating_sub(1));
        self.tell_done(say!("The scene is deleted"));
    }
    pub fn reel_move(&mut self, right: bool) {
        let Some((i, n)) = self.page().and_then(|p| Some((p.scene()?, p.reel.plan.as_ref()?.scenes().len()))) else { return };
        let to = if right { i + 1 } else { i.wrapping_sub(1) };
        if to >= n { return; }
        self.reel_change(|l, i| l.swap(i, to));
        self.settle();
        self.reel_tick();
        self.reel_scene(to);
    }
    // ---- parts that move ----
    /// The bodies that can move, with their names.
    pub fn reel_bodies(&self) -> Vec<(app_doc::Body, String)> {
        let (Some(w), Some(p)) = (self.work(), self.page()) else { return vec![] };
        let mut l: Vec<(app_doc::Body, String)> = vec![];
        for b in p.things.iter().filter_map(|t| t.name) { if !l.iter().any(|k| k.0 == b) { l.push((b, shown(&w.body_name(b)))); } }
        l
    }
    /// The movement that is open, of the scene that shows.
    pub fn reel_part(&self) -> Option<usize> { let (p, n) = (self.page()?, self.reel_now()?.moves.len()); p.reel.part.filter(|k| Some(k.0) == p.scene() && k.1 < n).map(|k| k.1) }
    pub fn reel_part_open(&mut self, k: Option<usize>) { if let Some(p) = &mut self.page { p.reel.part = p.scene().zip(k); p.reel.adds = false; } self.dirty = true; }
    pub fn reel_part_say(&mut self, f: impl FnOnce(&mut Move)) { if let Some(k) = self.reel_part() { self.reel_change(|l, i| f(&mut l[i].moves[k])); } }
    pub fn reel_part_set(&mut self, f: impl FnOnce(&mut Move)) { self.reel_part_say(f); self.settle(); }
    /// A body gets a movement: the way it comes out, over all of the scene.
    pub fn reel_part_new(&mut self, body: app_doc::Body) {
        let Some((s, by)) = self.page().and_then(|p| Some((p.scene()?, app_picture::reel::way_out(&p.things, body)))) else { return };
        self.reel_change(|l, i| { let to = l[i].long(); l[i].moves.push(Move { body, by, to, ..Move::default() }); });
        self.settle();
        self.reel_tick();
        let Some((n, at)) = self.reel_now().zip(self.page().and_then(|p| p.reel.plan.as_ref())).map(|(q, p)| (q.moves.len(), p.begins(s) + q.long() - 0.02)) else { return };
        self.reel_part_open(n.checked_sub(1));
        self.reel_to(at);
        self.tell_done(say!("It comes out the way that is free. Change it on the right"));
    }
    /// The same way back, right after it.
    pub fn reel_part_back(&mut self) {
        let Some(k) = self.reel_part() else { return };
        self.reel_change(|l, i| {
            let long = l[i].long();
            let m = &mut l[i].moves[k];
            let (from, mut to) = if m.to > m.from { (m.from, m.to.min(long)) } else { (0.0, long) };
            // without time left for it both share what there is
            if long - to < 0.3 { to = tenth((from + long) / 2.0); }
            (m.from, m.to) = (from, to);
            let m = *m;
            let back = Move { from: to, to: tenth((to + to - from).min(long)), ..m };
            // the last thing first: it was turned, then moved
            let mut new = vec![];
            if m.by != [0.0; 3] { new.push(Move { by: m.by.map(|v| -v), turn: 0.0, ..back }); }
            if m.turn != 0.0 { new.push(Move { by: [0.0; 3], turn: -m.turn, ..back }); }
            for (n, b) in new.into_iter().enumerate() { l[i].moves.insert(k + 1 + n, b); }
        });
        self.settle();
    }
    pub fn reel_part_drop(&mut self) {
        let Some(k) = self.reel_part() else { return };
        self.reel_change(|l, i| { l[i].moves.remove(k); });
        self.settle();
        self.reel_part_open(None);
    }
    /// Somebody pulls at movement `k` of scene `i` in the strip, `by` seconds from where it was taken.
    pub fn reel_pull(&mut self, (i, k): (usize, usize), grip: Grip, phase: Phase, by: f64) {
        // what was changed since the last picture is not in the plan yet
        let of = |s: &Scene| Some((*s.moves.get(k)?, s.long()));
        let Some((m, long)) = self.pic().and_then(|p| p.reel.scenes.get(i)).and_then(of).or_else(|| self.page()?.reel.plan.as_ref()?.scenes().get(i).and_then(of)) else { return };
        let now = if m.to > m.from { (m.from, m.to.min(long)) } else { (0.0, long) };
        if phase == Phase::Start {
            if self.page().and_then(Page::scene) != Some(i) { self.reel_scene(i); }
            self.reel_part_open(Some(k));
            if let Some(p) = &mut self.page { p.reel.held = Some(now); }
            return;
        }
        let Some((a, b)) = self.page().and_then(|p| p.reel.held) else { return };
        let least = 0.2f64.min(long);
        let (from, to) = match grip {
            _ if phase == Phase::Stop => (a, b),
            Grip::From => (tenth(a + by).clamp(0.0, (b - least).max(0.0)), b),
            Grip::To => (a, tenth(b + by).clamp((a + least).min(long), long)),
            Grip::All => { let from = tenth(a + by).clamp(0.0, (long - (b - a)).max(0.0)); (from, from + b - a) }
        };
        if now != (from, to) { self.reel_change(|l, _| (l[i].moves[k].from, l[i].moves[k].to) = (from, to)); }
        if matches!(phase, Phase::End | Phase::Stop) { if let Some(p) = &mut self.page { p.reel.held = None; } self.settle(); }
    }
    /// `12 s, 6 scenes`
    pub fn reel_long(&self) -> Option<Said> { let p = self.page()?.reel.plan.as_ref()?; Some(say!("{} s", fmt(p.long(), 1)).then(say!("{n} scene|{n} scenes", n = p.scenes().len()), ", ")) }
}

// ---- the same as a script ----
impl App {
    /// Opens the page with its script, for a line that belongs there.
    pub fn film_page(&mut self) -> bool {
        self.open_picture();
        if self.page().is_none() { return false; }
        if !self.as_script() { self.show_script(true); }
        self.focus = Some(app_ui::el::key("cmd"));
        true
    }
    pub fn bodies_seen(&self) -> Vec<app_doc::Body> { self.work().map_or_else(Vec::new, |w| w.models().iter().filter(|m| !m.hide).map(|m| m.name).collect()) }
    /// The scenes that the film has now, also while the page shows a picture. None as long as nobody has thought of a film.
    pub fn reel_scenes(&self) -> Vec<Scene> {
        let (Some(p), Some(pic)) = (self.page(), self.pic()) else { return vec![] };
        if pic.film == 0 && pic.reel == Reel::default() || p.things.is_empty() { return vec![]; }
        let pic = Pic { film: pic.film.max(6), ..pic.clone() };
        app_picture::reel::scenes(&pic, &self.reel_facts())
    }
    /// A film that stands still, for what a picture shows.
    fn still(&self, e: Eye) -> Option<Plan> {
        let (p, pic) = (self.page()?, self.pic()?);
        let reel = Reel { scenes: vec![Scene { from: e, to: e, ..Scene::default() }], out: false, ..Reel::default() };
        if p.things.is_empty() { return None; }
        self.plan_for(&Pic { reel, ..pic.clone() }, &self.reel_facts(), pic.points())
    }
    /// What a typed line has made of the pictures and the film.
    pub fn film_said(&mut self, c: app_film::Change) {
        let n = c.pic.reel.scenes.len();
        self.pic_set(|p| *p = c.pic);
        if self.pic().is_some_and(|p| p.film > 0) {
            if !c.scene && let Some(p) = &mut self.page { p.reel.playing = None; }
            self.reel_tick();
            if c.scene { self.reel_scene(n.saturating_sub(1)); }
        }
        if let Some(f) = c.eye.and_then(|e| self.still(e)).map(|p| p.at(0.0)) { self.pic_go(&Spot { yaw: f.yaw, pitch: f.pitch, h: f.h, t: [f.target.x, f.target.y, f.target.z] }, false); }
    }
    /// From where the picture is taken, said against the part. Worked out once it stands still.
    pub fn film_tick(&mut self) {
        if !self.page().is_some_and(|p| p.script) || self.pic().is_none_or(|p| p.film > 0) { return; }
        let (Some(w), Some(k)) = (self.work(), self.here.and_then(|h| self.pic_scale(h))) else { return };
        if w.flight.is_some() { return; }
        let c = w.scene.cam;
        let key = format!("{:?} {:?}", (c.yaw, c.pitch, c.h / k, c.t), self.page().map(|p| p.things.iter().map(|t| t.id).collect::<Vec<_>>()));
        if self.page().and_then(|p| p.eye.as_ref()).is_some_and(|e| e.0 == key) { return; }
        let Some(e) = self.still(Eye::default()).map(|p| p.eye(0, false, (c.yaw, c.pitch), c.h / k, c.t)) else { return };
        if let Some(p) = &mut self.page { p.eye = Some((key, e)); }
        self.dirty = true;
    }
    /// The page in the words of a script.
    pub fn film_lines(&self) -> Vec<app_film::Line> {
        let (Some(w), Some(p), Some(pic)) = (self.work(), self.page(), self.pic()) else { return vec![] };
        let Some(s) = &w.code.text else { return vec![] };
        let scenes = p.reel.plan.as_ref().map_or(&pic.reel.scenes[..], |p| p.scenes());
        let file: String = w.part.name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        // so that it says that faces of their own are not in it
        let faces = w.part.faces.keys().map(|f| (*f, Default::default())).chain(pic.faces.iter().map(|f| (*f.0, *f.1))).collect();
        app_film::said(&Pic { faces, ..pic.clone() }, scenes, p.eye.as_ref().map(|e| e.1), &s.holds, &self.bodies_seen(), if file.is_empty() { "part" } else { &file }, &|b| (match crate::picture::stuff(w, b) { app_picture::Stuff::Coat(c) => Some(c), _ => None }, crate::picture::own(w, b)))
    }
    pub fn film_copy(&mut self) {
        let Some(s) = self.work().and_then(|w| w.code.text.as_ref()).map(|s| s.text()) else { return };
        let more: String = self.film_lines().iter().map(|l| format!("{}\n", l.text)).collect();
        self.clip = Some(format!("{}\n\n{more}", s.trim_end()));
        self.tell(say!("The script of the part and its pictures is copied"), None);
        self.prove_script();
    }
}
/// The middle of the first scene that shows all of the part, where its words are there.
fn best(p: &Plan) -> f64 { let l = p.scenes(); let i = l.iter().position(|s| s.from.zoom <= 1.3 && !s.title.is_empty()).or_else(|| l.iter().position(|s| s.from.zoom <= 1.3)).unwrap_or(0); p.begins(i) + l.get(i).map_or(0.0, Scene::long) * 0.55 }

/// The light and the ground that a ready film looks best in. The turn takes any.
fn lit(p: &mut Pic, s: Style) {
    // lamps and colours that somebody has chosen, or a ready look with them, stay
    if p.light == Light::Own || p.ground == Ground::Color { return; }
    if s != Style::Turntable { p.shine = None; }
    match s {
        Style::Launch | Style::Short => (p.light, p.ground, p.power) = (Light::Studio, Ground::Dark, 100.0),
        Style::Catalogue | Style::Apart => (p.light, p.ground, p.power) = (Light::Box, Ground::White, 100.0),
        Style::Turntable => {}
    }
}

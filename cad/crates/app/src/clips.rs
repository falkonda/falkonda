//! What comes into a video from outside: clips and pictures between the scenes, a voice, and the sound of all of it while it plays on the page.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::fmt;
use app_doc::reel::{Clip, Cut, Pace, Scene, Show, Voice};
use app_picture::clip::{self, Screen};
use app_picture::sound::{self, Heard, Mix};
use app_sound::{Playing, Recorder};
use app_ui::el::Phase;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// How long a picture stays, in seconds.
const STILL: f64 = 4.0;
/// So long it is quiet after a voice when a scene gets as long as it.
const REST: f64 = 0.6;

/// Clips and sound on the page.
#[derive(Default)]
pub struct Stage {
    pub screen: Option<Screen>,
    /// What the film sounds like, and of which mix.
    mix: Option<(Mix, Arc<Vec<[f32; 2]>>)>, /** Unpacked already. */ heard: Arc<Mutex<Heard>>, mixes: bool,
    pub out: Option<Playing>,
    /// Films that are being read: name, and how far in thousandths.
    pub loads: Vec<Load>,
    pub speaks: Option<Speaks>,
    /// The time of a voice when somebody took hold of it in the strip.
    held: Option<f64>,
}
pub struct Load { pub name: String, pub far: Arc<AtomicU32>, stop: Arc<AtomicBool> }
impl Drop for Load { fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); } }
/// Somebody speaks into the microphone.
pub struct Speaks { from: Option<Recorder>, /** The scene it belongs to. */ scene: usize, /** The film goes on with it. */ runs: bool, pub loud: f32 }
impl Stage { /** Something is still on its way. */ pub fn busy(&self) -> bool { self.mixes || !self.loads.is_empty() || self.screen.as_ref().is_some_and(Screen::busy) } }
impl Speaks { pub fn long(&self) -> f64 { self.from.as_ref().map_or(0.0, Recorder::long) } pub fn on(&self) -> bool { self.runs } }

fn tenth(v: f64) -> f64 { (v * 10.0).round() / 10.0 }

impl App {
    // ---- clips and pictures ----
    pub fn clip_dialog(&mut self) { crate::dialog::clip(self, |a, p| a.clip_add(p, None)); }
    /// Another file for the scene that shows.
    pub fn clip_dialog_for(&mut self) { let s = self.page().and_then(crate::picture::Page::scene); crate::dialog::clip(self, move |a, p| a.clip_add(p, s)); }
    /// A film or a picture becomes a scene after the one that shows, or takes the place of what scene `into` shows.
    pub fn clip_add(&mut self, from: PathBuf, into: Option<usize>) {
        let name = from.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        self.clip_from(name, into, move |far| clip::read(&from, far));
    }
    pub fn clip_from(&mut self, name: String, into: Option<usize>, read: impl FnOnce(&(dyn Fn(f32) -> bool + Sync)) -> Result<Clip, Said> + Send + 'static) {
        let Some(id) = self.page().filter(|_| self.pic().is_some_and(|p| p.film > 0)).map(|p| p.work) else { self.tell(say!("A film or a picture can stand between the scenes of a video: open Picture and choose Video first, then drop it there"), None); return };
        let (far, stop) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
        if let Some(p) = &mut self.page { p.reel.stage.loads.push(Load { name: name.clone(), far: far.clone(), stop: stop.clone() }); }
        self.dirty = true;
        let ring = self.worker.ringer();
        self.worker.later(move |_| {
            let r = read(&|f| { let k = (f * 1000.0) as u32; if far.fetch_max(k, Ordering::Relaxed) / 10 < k / 10 { ring(); } !stop.load(Ordering::Relaxed) });
            move |a: &mut App| {
                let Some(p) = a.page.as_mut().filter(|p| p.work == id) else { return };
                let Some(k) = p.reel.stage.loads.iter().position(|l| Arc::ptr_eq(&l.far, &far)) else { return };
                drop(p.reel.stage.loads.remove(k));
                a.dirty = true;
                match r { Ok(c) => a.clip_put(c, into), Err(e) => a.tell(&say!("{name} cannot be used: {e}"), None) }
            }
        });
    }
    pub fn clip_stop(&mut self, k: usize) { if let Some(p) = &mut self.page && k < p.reel.stage.loads.len() { p.reel.stage.loads.remove(k); } self.dirty = true; }
    fn clip_put(&mut self, c: Clip, into: Option<usize>) {
        let Some(size) = self.pic().map(|p| p.points()) else { return };
        let Some(at) = self.page().and_then(|p| p.scene()) else { return };
        let (still, long) = (c.ms == 0, f64::from(c.ms) / 1000.0);
        // with more than a third of it cut off it would not show what it should, and a window has things at all its edges
        let (a, b) = (f64::from(c.w) / f64::from(c.h.max(1)), f64::from(size.0) / f64::from(size.1));
        let whole = (a / b).max(b / a) > if c.name.starts_with("Recording ") { 1.02 } else { 1.5 };
        self.reel_media(|r| {
            let show = Show { clip: r.take_clip(c), whole, near: if still && !whole { [1.0, 1.08] } else { [1.0; 2] }, ..Show::default() };
            let long = if still { STILL } else { (long * 100.0).floor().max(25.0) / 100.0 }.min(120.0);
            match into { Some(i) if i < r.scenes.len() => { let s = &mut r.scenes[i]; s.long = if still && s.long > 0.0 { s.long } else { long }; s.show = Some(show); }, _ => { let i = (at + 1).min(r.scenes.len()); r.scenes.insert(i, Scene { long, show: Some(show), pace: Pace::Even, cut: Cut::Hard, ..Scene::default() }); } }
            r.tidy();
        });
        self.settle();
        self.reel_tick();
        self.reel_scene(into.unwrap_or(at + 1));
        if into.is_none() { self.tell_done(say!("It is a scene of the video now")); }
    }
    /// How long the clip of the scene that shows is, in seconds. Nothing: it is a picture, or no clip.
    pub fn clip_long(&self) -> Option<f64> { let s = self.reel_now()?.show.as_ref()?; let c = self.pic()?.reel.clip(&s.clip)?; (c.ms > 0).then(|| f64::from(c.ms) / 1000.0) }
    /// How long the scene is if it shows the clip to its end.
    pub fn clip_rest(&self) -> Option<f64> { let s = self.reel_now()?.show.as_ref()?; Some(((self.clip_long()? - s.from) / s.speed * 100.0).floor() / 100.0).filter(|v| *v >= 0.25) }
    pub fn clip_set(&mut self, f: impl FnOnce(&mut Show)) { self.reel_set(|s| if let Some(q) = &mut s.show { f(q); }); }
    pub fn clip_speed(&mut self, v: f64) {
        let whole = self.clip_rest().zip(self.reel_now().map(|s| s.long)).is_some_and(|(a, b)| (a - b).abs() < 0.02);
        self.clip_set(|q| q.speed = v);
        if whole { self.reel_tick(); if let Some(l) = self.clip_rest() { self.reel_set(|s| s.long = l.min(120.0)); } }
    }
    /// The picture of a clip for the stage, `true` as long as a clip is there instead of the part.
    pub fn clip_show(&mut self, size: (u32, u32)) -> bool {
        let Some(pic) = self.pic().cloned() else { return false };
        let Some(shown) = self.page().filter(|p| p.reel.on && pic.film > 0).and_then(|p| p.reel.frame.as_ref()).and_then(|f| f.show.clone()) else { return false };
        let ring = self.worker.ringer();
        let Some(p) = &mut self.page else { return false };
        let s = p.reel.stage.screen.get_or_insert_with(|| Screen::new(ring));
        if let Some(c) = pic.reel.clip(&shown.clip) { s.ask(c, &shown, (size.0 as usize, size.1 as usize), clip::behind(&pic)); }
        let said = p.reel.frame.as_ref().map_or(0, crate::reel::said_key);
        match s.told() {
            Some(Ok((_, (w, h), px))) => p.reel.last = Some((w as u32, h as u32, px)),
            Some(Err(e)) => { self.tell(&say!("The clip cannot be shown: {e}"), None); return true; }
            None if p.reel.last_said == Some(said) => return true,
            None => {}
        }
        p.reel.last_said = Some(said);
        let Some((w, h, px)) = &p.reel.last else { return true };
        let mut photo = app_ui::scene::Photo { w: *w, h: *h, px: Arc::new(px.to_vec()) };
        Self::reel_over(p, &mut photo, &app_picture::film::on_paper(&pic));
        p.photo = Some(photo);
        (p.seen, p.fresh) = (None, true);
        self.dirty = true;
        true
    }

    // ---- a voice ----
    pub fn voice_dialog(&mut self) { crate::dialog::voice(self, |a, p| a.voice_file(p)); }
    pub fn voice_file(&mut self, from: PathBuf) {
        let Some((id, scene)) = self.page().and_then(|p| Some((p.work, p.scene()?))) else { return };
        self.worker.later(move |_| {
            let r = sound::read(&from);
            move |a: &mut App| match r { Ok(s) if a.page().is_some_and(|p| p.work == id) => a.voice_put(s, scene, 0.2), Ok(_) => {} Err(e) => a.tell(&say!("This voice cannot be used: {e}"), None) }
        });
    }
    fn voice_put(&mut self, s: app_doc::pic::Sound, scene: usize, at: f64) {
        self.reel_media(|r| { let sound = r.take_voice(s); if let Some(q) = r.scenes.get_mut(scene) { q.voice = Some(Voice { sound, at, ..Voice::default() }); } r.tidy(); });
        self.settle();
        self.reel_tick();
        self.reel_scene(scene);
        self.tell_done(say!("The voice begins with this scene"));
    }
    pub fn voice_set(&mut self, f: impl FnOnce(&mut Voice)) { self.reel_set(|s| if let Some(q) = &mut s.voice { f(q); }); }
    pub fn voice_drop(&mut self) { self.reel_media_now(|r, i| { r.scenes[i].voice = None; r.tidy(); }); self.settle(); }
    /// The voice of a scene: when it ends after its beginning, in seconds.
    pub fn voice_ends(&self, s: &Scene) -> Option<f64> { let v = s.voice.as_ref()?; Some(v.at + f64::from(self.pic()?.reel.voice(&v.sound)?.ms) / 1000.0) }
    /// The scene gets as long as its voice.
    pub fn voice_fits(&mut self) { if let Some(l) = self.reel_now().and_then(|s| self.voice_ends(s)) { self.reel_set(|s| s.long = ((l + REST) * 10.0).ceil() / 10.0); } }
    /// Somebody pulls the voice of scene `i` along in the strip.
    pub fn voice_pull(&mut self, i: usize, phase: Phase, by: f64) {
        let Some(at) = self.page().and_then(|p| p.reel.plan.as_ref()?.scenes().get(i)?.voice.as_ref().map(|v| v.at)) else { return };
        if phase == Phase::Start { if self.page().and_then(crate::picture::Page::scene) != Some(i) { self.reel_scene(i); } if let Some(p) = &mut self.page { p.reel.stage.held = Some(at); } return; }
        let Some(from) = self.page().and_then(|p| p.reel.stage.held) else { return };
        let to = if phase == Phase::Stop { from } else { tenth(from + by).clamp(0.0, 120.0) };
        if to != at { self.reel_say(|s| if let Some(v) = &mut s.voice { v.at = to; }); }
        if matches!(phase, Phase::End | Phase::Stop) { if let Some(p) = &mut self.page { p.reel.stage.held = None; } self.settle(); }
    }

    // ---- into the microphone ----
    /// Begins to record, or ends it and keeps what was said. The video runs along from the beginning of the scene.
    pub fn voice_speak(&mut self) {
        if self.page().is_some_and(|p| p.reel.stage.speaks.is_some()) { self.voice_said(); return; }
        let Some(scene) = self.page().and_then(crate::picture::Page::scene) else { return };
        let from = (!self.unseen).then(Recorder::start);
        if let Some(p) = &mut self.page { p.reel.playing = None; p.reel.stage.out = None; p.reel.stage.speaks = Some(Speaks { from, scene, runs: false, loud: 0.0 }); }
        self.dirty = true;
    }
    pub fn voice_forget(&mut self) { if let Some(p) = &mut self.page { p.reel.stage.speaks = None; p.reel.playing = None; } self.dirty = true; }
    fn voice_said(&mut self) {
        let Some(s) = self.page.as_mut().and_then(|p| { p.reel.playing = None; p.reel.stage.speaks.take() }) else { return };
        self.dirty = true;
        let Some((rate, l)) = s.from.map(Recorder::take).filter(|r| r.0 > 0) else { return };
        self.voice_made(rate, l, s.scene);
    }
    /// What was recorded becomes the voice of a scene, without the silence before and after it.
    pub fn voice_made(&mut self, rate: u32, l: Vec<f32>, scene: usize) {
        let part = (rate as usize / 50).max(1);
        let loud: Vec<f32> = l.chunks(part).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
        let top = loud.iter().copied().fold(0.0, f32::max);
        if top < 0.002 { self.tell(say!("Nothing was heard. Is the right microphone chosen in the settings of your computer, and is it on?"), None); return; }
        let on = |v: &f32| *v > (top * 0.06).max(0.0015);
        let (a, b) = (loud.iter().position(on).unwrap_or(0).saturating_sub(8), (loud.iter().rposition(on).unwrap_or(0) + 14).min(loud.len()));
        let from = a * part;
        let l: Vec<[f32; 2]> = l[from..(b * part).min(l.len())].iter().map(|v| [*v; 2]).collect();
        let at = from as f64 / f64::from(rate);
        let name = (1..).map(|i| format!("Voice {i}")).find(|n| self.pic().is_none_or(|p| p.reel.voice(n).is_none())).unwrap_or_default();
        let id = self.page().map(|p| p.work);
        self.worker.later(move |_| { let r = sound::kept(app_picture::sound::Pcm { rate, both: l }, &name); move |a: &mut App| match r { Ok(s) if a.page().map(|p| p.work) == id => a.voice_put(s, scene, (at * 100.0).round() / 100.0), Ok(_) => {} Err(e) => a.tell(&say!("The voice cannot be kept: {e}"), None) } });
    }

    // ---- how it sounds ----
    /// The sound goes with the film on the page. Where the film stands, by the sound: it cannot wait for pictures.
    pub fn film_sounds(&mut self) {
        self.film_listens();
        let clock = self.clock;
        let quiet = self.set.film_quiet || self.unseen;
        let Some(pic) = self.pic().cloned() else { return };
        let Some(p) = &mut self.page else { return };
        let (Some(plan), true) = (p.reel.plan.clone(), p.reel.playing.is_some() && p.reel.stage.speaks.is_none()) else { p.reel.stage.out = None; return };
        if quiet { p.reel.stage.out = None; return; }
        if p.reel.stage.out.as_ref().and_then(Playing::trouble).is_some_and(|e| { self.toast_sound(&e); true }) { if let Some(p) = &mut self.page { p.reel.stage.mixes = true; } return; }
        let Some(p) = &mut self.page else { return };
        if p.reel.stage.out.is_some() || p.reel.stage.mixes { return; }
        let mix = Mix::of(&pic, plan.scenes(), plan.long());
        if mix.silent() { return; }
        if let Some((m, l)) = &p.reel.stage.mix && *m == mix { let late = p.reel.playing.map_or(0.0, |t| (clock - t).max(0.0) / 1000.0); p.reel.stage.out = Some(Playing::start(l.clone(), p.reel.at + late, Instant::now())); return; }
        p.reel.stage.mixes = true;
        let (heard, id) = (p.reel.stage.heard.clone(), p.work);
        self.worker.later(move |_| {
            let r = heard.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let r = { let mut r = r; mix.made(&mut r) };
            move |a: &mut App| {
                let Some(p) = a.page.as_mut().filter(|p| p.work == id) else { return };
                match r { Ok(q) => { p.reel.stage.mix = Some((mix, Arc::new(q.both))); p.reel.stage.mixes = false; } Err(e) => a.tell(&say!("The sound cannot be played: {e}"), None) }
                a.dirty = true;
            }
        });
    }
    fn toast_sound(&mut self, why: &str) { self.tell(&say!("The sound cannot be heard here: {why}. It is in the saved video"), None); }
    /// The film stopped or jumped.
    pub fn film_silent(&mut self) { if let Some(p) = &mut self.page { p.reel.stage.out = None; } }
    pub fn film_heard(&self) -> bool { self.page().is_some_and(|p| p.reel.stage.out.is_some()) }
    /// Whether there is anything to be heard.
    pub fn film_has_sound(&self) -> bool { self.pic().zip(self.page().and_then(|p| p.reel.plan.as_ref())).is_some_and(|(p, plan)| !Mix::of(p, plan.scenes(), plan.long()).silent()) }
    fn film_listens(&mut self) {
        let Some(s) = self.page.as_mut().and_then(|p| p.reel.stage.speaks.as_mut()) else { return };
        let ready = s.from.as_mut().map_or(Ok(true), Recorder::ready);
        if let Some(r) = &s.from { s.loud = (s.loud * 0.85).max(r.loud()); }
        let (scene, runs) = (s.scene, s.runs);
        if ready == Ok(true) { s.runs = true; }
        self.dirty = true;
        match ready {
            Err(e) => { self.voice_forget(); self.tell(&say!("Nothing can be recorded here: {e}. Record it elsewhere, then take the file"), None); }
            Ok(true) if !runs => {
                let at = self.page().and_then(|p| p.reel.plan.as_ref()).map_or(0.0, |p| p.begins(scene));
                self.reel_to(at);
                let clock = self.clock;
                if let Some(p) = &mut self.page { p.reel.playing = Some(clock); }
            }
            Ok(_) => {}
        }
    }
    /// `0:07`, or `7.5 s` for something short.
    pub fn long_words(s: f64) -> String { if s < 60.0 { format!("{} s", fmt(s, 1)) } else { format!("{}:{:02}", (s / 60.0) as u32, s as u32 % 60) } }
}

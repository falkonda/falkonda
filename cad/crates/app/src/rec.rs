//! The window as a film while somebody works in it: with the pointer and its clicks, and with a voice if wanted.
//! Pictures are taken only when something changes, and packed on a thread of their own.
use ecad_say::{Said, say, word};
use crate::app::{App, BAR};
use crate::front::Front;
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use app_clip::{Pcm, Pixels, scaled};
use app_draw::{Draw, Size};
use app_picture::film::Film;
use app_sound::Recorder;
use app_ui::el::{Put, col, icon, key, row, text};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

/// Milliseconds between two pictures.
const EACH: f64 = 1000.0 / 30.0;
/// No longer than this, in seconds.
const LONGEST: f64 = 1200.0;
/// The longer side of the film. Letters can still be read at it.
const SIDE: u32 = 1920;
/// So long a click can be seen, in milliseconds.
const GLOW: f64 = 320.0;

pub enum Rec { /** With what it should begin. */ Asks { voice: bool }, Runs(Runs), Packs, Done { film: Arc<Vec<u8>>, long: f64 } }
#[derive(Clone, Copy, PartialEq)]
struct Hand { x: f32, y: f32, down: bool }
enum Shot { Seen { ms: f64, w: u32, h: u32, px: Vec<u8> }, Hand { ms: f64, hand: Hand }, End { ms: f64 } }
pub struct Runs {
    /// The clock when it began.
    from: f64,
    to: Sender<Shot>, packs: Option<JoinHandle<Result<Film, Said>>>,
    /// Pictures that wait to be packed.
    waits: Arc<AtomicUsize>,
    seen: f64, hand: Option<Hand>, told: f64, glow: f64,
    /// Something was drawn too soon after the last picture, and has to be taken a little later.
    owed: bool,
    mic: Option<Recorder>, /** When the voice began. */ mic_at: Option<f64>, pub loud: f32,
}

/// Red, green, blue and alpha of a disc or a ring around a place, laid over a picture.
fn disc(px: &mut [u8], (w, h): (usize, usize), (cx, cy): (f32, f32), (inner, outer): (f32, f32), [r, g, b]: [u8; 3], a: f32) {
    let (x0, x1, y0, y1) = ((cx - outer - 1.0).max(0.0) as usize, ((cx + outer + 2.0).max(0.0) as usize).min(w), (cy - outer - 1.0).max(0.0) as usize, ((cy + outer + 2.0).max(0.0) as usize).min(h));
    for y in y0..y1 { for x in x0..x1 {
        let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
        let k = (outer - d + 0.5).clamp(0.0, 1.0) * (d - inner + 0.5).clamp(0.0, 1.0) * a;
        if k > 0.0 { let i = (y * w + x) * 4; for (p, c) in px[i..i + 3].iter_mut().zip([r, g, b]) { *p = (f32::from(*p) * (1.0 - k) + f32::from(c) * k + 0.5) as u8; } }
    } }
}
/// The arrow of the pointer: black with a white edge. `k` is its size.
fn arrow(px: &mut [u8], (w, h): (usize, usize), (ax, ay): (f32, f32), k: f32) {
    const P: [(f32, f32); 7] = [(0.0, 0.0), (0.0, 17.0), (3.9, 13.3), (6.5, 19.4), (9.2, 18.2), (6.7, 12.3), (12.0, 12.3)];
    let p = P.map(|q| (ax + q.0 * k, ay + q.1 * k));
    // how far a point is from the outline, less than nothing inside
    let far = |x: f32, y: f32| {
        let (mut d, mut inside) = (f32::MAX, false);
        for i in 0..P.len() {
            let (a, b) = (p[i], p[(i + 1) % P.len()]);
            let (ex, ey, wx, wy) = (b.0 - a.0, b.1 - a.1, x - a.0, y - a.1);
            let t = ((wx * ex + wy * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
            d = d.min((wx - ex * t).hypot(wy - ey * t));
            if (a.1 > y) != (b.1 > y) && x < ex * (y - a.1) / ey + a.0 { inside = !inside; }
        }
        if inside { -d } else { d }
    };
    let edge = 1.3 * k;
    let (x0, x1, y0, y1) = ((ax - 3.0 * k).max(0.0) as usize, ((ax + 15.0 * k).max(0.0) as usize).min(w), (ay - 3.0 * k).max(0.0) as usize, ((ay + 23.0 * k).max(0.0) as usize).min(h));
    for y in y0..y1 { for x in x0..x1 {
        let d = far(x as f32 + 0.5, y as f32 + 0.5);
        let i = (y * w + x) * 4;
        for (k, c) in [((edge - d + 0.5).clamp(0.0, 1.0), 255.0), ((0.5 - d).clamp(0.0, 1.0), 20.0)] { for v in &mut px[i..i + 3] { *v = (f32::from(*v) * (1.0 - k) + c * k + 0.5) as u8; } }
    } }
}

/// Even, and not longer than [`SIDE`].
fn size_for(w: u32, h: u32) -> (usize, usize) { let k = (f64::from(SIDE) / f64::from(w.max(h).max(1))).min(1.0); let e = |v: u32| ((f64::from(v) * k / 2.0).round() as usize * 2).max(16); (e(w), e(h)) }

/// Makes a film of what comes, until it ends.
fn pack(shots: &Receiver<Shot>, waits: &AtomicUsize) -> Result<Film, Said> {
    let mut film: Option<(Film, (usize, usize))> = None;
    // the window without a pointer; how large it was in its own points
    let (mut base, mut own): (Vec<u8>, (u32, u32)) = (vec![], (1, 1));
    let mut hand: Option<Hand> = None;
    // up to here the film goes, in whole milliseconds
    let mut until = 0u32;
    while let Ok(s) = shots.recv() {
        let ms = match s {
            Shot::End { ms } => { if let Some((f, _)) = &mut film { f.hold((ms.max(0.0) as u32).saturating_sub(until)); } break; }
            Shot::Hand { ms, hand: h } => { waits.fetch_sub(1, Ordering::Relaxed); hand = Some(h); ms }
            Shot::Seen { ms, w, h, px } => {
                waits.fetch_sub(1, Ordering::Relaxed);
                let size = match &film { Some((_, s)) => *s, None => size_for(w, h) };
                own = (w, h);
                let new = if (w as usize, h as usize) == size { px } else {
                    // a window that has another size by now stands in the middle
                    let k = (size.0 as f64 / f64::from(w)).min(size.1 as f64 / f64::from(h));
                    let (pw, ph) = (size.0 as f64 / k, size.1 as f64 / k);
                    scaled(&Pixels { w: w as usize, h: h as usize, px }, [(f64::from(w) - pw) / 2.0, (f64::from(h) - ph) / 2.0, pw, ph], size)
                };
                if new == base { continue; }
                base = new;
                if film.is_none() { film = Some((Film::quick(size.0, size.1)?, size)); }
                ms
            }
        };
        let Some((f, size)) = &mut film else { continue };
        let mut px = base.clone();
        if let Some(h) = hand.filter(|h| h.x >= 0.0) {
            let k = (size.0 as f32 / own.0 as f32).min(size.1 as f32 / own.1 as f32);
            let at = (h.x * k + (size.0 as f32 - own.0 as f32 * k) / 2.0, h.y * k + (size.1 as f32 - own.1 as f32 * k) / 2.0);
            let big = (size.0 as f32 / 1400.0).max(0.8);
            if h.down { disc(&mut px, *size, at, (0.0, 17.0 * big), [255, 170, 40], 0.38); disc(&mut px, *size, at, (15.0 * big, 17.5 * big), [240, 120, 0], 0.9); }
            arrow(&mut px, *size, at, big);
        }
        let ms = ms.max(0.0) as u32;
        // the first picture counts from the beginning, as the voice does
        let first = f.long() == 0.0;
        if !first && ms > until { f.hold(ms - until); until = ms; }
        let lasts = if first { ms + 1 } else { 1 };
        f.add_for(&px, lasts)?;
        until += lasts;
    }
    film.map(|f| f.0).ok_or_else(|| say!("nothing was drawn"))
}

impl App {
    /// Offers to record the window.
    pub fn rec_open(&mut self) {
        if matches!(self.rec, Some(Rec::Runs(_) | Rec::Packs)) { return; }
        if matches!(self.rec, Some(Rec::Done { .. })) { self.tell(say!("Put the last recording somewhere first, or throw it away"), None); return; }
        (self.menu, self.find, self.sheet) = (None, None, None);
        self.rec = Some(Rec::Asks { voice: false });
        self.dirty = true;
    }
    pub fn rec_start(&mut self) {
        let voice = matches!(self.rec, Some(Rec::Asks { voice: true }));
        let ((to, shots), waits) = (channel(), Arc::new(AtomicUsize::new(0)));
        let own = waits.clone();
        let packs = std::thread::spawn(move || pack(&shots, &own));
        let never = f64::NEG_INFINITY;
        self.rec = Some(Rec::Runs(Runs { from: self.clock, to, packs: Some(packs), waits, seen: never, hand: None, told: never, glow: never, owed: true, mic: (voice && !self.unseen).then(Recorder::start), mic_at: None, loud: 0.0 }));
        self.dirty = true;
    }
    pub fn rec_runs(&self) -> bool { matches!(self.rec, Some(Rec::Runs(_))) }
    /// So long it records, in seconds.
    pub fn rec_long(&self) -> f64 { if let Some(Rec::Runs(r)) = &self.rec { (self.clock - r.from).max(0.0) / 1000.0 } else { 0.0 } }
    /// Waits until all pictures are packed. The clock of a test runs faster than any computer packs, and then pictures are left out.
    #[cfg(test)]
    pub fn rec_keeps_up(&self) { if let Some(Rec::Runs(r)) = &self.rec { while r.waits.load(Ordering::Relaxed) > 0 && r.packs.as_ref().is_some_and(|p| !p.is_finished()) { std::thread::sleep(std::time::Duration::from_millis(1)); } } }
    pub fn rec_stop(&mut self) {
        let Some(Rec::Runs(mut r)) = self.rec.take() else { return };
        let long = (self.clock - r.from).max(0.0);
        let _ = r.to.send(Shot::End { ms: long });
        self.rec = Some(Rec::Packs);
        self.dirty = true;
        let voice = r.mic.take().zip(r.mic_at).map(|(m, at)| (m.take(), (at - r.from).max(0.0) / 1000.0));
        let Some(packs) = r.packs.take() else { return };
        self.worker.later(move |_| {
            let made = (|| {
                let film = packs.join().map_err(|_| say!("packing it failed"))??;
                let long = film.long();
                let track = match voice {
                    Some(((rate, l), at)) if rate > 0 && l.iter().any(|v| v.abs() > 0.002) => {
                        let mut both = vec![[0f32; 2]; (at * f64::from(rate)) as usize];
                        both.extend(l.iter().map(|v| [*v; 2]));
                        Some(app_picture::sound::track(&app_picture::sound::kept(Pcm { rate, both }, "voice")?, 100.0, long)?)
                    }
                    _ => None,
                };
                Ok::<_, String>((film.with(track.as_ref())?, long))
            })();
            move |a: &mut App| {
                a.dirty = true;
                a.rec = match made { Ok((film, long)) => Some(Rec::Done { film: Arc::new(film), long }), Err(e) => { a.tell(&say!("The window could not be recorded: {e}"), None); None } };
            }
        });
    }
    pub fn rec_forget(&mut self) { self.rec = None; self.dirty = true; }
    pub fn rec_save(&mut self) {
        let Some(Rec::Done { .. }) = &self.rec else { return };
        crate::dialog::save(self, say!("Save the recording"), say!("Recording.mp4"), ("MP4", "mp4"), |a, p| a.rec_write(p));
    }
    pub fn rec_write(&mut self, to: PathBuf) {
        let Some(Rec::Done { film, .. }) = &self.rec else { return };
        let (film, to) = (film.clone(), if to.extension().is_some() { to } else { to.with_extension("mp4") });
        self.worker.later(move |_| { let done = app_doc::file::replace(&to, &film); move |a: &mut App| { if done.is_ok() { a.rec_forget(); } a.exported(&to, done); } });
    }
    /// It becomes a scene of the video of the open part.
    pub fn rec_put(&mut self) {
        let Some(Rec::Done { film, .. }) = &self.rec else { return };
        let film = film.clone();
        self.open_picture();
        if self.page().is_none() { return; }
        if self.pic().is_some_and(|p| p.film == 0) { self.reel_kind(true); }
        let name = (1..).map(|i| format!("Recording {i}")).find(|n| self.pic().is_none_or(|p| p.reel.clip(n).is_none())).unwrap_or_default();
        self.rec_forget();
        let own = name.clone();
        self.clip_from(name, None, move |far| app_picture::clip::made(film.to_vec(), &own, far));
    }
    /// Time goes on: where the pointer is, and what is still to be taken.
    pub fn rec_tick(&mut self, down: bool, scale: f32) -> bool {
        let (clock, at) = (self.clock, self.pointer);
        let Some(Rec::Runs(r)) = &mut self.rec else { return false };
        let ready = r.mic.as_mut().filter(|_| r.mic_at.is_none()).map_or(Ok(false), Recorder::ready);
        if ready == Ok(true) { r.mic_at = Some(clock); }
        if down && !r.hand.is_some_and(|h| h.down) { r.glow = clock + GLOW; }
        let hand = Hand { x: at.x * scale, y: at.y * scale, down: down || clock < r.glow };
        // a slow computer gets fewer pictures, and the film never falls behind. But a click is always told, when it came: it lasts shorter than such a computer may need for the pictures that wait
        let clicks = r.hand.is_some_and(|h| h.down) != hand.down;
        if r.hand != Some(hand) && (clicks || clock - r.told >= EACH && r.waits.load(Ordering::Relaxed) <= 3) { r.waits.fetch_add(1, Ordering::Relaxed); let _ = r.to.send(Shot::Hand { ms: clock - r.from, hand }); (r.hand, r.told) = (Some(hand), clock); }
        let second = |t: f64| ((t - r.from) / 1000.0) as i64;
        let turned = second(clock) != second(clock - 60.0) || r.mic.is_some();
        if let Some(m) = &r.mic { r.loud = (r.loud * 0.85).max(m.loud()); }
        let draws = r.owed && clock - r.seen >= EACH;
        let over = (clock - r.from) / 1000.0 >= LONGEST;
        if turned { self.dirty = true; }
        if let Err(e) = ready { if let Some(Rec::Runs(r)) = &mut self.rec { r.mic = None; } self.tell(&say!("Only the window is recorded, not your voice: {e}"), None); }
        if over { self.rec_stop(); self.tell(say!("A recording ends after 20 minutes"), None); }
        draws
    }
    pub fn rec_wake(&self) -> Option<f64> {
        let Some(Rec::Runs(r)) = &self.rec else { return None };
        let second = r.from + (((self.clock - r.from) / 1000.0).floor() + 1.0) * 1000.0;
        Some(if r.mic.is_some() || r.owed || self.clock < r.glow + 2.0 * EACH || r.waits.load(Ordering::Relaxed) > 3 { self.clock + EACH } else { second })
    }
    /// Whether a picture of the window is wanted now. If one is but comes too soon, it is owed.
    fn rec_wants(&mut self) -> bool {
        let clock = self.clock;
        let Some(Rec::Runs(r)) = &mut self.rec else { return false };
        r.owed = clock - r.seen < EACH || r.waits.load(Ordering::Relaxed) > 3;
        if !r.owed { r.seen = clock; }
        !r.owed
    }
    /// A picture of the window, as the film shows it.
    pub fn rec_seen(&mut self, w: u32, h: u32, px: Vec<u8>) { let clock = self.clock; if let Some(Rec::Runs(r)) = &mut self.rec { r.waits.fetch_add(1, Ordering::Relaxed); let _ = r.to.send(Shot::Seen { ms: clock - r.from, w, h, px }); } }
}
impl Front {
    /// Takes a picture of the window for the film, if one runs. The mark that says so is not in it.
    pub fn record(&mut self, d: &mut Draw, size: Size) {
        if !self.app.rec_wants() { return; }
        match self.picture_without(d, size, key("rec")) { Ok(px) => self.app.rec_seen(size.w, size.h, px), Err(e) => { self.app.rec_forget(); self.app.tell(&say!("The window cannot be recorded: {e}"), None); } }
    }
}

/// The mark above the stage: what is asked, how long it runs, and where the film should go.
pub fn mark(v: &V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let r = a.rec.as_ref()?;
    let plate = row().id(key("rec")).pads(6.0, 8.0, 6.0, 14.0).gap(12.0).min_h(44.0).round(R2).fill(t.float).ring(1.0, t.line).solid();
    let red = || app_ui::el::draw(move |b, n| b.fill(n.r, 6.0, t.red)).size(12.0, 12.0);
    let away = |tip: &str| ib_small(t, "close", false, act(App::rec_forget)).tip(tip, "", "");
    let plate = match r {
        Rec::Asks { voice } => { let on = *voice; plate.kid(icon("record", 20.0).ink(t.red)).kid(text(say!("Record this window"), bold()).ink(t.ink))
            .kid(seg_words(t, "rec-voice", vec![(None, say!("Silent"), !on, act(|a| { a.rec = Some(Rec::Asks { voice: false }); a.dirty = true; })), (Some("mic"), say!("With my voice"), on, act(|a| { a.rec = Some(Rec::Asks { voice: true }); a.dirty = true; }))]))
            .kid(btn(t, None, say!("Start recording"), Look::Main, act(App::rec_start))).kid(away(word!("Not now"))) }
        Rec::Runs(r) => { let loud = r.loud.sqrt().clamp(0.0, 1.0); let s = a.rec_long() as u32; plate.kid(red()).kid(text(format!("{}:{:02}", s / 60, s % 60), bold()).ink(t.ink))
            .maybe(r.mic.is_some().then(|| app_ui::el::draw(move |b, n| { b.fill(n.r, 3.0, t.well); b.fill(app_ui::geom::rect(n.r.x, n.r.y, n.r.w * loud, n.r.h), 3.0, t.red); }).size(60.0, 6.0)))
            .kid(btn(t, None, say!("Stop recording"), Look::Main, act(App::rec_stop)).tip(say!("Stop recording"), "", say!("This mark is not in the film"))) }
        Rec::Packs => plate.pads(6.0, 14.0, 6.0, 14.0).kid(text(say!("Packing the recording"), bold()).ink(t.ink)),
        Rec::Done { long, .. } => { let part = a.work().is_some() || a.page().is_some(); plate.kid(icon("film", 20.0).ink(t.ink2)).kid(text(say!("Recorded: {}", App::long_words(*long)), bold()).ink(t.ink))
            .maybe(part.then(|| btn(t, None, say!("Put it in the video"), Look::Main, act(App::rec_put)).tip(say!("Put it in the video"), "", say!("It becomes a scene of the video of this part")))).kid(btn(t, None, say!("Save it"), if part { Look::Plain } else { Look::Main }, act(App::rec_save))).kid(away(word!("Throw it away"))) }
    };
    let s = if a.here.is_some() { a.stage() } else { app_ui::geom::rect(0.0, BAR, a.size.x, a.size.y - BAR) };
    Some(row().abs(Some(s.x), Some(s.y + 10.0), Some(a.size.x - s.right()), None).justify(Put::Center).through().kid(col().kid(plate)))
}

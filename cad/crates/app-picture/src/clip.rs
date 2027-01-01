//! Films and pictures of the person's own between the scenes of a film: made ready for the project, and shown at any size.
use ecad_say::{Said, say};
use crate::film::Film;
use crate::photo::{from_text, held, to_text, turned};
use app_clip::{Movie, Pcm, Pixels, Reader, scaled};
use app_doc::reel::Clip;
use render_scene::util::image::ImageNumber;
use render_scene::util::image_io::{self, read_pixels};
use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// A film goes into the project as it is up to this size, and up to so many points along its longer side. More is packed anew.
const AS_IT_IS: usize = 40 << 20;
const SIDE: usize = 1920;
/// A picture is larger, as somebody may go near to it.
const STILL: usize = 2880;
/// Longer ones make a project too heavy, in seconds.
const LONGEST: f64 = 300.0;

/// The film or the picture in a file. `far` hears how far it is, 0 to 1, and says whether to go on.
pub fn read(file: &Path, far: &(dyn Fn(f32) -> bool + Sync)) -> Result<Clip, Said> {
    let size = std::fs::metadata(file).map_err(|e| Said::name(e.to_string()))?.len();
    if size > 4 << 30 { return Err(say!("it is larger than 4 GB")); }
    made(std::fs::read(file).map_err(|e| Said::name(e.to_string()))?, &file.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()), far)
}
/// Whether it is one of these by its name.
pub fn is(file: &Path) -> bool { file.extension().is_some_and(|e| ENDS.iter().any(|k| e.eq_ignore_ascii_case(k))) }
pub const ENDS: [&str; 7] = ["mp4", "mov", "m4v", "png", "jpg", "jpeg", "hdr"];

pub fn made(data: Vec<u8>, name: &str, far: &(dyn Fn(f32) -> bool + Sync)) -> Result<Clip, Said> {
    if data.get(4..8) == Some(b"ftyp") && data.get(8..12).is_some_and(|b| matches!(b, b"heic" | b"heix" | b"mif1" | b"avif")) { return Err(say!("HEIC and AVIF pictures cannot be read. Save it as a JPG")); }
    if data.starts_with(b"GIF8") { return Err(say!("a GIF cannot be read. Save it as an MP4")); }
    if data.get(8..12) == Some(b"WEBP") { return Err(say!("WebP cannot be read. Save it as a PNG or a JPG")); }
    if let Some(p) = still(&data) {
        let p = p?;
        let k = (STILL as f64 / p.w.max(p.h) as f64).min(1.0);
        let px = if k == 1.0 && data.len() < 6 << 20 { to_text(&data) } else {
            // one picture of a film: far smaller than a PNG, and as good
            let even = |v: usize| ((v as f64 * k / 2.0).round() as usize * 2).max(16);
            let (w, h) = (even(p.w), even(p.h));
            let mut f = Film::packed(w, h, 1, 12)?;
            f.add(&scaled(&p, [0.0, 0.0, p.w as f64, p.h as f64], (w, h)))?;
            to_text(&f.file()?)
        };
        return Ok(Clip { name: name.into(), w: p.w as u32, h: p.h as u32, ms: 0, heard: false, px });
    }
    let m = Movie::read(&data)?;
    if m.long > LONGEST { return Err(say!("it is longer than {} minutes. Cut it first", LONGEST / 60.0)); }
    let ((w, h), long, data) = (m.size(), m.long, Arc::new(data));
    let clip = |w: usize, h: usize, heard: bool, d: &[u8]| Clip { name: name.into(), w: w as u32, h: h as u32, ms: (long * 1000.0).round() as u32, heard, px: to_text(d) };
    // sound that cannot be read is no reason to refuse the film
    let sound = Pcm::of_film(&data, &m).and_then(Result::ok).filter(|p| p.both.iter().any(|s| s[0].abs().max(s[1].abs()) > 1e-4));
    Reader::new(data.clone(), &m)?.at(0.0)?;
    if data.len() <= AS_IT_IS && w.max(h) <= SIDE { return Ok(clip(w, h, sound.is_some(), &data)); }
    let k = (SIDE as f64 / w.max(h) as f64).min(1.0);
    let even = |v: usize| ((v as f64 * k / 2.0).round() as usize * 2).max(16);
    let small = (even(w), even(h));
    let made = anew(&data, &m, small, sound.as_ref(), far)?;
    Ok(clip(small.0, small.1, sound.is_some(), &made))
}
/// Packs a film again. Parts of it at the same time, as each begins with a whole picture.
fn anew(data: &Arc<Vec<u8>>, m: &Movie, size: (usize, usize), sound: Option<&Pcm>, far: &(dyn Fn(f32) -> bool + Sync)) -> Result<Vec<u8>, Said> {
    let count = m.seen.pieces.len();
    let rate = (count as f64 / m.long.max(0.04)).round().clamp(1.0, 30.0);
    let all = ((m.long * rate).round() as usize).max(1);
    let hands = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 6).min(all.div_ceil(30));
    let (done, stop) = (AtomicUsize::new(0), AtomicBool::new(false));
    let parts: Vec<Result<Film, Said>> = std::thread::scope(|s| {
        let l: Vec<_> = (0..hands).map(|k| { let (done, stop) = (&done, &stop); s.spawn(move || -> Result<Film, Said> {
            let mut r = Reader::new(data.clone(), m)?;
            let mut f = Film::packed(size.0, size.1, rate as u32, 21)?;
            for i in k * all / hands..(k + 1) * all / hands {
                if stop.load(Ordering::Relaxed) { return Err("stopped".into()); }
                let p = r.at(i as f64 / rate)?;
                f.add(&scaled(&p, [0.0, 0.0, p.w as f64, p.h as f64], size))?;
                if !far(done.fetch_add(1, Ordering::Relaxed) as f32 / all as f32) { stop.store(true, Ordering::Relaxed); }
            }
            Ok(f)
        }) }).collect();
        l.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(say!("its pictures cannot be read")))).collect()
    });
    let mut whole: Option<Film> = None;
    for p in parts { let p = p?; match &mut whole { Some(w) => w.and_then(p)?, None => whole = Some(p) } }
    let track = sound.map(|p| crate::sound::packed(p, 160_000)).transpose()?;
    whole.ok_or(say!("there are no pictures in it"))?.with(track.as_ref())
}
/// The picture in a PNG or a JPG, as it was held. Nothing: it is something else.
fn still(data: &[u8]) -> Option<Result<Pixels, Said>> {
    if !(data.starts_with(&[0xff, 0xd8]) || data.starts_with(b"\x89PNG") || data.starts_with(b"#?")) { return None; }
    let read = || -> Result<Pixels, Said> {
        let (spec, px) = read_pixels(data).map_err(|e| Said::name(e.to_string()))?;
        let (w, h, n) = (spec.width, spec.height, spec.nchannels);
        if w == 0 || h == 0 || n == 0 { return Err(say!("it is empty")); }
        let light = |v: f32| { let v = v.clamp(0.0, 1.0); ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) * 255.0 + 0.5) as u8 };
        let byte = |i: usize| match &px { image_io::Pixels::Byte(v) => v[i], image_io::Pixels::Ushort(v) => (v[i] >> 8) as u8, image_io::Pixels::Half(v) => light(v[i].to_float()), image_io::Pixels::Float(v) => light(v[i]) };
        let held = held(data);
        let (tw, th) = if held > 4 { (h, w) } else { (w, h) };
        let mut out = Vec::with_capacity(w * h * 4);
        for y in 0..th { for x in 0..tw {
            let (u, v) = turned(held, x, y, w, h);
            let i = (v * w + u) * n;
            let g = byte(i);
            out.extend(match n { 1 => [g, g, g, 255], 2 => [g, g, g, byte(i + 1)], 3 => [g, byte(i + 1), byte(i + 2), 255], _ => [g, byte(i + 1), byte(i + 2), byte(i + 3)] });
        } }
        Ok(Pixels { w: tw, h: th, px: out })
    };
    Some(read())
}

/// A clip that is ready to be shown.
pub struct Source { what: What, /** What can be seen beside it is the ground, as it is clear itself. */ clear: bool, back: [u8; 3], last: Option<(Shown, (usize, usize), Vec<u8>)> }
enum What { Still(Arc<Pixels>), Film(Box<Reader>) }
/// What a scene shows of a clip in one picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown { pub clip: String, /** This second of it. */ pub at: f64, pub near: f64, pub whole: bool }

impl Source {
    /// `back` is what lies behind a picture that is clear in places.
    pub fn open(c: &Clip, back: [u8; 3]) -> Result<Self, Said> {
        let data = from_text(&c.px).ok_or_else(|| say!("{} is damaged in the project: add it again", c.name))?;
        if let Some(p) = still(&data) {
            let mut p = p?;
            let clear = p.px.chunks_exact(4).any(|q| q[3] < 250);
            for q in p.px.chunks_exact_mut(4) { let a = u32::from(q[3]); for (q, b) in q.iter_mut().zip(back) { *q = ((u32::from(*q) * a + u32::from(b) * (255 - a) + 127) / 255) as u8; } q[3] = 255; }
            return Ok(Self { what: What::Still(Arc::new(p)), clear, back, last: None });
        }
        let m = Movie::read(&data)?;
        Ok(Self { what: What::Film(Box::new(Reader::new(Arc::new(data), &m)?)), clear: false, back, last: None })
    }
    /// The picture of the film for that. `size` is its width and height.
    pub fn picture(&mut self, s: &Shown, size: (usize, usize)) -> Result<Vec<u8>, Said> {
        let s = &match &self.what { What::Still(_) => Shown { at: 0.0, ..s.clone() }, What::Film(r) => Shown { at: r.time(r.index(s.at)), ..s.clone() } };
        if let Some((o, z, px)) = &self.last && (o, *z) == (s, size) { return Ok(px.clone()); }
        let p = match &mut self.what { What::Still(p) => p.clone(), What::Film(r) => r.at(s.at + 1e-6)? };
        let px = self.laid(&p, s, size);
        self.last = Some((s.clone(), size, px.clone()));
        Ok(px)
    }
    fn laid(&self, p: &Pixels, s: &Shown, (w, h): (usize, usize)) -> Vec<u8> {
        let (pw, ph, tw, th) = (p.w as f64, p.h as f64, w as f64, h as f64);
        let near = s.near.clamp(0.1, 20.0);
        let (fill, fit) = ((tw / pw).max(th / ph), (tw / pw).min(th / ph));
        let part = |k: f64| [(pw - tw / k) / 2.0, (ph - th / k) / 2.0, tw / k, th / k];
        if !s.whole { return scaled(p, part(fill * near.max(1.0)), (w, h)); }
        let k = fit * near;
        // as large as it gets there, and whole points
        let (iw, ih) = (((pw * k).round() as usize).min(w).max(1), ((ph * k).round() as usize).min(h).max(1));
        if (iw, ih) == (w, h) { return scaled(p, part(k), (w, h)); }
        let mut out = if self.clear { [self.back[0], self.back[1], self.back[2], 255].repeat(w * h) } else { soft(&scaled(p, part(fill), (48, (48 * h).div_ceil(w).max(2))), (w, h)) };
        let own = scaled(p, [(pw - iw as f64 / k) / 2.0, (ph - ih as f64 / k) / 2.0, iw as f64 / k, ih as f64 / k], (iw, ih));
        let (x, y) = ((w - iw) / 2, (h - ih) / 2);
        for (r, line) in own.chunks_exact(iw * 4).enumerate() { let i = ((y + r) * w + x) * 4; out[i..i + iw * 4].copy_from_slice(line); }
        out
    }
}
/// The same picture out of focus and darker, for beside it.
fn soft(small: &[u8], (w, h): (usize, usize)) -> Vec<u8> {
    let (sw, sh) = (48, small.len() / 4 / 48);
    let mut v: Vec<[f32; 3]> = small.chunks_exact(4).map(|q| [f32::from(q[0]), f32::from(q[1]), f32::from(q[2])]).collect();
    for _ in 0..3 {
        for (dx, dy) in [(1i64, 0i64), (0, 1)] {
            v = (0..sw * sh).map(|i| { let (x, y) = ((i % sw) as i64, (i / sw) as i64); let mut s = [0f32; 3]; for k in -2..=2 { let j = (y + dy * k).clamp(0, sh as i64 - 1) as usize * sw + (x + dx * k).clamp(0, sw as i64 - 1) as usize; for (s, q) in s.iter_mut().zip(v[j]) { *s += q / 5.0; } } s }).collect();
        }
    }
    let px: Vec<u8> = v.iter().flat_map(|q| [(q[0] * 0.55) as u8, (q[1] * 0.55) as u8, (q[2] * 0.55) as u8, 255]).collect();
    scaled(&Pixels { w: sw, h: sh, px }, [0.0, 0.0, sw as f64, sh as f64], (w, h))
}
/// What lies behind a clear picture: the ground of the film.
pub fn behind(pic: &app_doc::pic::Pic) -> [u8; 3] {
    use app_doc::pic::Ground;
    match pic.ground { Ground::Dark => [14, 14, 16], Ground::Grey => [150, 151, 153], Ground::Color => pic.paint.map(|v| (v * 255.0).round() as u8), _ => [255; 3] }
}

/// Shows clips on the page while the film plays there: on a thread of its own, and only the newest that was asked for.
pub struct Screen { asks: Sender<Ask>, told: Arc<Mutex<Option<Told>>>, asked: Option<(Shown, (usize, usize))>, waits: Arc<AtomicUsize> }
struct Ask { clip: Arc<Clip>, what: Shown, size: (usize, usize), back: [u8; 3] }
/// A picture of a clip, or why there is none.
pub type Told = Result<(Shown, (usize, usize), Arc<Vec<u8>>), Said>;
impl Screen {
    /// `ring` is called when there is something new.
    pub fn new(ring: impl Fn() + Send + 'static) -> Self {
        let (asks, heard) = channel::<Ask>();
        let (told, waits) = (Arc::new(Mutex::new(None)), Arc::new(AtomicUsize::new(0)));
        let (mine, left) = (told.clone(), waits.clone());
        std::thread::spawn(move || {
            let mut open: Vec<(Arc<Clip>, [u8; 3], Source)> = vec![];
            while let Ok(mut q) = heard.recv() {
                let mut done = 1;
                while let Ok(n) = heard.try_recv() { q = n; done += 1; }
                let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Told {
                    if !open.iter().any(|o| Arc::ptr_eq(&o.0, &q.clip) && o.1 == q.back) {
                        // a few stay open, as going back and forth is quick then
                        if open.len() > 3 { open.remove(0); }
                        open.push((q.clip.clone(), q.back, Source::open(&q.clip, q.back)?));
                    }
                    let s = open.iter_mut().find(|o| Arc::ptr_eq(&o.0, &q.clip) && o.1 == q.back).ok_or(say!("a clip is missing"))?;
                    s.2.picture(&q.what, q.size).map(|px| (q.what.clone(), q.size, Arc::new(px)))
                })).unwrap_or_else(|_| Err(say!("it cannot be read")));
                *mine.lock().unwrap_or_else(PoisonError::into_inner) = Some(made.map_err(|e| say!("{}: {e}", q.clip.name)));
                left.fetch_sub(done, Ordering::SeqCst);
                ring();
            }
        });
        Self { asks, told, asked: None, waits }
    }
    pub fn ask(&mut self, clip: &Arc<Clip>, what: &Shown, size: (usize, usize), back: [u8; 3]) {
        if self.asked.as_ref().is_some_and(|a| (&a.0, a.1) == (what, size)) { return; }
        self.asked = Some((what.clone(), size));
        self.waits.fetch_add(1, Ordering::SeqCst);
        let _ = self.asks.send(Ask { clip: clip.clone(), what: what.clone(), size, back });
    }
    /// What is new since the last time.
    pub fn told(&self) -> Option<Told> { self.told.lock().unwrap_or_else(PoisonError::into_inner).take() }
    /// Something that was asked for is still to come.
    pub fn busy(&self) -> bool { self.waits.load(Ordering::SeqCst) > 0 }
    /// The next one is asked for even if it is the same.
    pub fn again(&mut self) { self.asked = None; }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A film whose picture `i` is as bright as `10 + 4 i`, with a red field at its left edge, and maybe a tone from second `tone` on.
    pub(crate) fn film(w: usize, h: usize, pictures: usize, tone: Option<f64>) -> Vec<u8> {
        let mut f = Film::packed(w, h, 24, 16).unwrap();
        for i in 0..pictures { let g = (10 + 4 * i).min(255) as u8; f.add(&(0..w * h).flat_map(|k| if k % w < w / 8 { [220, 20, 20, 255] } else { [g, g, g, 255] }).collect::<Vec<_>>()).unwrap(); }
        let t = tone.map(|from| crate::sound::packed(&beep(from, pictures as f64 / 24.0), 128_000).unwrap());
        f.with(t.as_ref()).unwrap()
    }
    pub(crate) fn beep(from: f64, long: f64) -> Pcm { Pcm { rate: 48_000, both: (0..(long * 48_000.0) as usize).map(|i| { let t = i as f64 / 48_000.0; if t < from { [0.0; 2] } else { [(0.3 * (std::f64::consts::TAU * 1000.0 * t).sin()) as f32; 2] } }).collect() } }
    fn go(_: f32) -> bool { true }
    fn dot(px: &[u8], w: usize, x: usize, y: usize) -> [u8; 3] { let i = (y * w + x) * 4; [px[i], px[i + 1], px[i + 2]] }
    fn near(a: [u8; 3], b: [u8; 3], by: u8) -> bool { a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= by) }

    #[test]
    fn a_film_fills_the_picture_or_shows_all() {
        let c = made(film(160, 320, 24, Some(0.5)), "a.mp4", &go).unwrap();
        assert_eq!((c.w, c.h, c.ms, c.heard), (160, 320, 1000, true));
        assert!(!made(film(160, 320, 3, None), "a.mp4", &go).unwrap().heard);
        let mut s = Source::open(&c, [0; 3]).unwrap();
        let show = |at: f64, whole| Shown { clip: "a.mp4".into(), at, near: 1.0, whole };
        for i in [0, 5, 23, 7] {
            let g = 10 + 4 * i as u8;
            let px = s.picture(&show(f64::from(i) / 24.0 + 0.01, false), (640, 360)).unwrap();
            assert!(near(dot(&px, 640, 320, 180), [g; 3], 3) && near(dot(&px, 640, 20, 10), [220, 20, 20], 12), "{i}: {:?} {:?}", dot(&px, 640, 320, 180), dot(&px, 640, 20, 10));
            // all of it stands in the middle, 180 wide, and beside it is something darker
            let px = s.picture(&show(f64::from(i) / 24.0 + 0.01, true), (640, 360)).unwrap();
            assert!(near(dot(&px, 640, 320, 5), [g; 3], 3) && near(dot(&px, 640, 235, 180), [220, 20, 20], 12) && dot(&px, 640, 600, 180)[1] < g.max(20), "{i}");
        }
        // nearer: the red edge is gone
        let px = s.picture(&Shown { near: 1.6, ..show(0.5, false) }, (640, 360)).unwrap();
        assert!(dot(&px, 640, 5, 180)[1] > 50);
    }
    #[test]
    fn pictures_are_shown_as_they_were_held() {
        // a wide PNG, half of it clear
        let mut d = vec![];
        let mut e = png::Encoder::new(&mut d, 40, 20);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&(0..800).flat_map(|i| if i % 40 < 20 { [0, 200, 0, 255] } else { [9, 9, 9, 0] }).collect::<Vec<_>>()).unwrap();
        let c = made(d, "logo.png", &go).unwrap();
        assert_eq!((c.w, c.h, c.ms), (40, 20, 0));
        let px = Source::open(&c, [250, 240, 230]).unwrap().picture(&Shown { clip: String::new(), at: 3.0, near: 1.0, whole: true }, (100, 100)).unwrap();
        assert!(near(dot(&px, 100, 20, 50), [0, 200, 0], 2) && near(dot(&px, 100, 80, 50), [250, 240, 230], 2) && near(dot(&px, 100, 50, 5), [250, 240, 230], 0));
        // a very large one is kept smaller and shows the same
        let mut d = vec![];
        png::Encoder::new(&mut d, 6000, 100).write_header().unwrap().write_image_data(&(0..600_000).map(|i| if i % 6000 < 3000 { 40 } else { 200 }).collect::<Vec<u8>>()).unwrap();
        let c = made(d, "wide.png", &go).unwrap();
        let px = Source::open(&c, [0; 3]).unwrap().picture(&Shown { clip: String::new(), at: 0.0, near: 1.0, whole: true }, (600, 100)).unwrap();
        assert!(c.w == 6000 && near(dot(&px, 600, 100, 50), [40; 3], 3) && near(dot(&px, 600, 500, 50), [200; 3], 3));
    }
    #[test]
    fn a_heavy_film_is_packed_anew_and_stays_the_same() {
        let d = film(320, 160, 60, Some(1.5));
        let m = Movie::read(&d).unwrap();
        let p = Pcm::of_film(&d, &m).unwrap().unwrap();
        let new = anew(&Arc::new(d), &m, (160, 80), Some(&p), &go).unwrap();
        let q = Movie::read(&new).unwrap();
        assert!(q.size() == (160, 80) && (q.long - 2.5).abs() < 1e-3 && q.seen.pieces.len() == 60, "{} {}", q.long, q.seen.pieces.len());
        let mut r = Reader::new(Arc::new(new.clone()), &q).unwrap();
        for i in [0, 29, 30, 31, 59] { let p = r.at(i as f64 / 24.0 + 0.01).unwrap(); assert!(near(dot(&p.px, 160, 100, 40), [10 + 4 * i as u8; 3], 3), "{i}"); }
        let p = Pcm::of_film(&new, &q).unwrap().unwrap();
        let at = p.both.iter().position(|s| s[0].abs() > 0.05).unwrap() as f64 / f64::from(p.rate);
        assert!((at - 1.5).abs() < 0.004, "{at}");
        assert_eq!(anew(&Arc::new(film(64, 64, 40, None)), &Movie::read(&film(64, 64, 40, None)).unwrap(), (32, 32), None, &|_| false).unwrap_err(), "stopped");
    }
    #[test]
    fn what_is_no_clip_says_why() {
        for (d, say) in [(&b"GIF89a"[..], "GIF"), (b"RIFF0000WEBPVP8 ", "WebP"), (b"\0\0\0\x18ftypheic", "HEIC"), (b"hello", "not an MP4"), (b"\x89PNG broken", "")] { let e = made(d.to_vec(), "x", &go).unwrap_err(); assert!(e.contains(say), "{}", e.english()); }
        assert!(Source::open(&Clip { name: "x.mp4".into(), px: "ab c".into(), ..Clip::default() }, [0; 3]).err().unwrap().contains("add it again"));
    }
}

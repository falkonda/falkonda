//! A film of the part: many pictures, packed as H.264 into an MP4 file, which every phone and every browser plays.
use ecad_say::{Said, say};
use crate::clip::Source;
use crate::letters::Pen;
use crate::sound::Track;
use crate::reel::{Frame, Plan, posed, tuned};
use crate::{Set, Settings, Thing, finished, noise, studio};
use app_doc::pic::{Ground, Pic};
use app_doc::reel::Cut;
use render_studio::{Bench, Render, Steady};
use rusty_h264_common::YuvFrame;
use rusty_h264_encoder::{Encoder, EncoderConfig, Preset};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Pictures in a second.
pub const RATE: u32 = 24;

/// Pictures one after the other, as they become a file.
pub struct Film { size: (usize, usize), encoder: Encoder, /** Parts of a second in which it counts. */ rate: u32, /** How long each picture stays, in these parts. */ lasts: Vec<u32>, stream: Vec<u8> }

impl Film {
    /// Width and height have to be even.
    pub fn new(width: usize, height: usize) -> Result<Self, Said> {
        // finer than 16 looks the same: what is left comes from keeping one colour for four points
        Self::packed(width, height, RATE, 16)
    }
    /// With so many pictures in a second, and as fine as `qp` says: less is finer.
    pub fn packed(width: usize, height: usize, rate: u32, qp: u8) -> Result<Self, Said> {
        Self::with_config(EncoderConfig { qp, framerate: rate as f32, gop_size: rate * 2, bframes: 0, preset: Preset::Quality, ..EncoderConfig::new(width, height) }, rate)
    }
    /// For pictures that come while somebody works: quick, and each stays as long as [`Film::add_for`] says, in thousandths of a second.
    pub fn quick(width: usize, height: usize) -> Result<Self, Said> {
        Self::with_config(EncoderConfig { qp: 20, framerate: 30.0, gop_size: 150, bframes: 0, preset: Preset::Fast, ..EncoderConfig::new(width, height) }, 1000)
    }
    fn with_config(c: EncoderConfig, rate: u32) -> Result<Self, Said> {
        let size = (c.width, c.height);
        Ok(Self { size, encoder: Encoder::new(c).map_err(|e| Said::name(format!("{e:?}")))?, rate, lasts: vec![], stream: vec![] })
    }
    /// Red, green, blue and alpha, from the top.
    pub fn add(&mut self, rgba: &[u8]) -> Result<(), Said> { self.add_for(rgba, 1) }
    pub fn add_for(&mut self, rgba: &[u8], lasts: u32) -> Result<(), Said> {
        let f = to_yuv(rgba, self.size.0, self.size.1);
        self.stream.extend(self.encoder.try_encode(&f).map_err(|e| Said::name(format!("{e:?}")))?);
        self.lasts.push(lasts);
        Ok(())
    }
    /// The last picture stays so much longer.
    pub fn hold(&mut self, more: u32) { if let Some(l) = self.lasts.last_mut() { *l += more; } }
    pub fn long(&self) -> f64 { self.lasts.iter().map(|l| f64::from(*l)).sum::<f64>() / f64::from(self.rate) }
    fn finish(&mut self) -> Result<(), Said> { self.stream.extend(self.encoder.try_flush().map_err(|e| Said::name(format!("{e:?}")))?); Ok(()) }
    /// Another one after it, made with the same size and in the same way.
    pub fn and_then(&mut self, mut next: Self) -> Result<(), Said> {
        self.finish()?;
        next.finish()?;
        self.stream.append(&mut next.stream);
        self.lasts.append(&mut next.lasts);
        Ok(())
    }
    pub fn file(self) -> Result<Vec<u8>, Said> { self.with(None) }
    /// The file with sound in it.
    pub fn with(mut self, sound: Option<&Track>) -> Result<Vec<u8>, Said> {
        self.finish()?;
        mp4(&self.stream, self.size, self.rate, &self.lasts, sound.filter(|s| !s.units.is_empty()))
    }
}

// it does not like to end with pictures in it
impl Drop for Film { fn drop(&mut self) { let _ = self.encoder.try_flush(); } }

/// Brightness for each point, colour for every four: how films keep them (BT.709, 16 to 235).
fn to_yuv(rgba: &[u8], w: usize, h: usize) -> YuvFrame {
    let at = |x: usize, y: usize| { let i = (y * w + x) * 4; [f32::from(rgba[i]), f32::from(rgba[i + 1]), f32::from(rgba[i + 2])] };
    let bright = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let whole = |v: f32| (v + 0.5) as u8;
    let y = (0..w * h).map(|i| whole(16.0 + bright(at(i % w, i / w)) * 219.0 / 255.0)).collect();
    let (mut u, mut v) = (Vec::with_capacity(w * h / 4), Vec::with_capacity(w * h / 4));
    for y in (0..h).step_by(2) {
        for x in (0..w).step_by(2) {
            let four = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
            let c = [0, 1, 2].map(|k| four.iter().map(|p| p[k]).sum::<f32>() / 4.0);
            u.push(whole(128.0 + (c[2] - bright(c)) / 1.8556 * 224.0 / 255.0));
            v.push(whole(128.0 + (c[0] - bright(c)) / 1.5748 * 224.0 / 255.0));
        }
    }
    YuvFrame { width: w, height: h, y, u, v }
}

/// The pieces of the stream, without the marks between them.
fn pieces(stream: &[u8]) -> Vec<&[u8]> {
    let mut starts = vec![];
    let mut i = 0;
    while i + 3 <= stream.len() { if stream[i..i + 3] == [0, 0, 1] { starts.push(i + 3); i += 3; } else { i += 1; } }
    starts.iter().enumerate().map(|(k, s)| {
        let mut end = starts.get(k + 1).map_or(stream.len(), |n| n - 3);
        while end > *s && stream[end - 1] == 0 { end -= 1; }
        &stream[*s..end]
    }).filter(|p| !p.is_empty()).collect()
}

fn b(name: &[u8; 4], inside: &[&[u8]]) -> Vec<u8> {
    let mut out = (8 + inside.iter().map(|p| p.len() as u32).sum::<u32>()).to_be_bytes().to_vec();
    out.extend(name);
    for p in inside { out.extend(*p); }
    out
}
fn n(list: &[u32]) -> Vec<u8> { list.iter().flat_map(|v| v.to_be_bytes()).collect() }

/// The same as the file says it: so many lie next to each other each time.
fn runs(l: &[usize]) -> Vec<u8> {
    let mut say: Vec<[u32; 3]> = vec![];
    for (i, k) in l.iter().enumerate() { if say.last().is_none_or(|s| s[1] != *k as u32) { say.push([i as u32 + 1, *k as u32, 1]); } }
    [n(&[0, say.len() as u32]), n(&say.concat())].concat()
}
/// How many there are until each full second. `long` is that of each, `rate` a second.
fn seconds(long: impl Iterator<Item = u32>, rate: u32) -> Vec<usize> {
    let (mut l, mut at) = (vec![], 0u64);
    for d in long { let s = (at / u64::from(rate)) as usize; if l.len() <= s { l.resize(s + 1, 0usize); } l[s] += 1; at += u64::from(d); }
    l.retain(|k| *k > 0);
    l
}
/// What the sound is, for a player. `long` is counted in pictures.
fn heard(t: &Track, long: u32, table: &[u8], at: &[u32]) -> Vec<u8> {
    let d = |tag: u8, inside: &[&[u8]]| -> Vec<u8> { let v = inside.concat(); [&[tag, v.len() as u8][..], &v].concat() };
    let (units, sizes) = (t.units.len() as u32, t.units.iter().map(|u| u.len() as u32).collect::<Vec<_>>());
    let bits = (sizes.iter().map(|s| f64::from(*s)).sum::<f64>() * 8.0 * f64::from(t.rate) / (f64::from(units) * f64::from(t.per))) as u32;
    let own = if t.config.is_empty() { vec![] } else { d(5, &[&t.config]) };
    let kind = d(4, &[&[t.kind, 0x15, 0, 0x18, 0], &n(&[bits, bits]), &own]);
    let esds = b(b"esds", &[&n(&[0]), &d(3, &[&[0, 0, 0], &kind, &d(6, &[&[2]])])]);
    let sample = b(b"mp4a", &[&n(&[0, 1, 0, 0, if t.one { 0x1_0010 } else { 0x2_0010 }, 0, t.rate << 16]), &esds]);
    b(b"trak", &[
        &b(b"tkhd", &[&n(&[3, 0, 0, 2, 0, long, 0, 0, 0, 0x100_0000, 0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000, 0, 0])]),
        // encoders put a little silence first, which nobody should hear
        &b(b"edts", &[&b(b"elst", &[&n(&[0, 1, long, t.early, 0x10000])])]),
        &b(b"mdia", &[
            &b(b"mdhd", &[&n(&[0, 0, 0, t.rate, units * t.per, 0x55c4_0000])]), &b(b"hdlr", &[&n(&[0, 0]), b"soun", &[0; 12], b"Sound\0"]),
            &b(b"minf", &[&b(b"smhd", &[&n(&[0, 0])]), &b(b"dinf", &[&b(b"dref", &[&n(&[0, 1]), &b(b"url ", &[&n(&[1])])])]), &b(b"stbl", &[
                &b(b"stsd", &[&n(&[0, 1]), &sample]), &b(b"stts", &[&n(&[0, 1, units, t.per])]), &b(b"stsc", &[table]), &b(b"stsz", &[&n(&[0, 0, units]), &n(&sizes)]), &b(b"stco", &[&n(&[0, at.len() as u32]), &n(at)]),
            ])]),
        ]),
    ])
}

/// The file around the stream (ISO/IEC 14496-12, -14 and -15).
fn mp4(stream: &[u8], (w, h): (usize, usize), rate: u32, lasts: &[u32], sound: Option<&Track>) -> Result<Vec<u8>, Said> {
    let pictures = lasts.len();
    let (mut settings, mut more): (Option<&[u8]>, Option<&[u8]>) = (None, None);
    let (mut data, mut sizes, mut whole) = (vec![], vec![], vec![]);
    for p in pieces(stream) {
        match p[0] & 31 {
            7 => settings = Some(p),
            8 => more = Some(p),
            kind @ (1 | 5) => {
                // a slice whose first block is block 0 begins a picture
                if p.get(1).is_some_and(|v| v & 0x80 != 0) { sizes.push(0u32); if kind == 5 { whole.push(sizes.len() as u32); } }
                let size = sizes.last_mut().ok_or(say!("a film without a beginning"))?;
                *size += 4 + p.len() as u32;
                data.extend((p.len() as u32).to_be_bytes());
                data.extend(p);
            }
            _ => {}
        }
    }
    let (s, q) = (settings.ok_or(say!("a film without settings"))?, more.ok_or(say!("a film without settings"))?);
    if sizes.len() != pictures || s.len() < 4 { return Err(say!("{} of {pictures} pictures are in the film", sizes.len())); }
    let long: u32 = lasts.iter().sum();
    let mut stays: Vec<[u32; 2]> = vec![];
    for l in lasts { match stays.last_mut() { Some(s) if s[1] == *l => s[0] += 1, _ => stays.push([1, *l]) } }
    let flat = n(&[0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000]);
    let mut config = vec![1, s[1], s[2], s[3], 0xff, 0xe1];
    config.extend((s.len() as u16).to_be_bytes()); config.extend(s);
    config.push(1); config.extend((q.len() as u16).to_be_bytes()); config.extend(q);
    // the high profiles say more: 4:2:0 with 8 bits
    if s[1] >= 100 { config.extend([0xfd, 0xf8, 0xf8, 0]); }
    let wide = ((w as u32) << 16) | h as u32;
    let sample = b(b"avc1", &[&n(&[0, 1, 0, 0, 0, 0, wide, 0x48_0000, 0x48_0000, 0, 0x1_0000]), &[0; 30], &[0, 0x18, 0xff, 0xff], &b(b"avcC", &[&config]), &b(b"colr", &[b"nclx", &[0, 1, 0, 1, 0, 1, 0]])]);
    // with music a second of pictures and a second of sound take turns, so that a player has both at hand
    let seen = if sound.is_some() { seconds(lasts.iter().copied(), rate) } else { vec![pictures] };
    let hear = sound.map_or(vec![], |s| seconds(s.units.iter().map(|_| s.per), s.rate));
    let (mut all, mut seen_at, mut hear_at) = (Vec::with_capacity(data.len()), vec![], vec![]);
    let (mut p, mut u, mut from) = (0, 0, 0);
    for i in 0..seen.len().max(hear.len()) {
        if let Some(k) = seen.get(i) { let end = from + sizes[p..p + k].iter().map(|s| *s as usize).sum::<usize>(); seen_at.push(all.len() as u32); all.extend(&data[from..end]); (p, from) = (p + k, end); }
        if let (Some(k), Some(s)) = (hear.get(i), sound) { hear_at.push(all.len() as u32); for v in &s.units[u..u + k] { all.extend(v); } u += k; }
    }
    let moved = |at: &[u32], by: u32| at.iter().map(|a| a + by).collect::<Vec<_>>();
    let table = |offset: u32| b(b"stbl", &[
        &b(b"stsd", &[&n(&[0, 1]), &sample]), &b(b"stts", &[&n(&[0, stays.len() as u32]), &n(&stays.concat())]), &b(b"stss", &[&n(&[0, whole.len() as u32]), &n(&whole)]),
        &b(b"stsc", &[&runs(&seen)]), &b(b"stsz", &[&n(&[0, 0, pictures as u32]), &n(&sizes)]), &b(b"stco", &[&n(&[0, seen_at.len() as u32]), &n(&moved(&seen_at, offset))]),
    ]);
    let info = |offset: u32| b(b"moov", &[
        &b(b"mvhd", &[&n(&[0, 0, 0, rate, long, 0x10000, 0x0100_0000, 0, 0]), &flat, &[0; 24], &n(&[if sound.is_some() { 3 } else { 2 }])]),
        &b(b"trak", &[
            &b(b"tkhd", &[&n(&[3, 0, 0, 1, 0, long, 0, 0, 0, 0]), &flat, &n(&[(w as u32) << 16, (h as u32) << 16])]),
            &b(b"mdia", &[
                &b(b"mdhd", &[&n(&[0, 0, 0, rate, long, 0x55c4_0000])]), &b(b"hdlr", &[&n(&[0, 0]), b"vide", &[0; 12], b"Film\0"]),
                &b(b"minf", &[&b(b"vmhd", &[&n(&[1, 0, 0])]), &b(b"dinf", &[&b(b"dref", &[&n(&[0, 1]), &b(b"url ", &[&n(&[1])])])]), &table(offset)]),
            ]),
        ]),
        &sound.map_or(vec![], |s| heard(s, long, &runs(&hear), &moved(&hear_at, offset))),
    ]);
    // what the film is stands before it, so that a browser can begin while it still loads
    let kind = b(b"ftyp", &[b"isom", &n(&[0x200]), b"isomiso2avc1mp41"]);
    let offset = (kind.len() + info(0).len() + 8) as u32;
    Ok([kind, info(offset), b(b"mdat", &[&all])].concat())
}

/// How large a film gets, and how many paths of light each point of a picture. It has the shape of the picture.
pub fn size(pic: &Pic) -> ((u32, u32), u32) {
    // measured: at full size more light than this can't be seen
    let (long, samples) = if pic.samples > 256 { (1920.0, 16) } else if pic.samples > 64 { (1280.0, 16) } else { (640.0, 8) };
    let (w, h) = pic.points();
    let k = (long / f64::from(w.max(h))).min(1.0);
    let even = |v: u32| ((f64::from(v) * k / 2.0).round() as u32 * 2).max(16);
    ((even(w), even(h)), samples)
}

/// What is needed to make a film.
pub struct Order {
    pub things: Vec<Thing>, pub pic: Pic,
    pub plan: Plan,
    pub size: (u32, u32), pub samples: u32,
    /// No more pictures than these: only for trying it out.
    pub most: usize,
    /// The letters that the program brings along, and their names.
    pub letters: (&'static [&'static [u8]], &'static [&'static str]),
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Far { pub done: usize, pub of: usize, /** Of everything, 0 to 1. */ pub share: f32, pub left: Option<Duration> }
#[derive(Default)]
struct State { /** Of all the work, in rendered pictures. */ share: f32, render: Option<Arc<Render>>, stop: bool, done: usize, file: Option<Result<Vec<u8>, Said>> }

/// A film that is being made on its own thread.
pub struct Turning { state: Arc<Mutex<State>>, of: usize, /** All the work, in rendered pictures. */ work: f32, begin: Instant }

fn lock(s: &Mutex<State>) -> MutexGuard<'_, State> { s.lock().unwrap_or_else(PoisonError::into_inner) }

/// A film has no see-through places: they become white paper.
pub fn on_paper(pic: &Pic) -> Pic { let mut p = pic.clone(); p.clear = false; if p.ground == Ground::None { p.ground = Ground::White; } p }

impl Turning {
    /// `news` is called when there is something new, on the thread of the film.
    pub fn start(order: Order, news: impl Fn() + Send + Clone + 'static) -> Self {
        let state = Arc::new(Mutex::new(State::default()));
        let (mine, of) = (state.clone(), order.plan.pictures().min(order.most.max(1)));
        let work = (0..of).map(|i| weight(order.plan.scene_at(i as f64 / f64::from(RATE)).0, &order.plan)).sum();
        std::thread::spawn(move || {
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| film(&order, &mine, &news))).unwrap_or_else(|_| Err(say!("the film broke off")));
            let mut s = lock(&mine);
            (s.render, s.file) = (None, Some(made));
            drop(s);
            news();
        });
        Self { state, of, work, begin: Instant::now() }
    }
    pub fn far(&self) -> Far {
        let s = lock(&self.state);
        // a picture with all its light still has its noise to lose
        let now = s.render.as_ref().map_or(0.0, |r| { let g = r.progress(); 0.9 * g.samples as f32 / g.of.max(1) as f32 });
        let share = ((s.share + now.min(1.0)) / self.work.max(1e-3)).min(1.0);
        // the first picture takes longer, as everything gets ready in it
        let left = (share > 0.0).then(|| self.begin.elapsed().mul_f64(f64::from((1.0 - share) / share)));
        Far { done: s.done, of: self.of, share, left }
    }
    pub fn cancel(&self) { let mut s = lock(&self.state); s.stop = true; if let Some(r) = &s.render { r.cancel(); } }
    /// The file, once.
    pub fn file(&self) -> Option<Result<Vec<u8>, Said>> { lock(&self.state).file.take() }
}
impl Drop for Turning { fn drop(&mut self) { self.cancel(); } }

/// How much work a picture of this scene is: a clip is there already.
fn weight(scene: usize, p: &Plan) -> f32 { if p.scenes().get(scene).is_some_and(|s| s.show.is_some()) { 0.02 } else { 1.0 } }

fn film(o: &Order, state: &Mutex<State>, news: &(impl Fn() + Send + Clone + 'static)) -> Result<Vec<u8>, Said> {
    let pic = on_paper(&o.pic);
    let (w, h) = (o.size.0 as usize, o.size.1 as usize);
    let mut film = Film::new(w, h)?;
    // first, so that a mistake in it does not come after an hour of work
    let pictures = o.plan.pictures().min(o.most.max(1));
    let sound = crate::sound::under(&pic, o.plan.scenes(), pictures as f64 / f64::from(RATE))?;
    let mut clips: HashMap<String, Source> = HashMap::new();
    for s in o.plan.scenes().iter().filter_map(|s| s.show.as_ref()) { if !clips.contains_key(&s.clip) { let c = pic.reel.clip(&s.clip).ok_or_else(|| say!("the clip {} is not in the project any more: add it again", s.clip))?; clips.insert(s.clip.clone(), Source::open(c, crate::clip::behind(&pic)).map_err(|e| say!("{}: {e}", s.clip))?); } }
    let mut pen = Pen::new(o.letters.0, o.letters.1);
    // from one picture to the next only a few things change: the rest stays ready
    let (mut set, bench, mut steady) = (Set::default(), Bench::default(), Steady::default());
    let look = Settings { width: o.size.0, height: o.size.1, samples: o.samples, noise: noise(o.samples), clean: if pic.clean { 1.0 } else { 0.0 }, film: true, look: studio::look(&pic), ..Settings::default() };
    // `steady` gives a picture back when the next one comes. Until then these moments of the film wait for it.
    let mut wait: Vec<Frame> = vec![];
    // the last picture before the last cut
    let mut old: Vec<u8> = vec![];
    // the scene that was there last, and its last picture if that is a clip
    let (mut was, mut shown): (usize, Option<Vec<u8>>) = (0, None);
    let mut lay = |px: &[u8], l: &[Frame], old: &[u8]| -> Result<(), Said> { for f in l { let mut px = px.to_vec(); over(&mut px, (w, h), f, old, &mut pen, &pic); film.add(&px)?; } Ok(()) };
    for i in 0..pictures {
        let f = o.plan.at(i as f64 / f64::from(RATE));
        // behind a cut nothing is where it was, and a clip has nothing in common with the part
        let cut = i > 0 && was != f.scene && (o.plan.scenes()[f.scene].cut != Cut::On || o.plan.scenes()[was].show.is_some() != f.show.is_some());
        was = f.scene;
        if cut {
            if let Some(px) = shown.take() { old = px; }
            if let Some(px) = std::mem::take(&mut steady).end() { lay(&px, &wait, &old)?; (old, wait) = (px, vec![]); }
        }
        if let Some(s) = &f.show {
            let px = clips.get_mut(&s.clip).ok_or(say!("a clip is missing"))?.picture(s, (w, h)).map_err(|e| say!("{}: {e}", s.clip))?;
            lay(&px, std::slice::from_ref(&f), &old)?;
            shown = Some(px);
            let mut s = lock(state);
            if s.stop { return Err("stopped".into()); }
            (s.done, s.share) = (s.done + 1, s.share + weight(f.scene, &o.plan));
            drop(s);
            news();
            continue;
        }
        // the same picture again if nothing has moved
        if !wait.last().is_some_and(|q| (q.stand, &q.places, q.sharp, q.turn) == (f.stand, &f.places, f.sharp, f.turn)) {
            (set.turn, set.floor) = (f.turn, f.floor);
            let scene = set.update(&posed(&o.things, &f), &tuned(&pic, &f), f.stand).map_err(|e| Said::name(e.to_string()))?;
            let ((tell, told), other) = (std::sync::mpsc::channel(), news.clone());
            let render = Arc::new(bench.render(scene, &look, move || { let _ = tell.send(()); other(); }).map_err(|e| Said::name(e.to_string()))?);
            { let mut s = lock(state); if s.stop { render.cancel(); return Err(Said::same("stopped")); } s.render = Some(render.clone()); }
            while !render.is_finished() { let _ = told.recv_timeout(Duration::from_millis(200)); }
            let picture = render.picture().ok_or_else(|| render.progress().error.map_or(say!("a picture is missing"), |e| e.to_string().into()))?;
            if let Some(px) = steady.add(&picture, &finished(&picture, &pic)).map_err(|e| Said::name(e.to_string()))? { lay(&px, &wait, &old)?; }
            wait.clear();
        }
        wait.push(f);
        let mut s = lock(state);
        if s.stop { return Err(Said::same("stopped")); }
        (s.render, s.done, s.share) = (None, s.done + 1, s.share + 1.0);
        drop(s);
        news();
    }
    if let Some(px) = steady.end() { lay(&px, &wait, &old)?; }
    film.with(sound.as_ref())
}
/// What lies over a rendered picture: the scene before, the words, and the colour of the ground.
pub fn over(px: &mut [u8], (w, h): (usize, usize), f: &Frame, old: &[u8], pen: &mut Pen, pic: &Pic) {
    let lay = |px: &mut [u8], k: f64, of: &dyn Fn(usize) -> u8| { let k = (k.clamp(0.0, 1.0) * 256.0) as u32; for (i, p) in px.iter_mut().enumerate() { *p = ((u32::from(*p) * (256 - k) + u32::from(of(i)) * k + 128) >> 8) as u8; } };
    if f.before > 0.0 && old.len() == px.len() { lay(px, f.before, &|i| old[i]); }
    // what is empty at the upper edge
    let far: Vec<u8> = (0..4).map(|c| { let l: Vec<u32> = (0..w).step_by((w / 64).max(1)).map(|x| u32::from(px[x * 4 + c])).collect(); (l.iter().sum::<u32>() / l.len().max(1) as u32) as u8 }).collect();
    pen.say(px, (w, h), &f.said, pic);
    if f.there < 1.0 { lay(px, 1.0 - f.there, &|i| far[i % 4]); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_can_be_played() {
        let (w, h, pictures) = (150usize, 90usize, 7);
        // a red field that moves over a soft grey
        let picture = |i: usize| -> Vec<u8> { (0..w * h).flat_map(|k| { let (x, y) = (k % w, k / w); if (20 + i * 4..60 + i * 4).contains(&x) && (20..60).contains(&y) { [200, 30, 40, 255] } else { let g = 90 + (x / 2) as u8; [g, g, g, 255] } }).collect() };
        let mut f = Film::new(w, h).unwrap();
        for i in 0..pictures { f.add(&picture(i)).unwrap(); }
        let file = f.file().unwrap();
        // the boxes fill the file, and what the film is comes before the pictures
        let (mut at, mut names) = (0, vec![]);
        while at < file.len() { let n = u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize; names.push(String::from_utf8_lossy(&file[at + 4..at + 8]).into_owned()); at += n; }
        assert_eq!((at, names), (file.len(), vec!["ftyp".to_string(), "moov".into(), "mdat".into()]));
        let find = |name: &[u8]| file.windows(4).position(|q| q == name).unwrap() + 4;
        let long = |i: usize| u32::from_be_bytes(file[i..i + 4].try_into().unwrap()) as usize;
        let (sizes, start) = (find(b"stsz"), long(find(b"stco") + 8));
        assert_eq!((long(sizes + 8), start), (pictures, find(b"mdat")));
        // taken out again as a player does it: the settings, then picture by picture
        let c = find(b"avcC");
        let s = usize::from(file[c + 6]) << 8 | usize::from(file[c + 7]);
        let q = usize::from(file[c + 9 + s]) << 8 | usize::from(file[c + 10 + s]);
        let mut stream = [&[0, 0, 0, 1], &file[c + 8..c + 8 + s], &[0, 0, 0, 1], &file[c + 11 + s..c + 11 + s + q]].concat();
        let mut at = start;
        for i in 0..pictures {
            let end = at + long(sizes + 12 + 4 * i);
            while at < end { let n = long(at); stream.extend([0, 0, 0, 1]); stream.extend(&file[at + 4..at + 4 + n]); at += 4 + n; }
            assert_eq!(at, end);
        }
        assert_eq!(at, file.len());
        let seen = rusty_h264_decoder::Decoder::new().decode_stream(&stream).unwrap();
        assert_eq!(seen.len(), pictures);
        for (i, f) in seen.iter().enumerate() {
            let want = to_yuv(&picture(i), w, h);
            assert_eq!((f.width, f.height), (w, h));
            for (a, b, name) in [(&f.y, &want.y, "bright"), (&f.u, &want.u, "blue"), (&f.v, &want.v, "red")] {
                let off = a.iter().zip(b).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / b.len() as f64;
                assert!(a.len() == b.len() && off < 1.5, "picture {i}, {name}: {off}");
            }
        }
    }

    #[test]
    fn a_film_can_be_heard() {
        let (w, h, pictures) = (32usize, 32usize, 60);
        // `FILM_MUSIC` and `FILM_TO` try it with real music and a real player
        let song = std::env::var_os("FILM_MUSIC").map(std::path::PathBuf::from);
        let at = song.clone().unwrap_or_else(|| { let p = std::env::temp_dir().join(format!("film-heard-{}.mp3", std::process::id())); std::fs::write(&p, crate::sound::tests::silent(30, false)).unwrap(); p });
        let s = crate::sound::read(&at).unwrap();
        if song.is_none() { std::fs::remove_file(&at).unwrap(); }
        let t = crate::sound::track(&s, 50.0, pictures as f64 / f64::from(RATE)).unwrap();
        let mut f = Film::new(w, h).unwrap();
        for i in 0..pictures { f.add(&[i as u8 * 4, 90, 30, 255].repeat(w * h)).unwrap(); }
        let file = f.with(Some(&t)).unwrap();
        if let Some(to) = std::env::var_os("FILM_TO") { std::fs::write(to, &file).unwrap(); }
        // both tracks say where their seconds lie, and there they are
        let all = |name: &[u8]| -> Vec<usize> { (0..file.len() - 4).filter(|i| file[*i..i + 4] == *name).map(|i| i + 4).collect() };
        let num = |i: usize| u32::from_be_bytes(file[i..i + 4].try_into().unwrap()) as usize;
        let at = all(b"stco");
        assert_eq!((at.len(), num(at[0] + 4)), (2, 3));
        for i in 0..3 { let p = num(at[0] + 8 + 4 * i); assert!(num(p) < 20_000 && matches!(file[p + 4] & 31, 1 | 5), "{i}"); }
        for i in 0..num(at[1] + 4) { let p = num(at[1] + 8 + 4 * i); assert_eq!((file[p], file[p + 1] & 0xe0), (0xff, 0xe0), "{i}"); }
        let last = num(at[1] + 4 + 4 * num(at[1] + 4));
        let sizes = all(b"stsz")[1] + 12;
        let of = seconds(t.units.iter().map(|_| t.per), t.rate).pop().unwrap();
        assert_eq!(last + (t.units.len() - of..t.units.len()).map(|i| num(sizes + 4 * i)).sum::<usize>(), file.len());
    }

    #[test]
    fn a_film_has_the_shape_of_the_picture() {
        use app_doc::pic::Size;
        let p = |size, upright, samples| super::size(&Pic { size, upright, samples, ..Pic::default() });
        assert_eq!(p(Size::Screen, false, 256), ((1280, 720), 16));
        assert_eq!(p(Size::Screen, true, 1024), ((1080, 1920), 16));
        assert_eq!(p(Size::Square, false, 64), ((640, 640), 8));
        let ((w, h), _) = p(Size::A4, false, 256);
        assert!(w == 1280 && h % 2 == 0 && (f64::from(w) / f64::from(h) - 3508.0 / 2480.0).abs() < 0.01);
    }
}

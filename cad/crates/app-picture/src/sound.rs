//! Music under a film: an MP3 of the person's own. It goes into the film as it is, so nothing is lost by packing it anew.
//! How loud it is stands in each of its frames as a number (ISO/IEC 11172-3, 2.4.1.7). That alone is changed, in steps of 1.5 dB.
use ecad_say::{Said, say};
use crate::photo::{from_text, to_text};
pub use app_clip::Pcm;
use app_doc::pic::{Pic, Sound};
use app_doc::reel::{Clip, Scene};
use std::path::Path;
use std::sync::Arc;

/// More than this is not kept, in seconds: a film that is longer hears it again from the beginning.
const KEPT: f64 = 300.0;
/// How long it takes to become silent at the end.
const FADE: f64 = 1.6;

/// Music as it lies in the file of a film.
pub struct Track { pub units: Vec<Vec<u8>>, /** Of samples in a second. */ pub rate: u32, /** Samples in one unit. */ pub per: u32, pub one: bool, /** How it is packed, as a film says it: 0x6b and 0x69 are MP3, 0x40 is AAC. */ pub kind: u8, /** What AAC needs to know before. */ pub config: Vec<u8>, /** Samples before the music begins. */ pub early: u32 }

#[derive(Clone, Copy, PartialEq)]
struct Head { len: usize, rate: u32, first: bool, one: bool, checked: bool }
impl Head {
    fn per(self) -> u32 { if self.first { 1152 } else { 576 } }
    /// Bytes of what stands before the sound itself.
    fn side(self) -> usize { match (self.first, self.one) { (true, false) => 32, (false, true) => 9, _ => 17 } }
    fn like(self, o: Head) -> bool { (self.rate, self.first, self.one) == (o.rate, o.first, o.one) }
}
fn head(b: &[u8]) -> Option<Head> {
    const FIRST: [u32; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const LATER: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let b = b.get(..4)?;
    if b[0] != 0xff || b[1] & 0xe0 != 0xe0 || (b[1] >> 1) & 3 != 1 { return None; }
    let part = match (b[1] >> 3) & 3 { 3 => 1, 2 => 2, 0 => 4, _ => return None };
    let first = part == 1;
    let kbit = *(if first { FIRST } else { LATER }).get(usize::from(b[2] >> 4)).filter(|k| **k > 0)?;
    let rate = *[44_100, 48_000, 32_000].get(usize::from((b[2] >> 2) & 3))? / part;
    let len = (if first { 144_000 } else { 72_000 } * kbit / rate) as usize + usize::from((b[2] >> 1) & 1);
    Some(Head { len, rate, first, one: b[3] >> 6 == 3, checked: b[1] & 1 == 0 })
}

/// The frames of an MP3, without what stands around them, and how many samples come before the music.
fn frames(d: &[u8]) -> Option<(Head, Vec<&[u8]>, u32)> {
    let mut at = 0;
    // names and cover pictures
    while d.get(at..at + 3) == Some(b"ID3") && let Some(h) = d.get(at..at + 10) { at += 10 + h[6..].iter().fold(0, |s, v| s << 7 | usize::from(v & 127)) + if h[5] & 16 != 0 { 10 } else { 0 }; }
    // three that fit to each other: one alone can be chance
    let fits = |i: usize| -> Option<Head> { let h = head(d.get(i..)?)?; let (mut k, mut n) = (i + h.len, 1); while n < 3 && k < d.len() { if !head(&d[k..]).is_some_and(|o| o.like(h)) { return None; } k += head(&d[k..])?.len; n += 1; } (n == 3).then_some(h) };
    let from = (at..d.len()).find(|i| fits(*i).is_some())?;
    let h = head(&d[from..])?;
    let (mut l, mut i) = (vec![], from);
    while i < d.len() {
        match head(&d[i..]).filter(|o| o.like(h)) { Some(o) => { if let Some(f) = d.get(i..i + o.len) { l.push(f); } i += o.len; } None => i += 1 }
    }
    // many encoders put a page about the file first; it says how much silence they added
    let mut early = 576 + 529;
    let info = 4 + if h.checked { 2 } else { 0 } + h.side();
    let first = l[0];
    if first.get(36..40) == Some(b"VBRI") { l.remove(0); } else if matches!(first.get(info..info + 4), Some(b"Xing" | b"Info")) {
        if let Some(p) = first.get(info + 141..info + 144) && first[info + 120] != 0 { early = (u32::from(p[0]) << 4 | u32::from(p[1]) >> 4) + 529; }
        l.remove(0);
    }
    (!l.is_empty()).then_some((h, l, early))
}

pub fn read(file: &Path) -> Result<Sound, Said> {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    made(&std::fs::read(file).map_err(|e| Said::name(e.to_string()))?, &name)
}
/// The sound in a file, or that of a film. An MP3 stays as it is, everything else becomes one.
pub fn made(data: &[u8], name: &str) -> Result<Sound, Said> {
    let other = matches!(data.get(..4), Some(b"RIFF" | b"fLaC" | b"OggS")) || matches!(data.get(4..8), Some(b"ftyp" | b"moov" | b"mdat" | b"wide" | b"free"));
    if !other && let Some(s) = of_mp3(data, name) { return Ok(s); }
    kept(Pcm::read(data)?, name)
}
/// Sound that was recorded or unpacked, for the project.
pub fn kept(mut p: Pcm, name: &str) -> Result<Sound, Said> {
    p.both.truncate((KEPT * f64::from(p.rate)) as usize);
    let long = p.secs();
    let mut s = of_mp3(&p.mp3(if p.both.iter().all(|s| s[0] == s[1]) { 128 } else { 192 })?, name).ok_or(say!("it cannot be packed"))?;
    s.ms = (long * 1000.0).round() as u32;
    Ok(s)
}
fn of_mp3(data: &[u8], name: &str) -> Option<Sound> {
    let (h, mut l, _) = frames(data)?;
    let one = f64::from(h.per()) / f64::from(h.rate);
    l.truncate((KEPT / one) as usize);
    // the page about the file stays with it, for the silence at the beginning
    let page = data.windows(4).take(200_000).position(|w| w == b"Xing" || w == b"Info").and_then(|i| { let s = i.checked_sub(4 + if h.checked { 2 } else { 0 } + h.side())?; let o = head(&data[s..]).filter(|o| o.like(h))?; data.get(s..s + o.len) });
    Some(Sound { name: name.into(), ms: (l.len() as f64 * one * 1000.0).round() as u32, px: to_text(&[page.unwrap_or_default(), &l.concat()].concat()) })
}

/// Changes how loud a frame is, for its first and its second half, in steps of 1.5 dB.
fn quieter(f: &mut [u8], h: Head, by: [u8; 2]) {
    let from = 4 + if h.checked { 2 } else { 0 };
    if f.len() < from + h.side() { return; }
    let ways = if h.one { 1 } else { 2 };
    let (begin, step, halves) = if h.first { (9 + if h.one { 5 } else { 3 } + 4 * ways, 59, 2) } else { (8 + ways, 63, 1) };
    for i in 0..halves * ways {
        // a number of 8 bits that begins anywhere
        let at = from * 8 + begin + i * step + 21;
        let (b, s) = (at / 8, at % 8);
        let two = u16::from_be_bytes([f[b], f[b + 1]]);
        let old = (two >> (8 - s)) as u8;
        let new = old.saturating_sub(by[i / ways]);
        let two = two & !(0xff << (8 - s)) | u16::from(new) << (8 - s);
        f[b..b + 2].copy_from_slice(&two.to_be_bytes());
    }
    if h.checked { let c = check(&[&f[2..4], &f[6..6 + h.side()]].concat()); f[4..6].copy_from_slice(&c.to_be_bytes()); }
}
/// The sum with which a player finds broken frames.
fn check(d: &[u8]) -> u16 { d.iter().fold(0xffff, |s, b| (0..8).rev().fold(s, |s, i| { let out = (s >> 15) as u8 ^ (b >> i & 1); s << 1 ^ if out == 1 { 0x8005 } else { 0 } })) }

/// Music for a film of `long` seconds, `loud` in percent. Too short a piece begins again; the end goes softly.
pub fn track(s: &Sound, loud: f64, long: f64) -> Result<Track, Said> {
    let bad = || say!("the music {} is damaged in the project: add it again", s.name);
    let d = from_text(&s.px).ok_or_else(bad)?;
    let (h, l, early) = frames(&d).ok_or_else(bad)?;
    let (rate, per) = (f64::from(h.rate), h.per());
    let n = ((long * rate + f64::from(early)) / f64::from(per)).ceil().max(1.0) as usize;
    let units = (0..n).map(|i| {
        let mut f = l[i % l.len()].to_vec();
        let by = [0, 1].map(|k| {
            let t = (i as f64 * f64::from(per) + f64::from(k * 576) - f64::from(early)) / rate;
            let much = loud / 100.0 * ((long - t) / FADE).clamp(0.0, 1.0);
            if much < 0.001 { 255 } else { (-4.0 * much.log2()).round().clamp(0.0, 255.0) as u8 }
        });
        if by != [0, 0] { let own = head(&f).unwrap_or(h); quieter(&mut f, own, by); }
        f
    }).collect();
    Ok(Track { units, rate: h.rate, per, one: h.one, kind: if h.first { 0x6b } else { 0x69 }, config: vec![], early })
}

/// Sound packed for a film, where there is more than music alone.
pub(crate) fn packed(p: &Pcm, bits: u32) -> Result<Track, Said> {
    let a = if p.rate == app_clip::RATE { app_clip::aac(p, bits) } else { app_clip::aac(&p.at_rate(app_clip::RATE), bits) }?;
    Ok(Track { units: a.units, rate: app_clip::RATE, per: 1024, one: false, kind: 0x40, config: a.config, early: a.early })
}
/// The sound of a film as its file holds it. Music alone goes in as it is, all else is laid over each other.
pub fn under(pic: &Pic, scenes: &[Scene], long: f64) -> Result<Option<Track>, Said> {
    let m = Mix::of(pic, scenes, long);
    if m.pieces.is_empty() { return m.music.map(|(s, loud)| track(&s, loud, long)).transpose(); }
    packed(&m.made(&mut Heard::default())?, 192_000).map(Some)
}

#[derive(Clone, Debug, PartialEq)]
enum From { Voice(Arc<Sound>), Clip(Arc<Clip>) }
/// Something that is heard from second `at` of the film on.
#[derive(Clone, Debug, PartialEq)]
struct Piece { what: From, at: f64, /** Begins at this second of its own, */ from: f64, /** and is heard for so long. */ long: f64, /** 1: as it is. */ loud: f32 }
/// Everything that is heard in a film: music, what is spoken, and the sound of clips.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mix { music: Option<(Arc<Sound>, f64)>, pieces: Vec<Piece>, long: f64 }
/// Sounds that were unpacked already, by their names.
#[derive(Default)]
pub struct Heard(Vec<(From, Arc<Pcm>)>);
impl Heard {
    fn get(&mut self, f: &From) -> Result<Arc<Pcm>, Said> {
        if let Some(k) = self.0.iter().find(|k| k.0 == *f) { return Ok(k.1.clone()); }
        let (name, px) = match f { From::Voice(s) => (&s.name, &s.px), From::Clip(c) => (&c.name, &c.px) };
        let d = from_text(px).ok_or_else(|| say!("the sound {name} is damaged in the project: add it again"))?;
        let p = Arc::new(Pcm::read(&d).map_err(|e| say!("{name}: {e}"))?.at_rate(app_clip::RATE));
        self.0.push((f.clone(), p.clone()));
        Ok(p)
    }
}
const R: f64 = app_clip::RATE as f64;
/// Samples in one step of a loudness that changes: a hundredth of a second.
const STEP: usize = 480;
/// How much is left of music while somebody speaks, and of a clip.
const BACK: [f32; 2] = [0.22, 0.4];

impl Mix {
    pub fn of(pic: &Pic, scenes: &[Scene], long: f64) -> Self {
        let mut m = Self { music: pic.music.clone().filter(|_| pic.loud > 0.0).map(|s| (s, pic.loud)), pieces: vec![], long };
        let mut at = 0.0;
        for s in scenes {
            // faster or slower it would sound like a cartoon
            if let Some(q) = &s.show && q.speed == 1.0 && q.loud > 0.0 && let Some(c) = pic.reel.clip(&q.clip).filter(|c| c.heard) { m.pieces.push(Piece { what: From::Clip(c.clone()), at, from: q.from.max(0.0), long: s.long(), loud: (q.loud / 100.0) as f32 }); }
            if let Some(v) = &s.voice && v.loud > 0.0 && let Some(c) = pic.reel.voice(&v.sound) { m.pieces.push(Piece { what: From::Voice(c.clone()), at: at + v.at.max(0.0), from: 0.0, long: f64::from(c.ms) / 1000.0 + 0.1, loud: (v.loud / 100.0) as f32 }); }
            at += s.long();
        }
        m.pieces.retain(|p| p.at < long);
        m
    }
    pub fn silent(&self) -> bool { self.music.is_none() && self.pieces.is_empty() }
    /// All of it, as it is heard.
    pub fn made(&self, heard: &mut Heard) -> Result<Pcm, Said> {
        let n = (self.long * R).round() as usize;
        let mut lay = [vec![[0f32; 2]; n], vec![[0f32; 2]; n], vec![[0f32; 2]; n]];
        for p in &self.pieces {
            let s = heard.get(&p.what)?;
            let (k, to) = match p.what { From::Voice(_) => (even(&s) * p.loud, 0), From::Clip(_) => (p.loud, 1) };
            let (at, from) = ((p.at * R).round() as usize, (p.from * R).round() as usize);
            let many = ((p.long * R) as usize).min(s.both.len().saturating_sub(from)).min(n.saturating_sub(at));
            // a cut in the middle of a sound would click
            let edge = |i: usize| ((i.min(many - 1 - i) + 1) as f32 / 480.0).min(1.0);
            for i in 0..many { for c in 0..2 { lay[to][at + i][c] += s.both[from + i][c] * k * edge(i); } }
        }
        let [voice, clip, mut music] = lay;
        if let Some((s, loud)) = &self.music {
            let s = heard.get(&From::Voice(s.clone()))?;
            let k = (loud / 100.0) as f32;
            if !s.both.is_empty() { for (i, m) in music.iter_mut().enumerate() { let end = ((n - i) as f64 / (FADE * R)).min(1.0) as f32; *m = s.both[i % s.both.len()].map(|v| v * k * end); } }
        }
        // the music steps back while somebody speaks, a little before the first word, and does not jump up in each pause
        let steps = n / STEP + 2;
        let speaks = |l: &[[f32; 2]]| -> Vec<bool> { let on: Vec<bool> = (0..steps).map(|i| l.get(i * STEP..).map_or(0.0, |q| { let q = &q[..q.len().min(STEP)]; q.iter().map(|s| s[0] * s[0] + s[1] * s[1]).sum::<f32>() / (2 * q.len().max(1)) as f32 }) > 1e-4).collect(); (0..steps).map(|i| on[i.saturating_sub(70)..(i + 30).min(steps)].contains(&true)).collect() };
        let turn = |on: &[bool], back: f32| -> Vec<f32> { let v: Vec<f32> = on.iter().map(|o| if *o { back } else { 1.0 }).collect(); round(&round(&v, 12), 12) };
        let (says, sounds) = (speaks(&voice), speaks(&clip));
        let (below, aside) = (turn(&says.iter().zip(&sounds).map(|(a, b)| *a || *b).collect::<Vec<_>>(), BACK[0]), turn(&says, BACK[1]));
        let at = |l: &[f32], i: usize| { let f = i as f32 / STEP as f32; let k = f as usize; l[k] + (l[k + 1] - l[k]) * f.fract() };
        let mut both: Vec<[f32; 2]> = (0..n).map(|i| { let (b, a) = (at(&below, i), at(&aside, i)); [0, 1].map(|c| voice[i][c] + clip[i][c] * a + music[i][c] * b) }).collect();
        tame(&mut both);
        Ok(Pcm { rate: app_clip::RATE, both })
    }
}
/// The middle of so many before and after each.
fn round(v: &[f32], by: usize) -> Vec<f32> { (0..v.len()).map(|i| { let l = &v[i.saturating_sub(by)..(i + by + 1).min(v.len())]; l.iter().sum::<f32>() / l.len() as f32 }).collect() }
/// What makes a voice as loud as voices in films are, wherever it was recorded. Pauses do not count.
fn even(p: &Pcm) -> f32 {
    let l: Vec<f32> = p.both.chunks(p.rate as usize / 20 + 1).map(|q| q.iter().map(|s| (s[0] * s[0] + s[1] * s[1]) / 2.0).sum::<f32>() / q.len() as f32).collect();
    let mean = |over: f32| { let q: Vec<f32> = l.iter().copied().filter(|v| *v > over).collect(); q.iter().sum::<f32>() / q.len().max(1) as f32 };
    let of = mean(mean(1e-7) * 0.1);
    if of <= 0.0 { 1.0 } else { (0.126 / of.sqrt()).clamp(0.1, 16.0) }
}
/// Holds back what is louder than a file can say, softly, before it comes.
fn tame(l: &mut [[f32; 2]]) {
    const TOP: f32 = 0.89;
    const PART: usize = 48;
    let need: Vec<f32> = l.chunks(PART).map(|q| (TOP / q.iter().flatten().fold(0f32, |m, v| m.max(v.abs())).max(TOP)).min(1.0)).collect();
    if need.iter().all(|v| *v == 1.0) { return; }
    let least: Vec<f32> = (0..need.len()).map(|i| need[i.saturating_sub(7)..(i + 8).min(need.len())].iter().copied().fold(1.0, f32::min)).collect();
    let k = round(&least, 6);
    for (i, s) in l.iter_mut().enumerate() {
        let f = (i as f32 + 0.5) / PART as f32 - 0.5;
        let a = f.max(0.0) as usize;
        let g = k[a] + (k[(a + 1).min(k.len() - 1)] - k[a]) * (f - a as f32).clamp(0.0, 1.0);
        for v in s { *v = (*v * g).clamp(-TOP, TOP); }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A silent MP3 of `n` frames whose loudness numbers are all 180.
    pub(crate) fn silent(n: usize, checked: bool) -> Vec<u8> {
        let mut f = vec![0u8; 417];
        f[..4].copy_from_slice(&[0xff, if checked { 0xfa } else { 0xfb }, 0x90, 0x04]);
        let h = head(&f).unwrap();
        for i in 0..4 { for (k, v) in (0..8).map(|k| (k, 180u8 >> (7 - k) & 1)) { let at = (if checked { 6 } else { 4 }) * 8 + 20 + i * 59 + 21 + k; f[at / 8] |= v << (7 - at % 8); } }
        if checked { quieter(&mut f, h, [0, 0]); }
        f.repeat(n)
    }
    fn gains(f: &[u8]) -> [u8; 4] { let from = if f[1] & 1 == 0 { 6 } else { 4 }; [0, 1, 2, 3].map(|i| (0..8).fold(0, |s, k| { let at = from * 8 + 20 + i * 59 + 21 + k; s << 1 | f[at / 8] >> (7 - at % 8) & 1 })) }

    #[test]
    fn an_mp3_is_found_behind_its_names() {
        let tag = [b"ID3\x04\0\0\0\0\0\x05".as_slice(), &[0xff, 0xfb, 0x90, 0x04, 0]].concat();
        let s = made(&[&tag[..], &silent(50, false), b"TAG and more"].concat(), "a.mp3").unwrap();
        assert_eq!((s.name.as_str(), s.ms), ("a.mp3", 1306));
        for no in [&b"RIFF1234WAVEfmt "[..], &[], &[0xff; 5000], &[0; 5000]] { assert!(made(no, "x").is_err()); }
        assert!(track(&Sound { px: "abcd".into(), ..s }, 80.0, 1.0).is_err());
    }

    #[test]
    fn it_gets_quieter_and_begins_again() {
        for checked in [false, true] {
            let s = made(&silent(40, checked), "a.mp3").unwrap();
            let t = track(&s, 50.0, 5.0).unwrap();
            assert_eq!(t.units.len(), (5.0f64 * 44_100.0 / 1152.0 + 1105.0 / 1152.0).ceil() as usize);
            // half as loud is 6 dB: four steps
            assert_eq!(gains(&t.units[60]), [176; 4]);
            let end = gains(t.units.last().unwrap());
            assert!(end[0] < 150 && end[2] <= end[0], "{end:?}");
            assert_eq!(gains(&track(&s, 100.0, 5.0).unwrap().units[60]), [180; 4]);
            if checked { let f = &t.units[60]; assert_eq!(f[4..6], check(&[&f[2..4], &f[6..38]].concat()).to_be_bytes()); }
        }
        // the sum as the standard has it: this polynomial over "123456789"
        assert_eq!(check(b"123456789"), 0xaee7);
    }
    // ---- everything together ----
    use app_doc::reel::{Reel, Show, Voice};
    fn sound(name: &str, p: &Pcm) -> Sound { made(&p.mp3(192).unwrap(), name).unwrap() }
    fn tone(hz: f64, loud: f64, parts: &[(f64, f64)], long: f64) -> Pcm { Pcm { rate: 48_000, both: (0..(long * 48_000.0) as usize).map(|i| { let t = i as f64 / 48_000.0; if parts.iter().any(|p| t >= p.0 && t < p.1) { [(loud * (std::f64::consts::TAU * hz * t).sin()) as f32; 2] } else { [0.0; 2] } }).collect() } }
    /// How much of a tone is there between two seconds.
    fn much(p: &Pcm, hz: f64, from: f64, to: f64) -> f64 {
        let r = f64::from(p.rate);
        let l = &p.both[(from * r) as usize..((to * r) as usize).min(p.both.len())];
        let (s, c) = l.iter().enumerate().fold((0.0, 0.0), |(s, c), (i, v)| { let a = std::f64::consts::TAU * hz * i as f64 / r; (s + f64::from(v[0]) * a.sin(), c + f64::from(v[0]) * a.cos()) });
        2.0 * s.hypot(c) / l.len() as f64
    }
    fn story() -> (Pic, Vec<Scene>) {
        let mut reel = Reel::default();
        // somebody speaks very quietly for a second
        let voice = reel.take_voice(sound("me.mp3", &tone(700.0, 0.02, &[(0.0, 1.0)], 1.2)));
        let clip = reel.take_clip(crate::clip::made(crate::clip::tests::film(64, 64, 72, Some(1.0)), "c.mp4", &|_| true).unwrap());
        let scenes = vec![Scene { long: 4.0, voice: Some(Voice { sound: voice, at: 2.0, loud: 100.0 }), ..Scene::default() }, Scene { long: 2.0, show: Some(Show { clip, from: 0.5, ..Show::default() }), ..Scene::default() }, Scene { long: 3.0, ..Scene::default() }];
        (Pic { film: 6, music: Some(Arc::new(sound("song.mp3", &tone(300.0, 0.4, &[(0.0, 2.0)], 2.0)))), loud: 100.0, reel, ..Pic::default() }, scenes)
    }
    #[test]
    fn music_steps_back_for_a_voice() {
        let (pic, scenes) = story();
        let p = Mix::of(&pic, &scenes, 9.0).made(&mut Heard::default()).unwrap();
        assert_eq!(p.both.len(), 9 * 48_000);
        let music = |a, b| much(&p, 300.0, a, b);
        assert!((music(0.5, 1.5) - 0.4).abs() < 0.02, "{}", music(0.5, 1.5));
        assert!((music(2.2, 2.9) - 0.4 * f64::from(BACK[0])).abs() < 0.02, "{}", music(2.2, 2.9));
        // the quiet voice is as loud as a voice should be, and there when it should be
        assert!((much(&p, 700.0, 2.1, 2.9) - 0.178).abs() < 0.02 && much(&p, 700.0, 0.0, 1.9) < 0.003, "{}", much(&p, 700.0, 2.1, 2.9));
        // the clip's own tone begins 0.5 s after its scene, as its first half second is cut off
        assert!(much(&p, 1000.0, 4.0, 4.45) < 0.003 && (much(&p, 1000.0, 4.55, 5.9) - 0.3).abs() < 0.03 && much(&p, 1000.0, 6.05, 7.0) < 0.003);
        // and then the music is back, until it fades out
        assert!((music(7.0, 7.3) - 0.4).abs() < 0.03 && music(8.8, 9.0) < 0.05, "{} {}", music(7.0, 7.3), music(8.8, 9.0));
    }
    #[test]
    fn nothing_is_louder_than_a_file_can_say() {
        let mut l: Vec<[f32; 2]> = (0..48_000).map(|i| { let v = (i as f32 * 0.05).sin() * if i > 20_000 && i < 21_000 { 3.0 } else { 0.5 }; [v, -v] }).collect();
        let old = l.clone();
        tame(&mut l);
        assert!(l.iter().flatten().all(|v| v.abs() <= 0.89) && l[..18_000] == old[..18_000] && l[24_000..] == old[24_000..]);
        assert!(l[20_100..20_900].iter().map(|s| s[0].abs()).fold(0.0, f32::max) > 0.75);
    }
    #[test]
    fn music_alone_stays_as_it_is() {
        let (mut pic, scenes) = story();
        assert_eq!(under(&pic, &scenes, 9.0).unwrap().unwrap().kind, 0x40);
        assert_eq!(under(&pic, &scenes[2..], 3.0).unwrap().unwrap().kind, 0x6b);
        pic.music = None;
        assert!(under(&pic, &scenes[2..], 3.0).unwrap().is_none());
        // faster, a clip is silent
        let mut fast = scenes[1].clone();
        fast.show.as_mut().unwrap().speed = 2.0;
        assert!(Mix::of(&pic, &[fast], 2.0).silent());
    }
    #[test]
    fn a_wav_and_a_film_are_sounds_too() {
        let mut d = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\0\0\0\x02\0\x10\0data\0\x77\x01\0".to_vec();
        for i in 0..48_000 { d.extend((((f64::from(i) * 0.1).sin() * 9000.0) as i16).to_le_bytes()); }
        for (d, ms) in [(d, 1000), (crate::clip::tests::film(64, 64, 48, Some(0.0)), 2000)] {
            let s = made(&d, "x").unwrap();
            assert_eq!(s.ms, ms);
            let p = Pcm::read(&from_text(&s.px).unwrap()).unwrap();
            assert!((p.secs() - f64::from(ms) / 1000.0).abs() < 0.03 && much(&p, if ms == 1000 { 4800.0 / std::f64::consts::TAU } else { 1000.0 }, 0.1, 0.9) > 0.2);
        }
        assert!(made(&crate::clip::tests::film(64, 64, 4, None), "x").is_err());
    }
}

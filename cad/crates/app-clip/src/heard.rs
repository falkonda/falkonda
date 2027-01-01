//! Sound of others as samples, and samples packed again: voices, music, and what a camera heard.
use crate::mov::{self, Codec, Movie, Track};
use rayon::prelude::*;
use std::f64::consts::PI;

/// In a second, in every film that we mix.
pub const RATE: u32 = 48_000;
/// Nothing longer is unpacked, in seconds.
const LONGEST: f64 = 3600.0;

/// Sound as samples for the left and the right ear, -1 to 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pcm { pub rate: u32, pub both: Vec<[f32; 2]> }

impl Pcm {
    pub fn secs(&self) -> f64 { self.both.len() as f64 / f64::from(self.rate.max(1)) }
    /// Adds samples of so many ways, one after the other. More than two are mixed down.
    fn push(&mut self, l: &[f32], ways: usize) {
        let ok = |v: f32| if v.is_finite() { v.clamp(-4.0, 4.0) } else { 0.0 };
        self.both.extend(l.chunks_exact(ways.max(1)).map(|c| match c {
            [m] => [ok(*m); 2], [l, r] => [ok(*l), ok(*r)],
            // front left, front right, middle, low, behind left, behind right
            [l, r, m, _, bl, br] => [ok(0.5 * l + 0.35 * m + 0.35 * bl), ok(0.5 * r + 0.35 * m + 0.35 * br)],
            c => { let m = ok(c.iter().sum::<f32>() / c.len() as f32); [m; 2] }
        }));
    }

    /// The sound in a file: MP3, WAV, M4A or AAC, or what is heard in a film.
    pub fn read(d: &[u8]) -> Result<Self, String> {
        let p = if d.starts_with(b"RIFF") || d.starts_with(b"RF64") { wav(d)? } else if mov::is(d) { of_track(d, &Movie::sound(d)?)? } else if rusty_aac::is_adts(d) { adts(d)? } else {
            for (sign, name) in [(&b"fLaC"[..], "FLAC"), (b"OggS", "Ogg"), (&[0x1a, 0x45, 0xdf, 0xa3], "WebM"), (b"FORM", "AIFF"), (&[0x30, 0x26, 0xb2, 0x75], "WMA"), (b"#!AMR", "AMR")] { if d.starts_with(sign) { return Err(format!("{name} cannot be read here. Save it as an MP3 or a WAV")); } }
            mp3(d)?
        };
        if p.rate < 4000 || p.rate > 400_000 || p.both.is_empty() { return Err("there is no sound in it".into()); }
        Ok(p)
    }
    /// What is heard in a film. Nothing: it is silent.
    pub fn of_film(d: &[u8], m: &Movie) -> Option<Result<Self, String>> { m.heard.as_ref().map(|t| of_track(d, t)) }

    /// The same with another number of samples in a second.
    pub fn at_rate(&self, rate: u32) -> Self {
        if self.rate == rate || self.both.is_empty() { return Self { rate, both: self.both.clone() }; }
        let k = f64::from(self.rate) / f64::from(rate);
        // to fewer samples: what is too high for them has to go first
        let cut = (1.0 / k).min(1.0) * 0.96;
        let half = (24.0 / cut).ceil() as isize;
        // the curve for each place between two samples, as many as differ
        fn both(a: u32, b: u32) -> u32 { if b == 0 { a } else { both(b, a % b) } }
        let g = both(self.rate, rate);
        let (up, down) = (u64::from(rate / g), u64::from(self.rate / g));
        let curve = |x: f64| { let y = x / half as f64; if y.abs() >= 1.0 { return 0.0; } let s = if x == 0.0 { 1.0 } else { (PI * x * cut).sin() / (PI * x * cut) }; s * cut * (0.42 + 0.5 * (PI * y).cos() + 0.08 * (2.0 * PI * y).cos()) };
        let row = |p: u64| -> Vec<f32> { let f = p as f64 / up as f64; let l: Vec<f64> = (1 - half..=half).map(|i| curve(i as f64 - f)).collect(); let s: f64 = l.iter().sum(); l.iter().map(|v| (v / s) as f32).collect() };
        let rows: Vec<Vec<f32>> = if up <= 2000 { (0..up).into_par_iter().map(row).collect() } else { vec![] };
        let n = (self.both.len() as u64 * up).div_ceil(down) as usize;
        let out = (0..n).into_par_iter().map(|i| {
            let at = i as u64 * down;
            let (q, p) = ((at / up) as isize, at % up);
            let own;
            let r = if let Some(r) = rows.get(p as usize) { r } else { own = row(p); &own };
            let mut s = [0f32; 2];
            for (j, k) in r.iter().enumerate() { if let Some(v) = usize::try_from(q + 1 - half + j as isize).ok().and_then(|i| self.both.get(i)) { s[0] += k * v[0]; s[1] += k * v[1]; } }
            s
        }).collect();
        Self { rate, both: out }
    }

    /// As an MP3, for the project. It says how much silence it added, so that it begins where it began.
    pub fn mp3(&self, kbit: u32) -> Result<Vec<u8>, String> {
        let p = if [32_000, 44_100, 48_000].contains(&self.rate) { self.clone() } else { self.at_rate(RATE) };
        let one = p.both.iter().all(|s| s[0] == s[1]);
        let flat: Vec<f32> = if one { p.both.iter().map(|s| s[0].clamp(-1.0, 1.0)).collect() } else { p.both.iter().flat_map(|s| s.map(|v| v.clamp(-1.0, 1.0))).collect() };
        let mut e = rusty_mp3::Mp3Encoder::new(rusty_mp3::Mp3EncoderConfig { bitrate_kbps: kbit, vbr_quality: None });
        e.push_pcm_f32(&flat, if one { 1 } else { 2 }, p.rate).map_err(|e| format!("it cannot be packed: {e:?}"))?;
        e.finish();
        let mut out = vec![];
        while let Ok(p) = e.next_packet() { out.extend(p); }
        if out.is_empty() { Err("it cannot be packed".into()) } else { Ok(out) }
    }
}

/// Sound as it lies in the file of a film, one unit after the other, 1024 samples in each.
pub struct Aac { pub units: Vec<Vec<u8>>, pub config: Vec<u8>, /** Samples before it begins. */ pub early: u32 }
/// Packs sound for a film.
pub fn aac(p: &Pcm, bits: u32) -> Result<Aac, String> {
    let mut e = rusty_aac::AacEncoder::new(rusty_aac::AacEncoderConfig { bitrate_bps: bits, ..Default::default() });
    let flat: Vec<f32> = p.both.iter().flatten().copied().collect();
    e.push_pcm(&flat, 2, p.rate).map_err(|e| format!("the sound cannot be packed: {e:?}"))?;
    e.finish();
    let mut units = vec![];
    while let Ok(u) = e.next_packet() { units.push(u.data); }
    if units.is_empty() { return Err("the sound cannot be packed".into()); }
    Ok(Aac { units, config: rusty_aac::encode::audio_specific_config_bytes(p.rate, 2), early: e.priming_samples() })
}

fn mp3(d: &[u8]) -> Result<Pcm, String> {
    let mut k = rusty_mp3::Mp3Decoder::new().with_keep_timing(true);
    k.push(d);
    k.flush();
    let (mut p, mut one) = (Pcm::default(), 0);
    while let Ok(f) = k.next_frame() {
        if p.rate == 0 { (p.rate, one) = (f.sample_rate, f.samples.len() / usize::from(f.channels.max(1))); }
        if f.sample_rate == p.rate { p.push(&f.samples, usize::from(f.channels)); }
        if p.secs() > LONGEST { break; }
    }
    if k.health().real_frames < 3 { return Err("it is no sound that can be read here. Take an MP3, a WAV or an M4A".into()); }
    // the page that many encoders put first says how much silence they added
    let page = d.windows(4).take(300_000).position(|w| w == b"Info" || w == b"Xing");
    // (the page itself comes out as a moment of silence)
    let own = if page.is_some() { one } else { 0 };
    let (early, late) = page.and_then(|i| d.get(i + 141..i + 144).filter(|_| d[i + 120] != 0)).map_or((0, 0), |b| ((usize::from(b[0]) << 4 | usize::from(b[1]) >> 4) + 529, ((usize::from(b[1]) & 15) << 8 | usize::from(b[2])).saturating_sub(529)));
    p.both.truncate(p.both.len().saturating_sub(late));
    p.both.drain(..(own + early).min(p.both.len()));
    Ok(p)
}
fn adts(d: &[u8]) -> Result<Pcm, String> {
    let mut k = rusty_aac::AacDecoder::new();
    let (mut p, mut at) = (Pcm::default(), 0);
    while let Some(q) = d.get(at..).filter(|q| q.len() > 7) {
        let Ok(h) = rusty_aac::parse_adts(q) else { break };
        let Some(u) = q.get(..h.frame_length).filter(|_| h.frame_length > 0) else { break };
        if let Ok(f) = k.decode(u, None) { p.rate = f.sample_rate; p.push(&f.samples, usize::from(f.channels)); }
        at += h.frame_length;
        if p.secs() > LONGEST { break; }
    }
    if p.both.is_empty() { Err("the sound is damaged".into()) } else { Ok(p) }
}
fn raw(d: &[u8], bits: u8, float: bool, large: bool) -> Vec<f32> {
    let n = usize::from(bits / 8).max(1);
    d.chunks_exact(n).map(|c| {
        let mut b = [0u8; 8];
        for (i, v) in c.iter().enumerate().take(8) { b[if large { 8 - 1 - i } else { 8 - n.min(8) + i }] = *v; }
        // now the number stands at the upper end, the largest byte last
        let v = u64::from_le_bytes(b);
        match (float, n) { (true, 4) => f32::from_bits((v >> 32) as u32), (true, 8) => f64::from_bits(v) as f32, (_, 1) if !large => ((v >> 56) as f32 - 128.0) / 128.0, _ => (v as i64 as f64 / 9.223_372_036_854_775_8e18) as f32 }
    }).collect()
}
fn wav(d: &[u8]) -> Result<Pcm, String> {
    let bad = || "the WAV is damaged".to_string();
    let four = |i: usize| d.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let two = |i: usize| d.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let (mut at, mut kind) = (12, None);
    while let (Some(name), Some(n)) = (d.get(at..at + 4), four(at + 4)) {
        let r = at + 8;
        if name == b"fmt " {
            let mut tag = two(r).ok_or_else(bad)?;
            if tag == 0xfffe { tag = two(r + 24).ok_or_else(bad)?; }
            kind = Some((tag, two(r + 2).ok_or_else(bad)?, four(r + 4).ok_or_else(bad)?, two(r + 14).ok_or_else(bad)?));
        } else if name == b"data" {
            let (tag, ways, rate, bits) = kind.ok_or_else(bad)?;
            if !matches!((tag, bits), (1, 8 | 16 | 24 | 32) | (3, 32 | 64)) || ways == 0 { return Err("this kind of WAV cannot be read here. Save it with 16 or 24 bits".into()); }
            let most = (LONGEST * f64::from(rate)) as usize * usize::from(ways) * usize::from(bits / 8);
            // a recorder that was cut off leaves the length out
            let d = d.get(r..).unwrap_or_default();
            let d = &d[..d.len().min(if n == 0 || n == u32::MAX { usize::MAX } else { n as usize }).min(most)];
            let mut p = Pcm { rate, both: vec![] };
            p.push(&raw(d, bits as u8, tag == 3, false), usize::from(ways));
            return Ok(p);
        }
        at = r.saturating_add(n as usize).saturating_add(n as usize & 1);
    }
    Err(bad())
}
fn of_track(d: &[u8], t: &Track) -> Result<Pcm, String> {
    let of = |p: &mov::Piece| d.get(p.at..p.at.saturating_add(p.len)).unwrap_or_default();
    let mut p = Pcm { rate: t.rate, both: vec![] };
    let from = t.pieces.first().map_or(0.0, |p| p.time);
    match t.codec {
        Codec::Raw(bits, float, large) => for q in &t.pieces { p.push(&raw(of(q), bits, float, large), usize::from(t.ways)); if p.secs() > LONGEST { break; } },
        Codec::Aac => {
            let mut k = rusty_aac::AacDecoder::with_config_bytes(&t.config).map_err(|e| format!("its sound cannot be read: {e:?}"))?;
            let mut long = 1024;
            for q in &t.pieces {
                match k.decode(of(q), None) { Ok(f) => { p.rate = f.sample_rate; long = f.frames(); p.push(&f.samples, usize::from(f.channels)); } Err(_) => p.both.resize(p.both.len() + long, [0.0; 2]) }
                if p.secs() > LONGEST { break; }
            }
        }
        Codec::Mp3 => {
            let mut k = rusty_mp3::Mp3Decoder::new().with_keep_timing(true);
            for q in &t.pieces { k.push(of(q)); }
            k.flush();
            while let Ok(f) = k.next_frame() { p.rate = f.sample_rate; p.push(&f.samples, usize::from(f.channels)); if p.secs() > LONGEST { break; } }
        }
        _ => return Err("its sound cannot be read".into()),
    }
    if p.rate == 0 { return Err("the sound is damaged".into()); }
    // it begins with the film: what lies before is left out, and what is missing is silent
    let n = (from.abs() * f64::from(p.rate)).round() as usize;
    if from < 0.0 { p.both.drain(..n.min(p.both.len())); } else if from > 0.0 && from < LONGEST { p.both.splice(0..0, std::iter::repeat_n([0.0; 2], n)); }
    p.both.truncate((t.end.max(0.0) * f64::from(p.rate)).round() as usize);
    Ok(p)
}

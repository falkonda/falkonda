//! The pictures of a film, one by one, at any time of it.
use ecad_say::{Said, say};
use crate::mov::{Codec, Colour, Movie, Track};
use rayon::prelude::*;
use std::collections::VecDeque;
use std::sync::Arc;

/// A picture: red, green, blue and alpha of each point, from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels { pub w: usize, pub h: usize, pub px: Vec<u8> }

/// Brightness and two colours of a picture, as films keep them.
struct Planes { w: usize, h: usize, cw: usize, ch: usize, bits: u8, y: Plane, u: Plane, v: Plane }
enum Plane { Eight(Vec<u8>), More(Vec<u16>) }
impl Plane { fn len(&self) -> usize { match self { Plane::Eight(v) => v.len(), Plane::More(v) => v.len() } } }

enum Unpacks { H264(Box<rusty_h264_decoder::Decoder>, usize), H265(Box<Later>, usize) }
/// With how many layers in time it was packed: only with one is it plain which pictures no other needs.
struct Later { decoder: rust_h265::Decoder, layers: u8 }
impl Unpacks {
    fn new(t: &Track) -> Result<Self, Said> {
        let bad = || say!("the film is damaged: it does not say how it is packed");
        match t.codec {
            Codec::H264 => {
                let c = &t.config;
                let mut d = rusty_h264_decoder::Decoder::new();
                // the settings stand in front of the film once
                let (mut at, mut all) = (5, vec![]);
                for k in 0..2 { let n = usize::from(*c.get(at).ok_or_else(bad)?) & if k == 0 { 31 } else { 255 }; at += 1; for _ in 0..n { let l = usize::from(u16::from_be_bytes([*c.get(at).ok_or_else(bad)?, *c.get(at + 1).ok_or_else(bad)?])); all.extend([0, 0, 0, 1]); all.extend(c.get(at + 2..at + 2 + l).ok_or_else(bad)?); at += 2 + l; } }
                d.decode(&all).map_err(|e| say!("its pictures cannot be read: {e:?}"))?;
                Ok(Unpacks::H264(Box::new(d), usize::from(c.get(4).ok_or_else(bad)? & 3) + 1))
            }
            Codec::H265 => {
                let c = &t.config;
                let mut d = rust_h265::Decoder::new().with_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(8)));
                let mut at = 23;
                for _ in 0..*c.get(22).ok_or_else(bad)? { let n = usize::from(u16::from_be_bytes([*c.get(at + 1).ok_or_else(bad)?, *c.get(at + 2).ok_or_else(bad)?])); at += 3; for _ in 0..n { let l = usize::from(u16::from_be_bytes([*c.get(at).ok_or_else(bad)?, *c.get(at + 1).ok_or_else(bad)?])); let one = [&[0, 0, 0, 1], c.get(at + 2..at + 2 + l).ok_or_else(bad)?].concat(); for u in rust_h265::parse_annex_b(&one) { d.decode_nal(&u).map_err(|e| say!("its pictures cannot be read: {e:?}"))?; } at += 2 + l; } }
                Ok(Unpacks::H265(Box::new(Later { decoder: d, layers: c.get(21).ok_or_else(bad)? >> 3 & 7 }), usize::from(c.get(21).ok_or_else(bad)? & 3) + 1))
            }
            _ => Err(bad()),
        }
    }
    /// Takes one packed picture. What is ready comes out in the order in which they went in.
    fn take(&mut self, d: &[u8]) -> Result<Vec<Planes>, Said> {
        match self {
            Unpacks::H264(k, n) => {
                let mut all = Vec::with_capacity(d.len() + 16);
                let mut at = 0;
                while at + *n <= d.len() { let l = d[at..at + *n].iter().fold(0usize, |s, b| s << 8 | usize::from(*b)); at += *n; let Some(u) = d.get(at..at.saturating_add(l)) else { break }; all.extend([0, 0, 0, 1]); all.extend(u); at += l; }
                let mut out = vec![];
                if let Some(f) = k.decode(&all).map_err(|e| format!("{e:?}"))? { out.push(of_h264(f)); }
                Ok(out)
            }
            Unpacks::H265(k, n) => {
                let mut out = vec![];
                for u in rust_h265::parse_hvcc(d, *n as u8) { if let Some(f) = k.decoder.decode_nal(&u).map_err(|e| format!("{e:?}"))? { out.push(of_h265(f)); } while let Some(f) = k.decoder.next_output() { out.push(of_h265(f)); } }
                Ok(out)
            }
        }
    }
    /// Nothing is built on this picture.
    fn spare(&self, d: &[u8]) -> bool {
        let (Unpacks::H264(_, n) | Unpacks::H265(_, n)) = self;
        let (mut at, mut any) = (0, false);
        while let Some(l) = d.get(at..at + *n).map(|b| b.iter().fold(0usize, |s, b| s << 8 | usize::from(*b))) {
            at += *n;
            let Some(b) = d.get(at) else { break };
            match self { Unpacks::H264(..) => if matches!(b & 31, 1..=5) { any = true; if b & 0x60 != 0 { return false; } }, Unpacks::H265(k, _) => if b >> 1 & 63 < 32 { any = true; if k.layers > 1 || !matches!(b >> 1 & 63, 0 | 2 | 4 | 6 | 8 | 10 | 12 | 14) { return false; } } }
            at = at.saturating_add(l);
        }
        any
    }
    fn rest(&mut self) -> Vec<Planes> {
        let mut out = vec![];
        match self { Unpacks::H264(k, _) => while let Some(f) = k.flush() { out.push(of_h264(f)); }, Unpacks::H265(k, _) => while let Some(f) = k.decoder.flush() { out.push(of_h265(f)); } }
        out
    }
}
fn of_h264(f: rusty_h264_common::YuvFrame) -> Planes { Planes { w: f.width, h: f.height, cw: f.width.div_ceil(2), ch: f.height.div_ceil(2), bits: 8, y: Plane::Eight(f.y), u: Plane::Eight(f.u), v: Plane::Eight(f.v) } }
fn of_h265(f: rust_h265::Frame) -> Planes {
    let p = |d: rust_h265::PixelData| match d { rust_h265::PixelData::U8(v) => Plane::Eight(v), rust_h265::PixelData::U16(v) => Plane::More(v) };
    let (w, h) = (f.width as usize, f.height as usize);
    let (cw, ch) = match f.chroma_format_idc { 1 => (w.div_ceil(2), h.div_ceil(2)), 3 => (w, h), _ => (0, 0) };
    Planes { w, h, cw, ch, bits: f.bit_depth, y: p(f.y), u: p(f.u), v: p(f.v) }
}

/// What the settings of H.264 say about its colours (ITU-T H.264, E.1). Files often say it only there.
fn said(config: &[u8]) -> Option<Colour> {
    let n = usize::from(u16::from_be_bytes([*config.get(6)?, *config.get(7)?]));
    let mut d: Vec<u8> = vec![];
    let mut zeros = 0;
    // after two zeros a 3 is only there so that nothing looks like a beginning
    for b in config.get(9..8 + n)? { if zeros >= 2 && *b == 3 { zeros = 0; continue; } zeros = if *b == 0 { zeros + 1 } else { 0 }; d.push(*b); }
    let mut at = 24;
    let mut bit = |n: u32| -> Option<u32> { let mut v = 0; for _ in 0..n { v = v << 1 | u32::from(*d.get(at / 8)? >> (7 - at % 8) & 1); at += 1; } Some(v) };
    fn ue(bit: &mut dyn FnMut(u32) -> Option<u32>) -> Option<u32> { let mut n = 0; while bit(1)? == 0 { n += 1; if n > 31 { return None; } } Some((1u32 << n) - 1 + bit(n)?) }
    let kind = *config.get(9)?;
    ue(&mut bit)?;
    if [100, 110, 122, 244, 44, 83, 86, 118, 128].contains(&kind) {
        if ue(&mut bit)? == 3 { bit(1)?; }
        ue(&mut bit)?; ue(&mut bit)?; bit(1)?;
        // own tables for the rounding are rare: then the usual colours are taken
        if bit(1)? == 1 { return None; }
    }
    ue(&mut bit)?;
    match ue(&mut bit)? { 0 => { ue(&mut bit)?; } 1 => { bit(1)?; ue(&mut bit)?; ue(&mut bit)?; for _ in 0..ue(&mut bit)?.min(255) { ue(&mut bit)?; } } _ => {} }
    ue(&mut bit)?; bit(1)?; ue(&mut bit)?; ue(&mut bit)?;
    if bit(1)? == 0 { bit(1)?; }
    bit(1)?;
    if bit(1)? == 1 { for _ in 0..4 { ue(&mut bit)?; } }
    if bit(1)? == 0 { return None; }
    if bit(1)? == 1 && bit(8)? == 255 { bit(32)?; }
    if bit(1)? == 1 { bit(1)?; }
    if bit(1)? == 0 { return None; }
    bit(3)?;
    let full = bit(1)? == 1;
    // without the rest only the range is said
    Some(if bit(1)? == 1 { bit(8)?; Colour { curve: bit(8)? as u16, matrix: bit(8)? as u16, full } } else { Colour { curve: 2, matrix: 2, full } })
}

const HLG: u16 = 18;
const PQ: u16 = 16;
/// Out of light as an HDR camera keeps it into that of a usual screen, for a list of steps.
fn tamed(curve: u16) -> Vec<f32> {
    (0..1024).map(|i| {
        let v = i as f32 / 1023.0;
        // 1 is white paper: 203 candela (ITU-R BT.2408)
        if curve == HLG { let s = if v <= 0.5 { v * v / 3.0 } else { (((v - 0.559_910_7) / 0.178_832_77).exp() + 0.284_668_92) / 12.0 }; s.powf(1.2) * 1000.0 / 203.0 }
        else { let p = v.powf(1.0 / 78.84375); (((p - 0.835_937_5).max(0.0)) / (18.851_562 - 18.6875 * p)).powf(1.0 / 0.159_301_76) * 10_000.0 / 203.0 }
    }).collect()
}
/// What is brighter than white gets there softly.
fn bent(v: f32) -> f32 { const K: f32 = 0.8; if v <= K { v } else { K + (1.0 - K) * (1.0 - (-(v - K) / (1.0 - K) * 0.55).exp()) } }

fn painted(p: &Planes, c: Colour, turns: u8) -> Result<Pixels, Said> {
    let (w, h) = (p.w, p.h);
    if w == 0 || h == 0 || p.y.len() < w * h || p.cw > 0 && (p.u.len() < p.cw * p.ch || p.v.len() < p.cw * p.ch) { return Err(say!("a picture of the film is damaged")); }
    let top = f32::from((1u16 << p.bits.min(15)) - 1);
    let k = f32::from(1u16 << (p.bits.clamp(8, 15) - 8));
    let (kr, kb) = match c.matrix { 5 | 6 => (0.299, 0.114), 9 | 10 => (0.2627, 0.0593), 2 | 3 if w.min(h) < 720 => (0.299, 0.114), _ => (0.2126, 0.0722f32) };
    let kg = 1.0 - kr - kb;
    let (low, span, half, wide) = if c.full { (0.0, top, (top + 1.0) / 2.0, top) } else { (16.0 * k, 219.0 * k, 128.0 * k, 224.0 * k) };
    let hdr = (c.curve == HLG || c.curve == PQ).then(|| tamed(c.curve));
    let get = |a: &Plane, i: usize| match a { Plane::Eight(v) => f32::from(v[i]), Plane::More(v) => f32::from(v[i]) };
    let turned = turns % 2 == 1;
    let (ow, oh) = if turned { (h, w) } else { (w, h) };
    let mut px = vec![0u8; w * h * 4];
    px.par_chunks_exact_mut(w * 4).enumerate().for_each(|(y, out)| {
        // the colour of a point lies between those that were kept: beside each other at the left, over each other in the middle
        let (r0, r1, fy) = if p.ch == h || p.ch == 0 { (y, y, 0.0) } else { let q = (y as f32 - 0.5) / 2.0; let a = q.floor(); ((a.max(0.0) as usize).min(p.ch - 1), ((a + 1.0) as usize).min(p.ch - 1), q - a) };
        let near = |a: &Plane, x: usize| -> f32 {
            if p.cw == 0 { return half; }
            let (c0, c1, fx) = if p.cw == w { (x, x, 0.0) } else { (x / 2, (x / 2 + x % 2).min(p.cw - 1), 0.5 * (x % 2) as f32) };
            let row = |r: usize| { let i = r * p.cw; get(a, i + c0) * (1.0 - fx) + get(a, i + c1) * fx };
            row(r0) * (1.0 - fy) + row(r1) * fy
        };
        for (x, q) in out.chunks_exact_mut(4).enumerate() {
            let (l, u, v) = ((get(&p.y, y * w + x) - low) / span, (near(&p.u, x) - half) / wide, (near(&p.v, x) - half) / wide);
            let (r, b) = (l + 2.0 * (1.0 - kr) * v, l + 2.0 * (1.0 - kb) * u);
            let mut rgb = [r, (l - kr * r - kb * b) / kg, b];
            if let Some(t) = &hdr {
                let s = rgb.map(|v| t[(v.clamp(0.0, 1.0) * 1023.0 + 0.5) as usize]);
                // out of the wide colours into those of a usual screen (ITU-R BT.2087)
                let s = [1.6605 * s[0] - 0.5876 * s[1] - 0.0728 * s[2], -0.1246 * s[0] + 1.1329 * s[1] - 0.0083 * s[2], -0.0182 * s[0] - 0.1006 * s[1] + 1.1187 * s[2]];
                let most = s[0].max(s[1]).max(s[2]).max(1e-6);
                let k = bent(most) / most;
                rgb = s.map(|v| { let v = (v * k).max(0.0); if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 } });
            }
            for (q, v) in q.iter_mut().zip(rgb) { *q = (v * 255.0 + 0.5) as u8; }
            q[3] = 255;
        }
    });
    if turns == 0 { return Ok(Pixels { w, h, px }); }
    let mut out = vec![0u8; px.len()];
    out.par_chunks_exact_mut(ow * 4).enumerate().for_each(|(y, row)| for (x, q) in row.chunks_exact_mut(4).enumerate() {
        let (sx, sy) = match turns { 1 => (y, h - 1 - x), 2 => (w - 1 - x, h - 1 - y), _ => (w - 1 - y, x) };
        let i = (sy * w + sx) * 4;
        q.copy_from_slice(&px[i..i + 4]);
    });
    Ok(Pixels { w: ow, h: oh, px: out })
}

/// Gives the picture of any time. Going on is quick; to jump back it begins at the last whole picture before.
pub struct Reader {
    data: Arc<Vec<u8>>, track: Track, colour: Colour,
    /// The pieces in the order in which they are shown.
    order: Vec<u32>,
    unpacks: Option<Unpacks>, /** The whole picture at which it came in, and when that shows. */ came: (usize, f64), /** The next piece to unpack. */ next: usize, /** Went in and has not come out. */ inside: VecDeque<u32>,
    ready: Vec<(u32, Planes)>, now: Option<(u32, Arc<Pixels>)>,
}
impl Reader {
    pub fn new(data: Arc<Vec<u8>>, movie: &Movie) -> Result<Self, Said> {
        let track = movie.seen.clone();
        let mut order: Vec<u32> = (0..track.pieces.len() as u32).collect();
        order.sort_by(|a, b| track.pieces[*a as usize].time.total_cmp(&track.pieces[*b as usize].time));
        let plain = Colour { curve: 1, matrix: 2, full: false };
        let colour = track.colour.or_else(|| if track.codec == Codec::H264 { said(&track.config) } else { None }).unwrap_or(plain);
        Ok(Self { data, colour, order, unpacks: None, came: (0, 0.0), next: 0, inside: VecDeque::new(), ready: vec![], now: None, track })
    }
    /// Which of the pictures shows at a time.
    pub fn index(&self, t: f64) -> usize { self.order.partition_point(|i| self.track.pieces[*i as usize].time <= t + 1e-4).saturating_sub(1) }
    pub fn count(&self) -> usize { self.order.len() }
    /// When a picture begins to show.
    pub fn time(&self, i: usize) -> f64 { self.order.get(i).map_or(self.track.end, |i| self.track.pieces[*i as usize].time) }
    pub fn at(&mut self, t: f64) -> Result<Arc<Pixels>, Said> { self.picture(self.index(t.min(self.track.end - 1e-3))) }
    pub fn picture(&mut self, i: usize) -> Result<Arc<Pixels>, Said> {
        let want = *self.order.get(i).ok_or(say!("there are no pictures in it"))?;
        if let Some((n, p)) = &self.now && *n == want { return Ok(p.clone()); }
        let time = self.track.pieces[want as usize].time;
        // the last whole picture that is not shown later: from there on everything needed comes
        let from = (0..=want as usize).rev().find(|k| { let p = &self.track.pieces[*k]; p.whole && p.time <= time }).unwrap_or(0);
        // what shows before the place where it came in cannot be had from here
        let on = self.unpacks.is_some() && time >= self.came.1 && (self.ready.iter().any(|r| r.0 == want) || self.inside.contains(&want) || self.next <= want as usize && self.next >= from);
        if !on { (self.unpacks, self.next) = (Some(Unpacks::new(&self.track)?), from); self.came = (from, self.track.pieces[from].time); self.inside.clear(); self.ready.clear(); }
        let mut wrong = None;
        while !self.ready.iter().any(|r| r.0 == want) {
            let Some(u) = &mut self.unpacks else { break };
            let k = self.next;
            let Some(p) = self.track.pieces.get(k) else {
                for f in u.rest() { if let Some(n) = self.inside.pop_front() { self.ready.push((n, f)); } }
                self.unpacks = None;
                break;
            };
            // some way behind it nothing comes any more: it is damaged
            if k > want as usize + 40 { break; }
            self.next += 1;
            // what is shown before the place where we came in needs pictures that we do not have
            if k > self.came.0 && p.time < self.came.1 { continue; }
            // no other picture needs this one, and nobody asked for it
            if k as u32 != want && p.time < time && u.spare(&self.data[p.at..p.at + p.len]) { continue; }
            self.inside.push_back(k as u32);
            match u.take(&self.data[p.at..p.at + p.len]) {
                Ok(l) => for f in l { if let Some(n) = self.inside.pop_front() { self.ready.push((n, f)); } },
                Err(e) => { self.inside.pop_back(); wrong = Some(e); }
            }
            // what was shown before is not needed again
            self.ready.retain(|r| r.0 == want || self.track.pieces[r.0 as usize].time > time);
        }
        let got = self.ready.iter().position(|r| r.0 == want);
        let Some(p) = got.map(|i| self.ready.swap_remove(i).1) else {
            // a damaged picture: the one before stays
            return self.now.as_ref().map(|n| n.1.clone()).ok_or_else(|| wrong.map_or(say!("its pictures cannot be read"), |e| say!("its pictures cannot be read: {e}")));
        };
        let p = Arc::new(painted(&p, self.colour, self.track.turns)?);
        self.now = Some((want, p.clone()));
        Ok(p)
    }
}

/// A part of a picture, from `x`, `y` on and `w` times `h` large, made to another size. Outside of it is black.
pub fn scaled(p: &Pixels, [x, y, w, h]: [f64; 4], (tw, th): (usize, usize)) -> Vec<u8> {
    // which points go into one, and how much of each: a soft curve as wide as a point of the smaller of both (Mitchell and Netravali, B = 0, C = 0.5)
    let curve = |x: f64| { let x = x.abs(); if x < 1.0 { (1.5 * x - 2.5) * x * x + 1.0 } else if x < 2.0 { ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0 } else { 0.0 } };
    let share = |from: f64, long: f64, n: usize, of: usize| -> Vec<(isize, Vec<f32>)> {
        let k = long / n as f64;
        let wide = k.max(1.0);
        let _ = of;
        (0..n).map(|i| {
            let mid = from + (i as f64 + 0.5) * k - 0.5;
            let a = (mid - 2.0 * wide).ceil() as isize;
            let l: Vec<f64> = (a..=(mid + 2.0 * wide).floor() as isize).map(|q| curve((q as f64 - mid) / wide)).collect();
            let sum: f64 = l.iter().sum();
            (a, l.iter().map(|v| (v / sum) as f32).collect())
        }).collect()
    };
    let (cols, rows) = (share(x, w, tw, p.w), share(y, h, th, p.h));
    // a place beyond the edge looks like the edge, unless it is far out
    let inside = |i: isize, n: usize| -> Option<usize> { if i < -2 || i > n as isize + 1 { None } else { Some(i.clamp(0, n as isize - 1) as usize) } };
    let first = rows.first().map_or(0, |r| r.0.clamp(0, p.h as isize) as usize);
    let last = rows.last().map_or(0, |r| (r.0 + r.1.len() as isize).clamp(0, p.h as isize) as usize).max(first);
    let mut mid = vec![0f32; (last - first) * tw * 3];
    mid.par_chunks_exact_mut((tw * 3).max(1)).enumerate().for_each(|(r, out)| {
        let line = &p.px[(first + r) * p.w * 4..][..p.w * 4];
        for (q, (a, l)) in out.chunks_exact_mut(3).zip(&cols) {
            let mut s = [0f32; 3];
            for (i, k) in l.iter().enumerate() { if let Some(c) = inside(a + i as isize, p.w) { let c = &line[c * 4..c * 4 + 3]; for (s, v) in s.iter_mut().zip(c) { *s += k * f32::from(*v); } } }
            q.copy_from_slice(&s);
        }
    });
    let mut out = vec![255u8; tw * th * 4];
    out.par_chunks_exact_mut((tw * 4).max(1)).zip(&rows).for_each(|(out, (a, l))| {
        let mut sum = vec![0f32; tw * 3];
        for (i, k) in l.iter().enumerate() {
            let Some(r) = inside(a + i as isize, p.h).filter(|r| (first..last).contains(r)) else { continue };
            for (s, v) in sum.iter_mut().zip(&mid[(r - first) * tw * 3..][..tw * 3]) { *s += k * v; }
        }
        for (q, s) in out.chunks_exact_mut(4).zip(sum.chunks_exact(3)) { for (q, s) in q.iter_mut().zip(s) { *q = (s + 0.5) as u8; } }
    });
    out
}

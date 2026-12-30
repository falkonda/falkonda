//! Music under a film: an MP3 of the person's own. It goes into the film as it is, so nothing is lost by packing it anew.
//! How loud it is stands in each of its frames as a number (ISO/IEC 11172-3, 2.4.1.7). That alone is changed, in steps of 1.5 dB.
use crate::photo::{from_text, to_text};
use app_doc::pic::Sound;
use std::path::Path;

/// More than this is not kept, in seconds: a film that is longer hears it again from the beginning.
const KEPT: f64 = 300.0;
/// How long it takes to become silent at the end.
const FADE: f64 = 1.6;

/// Music as it lies in the file of a film.
pub struct Track { pub units: Vec<Vec<u8>>, /** Of samples in a second. */ pub rate: u32, /** Samples in one unit. */ pub per: u32, pub one: bool, /** MPEG-1, not the later one for low rates. */ pub first: bool, /** Samples before the music begins. */ pub early: u32 }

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

pub fn read(file: &Path) -> Result<Sound, String> {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    made(&std::fs::read(file).map_err(|e| e.to_string())?, &name)
}
fn made(data: &[u8], name: &str) -> Result<Sound, String> {
    let (h, mut l, _) = frames(data).ok_or("it is not an MP3. A music program can save it as one")?;
    let one = f64::from(h.per()) / f64::from(h.rate);
    l.truncate((KEPT / one) as usize);
    // the page about the file stays with it, for the silence at the beginning
    let page = data.windows(4).take(200_000).position(|w| w == b"Xing" || w == b"Info").and_then(|i| { let s = i.checked_sub(4 + if h.checked { 2 } else { 0 } + h.side())?; let o = head(&data[s..]).filter(|o| o.like(h))?; data.get(s..s + o.len) });
    Ok(Sound { name: name.into(), ms: (l.len() as f64 * one * 1000.0).round() as u32, px: to_text(&[page.unwrap_or_default(), &l.concat()].concat()) })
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
pub fn track(s: &Sound, loud: f64, long: f64) -> Result<Track, String> {
    let bad = || format!("the music {} is damaged in the project: add it again", s.name);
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
    Ok(Track { units, rate: h.rate, per, one: h.one, first: h.first, early })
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
}

//! What lies where in an MP4 or a MOV (ISO/IEC 14496-12, -14 and -15), also in one that was written in pieces.
use ecad_say::{Said, say};
use std::ops::Range;

/// How the pictures or the sound are packed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec { H264, H265, Aac, Mp3, /** Samples as they are: bits, whether they are fractions, and whether the large end comes first. */ Raw(u8, bool, bool) }

/// One picture, or some thousandths of a second of sound.
#[derive(Clone, Copy, Debug)]
pub struct Piece { pub at: usize, pub len: usize, /** When it is shown, in seconds from the beginning of the film. */ pub time: f64, /** It can be read without those before it. */ pub whole: bool }

/// The numbers that say what a colour is (ISO/IEC 23091-2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colour { pub curve: u16, pub matrix: u16, pub full: bool }

#[derive(Clone, Debug)]
pub struct Track { pub codec: Codec, pub config: Vec<u8>, pub pieces: Vec<Piece>, /** In seconds. Later pieces are not shown. */ pub end: f64, pub size: (usize, usize), /** Quarter turns to the right until it stands upright. */ pub turns: u8, pub colour: Option<Colour>, pub rate: u32, pub ways: u16 }

#[derive(Clone, Debug)]
pub struct Movie { pub seen: Track, pub heard: Option<Track>, /** In seconds. */ pub long: f64 }

fn two(d: &[u8], i: usize) -> Option<u16> { Some(u16::from_be_bytes(d.get(i..i + 2)?.try_into().ok()?)) }
fn four(d: &[u8], i: usize) -> Option<u32> { Some(u32::from_be_bytes(d.get(i..i + 4)?.try_into().ok()?)) }
fn eight(d: &[u8], i: usize) -> Option<u64> { Some(u64::from_be_bytes(d.get(i..i + 8)?.try_into().ok()?)) }

/// The boxes in a part of the file: their names, and where their insides lie.
fn boxes(d: &[u8], r: Range<usize>) -> Vec<([u8; 4], Range<usize>)> {
    let (mut at, mut l) = (r.start, vec![]);
    let end = r.end.min(d.len());
    while at + 8 <= end {
        let (Some(n), Some(name)) = (four(d, at), d.get(at + 4..at + 8)) else { break };
        let (head, n) = match n { 0 => (8, end - at), 1 => match eight(d, at + 8) { Some(n) => (16, usize::try_from(n).unwrap_or(usize::MAX)), None => break }, n => (8, n as usize) };
        if n < head { break; }
        let to = at.saturating_add(n).min(end);
        l.push(([name[0], name[1], name[2], name[3]], (at + head).min(to)..to));
        at = to;
    }
    l
}
fn one(d: &[u8], r: &Range<usize>, name: &[u8; 4]) -> Option<Range<usize>> { boxes(d, r.clone()).into_iter().find(|b| b.0 == *name).map(|b| b.1) }
fn deep(d: &[u8], r: &Range<usize>, path: &[&[u8; 4]]) -> Option<Range<usize>> { path.iter().try_fold(r.clone(), |r, n| one(d, &r, n)) }
/// Rows of numbers behind `skip` bytes, as many as are there and as the box says.
fn rows(d: &[u8], r: &Range<usize>, skip: usize, wide: usize) -> (usize, usize) { let n = four(d, r.start + skip - 4).unwrap_or(0) as usize; (r.start + skip, n.min(r.len().saturating_sub(skip) / wide.max(1))) }

/// More pictures or pieces of sound than this are not believed: more than a day of film.
const MOST: usize = 6_000_000;

struct Raw { id: u32, handler: [u8; 4], scale: f64, track: Track, /** The time of the first shown piece, and by how much all of it comes later. */ from: f64, late: f64, shown: Option<f64>, base: u64, usual: (u32, u32, u32) }

/// Whether it looks like a film of this kind at all.
pub fn is(d: &[u8]) -> bool { matches!(d.get(4..8), Some(b"ftyp" | b"moov" | b"mdat" | b"wide" | b"free" | b"skip")) }

fn other(name: &[u8]) -> String {
    match name {
        b"av01" => "AV1".into(), b"vp08" => "VP8".into(), b"vp09" => "VP9".into(), b"apch" | b"apcn" | b"apcs" | b"apco" | b"ap4h" | b"ap4x" => "ProRes".into(), b"mp4v" => "MPEG-4 Part 2".into(), b"jpeg" | b"mjpa" | b"mjpb" => "Motion JPEG".into(), b"dvh1" | b"dvhe" => "Dolby Vision".into(),
        n => String::from_utf8_lossy(n).trim().to_string(),
    }
}
/// The tracks of a file, those that can be read. The error names what cannot.
/// And why the first that is left out cannot be read.
fn tracks(d: &[u8]) -> Result<(Vec<Raw>, Option<Said>), Said> {
    let all = 0..d.len();
    let moov = one(d, &all, b"moov").ok_or(say!("the end of the file is missing, or it was never finished"))?;
    let movie = one(d, &moov, b"mvhd").and_then(|r| four(d, r.start + if d.get(r.start) == Some(&1) { 20 } else { 12 })).filter(|v| *v > 0).unwrap_or(1000);
    let (mut l, mut why) = (vec![], None);
    for (_, r) in boxes(d, moov.clone()).into_iter().filter(|b| b.0 == *b"trak") { match track(d, &r, f64::from(movie)) { Ok(Some(t)) => l.push(t), Ok(None) => {} Err(e) => { why.get_or_insert(e); } } }
    // written in pieces, as screen recorders do it
    if let Some(m) = one(d, &moov, b"mvex") {
        for (_, r) in boxes(d, m).into_iter().filter(|b| b.0 == *b"trex") { if let (Some(id), Some(a), Some(b), Some(c)) = (four(d, r.start + 4), four(d, r.start + 12), four(d, r.start + 16), four(d, r.start + 20)) && let Some(t) = l.iter_mut().find(|t| t.id == id) { t.usual = (a, b, c); } }
        for (at, r) in moofs(d) { fragment(d, at, &r, &mut l); }
    }
    for t in &mut l {
        let (by, end) = (t.late - t.from, t.shown.map(|s| t.late + s));
        for p in &mut t.track.pieces { p.time += by; }
        // files say it in rough steps, half a picture is no cut
        if let Some(e) = end.filter(|e| *e > 0.0) { t.track.end = t.track.end.min(e - t.late + t.from); }
        t.track.end += by;
    }
    match (l.iter().any(|t| t.handler == *b"vide" || t.handler == *b"soun"), why) { (false, Some(e)) => Err(e), (_, why) => Ok((l, why)) }
}
/// Where the pieces of such a file begin, and what is in them.
fn moofs(d: &[u8]) -> Vec<(usize, Range<usize>)> { boxes(d, 0..d.len()).into_iter().filter(|b| b.0 == *b"moof").map(|b| (b.1.start - 8, b.1)).collect() }

fn track(d: &[u8], r: &Range<usize>, movie: f64) -> Result<Option<Raw>, Said> {
    let Some(mdia) = one(d, r, b"mdia") else { return Ok(None) };
    let handler: [u8; 4] = one(d, &mdia, b"hdlr").and_then(|h| d.get(h.start + 8..h.start + 12)?.try_into().ok()).unwrap_or_default();
    if handler != *b"vide" && handler != *b"soun" { return Ok(None); }
    let bad = || say!("the file is damaged");
    let mdhd = one(d, &mdia, b"mdhd").ok_or_else(bad)?;
    let scale = f64::from(four(d, mdhd.start + if d.get(mdhd.start) == Some(&1) { 20 } else { 12 }).filter(|v| *v > 0).ok_or_else(bad)?);
    let stbl = deep(d, &mdia, &[b"minf", b"stbl"]).ok_or_else(bad)?;
    let tkhd = one(d, r, b"tkhd").ok_or_else(bad)?;
    let later = d.get(tkhd.start) == Some(&1);
    let id = four(d, tkhd.start + if later { 20 } else { 12 }).ok_or_else(bad)?;
    // the matrix says how the camera was held
    let m = tkhd.start + if later { 52 } else { 40 };
    let at = |i: usize| four(d, m + i * 4).map_or(0, |v| (v as i32).signum());
    let turns = match (at(0), at(1), at(3), at(4)) { (0, 1, -1, 0) => 1, (-1, 0, 0, -1) => 2, (0, -1, 1, 0) => 3, _ => 0 };
    let stsd = one(d, &stbl, b"stsd").ok_or_else(bad)?;
    let (name, e) = boxes(d, stsd.start + 8..stsd.end).into_iter().next().ok_or_else(bad)?;
    let mut t = Track { codec: Codec::H264, config: vec![], pieces: vec![], end: 0.0, size: (0, 0), turns, colour: None, rate: 0, ways: 0 };
    if handler == *b"vide" {
        t.size = (usize::from(two(d, e.start + 24).ok_or_else(bad)?), usize::from(two(d, e.start + 26).ok_or_else(bad)?));
        let inside = e.start + 78..e.end;
        let (codec, what) = match &name { b"avc1" | b"avc3" => (Codec::H264, b"avcC"), b"hvc1" | b"hev1" | b"dvh1" | b"dvhe" => (Codec::H265, b"hvcC"), n => return Err(say!("its pictures are packed as {}, which cannot be read here. Save it as an MP4 with H.264", other(n))) };
        t.codec = codec;
        t.config = one(d, &inside, what).and_then(|r| d.get(r)).ok_or_else(bad)?.to_vec();
        t.colour = one(d, &inside, b"colr").filter(|r| matches!(d.get(r.start..r.start + 4), Some(b"nclx" | b"nclc"))).and_then(|r| Some(Colour { curve: two(d, r.start + 6)?, matrix: two(d, r.start + 8)?, full: d.get(r.start..r.start + 4)? == b"nclx" && d.get(r.start + 10)? & 0x80 != 0 }));
    } else {
        let version = two(d, e.start + 8).ok_or_else(bad)?;
        (t.ways, t.rate) = (two(d, e.start + 16).ok_or_else(bad)?, four(d, e.start + 24).ok_or_else(bad)? >> 16);
        let mut bits = two(d, e.start + 18).unwrap_or(16) as u8;
        // QuickTime has longer ones
        let inside = e.start + 28 + match version { 1 => 16, 2 => 36, _ => 0 }..e.end;
        let mut float = &name == b"fl32" || &name == b"fl64";
        if version == 2 { t.rate = eight(d, e.start + 32).map_or(0, |v| f64::from_bits(v) as u32); t.ways = four(d, e.start + 40).unwrap_or(2) as u16; bits = four(d, e.start + 48).unwrap_or(16) as u8; float = four(d, e.start + 52).is_some_and(|f| f & 1 != 0); }
        t.codec = match &name {
            b"mp4a" => {
                let esds = one(d, &inside, b"esds").or_else(|| deep(d, &inside, &[b"wave", b"esds"])).ok_or_else(bad)?;
                let (kind, config) = described(d.get(esds.start + 4..esds.end).ok_or_else(bad)?).ok_or_else(bad)?;
                t.config = config;
                match kind { 0x40 | 0x66..=0x68 => Codec::Aac, 0x69 | 0x6b => Codec::Mp3, _ => return Ok(None) }
            }
            b".mp3" => Codec::Mp3,
            b"sowt" => Codec::Raw(bits, false, false), b"twos" => Codec::Raw(bits, false, true),
            b"lpcm" => Codec::Raw(bits, float, four(d, e.start + 52).is_some_and(|f| f & 2 != 0)),
            b"fl32" => Codec::Raw(32, true, true), b"in24" => Codec::Raw(24, false, true),
            // a film without its sound is better than none
            _ => return Ok(None),
        };
    }
    let mut raw = Raw { id, handler, scale, track: t, from: 0.0, late: 0.0, shown: None, base: 0, usual: (0, 0, 0) };
    listed(d, &stbl, &mut raw);
    if let Some(e) = deep(d, r, &[b"edts", b"elst"]) {
        let long = d.get(e.start) == Some(&1);
        let (at, n) = rows(d, &e, 8, if long { 20 } else { 12 });
        let mut seen = false;
        for i in 0..n.min(1000) {
            let (span, from) = if long { let a = at + 20 * i; (eight(d, a).unwrap_or(0) as f64, eight(d, a + 8).unwrap_or(0) as i64 as f64) } else { let a = at + 12 * i; (f64::from(four(d, a).unwrap_or(0)), f64::from(four(d, a + 4).unwrap_or(0) as i32)) };
            if from < 0.0 { if !seen { raw.late += span / movie; } continue; }
            // cut together from several places is rare: all of it from the first one on is shown then
            if seen { raw.shown = None; break; }
            (raw.from, raw.shown, seen) = (from / raw.scale, Some(span / movie).filter(|s| *s > 0.0), true);
        }
    }
    Ok(Some(raw))
}
/// The kind and the settings of sound, out of descriptions that lie in each other.
fn described(mut d: &[u8]) -> Option<(u8, Vec<u8>)> {
    let mut kind = 0;
    loop {
        let tag = *d.first()?;
        let (mut n, mut i) = (0usize, 1);
        loop { let b = *d.get(i)?; i += 1; n = n << 7 | usize::from(b & 127); if b & 128 == 0 || i > 4 { break; } }
        let inside = d.get(i..)?;
        match tag {
            3 => { let f = *inside.get(2)?; d = inside.get(3 + if f & 128 != 0 { 2 } else { 0 } + if f & 64 != 0 { 1 + usize::from(*inside.get(3)?) } else { 0 } + if f & 32 != 0 { 2 } else { 0 }..)?; }
            4 => { kind = *inside.first()?; if kind == 0x69 || kind == 0x6b { return Some((kind, vec![])); } d = inside.get(13..)?; }
            5 => return Some((kind, inside.get(..n.min(inside.len()))?.to_vec())),
            _ => d = inside.get(n..)?,
        }
    }
}
/// The pieces as the tables at the beginning or the end of the file list them.
fn listed(d: &[u8], stbl: &Range<usize>, raw: &mut Raw) {
    let of = |n: &[u8; 4]| one(d, stbl, n);
    let (Some(stts), Some(stsc), Some(stsz)) = (of(b"stts"), of(b"stsc"), of(b"stsz")) else { return };
    let (same, count) = (four(d, stsz.start + 4).unwrap_or(0) as usize, four(d, stsz.start + 8).unwrap_or(0) as usize);
    let count = if same == 0 { rows(d, &stsz, 12, 4).1 } else { count }.min(MOST);
    let (chunks, wide) = match (of(b"stco"), of(b"co64")) { (Some(r), _) => (r, 4), (_, Some(r)) => (r, 8), _ => return };
    let (chunk_at, chunk_n) = rows(d, &chunks, 8, wide);
    let chunk = |i: usize| if wide == 4 { four(d, chunk_at + 4 * i).map(|v| v as usize) } else { eight(d, chunk_at + 8 * i).and_then(|v| usize::try_from(v).ok()) };
    // samples as they are come one by one: a chunk of them is one piece
    let lump = matches!(raw.track.codec, Codec::Raw(..));
    let (map_at, map_n) = rows(d, &stsc, 8, 12);
    let mut l: Vec<Piece> = vec![];
    let (mut n, mut row) = (0usize, 0usize);
    let mut firsts = vec![];
    for c in 0..chunk_n {
        while row + 1 < map_n && four(d, map_at + 12 * (row + 1)).is_some_and(|f| f as usize <= c + 1) { row += 1; }
        let (Some(mut at), Some(per)) = (chunk(c), four(d, map_at + 12 * row + 4)) else { break };
        let per = (per as usize).min(count - n);
        if lump {
            let Codec::Raw(bits, ..) = raw.track.codec else { return };
            let len = per * usize::from(bits / 8) * usize::from(raw.track.ways);
            firsts.push(n);
            l.push(Piece { at, len, time: 0.0, whole: true });
            n += per;
        } else {
            for _ in 0..per { let len = if same > 0 { same } else { four(d, stsz.start + 12 + 4 * n).unwrap_or(0) as usize }; l.push(Piece { at, len, time: 0.0, whole: true }); at = at.saturating_add(len); n += 1; }
        }
        if n >= count { break; }
    }
    // when each is due
    let (at, runs) = rows(d, &stts, 8, 8);
    if lump { for (p, f) in l.iter_mut().zip(&firsts) { p.time = *f as f64 / raw.scale; } raw.track.end = n as f64 / raw.scale; raw.track.pieces = l; return; }
    let (mut i, mut t) = (0usize, 0u64);
    'all: for r in 0..runs { let (k, step) = (four(d, at + 8 * r).unwrap_or(0), four(d, at + 8 * r + 4).unwrap_or(0)); for _ in 0..k { let Some(p) = l.get_mut(i) else { break 'all }; p.time = t as f64 / raw.scale; t += u64::from(step); i += 1; } }
    l.truncate(i);
    raw.base = t;
    let last = t as f64 / raw.scale - l.last().map_or(0.0, |p| p.time);
    if let Some(r) = of(b"ctts") { let (at, runs) = rows(d, &r, 8, 8); let mut i = 0; 'more: for r in 0..runs { let (k, by) = (four(d, at + 8 * r).unwrap_or(0), four(d, at + 8 * r + 4).unwrap_or(0) as i32); for _ in 0..k { let Some(p) = l.get_mut(i) else { break 'more }; p.time += f64::from(by) / raw.scale; i += 1; } } }
    if let Some(r) = of(b"stss") { for p in &mut l { p.whole = false; } let (at, n) = rows(d, &r, 8, 4); for i in 0..n { if let Some(p) = four(d, at + 4 * i).and_then(|k| l.get_mut((k as usize).wrapping_sub(1))) { p.whole = true; } } }
    // pictures may be shown in another order than they are packed: the film ends with the one that is shown last
    raw.track.end = l.iter().map(|p| p.time).fold(0.0, f64::max) + last;
    raw.track.pieces = l;
}
fn fragment(d: &[u8], moof: usize, r: &Range<usize>, l: &mut [Raw]) {
    for (_, traf) in boxes(d, r.clone()).into_iter().filter(|b| b.0 == *b"traf") {
        let Some(h) = one(d, &traf, b"tfhd") else { continue };
        let (Some(f), Some(id)) = (four(d, h.start), four(d, h.start + 4)) else { continue };
        let Some(t) = l.iter_mut().find(|t| t.id == id) else { continue };
        let mut at = h.start + 8;
        let mut next = |on: bool, n: usize| if on { at += n; Some(at - n) } else { None };
        let base = next(f & 1 != 0, 8).and_then(|i| eight(d, i)).map_or(moof, |v| v as usize);
        next(f & 2 != 0, 4);
        let long = next(f & 8 != 0, 4).and_then(|i| four(d, i)).unwrap_or(t.usual.0);
        let size = next(f & 16 != 0, 4).and_then(|i| four(d, i)).unwrap_or(t.usual.1);
        let flags = next(f & 32 != 0, 4).and_then(|i| four(d, i)).unwrap_or(t.usual.2);
        if let Some(b) = one(d, &traf, b"tfdt") && let Some(v) = if d.get(b.start) == Some(&1) { eight(d, b.start + 4) } else { four(d, b.start + 4).map(u64::from) } { t.base = v; }
        let mut end = base;
        for (_, run) in boxes(d, traf.clone()).into_iter().filter(|b| b.0 == *b"trun") {
            let (Some(f), Some(n)) = (four(d, run.start), four(d, run.start + 4)) else { continue };
            let mut at = run.start + 8;
            if f & 1 != 0 { end = base.wrapping_add_signed(four(d, at).unwrap_or(0) as i32 as isize); at += 4; }
            let first = (f & 4 != 0).then(|| { at += 4; four(d, at - 4).unwrap_or(0) });
            let wide = [256, 512, 1024, 2048].iter().filter(|b| f & **b != 0).count() * 4;
            for i in 0..n as usize {
                if t.track.pieces.len() >= MOST || at + wide > run.end { break; }
                let mut take = |on: bool, or: u32| if on { at += 4; four(d, at - 4).unwrap_or(0) } else { or };
                let (long, len) = (take(f & 256 != 0, long), take(f & 512 != 0, size));
                let flags = take(f & 1024 != 0, first.filter(|_| i == 0).unwrap_or(flags));
                let by = take(f & 2048 != 0, 0) as i32;
                t.track.pieces.push(Piece { at: end, len: len as usize, time: t.base as f64 / t.scale + f64::from(by) / t.scale, whole: flags & 0x1_0000 == 0 });
                t.base += u64::from(long);
                end = end.saturating_add(len as usize);
            }
            t.track.end = t.track.end.max(t.base as f64 / t.scale);
        }
    }
}

impl Movie {
    pub fn read(d: &[u8]) -> Result<Self, Said> {
        if d.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) { return Err(say!("WebM and MKV cannot be read here. Save it as an MP4 with H.264")); }
        if d.get(..4) == Some(b"RIFF") && d.get(8..12) == Some(b"AVI ") { return Err(say!("AVI cannot be read here. Save it as an MP4 with H.264")); }
        if !is(d) { return Err(say!("it is not an MP4 or a MOV")); }
        let (mut seen, mut heard) = (None, None);
        let (l, why) = tracks(d)?;
        for t in l { if t.handler == *b"vide" { if seen.is_none() { seen = Some(t.track); } } else if heard.is_none() { heard = Some(t.track); } }
        let mut seen = seen.ok_or_else(|| why.unwrap_or(say!("there are no pictures in it")))?;
        seen.pieces.retain(|p| p.at.checked_add(p.len).is_some_and(|e| e <= d.len()) && p.len > 0);
        if !seen.pieces.first().is_some_and(|p| p.time.is_finite()) { return Err(say!("there are no pictures in it")); }
        if let Some(p) = seen.pieces.first_mut() { p.whole = true; }
        let long = seen.end;
        if !(long > 0.0 && long < 1e6) { return Err(say!("the file is damaged")); }
        let heard = heard.map(|mut t| { t.pieces.retain(|p| p.at.checked_add(p.len).is_some_and(|e| e <= d.len())); t }).filter(|t| !t.pieces.is_empty());
        Ok(Self { seen, heard, long })
    }
    /// Only the sound of a file, such as an M4A.
    pub fn sound(d: &[u8]) -> Result<Track, Said> {
        let mut t = tracks(d)?.0.into_iter().find(|t| t.handler == *b"soun").ok_or(say!("there is no sound in it that can be read"))?.track;
        t.pieces.retain(|p| p.at.checked_add(p.len).is_some_and(|e| e <= d.len()));
        if t.pieces.is_empty() { Err(say!("there is no sound in it")) } else { Ok(t) }
    }
    /// Width and height as it is held upright.
    pub fn size(&self) -> (usize, usize) { let (w, h) = self.seen.size; if self.seen.turns % 2 == 1 { (h, w) } else { (w, h) } }
}

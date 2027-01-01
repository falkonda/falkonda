//! Ways to damage a file, as disks, programs and people with bad intentions do.

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use std::io::{Cursor, Read, Write};

/// No damaged file gets larger than this.
pub const MOST: usize = 1 << 21;

/// Random numbers that are the same each time (splitmix64).
pub struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Below `n`, or 0.
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.roll() % n as u64) as usize }
    }

    fn one_of<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.below(all.len())]
    }

    /// Mostly small, sometimes up to `n`.
    fn length(&mut self, n: usize) -> usize {
        let top = *self.one_of(&[4, 16, 64, 1024, usize::MAX]);
        1 + self.below(n.min(top))
    }
}

/// Numbers that programs stumble over.
const NUMBERS: &[&str] = &[
    "0", "-1", "1", "2", "-0.0", "0.000001", "1e-300", "1e300", "-1e300", "1e999", "NaN", "inf", "-inf", "2147483647",
    "-2147483648", "2147.483647", "-2147.5", "4294967295", "4294967296", "9223372036854775807", "-9223372036854775808",
    "99999999999999999999999999", "65535", "65536", "1000000", "10000000", "255", "256", "360", "-90", "", "0x7fffffff", "1.7976931348623157e308",
];

const WORDS: &[&[u8]] = &[
    "ä".as_bytes(), "€".as_bytes(), "𝄞".as_bytes(), b"\0", b"\xff", b"\"", b"\\", b"\n", b"(", b")", b"{", b"}", b"[", b"]", b"<", b">",
    b"${A}", b"~{", b"}", b"'", b",", b"|", b"/", b"..", b":", b"%", b"&#x10ffff;", b"&lt;", b"\\n", b"\\u0000", b"\xef\xbb\xbf", b";", b"*", b"@", b"=", b"^",
];

/// Damages a file once or several times. `other` is another file of the same kind.
pub fn damage(data: &[u8], other: &[u8], dice: &mut Dice) -> Vec<u8> {
    // What is packed gets damaged inside, or nothing but the checksum would ever be tried.
    if dice.below(8) != 0 {
        let packed = zip(data, other, dice).or_else(|| gzip(data, other, dice));
        if let Some(new) = packed {
            return new;
        }
    }
    let mut data = data.to_vec();
    let is_text = data.iter().take(4096).filter(|b| **b < 9 || **b > 126).count() * 20 < data.len().clamp(1, 4096);
    for _ in 0..=*dice.one_of(&[0, 0, 0, 1, 2, 4, 9]) {
        if is_text && dice.below(4) != 0 {
            text_once(&mut data, other, dice);
        } else {
            once(&mut data, other, dice);
        }
        data.truncate(MOST);
    }
    data
}

fn once(data: &mut Vec<u8>, other: &[u8], dice: &mut Dice) {
    let n = data.len();
    let at = dice.below(n);
    match dice.below(16) {
        0 => data.truncate(at),
        1 | 2 if n > 0 => data[at] ^= 1 << dice.below(8),
        3 | 4 if n > 0 => data[at] = *dice.one_of(&[0, 1, 2, 0x7f, 0x80, 0xff, 0xfe, 0x20, data[at].wrapping_add(1), data[at].wrapping_sub(1)]),
        5..=8 => {
            // A number of 2, 4 or 8 bytes. Mostly they lie at even places.
            let size = *dice.one_of(&[2, 4, 4, 4, 8]);
            let at = if dice.below(4) == 0 { at } else { at & !(size.min(4) - 1) };
            if at + size > n {
                return;
            }
            let mut old = [0; 8];
            old[..size].copy_from_slice(&data[at..at + size]);
            let old = u64::from_le_bytes(old);
            let near = [old.wrapping_add(1), old.wrapping_sub(1), old << 1, old >> 1, !old, old.wrapping_add(1 << 16)];
            let odd = [0, 1, u64::MAX, 0x7fff_ffff, 0x8000_0000, 0x7fff, 0x8000, n as u64, at as u64, 0x7fff_ffff_ffff_ffff, 1e300f64.to_bits(), f64::NAN.to_bits()];
            let mut new = if dice.below(2) == 0 { *dice.one_of(&near) } else { *dice.one_of(&odd) };
            if dice.below(8) == 0 {
                new = new.swap_bytes() >> (64 - 8 * size);
            }
            data[at..at + size].copy_from_slice(&new.to_le_bytes()[..size]);
        }
        9 => {
            let size = dice.length(n - at);
            data.drain(at..(at + size).min(n));
        }
        10 => {
            let size = dice.length(n - at).min(n - at);
            let piece = data[at..at + size].to_vec();
            let to = dice.below(n + 1);
            data.splice(to..to, piece);
        }
        11 => {
            let size = dice.length(n - at).min(n - at);
            let to = dice.below(n + 1 - size.min(n));
            data.copy_within(at..at + size, to);
        }
        12 => {
            let size = dice.length(n - at).min(n - at);
            let with = *dice.one_of(&[0, 0xff, 0x20, 0x41]);
            data[at..at + size].fill(with);
        }
        13 => {
            let size = dice.length(4096);
            let new: Vec<u8> = (0..size).map(|_| dice.roll() as u8).collect();
            data.splice(at..at, new);
        }
        14 => {
            // The begin of this one and the end of another one.
            let from = dice.below(other.len());
            data.truncate(at);
            data.extend(&other[from..]);
        }
        _ => {
            let from = dice.below(other.len());
            let size = dice.length(other.len() - from).min(other.len() - from);
            data.splice(at..at, other[from..from + size].iter().copied());
        }
    }
}

/// The word or number around a place.
fn token(data: &[u8], at: usize) -> (usize, usize) {
    let is_in = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+' | b'_') || *b > 127;
    let from = data[..at].iter().rposition(|b| !is_in(b)).map_or(0, |i| i + 1);
    let to = data[at..].iter().position(|b| !is_in(b)).map_or(data.len(), |i| at + i);
    (from, to.max(from))
}

/// The next number from a place on, so that long texts do not take all the damage.
fn number(data: &[u8], at: usize) -> Option<(usize, usize)> {
    let start = |i: &usize| data[*i].is_ascii_digit() && (*i == 0 || !data[i - 1].is_ascii_alphanumeric());
    (at..data.len().min(at + 4000)).find(start).map(|i| token(data, i))
}

fn line(data: &[u8], at: usize) -> (usize, usize) {
    let from = data[..at].iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    let to = data[at..].iter().position(|b| *b == b'\n').map_or(data.len(), |i| at + i + 1);
    (from, to)
}

/// From a bracket to the one that closes it, or from one tag to the end of its element.
fn group(data: &[u8], at: usize) -> Option<(usize, usize)> {
    let from = at + data[at..].iter().take(4000).position(|b| matches!(b, b'(' | b'[' | b'{'))?;
    let (open, close) = (data[from], if data[from] == b'(' { b')' } else { data[from] + 2 });
    let mut depth = 0i64;
    for (i, b) in data[from..].iter().enumerate() {
        depth += i64::from(*b == open) - i64::from(*b == close);
        if depth == 0 {
            return Some((from, from + i + 1));
        }
    }
    None
}

fn text_once(data: &mut Vec<u8>, other: &[u8], dice: &mut Dice) {
    let n = data.len();
    let at = dice.below(n);
    match dice.below(16) {
        0..=4 => {
            if let Some((from, to)) = number(data, at) {
                data.splice(from..to, dice.one_of(NUMBERS).bytes());
            }
        }
        5 => {
            let (from, to) = token(data, at);
            data.drain(from..to);
        }
        6 => {
            let word = *dice.one_of(WORDS);
            data.splice(at..at, word.iter().copied());
        }
        7 => {
            // A word from elsewhere.
            let (from, to) = token(data, at);
            let all = if dice.below(2) == 0 { other.to_vec() } else { data.clone() };
            let (a, b) = token(&all, dice.below(all.len()));
            data.splice(from..to, all[a..b].iter().copied());
        }
        8 => {
            let (from, to) = line(data, at);
            data.drain(from..to);
        }
        9 => {
            let (from, to) = line(data, at);
            let times = *dice.one_of(&[1, 1, 1, 2, 50, 2000]);
            let new = data[from..to].repeat(times.min(1 + MOST / 2 / (to - from).max(1)));
            data.splice(from..from, new);
        }
        10 => {
            if let Some((from, to)) = group(data, at) {
                data.drain(from..to);
            }
        }
        11 => {
            if let Some((from, to)) = group(data, at) {
                let piece = data[from..to].to_vec();
                let place = group(data, dice.below(n)).map_or(at, |g| g.0);
                let times = *dice.one_of(&[1, 1, 1, 3, 100]);
                data.splice(place..place, piece.repeat(times.min(1 + MOST / 2 / piece.len().max(1))));
            }
        }
        12 => {
            // Nested very deep: what opens, again and again, sometimes with an end for each.
            let open = data[at..].iter().take(4000).position(|b| matches!(b, b'(' | b'[' | b'{' | b'<'));
            let Some(from) = open.map(|i| at + i) else { return };
            let size = 1 + dice.below(30).min(n - from - 1);
            let piece = data[from..from + size].to_vec();
            let times = *dice.one_of(&[10, 300, 3000, 60_000, 200_000]);
            let times = times.min(MOST / 2 / size);
            let mut new = piece.repeat(times);
            let close = match piece[0] {
                b'(' => b')',
                b'[' => b']',
                b'{' => b'}',
                _ => 0,
            };
            if close != 0 && dice.below(2) == 0 {
                new.extend(vec![close; times]);
            }
            data.splice(from..from, new);
        }
        13 => {
            // One word that is very long.
            let (from, to) = token(data, at);
            let piece = if to > from { data[from..to].to_vec() } else { b"A".to_vec() };
            let times = (1 << dice.below(17)) / piece.len();
            data.splice(from..to, piece.repeat(times.max(1)));
        }
        14 => {
            if let (Some((a, b)), Some((c, d))) = (group(data, at), group(other, dice.below(other.len()))) {
                data.splice(a..b, other[c..d].iter().copied());
            }
        }
        _ => {
            // Two numbers that become the same.
            if let (Some((a, b)), Some((c, d))) = (number(data, at), number(data, dice.below(n))) {
                let new = data[c..d].to_vec();
                data.splice(a..b, new);
            }
        }
    }
}

/// The files in a zip.
fn unzip(data: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data.starts_with(b"PK").then_some(data)?)).ok()?;
    let mut all = Vec::new();
    for i in 0..zip.len() {
        let Ok(file) = zip.by_index(i) else { continue };
        let name = file.name().map_or(String::new(), |n| n.into_owned());
        let mut content = Vec::new();
        let _ = file.take(MOST as u64).read_to_end(&mut content);
        all.push((name, content));
    }
    (!all.is_empty()).then_some(all)
}

fn zip(data: &[u8], other: &[u8], dice: &mut Dice) -> Option<Vec<u8>> {
    let mut all = unzip(data)?;
    let others = unzip(other).unwrap_or_default();
    for _ in 0..=dice.below(2) {
        let i = dice.below(all.len());
        let with = match others.get(dice.below(others.len())) {
            Some((_, content)) if dice.below(2) == 0 => content.clone(),
            _ => all[dice.below(all.len())].1.clone(),
        };
        match dice.below(12) {
            0 => drop(all.remove(i)),
            1 => all[i].1 = with,
            2 => all[i].0 = format!("{}{}", dice.one_of(&["../", "/", "a/", "C:\\", "", "\u{0}"]), all[i].0),
            _ => all[i].1 = damage(&all[i].1, &with, dice),
        }
        if all.is_empty() {
            break;
        }
    }
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let how = zip::write::SimpleFileOptions::default().compression_level(Some(1));
    for (name, content) in all {
        if out.start_file(name, how).is_ok() {
            out.write_all(&content).ok()?;
        }
    }
    Some(out.finish().ok()?.into_inner())
}

fn gzip(data: &[u8], other: &[u8], dice: &mut Dice) -> Option<Vec<u8>> {
    if !data.starts_with(&[0x1f, 0x8b]) {
        return None;
    }
    let mut inside = Vec::new();
    GzDecoder::new(data).take(MOST as u64).read_to_end(&mut inside).ok()?;
    let mut out = GzEncoder::new(Vec::new(), Compression::fast());
    out.write_all(&damage(&inside, other, dice)).ok()?;
    out.finish().ok()
}


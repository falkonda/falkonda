//! Files that are packed into one: zip, tar, gzip, and the old `compress` of Unix that ODB++ uses.

use ecad_say::{Said, say};
use std::io::{Cursor, Read};

/// Together they may become this large, so that no small file fills the memory.
const MOST: u64 = 2 << 30;
const MOST_FILES: usize = 50_000;

type Files = Vec<(String, Vec<u8>)>;

/// Whether other files are in one that begins like this.
pub fn is_one(head: &[u8]) -> bool {
    head.starts_with(b"PK\x03\x04") || head.starts_with(&[0x1f, 0x8b]) || head.starts_with(&[0x1f, 0x9d]) || is_tar(head)
}

fn is_tar(head: &[u8]) -> bool {
    head.get(257..262) == Some(b"ustar")
}

/// All files in one, also those in others within. A file that is not packed is returned as it is.
pub fn unpack(name: &str, data: Vec<u8>) -> Result<Files, Said> {
    let mut out = Vec::new();
    let mut left = MOST;
    open(name.to_owned(), data, 0, &mut left, &mut out)?;
    Ok(out)
}

fn open(name: String, data: Vec<u8>, depth: u32, left: &mut u64, out: &mut Files) -> Result<(), Said> {
    if out.len() >= MOST_FILES {
        return Err(say!("more than {MOST_FILES} files are packed in it"));
    }
    *left = left.checked_sub(data.len() as u64).ok_or_else(|| say!("it is too large once it is unpacked"))?;
    if depth > 4 || !is_one(&data) {
        out.push((name, data));
        return Ok(());
    }
    // Names of files within one that lies beside others begin with its own name.
    let front = if depth == 0 { String::new() } else { format!("{}/", name.rsplit_once('.').map_or(name.as_str(), |n| n.0)) };
    if data.starts_with(b"PK") {
        let broken = |e: zip::result::ZipError| say!("{name} cannot be unpacked: {e}", e = e.to_string());
        let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(broken)?;
        for i in 0..zip.len() {
            let mut file = zip.by_index(i).map_err(broken)?;
            if file.is_dir() {
                continue;
            }
            let own = file.name().map_err(broken)?.replace('\\', "/");
            let data = all(&mut file, *left).map_err(|e| say!("{own} in {name} cannot be unpacked: {e}"))?;
            open(format!("{front}{own}"), data, depth + 1, left, out)?;
        }
        return Ok(());
    }
    if is_tar(&data) {
        for (own, data) in tar(&data) {
            open(format!("{front}{own}"), data.to_vec(), depth + 1, left, out)?;
        }
        return Ok(());
    }
    let (data, ending) = if data[1] == 0x8b {
        let mut file = flate2::read::MultiGzDecoder::new(&data[..]);
        (all(&mut file, *left).map_err(|e| say!("{name} cannot be unpacked: {e}"))?, "gz")
    } else {
        (lzw(&data, *left).ok_or_else(|| say!("{name} cannot be unpacked: it is damaged"))?, "z")
    };
    let own = match name.rsplit_once('.') {
        Some((stem, e)) if e.eq_ignore_ascii_case(ending) => stem.to_owned(),
        _ => name,
    };
    // Only what it is packed in changes, so it is no step further down.
    open(own, data, depth.max(1), left, out)
}

fn all(from: &mut dyn Read, most: u64) -> Result<Vec<u8>, Said> {
    let mut out = Vec::new();
    from.take(most + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
    if out.len() as u64 > most { Err(say!("it is too large")) } else { Ok(out) }
}

/// The files in an archive of `tar`. One that is cut off ends with the last whole file.
fn tar(data: &[u8]) -> Vec<(String, &[u8])> {
    let text = |b: &[u8]| String::from_utf8_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]).into_owned();
    let mut out = Vec::new();
    let mut at = 0;
    let mut long: Option<String> = None;
    while let Some(head) = data.get(at..at + 512) {
        if head.iter().all(|b| *b == 0) {
            break;
        }
        let size = usize::from_str_radix(text(&head[124..136]).trim(), 8).unwrap_or(usize::MAX);
        let Some(own) = at.checked_add(512 + size.min(1 << 40)).and_then(|end| data.get(at + 512..end)) else { break };
        at += 512 + size.div_ceil(512) * 512;
        match head[156] {
            // A name that is too long for the head comes in front, in one of two ways.
            b'L' => long = Some(text(own)),
            b'x' => {
                let own = String::from_utf8_lossy(own);
                long = own.lines().find_map(|l| Some(l.split_once(' ')?.1.strip_prefix("path=")?.to_owned())).or(long);
            }
            b'0' | 0 => {
                let front = if &head[257..263] == b"ustar\0" { text(&head[345..500]) } else { String::new() };
                let short = text(&head[..100]);
                let short = if front.is_empty() { short } else { format!("{front}/{short}") };
                let name = long.take().unwrap_or(short);
                out.push((name.trim_start_matches("./").to_owned(), own));
            }
            _ => long = None,
        }
    }
    out
}

/// What `compress` packed, which ends in `.Z`.
fn lzw(data: &[u8], most: u64) -> Option<Vec<u8>> {
    let flags = *data.get(2)?;
    let (widest, can_clear) = (u32::from(flags & 0x1f), flags & 0x80 != 0);
    if !(9..=16).contains(&widest) {
        return None;
    }
    let data = &data[3..];
    let first = if can_clear { 257 } else { 256 };
    // Each code is one before it and one more letter.
    let mut table: Vec<(u16, u8)> = vec![(0, 0); first];
    let mut out: Vec<u8> = Vec::with_capacity(data.len() * 3);
    let (mut width, mut start, mut count) = (9u32, 0usize, 0usize);
    let mut before: Option<(usize, u8)> = None;
    let mut word = Vec::new();
    loop {
        let bit = start * 8 + count * width as usize;
        let Some(bytes) = data.get(bit / 8..) else { break };
        let has = bytes.len().min(4);
        if has * 8 < bit % 8 + width as usize {
            break;
        }
        let mut raw = [0; 4];
        raw[..has].copy_from_slice(&bytes[..has]);
        let code = (u32::from_le_bytes(raw) >> (bit % 8) & ((1 << width) - 1)) as usize;
        count += 1;
        // Codes come in groups of eight, and a group is finished before the width changes.
        let jump = |start: usize, count: usize, width: u32| start + count.div_ceil(8) * width as usize;
        if can_clear && code == 256 {
            table.truncate(first);
            (start, count, width, before) = (jump(start, count, width), 0, 9, None);
            continue;
        }
        word.clear();
        let mut c = code;
        if code >= table.len() {
            let (last, letter) = before.filter(|_| code == table.len())?;
            word.push(letter);
            c = last;
        }
        while c > 255 {
            word.push(table[c].1);
            c = usize::from(table[c].0);
        }
        word.push(c as u8);
        let letter = c as u8;
        out.extend(word.iter().rev());
        if out.len() as u64 > most {
            return None;
        }
        if let Some((last, _)) = before
            && table.len() < 1 << widest
        {
            table.push((last as u16, letter));
            if table.len() == 1 << width && width < widest {
                (start, count, width) = (jump(start, count, width), 0, width + 1);
            }
        }
        before = Some((code, letter));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_packed_files_open() {
        // `printf 'abababababab' | compress -c`
        let data = [0x1f, 0x9d, 0x90, 0x61, 0xc4, 0x04, 0x1c, 0x28, 0xb0, 0x20];
        assert_eq!(lzw(&data, 100).map(|d| String::from_utf8_lossy(&d).into_owned()), Some("abababababab".to_owned()));
        assert_eq!(lzw(&[0x1f, 0x9d, 0x1f], 100), None);
    }
}

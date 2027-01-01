//! Whether a file came here whole. A download that broke off or a disk that forgets shows up deep inside the reader, in words that
//! only its makers understand. So its check sums and lengths are looked at, and that is said first.
use ecad_say::{say, word};
use crate::{Bad, MARK, raw, unread};

pub const SAYS: &str = word!("This file is damaged: part of it is missing or was changed. Export it again, or copy it once more.");
/// Old SolidWorks files are archives of the kind Office used.
pub const OLD: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
/// Of a block: its mark, its kind, a check sum, the lengths of what is packed, unpacked and of the name.
const HEAD: usize = 26;
/// The same in the list of blocks, where more is said of each.
const LISTED: usize = 40;

/// What is wrong with the file itself, for those who know the format. `None` if all of it is there, as far as one can tell.
pub fn of(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() { return Some(word!("it is empty").into()); }
    if bytes.starts_with(b"PK\x03\x04") { return raw::hurt(bytes); }
    if bytes.starts_with(&OLD) { return old(bytes); }
    if crate::dwg::is_one(bytes) { return drawing(bytes); }
    if crate::Kind::of(bytes) == Some(crate::Kind::Iges) { return cards(bytes); }
    blocks(bytes)
}
/// An IGES file is a stack of cards with 80 letters. The 73rd says which part of the file a card belongs to, and the last one is a `T`.
fn cards(b: &[u8]) -> Option<String> {
    let l: Vec<&[u8]> = b.split(|c| matches!(c, b'\n' | b'\r')).filter(|l| l.iter().any(|c| c.is_ascii_graphic())).collect();
    // (some have no line ends at all, or are packed)
    if l.len() < 3 || l[0].get(72) != Some(&b'S') { return None; }
    (!l.iter().rev().take(4).any(|l| l.get(72) == Some(&b'T'))).then(|| word!("it ends too early").into())
}
/// Drawings of AutoCAD R13 to 2002 say in their head where each of their parts lies. Newer ones have check sums that their reader looks at.
fn drawing(b: &[u8]) -> Option<String> {
    if !matches!(b.get(..6)?, b"AC1012" | b"AC1014" | b"AC1015") { return None; }
    let word = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let short = || Some(word!("it ends too early").to_string());
    let Some(n) = word(0x15) else { return short() };
    for i in 0..n.min(10) as usize {
        let (Some(from), Some(long)) = (word(0x1a + 9 * i), word(0x1e + 9 * i)) else { return short() };
        if u64::from(from) + u64::from(long) > b.len() as u64 { return short(); }
    }
    None
}

/// The same reason, with what it means in front of it if the file is damaged.
pub fn told(bytes: &[u8], why: Bad) -> Bad {
    if why.0.starts_with(SAYS) { return why; }
    match of(bytes) { Some(w) => Bad(format!("{SAYS} ({w})")), None => why }
}

/// An old file is cut into sectors of one size, and the head names those that hold the list of all others.
fn old(b: &[u8]) -> Option<String> {
    let word = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let Some(shift) = b.get(30).filter(|s| matches!(s, 9 | 12)) else { return Some(word!("its head is broken").into()) };
    let there = (b.len() as u64).div_ceil(1 << shift);
    // the list of lists, and where the names begin
    let far = (0..109).map(|i| 76 + 4 * i).chain([48]).filter_map(word).filter(|n| *n < 0xffff_fffa).any(|n| u64::from(n) + 1 >= there);
    far.then(|| word!("it ends too early").into())
}

/// New files are blocks, laid out like a zip archive with other marks: behind the last one stands a list that says of each where it
/// is, how long, and its check sum. Some entries are for blocks that never
/// were: with twice the length as check sum.
fn blocks(b: &[u8]) -> Option<String> {
    let word = |at: usize| Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?));
    let mut none = true;
    for at in marks(b) {
        // an entry has two empty bytes in front, and the place of its block behind the lengths
        if at < 2 || b[at - 2..at] != [0, 0] { continue; }
        let (Some(sum), Some(packed), Some(size), Some(names), Some(place)) = (word(at + 10), word(at + 14), word(at + 18), word(at + 22), word(at + 36)) else { break };
        let block = place as usize + 12;
        let name = (names & 0xffff) as usize;
        if block >= at || packed == 0 || name > 1024 { continue; }
        let from = block + HEAD + name;
        none = false;
        if u64::from(sum) == 2 * u64::from(size) { continue; }
        let raw = b.get(from..from.saturating_add(packed as usize)).and_then(|z| unread::unpacked(z, size as usize));
        if raw.is_none_or(|r| crc32fast::hash(&r) != sum) {
            let name = String::from_utf8_lossy(&b.get(at + LISTED..at + LISTED + name)?.iter().map(|b| b.rotate_left(4)).collect::<Vec<_>>()).into_owned();
            return Some(String::from(say!("{name} does not match its check sum")));
        }
    }
    // Without the list the end is missing, or another program wrote the file. That one makes no false blocks, and its last one is whole.
    let of_solidworks = |at: usize| word(at + 10).zip(word(at + 18)).is_some_and(|(sum, size)| size > 0 && u64::from(sum) == 2 * u64::from(size));
    let open_end = |at: usize| { let (Some(packed), Some(names)) = (word(at + 14), word(at + 22)) else { return true }; at + HEAD + (names & 0xffff) as usize + packed as usize > b.len() };
    (none && (marks(b).any(of_solidworks) || marks(b).last().is_some_and(open_end))).then(|| word!("it ends too early").into())
}
fn marks(b: &[u8]) -> impl Iterator<Item = usize> + '_ { b.windows(MARK.len()).enumerate().filter(|(_, w)| *w == MARK).map(|x| x.0) }

#[cfg(test)]
mod tests {
    use super::*;
    fn samples() -> Vec<(String, Vec<u8>)> {
        ["f3d", "f3z", "sldprt"].iter().flat_map(|d| std::fs::read_dir(format!("{}/tests/data/{d}", env!("CARGO_MANIFEST_DIR"))).unwrap().flatten())
            .filter(|e| !e.path().extension().is_some_and(|x| x == "STEP")).map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap())).collect()
    }
    #[test]
    fn whole_files_are_whole() { for (n, b) in samples() { assert_eq!(of(&b), None, "{n}"); } }
    /// It says so when it does not open, and also when it does.
    fn says_so(n: &str, b: &[u8]) -> bool {
        match crate::open(b, "x") {
            Ok(o) => { assert!(of(b).is_none() || o.report.notes.iter().any(|n| n.starts_with(SAYS)), "{n}: {}", o.report); false }
            Err(e) => { assert!(e.0.starts_with(SAYS), "{n}: {e}"); true }
        }
    }
    #[test]
    fn a_file_that_broke_off_says_so() {
        for (n, b) in samples() {
            for part in [0, 5] { assert!(says_so(&n, &b[..b.len() * part / 100]), "{n} opens with {part} %"); }
            // Half a file may hold a whole solid. It is shown, and never without the sentence.
            let half = &b[..b.len() / 2];
            assert!(says_so(&n, half) || of(half).is_some(), "{n} opens with one half and does not say so");
            // here all solids may be there already
            says_so(&n, &b[..b.len() * 9 / 10]);
        }
    }
    #[test]
    fn something_else_is_not_damaged() { assert_eq!(crate::open(b"a letter to a friend", "x").err().unwrap().0, "This is no file of a CAD program that is known here."); }
    #[test]
    fn a_file_with_a_hole_says_so() {
        let mut stopped = 0;
        for (n, mut b) in samples() {
            let at = b.len() / 3;
            b[at..at + 300].fill(0);
            stopped += usize::from(says_so(&n, &b));
        }
        assert!(stopped > 0);
    }
}

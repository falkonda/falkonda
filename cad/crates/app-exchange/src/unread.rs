//! The blocks that a SolidWorks file is made of, and splines in its sketches that the reader of the format does not know the head of. Behind their two marks of -1000
//! stands a word that is 9, 11, 13 or 15 for the reader. On splines with a list of points that were pulled by hand (gears made
//! by a drawing tool have such) it is 1, and all that follows is laid out the same. So the word is changed before the file is read.
use crate::MARK;
use flate2::{Compression, bufread::DeflateDecoder, write::DeflateEncoder};
use std::borrow::Cow;
use std::io::{Read, Write};

/// Of a block: its mark, its kind, a check sum, the lengths of what is packed, unpacked and of the name.
const HEAD: usize = 26;
/// The steps with their sketches. Its name is kept with the halves of each byte changed over.
const STEPS: &str = ecad_say::code("ResolvedFeatures");

/// Two numbers of -1000, eight empty bytes, and the word.
const WORD: [u8; 28] = { let mut w = [0; 28]; let mut i = 0; while i < 16 { w[i + 5] = 0x40; w[i + 6] = 0x8f; w[i + 7] = 0xc0; i += 8; } w[24] = 1; w };

/// One block of a file: where it begins and ends, its name as it is kept, what is packed in it, and how long that is unpacked.
pub struct Block<'a> { from: usize, to: usize, name: &'a [u8], packed: &'a [u8], size: usize }
impl Block<'_> {
    pub fn name(&self) -> String { String::from_utf8_lossy(&self.name.iter().map(|b| b.rotate_left(4)).collect::<Vec<_>>()).into_owned() }
    /// `None` if it is not packed the way it says.
    pub fn open(&self) -> Option<Vec<u8>> { unpacked(self.packed, self.size) }
}
pub fn unpacked(packed: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut raw = vec![];
    DeflateDecoder::new(packed).take(size as u64 + 1).read_to_end(&mut raw).ok()?;
    (raw.len() == size).then_some(raw)
}
/// All blocks of a file, one after the other.
pub fn blocks(bytes: &[u8]) -> impl Iterator<Item = Block<'_>> {
    let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize);
    let mut at = 0;
    std::iter::from_fn(move || loop {
        let from = at + bytes.get(at..)?.iter().position(|b| *b == MARK[0])?;
        at = from + 1;
        if !bytes[from..].starts_with(&MARK) { continue; }
        let (packed, size, name) = (word(from + 14)?, word(from + 18)?, word(from + 22)?);
        let start = from.saturating_add(HEAD).saturating_add(name);
        let to = start.saturating_add(packed);
        let (Some(name), Some(data)) = (bytes.get(from + HEAD..start), bytes.get(start..to)) else { continue };
        if packed == 0 || name.len() > 1024 { continue; }
        let block = Block { from, to, name, packed: data, size };
        // What was cut from an older state of the file is left between the blocks. It must not cover a block that begins inside it.
        if data.windows(MARK.len()).any(|w| w == MARK) && block.open().is_none() { continue; }
        at = to;
        return Some(block);
    })
}

/// The same file with these words changed.
pub fn known(bytes: &[u8]) -> Cow<'_, [u8]> {
    let (mut out, mut done) = (vec![], 0);
    for b in blocks(bytes).filter(|b| b.name().contains(STEPS)) {
        let Some(mut raw) = b.open() else { continue };
        let all: Vec<usize> = (0..raw.len().saturating_sub(WORD.len())).filter(|i| raw[*i + 5] == WORD[5] && raw[*i..].starts_with(&WORD)).collect();
        if all.is_empty() { continue; }
        for i in all { raw[i + 24] = 9; }
        let mut z = DeflateEncoder::new(vec![], Compression::fast());
        let Some(z) = z.write_all(&raw).ok().and_then(|()| z.finish().ok()) else { continue };
        let mut sum = flate2::Crc::new();
        sum.update(&raw);
        out.extend_from_slice(&bytes[done..b.from + 10]);
        for n in [sum.sum(), z.len() as u32, b.size as u32, b.name.len() as u32] { out.extend_from_slice(&n.to_le_bytes()); }
        out.extend_from_slice(b.name);
        out.extend_from_slice(&z);
        done = b.to;
    }
    if done == 0 { return Cow::Borrowed(bytes); }
    out.extend_from_slice(&bytes[done..]);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(name: &str, raw: &[u8]) -> Vec<u8> {
        let mut z = DeflateEncoder::new(vec![], Compression::fast());
        z.write_all(raw).unwrap();
        let z = z.finish().unwrap();
        let mut b = MARK.to_vec();
        for n in [7, 0, z.len() as u32, raw.len() as u32, name.len() as u32] { b.extend(n.to_le_bytes()); }
        b.extend(name.bytes().map(|b| b.rotate_left(4)));
        b.extend(z);
        b
    }

    #[test]
    fn only_the_word_of_a_spline_is_changed() {
        let mut raw = vec![3; 40];
        raw.extend((-1000f64).to_le_bytes());
        raw.extend((-1000f64).to_le_bytes());
        raw.extend([0; 8]);
        raw.extend([1, 0, 0, 0, 5, 5]);
        let mut want = raw.clone();
        want[64] = 9;
        let file = |steps: &[u8]| [b"head".to_vec(), block("Contents/Config-0-ResolvedFeatures", steps), block("Contents/Other", &raw), b"tail".to_vec()].concat();
        let (got, all) = (known(&file(&raw)).into_owned(), file(&want));
        assert_eq!(got.len(), all.len());
        // The check sum is new, and so the other block, which says the same word, is as it was.
        assert_eq!(known(&got).as_ref(), got);
        let start = 4 + HEAD + "Contents/Config-0-ResolvedFeatures".len();
        let mut back = vec![];
        DeflateDecoder::new(&got[start..]).read_to_end(&mut back).unwrap();
        assert_eq!(back, want);
        assert!(matches!(known(&file(&[1, 2, 3])), Cow::Borrowed(_)));
    }

    /// The head of a block of an older state, which says it goes on far into the next one.
    #[test]
    fn a_left_over_head_covers_nothing() {
        let mut old = block("Contents/Old", &[7; 400]);
        old[14..18].copy_from_slice(&60u32.to_le_bytes());
        old.truncate(HEAD + 14);
        let file = [old, block("MeshData/One", &[1, 2, 3]), b"tail".repeat(20)].concat();
        assert_eq!(blocks(&file).map(|b| b.name()).collect::<Vec<_>>(), ["MeshData/One"]);
    }
}

//! Which letters the bytes of a file are. P-CAD writes those of Windows, and most of the files that
//! people have are Russian.

/// Cyrillic letters of Windows from 0x80 to 0xBF. The others follow each other.
const LOW: &str = "ЂЃ‚ѓ„…†‡€‰Љ‹ЊЌЋЏђ‘’“”•–—\u{98}™љ›њќћџ\u{a0}ЎўЈ¤Ґ¦§Ё©Є«¬\u{ad}®Ї°±Ііґµ¶·ё№є»јЅѕї";

/// The text of a file.
pub fn text(data: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(data) {
        return text.to_owned();
    }
    if !is_cyrillic(data) {
        return ecad_import::letters::latin(data);
    }
    let low: Vec<char> = LOW.chars().collect();
    let letter = |b: &u8| match *b {
        b @ 0..=0x7f => b as char,
        b @ 0x80..=0xbf => low[usize::from(b) - 0x80],
        b => char::from_u32(0x410 + u32::from(b) - 0xc0).unwrap_or('?'),
    };
    data.iter().map(letter).collect()
}

/// Letters with accents stand between plain ones, Cyrillic ones beside each other.
fn is_cyrillic(data: &[u8]) -> bool {
    let (mut beside, mut alone) = (0, 0);
    for run in data.split(|b| *b < 0xc0).filter(|r| !r.is_empty()) {
        if run.len() > 1 { beside += run.len() } else { alone += 1 }
    }
    beside > alone
}

//! Texts from before everybody used UTF-8.

/// A letter of Windows' Western code page, which programs write where they do not say more.
pub fn windows_letter(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9f => HIGH[b as usize - 0x80],
        _ => b as char,
    }
}

pub fn latin(bytes: &[u8]) -> String {
    bytes.iter().map(|b| windows_letter(*b)).collect()
}

/// Cyrillic letters of Windows from 0x80 to 0xBF. The others follow each other.
const LOW: &str = "ЂЃ‚ѓ„…†‡€‰Љ‹ЊЌЋЏђ‘’“”•–—\u{98}™љ›њќћџ\u{a0}ЎўЈ¤Ґ¦§Ё©Є«¬\u{ad}®Ї°±Ііґµ¶·ё№є»јЅѕї";

/// A text in the Cyrillic code page of Windows.
pub fn cyrillic(bytes: &[u8]) -> String {
    let low: Vec<char> = LOW.chars().collect();
    let letter = |b: &u8| match *b {
        b @ 0..=0x7f => b as char,
        b @ 0x80..=0xbf => low[usize::from(b) - 0x80],
        b => char::from_u32(0x410 + u32::from(b) - 0xc0).unwrap_or('?'),
    };
    bytes.iter().map(letter).collect()
}

/// Whether the letters of a file are more likely Cyrillic than Western. Letters with accents stand
/// between plain ones, Cyrillic ones beside each other.
pub fn is_cyrillic(bytes: &[u8]) -> bool {
    let (mut beside, mut alone) = (0, 0);
    for run in bytes.split(|b| *b < 0xc0).filter(|r| !r.is_empty()) {
        if run.len() > 1 { beside += run.len() } else { alone += 1 }
    }
    beside > alone
}

/// A text of either kind.
pub fn decoded(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => latin(bytes),
    }
}

/// Altium and OrCAD put a backslash behind each letter that has a bar over it. KiCad writes
/// `~{...}` around them.
pub fn overbars(s: &str) -> String {
    let mut out = String::new();
    let mut barred = String::new();
    let mut letters = s.chars().peekable();
    while let Some(c) = letters.next() {
        if c == '\\' {
            continue;
        }
        if letters.peek() == Some(&'\\') {
            barred.push(c);
            continue;
        }
        if !barred.is_empty() {
            out += &format!("~{{{barred}}}");
            barred.clear();
        }
        out.push(c);
    }
    if !barred.is_empty() {
        out += &format!("~{{{barred}}}");
    }
    out
}

/// The name of a net. A slash would start a new sheet in KiCad's names.
pub fn net(s: &str) -> String {
    let name = if s.contains('\\') { overbars(s) } else { s.to_owned() };
    name.trim().replace('/', "{slash}")
}

/// Text that must not be taken for one with variables.
pub fn plain(s: &str) -> String {
    s.replace("${", "\\${").replace("@{", "\\@{")
}

/// The name of a pin. A single backslash in front puts a bar over all of it.
pub fn pin(s: &str) -> String {
    match s.strip_prefix('\\') {
        Some(name) if !name.is_empty() && !name.contains('\\') => format!("~{{{name}}}"),
        _ => overbars(s),
    }
}

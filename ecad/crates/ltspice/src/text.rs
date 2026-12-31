//! How LTspice writes letters, numbers and places of texts.

use ecad_geom::{HAlign, Nm, Pt, VAlign, pt};
use ecad_import::letters::{decoded, plain};
use ecad_import::schematic::{Mirror, Text, TextStyle, Turn, Way};

/// 16 units of LTspice, the step between its pins, are 1.27 mm here.
const UNIT: f64 = 79_375.0;

pub fn length(v: i32) -> Nm {
    (f64::from(v) * UNIT / 100.0).round() as Nm * 100
}

pub fn place(p: Pt) -> Pt {
    pt(length(p.x), length(p.y))
}

/// A file as text. It can be in the letters of Windows, in UTF-8 or in UTF-16.
pub fn read(data: &[u8]) -> String {
    let wide = |data: &[u8], of: fn([u8; 2]) -> u16| {
        let all: Vec<u16> = data.chunks_exact(2).map(|c| of([c[0], c[1]])).collect();
        String::from_utf16_lossy(&all)
    };
    match data {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [a, 0, b, 0, ..] if *a != 0 && *b != 0 => wide(data, u16::from_le_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => decoded(rest),
        _ => decoded(data),
    }
}

/// Where a text is beside its place, as LTspice calls it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub vertical: bool,
    pub h: HAlign,
    pub v: VAlign,
    pub hidden: bool,
}

impl Stand {
    pub fn read(word: &str) -> Stand {
        let word = word.to_ascii_lowercase();
        let (vertical, side) = match word.strip_prefix('v') {
            Some(side) => (true, side),
            None => (false, word.as_str()),
        };
        let (h, v) = match side {
            "left" => (HAlign::Left, VAlign::Center),
            "right" => (HAlign::Right, VAlign::Center),
            "bottom" => (HAlign::Center, VAlign::Bottom),
            "top" => (HAlign::Center, VAlign::Top),
            _ => (HAlign::Center, VAlign::Center),
        };
        Stand { vertical, h, v, hidden: side == "invisible" || side == "none" }
    }
}

/// The height of letters by their number in LTspice.
pub fn size(number: i32) -> Nm {
    const MILS: [i32; 8] = [30, 36, 42, 50, 60, 72, 88, 108];
    MILS[number.clamp(0, 7) as usize] * 25_400
}

/// `R90`, `M180` and so on. Things are turned with the clock first and then mirrored from left to
/// right.
pub fn turn(word: &str) -> Turn {
    let degrees: i32 = word.get(1..).and_then(|d| d.parse().ok()).unwrap_or(0);
    let own = Turn::new((-degrees).rem_euclid(360) / 90 * 90, None);
    match word.starts_with(['M', 'm']) {
        true => own.then(Turn::new(0, Some(Mirror::LeftRight))),
        false => own,
    }
}

/// A text at a place in something that is turned. LTspice shows no text upside down or mirrored.
pub fn text(words: &str, at: Pt, stand: Stand, number: i32, turn: Turn) -> Text {
    let own = |p: Pt| if stand.vertical { pt(p.y, -p.x) } else { p };
    let along = Way::of(turn.apply(own(pt(1, 0))));
    let up = Way::of(turn.apply(own(pt(0, -1))));
    let (vertical, ahead) = (along.is_vertical(), matches!(along, Way::Right | Way::Up));
    let above = up == if vertical { Way::Left } else { Way::Up };
    let h_align = if ahead { stand.h } else { [HAlign::Right, HAlign::Center, HAlign::Left][stand.h as usize] };
    let v_align = if above { stand.v } else { [VAlign::Bottom, VAlign::Center, VAlign::Top][stand.v as usize] };
    let style = TextStyle { size: pt(size(number), size(number)), h_align, v_align, ..TextStyle::default() };
    let mut out = Text { text: words.to_owned(), at: place(at), vertical, style };
    if out.text.contains('\n') && out.style.v_align == VAlign::Center {
        // Its first line is where the text is.
        let half = size(number) / 2;
        out.at += if vertical { pt(-half, 0) } else { pt(0, -half) };
        out.style.v_align = VAlign::Top;
    }
    out
}

/// Words that a person wrote, with their lines.
pub fn lines(s: &str) -> String {
    let mut out = String::new();
    let mut letters = s.chars().peekable();
    while let Some(c) = letters.next() {
        match (c, letters.peek()) {
            ('\\', Some('n')) => {
                letters.next();
                out.push('\n');
            }
            ('\\', Some('\\')) => {
                letters.next();
                out.push('\\');
            }
            _ => out.push(c),
        }
    }
    out
}

/// The same for a page, where `${...}` would have a meaning.
pub fn shown(s: &str) -> String {
    plain(s)
}

/// Values for SPICE without the letter that LTspice shows for micro.
pub fn micro(s: &str) -> String {
    s.replace(['µ', 'μ'], "u")
}

/// A number as LTspice reads it: `10Meg`, `4k7`, `100n`, `1µF`. What follows the prefix is a unit.
pub fn number(s: &str) -> Option<f64> {
    let s = s.trim();
    let end = digits(s)?;
    let value: f64 = s[..end].parse().ok()?;
    let rest = &s[end..];
    let lower = rest.to_lowercase();
    if !lower.chars().all(|c| c.is_alphanumeric() || matches!(c, 'Ω' | 'ω')) {
        return None;
    }
    let (power, used) = match lower.chars().next() {
        None => (0, 0),
        _ if lower.starts_with("meg") => (6, 3),
        _ if lower.starts_with("mil") => return None,
        Some('t') => (12, 1),
        Some('g') => (9, 1),
        Some('k') => (3, 1),
        Some('m') => (-3, 1),
        Some('u' | 'µ' | 'μ') => (-6, 1),
        Some('n') => (-9, 1),
        Some('p') => (-12, 1),
        Some('f') => (-15, 1),
        Some(_) => (0, 0),
    };
    let after: String = lower.chars().skip(used).collect();
    // `4k7`
    let more = after.chars().take_while(char::is_ascii_digit).collect::<String>();
    let value = match more.is_empty() {
        true => value,
        false if used == 0 || s[..end].contains(['.', 'e', 'E']) => return None,
        false => format!("{}.{more}", &s[..end]).parse().ok()?,
    };
    Some(value * 10f64.powi(power))
}

/// How many letters at the start are a plain number.
fn digits(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let run = |from: usize| bytes[from..].iter().take_while(|b| b.is_ascii_digit()).count();
    let sign = usize::from(s.starts_with(['+', '-']));
    let whole = run(sign);
    let mut end = sign + whole;
    if bytes.get(end) == Some(&b'.') {
        let part = run(end + 1);
        if whole + part == 0 {
            return None;
        }
        end += 1 + part;
    } else if whole == 0 {
        return None;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let count = bytes.get(end + 1 + sign..).map_or(0, |_| run(end + 1 + sign));
        if count > 0 {
            end += 1 + sign + count;
        }
    }
    Some(end)
}

/// A number with the prefixes that people use for parts: `10M` is ten million here.
pub fn value(v: f64) -> String {
    const PREFIXES: [(i32, &str); 9] =
        [(12, "T"), (9, "G"), (6, "M"), (3, "k"), (0, ""), (-3, "m"), (-6, "u"), (-9, "n"), (-12, "p")];
    if v == 0.0 {
        return "0".to_owned();
    }
    let size = v.abs() * (1.0 + 1e-9);
    let (power, letter) = PREFIXES.into_iter().find(|(p, _)| size >= 10f64.powi(*p)).unwrap_or((-15, "f"));
    let text = format!("{:.6}", v / 10f64.powi(power));
    format!("{}{letter}", text.trim_end_matches('0').trim_end_matches('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        for (text, wanted) in [("10Meg", 1e7), ("4k7", 4700.0), ("10M", 0.01), ("1µF", 1e-6), (".1", 0.1), ("2.2e-6", 2.2e-6), ("1F", 1e-15), ("50V", 50.0), ("-3", -3.0)] {
            let found = number(text).unwrap();
            assert!((found - wanted).abs() <= wanted.abs() * 1e-9, "{text} {found}");
        }
        for text in ["{R}", "", "PULSE(0 1)", "1 2", "R", "1.5k3"] {
            assert_eq!(number(text), None, "{text}");
        }
        assert_eq!([1e7, 0.01, 4700.0, 1e-6, 0.0, 2.2e-15].map(value), ["10M", "10m", "4.7k", "1u", "0", "2.2f"]);
    }

    #[test]
    fn letters() {
        assert_eq!(read(b"1\xb5"), "1µ");
        assert_eq!(read("1µ".as_bytes()), "1µ");
        assert_eq!(read(b"V\0e\0r\0"), "Ver");
        assert_eq!(lines(r"a\nb\\nc"), "a\nb\\nc");
    }

    #[test]
    fn turned_texts() {
        // Beside a resistor that lies, LTspice writes upright texts, which are level then.
        let t = text("R1", pt(0, 56), Stand::read("VBottom"), 2, turn("R90"));
        assert!(!t.vertical);
        assert_eq!((t.style.h_align, t.style.v_align), (HAlign::Center, VAlign::Bottom));
        assert_eq!(turn("R90").apply(pt(16, 96)), pt(-96, 16));
        assert_eq!(turn("M90").apply(pt(16, 96)), pt(96, 16));
        assert_eq!(turn("M0").apply(pt(16, 96)), pt(-16, 96));
    }
}

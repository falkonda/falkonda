//! The colours of wires, by the letters of IEC 60757, and which wire gets which: ground is black and a supply red, as
//! people expect, and no two signals of a cable look alike.

use crate::member::Net;
use ecad_roles::NetKind;
use std::fmt;

/// Letters, the name, and how it looks.
const ALL: [(&str, &str, [f32; 3]); 22] = [
    ("BK", "black", [0.07, 0.07, 0.08]),
    ("RD", "red", [0.80, 0.12, 0.10]),
    ("YE", "yellow", [0.93, 0.78, 0.16]),
    ("GN", "green", [0.20, 0.58, 0.33]),
    ("BU", "blue", [0.20, 0.42, 0.75]),
    ("WH", "white", [0.90, 0.90, 0.88]),
    ("OG", "orange", [0.88, 0.47, 0.14]),
    ("VT", "violet", [0.50, 0.34, 0.62]),
    ("BN", "brown", [0.42, 0.26, 0.15]),
    ("GY", "grey", [0.55, 0.56, 0.58]),
    ("PK", "pink", [0.92, 0.60, 0.68]),
    ("TQ", "turquoise", [0.20, 0.68, 0.68]),
    // From here on those that are only read: nobody picks them here, but wires of others have them.
    ("LB", "light blue", [0.55, 0.78, 0.93]),
    ("OL", "olive", [0.44, 0.48, 0.12]),
    ("BG", "beige", [0.81, 0.71, 0.45]),
    ("IV", "ivory", [0.96, 0.94, 0.82]),
    ("SL", "slate", [0.44, 0.50, 0.56]),
    ("CU", "copper", [0.84, 0.47, 0.37]),
    ("SN", "tin", [0.67, 0.67, 0.67]),
    ("SR", "silver", [0.52, 0.53, 0.55]),
    ("GD", "gold", [0.85, 0.68, 0.30]),
    // Nobody said one.
    ("", "any colour", [0.55, 0.56, 0.58]),
];
/// So many of them are offered.
const PLAIN: u8 = 12;
const BLACK: u8 = 0;
const RED: u8 = 1;
const GREEN: u8 = 3;
const YELLOW: u8 = 2;

/// One colour, or one with a stripe of another.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Color {
    base: u8,
    stripe: Option<u8>,
    /// Bought cables with more than 44 wires have a second one. Nobody gets such a wire here.
    second: Option<u8>,
}

impl Color {
    /// For a wire whose colour nobody has said.
    pub const ANY: Color = Color { base: ALL.len() as u8 - 1, stripe: None, second: None };

    /// The plain ones.
    pub fn all() -> impl Iterator<Item = Color> {
        (0..PLAIN).map(|base| Color { base, stripe: None, second: None })
    }

    /// `RD`, `WHBK` for white with a black stripe, or the name in words.
    pub fn parse(text: &str) -> Option<Color> {
        let text = text.trim();
        let one = |t: &str| ALL[..ALL.len() - 1].iter().position(|c| c.0.eq_ignore_ascii_case(t) || c.1.eq_ignore_ascii_case(t)).map(|i| i as u8);
        if let Some(base) = one(text) {
            return Some(Color { base, stripe: None, second: None });
        }
        if text.len() == 6 && text.is_ascii() {
            let [base, a, b] = [one(&text[..2])?, one(&text[2..4])?, one(&text[4..])?];
            return Some(Color { base, stripe: Some(a), second: Some(b) });
        }
        let halves = text.split_once(['/', '-', '+']).or_else(|| (text.len() == 4).then(|| text.split_at_checked(2)).flatten());
        let (a, b) = halves?;
        let (base, stripe) = (one(a.trim())?, one(b.trim())?);
        Some(Color { base, stripe: (base != stripe).then_some(stripe), second: None })
    }

    pub fn code(self) -> String {
        let of = |i: u8| ALL[i as usize].0;
        [Some(self.base), self.stripe, self.second].into_iter().flatten().map(of).collect()
    }

    /// `white with black`.
    pub fn name(self) -> String {
        let of = |i: u8| ALL[i as usize].1;
        let more: Vec<&str> = [self.stripe, self.second].into_iter().flatten().map(of).collect();
        if more.is_empty() { of(self.base).to_owned() } else { format!("{} with {}", of(self.base), more.join(" and ")) }
    }

    /// How it looks, and its stripe.
    pub fn looks(self) -> ([f32; 3], Option<[f32; 3]>) {
        let of = |i: u8| ALL[i as usize].2;
        (of(self.base), self.stripe.map(of))
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.code())
    }
}

/// Protective earth, which has green and yellow for itself alone.
fn is_earth(net: &Net) -> bool {
    let name = net.own_name().unwrap_or_default().to_uppercase();
    ["PE", "EARTH", "PROTECTIVE_EARTH"].contains(&name.as_str())
}

/// The first of these colours that is free, then those with stripes.
fn next(bases: &[u8], stripes: &[u8], used: &[Color]) -> Color {
    let plain = bases.iter().map(|b| Color { base: *b, stripe: None, second: None });
    // Green with yellow would be taken for protective earth.
    let is_fine = |c: &Color| c.stripe != Some(c.base) && ![(GREEN, Some(YELLOW)), (YELLOW, Some(GREEN))].contains(&(c.base, c.stripe));
    let striped = stripes.iter().flat_map(|s| bases.iter().map(|b| Color { base: *b, stripe: Some(*s), second: None })).filter(is_fine);
    plain.chain(striped).find(|c| !used.contains(c)).unwrap_or(Color { base: bases[0], stripe: None, second: None })
}

/// Another colour for a wire that is like this net, that none of these has.
pub(crate) fn fitting(net: Option<&Net>, used: &[Color]) -> Color {
    match net.map(|n| n.kind) {
        _ if net.is_some_and(is_earth) => Color { base: GREEN, stripe: Some(YELLOW), second: None },
        Some(NetKind::Ground) => next(&[BLACK], &[5, 4, 8, 9], used),
        Some(NetKind::Supply) => next(&[RED, 6], &[BLACK, 5, 4], used),
        _ => next(&[2, 3, 4, 5, 7, 8, 9, 10, 11, 6], &[BLACK, RED, 4, 5], used),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_the_usual_letters() {
        for (text, code, name) in [("rd", "RD", "red"), ("white", "WH", "white"), ("WHBK", "WHBK", "white with black"), ("green/yellow", "GNYE", "green with yellow"), ("BKBK", "BK", "black"), ("WHBNBK", "WHBNBK", "white with brown and black")] {
            let c = Color::parse(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!((c.code().as_str(), c.name().as_str()), (code, name));
            assert_eq!(Color::parse(&c.code()), Some(c));
        }
        assert!(Color::parse("ruby").is_none() && Color::parse("").is_none() && Color::parse("é1é").is_none());
    }

    #[test]
    fn no_two_signals_look_alike() {
        let mut used = Vec::new();
        for _ in 0..40 {
            let c = fitting(None, &used);
            assert!(!used.contains(&c), "{c} after {}", used.len());
            assert!(!["GNYE", "YEGN", "BK", "RD"].contains(&c.code().as_str()));
            used.push(c);
        }
    }
}

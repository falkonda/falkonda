//! Letters of one stroke in the proportions of ISO 3098, for the paper as well as for the screen.

use crate::tools::Map;
use kern_math::Vec2;
use std::sync::OnceLock;

/// Ten units high, from 0 at the top of a capital to 10 at the line it stands on.
struct Glyph { w: f64, lines: Vec<Vec<Vec2>> }

const GAP: f64 = 2.3;
const SPACE: f64 = 4.2;
/// A letter nobody drew is a box, so that one sees that something is missing.
const LOST: char = '\u{0}';

fn table() -> &'static Map<char, Glyph> {
    static T: OnceLock<Map<char, Glyph>> = OnceLock::new();
    T.get_or_init(|| {
        let mut by = Map::default();
        for l in include_str!("letters.txt").lines().filter(|l| !l.is_empty() && !l.starts_with("# ")) {
            let mut c = l.chars();
            let Some(k) = c.next() else { continue };
            if let Some((w, d)) = c.as_str().trim_start().split_once(' ') { by.insert(k, Glyph { w: w.parse().unwrap_or(0.0), lines: path(d) }); }
        }
        for (list, mark) in ACCENTS {
            for pair in list.split(' ') {
                let mut c = pair.chars();
                let (Some(k), Some(base)) = (c.next(), c.next()) else { continue };
                let Some(b) = by.get(&base) else { continue };
                let below = mark == '¸' || mark == '˛';
                let (x, y) = (if mark == '˛' { b.w * 0.85 } else { b.w * 0.5 }, if below || base.is_lowercase() { 0.0 } else { -3.0 });
                let mut lines = b.lines.clone();
                lines.extend(path(accent(mark)).into_iter().map(|l| l.into_iter().map(|p| p + Vec2::new(x, y)).collect()));
                let w = b.w;
                by.insert(k, Glyph { w, lines });
            }
        }
        by.insert(LOST, Glyph { w: 5.0, lines: path("M0 0H5V10H0zM0 0 5 10") });
        by
    })
}

/// Letters that are made of another one and a mark, by the mark.
const ACCENTS: [(&str, char); 12] = [
    ("àa èe ìı òo ùu ÀA ÈE ÌI ÒO ÙU", '`'), ("áa ée íı óo úu ýy ćc ńn śs źz ÁA ÉE ÍI ÓO ÚU ÝY ĆC ŃN ŚS ŹZ", '´'),
    ("âa êe îı ôo ûu ÂA ÊE ÎI ÔO ÛU", 'ˆ'), ("ãa õo ñn ÃA ÕO ÑN", '~'), ("äa ëe ïı öo üu ÿy ÄA ËE ÏI ÖO ÜU ŸY", '¨'),
    ("åa ůu ÅA ŮU", '˚'), ("çc şs ÇC ŞS", '¸'), ("ąa ęe ĄA ĘE", '˛'), ("čc ďd ěe ňn řr šs ťt žz ČC ĎD ĚE ŇN ŘR ŠS ŤT ŽZ", 'ˇ'),
    ("āa ēe īı ōo ūu ĀA ĒE ĪI ŌO ŪU", '¯'), ("ăa ğg ĂA ĞG", '˘'), ("őo űu ŐO ŰU", '˝'),
];
/// Drawn over a small letter, about its middle.
fn accent(c: char) -> &'static str {
    match c {
        '`' => "M-1.3 -.3 .4 1.5", '´' => "M1.3 -.3 -.4 1.5", 'ˆ' => "M-1.4 1.5 0 -.2 1.4 1.5", 'ˇ' => "M-1.4 -.2 0 1.5 1.4 -.2",
        '~' => "M-1.8 1.4C-1.3 .4 -.7 .3 0 .8S1.3 1.3 1.8 .3", '¨' => "M-1.35 .4H-.85V.9H-1.35zM.85 .4H1.35V.9H.85z", '˚' => "M0 -.9A1.1 1.1 0 1 1 0 1.3 1.1 1.1 0 1 1 0 -.9",
        '¸' => "M.2 10V11C1 11 1.4 11.5 1.4 12.1S.8 13.2 -.8 13", '˛' => "M0 10C-1 10.700 -1.300 11.500 -1.200 12.300 -1.100 13.100 -.3 13.300 .5 12.900",
        '¯' => "M-1.6 .7H1.6", '˘' => "M-1.4 -.2C-1.2 .9 -.7 1.300 0 1.300S1.200 .9 1.400 -.2", _ => "M-.9 1.5 .1 -.3M.9 1.5 1.900 -.3",
    }
}

/// The lines of a path as SVG writes it, curves as short pieces.
fn path(d: &str) -> Vec<Vec<Vec2>> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut out: Vec<Vec<Vec2>> = vec![];
    let (mut c, mut at, mut last) = (b'M', Vec2::ZERO, Vec2::ZERO);
    let number = |i: &mut usize| -> Option<f64> {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') { *i += 1; }
        let from = *i;
        if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') { *i += 1; }
        let mut dot = false;
        while *i < b.len() && (b[*i].is_ascii_digit() || (b[*i] == b'.' && !dot)) { dot |= b[*i] == b'.'; *i += 1; }
        d.get(from..*i)?.parse().ok()
    };
    loop {
        while i < b.len() && (b[i] == b' ' || b[i] == b',') { i += 1; }
        if i >= b.len() { return out; }
        if b[i].is_ascii_alphabetic() { c = b[i]; i += 1; }
        if c == b'z' || c == b'Z' { if let Some(l) = out.last_mut() { l.push(l[0]); at = l[0]; } c = b'M'; continue; }
        let mut n = [0.0; 7];
        let many = match c { b'H' | b'V' => 1, b'C' => 6, b'S' => 4, b'A' => 7, _ => 2 };
        for v in n.iter_mut().take(many) { let Some(x) = number(&mut i) else { return out }; *v = x; }
        let p = |k: usize| Vec2::new(n[k], n[k + 1]);
        if c == b'M' { at = p(0); last = at; out.push(vec![at]); c = b'L'; continue; }
        let Some(line) = out.last_mut() else { return out };
        let mut smooth = at;
        match c {
            b'H' => { at.x = n[0]; line.push(at); }
            b'V' => { at.y = n[0]; line.push(at); }
            b'C' | b'S' => {
                let (p1, p2, p3) = if c == b'C' { (p(0), p(2), p(4)) } else { (at * 2.0 - last, p(0), p(2)) };
                let steps = ((at.dist(p1) + p1.dist(p2) + p2.dist(p3)) * 1.4).ceil().clamp(4.0, 24.0) as usize;
                for k in 1..=steps { let t = k as f64 / steps as f64; let u = 1.0 - t; line.push(at * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t)); }
                (at, smooth) = (p3, p2);
            }
            b'A' => {
                // an upright ellipse from here to there, the short or the long way around
                let (r, end) = (Vec2::new(n[0], n[1]), p(5));
                let (x, y) = (Vec2::new(at.x / r.x, at.y / r.y), Vec2::new(end.x / r.x, end.y / r.y));
                let half = (y - x) * 0.5;
                let h = (1.0 - half.norm2()).max(0.0).sqrt();
                let side = if (n[3] != 0.0) == (n[4] != 0.0) { -h } else { h };
                let m = (x + y) * 0.5 + half.normalized().unwrap_or(Vec2::new(1.0, 0.0)).perp() * side;
                let (a, e) = ((x - m).y.atan2((x - m).x), (y - m).y.atan2((y - m).x));
                let sweep = if n[4] != 0.0 { let s = (e - a).rem_euclid(std::f64::consts::TAU); if s < 1e-9 { std::f64::consts::TAU } else { s } } else { -((a - e).rem_euclid(std::f64::consts::TAU)) };
                let steps = (sweep.abs() * r.x.max(r.y).max(1.0) * 1.6).ceil().clamp(6.0, 40.0) as usize;
                for k in 1..=steps { let t = a + sweep * k as f64 / steps as f64; line.push(Vec2::new((m.x + t.cos()) * r.x, (m.y + t.sin()) * r.y)); }
                at = end;
            }
            _ => { at = p(0); line.push(at); }
        }
        last = smooth;
        if !matches!(c, b'C' | b'S') { last = at; }
    }
}

/// Pairs that would leave a hole between them stand closer. Figures are never moved.
fn closer(a: char, b: char) -> f64 {
    const ROUND: &str = "acdegoqs";
    const PAIRS: [(&str, &str, f64); 17] = [
        ("VWY", ROUND, -1.5), ("VWY", "mnpruvwxyz", -1.0), ("T", ROUND, -1.7), ("T", "mnpruvwxyz", -1.3), ("VWYT", "A", -1.6), ("A", "VWYT", -1.6), ("A", "vwy", -0.7), ("L", "VWYT", -1.8), ("L", "vwy", -0.8),
        ("PF", ROUND, -0.8), ("PF", "A", -1.5), ("K", "acdegoqsvwy", -0.7), ("f", ROUND, -0.45), ("r", ROUND, -0.4), ("vwy", ROUND, -0.45), ("acegopbs", "vwy", -0.4), ("k", ROUND, -0.45),
    ];
    if !a.is_ascii_alphabetic() || !b.is_ascii_alphabetic() { return 0.0; }
    PAIRS.iter().find(|(p, q, _)| p.contains(a) && q.contains(b)).map_or(0.0, |p| p.2)
}

fn glyph(c: char) -> &'static Glyph {
    let t = table();
    let c = match c { 'µ' => 'μ', '‐' | '‑' => '-', '´' => '\'', c => c };
    t.get(&c).unwrap_or_else(|| &t[&LOST])
}

fn walk(text: &str, mut each: impl FnMut(f64, &'static Glyph)) -> f64 {
    let (mut x, mut last, mut any) = (0.0, ' ', false);
    for c in text.chars() {
        if c.is_whitespace() || c.is_control() { x += SPACE; last = ' '; continue; }
        let g = glyph(c);
        x += closer(last, c);
        each(x, g);
        x += g.w + GAP;
        (last, any) = (c, true);
    }
    if any { (x - GAP).max(0.0) } else { x }
}

/// Whether there is a letter for it. What has none is drawn as a crossed box.
pub fn has_letter(c: char) -> bool { c.is_whitespace() || !std::ptr::eq(glyph(c), glyph(LOST)) }

/// How wide a text is when its capitals are `h` high.
pub fn text_width(text: &str, h: f64) -> f64 { walk(text, |_, _| {}) * h / 10.0 }

/// The strokes of a text that begins at `at` on the line it stands on, on paper, where y counts down. `turn` leads counter-clockwise.
pub(crate) fn strokes(text: &str, h: f64, at: Vec2, turn: f64) -> Vec<Vec<Vec2>> {
    let (s, c) = turn.sin_cos();
    let k = h / 10.0;
    let mut out = vec![];
    walk(text, |x, g| out.extend(g.lines.iter().map(|l| l.iter().map(|p| { let (u, v) = ((p.x + x) * k, (p.y - 10.0) * k); at + Vec2::new(u * c + v * s, v * c - u * s) }).collect())));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_is_a_drawing() {
        assert!(table().len() > 250, "{}", table().len());
        for (c, g) in table() {
            assert!(g.w >= 0.0 && !g.lines.is_empty(), "{c}");
            for p in g.lines.iter().flatten() { assert!(p.is_finite() && p.x > -2.0 && p.x < g.w + 2.0 && p.y > -4.0 && p.y < 14.0, "{c} {p:?}"); }
        }
        for c in "ABCxyz0123456789⌀°±×−⌴⌵↧⌖⟂∥▱○⌭◎⌯↗ÄÖÜäöüßéàçñÅøµ€²½".chars() { assert!(has_letter(c), "{c}"); }
        assert!(!has_letter('വ'));
    }

    #[test]
    fn text_has_the_width_of_its_letters() {
        assert!((text_width("1 1A", 10.0) - (3.4 + GAP + SPACE + 3.4 + GAP + 6.6)).abs() < 1e-9);
        assert_eq!(text_width("", 3.5), 0.0);
        assert!((text_width("35", 7.0) - 2.0 * text_width("35", 3.5)).abs() < 1e-12);
        // up the paper when it is turned by a quarter
        let l = strokes("1", 10.0, Vec2::new(5.0, 5.0), std::f64::consts::FRAC_PI_2);
        let b = crate::trace::Rect::of(l.into_iter().flatten());
        assert!((b.max.y - 5.0).abs() < 0.5 && b.max.x <= 5.0 + 1e-9 && b.min.x < -4.0, "{b:?}");
    }

    #[test]
    fn arcs_close() {
        let l = path("M3 2A3 3 0 1 1 3 8 3 3 0 1 1 3 2");
        assert_eq!(l.len(), 1);
        assert!(l[0].iter().all(|p| (p.dist(Vec2::new(3.0, 5.0)) - 3.0).abs() < 1e-9), "{l:?}");
        let half = path("M0 8A4 4 0 0 1 8 8");
        assert!(half[0].iter().all(|p| p.y <= 8.0 + 1e-9) && half[0].iter().any(|p| (p.y - 4.0).abs() < 0.1));
    }
}

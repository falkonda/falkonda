//! Drafting letters: one stroke, ten units high. They can lie askew, as on the sides of the view cube.
use crate::vector::flatten;
use std::collections::HashMap;

#[derive(Default)]
pub struct Letters { by: HashMap<char, (f32, Vec<Vec<[f32; 2]>>)> }

const GAP: f32 = 2.3;
const SPACE: f32 = 4.2;

/// Pairs that would leave a hole between them stand closer. Figures are never moved.
fn closer(a: char, b: char) -> f32 {
    const ROUND: &str = "acdegoqs";
    const PAIRS: [(&str, &str, f32); 17] = [
        ("VWY", ROUND, -1.5), ("VWY", "mnpruvwxyz", -1.0), ("T", ROUND, -1.7), ("T", "mnpruvwxyz", -1.3), ("VWYT", "A", -1.6), ("A", "VWYT", -1.6), ("A", "vwy", -0.7), ("L", "VWYT", -1.8), ("L", "vwy", -0.8),
        ("PF", ROUND, -0.8), ("PF", "A", -1.5), ("K", "acdegoqsvwy", -0.7), ("f", ROUND, -0.45), ("r", ROUND, -0.4), ("vwy", ROUND, -0.45), ("acegopbs", "vwy", -0.4), ("k", ROUND, -0.45),
    ];
    if !a.is_ascii_alphabetic() || !b.is_ascii_alphabetic() { return 0.0; }
    PAIRS.iter().find(|(p, q, _)| p.contains(a) && q.contains(b)).map_or(0.0, |p| p.2)
}

impl Letters {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut by = HashMap::new();
        for l in text.lines().filter(|l| !l.is_empty() && !l.starts_with("# ")) {
            let mut c = l.chars();
            let k = c.next().ok_or("an empty line")?;
            let (w, d) = c.as_str().trim_start().split_once(' ').ok_or_else(|| format!("no path for {k}"))?;
            by.insert(k, (w.parse().map_err(|_| format!("no width for {k}"))?, flatten(d).map_err(|e| format!("{k}: {e}"))?));
        }
        Ok(Self { by })
    }
    fn of(&self, c: char) -> Option<&(f32, Vec<Vec<[f32; 2]>>)> { self.by.get(&c).or_else(|| self.by.get(&c.to_ascii_uppercase())) }
    /// Tells for every letter where it begins. Gives the width of all of them.
    fn walk<'a>(&'a self, text: &str, mut each: impl FnMut(f32, &'a [Vec<[f32; 2]>])) -> f32 {
        let (mut x, mut last, mut any) = (0.0, ' ', false);
        for c in text.chars() {
            if c == ' ' { x += SPACE; last = ' '; continue; }
            let Some((w, l)) = self.of(c) else { continue };
            x += closer(last, c);
            each(x, l);
            x += w + GAP;
            (last, any) = (c, true);
        }
        if any { (x - GAP).max(0.0) } else { x }
    }
    /// Strokes and width; y goes down from 0 at the top of a capital to 10 at the base line.
    pub fn lines(&self, text: &str) -> (Vec<Vec<[f32; 2]>>, f32) {
        let mut out = vec![];
        let w = self.walk(text, |x, l| out.extend(l.iter().map(|l| l.iter().map(|p| [p[0] + x, p[1]]).collect())));
        (out, w)
    }
    pub fn width(&self, text: &str) -> f32 { self.walk(text, |_, _| {}) }
    pub fn has(&self, c: char) -> bool { c == ' ' || self.of(c).is_some() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_stand_beside_each_other() {
        let l = Letters::parse("# made for a test\n1 3 M0 0V10\nA 6 M0 10L3 0L6 10\n").unwrap();
        let (s, w) = l.lines("1 1A");
        assert_eq!(s.len(), 3);
        assert!((w - (3.0 + GAP + SPACE + 3.0 + GAP + 6.0)).abs() < 1e-4 && l.width("1 1A") == w);
        assert!((s[1][0][0] - (3.0 + GAP + SPACE)).abs() < 1e-4);
        assert_eq!(l.width(""), 0.0);
        assert!(l.has('a') && !l.has('?'));
    }
}

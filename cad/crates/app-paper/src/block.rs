//! Words that stand together at a size: rows, frames, and limits above each other.

use crate::letters::text_width;
use kern_math::Vec2;

/// A piece of a row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Bit {
    Text(String),
    /// In a frame: exact.
    Exact(String),
    /// Small and above each other: how far up and down it may be off.
    Stack(String, String),
    /// Full letters above each other: the largest and the smallest size.
    Range(String, String),
    /// A frame with cells.
    Cells(Vec<String>),
    /// The sign for a surface, with what stands under its bar.
    Finish { text: String, machined: crate::size::Machined },
    /// The letter of a change in its triangle.
    Change(String),
}

/// Rows of words in their places: x to the right from the left end, y up from the line the lowest row stands on.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Block {
    pub w: f64,
    pub up: f64,
    /// How far something reaches below the line.
    pub low: f64,
    pub words: Vec<(Vec2, String, f64)>,
    pub lines: Vec<Vec<Vec2>>,
}

fn hangs(t: &str) -> bool { t.contains(|c| "gjpqy,;()[]{}µμçş".contains(c)) }

impl Block {
    /// `h` is how high the letters are.
    pub(crate) fn new(rows: &[Vec<Bit>], h: f64) -> Self {
        let mut out = Self::default();
        let gap = 0.42 * h;
        let mut y = 0.0;
        for row in rows.iter().rev() {
            // what the row needs above and below its own line
            let (mut x, mut up, mut low) = (0.0, h, 0.0f64);
            let mut part = Self::default();
            for (i, b) in row.iter().enumerate() {
                if i > 0 { x += gap; }
                match b {
                    Bit::Text(t) => { part.words.push((Vec2::new(x, 0.0), t.clone(), h)); x += text_width(t, h); if hangs(t) { low = low.max(0.33 * h); } }
                    Bit::Exact(t) => { let w = text_width(t, h) + 0.6 * h; part.frame(x, -0.25 * h, w, 1.5 * h); part.words.push((Vec2::new(x + 0.3 * h, 0.0), t.clone(), h)); x += w; up = up.max(1.25 * h); low = low.max(0.25 * h); }
                    Bit::Stack(a, b) => { let s = h / 1.4; for (t, y) in [(a, 0.83 * h), (b, -0.086 * h)] { part.words.push((Vec2::new(x, y), t.clone(), s)); } x += text_width(a, s).max(text_width(b, s)); up = up.max(0.83 * h + s); low = low.max(0.086 * h); }
                    Bit::Range(a, b) => { let w = text_width(a, h).max(text_width(b, h)); for (t, y) in [(a, 1.4 * h), (b, 0.0)] { part.words.push((Vec2::new(x + 0.5 * (w - text_width(t, h)), y), t.clone(), h)); } x += w; up = up.max(2.4 * h); }
                    Bit::Cells(l) => {
                        let from = x;
                        for t in l { let w = (text_width(t, h) + h).max(2.0 * h); part.words.push((Vec2::new(x + 0.5 * (w - text_width(t, h)), 0.0), t.clone(), h)); if x > from { part.lines.push(vec![Vec2::new(x, -0.5 * h), Vec2::new(x, 1.5 * h)]); } x += w; }
                        part.frame(from, -0.5 * h, x - from, 2.0 * h);
                        up = up.max(1.5 * h);
                        low = low.max(0.5 * h);
                    }
                    Bit::Change(t) => {
                        let (w, s) = (2.2 * h, 0.7 * h);
                        let s = if text_width(t, s) > 0.9 * h { s * 0.9 * h / text_width(t, s) } else { s };
                        part.lines.push([(0.0, -0.3), (2.2, -0.3), (1.1, 1.6), (0.0, -0.3)].iter().map(|(a, b)| Vec2::new(x + a * h, b * h)).collect());
                        part.words.push((Vec2::new(x + 0.5 * (w - text_width(t, s)), -0.1 * h), t.clone(), s));
                        x += w;
                        up = up.max(1.6 * h);
                        low = low.max(0.3 * h);
                    }
                    Bit::Finish { text, machined } => {
                        // the sign of ISO 21920 stands on the line with its tip, at 60 degrees
                        let k = h / 3.5;
                        let p = |a: f64, b: f64| Vec2::new(x + 2.9 * k + a * k, b * k);
                        let w = text_width(text, h);
                        part.lines.push(vec![p(-2.9, 5.0), p(0.0, 0.0), p(6.06, 10.5), Vec2::new(p(8.0, 0.0).x + w, 10.5 * k)]);
                        match machined { crate::size::Machined::Yes => part.lines.push(vec![p(-2.9, 5.0), p(2.9, 5.0)]), crate::size::Machined::No => { let c = p(0.0, 3.4); part.lines.push((0..=24).map(|i| { let t = std::f64::consts::TAU * i as f64 / 24.0; c + Vec2::new(t.cos(), t.sin()) * (1.65 * k) }).collect()); } crate::size::Machined::Any => {} }
                        part.words.push((Vec2::new(p(6.6, 0.0).x, 5.9 * k), text.clone(), h));
                        x = p(8.0, 0.0).x + w;
                        up = up.max(10.5 * k);
                    }
                }
            }
            if y > 0.0 || !out.words.is_empty() { y += low + 0.25 * h; } else { out.low = low; }
            let put = |p: Vec2| Vec2::new(p.x, p.y + y);
            out.words.extend(part.words.into_iter().map(|(p, t, h)| (put(p), t, h)));
            out.lines.extend(part.lines.into_iter().map(|l| l.into_iter().map(put).collect()));
            out.w = out.w.max(x);
            y += up + 0.25 * h;
            out.up = y - 0.25 * h;
        }
        out
    }
    fn frame(&mut self, x: f64, y: f64, w: f64, h: f64) { self.lines.push([(0.0, 0.0), (w, 0.0), (w, h), (0.0, h), (0.0, 0.0)].iter().map(|(a, b)| Vec2::new(x + a, y + b)).collect()); }
    pub(crate) fn is_empty(&self) -> bool { self.words.is_empty() && self.lines.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_stand_above_each_other() {
        let t = |s: &str| vec![Bit::Text(s.into())];
        let b = Block::new(&[t("6× ⌀5"), t("⌴ ⌀10 ↧ 5")], 3.5);
        assert_eq!((b.words[1].1.as_str(), b.words[0].0.y, b.low), ("6× ⌀5", 0.0, 0.0));
        assert!((b.words[1].0.y - 5.25).abs() < 1e-9 && (b.up - 8.75).abs() < 1e-9 && (b.w - text_width("⌴ ⌀10 ↧ 5", 3.5)).abs() < 1e-9);
        // nothing touches: frames, letters below the line, and limits
        let b = Block::new(&[vec![Bit::Text("⌀20 H7".into()), Bit::Stack("+0.021".into(), "0".into())], vec![Bit::Cells(vec!["⌖".into(), "⌀0.1".into(), "A".into()])], vec![Bit::Exact("60".into())]], 3.5);
        let y: Vec<f64> = b.words.iter().map(|w| w.0.y).collect();
        assert!(y[1] - 1.75 > 1.25 * 3.5 && b.words[4].0.y - y[1] > 1.5 * 3.5, "{y:?}");
        assert!(Block::new(&[], 3.5).is_empty());
    }
}

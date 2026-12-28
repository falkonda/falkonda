//! Icons: path strings as in SVG, turned into masks at the size they are shown.
//!
//! An icon is a list of layers divided by `|`. Each starts with a letter and holds a path on a 24 grid:
//! `i` ink, `n` new (blue), `x` gone (orange), `d` ink, dashed and faint, `e` gone, dashed;
//! `I`, `N`, `X` are the same colours filled, `S` is the stone of the logo, filled: its colour is the same in every theme.
use crate::raster::{Filler, Mask, stroke};

/// What a layer means; the theme gives it its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ink { Ink, New, Gone, Faint, Stone }

#[derive(Clone, Debug)]
pub struct Layer { pub ink: Ink, pub filled: bool, dash: Option<[f32; 2]>, lines: Vec<Vec<[f32; 2]>> }

#[derive(Clone, Debug, Default)]
pub struct Icon { pub layers: Vec<Layer> }

impl Icon {
    pub fn parse(spec: &str) -> Result<Icon, String> {
        let layers = spec.split('|').map(|s| {
            let s = s.trim();
            let kind = s.chars().next().ok_or("an empty layer")?;
            let (ink, filled, dash) = match kind {
                'i' => (Ink::Ink, false, None),
                'n' => (Ink::New, false, None),
                'x' => (Ink::Gone, false, None),
                'd' => (Ink::Faint, false, Some([2.2, 2.6])),
                'e' => (Ink::Gone, false, Some([2.2, 2.4])),
                'I' => (Ink::Ink, true, None),
                'N' => (Ink::New, true, None),
                'X' => (Ink::Gone, true, None),
                'S' => (Ink::Stone, true, None),
                c => return Err(format!("unknown layer {c}")),
            };
            Ok(Layer { ink, filled, dash, lines: flatten(&s[1..])? })
        });
        Ok(Icon { layers: layers.collect::<Result<_, String>>()? })
    }
}

impl Layer {
    /// The layer in a square of `size` pixels, moved by a part of a pixel so that upright lines look sharp.
    pub fn mask(&self, size: usize, width: f32) -> Mask {
        let k = size as f32 / 24.0;
        let to = |p: &[f32; 2]| [p[0] * k, p[1] * k];
        if self.filled {
            let mut f = Filler::new(size, size);
            for l in &self.lines { for (i, p) in l.iter().enumerate() { let q = to(p); if i == 0 { f.move_to(q[0], q[1]) } else { f.line_to(q[0], q[1]) } } }
            return f.mask();
        }
        let lines: Vec<Vec<[f32; 2]>> = match self.dash { Some(d) => self.lines.iter().flat_map(|l| dashed(l, d)).collect(), None => self.lines.clone() };
        stroke(size, size, &lines.iter().map(|l| l.iter().map(to).collect()).collect::<Vec<_>>(), width)
    }
}

/// Cuts a line into dashes: `d[0]` long with gaps of `d[1]`.
pub fn dashed(l: &[[f32; 2]], d: [f32; 2]) -> Vec<Vec<[f32; 2]>> {
    let (mut out, mut on, mut left, mut cur) = (vec![], true, d[0], vec![l[0]]);
    for w in l.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        loop {
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            if len <= left { left -= len; if on { cur.push(b); } break; }
            let t = left / len;
            let m = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            if on { cur.push(m); out.push(std::mem::take(&mut cur)); } else { cur = vec![m]; }
            on = !on;
            left = if on { d[0] } else { d[1] };
            a = m;
        }
    }
    if on && cur.len() > 1 { out.push(cur); }
    out
}

/// A path string as runs of points, fine enough for icons up to 100 pixels.
pub fn flatten(d: &str) -> Result<Vec<Vec<[f32; 2]>>, String> {
    let mut t = Tokens { s: d.as_bytes(), i: 0 };
    let (mut out, mut cur): (Vec<Vec<[f32; 2]>>, Vec<[f32; 2]>) = (vec![], vec![]);
    let (mut p, mut start, mut ctrl, mut cmd) = ([0f32; 2], [0f32; 2], None::<[f32; 2]>, b' ');
    while let Some(c) = t.command(cmd) {
        cmd = c;
        let rel = c.is_ascii_lowercase();
        let base = if rel { p } else { [0.0; 2] };
        let mut before = ctrl.take();
        match c.to_ascii_uppercase() {
            b'M' => {
                if cur.len() > 1 { out.push(std::mem::take(&mut cur)); }
                p = t.point(base)?;
                start = p;
                cur = vec![p];
                cmd = if rel { b'l' } else { b'L' };
            }
            b'L' => { p = t.point(base)?; cur.push(p); }
            b'H' => { p[0] = base[0] + t.number()?; cur.push(p); }
            b'V' => { p[1] = base[1] + t.number()?; cur.push(p); }
            b'C' | b'S' => {
                let a = if c.eq_ignore_ascii_case(&b'C') { t.point(base)? } else { before.take().map_or(p, |q| [2.0 * p[0] - q[0], 2.0 * p[1] - q[1]]) };
                let (b, e) = (t.point(base)?, t.point(base)?);
                for i in 1..=14 {
                    let (k, u) = (i as f32 / 14.0, 1.0 - i as f32 / 14.0);
                    cur.push([0, 1].map(|j| u * u * u * p[j] + 3.0 * u * u * k * a[j] + 3.0 * u * k * k * b[j] + k * k * k * e[j]));
                }
                (p, ctrl) = (e, Some(b));
            }
            b'Q' => {
                let (a, e) = (t.point(base)?, t.point(base)?);
                for i in 1..=12 { let (k, u) = (i as f32 / 12.0, 1.0 - i as f32 / 12.0); cur.push([0, 1].map(|j| u * u * p[j] + 2.0 * u * k * a[j] + k * k * e[j])); }
                p = e;
            }
            b'A' => {
                let (rx, ry, turn) = (t.number()?, t.number()?, t.number()?);
                let (large, sweep) = (t.flag()?, t.flag()?);
                let e = t.point(base)?;
                arc(&mut cur, p, [rx, ry], turn, large, sweep, e);
                p = e;
            }
            b'Z' => { if cur.last() != Some(&start) { cur.push(start); } p = start; out.push(std::mem::take(&mut cur)); cur = vec![p]; }
            _ => return Err(format!("unknown path command {}", c as char)),
        }
    }
    if cur.len() > 1 { out.push(cur); }
    Ok(out)
}

/// An arc given by its ends, as SVG writes it (its appendix on implementation notes).
fn arc(out: &mut Vec<[f32; 2]>, a: [f32; 2], r: [f32; 2], turn: f32, large: bool, sweep: bool, b: [f32; 2]) {
    let (mut rx, mut ry) = (r[0].abs(), r[1].abs());
    if a == b { return; }
    if rx < 1e-6 || ry < 1e-6 { out.push(b); return; }
    let (s, c) = turn.to_radians().sin_cos();
    let (dx, dy) = ((a[0] - b[0]) / 2.0, (a[1] - b[1]) / 2.0);
    let (x, y) = (c * dx + s * dy, c * dy - s * dx);
    let big = (x / rx).powi(2) + (y / ry).powi(2);
    if big > 1.0 { rx *= big.sqrt(); ry *= big.sqrt(); }
    let n = (rx * ry).powi(2) - (rx * y).powi(2) - (ry * x).powi(2);
    let k = (n.max(0.0) / ((rx * y).powi(2) + (ry * x).powi(2))).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let mid = [c * cx - s * cy + (a[0] + b[0]) / 2.0, s * cx + c * cy + (a[1] + b[1]) / 2.0];
    let from = ((y - cy) / ry).atan2((x - cx) / rx);
    let mut by = ((-y - cy) / ry).atan2((-x - cx) / rx) - from;
    if sweep && by < 0.0 { by += std::f32::consts::TAU; }
    if !sweep && by > 0.0 { by -= std::f32::consts::TAU; }
    let steps = (by.abs() / 0.16).ceil().max(2.0) as usize;
    for i in 1..=steps {
        let (ws, wc) = (from + by * i as f32 / steps as f32).sin_cos();
        out.push([mid[0] + c * rx * wc - s * ry * ws, mid[1] + s * rx * wc + c * ry * ws]);
    }
    if let Some(l) = out.last_mut() { *l = b; }
}

struct Tokens<'a> { s: &'a [u8], i: usize }

impl Tokens<'_> {
    fn skip(&mut self) { while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') { self.i += 1; } }
    /// The next command letter, or the last one again when numbers follow.
    fn command(&mut self, last: u8) -> Option<u8> {
        self.skip();
        let c = *self.s.get(self.i)?;
        if c.is_ascii_alphabetic() { self.i += 1; Some(c) } else if last == b' ' || last.eq_ignore_ascii_case(&b'Z') { self.i = self.s.len(); Some(b'?') } else { Some(last) }
    }
    fn number(&mut self) -> Result<f32, String> {
        self.skip();
        let from = self.i;
        let (mut dot, mut exp) = (false, false);
        while let Some(&c) = self.s.get(self.i) {
            let ok = match c { b'0'..=b'9' => true, b'-' | b'+' => self.i == from || matches!(self.s[self.i - 1], b'e' | b'E'), b'.' => !std::mem::replace(&mut dot, true) && !exp, b'e' | b'E' => !std::mem::replace(&mut exp, true), _ => false };
            if !ok { break; }
            self.i += 1;
        }
        std::str::from_utf8(&self.s[from..self.i]).ok().and_then(|t| t.parse().ok()).ok_or_else(|| format!("a number is missing at {from}"))
    }
    /// The flags of an arc may stand without a space between them.
    fn flag(&mut self) -> Result<bool, String> {
        self.skip();
        let c = self.s.get(self.i).copied();
        self.i += 1;
        match c { Some(b'0') => Ok(false), Some(b'1') => Ok(true), _ => Err("an arc needs 0 or 1".into()) }
    }
    fn point(&mut self, base: [f32; 2]) -> Result<[f32; 2], String> { Ok([base[0] + self.number()?, base[1] + self.number()?]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_with_glued_numbers_and_flags() {
        let l = flatten("M2 3l4-1.5.5.5 M12 3.2a2 2 0 1 1 0 4 2 2 0 1 1 0-4").unwrap();
        assert_eq!(l[0], vec![[2.0, 3.0], [6.0, 1.5], [6.5, 2.0]]);
        let c = &l[1];
        assert!(c.iter().all(|p| ((p[0] - 12.0).hypot(p[1] - 5.2) - 2.0).abs() < 1e-3), "{c:?}");
        assert!((c.last().unwrap()[1] - 3.2).abs() < 1e-5);
    }

    #[test]
    fn closing_goes_back_to_the_start() {
        assert_eq!(flatten("M1 1h4v4z").unwrap(), vec![vec![[1.0, 1.0], [5.0, 1.0], [5.0, 5.0], [1.0, 1.0]]]);
        assert!(flatten("M1 1 L x").is_err() && flatten("5 5").is_err());
    }

    #[test]
    fn dashes_keep_the_length() {
        let d = dashed(&[[0.0, 0.0], [10.0, 0.0]], [2.0, 1.0]);
        assert_eq!(d.len(), 4);
        assert!((d.iter().map(|l| l.last().unwrap()[0] - l[0][0]).sum::<f32>() - 7.0).abs() < 1e-4);
    }

    #[test]
    fn layers_know_their_colour() {
        let i = Icon::parse("i M4 4h16|x M12 3v18|N M4 4h4v4z").unwrap();
        assert_eq!(i.layers.iter().map(|l| (l.ink, l.filled)).collect::<Vec<_>>(), [(Ink::Ink, false), (Ink::Gone, false), (Ink::New, true)]);
        assert!(i.layers[2].mask(24, 1.5).px[5 * 24 + 6] == 255);
        assert!(Icon::parse("q M1 1").is_err());
    }
}

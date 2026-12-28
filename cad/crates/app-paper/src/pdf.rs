//! Sheets as PDF: real lines and arcs at 1:1, with the words of the letters behind them so that they can be searched and copied.

use crate::drawing::{Dash, Draw, Drawing, Text, dash_scale};
use crate::letters::text_width;
use crate::svg::{LAYERS, name};
use crate::tools::Map;
use crate::trace::Trace;
use kern_math::Vec2;

const POINT: f64 = 72.0 / 25.4;

/// Writes numbers and marks one after the other.
#[derive(Default)]
struct Ops(Vec<u8>);
impl Ops {
    fn n(&mut self, v: f64) -> &mut Self {
        // no more than four decimals, without the machinery of formats: a sheet has a lot of them
        let i = (v * 1e4).round();
        let i = if i.is_finite() { i as i64 } else { 0 };
        if i < 0 { self.0.push(b'-'); }
        let (a, mut b) = (i.unsigned_abs() / 10_000, i.unsigned_abs() % 10_000);
        let mut buf = [0u8; 20];
        let (mut k, mut a) = (20, a);
        loop { k -= 1; buf[k] = b'0' + (a % 10) as u8; a /= 10; if a == 0 { break; } }
        self.0.extend_from_slice(&buf[k..]);
        if b > 0 {
            self.0.push(b'.');
            let mut d = 1000;
            while b > 0 { self.0.push(b'0' + (b / d) as u8); b %= d; d /= 10; }
        }
        self.0.push(b' ');
        self
    }
    fn p(&mut self, p: Vec2) -> &mut Self { self.n(p.x).n(p.y) }
    fn s(&mut self, s: &str) -> &mut Self { self.0.extend_from_slice(s.as_bytes()); self }
}

fn path(t: &Trace, out: &mut Ops) {
    out.p(t.at(0.0)).s("m\n");
    match t {
        Trace::Line { b, .. } => { out.p(*b).s("l\n"); }
        Trace::Run(l) => for p in &l[1..] { out.p(*p).s("l\n"); },
        Trace::Arc { sweep, .. } | Trace::Ellipse { sweep, .. } => {
            // pieces of at most an eighth: no further off than four millionths of the radius
            let n = (sweep.abs() / 0.7854).ceil().clamp(1.0, 64.0);
            let k = 4.0 / 3.0 * (sweep / n / 4.0).tan() / sweep;
            for i in 0..n as usize {
                let (a, b) = (i as f64 / n, (i + 1) as f64 / n);
                out.p(t.at(a) + t.speed(a) * k).p(t.at(b) - t.speed(b) * k).p(t.at(b)).s("c\n");
            }
        }
    }
}

/// The letters that occur, each with a number of its own.
#[derive(Default)]
struct Words { by: Map<char, usize>, all: Vec<char> }
const PER: usize = 223;

impl Words {
    fn code(&mut self, c: char) -> usize { let n = self.all.len(); *self.by.entry(c).or_insert_with(|| { self.all.push(c); n }) }
    fn write(&mut self, t: &Text, out: &mut Ops) {
        let codes: Vec<usize> = t.text.chars().map(|c| self.code(if c.is_whitespace() || c.is_control() { ' ' } else { c })).collect();
        let (s, c) = t.turn.sin_cos();
        let (mut i, mut x) = (0, 0.0);
        while i < codes.len() {
            let font = codes[i] / PER;
            let mut j = i;
            while j < codes.len() && codes[j] / PER == font { j += 1; }
            let at = t.at + Vec2::new(c, -s) * x;
            out.s("BT /L").n(font as f64).n(t.h).s("Tf ").n(c).n(-s).n(-s).n(-c).p(at).s("Tm <");
            for k in &codes[i..j] { out.s(&format!("{:02X}", 33 + k % PER)); }
            out.s("> Tj ET\n");
            x += t.text.chars().skip(i).take(j - i).map(|c| advance(c) * t.h).sum::<f64>();
            i = j;
        }
    }
}
/// How far the next letter stands away, for letters one unit high.
fn advance(c: char) -> f64 { if c.is_whitespace() { 0.42 } else { text_width(&c.to_string(), 1.0) + 0.23 } }

struct File { out: Vec<u8>, at: Vec<usize> }
impl File {
    fn keep(&mut self) -> usize { self.at.push(0); self.at.len() }
    fn put(&mut self, no: usize, body: &str) { self.at[no - 1] = self.out.len(); self.out.extend_from_slice(format!("{no} 0 obj\n{body}\nendobj\n").as_bytes()); }
    fn stream(&mut self, no: usize, data: &[u8]) {
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(data, 6);
        self.at[no - 1] = self.out.len();
        self.out.extend_from_slice(format!("{no} 0 obj\n<</Length {}/Filter/FlateDecode>>\nstream\n", packed.len()).as_bytes());
        self.out.extend_from_slice(&packed);
        self.out.extend_from_slice(b"\nendstream\nendobj\n");
    }
}

/// A text for the file's own records, in the one way that knows all letters.
fn utf16(s: &str) -> String { let mut o = String::from("<FEFF"); for u in s.encode_utf16() { o.push_str(&format!("{u:04X}")); } o.push('>'); o }

/// Several sheets in one file, a page for each, in the size of its paper.
pub fn pdf(sheets: &[&Drawing]) -> Vec<u8> {
    let mut f = File { out: b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n".to_vec(), at: vec![] };
    let (root, pages, info) = (f.keep(), f.keep(), f.keep());
    let mut words = Words::default();
    // every sort of line on a layer that can be switched off
    let layers: Vec<usize> = LAYERS.iter().map(|_| f.keep()).collect();
    for (l, no) in LAYERS.iter().zip(&layers) { let n = name(*l); f.put(*no, &format!("<</Type/OCG/Name({}{})>>", n[..1].to_uppercase(), &n[1..])); }
    let res = f.keep();
    let mut kids = vec![];
    for d in sheets {
        let mut o = Ops::default();
        o.s("q ").n(POINT).s("0 0 ").n(-POINT).s("0 ").n(d.h * POINT).s("cm 1 j 1 J\n");
        for (layer, no) in LAYERS.iter().zip(0..) {
            let mut list: Vec<&Draw> = d.items.iter().filter(|i| i.layer == *layer && i.is_finite()).map(|i| &i.draw).collect();
            if list.is_empty() { continue; }
            // filled shapes keep their order, lines go by their pen
            let rank = |d: &Draw| match d { Draw::Fill { .. } => (0, 0), Draw::Line { pen, dash, .. } => (1 + i32::from(*dash == Dash::None), (pen * 1e4) as i64), Draw::Text(t) => (2, (t.pen * 1e4) as i64) };
            list.sort_by_key(|d| rank(d));
            o.s("/OC /O").n(f64::from(no)).s("BDC\n");
            let mut now = (0, -1);
            let (mut open, mut color) = (false, [0u8; 3]);
            for i in list {
                let r = rank(i);
                if r != now && !matches!(i, Draw::Fill { .. }) { if open { o.s("S\n"); open = false; } if r.0 != now.0 { o.s(if r.0 == 1 { "0 J\n" } else { "1 J\n" }); } o.n(match i { Draw::Line { pen, .. } => *pen, Draw::Text(t) => t.pen, Draw::Fill { .. } => 0.0 }).s("w\n"); now = r; }
                match i {
                    Draw::Line { trace, pen, dash } => { for p in dash.pieces(trace, dash_scale(*pen, *dash)) { path(&p, &mut o); } open = true; }
                    Draw::Text(t) => { for l in t.strokes() { if l.len() > 1 { path(&Trace::Run(l), &mut o); } } open = true; }
                    Draw::Fill { edge, color: c } => {
                        if edge.len() < 3 { continue; }
                        if *c != color { for k in [false, true] { for v in c { o.n(f64::from(*v) / 255.0); } o.s(if k { "RG\n" } else { "rg\n" }); } color = *c; }
                        if *layer == crate::drawing::Layer::Shade && now != (0, 1) { o.s("0.05 w\n"); now = (0, 1); }
                        path(&Trace::Run(edge.clone()), &mut o);
                        o.s(if *layer == crate::drawing::Layer::Shade && edge.len() == 3 { "b\n" } else { "h f\n" });
                    }
                }
            }
            if open { o.s("S\n"); }
            if color != [0; 3] { o.s("0 g 0 G\n"); }
            o.s("EMC\n");
        }
        for i in &d.items { if let (Draw::Text(t), true) = (&i.draw, i.is_finite()) { words.write(t, &mut o); } }
        o.s("Q\n");
        let (page, body) = (f.keep(), f.keep());
        f.stream(body, &o.0);
        let mut size = Ops::default();
        size.n(d.w * POINT).n(d.h * POINT);
        f.put(page, &format!("<</Type/Page/Parent {pages} 0 R/MediaBox[0 0 {}]/Resources {res} 0 R/Contents {body} 0 R>>", String::from_utf8_lossy(&size.0).trim_end()));
        kids.push(page);
    }
    // letters without ink, as wide as the drawn ones
    let mut fonts = String::new();
    for (n, list) in words.all.chunks(PER).enumerate() {
        let (font, map) = (f.keep(), f.keep());
        let wide = |c: char| (advance(c) * 1000.0).round();
        let mut procs = String::new();
        for (i, c) in list.iter().enumerate() { let no = f.keep(); f.stream(no, format!("{} 0 d0", wide(*c)).as_bytes()); procs.push_str(&format!("/g{} {no} 0 R", 33 + i)); }
        let names: String = (0..list.len()).map(|i| format!("/g{}", 33 + i)).collect();
        let widths: Vec<String> = list.iter().map(|c| wide(*c).to_string()).collect();
        f.put(font, &format!("<</Type/Font/Subtype/Type3/FontBBox[0 -330 1000 1000]/FontMatrix[.001 0 0 .001 0 0]/Resources<<>>/FirstChar 33/LastChar {}/Widths[{}]/Encoding<</Type/Encoding/Differences[33{names}]>>/CharProcs<<{procs}>>/ToUnicode {map} 0 R>>", 32 + list.len(), widths.join(" ")));
        let mut m = String::from("/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n/CIDSystemInfo <</Registry(Adobe)/Ordering(UCS)/Supplement 0>> def\n/CMapName /Letters def /CMapType 2 def\n1 begincodespacerange <00> <FF> endcodespacerange\n");
        for (k, part) in list.chunks(100).enumerate() {
            m.push_str(&format!("{} beginbfchar\n", part.len()));
            for (i, c) in part.iter().enumerate() { let mut b = [0; 2]; let u: String = c.encode_utf16(&mut b).iter().map(|u| format!("{u:04X}")).collect(); m.push_str(&format!("<{:02X}> <{u}>\n", 33 + k * 100 + i)); }
            m.push_str("endbfchar\n");
        }
        m.push_str("endcmap CMapName currentdict /CMap defineresource pop end end\n");
        f.stream(map, m.as_bytes());
        fonts.push_str(&format!("/L{n} {font} 0 R"));
    }
    let list: Vec<String> = layers.iter().map(|n| format!("{n} 0 R")).collect();
    let props: String = layers.iter().enumerate().map(|(i, n)| format!("/O{i} {n} 0 R")).collect();
    f.put(res, &format!("<</Font<<{fonts}>>/Properties<<{props}>>>>"));
    f.put(root, &format!("<</Type/Catalog/Pages {pages} 0 R/OCProperties<</OCGs[{0}]/D<</Order[{0}]/ON[{0}]>>>>/ViewerPreferences<</PrintScaling/None>>>>", list.join(" ")));
    let list: Vec<String> = kids.iter().map(|k| format!("{k} 0 R")).collect();
    f.put(pages, &format!("<</Type/Pages/Count {}/Kids[{}]>>", kids.len(), list.join(" ")));
    f.put(info, &format!("<</Title {}/Producer(app-paper)>>", utf16(sheets.first().map_or("", |d| &d.name))));
    let start = f.out.len();
    let mut end = format!("xref\n0 {}\n0000000000 65535 f \n", f.at.len() + 1);
    for a in &f.at { end.push_str(&format!("{a:010} 00000 n \n")); }
    end.push_str(&format!("trailer\n<</Size {}/Root {root} 0 R/Info {info} 0 R>>\nstartxref\n{start}\n%%EOF\n", f.at.len() + 1));
    f.out.extend_from_slice(end.as_bytes());
    f.out
}

impl Drawing {
    /// The sheet as PDF in real size.
    pub fn pdf(&self) -> Vec<u8> { pdf(&[self]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_right() {
        for (v, s) in [(0.0, "0 "), (-0.00001, "0 "), (1.5, "1.5 "), (-12.3456, "-12.3456 "), (0.05, "0.05 "), (1000.0001, "1000.0001 "), (0.99999, "1 "), (f64::NAN, "0 "), (-0.0025, "-0.0025 ")] {
            let mut o = Ops::default();
            o.n(v);
            assert_eq!(String::from_utf8(o.0).unwrap(), s, "{v}");
        }
    }
}

//! SVG files. y runs down there, so the drawing is turned over: its lower left corner comes to the origin.
use ecad_say::{Said, say};
use crate::fit::{Cubic, cubics};
use crate::shape::{Place, Shape, round};
use crate::{Words, Drawing, Line, MOST};
use app_sketch::Point2;
use kern_math::Vec2;
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::HashMap;
use std::f64::consts::TAU;

/// The numbers at the start of a text, which may stand close together as in `1-2.5.5`.
struct Numbers<'a>(&'a [u8], usize);
impl Numbers<'_> {
    fn space(&mut self) { while self.0.get(self.1).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') { self.1 += 1; } }
    fn next(&mut self) -> Option<f64> {
        self.space();
        let (s, from) = (self.0, self.1);
        let mut i = from;
        let digits = |i: &mut usize| { let a = *i; while s.get(*i).is_some_and(u8::is_ascii_digit) { *i += 1; } *i > a };
        if matches!(s.get(i), Some(b'+' | b'-')) { i += 1; }
        let whole = digits(&mut i);
        let part = s.get(i) == Some(&b'.') && { i += 1; digits(&mut i) };
        if !whole && !part { return None; }
        if matches!(s.get(i), Some(b'e' | b'E')) { let mut j = i + 1; if matches!(s.get(j), Some(b'+' | b'-')) { j += 1; } if digits(&mut j) { i = j; } }
        self.1 = i;
        std::str::from_utf8(&s[from..i]).ok()?.parse().ok().filter(|x: &f64| x.is_finite())
    }
    /// A 0 or 1, which needs no room after it.
    fn flag(&mut self) -> Option<bool> { self.space(); let c = *self.0.get(self.1)?; self.1 += 1; match c { b'0' => Some(false), b'1' => Some(true), _ => None } }
    fn point(&mut self) -> Option<Point2> { Some(Point2::new(self.next()?, self.next()?)) }
}
fn numbers(s: &str) -> Vec<f64> { let mut n = Numbers(s.as_bytes(), 0); std::iter::from_fn(|| n.next()).collect() }

/// A length in units of the drawing, 96 to the inch. `of` is what a percentage is taken of.
fn length(s: &str, of: f64) -> Option<f64> {
    let mut n = Numbers(s.as_bytes(), 0);
    let x = n.next()?;
    Some(x * match s[n.1..].trim() { "" | "px" => 1.0, "mm" => 96.0 / 25.4, "cm" => 960.0 / 25.4, "in" => 96.0, "pt" => 96.0 / 72.0, "pc" => 16.0, "Q" => 24.0 / 25.4, "em" => 16.0, "%" => of / 100.0, _ => return None })
}
/// Whether a length says what it is on paper.
fn real(s: &str) -> bool { ["mm", "cm", "in", "pt", "pc", "Q"].iter().any(|u| s.trim_end().ends_with(u)) }

fn transform(s: &str) -> Place {
    let mut all = Place::HERE;
    for t in s.split(')') {
        let Some((name, v)) = t.split_once('(') else { continue };
        let v = numbers(v);
        let n = |i: usize, other: f64| v.get(i).copied().unwrap_or(other);
        let p = |a: f64, b: f64, c: f64, d: f64, e: f64, f: f64| Place { x: Vec2::new(a, b), y: Vec2::new(c, d), o: Vec2::new(e, f) };
        let one = match name.trim_matches(|c: char| c == ',' || c.is_whitespace()) {
            "matrix" if v.len() == 6 => p(v[0], v[1], v[2], v[3], v[4], v[5]),
            "translate" => p(1.0, 0.0, 0.0, 1.0, n(0, 0.0), n(1, 0.0)),
            "scale" => p(n(0, 1.0), 0.0, 0.0, n(1, n(0, 1.0)), 0.0, 0.0),
            "rotate" => { let ((s, c), x, y) = (n(0, 0.0).to_radians().sin_cos(), n(1, 0.0), n(2, 0.0)); p(c, s, -s, c, x - c * x + s * y, y - s * x - c * y) }
            "skewX" => p(1.0, 0.0, n(0, 0.0).to_radians().tan(), 1.0, 0.0, 0.0),
            "skewY" => p(1.0, n(0, 0.0).to_radians().tan(), 0.0, 1.0, 0.0, 0.0),
            _ => continue,
        };
        all = all.after(&one);
    }
    all
}

/// Rules of a style sheet, by the class, the id or the kind of thing they are for.
#[derive(Default)]
struct Sheet(HashMap<String, Vec<(String, String)>>);
impl Sheet {
    fn add(&mut self, css: &str) {
        let mut s = String::new();
        let mut rest = css;
        while let Some(i) = rest.find("/*") { s.push_str(&rest[..i]); rest = rest[i..].find("*/").map_or("", |e| &rest[i + e + 2..]); }
        s.push_str(rest);
        for rule in s.split('}') {
            let Some((who, what)) = rule.split_once('{') else { continue };
            let list: Vec<(String, String)> = pairs(what).map(|(a, b)| (a.into(), b.into())).collect();
            for w in who.split(',') { self.0.entry(w.trim().into()).or_default().extend(list.iter().cloned()); }
        }
    }
    fn get(&self, key: &str, name: &str) -> Option<&str> { self.0.get(key)?.iter().rev().find(|p| p.0 == name).map(|p| p.1.as_str()) }
}
fn pairs(s: &str) -> impl Iterator<Item = (&str, &str)> { s.split(';').filter_map(|p| p.split_once(':')).map(|(a, b)| (a.trim(), b.trim().trim_end_matches("!important").trim())) }

/// What goes for everything inside a group.
#[derive(Clone)]
struct Here { at: Place, filled: bool, drawn: bool, dashed: bool, layer: Option<usize>, w: f64, h: f64, deep: u32, /** Thickness of lines, height of letters and where they are held, as they are handed down. */ thick: f64, font: f64, side: f64 }
struct Reader<'a, 'd> { doc: &'a Document<'d>, sheet: Sheet, out: Drawing, steps: usize, /** Words are wanted too. */ paper: bool }
/// How high a capital letter is, of the size of its font.
const CAPITAL: f64 = 0.72;

const NAMES: &str = "http://www.inkscape.org/namespaces/inkscape";

pub fn read(bytes: &[u8], paper: bool) -> Result<Drawing, Said> {
    if bytes.starts_with(&[0x1f, 0x8b]) { return Err(say!("It is a packed SVG file (SVGZ). Save it as an ordinary SVG")); }
    let text = match bytes { [0xff, 0xfe, r @ ..] => String::from_utf16_lossy(&r.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()), [0xfe, 0xff, r @ ..] => String::from_utf16_lossy(&r.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()), b => String::from_utf8_lossy(b).into_owned() };
    let doc = Document::parse_with_options(&text, ParsingOptions { allow_dtd: true, nodes_limit: 2_000_000, ..Default::default() }).map_err(|e| say!("It is no SVG file, or damaged: {e}"))?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg" { return Err(say!("It is no SVG file")); }
    let mut sheet = Sheet::default();
    for n in doc.descendants().filter(|n| n.has_tag_name("style") || n.tag_name().name() == "style") { for t in n.children().filter_map(|c| c.text()) { sheet.add(t); } }
    let mut r = Reader { doc: &doc, sheet, out: Drawing { unit: Some(1.0), ..Default::default() }, steps: 1_000_000, paper };
    if !["width", "height"].iter().any(|k| root.attribute(*k).is_some_and(real)) { r.out.notes.push(say!("The file does not say its real size. Look at the width.")); }
    // mm, and up is up
    let k = 25.4 / 96.0;
    let start = Here { at: Place { x: Vec2::new(k, 0.0), y: Vec2::new(0.0, -k), o: Vec2::ZERO }, filled: true, drawn: false, dashed: false, layer: None, w: 100.0, h: 100.0, deep: 0, thick: 1.0, font: 16.0, side: 0.0 };
    r.node(root, &start, false);
    if r.steps == 0 || r.out.lines.len() > MOST { return Err(say!("It has more than {MOST} lines. Save only the part that you need")); }
    let mut d = r.out;
    // the lower left corner of what is drawn comes to the origin, as nobody knows the edge of the paper any more
    if !paper && let Some((low, _)) = d.lines.iter().map(|l| l.shape.bounds()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) { let at = Place { o: low * -1.0, ..Place::HERE }; for l in &mut d.lines { if let Some(s) = l.shape.moved(&at) { l.shape = s; } } }
    Ok(d)
}

impl<'a, 'd: 'a> Reader<'a, 'd> {
    /// A property from `style="..."`, the style sheet, or an attribute of its own.
    fn style<'s>(&'s self, n: Node<'a, 'd>, name: &str) -> Option<&'s str> {
        if let Some(v) = n.attribute("style").and_then(|s| pairs(s).find(|p| p.0 == name)).map(|p| p.1) { return Some(v); }
        let tag = n.tag_name().name();
        if !self.sheet.0.is_empty() {
            if let Some(v) = n.attribute("id").and_then(|i| self.sheet.get(&format!("#{i}"), name)) { return Some(v); }
            for c in n.attribute("class").unwrap_or("").split_whitespace().rev() { if let Some(v) = self.sheet.get(&format!(".{c}"), name).or_else(|| self.sheet.get(&format!("{tag}.{c}"), name)) { return Some(v); } }
            if let Some(v) = self.sheet.get(tag, name) { return Some(v); }
        }
        n.attribute(name)
    }

    /// `used` when a `use` shows it: then it counts wherever it stands.
    fn node(&mut self, n: Node<'a, 'd>, up: &Here, used: bool) {
        if !n.is_element() || self.steps == 0 { return; }
        self.steps -= 1;
        if self.out.lines.len() > MOST { self.steps = 0; return; }
        let tag = n.tag_name().name();
        if matches!(tag, "defs" | "clipPath" | "mask" | "pattern" | "marker" | "style" | "script" | "metadata" | "title" | "desc" | "namedview" | "linearGradient" | "radialGradient" | "filter") || tag == "symbol" && !used { return; }
        if self.style(n, "display") == Some("none") || matches!(self.style(n, "visibility"), Some("hidden" | "collapse")) { return; }
        let mut h = up.clone();
        if let Some(t) = n.attribute("transform") { h.at = h.at.after(&transform(t)); }
        if let Some(f) = self.style(n, "fill") { h.filled = f != "none" && f != "transparent"; }
        if let Some(f) = self.style(n, "stroke") { h.drawn = f != "none" && f != "transparent"; }
        let clear = |k: &str| self.style(n, k).and_then(|v| v.trim().trim_end_matches('%').parse::<f64>().ok()) == Some(0.0);
        if clear("opacity") || (!h.filled || clear("fill-opacity")) && (!h.drawn || clear("stroke-opacity")) && (clear("fill-opacity") || clear("stroke-opacity")) { return; }
        if let Some(f) = self.style(n, "stroke-dasharray") { h.dashed = f != "none" && numbers(f).iter().any(|x| *x > 0.0); }
        if let Some(w) = self.style(n, "stroke-width").and_then(|s| length(s, h.w)) { h.thick = w; }
        if let Some(w) = self.style(n, "font-size").and_then(|s| length(s, h.font)) { h.font = w; }
        if let Some(s) = self.style(n, "text-anchor") { h.side = match s { "middle" => 0.5, "end" => 1.0, _ => 0.0 }; }
        let num = |k: &str, of: f64| n.attribute(k).and_then(|s| length(s, of));
        // a layer of Inkscape, or the outermost group with a name
        if tag == "g" {
            let label = n.attribute((NAMES, "label"));
            if n.attribute((NAMES, "groupmode")) == Some("layer") || h.layer.is_none() && (label.is_some() || n.attribute("id").is_some()) { let l = self.out.layer(label.or(n.attribute("id")).map_or(say!("Layer"), |l| Said::name(l.to_owned()))); h.layer = Some(l); }
        }
        match tag {
            "svg" | "symbol" => {
                let (inner, view) = (n.parent_element().is_some(), n.attribute("viewBox").map(numbers).filter(|v| v.len() == 4 && v[2] > 0.0 && v[3] > 0.0));
                let (w, k) = (num("width", h.w), num("height", h.h));
                if inner && tag == "svg" { h.at = h.at.after(&Place { o: Vec2::new(num("x", h.w).unwrap_or(0.0), num("y", h.h).unwrap_or(0.0)), ..Place::HERE }); }
                let (w, k) = match (&view, w, k) { (_, Some(w), Some(k)) => (w, k), (Some(v), Some(w), None) => (w, w * v[3] / v[2]), (Some(v), None, Some(k)) => (k * v[2] / v[3], k), (Some(v), None, None) => if inner { (h.w, h.h) } else { (v[2], v[3]) }, (None, w, k) => (w.unwrap_or(h.w), k.unwrap_or(h.h)) };
                if let Some(v) = view {
                    let fit = n.attribute("preserveAspectRatio").unwrap_or("");
                    let (mut sx, mut sy) = (w / v[2], k / v[3]);
                    if !fit.contains("none") { let s = if fit.contains("slice") { sx.max(sy) } else { sx.min(sy) }; (sx, sy) = (s, s); }
                    if sx > 0.0 && sy > 0.0 { h.at = h.at.after(&Place { x: Vec2::new(sx, 0.0), y: Vec2::new(0.0, sy), o: Vec2::new((w - sx * v[2]) / 2.0 - sx * v[0], (k - sy * v[3]) / 2.0 - sy * v[1]) }); }
                    (h.w, h.h) = (v[2], v[3]);
                } else { (h.w, h.h) = (w, k); }
            }
            "use" => {
                let to = n.attributes().find(|a| a.name() == "href").and_then(|a| a.value().strip_prefix('#'));
                let Some(to) = to.and_then(|id| self.doc.descendants().find(|m| m.attribute("id") == Some(id))) else { self.out.skip("empty-copy"); return };
                if h.deep > 12 { self.out.skip("deep-copy"); return; }
                h.deep += 1;
                h.at = h.at.after(&Place { o: Vec2::new(num("x", h.w).unwrap_or(0.0), num("y", h.h).unwrap_or(0.0)), ..Place::HERE });
                self.node(to, &h, true);
                return;
            }
            "text" => { if self.paper { let mut at = Point2::ZERO; self.words(n, &h, &mut at, true); } else { self.out.skip("text"); } return; }
            "image" => { self.out.skip("picture"); return; }
            "foreignObject" => { self.out.skip("foreign"); return; }
            "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" => { self.draw(n, tag, &h); return; }
            _ => {}
        }
        for c in n.children() { self.node(c, &h, false); }
    }

    /// The words of a text. A part of it with a place of its own begins anew, everything else goes on in its line.
    fn words(&mut self, n: Node<'a, 'd>, up: &Here, now: &mut Point2, first: bool) {
        let mut h = up.clone();
        if !first {
            if let Some(w) = self.style(n, "font-size").and_then(|s| length(s, h.font)) { h.font = w; }
            if let Some(s) = self.style(n, "text-anchor") { h.side = match s { "middle" => 0.5, "end" => 1.0, _ => 0.0 }; }
        }
        let num = |k: &str, of: f64| n.attribute(k).and_then(|s| s.split([' ', ',']).next()).and_then(|s| length(s, of));
        let (x, y, dx, dy) = (num("x", h.w), num("y", h.h), num("dx", h.font), n.attribute("dy").and_then(|s| s.strip_suffix("em").and_then(|s| s.trim().parse::<f64>().ok()).map(|k| k * h.font)).or_else(|| num("dy", h.h)));
        let mut anew = first || x.is_some() || y.is_some() || dy.is_some();
        *now = Point2::new(x.unwrap_or(now.x) + dx.unwrap_or(0.0), y.unwrap_or(now.y) + dy.unwrap_or(0.0));
        for c in n.children() {
            if c.is_element() { if matches!(c.tag_name().name(), "tspan" | "textPath" | "a") { self.words(c, &h, now, false); anew = false; } continue; }
            let t = c.text().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
            if t.is_empty() { continue; }
            if !anew && let Some(w) = self.out.words.last_mut() { w.text.push(' '); w.text.push_str(&t); continue; }
            anew = false;
            let (x, y) = (h.at.way(Vec2::new(1.0, 0.0)), h.at.way(Vec2::new(0.0, 1.0)));
            let w = Words { text: t, tag: None, at: h.at.at(*now), side: h.side, h: CAPITAL * h.font * y.norm(), turn: x.y.atan2(x.x), room: 0.0 };
            if w.at.is_finite() && w.h > 0.0 && w.h.is_finite() { self.out.words.push(w); }
        }
    }

    fn draw(&mut self, n: Node<'a, 'd>, tag: &str, h: &Here) {
        // neither filled nor drawn: nobody sees it
        if !h.filled && !h.drawn && (self.style(n, "stroke").is_some() || self.style(n, "fill").is_some()) && tag != "line" { return; }
        let num = |k: &str, of: f64| n.attribute(k).and_then(|s| length(s, of));
        let (x, y) = (|k: &str| num(k, h.w).unwrap_or(0.0), |k: &str| num(k, h.h).unwrap_or(0.0));
        // what is only filled is closed, even if the last line is missing
        let mut pen = Pen { at: h.at, close: h.filled && !h.drawn, now: Point2::ZERO, start: Point2::ZERO, row: vec![], out: vec![] };
        match tag {
            "path" => if pen.path(n.attribute("d").unwrap_or("")).is_none() { self.out.skip("path"); },
            "rect" => {
                let (x, y, w, k) = (x("x"), y("y"), x("width"), y("height"));
                if w <= 0.0 || k <= 0.0 { return; }
                let (rx, ry) = (num("rx", h.w), num("ry", h.h));
                let (rx, ry) = (rx.or(ry).unwrap_or(0.0).clamp(0.0, w / 2.0), ry.or(rx).unwrap_or(0.0).clamp(0.0, k / 2.0));
                let p = Point2::new;
                pen.go(p(x + rx, y));
                for (a, b) in [(p(x + w - rx, y), p(x + w, y + ry)), (p(x + w, y + k - ry), p(x + w - rx, y + k)), (p(x + rx, y + k), p(x, y + k - ry)), (p(x, y + ry), p(x + rx, y))] {
                    pen.line(a);
                    if rx > 0.0 && ry > 0.0 { pen.arc(rx, ry, 0.0, false, true, b); }
                }
                pen.end(true);
            }
            "circle" | "ellipse" => {
                let (c, r) = (Point2::new(x("cx"), y("cy")), num("r", (h.w * h.w + h.h * h.h).sqrt() / 2f64.sqrt()).unwrap_or(0.0));
                let (rx, ry) = if tag == "circle" { (r, r) } else { let (a, b) = (num("rx", h.w), num("ry", h.h)); (a.or(b).unwrap_or(0.0), b.or(a).unwrap_or(0.0)) };
                pen.out.extend(round(h.at.at(c), h.at.x * rx, h.at.y * ry, 0.0, TAU));
            }
            "line" => { pen.close = false; pen.go(Point2::new(x("x1"), y("y1"))); pen.line(Point2::new(x("x2"), y("y2"))); pen.end(false); }
            _ => {
                let mut p = Numbers(n.attribute("points").unwrap_or("").as_bytes(), 0);
                let Some(q) = p.point() else { return };
                pen.go(q);
                while let Some(q) = p.point() { pen.line(q); }
                pen.end(tag == "polygon");
            }
        }
        let shapes = pen.out;
        if shapes.is_empty() { return; }
        let layer = h.layer.unwrap_or_else(|| self.out.layer(say!("Drawing")));
        let width = h.drawn.then(|| h.thick * h.at.x.norm());
        for shape in shapes { if shape.is_finite() { self.out.lines.push(Line { shape, layer, help: h.dashed && !h.filled, width }); } else { self.out.skip("curve"); } }
    }
}

/// Draws like the commands of a path.
struct Pen { at: Place, close: bool, now: Point2, start: Point2, row: Vec<Bit>, out: Vec<Shape> }
enum Bit { Cubic(Cubic), Shape(Shape) }

impl Pen {
    fn go(&mut self, p: Point2) { self.end(false); (self.now, self.start) = (p, p); }
    fn end(&mut self, close: bool) {
        if close || self.close && self.row.len() > 1 { let s = self.start; if self.now.dist(s) > 1e-9 { self.line(s); } }
        let closed = self.now.dist(self.start) <= 1e-9;
        // Bézier curves in a row go together, all others stand for themselves
        let row = std::mem::take(&mut self.row);
        let all = row.iter().all(|b| matches!(b, Bit::Cubic(_)));
        let mut run: Vec<Cubic> = vec![];
        for b in row { match b { Bit::Cubic(c) => run.push(c), Bit::Shape(s) => { self.out.extend(cubics(&std::mem::take(&mut run), false, TOL)); self.out.push(s); } } }
        self.out.extend(cubics(&run, all && closed, TOL));
    }
    fn line(&mut self, p: Point2) { if p != self.now { self.row.push(Bit::Shape(Shape::Line { a: self.at.at(self.now), b: self.at.at(p) })); } self.now = p; }
    fn curve(&mut self, c: Point2, d: Point2, p: Point2) { self.row.push(Bit::Cubic([self.now, c, d, p].map(|q| self.at.at(q)))); self.now = p; }
    fn arc(&mut self, rx: f64, ry: f64, tilt: f64, large: bool, right: bool, p: Point2) {
        let a = self.now;
        let (mut rx, mut ry) = (rx.abs(), ry.abs());
        if a == p { return; }
        if rx < 1e-12 || ry < 1e-12 { self.line(p); return; }
        // the middle, where the ellipse is a circle of radius 1
        let (s, c) = tilt.to_radians().sin_cos();
        let to = |v: Vec2, rx: f64, ry: f64| Vec2::new((c * v.x + s * v.y) / rx, (c * v.y - s * v.x) / ry);
        let half = to(a - p, rx, ry).norm() / 2.0;
        if half > 1.0 { rx *= half; ry *= half; }
        let (u, v) = (to(a, rx, ry), to(p, rx, ry));
        let w = v - u;
        let off = (1.0 / w.norm2() - 0.25).max(0.0).sqrt() * if large == right { -1.0 } else { 1.0 };
        let m = (u + v) * 0.5 + w.perp() * off;
        let from = (u - m).y.atan2((u - m).x);
        let turn = (v - m).y.atan2((v - m).x) - from;
        let turn = if right { turn.rem_euclid(TAU) } else { -(-turn).rem_euclid(TAU) };
        let back = |q: Vec2| Vec2::new(c * q.x * rx - s * q.y * ry, s * q.x * rx + c * q.y * ry);
        if let Some(mut x) = round(self.at.at(back(m)), self.at.way(back(Vec2::new(1.0, 0.0))), self.at.way(back(Vec2::new(0.0, 1.0))), from, from + turn) {
            // where it meets others it is exactly there
            if let Shape::Arc { a: i, b: j, .. } = &mut x { let (k, l) = (self.at.at(a), self.at.at(p)); (*i, *j) = if i.dist(k) < i.dist(l) { (k, l) } else { (l, k) }; }
            // two halves of a circle one after the other are a circle
            if let (Shape::Arc { c, r, a, b }, Some(Bit::Shape(Shape::Arc { c: d, r: e, a: f, b: g }))) = (&x, self.row.last()) && self.row.len() == 1 && c.dist(*d) < 1e-6 * r && (r - e).abs() < 1e-6 * r && a.dist(*g) < 1e-6 * r && b.dist(*f) < 1e-6 * r { x = Shape::Circle { c: *c, r: *r }; self.row.clear(); }
            self.row.push(Bit::Shape(x));
        } else { self.line(p); }
        self.now = p;
    }

    /// None if there is a mistake; what comes before it is drawn.
    fn path(&mut self, d: &str) -> Option<()> {
        let mut n = Numbers(d.as_bytes(), 0);
        let mut cmd = 0u8;
        // the last point that pulled, for curves that go on smoothly
        let mut last = (0u8, Point2::ZERO);
        let done = loop {
            n.space();
            match d.as_bytes().get(n.1) {
                None => break Some(()),
                Some(c) if c.is_ascii_alphabetic() => { cmd = *c; n.1 += 1; }
                Some(_) if cmd == 0 || cmd.eq_ignore_ascii_case(&b'z') => break None,
                Some(_) => cmd = match cmd { b'M' => b'L', b'm' => b'l', c => c },
            }
            let o = if cmd.is_ascii_lowercase() { self.now } else { Point2::ZERO };
            let (up, mirror) = (cmd.to_ascii_uppercase(), self.now * 2.0 - last.1);
            let mut held = (up, self.now);
            let ok = (|| {
                match up {
                    b'M' => { let p = n.point()? + o; self.go(p); }
                    b'L' => { let p = n.point()? + o; self.line(p); }
                    b'H' => { let x = n.next()?; self.line(Point2::new(x + o.x, self.now.y)); }
                    b'V' => { let y = n.next()?; self.line(Point2::new(self.now.x, y + o.y)); }
                    b'C' => { let (c, e, p) = (n.point()? + o, n.point()? + o, n.point()? + o); self.curve(c, e, p); held = (b'C', e); }
                    b'S' => { let c = if last.0 == b'C' { mirror } else { self.now }; let (e, p) = (n.point()? + o, n.point()? + o); self.curve(c, e, p); held = (b'C', e); }
                    b'Q' | b'T' => {
                        let c = if up == b'Q' { n.point()? + o } else if last.0 == b'Q' { mirror } else { self.now };
                        let (a, p) = (self.now, n.point()? + o);
                        self.curve(a + (c - a) * (2.0 / 3.0), p + (c - p) * (2.0 / 3.0), p);
                        held = (b'Q', c);
                    }
                    b'A' => { let (rx, ry, tilt, l, r) = (n.next()?, n.next()?, n.next()?, n.flag()?, n.flag()?); let p = n.point()? + o; self.arc(rx, ry, tilt, l, r, p); }
                    b'Z' => { let s = self.start; self.end(true); self.now = s; }
                    _ => return None,
                }
                Some(())
            })();
            if ok.is_none() { break None; }
            last = held;
        };
        self.end(false);
        done
    }
}
/// How far a circle may lie beside the Bézier curves that stand for it, in mm.
const TOL: f64 = 0.02;

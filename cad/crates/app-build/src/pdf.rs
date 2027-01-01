//! The instructions on paper: A4, one page for each step, with words that can be searched and copied.
use crate::art::{Picture, Rgb};
use crate::book::{Book, Built, Leaf, Line, count};
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::destination::XyzDestination;
use krilla::metadata::Metadata;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font, Tag, TextDirection};
use krilla::Document;
use skrifa::{FontRef, MetadataProvider, instance::Size as FontSize};

const W: f32 = 210.0;
const H: f32 = 297.0;
const EDGE: f32 = 15.0;
const MM: f32 = 72.0 / 25.4;
const INK: Rgb = [27, 31, 37];
const SOFT: Rgb = [93, 102, 115];
const RULE: Rgb = [214, 219, 226];
const WARN: Rgb = [255, 233, 196];

/// The letters: a file with all weights, and more files for signs that it does not have.
pub struct Faces { files: Vec<(Vec<u8>, Font, Font)> }
impl Faces {
    pub fn new(files: &[&[u8]]) -> Option<Self> {
        let l: Vec<_> = files.iter().filter_map(|f| { let w = |w: f32| Font::new_variable(f.to_vec().into(), 0, &[(Tag::new(b"wght"), w)]).or_else(|| Font::new(f.to_vec().into(), 0)); Some((f.to_vec(), w(400.0)?, w(650.0)?)) }).collect();
        (!l.is_empty()).then_some(Self { files: l })
    }
    fn of(&self, c: char) -> usize { self.files.iter().position(|f| FontRef::new(&f.0).is_ok_and(|f| f.charmap().map(c).is_some())).unwrap_or(0) }
    fn wide(&self, s: &str, size: f32, bold: bool) -> f32 {
        s.chars().map(|c| { let Ok(f) = FontRef::new(&self.files[self.of(c)].0) else { return 0.0 }; let at = f.axes().location([("wght", if bold { 650.0 } else { 400.0 })]); let id = f.charmap().map(c).unwrap_or_default(); f.glyph_metrics(FontSize::new(size), &at).advance_width(id).unwrap_or(0.0) }).sum::<f32>() / MM
    }
    /// In lines that are no wider than this, in mm.
    fn lines(&self, s: &str, size: f32, bold: bool, room: f32) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for w in s.split_whitespace() {
            let mut w = w.to_string();
            loop {
                let with = out.last().map(|l| format!("{l} {w}")).filter(|l| self.wide(l, size, bold) <= room);
                if let (Some(l), Some(n)) = (out.last_mut(), with) { *l = n; break; }
                if self.wide(&w, size, bold) <= room { out.push(w); break; }
                // a word that is longer than a line is cut
                let mut n = w.chars().count();
                while n > 1 && self.wide(&w.chars().take(n).collect::<String>(), size, bold) > room { n -= 1; }
                out.push(w.chars().take(n).collect());
                w = w.chars().skip(n).collect();
                if w.is_empty() { break; }
            }
        }
        out
    }
}
struct Paper<'a, 'b> { s: &'a mut Surface<'b>, f: &'a Faces }
impl Paper<'_, '_> {
    fn fill(&mut self, c: Rgb) { self.s.set_stroke(None); self.s.set_fill(Some(Fill { paint: rgb::Color::new(c[0], c[1], c[2]).into(), ..Fill::default() })); }
    /// Puts words with their foot at `y`, and says how wide they are.
    fn text(&mut self, x: f32, y: f32, size: f32, bold: bool, c: Rgb, s: &str) -> f32 {
        self.fill(c);
        let mut at = x;
        let mut run = String::new();
        let mut font = None;
        for q in s.chars().map(Some).chain([None]) {
            let f = q.map(|q| self.f.of(q));
            if f != font && !run.is_empty() { let k = font.unwrap_or(0); let l = &self.f.files[k]; self.s.draw_text(Point::from_xy(at * MM, y * MM), if bold { l.2.clone() } else { l.1.clone() }, size, &run, false, TextDirection::Auto); at += self.f.wide(&run, size, bold); run.clear(); }
            font = f;
            if let Some(q) = q { run.push(q); }
        }
        at - x
    }
    fn end(&mut self, x: f32, y: f32, size: f32, bold: bool, c: Rgb, s: &str) { let w = self.f.wide(s, size, bold); self.text(x - w, y, size, bold, c, s); }
    /// In lines from the top `y` on; gives where the next thing may begin.
    fn para(&mut self, x: f32, y: f32, room: f32, size: f32, bold: bool, c: Rgb, s: &str) -> f32 { let h = size * 1.38 / MM; let mut y = y; for l in self.f.lines(s, size, bold, room) { self.text(x, y + size * 1.02 / MM, size, bold, c, &l); y += h; } y }
    fn area(&mut self, x: f32, y: f32, w: f32, h: f32, fill: Option<Rgb>, line: Option<Rgb>) {
        let mut p = PathBuilder::new();
        if let Some(r) = Rect::from_xywh(x * MM, y * MM, w * MM, h * MM) { p.push_rect(r); }
        let Some(p) = p.finish() else { return };
        self.s.set_fill(fill.map(|c| Fill { paint: rgb::Color::new(c[0], c[1], c[2]).into(), ..Fill::default() }));
        self.s.set_stroke(line.map(|c| Stroke { paint: rgb::Color::new(c[0], c[1], c[2]).into(), width: 0.7, ..Stroke::default() }));
        self.s.draw_path(&p);
        self.s.set_stroke(None);
    }
    /// As large as it goes into the room, in its middle.
    fn picture(&mut self, p: &Picture, x: f32, y: f32, w: f32, h: f32) {
        let k = (w / p.w as f32).min(h / p.h as f32);
        let (pw, ph) = (p.w as f32 * k, p.h as f32 * k);
        let Some(size) = Size::from_wh(pw * MM, ph * MM) else { return };
        let rgba = p.rgb.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect();
        self.s.push_transform(&Transform::from_translate((x + (w - pw) / 2.0) * MM, (y + (h - ph) / 2.0) * MM));
        self.s.draw_image(Image::from_rgba8(rgba, p.w as u32, p.h as u32), size);
        self.s.pop();
    }
    /// A part in its field: drawing, how many, name, and what it takes.
    fn part(&mut self, l: &Line, x: f32, y: f32, w: f32, h: f32, bar: bool) {
        let r = &l.row;
        self.area(x, y, w, h, Some([255; 3]), Some(RULE));
        if bar { self.area(x, y, w, 1.6, Some(r.colour), None); }
        self.picture(&l.picture, x + 2.0, y + 3.0, w - 4.0, h - 19.0);
        if r.no > 0 { self.text(x + 2.0, y + 6.0, 8.0, false, SOFT, &r.no.to_string()); }
        self.text(x + 2.5, y + h - 11.5, 13.0, true, INK, &format!("{} ×", r.count));
        let small = r.tool.as_ref().filter(|_| bar).or(Some(&r.material).filter(|m| !m.is_empty() && !bar));
        let mut names = self.f.lines(&r.name, 8.5, false, w - 5.0);
        let most = if small.is_some() { 1 } else { 2 };
        if names.len() > most { names.truncate(most); if let Some(n) = names.last_mut() { while n.chars().count() > 2 && self.f.wide(&format!("{n} …"), 8.5, false) > w - 5.0 { n.pop(); } n.push('…'); } }
        for (i, n) in names.iter().enumerate() { self.text(x + 2.5, y + h - 7.0 + i as f32 * 3.8, 8.5, false, INK, n); }
        if let Some(t) = small { self.text(x + 2.5, y + h - 2.8, 8.0, bar, if bar { INK } else { SOFT }, t); }
    }
}

/// The whole as a file.
pub fn pdf(b: &Book, faces: &Faces) -> Result<Vec<u8>, String> {
    let mut doc = Document::new();
    doc.set_metadata(Metadata::new().title(format!("{}, how it goes together", b.title)).language("en".into()).creator("Falkonda".into()));
    let mut outline = Outline::new();
    let (steps, list) = (b.built.iter().map(|p| p.leaves.len()).sum::<usize>(), b.list.chunks(20).count().max(1));
    let many = b.built.len() > 1;
    let pages = 1 + list + steps + if many { b.built.len() } else { 0 };
    let mut n = 0;
    let mark = |o: &mut Outline, name: String, page: usize| o.push_child(OutlineNode::new(name, XyzDestination::new(page, Point::from_xy(0.0, 0.0))));
    let mut page = |doc: &mut Document, f: &mut dyn FnMut(&mut Paper<'_, '_>)| -> Result<usize, String> {
        let mut p = doc.start_page_with(PageSettings::from_wh(W * MM, H * MM).ok_or("no such paper")?);
        let mut s = p.surface();
        let mut q = Paper { s: &mut s, f: faces };
        f(&mut q);
        if n > 0 { q.text(EDGE, H - 9.0, 8.5, false, SOFT, &b.title); q.end(W - EDGE, H - 9.0, 8.5, false, SOFT, &format!("{} / {pages}", n + 1)); }
        s.finish();
        p.finish();
        n += 1;
        Ok(n - 1)
    };
    let room = W - 2.0 * EDGE;
    page(&mut doc, &mut |p| {
        let y = p.para(EDGE, 22.0, room, 32.0, true, INK, &b.title);
        let y = p.para(EDGE, y + 2.0, room, 14.0, false, SOFT, &format!("How it goes together. {}.", b.says));
        p.picture(&b.cover, EDGE, y + 6.0, room, H - y - 40.0);
    })?;
    for (i, l) in if b.list.is_empty() { vec![&b.list[..]] } else { b.list.chunks(20).collect() }.into_iter().enumerate() {
        let at = page(&mut doc, &mut |p| {
            let mut y = p.para(EDGE, 14.0, room, 20.0, true, INK, "What you need") + 1.0;
            if i == 0 && !b.tools.is_empty() { y = p.para(EDGE, y, room, 11.0, false, INK, &format!("Tools: {}", b.tools.join(", "))) + 2.0; }
            let (w, h) = ((room - 9.0) / 4.0, 46.0);
            for (k, q) in l.iter().enumerate() { p.part(q, EDGE + (k % 4) as f32 * (w + 3.0), y + (k / 4) as f32 * (h + 3.0), w, h, false); }
        })?;
        if i == 0 { mark(&mut outline, "What you need".into(), at); }
    }
    for (i, c) in b.built.iter().enumerate() {
        if many { let at = page(&mut doc, &mut |p| chapter(p, c, i + 1 == b.built.len()))?; mark(&mut outline, c.part.name.clone(), at); }
        for l in &c.leaves { let at = page(&mut doc, &mut |p| step(p, l))?; mark(&mut outline, format!("{}  {}", l.page.no, l.page.title), at); }
    }
    doc.set_outline(outline);
    doc.finish().map_err(|e| format!("{e:?}"))
}
fn chapter(p: &mut Paper<'_, '_>, c: &Built, last: bool) {
    let room = W - 2.0 * EDGE;
    let mut y = p.para(EDGE, 22.0, room, 24.0, true, INK, &if last { format!("Put it all together: {}", c.part.name) } else { format!("Build first: {}", c.part.name) }) + 3.0;
    if c.part.times > 1 { y = p.para(EDGE, y, room, 14.0, true, INK, &format!("Make {} of these. Do the next {} {} times.", c.part.times, count(c.leaves.len(), "step", "steps"), c.part.times)) + 3.0; }
    p.picture(&c.whole, EDGE, y, room, 150.0);
}
fn step(p: &mut Paper<'_, '_>, l: &Leaf) {
    let q = &l.page;
    let room = W - 2.0 * EDGE;
    let w = p.text(EDGE, 30.0, 46.0, true, INK, &q.no.to_string()) + 6.0;
    let turn = if q.turn { 34.0 } else { 0.0 };
    let lines = p.f.lines(&q.title, 17.0, true, room - w - turn).len().min(3) as f32;
    p.para(EDGE + w, 25.5 - lines * 4.2, room - w - turn, 17.0, true, INK, &q.title);
    if q.turn { p.area(W - EDGE - 32.0, 18.0, 32.0, 9.0, Some(WARN), None); p.text(W - EDGE - 29.0, 24.0, 11.0, true, INK, "Turn it over"); }
    let mut y = 37.0;
    // up to five in a row, and as many rows as it takes
    let per = l.rows.len().clamp(4, if l.rows.len() > 10 { 7 } else { 5 });
    let (fw, fh) = ((room - 3.0 * (per - 1) as f32) / per as f32, if per > 5 { 34.0 } else { 40.0 });
    for (i, r) in l.rows.iter().enumerate() { p.part(r, EDGE + (i % per) as f32 * (fw + 3.0), y + (i / per) as f32 * (fh + 3.0), fw, fh, true); }
    y += l.rows.len().div_ceil(per) as f32 * (fh + 3.0) + 2.0;
    let words: Vec<(&String, usize)> = q.words.iter().map(|w| (w, p.f.lines(w, 12.0, false, room - 4.0).len())).collect();
    let high = words.iter().map(|w| w.1 as f32 * 12.0 * 1.38 / MM + 1.6).sum::<f32>();
    let foot = H - 17.0 - high;
    let free = (foot - y - 3.0).max(30.0);
    p.picture(&l.picture, EDGE, y, room, free);
    if let Some(s) = &l.small { let (w, h) = (42.0, 32.0); p.area(W - EDGE - w, y, w, h, Some([255; 3]), Some(RULE)); p.picture(s, W - EDGE - w + 0.5, y + 0.5, w - 1.0, h - 1.0); }
    let mut y = foot;
    for (w, n) in words {
        if w.starts_with("Careful") { p.area(EDGE, y - 0.6, room, n as f32 * 12.0 * 1.38 / MM + 1.4, Some(WARN), None); y = p.para(EDGE + 2.0, y, room - 4.0, 12.0, true, INK, w) + 1.6; } else { y = p.para(EDGE, y, room - 4.0, 12.0, false, INK, w) + 1.6; }
    }
}

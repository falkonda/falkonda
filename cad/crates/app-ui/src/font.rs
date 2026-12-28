//! Letters: finds the fonts, sets text in lines and makes the picture of a letter.
use crate::raster::{Filler, Mask};
use fontdb::{Database, Family, ID, Query, Source, Stretch, Style, Weight};
use harfrust::{Feature, ShaperData, ShaperInstance, UnicodeBuffer};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, Engine, HintingInstance, HintingOptions, OutlinePen, SmoothMode, Target};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use std::collections::HashMap;
use std::rc::Rc;
use std::str::FromStr;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Face { #[default] Text, Code }

/// How a piece of text looks. `size` is the height of the letter body in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Type { pub face: Face, pub size: f32, pub weight: u16, /** Digits of equal width, so that numbers stand still. */ pub even: bool }

impl Type {
    pub const fn new(size: f32) -> Self { Self { face: Face::Text, size, weight: 400, even: false } }
    pub const fn weight(self, weight: u16) -> Self { Self { weight, ..self } }
    pub const fn even(self) -> Self { Self { even: true, ..self } }
    pub const fn code(size: f32) -> Self { Self { face: Face::Code, size, weight: 400, even: false } }
}

/// One letter of a set line: which picture, and where its origin lies from the start of the line.
#[derive(Clone, Copy, Debug)]
pub struct Glyph { pub font: u16, pub id: u16, pub x: f32, pub y: f32, /** Byte in the text where it begins. */ pub at: u32 }

/// One line of set text. `up` and `down` are the reach above and below the base line.
#[derive(Clone, Debug, Default)]
pub struct Line { pub glyphs: Vec<Glyph>, pub width: f32, pub up: f32, pub down: f32 }

impl Line {
    /// How far the caret stands from the start when it is before byte `at`.
    pub fn caret(&self, at: usize) -> f32 { self.glyphs.iter().filter(|g| g.at as usize >= at).map(|g| g.x).fold(self.width, f32::min) }
}

struct Loaded { data: Arc<dyn AsRef<[u8]> + Send + Sync>, index: u32, shaper: ShaperData, axes: bool }

/// The size and weight in a form that can be compared.
type TypeKey = (Face, u32, u16, bool);
type Hinted = Option<Rc<HintingInstance>>;

pub struct Fonts {
    db: Database,
    /// The fonts of the computer have been looked at. That takes a while, so it waits until a sign is missing in the own ones.
    all: bool,
    loaded: Vec<Loaded>,
    known: HashMap<ID, u16>,
    text: Vec<String>,
    code: Vec<String>,
    picked: HashMap<(Face, u16), u16>,
    other: HashMap<(char, u16), Option<u16>>,
    lines: HashMap<(TypeKey, Box<str>), Rc<Line>>,
    hints: HashMap<(u16, u32, u16), Hinted>,
}

impl Fonts {
    /// `built_in` are font files the program brings along; the names are tried in their order, first among those.
    pub fn new(built_in: &[&'static [u8]], text: &[&str], code: &[&str]) -> Self {
        let mut db = Database::new();
        for b in built_in { db.load_font_source(Source::Binary(Arc::new(*b))); }
        let own = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
        Self { db, all: false, loaded: vec![], known: HashMap::new(), text: own(text), code: own(code), picked: HashMap::new(), other: HashMap::new(), lines: HashMap::new(), hints: HashMap::new() }
    }

    /// Whether the fonts of the computer have not been known until now.
    fn more(&mut self) -> bool { if !std::mem::replace(&mut self.all, true) { self.db.load_system_fonts(); return true; } false }

    /// No sign so far had to come from a font of the computer.
    pub fn own(&self) -> bool { !self.all }

    /// The family that is really used for a face.
    pub fn family(&mut self, face: Face) -> String {
        let f = self.pick(face, 400);
        self.known.iter().find(|(_, v)| **v == f).and_then(|(id, _)| self.db.face(*id)).and_then(|f| f.families.first()).map(|f| f.0.clone()).unwrap_or_default()
    }

    fn pick(&mut self, face: Face, weight: u16) -> u16 {
        if let Some(f) = self.picked.get(&(face, weight)) { return *f; }
        let names = if face == Face::Text { self.text.clone() } else { self.code.clone() };
        let last = [if face == Face::Text { Family::SansSerif } else { Family::Monospace }];
        let ask = |db: &Database, fam: &[Family]| db.query(&Query { families: fam, weight: Weight(weight), stretch: Stretch::Normal, style: Style::Normal });
        let named = |db: &Database| names.iter().find_map(|n| ask(db, &[Family::Name(n)]));
        let id = named(&self.db).or_else(|| { self.more(); named(&self.db) }).or_else(|| ask(&self.db, &last)).or_else(|| self.db.faces().next().map(|f| f.id));
        let f = id.and_then(|id| self.load(id)).unwrap_or(u16::MAX);
        self.picked.insert((face, weight), f);
        f
    }

    fn load(&mut self, id: ID) -> Option<u16> {
        if let Some(f) = self.known.get(&id) { return Some(*f); }
        let index = self.db.face(id)?.index;
        // a font file is read once and stays: its letters are drawn again at every new size
        let data: Arc<dyn AsRef<[u8]> + Send + Sync> = match self.db.face_source(id)?.0 { Source::Binary(d) => d, Source::File(p) | Source::SharedFile(p, _) => Arc::new(std::fs::read(p).ok()?) };
        let (shaper, axes) = { let font = FontRef::from_index((*data).as_ref(), index).ok()?; (ShaperData::new(&font), !font.axes().is_empty()) };
        self.loaded.push(Loaded { data, index, shaper, axes });
        let n = (self.loaded.len() - 1) as u16;
        self.known.insert(id, n);
        Some(n)
    }

    /// A font that has the sign, if the chosen one does not.
    fn other(&mut self, c: char, weight: u16) -> Option<u16> {
        if let Some(f) = self.other.get(&(c, weight)) { return *f; }
        self.more();
        let first = ["DejaVu Sans", "Noto Sans", "Noto Sans Symbols2", "Noto Sans Math", "Segoe UI Symbol", "Segoe UI", "Noto Sans Malayalam", "Nirmala UI"];
        let mut ids: Vec<ID> = first.iter().filter_map(|n| self.db.query(&Query { families: &[Family::Name(n)], weight: Weight(weight), ..Query::default() })).collect();
        ids.extend(self.db.faces().map(|f| f.id));
        let has = |id: ID| self.db.with_face_data(id, |d, i| FontRef::from_index(d, i).ok().is_some_and(|f| f.charmap().map(c).is_some() && f.outline_glyphs().format().is_some())).unwrap_or(false);
        let id = ids.into_iter().find(|id| has(*id));
        let f = id.and_then(|id| self.load(id));
        self.other.insert((c, weight), f);
        f
    }

    /// One line of text, set once and kept.
    pub fn line(&mut self, text: &str, t: Type) -> Rc<Line> {
        let key = ((t.face, t.size.to_bits(), t.weight, t.even), text.into());
        if let Some(l) = self.lines.get(&key) { return l.clone(); }
        if self.lines.len() > 6000 { self.lines.clear(); }
        let l = Rc::new(self.set(text, t));
        self.lines.insert(key, l.clone());
        l
    }

    fn set(&mut self, text: &str, t: Type) -> Line {
        let main = self.pick(t.face, t.weight);
        let mut out = Line::default();
        let Some(f) = self.loaded.get(main as usize) else { return out };
        let has = |f: &Loaded, c: char| font_of(f).is_some_and(|f| f.charmap().map(c).is_some());
        // The sign for a diameter is as small as an "o" in most fonts. The letter Ø stands as tall as the numbers behind it.
        let tall = has(f, 'Ø');
        let seen = |c: char| if c == '⌀' && tall { 'Ø' } else { c };
        // runs of letters from the same font
        let plain = text.chars().all(|c| c == ' ' || has(f, seen(c)));
        let mut runs: Vec<(u16, usize, usize)> = vec![];
        if plain { if !text.is_empty() { runs.push((main, 0, text.len())); } } else {
            for (i, c) in text.char_indices() {
                let font = if c.is_whitespace() { runs.last().map_or(main, |r| r.0) } else if has(&self.loaded[main as usize], seen(c)) { main } else { self.other(c, t.weight).unwrap_or(main) };
                match runs.last_mut() { Some(r) if r.0 == font => r.2 = i + c.len_utf8(), _ => runs.push((font, i, i + c.len_utf8())) }
            }
        }
        if let Some(font) = font_of(&self.loaded[main as usize]) {
            let m = font.metrics(Size::new(t.size), LocationRef::default());
            (out.up, out.down) = (m.ascent, -m.descent);
        }
        for (f, from, to) in runs {
            let l = &self.loaded[f as usize];
            let Some(font) = font_of(l) else { continue };
            let inst = l.axes.then(|| ShaperInstance::from_variations(&font, [("wght", t.weight as f32)]));
            let shaper = l.shaper.shaper(&font).instance(inst.as_ref()).build();
            let mut b = UnicodeBuffer::new();
            for (i, c) in text[from..to].char_indices() { b.add(seen(c), i as u32); }
            b.guess_segment_properties();
            let even = if t.even { Feature::from_str("tnum").ok() } else { None };
            let g = shaper.shape(b, even.as_slice());
            let k = t.size / shaper.units_per_em() as f32;
            for (i, p) in g.glyph_infos().iter().zip(g.glyph_positions()) {
                out.glyphs.push(Glyph { font: f, id: i.glyph_id as u16, x: out.width + p.x_offset as f32 * k, y: -p.y_offset as f32 * k, at: from as u32 + i.cluster });
                out.width += p.x_advance as f32 * k;
            }
        }
        out
    }

    /// The picture of a letter at `px` pixels, its origin moved right by `sub` of a pixel. Also tells where the
    /// picture's corner lies from the origin. Upright sizes sit on whole pixels, as FreeType's slight hinting does.
    pub fn picture(&mut self, font: u16, id: u16, px: f32, weight: u16, sub: f32) -> Option<(Mask, i32, i32)> {
        let l = self.loaded.get(font as usize)?;
        let f = font_of(l)?;
        let place = f.axes().location([("wght", weight as f32)]);
        let glyphs = f.outline_glyphs();
        let hint = self.hints.entry((font, px.to_bits(), weight)).or_insert_with(|| {
            let target = Target::Smooth { mode: SmoothMode::Light, symmetric_rendering: true, preserve_linear_metrics: true };
            HintingInstance::new(&glyphs, Size::new(px), &place, HintingOptions { engine: Engine::Auto(None), target }).ok().map(Rc::new)
        }).clone();
        let g = glyphs.get(GlyphId::new(id as u32))?;
        let mut pen = Pen::default();
        let drawn = hint.as_ref().is_some_and(|h| px < 40.0 && g.draw(DrawSettings::hinted(h, false), &mut pen).is_ok());
        if !drawn { pen.0.clear(); g.draw(DrawSettings::unhinted(Size::new(px), &place), &mut pen).ok()?; }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for c in &pen.0 { for p in c.points() { x0 = x0.min(p[0]); x1 = x1.max(p[0]); y0 = y0.min(-p[1]); y1 = y1.max(-p[1]); } }
        if x1 < x0 { return Some((Mask::default(), 0, 0)); }
        let (left, top) = ((x0 + sub).floor(), y0.floor());
        let (w, h) = (((x1 + sub).ceil() - left) as usize + 1, (y1.ceil() - top) as usize + 1);
        if w * h > 1 << 20 { return None; }
        let mut m = Filler::new(w, h);
        let at = |p: [f32; 2]| [p[0] + sub - left, -p[1] - top];
        for c in &pen.0 {
            match *c {
                Cmd::Move(p) => { let p = at(p); m.move_to(p[0], p[1]); }
                Cmd::Line(p) => { let p = at(p); m.line_to(p[0], p[1]); }
                Cmd::Quad(a, p) => { let (a, p) = (at(a), at(p)); m.quad_to(a[0], a[1], p[0], p[1]); }
                Cmd::Cubic(a, b, p) => { let (a, b, p) = (at(a), at(b), at(p)); m.cubic_to(a[0], a[1], b[0], b[1], p[0], p[1]); }
                Cmd::Close => m.close(),
            }
        }
        Some((m.mask(), left as i32, top as i32))
    }
}

fn font_of(l: &Loaded) -> Option<FontRef<'_>> { FontRef::from_index((*l.data).as_ref(), l.index).ok() }

#[derive(Clone, Copy)]
enum Cmd { Move([f32; 2]), Line([f32; 2]), Quad([f32; 2], [f32; 2]), Cubic([f32; 2], [f32; 2], [f32; 2]), Close }

impl Cmd {
    fn points(&self) -> impl Iterator<Item = [f32; 2]> {
        let l: [Option<[f32; 2]>; 3] = match *self { Cmd::Move(p) | Cmd::Line(p) => [Some(p), None, None], Cmd::Quad(a, p) => [Some(a), Some(p), None], Cmd::Cubic(a, b, p) => [Some(a), Some(b), Some(p)], Cmd::Close => [None; 3] };
        l.into_iter().flatten()
    }
}

#[derive(Default)]
struct Pen(Vec<Cmd>);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) { self.0.push(Cmd::Move([x, y])); }
    fn line_to(&mut self, x: f32, y: f32) { self.0.push(Cmd::Line([x, y])); }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) { self.0.push(Cmd::Quad([a, b], [x, y])); }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) { self.0.push(Cmd::Cubic([a, b], [c, d], [x, y])); }
    fn close(&mut self) { self.0.push(Cmd::Close); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fonts() -> Fonts { Fonts::new(&[], &["Lato", "Noto Sans", "Segoe UI", "DejaVu Sans"], &["DejaVu Sans Mono", "Consolas"]) }

    #[test]
    fn longer_text_is_wider_and_the_caret_walks() {
        let mut f = fonts();
        let t = Type::new(15.0);
        let (a, b) = (f.line("Extrude", t), f.line("Extrude 20", t));
        assert!(a.width > 20.0 && b.width > a.width && a.up > a.down);
        assert_eq!(b.caret(0), 0.0);
        assert!((b.caret(7) - a.width).abs() < 1.0 && b.caret(10) == b.width);
    }

    #[test]
    fn a_missing_sign_comes_from_another_font() {
        let mut f = fonts();
        let l = f.line("⌀ 9", Type::new(15.0));
        assert!(l.glyphs.iter().all(|g| g.id != 0), "{:?}", l.glyphs);
    }

    #[test]
    fn letters_have_a_picture() {
        let mut f = fonts();
        let l = f.line("H", Type::new(20.0));
        let (m, _, top) = f.picture(l.glyphs[0].font, l.glyphs[0].id, 20.0, 400, 0.25).unwrap();
        assert!(m.h >= 13 && m.h <= 18 && top < -10, "{} {top}", m.h);
        assert!(m.px.contains(&255));
        let gap = f.line(" ", Type::new(20.0)).glyphs[0];
        assert!(f.picture(gap.font, gap.id, 20.0, 400, 0.0).unwrap().0.px.is_empty());
    }
}

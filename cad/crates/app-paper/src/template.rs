//! What a company has on all of its drawings: its name and sign, fields of its own, and whole frames that were drawn elsewhere.

use crate::drawing::{Draw, Drawing, Item, Layer, Tag, Text};
use crate::frame::{Cell, Pen};
use crate::letters::text_width;
use crate::sheet::{Paper, Sheet};
use crate::solids::Solids;
use crate::trace::{Rect, Trace, polar};
use crate::words::num;
use ecad_say::{Said, say};
use kern_math::Vec2;
use std::sync::Arc;

/// A company's look. A sheet keeps its own copy, so that a drawing looks the same everywhere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Template {
    pub name: String,
    pub company: String,
    pub logo: Option<Logo>,
    /// Fields besides the usual ones, with what stands in them as long as a drawing says nothing else.
    pub more: Vec<(String, String)>,
    /// Frames for papers. On any other paper the usual frame is drawn, with the name, the sign and the fields above its block.
    pub pages: Vec<Page>,
}

/// A sign in one colour: filled shapes, a millimetre high, with y down from its upper left corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Logo { pub wide: f64, pub edges: Vec<Vec<Vec2>> }

/// A frame with its title block, as somebody drew it. Words in it may name fields in curly brackets: `{title}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub size: Vec2,
    pub lines: Vec<(Trace, f64)>,
    pub words: Vec<Word>,
    /// Where views may stand.
    pub inner: Rect,
    /// What stands in there already.
    pub keep: Vec<Rect>,
}

/// Words in a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    /// Where they stand on their line: at their left end for a `side` of 0, their middle for 0.5, their right end for 1.
    pub at: Vec2,
    pub text: String,
    pub h: f64,
    pub turn: f64,
    pub side: f64,
    /// How wide they may get. 0: up to the next line of the frame.
    pub room: f64,
}

/// What a field of a frame stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Means { Cell(Cell), Company, Logo, /** The number of the sheet by itself. */ Sheet, Pages, Paper, Unit }

/// The names a field has in this and in other programs, without everything but letters and figures.
const NAMES: &[(&str, Means)] = {
    use Cell::*;
    use Means as M;
    &[("TITLE", M::Cell(Title)), ("NAME", M::Cell(Title)), ("PARTNAME", M::Cell(Title)), ("DESCRIPTION", M::Cell(Title)), ("DESC", M::Cell(Title)), ("DRAWINGTITLE", M::Cell(Title)), ("TITEL", M::Cell(Title)), ("BENENNUNG", M::Cell(Title)),
        ("NUMBER", M::Cell(Number)), ("NO", M::Cell(Number)), ("DRAWINGNUMBER", M::Cell(Number)), ("DRAWINGNO", M::Cell(Number)), ("DWGNO", M::Cell(Number)), ("DWGNUMBER", M::Cell(Number)), ("DWG", M::Cell(Number)), ("PARTNUMBER", M::Cell(Number)), ("PARTNO", M::Cell(Number)), ("SWFILENAME", M::Cell(Number)), ("ZEICHNUNGSNUMMER", M::Cell(Number)),
        ("REVISION", M::Cell(Revision)), ("REV", M::Cell(Revision)), ("REVNO", M::Cell(Revision)), ("INDEX", M::Cell(Revision)), ("MATERIAL", M::Cell(Material)), ("WERKSTOFF", M::Cell(Material)),
        ("MASS", M::Cell(Mass)), ("WEIGHT", M::Cell(Mass)), ("SWMASS", M::Cell(Mass)), ("GEWICHT", M::Cell(Mass)), ("SCALE", M::Cell(Scale)), ("SWSHEETSCALE", M::Cell(Scale)), ("MASSSTAB", M::Cell(Scale)),
        ("DRAWNBY", M::Cell(By)), ("DRAWN", M::Cell(By)), ("BY", M::Cell(By)), ("AUTHOR", M::Cell(By)), ("DESIGNER", M::Cell(By)), ("GEZEICHNET", M::Cell(By)), ("DATE", M::Cell(Date)), ("DRAWNDATE", M::Cell(Date)), ("DATUM", M::Cell(Date)),
        ("TOLERANCE", M::Cell(Tolerances)), ("TOLERANCES", M::Cell(Tolerances)), ("GENERALTOLERANCES", M::Cell(Tolerances)), ("SURFACES", M::Cell(Surfaces)), ("SURFACE", M::Cell(Surfaces)), ("FINISH", M::Cell(Surfaces)), ("SURFACEFINISH", M::Cell(Surfaces)), ("EDGES", M::Cell(Edges)), ("EDGE", M::Cell(Edges)), ("ANGLE", M::Cell(Angle)), ("PROJECTION", M::Cell(Angle)),
        ("COMPANY", M::Company), ("COMPANYNAME", M::Company), ("LOGO", M::Logo), ("PAGE", M::Cell(Page)), ("SHEET", M::Sheet), ("SWCURRENTSHEET", M::Sheet), ("SHEETS", M::Pages), ("PAGES", M::Pages), ("SWTOTALSHEETS", M::Pages), ("PAPER", M::Paper), ("SIZE", M::Paper), ("UNITS", M::Unit), ("UNIT", M::Unit)]
};
fn means(name: &str) -> Option<Means> { let n: String = name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_uppercase).collect(); NAMES.iter().find(|x| x.0 == n).map(|x| x.1) }

/// The name of a field where other programs write it in a way of their own, in curly brackets.
fn curly(t: &str) -> String {
    let s = t.trim();
    let inside = |a: &str, b: &str| s.strip_prefix(a).and_then(|s| s.strip_suffix(b)).map(str::trim).filter(|s| !s.is_empty() && !s.contains(['<', '>', '%', '{', '}', '"']));
    // SolidWorks: $PRP:"Material", $PRPSHEET:"Description"
    let prp = s.strip_prefix("$PRP").and_then(|r| r.split_once(":\"")).and_then(|(_, r)| r.strip_suffix('"'));
    match prp.or_else(|| inside("<<", ">>")).or_else(|| inside("<", ">")).or_else(|| inside("%", "%")) { Some(n) => format!("{{{n}}}"), None => t.to_string() }
}
/// A text cut into its words and the names in curly brackets in it.
fn pieces(t: &str) -> Vec<Result<&str, &str>> {
    let (mut out, mut rest) = (vec![], t);
    while let Some(i) = rest.find('{') { let Some(j) = rest[i..].find('}') else { break }; if i > 0 { out.push(Err(&rest[..i])); } out.push(Ok(rest[i + 1..i + j].trim())); rest = &rest[i + j + 1..]; }
    if !rest.is_empty() { out.push(Err(rest)); }
    out
}
fn named(t: &str) -> Vec<&str> { pieces(t).into_iter().filter_map(Result::ok).filter(|n| !n.is_empty()).collect() }

impl Logo {
    /// From closed lines with y down. What lies inside of another one is a hole in it, and so on.
    pub fn new(edges: Vec<Vec<Vec2>>) -> Option<Self> {
        let area = |l: &[Vec2]| 0.5 * (0..l.len()).map(|i| l[i].cross(l[(i + 1) % l.len()])).sum::<f64>();
        let l: Vec<Vec<Vec2>> = edges.into_iter().map(|mut e| { e.retain(|p| p.is_finite()); e.dedup_by(|a, b| a.dist(*b) < 1e-12); if e.len() > 1 && e[0].dist(e[e.len() - 1]) < 1e-12 { e.pop(); } e }).filter(|e| e.len() > 2 && area(e).abs() > 0.0).collect();
        let b = Rect::of(l.iter().flatten().copied());
        if l.is_empty() || !(b.h() > 0.0) || !(b.w() > 0.0) { return None; }
        let k = 1.0 / b.h();
        let l: Vec<Vec<Vec2>> = l.into_iter().map(|e| e.into_iter().map(|p| (p - b.min) * k).collect()).collect();
        // around which others each one lies, by one of its corners
        let around = |i: usize| (0..l.len()).filter(|j| *j != i && area(&l[*j]).abs() > area(&l[i]).abs() && within(&l[*j], l[i][0])).collect::<Vec<_>>();
        let outer: Vec<Vec<usize>> = (0..l.len()).map(around).collect();
        let mut out = vec![];
        for i in 0..l.len() {
            if outer[i].len() % 2 == 1 { continue; }
            let mut e = l[i].clone();
            if area(&e) < 0.0 { e.reverse(); }
            // the holes right inside of it, from the right to the left, each joined by a cut nobody sees
            let mut holes: Vec<Vec<Vec2>> = (0..l.len()).filter(|j| outer[*j].len() == outer[i].len() + 1 && outer[*j].contains(&i)).map(|j| { let mut h = l[j].clone(); if area(&h) > 0.0 { h.reverse(); } h }).collect();
            holes.sort_by(|a, b| { let x = |l: &[Vec2]| l.iter().map(|p| p.x).fold(f64::MIN, f64::max); x(b).total_cmp(&x(a)) });
            for h in holes {
                let Some((_, a, b)) = (0..e.len()).flat_map(|a| (0..h.len()).map(move |b| (a, b))).map(|(a, b)| (e[a].dist(h[b]), a, b)).min_by(|x, y| x.0.total_cmp(&y.0)) else { continue };
                let mut n = e[..=a].to_vec();
                n.extend(h[b..].iter().chain(&h[..=b]).copied());
                n.extend_from_slice(&e[a..]);
                e = n;
            }
            out.push(e);
        }
        Some(Self { wide: b.w() * k, edges: out })
    }
    /// So large that it fits into a box, at its left and half way up.
    fn put(&self, r: &Rect, out: &mut Vec<Item>) -> f64 {
        let k = r.h().min(r.w() / self.wide);
        let o = Vec2::new(r.min.x, r.mid().y - 0.5 * k);
        for e in &self.edges { out.push(Item { of: Tag::Frame, layer: Layer::Frame, draw: Draw::Fill { edge: e.iter().map(|p| o + *p * k).collect(), color: [0; 3] } }); }
        self.wide * k
    }
}
fn within(l: &[Vec2], p: Vec2) -> bool { let mut on = false; for i in 0..l.len() { let (a, b) = (l[i], l[(i + 1) % l.len()]); if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) { on = !on; } } on }

fn bounds(t: &Trace) -> Rect { Rect::of(t.points(0.1)) }

impl Template {
    /// Whether a field with this name is filled in by itself, in whatever way it is written.
    pub fn knows(name: &str) -> bool { means(name).is_some() }
}

impl Page {
    /// How many different fields it has to fill in.
    pub fn fields(&self) -> usize {
        let mut l: Vec<String> = self.words.iter().flat_map(|w| named(&w.text)).map(|n| n.to_lowercase()).collect();
        l.sort();
        l.dedup();
        l.len()
    }
    /// Finds out about a frame that was drawn in another program, in millimetres with y down: on which paper it is, where views may
    /// stand in it and where its title block is.
    pub fn of(mut lines: Vec<(Trace, f64)>, mut words: Vec<Word>) -> Result<Self, Said> {
        lines.retain(|l| bounds(&l.0).min.is_finite());
        let b = lines.iter().fold(Rect::EMPTY, |b, l| b.with(&bounds(&l.0)));
        if b.is_empty() || !(b.w() > 0.0 && b.h() > 0.0) { return Err(say!("There is no frame in it.")); }
        // the smallest paper it fits on without wasting more than a wide margin
        let fits = |s: Vec2| b.w() <= s.x + 0.5 && b.h() <= s.y + 0.5 && b.w() >= s.x - 62.0 && b.h() >= s.y - 62.0;
        let all = Paper::ISO.into_iter().chain(Paper::ANSI).flat_map(|p| [p.size(false), p.size(true)]);
        // either the edge of the paper is drawn, or there is a margin of about a centimetre all around
        let waste = |s: &Vec2| { let (x, y) = ((s.x - b.w()).abs(), (s.y - b.h()).abs()); if x < 1.0 && y < 1.0 { x + y } else { 5.0 + (x - 20.0).abs() + (y - 20.0).abs() } };
        let Some(size) = all.filter(|s| fits(*s)).min_by(|x, y| waste(x).total_cmp(&waste(y))) else { return Err(say!("It is {} × {} mm large, which is no paper from A4 to A0 or from A to E. It has to be drawn in its real size.", num(b.w(), 0), num(b.h(), 0))) };
        // it stays where it is if the paper begins at nought, as in most programs
        let page = Rect::new(-0.5, -0.5, size.x + 1.0, size.y + 1.0);
        let off = if page.has(b.min) && page.has(b.max) { Vec2::ZERO } else if page.has(Vec2::new(b.min.x, b.min.y + size.y)) && page.has(Vec2::new(b.max.x, b.max.y + size.y)) { Vec2::new(0.0, size.y) } else { size * 0.5 - b.mid() };
        for l in &mut lines { l.0 = l.0.moved(&crate::trace::Put { o: off, x: 1.0, y: 1.0 }); }
        for w in &mut words { w.at = w.at + off; w.text = curly(&w.text); }
        words.retain(|w| w.at.is_finite() && w.h > 0.0 && !w.text.trim().is_empty());

        // the innermost long lines on all four sides are the frame
        let straight: Vec<(Vec2, Vec2)> = lines.iter().flat_map(|l| if let Trace::Line { a, b } = l.0 { vec![(a, b)] } else if let Trace::Run(p) = &l.0 { p.windows(2).map(|w| (w[0], w[1])).collect() } else { vec![] }).collect();
        let level: Vec<(f64, f64, f64)> = straight.iter().filter(|(a, b)| (a.y - b.y).abs() < 0.05).map(|(a, b)| (a.y, a.x.min(b.x), a.x.max(b.x))).collect();
        let upright: Vec<(f64, f64, f64)> = straight.iter().filter(|(a, b)| (a.x - b.x).abs() < 0.05).map(|(a, b)| (a.x, a.y.min(b.y), a.y.max(b.y))).collect();
        // several pieces on one line count together
        let long = |l: &[(f64, f64, f64)], whole: f64| -> Vec<f64> { l.iter().map(|x| x.0).filter(|at| {
            let mut row: Vec<(f64, f64)> = l.iter().filter(|x| (x.0 - at).abs() < 0.05).map(|x| (x.1, x.2)).collect();
            row.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut sum, mut to) = (0.0, f64::MIN);
            for (a, b) in row { sum += (b - a.max(to)).max(0.0); to = to.max(b); }
            sum > 0.7 * whole
        }).collect() };
        let (ys, xs) = (long(&level, b.w()), long(&upright, b.h()));
        let low = |l: &[f64], to: f64| l.iter().copied().filter(|v| *v < 0.2 * to).fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
        let high = |l: &[f64], to: f64| l.iter().copied().filter(|v| *v > 0.6 * to).fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.min(v))));
        let inner = Rect { min: Vec2::new(low(&xs, size.x).unwrap_or(10.0), low(&ys, size.y).unwrap_or(10.0)), max: Vec2::new(high(&xs, size.x).unwrap_or(size.x - 10.0), high(&ys, size.y).unwrap_or(size.y - 10.0)) };

        // what lies inside and hangs together is a block that is taken
        let on_frame = |r: &Rect| r.min.x > inner.max.x - 0.1 || r.max.x < inner.min.x + 0.1 || r.min.y > inner.max.y - 0.1 || r.max.y < inner.min.y + 0.1 || (r.w() < 0.1 && (r.h() > 0.9 * inner.h())) || (r.h() < 0.1 && r.w() > 0.9 * inner.w());
        let mut keep: Vec<Rect> = lines.iter().map(|l| bounds(&l.0)).chain(words.iter().map(|w| Rect::of(w.set(&w.text, w.h).frame()))).filter(|r| !on_frame(r)).collect();
        loop {
            let n = keep.len();
            let mut out: Vec<Rect> = vec![];
            for r in keep { match out.iter_mut().find(|o| o.grown(1.0).meets(&r)) { Some(o) => *o = o.with(&r), None => out.push(r) } }
            keep = out;
            if keep.len() == n { break; }
        }
        let clip = |r: Rect| Rect { min: r.min.max(inner.min), max: r.max.min(inner.max) };
        // something behind the whole sheet, as a mark in the paper, takes nothing
        let keep: Vec<Rect> = keep.into_iter().map(clip).filter(|r| !r.is_empty() && r.w() * r.h() < 0.6 * inner.w() * inner.h()).collect();
        // up to the next line beside it
        let room = |w: &Word| {
            if w.turn != 0.0 { return 0.0; }
            let y = w.at.y - 0.5 * w.h;
            let sides = |from: f64| { let l: Vec<f64> = upright.iter().filter(|u| u.1 < y && u.2 > y).map(|u| u.0).collect(); (l.iter().copied().filter(|x| *x < from).fold(0.0, f64::max), l.iter().copied().filter(|x| *x > from).fold(size.x, f64::min)) };
            let (l, r) = sides(w.at.x);
            if w.side < 0.25 { r - w.at.x - 1.0 } else if w.side > 0.75 { w.at.x - l - 1.0 } else { 2.0 * (r - w.at.x).min(w.at.x - l) - 2.0 }
        };
        for i in 0..words.len() { if !(words[i].room > 0.0) { words[i].room = room(&words[i]).max(0.0); } }
        Ok(Self { size, lines, words, inner, keep })
    }
    /// The box in which the title block stands: the one with the most fields, else the lower right corner.
    fn block(&self) -> Rect {
        let fields = |r: &Rect| self.words.iter().filter(|w| r.grown(1.0).has(w.at)).map(|w| 1 + 10 * named(&w.text).len()).sum::<usize>();
        self.keep.iter().filter(|r| r.w() > 40.0 && r.h() > 8.0).max_by_key(|r| fields(r)).copied().unwrap_or(Rect::new(self.inner.max.x, self.inner.max.y, 0.0, 0.0))
    }
}

impl Word {
    /// With these words instead, smaller where they are too long.
    fn set(&self, t: &str, h: f64) -> Text {
        let w = text_width(t, h);
        let h = if self.room > 0.0 && w > self.room { h * self.room / w } else { h };
        let d = polar(1.0, -self.turn) * (self.side * text_width(t, h));
        Text { turn: self.turn, ..Text::new(self.at - d, t, h) }
    }
}

impl Sheet {
    /// The frame somebody drew for this paper.
    pub fn page(&self) -> Option<&Page> { let s = self.size(); self.template.as_ref()?.pages.iter().find(|p| p.size.dist(s) < 0.5) }
    /// The box of the title block.
    pub(crate) fn own_block(&self) -> Option<Rect> { self.page().map(Page::block) }

    /// The fields this sheet has besides the usual ones, and what stands in them.
    pub fn more(&self) -> Vec<(String, String)> {
        let mut l = self.template.as_ref().map_or(vec![], |t| t.more.clone());
        for p in self.template.iter().flat_map(|t| &t.pages) { for w in &p.words { for n in named(&w.text) { if means(n).is_none() && !l.iter().any(|m| same(&m.0, n)) { l.push((n.to_string(), String::new())); } } } }
        // what a rule asks for needs a place where it can stand
        for n in self.rules.iter().flat_map(|r| r.fields()) { if !l.iter().any(|m| same(&m.0, n)) { l.push((n.clone(), String::new())); } }
        for m in &mut l { if let Some(o) = self.title.more.iter().find(|o| same(&o.0, &m.0)) { m.1.clone_from(&o.1); } }
        l
    }
    /// Writes into one of them.
    pub fn set_more(&mut self, name: &str, to: &str) {
        let plain = self.template.as_ref().and_then(|t| t.more.iter().find(|m| same(&m.0, name))).map_or("", |m| m.1.as_str()) == to;
        self.title.more.retain(|m| !same(&m.0, name));
        if !plain { self.title.more.push((name.into(), to.into())); }
    }
    /// Another look, or the usual one. Everything keeps its place as well as it can.
    pub fn set_template(&mut self, all: &Solids, t: Option<Arc<Template>>) {
        if self.template == t { return; }
        self.over(all, (t, self.rules.clone()), (self.paper, self.upright), None, self.third);
    }

    /// Another company's rules. Only the fields they ask for change how the sheet looks.
    pub fn set_rules(&mut self, all: &Solids, r: Option<Arc<crate::rules::Rules>>) {
        let fields = |r: &Option<Arc<crate::rules::Rules>>| r.iter().flat_map(|r| r.fields().cloned().collect::<Vec<_>>()).collect::<Vec<_>>();
        if fields(&self.rules) == fields(&r) { self.rules = r; return; }
        self.over(all, (self.template.clone(), r), (self.paper, self.upright), Some(self.scale), self.third);
    }

    /// A field of the title block at a place of the paper: its number in [`Cell::ALL`], and after those the ones of [`Sheet::more`].
    pub fn cell_at(&self, at: Vec2) -> Option<u8> { (0..Cell::ALL.len() + self.more().len()).find(|i| self.field_box(*i).has(at)).map(|i| i as u8) }
    /// Where it lies.
    pub fn field_box(&self, i: usize) -> Rect {
        let more = self.more();
        let Some(p) = self.page() else {
            return match Cell::ALL.get(i) { Some(c) => self.cell_box(*c), None => self.more_box(i - Cell::ALL.len()) };
        };
        let is = |n: &str| match (Cell::ALL.get(i), means(n)) { (Some(c), Some(Means::Cell(m))) => *c == m, (Some(Cell::Page), Some(Means::Sheet)) => true, (None, None) => more.get(i - Cell::ALL.len()).is_some_and(|m| same(&m.0, n)), _ => false };
        let Some(w) = p.words.iter().find(|w| named(&w.text).into_iter().any(is)) else { return Rect::EMPTY };
        let r = w.room.max(4.0 * w.h);
        Rect::new(w.at.x - w.side * r, w.at.y - 1.3 * w.h, r, 1.7 * w.h)
    }

    /// What stands for a name in curly brackets.
    fn field(&self, all: &Solids, n: &str) -> String {
        let t = &self.title;
        match means(n) {
            Some(Means::Cell(Cell::Angle)) => Cell::Angle.label(self.third).into(),
            Some(Means::Cell(Cell::Page)) => format!("{} of {}", t.page, t.pages.max(t.page)),
            Some(Means::Sheet) => t.page.to_string(),
            Some(Means::Cell(c)) => self.cell(c, all),
            Some(Means::Company) => self.template.as_ref().map_or(String::new(), |t| t.company.clone()),
            Some(Means::Logo) => String::new(),
            Some(Means::Pages) => t.pages.max(t.page).to_string(),
            Some(Means::Paper) => self.paper.name().into(),
            Some(Means::Unit) => self.unit.name().into(),
            None => self.more().into_iter().find(|m| same(&m.0, n)).map_or(String::new(), |m| m.1),
        }
    }
    /// The frame somebody drew, with everything filled in.
    pub(crate) fn own_frame(&self, all: &Solids, page: &Page, out: &mut Vec<Item>) {
        for (t, pen) in &page.lines { out.push(Item { of: Tag::Frame, layer: Layer::Frame, draw: Draw::Line { trace: t.clone(), pen: *pen, dash: crate::drawing::Dash::None } }); }
        let more = self.more();
        for w in &page.words {
            let l = named(&w.text);
            if l.iter().any(|n| means(n) == Some(Means::Logo)) {
                if let Some(g) = self.template.as_ref().and_then(|t| t.logo.as_ref()) { let (h, r) = (3.0 * w.h, if w.room > 0.0 { w.room } else { 60.0 }); let wide = r.min(h * g.wide); g.put(&Rect::new(w.at.x - w.side * wide, w.at.y - h, wide, h), out); }
                continue;
            }
            let t: String = pieces(&w.text).into_iter().map(|p| match p { Ok(n) => self.field(all, n), Err(t) => t.to_string() }).collect();
            let of = l.first().and_then(|n| match means(n) { Some(Means::Cell(c)) => Cell::ALL.iter().position(|x| *x == c), Some(Means::Sheet) => Cell::ALL.iter().position(|x| *x == Cell::Page), None => more.iter().position(|m| same(&m.0, n)).map(|i| Cell::ALL.len() + i), _ => None }).map_or(Tag::Frame, |i| Tag::Title(i as u8));
            if !t.trim().is_empty() { out.push(Item { of, layer: Layer::Frame, draw: Draw::Text(w.set(&t, w.h)) }); }
        }
    }

    // ---- above the usual block ----

    /// How high the row with the company is, and how many rows of fields are below it.
    fn above(&self) -> (f64, usize) { (if self.template.as_ref().is_some_and(|t| t.logo.is_some() || !t.company.trim().is_empty()) { 14.0 } else { 0.0 }, self.more().len().div_ceil(3)) }
    /// How much higher the usual block is with it.
    pub(crate) fn extra(&self) -> f64 { let (a, n) = self.above(); a + 12.0 * n as f64 }
    fn more_box(&self, i: usize) -> Rect { let (b, n) = (self.block(), self.more().len()); let row = i / 3; let many = (n - 3 * row).clamp(1, 3) as f64; let w = b.w() / many; Rect::new(b.min.x + w * (i % 3) as f64, b.min.y + self.above().0 + 12.0 * row as f64, w, 12.0) }
    pub(crate) fn company(&self, p: &mut Pen, b: &Rect) {
        let (high, _) = self.above();
        if high > 0.0 && let Some(t) = self.template.clone() {
            let x = t.logo.as_ref().map_or(0.0, |g| g.put(&Rect::new(b.min.x + 2.0, b.min.y + 2.0, 70.0, high - 4.0), p.out) + 3.0);
            p.fitted(Tag::Frame, Vec2::new(b.min.x + 2.0 + x, b.min.y + 0.5 * high + 2.5), &t.company, 5.0, b.w() - x - 4.0);
            p.line(Tag::Frame, Vec2::new(b.min.x, b.min.y + high), Vec2::new(b.max.x, b.min.y + high), p.thin);
        }
        for (i, (name, v)) in self.more().into_iter().enumerate() {
            let (r, tag) = (self.more_box(i), Tag::Title((Cell::ALL.len() + i) as u8));
            if i % 3 > 0 { p.line(Tag::Frame, r.min, Vec2::new(r.min.x, r.max.y), p.thin); }
            if i % 3 == 0 { p.line(Tag::Frame, Vec2::new(b.min.x, r.max.y), Vec2::new(b.max.x, r.max.y), p.thin); }
            p.fitted(tag, Vec2::new(r.min.x + 1.6, r.min.y + 3.4), &name, 1.8, r.w() - 3.0);
            p.fitted(tag, Vec2::new(r.min.x + 2.0, r.max.y - 3.0), &v, 3.5, r.w() - 4.0);
        }
    }

    /// The usual frame on this paper with the names of its fields in curly brackets, for somebody who wants to change it in another program.
    pub fn example(&self) -> Drawing {
        let mut s = Self::new(self.paper, self.upright);
        s.third = self.third;
        s.template = Some(Arc::new(Template { company: "{company}".into(), logo: self.template.as_ref().and_then(|t| t.logo.clone()), more: self.more(), ..Template::default() }));
        for (c, n) in [(Cell::Title, "{title}"), (Cell::Number, "{number}"), (Cell::Revision, "{revision}"), (Cell::Material, "{material}"), (Cell::Mass, "{mass}"), (Cell::By, "{drawn by}"), (Cell::Date, "{date}"), (Cell::Tolerances, "{tolerances}"), (Cell::Surfaces, "{surfaces}"), (Cell::Edges, "{edges}")] {
            let t = &mut s.title;
            *match c { Cell::Title => &mut t.title, Cell::Number => &mut t.number, Cell::Revision => &mut t.revision, Cell::Material => &mut t.material, Cell::Mass => &mut t.mass, Cell::By => &mut t.by, Cell::Date => &mut t.date, Cell::Tolerances => &mut t.tolerances, Cell::Surfaces => &mut t.surfaces, _ => &mut t.edges } = n.into();
        }
        for (n, _) in s.more() { s.set_more(&n, &format!("{{{n}}}")); }
        let mut d = s.draw(&Solids::new(&[]));
        for i in &mut d.items { if let (Tag::Title(c), Draw::Text(t)) = (i.of, &mut i.draw) { match Cell::ALL.get(c as usize) { Some(Cell::Scale) if t.h > 2.0 => t.text = "{scale}".into(), Some(Cell::Page) if t.h > 2.0 => t.text = "{sheet} of {sheets}, {paper}".into(), _ => {} } } }
        // the logo leaves its name where it stands, a third as high
        let sign = |i: &Item| i.of == Tag::Frame && matches!(i.draw, Draw::Fill { .. });
        let on = d.items.iter().filter(|i| sign(i)).map(Item::bounds).fold(Rect::EMPTY, |a, b| a.with(&b));
        if !on.is_empty() {
            d.items.retain(|i| !sign(i));
            d.items.push(Item { of: Tag::Frame, layer: Layer::Frame, draw: Draw::Text(Text::new(Vec2::new(on.min.x, on.max.y), "{logo}", on.h() / 3.0)) });
        }
        d.name = "Frame".into();
        d
    }
}

fn same(a: &str, b: &str) -> bool { a.trim().eq_ignore_ascii_case(b.trim()) }

//! Words as flat shapes. Every letter becomes lines and arcs, so that the walls of an engraving are plain and round faces,
//! as a milling machine and every other CAD program like them.
use ecad_say::{Said, say};
use crate::shape::{Shape, extent};
use app_doc::steps::{Stand, Stroke};
use app_sketch::{Piece, Point2, PointId, Refusal, Sketch};
use harfrust::{ShaperData, ShaperInstance, UnicodeBuffer};
use kern_math::Vec2;
use skrifa::instance::{Location, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// The letters that the program brings along.
pub static FONT: &[u8] = include_bytes!("../../app/assets/fonts/UbuntuSans.ttf");

/// A letter in its place. What belongs together, as an i and its dot, is one.
#[derive(Clone, Debug, PartialEq)]
pub struct Letter {
    /// A thousand for every line, and one for every sign in it that can be seen.
    pub no: u32,
    pub sign: String,
    /// The middle of the box around it.
    pub mid: Point2,
    /// Their lines are counted through, from 1.
    pub shapes: Vec<Shape>,
}
impl Letter {
    /// The line of the text it stands in, from 0.
    pub fn row(&self) -> usize { self.no as usize / 1000 }
}

/// More signs than this do not fit on any part, and take too long.
const MOST: usize = 400;
/// How far an arc may be from the curve it stands for, for letters that are 1 high: less than 0.02 mm where they are 6 high.
const OFF: f64 = 0.003;
/// From one line to the next, for letters that are 1 high.
pub(crate) const LINE: f64 = 1.75;

fn weight(s: &Stroke) -> u16 { match s { Stroke::Thin => 250, Stroke::Normal => 450, Stroke::Bold => 700 } }

/// Collects an outline: closed runs of lines and arcs. A row of curves that go on smoothly waits in `row` until all of it is
/// known: a font cuts its curves into many short ones, and one arc often stands for several of them.
struct Pen { off: f64, at: Point2, first: Point2, row: Vec<[Point2; 3]>, run: Vec<Piece>, runs: Vec<Vec<Piece>> }
fn pt(x: f32, y: f32) -> Point2 { Point2::new(x as f64, y as f64) }
/// A place on a curve with one control point.
fn on([a, c, b]: [Point2; 3], t: f64) -> Point2 { let s = 1.0 - t; a * (s * s) + c * (2.0 * s * t) + b * (t * t) }
/// The directions at its two ends.
fn ends([a, c, b]: [Point2; 3]) -> Option<(Vec2, Vec2)> { let w = b - a; Some(((c - a).normalized().or(w.normalized())?, (b - c).normalized().or(w.normalized())?)) }
/// Two curves with less than this between their directions go on smoothly: 6 degrees.
const SMOOTH: f64 = 0.1;

impl Pen {
    fn new(off: f64) -> Self { Self { off, at: Point2::ZERO, first: Point2::ZERO, row: vec![], run: vec![], runs: vec![] } }
    fn line(&mut self, to: Point2) { self.lay(); if to.dist(self.at) > 1e-7 { self.run.push(Piece::Line { a: self.at, b: to }); self.at = to; } }
    /// A curve with one control point.
    fn quad(&mut self, c: Point2, to: Point2) {
        let q = [self.row.last().map_or(self.at, |q| q[2]), c, to];
        if to.dist(q[0]) < 1e-7 { return; }
        if let Some(l) = self.row.last() && !ends(*l).zip(ends(q)).is_some_and(|((_, u), (v, _))| u.dot(v) > 0.0 && u.cross(v).abs() < SMOOTH) { self.lay(); }
        self.row.push(q);
    }
    /// Lays lines and arcs along the curves that wait.
    fn lay(&mut self) {
        let row = std::mem::take(&mut self.row);
        let mut i = 0;
        while i < row.len() {
            // as many of them as one line or two arcs can stand for
            let fit = (i + 1..=row.len()).rev().find_map(|j| Some((j, self.fit(&row[i..j])?)));
            match fit { Some((j, l)) => { self.run.extend(l); i = j; } None => { self.halve(row[i], 0); i += 1; } }
            self.at = row[i - 1][2];
        }
    }
    fn halve(&mut self, q: [Point2; 3], deep: u32) {
        if let Some(l) = self.fit(&[q]) { self.run.extend(l); return; }
        if deep > 6 { self.run.push(Piece::Line { a: q[0], b: q[2] }); return; }
        let ([a, c, b], h) = (q, on(q, 0.5));
        self.halve([a, (a + c) * 0.5, h], deep + 1);
        self.halve([h, (c + b) * 0.5, b], deep + 1);
    }
    /// One line, one arc or two arcs that leave the first of some curves and reach the last one in their directions.
    fn fit(&self, row: &[[Point2; 3]]) -> Option<Vec<Piece>> {
        const N: usize = 8;
        let (a, b) = (row.first()?[0], row.last()?[2]);
        let (u, v, w) = (ends(*row.first()?)?.0, ends(*row.last()?)?.1, b - a);
        let along = || row.iter().flat_map(|q| (1..=N).map(|i| on(*q, i as f64 / N as f64)));
        let line = Piece::Line { a, b };
        // a straight one may be a little less exact: nobody sees its ends turn
        if w.norm() > 1e-7 && along().all(|p| line.distance(p) < self.off * 0.7) { return Some(vec![line]); }
        // both arcs reach equally far to the corner between their ends and the place where they meet
        let (s, k) = (w.dot(u + v), 1.0 - u.dot(v));
        let d = w.norm2() / ((s * s + 2.0 * k * w.norm2()).sqrt() + s);
        if !(d > 0.0 && d < 1e3 * w.norm()) { return None; }
        let m = (a + b + (u - v) * d) * 0.5;
        // one that is nearly straight is a line
        let flat = |g: Option<Piece>, a: Point2, b: Point2| g.filter(|g| matches!(g, Piece::Arc { r, .. } if a.dist(b).powi(2) / (8.0 * r) > self.off * 0.2)).unwrap_or(Piece::Line { a, b });
        let (g, h) = (flat(arc(a, u, m), a, m), flat(arc_back(m, b, v), m, b));
        let half = |g: &Piece| g.sweep().abs() < 3.0;
        if !(half(&g) && half(&h)) { return None; }
        // the curves lie on the arcs, and so do the arcs on the curves
        if !along().all(|p| g.distance(p).min(h.distance(p)) < self.off) { return None; }
        let l: Vec<Point2> = std::iter::once(a).chain(along()).collect();
        let near = |p: Point2| l.windows(2).map(|w| Piece::Line { a: w[0], b: w[1] }.distance(p)).fold(f64::INFINITY, f64::min);
        if ![(&g, 0.5), (&g, 1.0), (&h, 0.5)].iter().all(|(g, t)| near(g.at(*t).0) < self.off * 2.0) { return None; }
        // often they are one
        if let (Piece::Arc { c, r, left, .. }, Piece::Arc { c: o, r: s, left: l, .. }) = (&g, &h) && left == l && c.dist(*o) < self.off * 0.1 && (r - s).abs() < self.off * 0.1 && let Some(one) = arc(a, u, b) { return Some(vec![one]); }
        Some(vec![g, h])
    }
}
/// The arc from `a` in direction `d` to `b`.
pub(crate) fn arc(a: Point2, d: Vec2, b: Point2) -> Option<Piece> {
    let (n, w) = (d.normalized()?.perp(), b - a);
    let h = w.dot(n);
    if h.abs() < 1e-9 { return None; }
    let r = w.norm2() / (2.0 * h);
    Some(Piece::Arc { a, b, c: a + n * r, r: r.abs(), left: r > 0.0, full: false })
}
/// The arc from `a` to `b` that arrives in direction `d`.
pub(crate) fn arc_back(a: Point2, b: Point2, d: Vec2) -> Option<Piece> { let Piece::Arc { c, r, left, .. } = arc(b, -d, a)? else { return None }; Some(Piece::Arc { a, b, c, r, left: !left, full: false }) }

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) { self.close(); self.at = pt(x, y); self.first = self.at; }
    fn line_to(&mut self, x: f32, y: f32) { self.line(pt(x, y)); }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) { self.quad(pt(cx, cy), pt(x, y)); }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        // a curve with two control points as four with one
        let (p, a, b, q) = (self.row.last().map_or(self.at, |q| q[2]), pt(ax, ay), pt(bx, by), pt(x, y));
        let at = |t: f64| { let s = 1.0 - t; p * (s * s * s) + a * (3.0 * s * s * t) + b * (3.0 * s * t * t) + q * (t * t * t) };
        let way = |t: f64| { let s = 1.0 - t; (a - p) * (s * s) + (b - a) * (2.0 * s * t) + (q - b) * (t * t) };
        for i in 0..4 {
            let (t0, t1) = (i as f64 / 4.0, (i + 1) as f64 / 4.0);
            let (u, v, d0, d1) = (at(t0), at(t1), way(t0), way(t1));
            let k = d0.cross(d1);
            let c = if k.abs() < 1e-9 { (u + v) * 0.5 } else { u + d0 * ((v - u).cross(d1) / k) };
            self.quad(c, v);
        }
    }
    fn close(&mut self) { self.lay(); let f = self.first; if !self.run.is_empty() { self.line(f); let r = std::mem::take(&mut self.run); if r.len() > 1 { self.runs.push(r); } } }
}

/// How often a closed run goes around a place, with its direction.
fn around(run: &[Piece], p: Point2) -> i32 {
    let mut n = 0;
    for g in run {
        for w in g.trace(0.0, 1.0).windows(2) {
            let (a, b) = (w[0], w[1]);
            if (a.y <= p.y) != (b.y <= p.y) { let left = (b - a).cross(p - a); if b.y > a.y && left > 0.0 { n += 1; } else if b.y < a.y && left < 0.0 { n -= 1; } }
        }
    }
    n
}

/// The shapes that the runs of an outline enclose together. Fonts often draw a letter with strokes that lie over each other.
fn enclosed(runs: &[Vec<Piece>]) -> Result<Vec<Shape>, Said> {
    let mut sk = Sketch::new();
    let no = |e: Refusal| e.why;
    for r in runs {
        let first = sk.add_point(r[0].start()).map_err(no)?;
        let mut last: PointId = first;
        for (i, g) in r.iter().enumerate() {
            let to = if i + 1 == r.len() { first } else { sk.add_point(g.end()).map_err(no)? };
            match *g { Piece::Line { .. } => sk.line(last, to), Piece::Arc { c, left: true, .. } => sk.arc(c, last, to), Piece::Arc { c, .. } => sk.arc(c, to, last), Piece::Free(ref f) => sk.free_piece(&f.exact(), last, to).map(|m| m.ents[0]) }.map_err(no)?;
            last = to;
        }
    }
    let all = sk.regions();
    let solid: Vec<usize> = all.list.iter().enumerate().filter(|(_, q)| { let p = q.point_inside(); runs.iter().map(|r| around(r, p)).sum::<i32>() != 0 }).map(|q| q.0).collect();
    Ok(all.merge(&solid).iter().map(Shape::of).collect())
}

/// The font with its letters, one weight of it. What was drawn once is kept for the whole program: a text is set
/// again with every key that is pressed.
struct Set { font: FontRef<'static>, weight: u16, place: Location }
type Known = BTreeMap<(u16, u32), Arc<Vec<Shape>>>;
static KNOWN: Mutex<Known> = Mutex::new(BTreeMap::new());

impl Set {
    fn new(s: &Stroke) -> Result<Self, Said> {
        let font = FontRef::new(FONT).map_err(|_| say!("The letters of the program cannot be read"))?;
        let weight = weight(s);
        let place = font.axes().location([("wght", weight as f32)]);
        Ok(Self { font, weight, place })
    }
    fn has(&self, c: char) -> bool { c.is_whitespace() || self.font.charmap().map(c).is_some() }
    /// In the units of the font, standing at zero.
    fn drawn(&self, id: u32) -> Result<Arc<Vec<Shape>>, Said> {
        let key = (self.weight, id);
        if let Some(l) = KNOWN.lock().ok().and_then(|k| k.get(&key).cloned()) { return Ok(l); }
        let mut pen = Pen::new(OFF * 700.0);
        if let Some(o) = self.font.outline_glyphs().get(GlyphId::new(id)) { o.draw(DrawSettings::unhinted(Size::unscaled(), &self.place), &mut pen).map_err(|_| say!("A letter cannot be drawn"))?; }
        pen.close();
        let l = Arc::new(if pen.runs.is_empty() { vec![] } else { enclosed(&pen.runs)? });
        if let Ok(mut k) = KNOWN.lock() { k.insert(key, l.clone()); }
        Ok(l)
    }
    fn box_of(&self, c: char) -> Result<(Point2, Point2), Said> { Ok(extent(&self.drawn(self.font.charmap().map(c).map_or(0, |g| g.to_u32()))?)) }
    /// How high a capital letter is, in the units of the font.
    fn cap(&self) -> Result<f64, Said> { let (lo, hi) = self.box_of('H')?; Ok(hi.y - lo.y) }
}

/// How wide a stroke is where letters are `tall`. A nozzle or a cutter has to fit into it.
pub fn stroke(s: &Stroke, tall: f64) -> f64 { Set::new(s).and_then(|f| { let (lo, hi) = f.box_of('I')?; Ok((hi.x - lo.x) / f.cap()? * tall) }).unwrap_or(0.0) }

/// How high the line `row` of a text with this many lines stands over the middle of all of them.
pub fn base(rows: usize, row: usize, tall: f64) -> f64 { tall * (((rows.max(1) - 1) as f64 * LINE + 1.0) / 2.0 - 1.0 - row as f64 * LINE) }

/// Sets a text. `tall` is how high a capital letter is. The lines stand below each other, all of them together with their
/// middle at the height of `at`; `stand` says whether they begin there, end there or have their middle there.
pub fn set(text: &str, tall: f64, strokes: &Stroke, stand: &Stand, at: Point2, turn: f64) -> Result<Vec<Letter>, Said> {
    if text.chars().count() > MOST { return Err(say!("That is too long: a text has at most {MOST} signs")); }
    let f = Set::new(strokes)?;
    // the sign for a diameter stands as tall as the numbers behind it, as everywhere in the program
    let text = &text.replace(['⌀', '∅'], "Ø");
    if let Some(c) = text.chars().find(|c| !f.has(*c)) { return Err(say!("The sign {c} is not in this font")); }
    let cap = f.cap()?;
    let data = ShaperData::new(&f.font);
    let inst = ShaperInstance::from_variations(&f.font, [("wght", f.weight as f32)]);
    let shaper = data.shaper(&f.font).instance(Some(&inst)).build();
    let k = tall / cap;
    let (s, c) = turn.to_radians().sin_cos();
    let rows: Vec<&str> = text.lines().collect();
    let mut out = vec![];
    for (row, line) in rows.iter().enumerate() {
        let mut b = UnicodeBuffer::new();
        b.push_str(line);
        b.guess_segment_properties();
        let g = shaper.shape(b, &[]);
        // the signs of the line, with what belongs to one of them together
        let mut signs: Vec<(usize, Vec<Shape>)> = vec![];
        let mut x = 0.0;
        for (i, p) in g.glyph_infos().iter().zip(g.glyph_positions()) {
            let to = Vec2::new(x + p.x_offset as f64, p.y_offset as f64);
            x += p.x_advance as f64;
            let l: Vec<Shape> = f.drawn(i.glyph_id)?.iter().map(|q| q.moved(1.0, |p| p + to)).collect();
            if l.is_empty() { continue; }
            match signs.last_mut() { Some(r) if r.0 == i.cluster as usize => r.1.extend(l), _ => signs.push((i.cluster as usize, l)) }
        }
        let Some((lo, hi)) = signs.iter().map(|r| extent(&r.1)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) else { continue };
        // what can be seen begins at the place, not the room that a font leaves before a letter
        let off = -match stand { Stand::Left => lo.x, Stand::Middle => (lo.x + hi.x) / 2.0, Stand::Right => hi.x };
        let base = base(rows.len(), row, cap);
        let to = |q: Point2| { let (u, v) = ((q.x + off) * k, (q.y + base) * k); Point2::new(at.x + u * c - v * s, at.y + u * s + v * c) };
        for (i, (from, shapes)) in signs.iter().enumerate() {
            let end = signs.get(i + 1).map_or(line.len(), |n| n.0).max(*from);
            let (lo, hi) = extent(shapes);
            let mut n = 0;
            let mut count = |q: Shape| { let mut row = |r: Vec<(u32, Piece)>| r.into_iter().map(|p| { n += 1; (n, p.1) }).collect::<Vec<_>>(); Shape { outer: row(q.outer), holes: q.holes.into_iter().map(row).collect() } };
            out.push(Letter { no: row as u32 * 1000 + i as u32, sign: line.get(*from..end).unwrap_or("").trim().into(), mid: to((lo + hi) * 0.5), shapes: shapes.iter().map(|q| count(q.moved(k, to))).collect() });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn of(t: &str) -> Vec<Letter> { set(t, 10.0, &Stroke::Normal, &Stand::Left, Point2::ZERO, 0.0).unwrap() }
    fn all(l: &[Letter]) -> Vec<Shape> { l.iter().flat_map(|l| l.shapes.clone()).collect() }
    fn area(s: &Shape) -> f64 {
        let one = |r: &[(u32, Piece)]| r.iter().flat_map(|p| { let l = p.1.trace(0.0, 1.0); l.windows(2).map(|w| w[0].cross(w[1]) / 2.0).collect::<Vec<_>>() }).sum::<f64>();
        one(&s.outer).abs() - s.holes.iter().map(|h| one(h).abs()).sum::<f64>()
    }

    /// Every sign of the font against its outline alone: counted at many places, without cutting anything.
    #[test]
    fn every_sign_is_filled_as_the_font_wants_it() {
        use rayon::prelude::*;
        /// The outline as the font gives it, in short straight steps.
        #[derive(Default)]
        struct Steps { at: Point2, first: Point2, l: Vec<(Point2, Point2)> }
        impl Steps { fn go(&mut self, to: Point2) { self.l.push((self.at, to)); self.at = to; } }
        impl OutlinePen for Steps {
            fn move_to(&mut self, x: f32, y: f32) { self.at = pt(x, y); self.first = self.at; }
            fn line_to(&mut self, x: f32, y: f32) { self.go(pt(x, y)); }
            fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) { let q = [self.at, pt(cx, cy), pt(x, y)]; for i in 1..=8 { self.go(on(q, i as f64 / 8.0)); } }
            fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) { panic!("this font has none of them"); }
            fn close(&mut self) { self.go(self.first); }
        }
        let mut bad: Vec<String> = [Stroke::Thin, Stroke::Normal, Stroke::Bold].par_iter().flat_map(|s| {
            let f = Set::new(s).unwrap();
            let signs: Vec<(u32, u32)> = f.font.charmap().mappings().map(|(c, g)| (c, g.to_u32())).filter(|(c, _)| *c < 0x180 || *s == Stroke::Normal).collect();
            assert!(signs.len() > if *s == Stroke::Normal { 800 } else { 280 }, "{}", signs.len());
            signs.into_par_iter().filter_map(|(c, id)| {
                let name = format!("{} (U+{c:04X}) {s:?}", char::from_u32(c).unwrap_or('?'));
                let f = Set::new(s).unwrap();
                let mut pen = Steps::default();
                f.font.outline_glyphs().get(GlyphId::new(id))?.draw(DrawSettings::unhinted(Size::unscaled(), &f.place), &mut pen).unwrap();
                let shapes = match f.drawn(id) { Ok(s) => s, Err(e) => return Some(format!("{name}: {}", e.english())) };
                if pen.l.is_empty() { return (!shapes.is_empty()).then(|| format!("{name}: something out of nothing")); }
                let turns = |p: Point2| pen.l.iter().map(|(a, b)| if (a.y <= p.y) == (b.y <= p.y) { 0 } else { let left = (*b - *a).cross(p - *a); if b.y > a.y && left > 0.0 { 1 } else if b.y < a.y && left < 0.0 { -1 } else { 0 } }).sum::<i32>();
                let (lo, hi) = pen.l.iter().fold((Point2::new(1e9, 1e9), Point2::new(-1e9, -1e9)), |b, g| (b.0.min(g.0), b.1.max(g.0)));
                // places that are spread evenly and never stand in a row, as rows would run along the strokes
                let (n, size) = (4000, hi - lo);
                let count = (0..n).filter(|i| turns(lo + Vec2::new(size.x * (*i as f64 + 0.5) / n as f64, size.y * (*i as f64 * 0.618033988749895).fract())) != 0).count();
                let (want, is) = (count as f64 / n as f64 * size.x * size.y, shapes.iter().map(area).sum::<f64>());
                // what the count may be off by, and what the arcs may be off by all around
                let fine = 0.008 * size.x * size.y + 0.35 * OFF * 700.0 * pen.l.iter().map(|(a, b)| a.dist(*b)).sum::<f64>();
                ((want - is).abs() > fine).then(|| format!("{name}: {is:.0} instead of {want:.0}, {:.2} % off, {} shapes", (want - is) / size.x / size.y * 100.0, shapes.len()))
            }).collect::<Vec<_>>()
        }).collect();
        bad.sort();
        assert!(bad.is_empty(), "{} signs are wrong:\n{}", bad.len(), bad.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
    }

    #[test]
    fn letters_have_the_right_shapes() {
        // letters, pieces and holes: what a stencil of them would show
        for (t, letters, pieces, holes) in [("I", 1, 1, 0), ("O", 1, 1, 1), ("B", 1, 1, 2), ("8", 1, 1, 2), ("i", 1, 2, 0), ("e", 1, 1, 1), ("A", 1, 1, 1), ("%", 1, 3, 2), ("M6 × 1", 4, 4, 1), ("ä", 1, 3, 1), ("⌀22 ±½°", 6, 0, 0)] {
            let l = of(t);
            let s = all(&l);
            assert_eq!(l.len(), letters, "{t}");
            if pieces > 0 { assert_eq!((s.len(), s.iter().map(|s| s.holes.len()).sum::<usize>()), (pieces, holes), "{t}"); }
        }
        // every piece goes on where the one before ends, and has a number of its own in its letter
        for l in of("Rust 2026 & gäg") {
            let mut seen = std::collections::BTreeSet::new();
            for s in &l.shapes { for r in std::iter::once(&s.outer).chain(&s.holes) { for (i, p) in r.iter().enumerate() { assert!(p.1.end().dist(r[(i + 1) % r.len()].1.start()) < 1e-9 && seen.insert(p.0), "{}", l.sign); } } }
        }
        // strong letters have more of everything, and their strokes are as wide as it says
        let sum = |s: &Stroke| all(&set("Upper link", 10.0, s, &Stand::Left, Point2::ZERO, 0.0).unwrap()).iter().map(area).sum::<f64>();
        assert!(sum(&Stroke::Bold) > sum(&Stroke::Normal) * 1.2 && sum(&Stroke::Normal) > sum(&Stroke::Thin) * 1.2);
        let (lo, hi) = extent(&all(&of("I")));
        assert!((hi.x - lo.x - stroke(&Stroke::Normal, 10.0)).abs() < 1e-9 && (0.8..2.0).contains(&stroke(&Stroke::Normal, 10.0)));
    }

    #[test]
    fn they_stand_where_they_should() {
        let put = |t: &str, stand: Stand, turn: f64| extent(&all(&set(t, 10.0, &Stroke::Normal, &stand, Point2::new(3.0, 4.0), turn).unwrap()));
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} instead of {b}");
        // as high as asked, and with the middle of the capitals at its place
        let (lo, hi) = put("HE", Stand::Left, 0.0);
        near(lo.x, 3.0); near(lo.y, -1.0); near(hi.y, 9.0);
        near(put("HE", Stand::Right, 0.0).1.x, 3.0);
        let (lo, hi) = put("HOLE", Stand::Middle, 0.0);
        near(lo.x + hi.x, 6.0);
        // turned by a quarter they go up
        let (lo, hi) = put("HE", Stand::Left, 90.0);
        near(lo.y, 4.0); near(lo.x, -2.0); near(hi.x, 8.0);
        // several lines have their middle there, an empty one takes its room too
        let (lo, hi) = put("H\nH", Stand::Left, 0.0);
        near(lo.y + hi.y, 8.0); near(hi.y - lo.y, 27.5);
        near(lo.y, 4.0 + base(2, 1, 10.0)); near(hi.y, 4.0 + base(2, 0, 10.0) + 10.0);
        let (lo, hi) = put("H\n\nH", Stand::Left, 0.0);
        near(hi.y - lo.y, 45.0);
        let l = of("Ab c\nd");
        assert_eq!(l.iter().map(|l| (l.no, l.sign.as_str())).collect::<Vec<_>>(), [(0, "A"), (1, "b"), (2, "c"), (1000, "d")]);
        assert!(l.iter().all(|l| { let (lo, hi) = extent(&l.shapes); l.mid.dist((lo + hi) * 0.5) < 1e-9 }));
        assert!(of(" \n ").is_empty() && of("").is_empty());
        let no = |t: &str| set(t, 5.0, &Stroke::Thin, &Stand::Left, Point2::ZERO, 0.0).unwrap_err();
        assert_eq!(no("a☃"), "The sign ☃ is not in this font");
        assert!(no(&"a".repeat(401)).contains("too long"));
    }
}

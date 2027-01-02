//! Patterns as files: DXF and SVG for a machine, PDF in true size for paper that is glued together.
use ecad_say::{plain, word};
use crate::pattern::{Cloth, Sewn};
use app_nest::{Ring, Way};
use app_paper::{Bent, Dash, Draw, Drawing, Item, Layer, Tag, Text, Trace, lines_dxf, pdf};
use kern_math::Vec2;
use std::fmt::Write as _;

/// Their names, their colours in a DXF and in an SVG. Cut last, as on a laser.
pub const LAYERS: [(&str, u32, &str); 5] = [("TEXT", 3, "#00a000"), ("THREAD", 4, "#00a0c0"), ("SEW", 5, "#0000ff"), ("MARK", 6, "#c000c0"), ("CUT", 1, "#ff0000")];
pub const TEXT: usize = 0;
pub const THREAD: usize = 1;
pub const SEW: usize = 2;
pub const MARK: usize = 3;
pub const CUT: usize = 4;

/// One line of a pattern, y upwards.
#[derive(Clone, Debug)]
pub struct Line { pub on: usize, pub at: Vec<(Vec2, f64)>, pub closed: bool }
impl Line {
    fn moved(mut self, by: Vec2) -> Self { for p in &mut self.at { p.0 = p.0 + by; } self }
    /// As short straight pieces, none further off than `tol`.
    pub fn dense(&self, tol: f64) -> Vec<Vec2> {
        let mut out = vec![];
        let way = Way(if self.closed { self.at.iter().chain(self.at.first()).copied().collect() } else { self.at.clone() });
        for p in way.pieces() {
            out.push(p.a);
            let Some((c, r)) = p.round() else { continue };
            let (s, d) = (p.sweep(), p.a - c);
            let n = (s.abs() / (2.0 * (1.0 - (tol / r).min(1.0)).acos()).max(1e-4)).ceil().clamp(1.0, 2000.0) as usize;
            for i in 1..n { let (b, a) = (s * i as f64 / n as f64).sin_cos(); out.push(c + Vec2::new(d.x * a - d.y * b, d.x * b + d.y * a)); }
        }
        if let Some(p) = way.0.last() { out.push(p.0); }
        out
    }
}
/// Everything that is drawn on one piece, letters as strokes.
pub fn lines(c: &Cloth) -> Vec<Line> {
    let straight = |l: &[Vec2]| -> Vec<(Vec2, f64)> { l.iter().map(|p| (*p, 0.0)).collect() };
    let ring = |on: usize, r: &Ring| Line { on, at: r.0.clone(), closed: true };
    let mut out = vec![];
    for w in &c.words {
        let mut t = Text::new(Vec2::ZERO, w.text.clone(), w.h);
        t.turn = w.turn;
        // letters are written for paper, where y runs down
        let (s, k) = w.turn.sin_cos();
        let half = (Vec2::new(k, s) * t.width() + Vec2::new(-s, k) * w.h) * 0.5;
        for l in t.strokes() { if l.len() > 1 { out.push(Line { on: TEXT, at: l.iter().map(|p| (w.at - half + Vec2::new(p.x, -p.y), 0.0)).collect(), closed: false }); } }
    }
    let [a, b] = c.thread;
    if let Some(d) = (b - a).normalized() {
        let h = (0.12 * a.dist(b)).clamp(1.0, 8.0);
        let head = |p: Vec2, d: Vec2| { let n = Vec2::new(-d.y, d.x); straight(&[p + d * h + n * (0.4 * h), p, p + d * h - n * (0.4 * h)]) };
        for at in [straight(&[a, b]), head(a, d), head(b, -d)] { out.push(Line { on: THREAD, at, closed: false }); }
    }
    out.extend(c.sewn.iter().map(|r| ring(SEW, r)));
    out.extend(c.marks.iter().map(|m| Line { on: MARK, at: straight(m), closed: false }));
    out.extend(c.holes.iter().chain([&c.cut]).map(|r| ring(CUT, r)));
    out.retain(|l| l.at.len() > 1);
    out
}

/// The pieces side by side in rows, the largest first, never turned: the thread stays upright. The lower left corner of everything is at zero.
pub fn arrange(s: &Sewn, wide: f64, gap: f64) -> (Vec<Vec2>, Vec2) {
    let size: Vec<(Vec2, Vec2)> = s.cloths.iter().map(|c| { let b = c.cut.bounds(); (b.lo, b.size()) }).collect();
    let mut order: Vec<usize> = (0..size.len()).collect();
    order.sort_by(|a, b| size[*b].1.y.total_cmp(&size[*a].1.y).then(a.cmp(b)));
    let mut out = vec![Vec2::ZERO; size.len()];
    // rows, each as high as its first piece
    let mut rows: Vec<(f64, f64, f64)> = vec![];
    let mut all = Vec2::ZERO;
    for i in order {
        let (lo, d) = size[i];
        let k = rows.iter().position(|r| r.2 + d.x <= wide && d.y <= r.1).unwrap_or_else(|| { let y = rows.last().map_or(0.0, |r| r.0 + r.1 + gap); rows.push((y, d.y, 0.0)); rows.len() - 1 });
        let r = &mut rows[k];
        out[i] = Vec2::new(r.2, r.0) - lo;
        r.2 += d.x + gap;
        all = Vec2::new(all.x.max(r.2 - gap), all.y.max(r.0 + d.y));
    }
    (out, all)
}
/// About as wide as high.
pub fn square(s: &Sewn, gap: f64) -> f64 { let l: Vec<Vec2> = s.cloths.iter().map(|c| c.cut.bounds().size()).collect(); l.iter().map(|d| (d.x + gap) * (d.y + gap)).sum::<f64>().sqrt().mul_add(1.1, 0.0).max(l.iter().map(|d| d.x).fold(0.0, f64::max)) }
fn placed(s: &Sewn, at: &[Vec2]) -> Vec<Line> { let mut l: Vec<Line> = s.cloths.iter().zip(at).flat_map(|(c, by)| lines(c).into_iter().map(|l| l.moved(*by))).collect(); l.sort_by_key(|l| l.on); l }

const GAP: f64 = 10.0;
pub fn dxf(s: &Sewn) -> String {
    let (at, _) = arrange(s, square(s, GAP), GAP);
    lines_dxf(&LAYERS.map(|l| (l.0, l.1)), &placed(s, &at).into_iter().map(|l| Bent { on: l.on, at: l.at, closed: l.closed }).collect::<Vec<_>>())
}
pub fn svg(s: &Sewn) -> String {
    let (at, d) = arrange(s, square(s, GAP), GAP);
    let num = |v: f64| { let s = format!("{v:.4}"); let s = s.trim_end_matches('0').trim_end_matches('.'); if s == "-0" { "0".to_string() } else { s.to_string() } };
    let p = |v: Vec2| format!("{} {}", num(v.x), num(d.y - v.y));
    let mut out = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n", w = num(d.x), h = num(d.y));
    for g in placed(s, &at).chunk_by(|a, b| a.on == b.on) {
        let q = LAYERS[g[0].on];
        let _ = writeln!(out, "<g class=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"0.1\">", q.0.to_lowercase(), q.2);
        for l in g {
            let mut d = format!("M{}", p(l.at[0].0));
            let n = if l.closed { l.at.len() } else { l.at.len() - 1 };
            for i in 0..n {
                let ((a, k), b) = (l.at[i], l.at[(i + 1) % l.at.len()].0);
                if k == 0.0 { let _ = write!(d, "L{}", p(b)); } else { let r = a.dist(b) * (1.0 + k * k) / (4.0 * k.abs()); let _ = write!(d, "A{r} {r} 0 {} {} {}", u8::from(k.abs() > 1.0), u8::from(k < 0.0), p(b), r = num(r)); }
            }
            if l.closed { d.push('Z'); }
            let _ = writeln!(out, "<path d=\"{d}\"/>");
        }
        out.push_str("</g>\n");
    }
    out.push_str("</svg>\n");
    out
}

/// What a PDF is printed on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Paper { #[default] A4, Letter, A3, A0, /** One page as large as everything together, for a plotter or a copy shop. */ One }
impl Paper {
    pub const ALL: [Paper; 5] = [Paper::A4, Paper::Letter, Paper::A3, Paper::A0, Paper::One];
    pub fn name(self) -> &'static str { match self { Paper::A4 => "A4", Paper::Letter => word!("Letter"), Paper::A3 => "A3", Paper::A0 => "A0", Paper::One => word!("One large page") } }
    pub fn size(self) -> Option<Vec2> { match self { Paper::A4 => Some(Vec2::new(210.0, 297.0)), Paper::Letter => Some(Vec2::new(215.9, 279.4)), Paper::A3 => Some(Vec2::new(297.0, 420.0)), Paper::A0 => Some(Vec2::new(841.0, 1189.0)), Paper::One => None } }
}
/// This much of every page stays free: printers do not reach it, and it is what the next page is glued onto.
pub const EDGE: f64 = 12.0;
/// More pages than this are a mistake.
pub const MOST: usize = 400;
/// What a page shows of everything.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page { pub row: usize, pub col: usize, /** Its lower left corner in the pattern, and what fits onto it. */ pub at: Vec2, pub size: Vec2 }
impl Page { pub fn name(&self) -> String { format!("{}{}", crate::pattern::letter(self.row), self.col + 1) } }

/// The pages for a pattern, and where the pieces lie on them. Empty pages are left out.
pub fn pages(s: &Sewn, paper: Paper) -> (Vec<Vec2>, Vec<Page>) {
    let Some(d) = paper.size() else { let (at, d) = arrange(s, square(s, GAP), GAP); return (at, vec![Page { row: 0, col: 0, at: Vec2::ZERO, size: d }]) };
    let d = d - Vec2::new(2.0 * EDGE, 2.0 * EDGE);
    // as many pages wide as need the fewest of them
    let widest = s.cloths.iter().map(|c| c.cut.bounds().size().x).fold(0.0, f64::max);
    let least = (widest / d.x).ceil().max(1.0) as usize;
    (least..least + 6).map(|n| {
        let (at, _) = arrange(s, n as f64 * d.x, GAP);
        let l: Vec<Vec<Vec2>> = s.cloths.iter().zip(&at).map(|(c, by)| Line { on: CUT, at: c.cut.0.clone(), closed: true }.moved(*by).dense(0.1)).collect();
        let mut on: std::collections::BTreeSet<(usize, usize)> = std::collections::BTreeSet::new();
        for l in &l {
            let (lo, hi) = l.iter().fold((Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(0.0, 0.0)), |a, p| (Vec2::new(a.0.x.min(p.x), a.0.y.min(p.y)), Vec2::new(a.1.x.max(p.x), a.1.y.max(p.y))));
            let to = |v: f64, d: f64| ((v - 1e-6) / d).max(0.0) as usize;
            for r in to(lo.y, d.y)..=to(hi.y, d.y) { for c in to(lo.x, d.x)..=to(hi.x, d.x) { let at = Vec2::new(c as f64 * d.x, r as f64 * d.y); if l.windows(2).any(|w| clip(w[0], w[1], at, at + d).is_some()) || inside(l, at + d * 0.5) { on.insert((r, c)); } } }
        }
        (at, on.into_iter().map(|(row, col)| Page { row, col, at: Vec2::new(col as f64 * d.x, row as f64 * d.y), size: d }).collect::<Vec<_>>())
    }).min_by_key(|p| p.1.len()).unwrap_or_default()
}
fn inside(l: &[Vec2], p: Vec2) -> bool { l.windows(2).filter(|w| (w[0].y > p.y) != (w[1].y > p.y) && p.x < w[0].x + (p.y - w[0].y) / (w[1].y - w[0].y) * (w[1].x - w[0].x)).count() % 2 == 1 }
/// What of a straight piece lies in a box.
fn clip(a: Vec2, b: Vec2, lo: Vec2, hi: Vec2) -> Option<(Vec2, Vec2)> {
    let (d, mut s, mut e) = (b - a, 0.0f64, 1.0f64);
    for (p, q) in [(-d.x, a.x - lo.x), (d.x, hi.x - a.x), (-d.y, a.y - lo.y), (d.y, hi.y - a.y)] {
        if p == 0.0 { if q < 0.0 { return None; } } else if p < 0.0 { s = s.max(q / p); } else { e = e.min(q / p); }
    }
    (s < e).then(|| (a + d * s, a + d * e))
}
/// Every page in true size. `name` stands on each of them. None if it would be more than [`MOST`] pages.
pub fn sheets(s: &Sewn, paper: Paper, name: &str) -> Option<Vec<Drawing>> {
    let (at, pages) = pages(s, paper);
    if pages.len() > MOST { return None; }
    let all: Vec<(usize, Vec<Vec2>)> = placed(s, &at).iter().map(|l| (l.on, l.dense(0.01))).collect();
    let many = pages.len();
    let has = |r: usize, c: usize| pages.iter().any(|p| (p.row, p.col) == (r, c));
    Some(pages.iter().enumerate().map(|(no, p)| {
        let (w, h) = (p.size.x + 2.0 * EDGE, p.size.y + 2.0 * EDGE);
        let on = |q: Vec2| Vec2::new(q.x - p.at.x + EDGE, h - EDGE - (q.y - p.at.y));
        let mut items = vec![];
        let mut line = |layer: Layer, l: Vec<Vec2>, pen: f64, dash: Dash| items.push(Item { of: Tag::Frame, layer, draw: Draw::Line { trace: if let [a, b] = l[..] { Trace::Line { a, b } } else { Trace::Run(l) }, pen, dash } });
        for (k, l) in &all {
            let (layer, pen, dash) = match *k { CUT => (Layer::Visible, 0.5, Dash::None), SEW => (Layer::Hidden, 0.25, Dash::Hidden), MARK => (Layer::Visible, 0.35, Dash::None), _ => (Layer::Thin, 0.2, Dash::None) };
            let mut run: Vec<Vec2> = vec![];
            for q in l.windows(2) {
                let Some((a, b)) = clip(q[0], q[1], p.at, p.at + p.size) else { continue };
                if run.last().is_none_or(|r| r.dist(on(a)) > 1e-9) { if run.len() > 1 { line(layer, std::mem::take(&mut run), pen, dash); } run = vec![on(a)]; }
                run.push(on(b));
            }
            if run.len() > 1 { line(layer, run, pen, dash); }
        }
        let text = |items: &mut Vec<Item>, at: Vec2, t: String, h: f64, mid: bool| { let mut t = Text::new(at, t, h); if mid { t.at.x -= 0.5 * t.width(); } items.push(Item { of: Tag::Frame, layer: Layer::Thin, draw: Draw::Text(t) }); };
        if many > 1 {
            // one cuts along this line and glues the page onto the edge of the one beside it
            let (a, b) = (Vec2::new(EDGE, EDGE), Vec2::new(w - EDGE, h - EDGE));
            line(Layer::Thin, vec![a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y), a], 0.1, Dash::None);
            let near = |r: Option<usize>, c: Option<usize>| r.zip(c).filter(|(r, c)| has(*r, *c)).map(|(r, c)| Page { row: r, col: c, ..*p }.name());
            let mid = (a + b) * 0.5;
            for (n, at) in [(near(Some(p.row + 1), Some(p.col)), Vec2::new(mid.x, EDGE - 2.0)), (near(p.row.checked_sub(1), Some(p.col)), Vec2::new(mid.x, h - EDGE + 4.5)), (near(Some(p.row), p.col.checked_sub(1)), Vec2::new(0.6 * EDGE, mid.y)), (near(Some(p.row), Some(p.col + 1)), Vec2::new(w - 0.6 * EDGE, mid.y))] { if let Some(n) = n { text(&mut items, at, n, 2.5, true); } }
        }
        let size = paper.size().map_or(String::new(), |_| plain!("   page {} ({} of {many})", p.name(), no + 1));
        text(&mut items, Vec2::new(EDGE, h - 3.0), plain!("{name}{size}   print at 100 %"), 2.5, false);
        if no == 0 && w > 130.0 {
            // one holds a ruler to it before one cuts
            let y = EDGE - 4.0;
            let mut line = |a: Vec2, b: Vec2| items.push(Item { of: Tag::Frame, layer: Layer::Thin, draw: Draw::Line { trace: Trace::Line { a, b }, pen: 0.2, dash: Dash::None } });
            line(Vec2::new(EDGE, y), Vec2::new(EDGE + 100.0, y));
            for i in 0..=10 { let x = EDGE + 10.0 * i as f64; line(Vec2::new(x, y), Vec2::new(x, y - if i % 5 == 0 { 3.0 } else { 1.5 })); }
            text(&mut items, Vec2::new(EDGE + 2.0, y - 4.0), plain!("100 mm: check with a ruler"), 2.0, false);
        }
        Drawing { w, h, name: format!("{name}, {}", p.name()), items, ..Drawing::default() }
    }).collect())
}
pub fn print(s: &Sewn, paper: Paper, name: &str) -> Option<Vec<u8>> { let l = sheets(s, paper, name)?; Some(pdf(&l.iter().collect::<Vec<_>>())) }

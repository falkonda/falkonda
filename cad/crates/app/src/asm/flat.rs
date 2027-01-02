//! Cables laid flat: on paper as somebody at a bench needs them who cuts, crimps or bends them, and as lines of the parts list.
use ecad_say::{Said, say, word};
use super::Asm;
use crate::app::App;
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use app_cable::plan::Run;
use app_doc::cables::{Cable, Sort, looks};
use app_paper::{Dash, Draw, Drawing, Item, Layer, Tag, Text, Trace};
use app_ui::el::{Put, col, draw, icon, row, text};
use app_ui::geom::rect;
use kern_math::Vec2;
use std::path::PathBuf;

/// One line of the parts list for something that is cut off a roll or a bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut { pub cable: u32, pub name: String, pub what: Said, /** Along its middle, in mm. */ pub long: f64, /** With what goes into the plugs. */ pub cut: f64, pub from: Said, pub to: Said, pub elbows: usize }

fn n1(v: f64) -> String { crate::kit::fmt(v, 1) }
/// What a cable with known wires weighs between its ends, in grams: copper, and PVC around it.
pub(crate) fn grams(c: &Cable, run: &Run) -> Option<f64> {
    (c.sort.wired() && !c.wires.is_empty()).then(|| c.wires.iter().map(|w| { let all = std::f64::consts::PI * w.across() * w.across() / 4.0; run.length * (w.mm2 * 8.96 + (all - w.mm2).max(0.0) * 1.4) / 1000.0 }).sum())
}
/// What it is made from, such as `Hose ⌀8 × 1`.
pub(crate) fn made(c: &Cable, run: &Run) -> Said {
    let d = n1(run.d);
    match c.sort {
        Sort::Cable if !c.wires.is_empty() => say!("Cable ⌀{d}, {}", say!("{n} wire|{n} wires", n = c.wires.len())), Sort::Bundle if !c.wires.is_empty() => say!("{}, ⌀{d} together", say!("{n} wire|{n} wires", n = c.wires.len())),
        Sort::Cable => say!("Cable ⌀{d}"), Sort::Bundle => say!("Bundle ⌀{d}"), Sort::Hose => say!("Hose ⌀{d} × {}", crate::kit::fmt(c.wall, 2)), Sort::Pipe => say!("Pipe ⌀{d} × {}", crate::kit::fmt(c.wall, 2)),
    }
}
impl Asm {
    /// All that is cut to a length. Only what has found its way.
    pub fn cuts(&self) -> Vec<Cut> {
        self.doc.cables.iter().filter_map(|(k, c)| {
            let r = self.cables.runs.get(k).filter(|r| r.found())?;
            let end = |s: Option<&app_doc::cables::Stop>| s.map_or(Said::default(), |s| self.stop_name(s));
            Some(Cut { cable: *k, name: c.name.clone(), what: made(c, r), long: r.length, cut: r.length + c.spare, from: end(c.stops.first()), to: end(c.stops.last()), elbows: if c.elbows { r.bends().map_or(0, |b| b.bends.len()) } else { 0 } })
        }).collect()
    }
}
/// The same as a table for spreadsheets, wire by wire where there are some.
pub fn csv(a: &Asm) -> String {
    let q = |s: &str| if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let mut out = String::from(say!("Cable,Made from,Length (mm),Cut to (mm),From,To,Elbows,Wire,Colour,mm2,Wire from,Wire to\n"));
    for l in a.cuts() {
        let one = format!("{},{},{:.1},{:.1},{},{},{}", q(&l.name), q(l.what.english()), l.long, l.cut, q(l.from.english()), q(l.to.english()), l.elbows);
        let w = &a.doc.cables[&l.cable].wires;
        if w.is_empty() { out += &format!("{one},,,,,\n"); }
        for w in w { out += &format!("{one},{},{},{},{},{}\n", q(&w.name), q(&w.color), w.mm2, q(&w.from), q(&w.to)); }
    }
    out
}

/// A cable in the flat, with those that branch off it.
struct Twig { cable: u32, from: Vec2, way: Vec2, /** Where its points are, along it, from the side where it is held. */ at: Vec<f64>, /** Their names in the same order. Empty where it is only held. */ names: Vec<String> }
fn turned(v: Vec2, a: f64) -> Vec2 { let (s, c) = a.sin_cos(); Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c) }
fn grow(a: &Asm, k: u32, from: Vec2, way: Vec2, by: Option<u32>, deep: usize, out: &mut Vec<Twig>) {
    let (Some(c), Some(r)) = (a.doc.cables.get(&k), a.cables.runs.get(&k)) else { return };
    if out.iter().any(|t| t.cable == k) || deep > 8 { return; }
    let mut at = vec![0.0];
    for s in &r.spans { at.push(at[at.len() - 1] + s.0); }
    let mut ids: Vec<(u32, String)> = c.stops.iter().enumerate().map(|(i, s)| (s.id, if i == 0 || i + 1 == c.stops.len() { a.stop_name(s).english().into() } else { String::new() })).collect();
    if at.len() != ids.len() { at = (0..ids.len()).map(|i| r.length * i as f64 / (ids.len() - 1).max(1) as f64).collect(); }
    // it hangs on the other one with its far end
    if by.is_some_and(|b| c.stops.last().and_then(|s| s.tie).is_some_and(|t| t.0 == b)) && c.stops.first().and_then(|s| s.tie).is_none_or(|t| Some(t.0) != by) { let l = at[at.len() - 1]; at = at.iter().rev().map(|v| l - v).collect(); ids.reverse(); }
    if by.is_some() { ids[0].1.clear(); }
    out.push(Twig { cable: k, from, way, at: at.clone(), names: ids.iter().map(|i| i.1.clone()).collect() });
    let mut side = 1.0;
    for ((id, _), s) in ids.iter().zip(&at) {
        for (q, _) in a.doc.branches(k).filter(|(q, sid)| a.doc.cables.get(q).and_then(|c| c.stop(*sid)).and_then(|s| s.tie).is_some_and(|t| t.1 == *id)).collect::<Vec<_>>() {
            let turn = if deep.is_multiple_of(2) { 0.8 } else { -0.8 };
            grow(a, q, from + way * *s, turned(way, side * turn), Some(k), deep + 1, out);
            side = -side;
        }
    }
}

struct Pen { items: Vec<Item> }
impl Pen {
    fn put(&mut self, layer: Layer, draw: Draw) { self.items.push(Item { of: Tag::Frame, layer, draw }); }
    fn line(&mut self, layer: Layer, a: Vec2, b: Vec2, pen: f64) { self.put(layer, Draw::Line { trace: Trace::Line { a, b }, pen, dash: Dash::None }); }
    fn round(&mut self, c: Vec2, r: f64, pen: f64) { self.put(Layer::Visible, Draw::Line { trace: Trace::Arc { c, r, from: 0.0, sweep: std::f64::consts::TAU }, pen, dash: Dash::None }); }
    fn boxed(&mut self, layer: Layer, x: f64, y: f64, w: f64, h: f64, pen: f64) { for (a, b) in [((x, y), (x + w, y)), ((x + w, y), (x + w, y + h)), ((x + w, y + h), (x, y + h)), ((x, y + h), (x, y))] { self.line(layer, Vec2::new(a.0, a.1), Vec2::new(b.0, b.1), pen); } }
    fn text(&mut self, layer: Layer, at: Vec2, s: &str, h: f64) { if !s.is_empty() { self.put(layer, Draw::Text(Text::new(at, s, h))); } }
    /// Shortened until it fits, so that no word runs into the next column.
    fn cell(&mut self, x: f64, y: f64, w: f64, s: &str, h: f64) { self.text(Layer::Sizes, Vec2::new(x, y), &fits(s, w, h), h); }
    /// A length between two places, on a line beside them. `up` is where the words stand.
    fn size(&mut self, a: Vec2, b: Vec2, off: f64, s: &str) {
        let Some(u) = (b - a).normalized() else { return };
        let up = Vec2::new(u.y, -u.x);
        let (p, q) = (a + up * off, b + up * off);
        for (from, to) in [(a, p), (b, q)] { let o = up * (1.0 * off.signum()); self.line(Layer::Sizes, from + o, to + o, 0.18); }
        self.line(Layer::Sizes, p, q, 0.18);
        let long = p.dist(q);
        // arrows, or strokes where there is no room for them
        for (e, w) in [(p, u), (q, -u)] { if long > 8.0 { for s in [0.18, -0.18] { self.line(Layer::Sizes, e, e + turned(w, s) * 2.6, 0.18); } } else { self.line(Layer::Sizes, e - turned(w, 0.8) * 1.2, e + turned(w, 0.8) * 1.2, 0.25); } }
        let mut t = Text::new(Vec2::ZERO, s, 2.5);
        let half = t.width() / 2.0;
        t.turn = (-u.y).atan2(u.x);
        t.at = p.lerp(q, 0.5) - u * half + up * 0.9;
        self.put(Layer::Sizes, Draw::Text(t));
    }
}
fn fits(s: &str, w: f64, h: f64) -> String {
    let wide = |s: &str| Text::new(Vec2::ZERO, s, h).width();
    if wide(s) <= w { return s.into(); }
    let mut c: Vec<char> = s.chars().collect();
    while c.len() > 1 { c.pop(); let t: String = c.iter().collect::<String>().trim_end().to_string() + "..."; if wide(&t) <= w { return t; } }
    String::new()
}
/// Scales of ISO 5455, from the largest down.
const SCALES: [f64; 12] = [5.0, 2.0, 1.0, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01, 0.005, 0.002, 0.001];
fn scale_name(k: f64) -> String { if k >= 1.0 { format!("{}:1", crate::kit::fmt(k, 0)) } else { format!("1:{}", crate::kit::fmt(1.0 / k, 0)) } }

/// One sheet for each cable with its branches, and one for each hose and pipe. `real`: as large as it is, on paper as long as that takes, to lay
/// the wires on it.
pub fn sheets(a: &Asm, product: &str, date: &str, real: bool) -> Vec<Drawing> {
    let mut left: Vec<u32> = a.doc.cables.keys().copied().filter(|k| a.cables.runs.get(k).is_some_and(|r| r.found())).collect();
    // those that hang on nothing come first: the others hang on them
    let hangs = |k: u32| a.doc.cables[&k].stops.iter().any(|s| s.tie.is_some_and(|t| a.cables.runs.contains_key(&t.0)));
    left.sort_by_key(|k| (hangs(*k), *k));
    let mut out = vec![];
    while !left.is_empty() {
        let mut l = vec![];
        grow(a, left[0], Vec2::ZERO, Vec2::new(1.0, 0.0), None, 0, &mut l);
        if l.is_empty() { left.remove(0); continue; }
        left.retain(|k| !l.iter().any(|t| t.cable == *k));
        out.push(sheet(a, &l, product, date, real));
    }
    out
}
struct Table { head: Vec<&'static str>, wide: Vec<f64>, rows: Vec<Vec<String>>, /** Colour of a wire, for the dot before its row. */ dots: Vec<Option<[u8; 3]>> }
const ROW: f64 = 5.0;
fn tables(a: &Asm, l: &[Twig]) -> Vec<Table> {
    let mut out = vec![];
    let cuts = a.cuts();
    let own: Vec<&Cut> = l.iter().filter_map(|t| cuts.iter().find(|c| c.cable == t.cable)).collect();
    out.push(Table { head: vec!["Cable", "Made from", "Length", "Cut to", "From", "To"], wide: vec![26.0, 40.0, 16.0, 16.0, 38.0, 38.0], rows: own.iter().map(|c| vec![c.name.clone(), c.what.english().into(), n1(c.long), n1(c.cut), c.from.english().into(), c.to.english().into()]).collect(), dots: vec![None; own.len()] });
    let many = l.len() > 1;
    let mut w = Table { head: vec!["Wire", "Colour", "mm²", "From", "To", "Cable"], wide: vec![26.0, 22.0, 12.0, 28.0, 28.0, 26.0], rows: vec![], dots: vec![] };
    if !many { w.head.pop(); w.wide.pop(); }
    for t in l { let c = &a.doc.cables[&t.cable]; for q in &c.wires { let mut r = vec![q.name.clone(), q.color.clone(), crate::kit::fmt(q.mm2, 3), q.from.clone(), q.to.clone()]; if many { r.push(c.name.clone()); } w.rows.push(r); w.dots.push(Some(looks(&q.color))); } }
    if !w.rows.is_empty() { out.push(w); }
    for t in l {
        let c = &a.doc.cables[&t.cable];
        let Some(run) = a.cables.runs.get(&t.cable) else { continue };
        let Some(b) = run.bends().filter(|b| !b.bends.is_empty()) else { continue };
        let mut rows = vec![];
        if c.elbows {
            let p = run.corners(&app_cable::travel::groups(&a.doc.mech)).unwrap_or_default();
            for (i, w) in p.windows(2).enumerate() { rows.push(vec![(i + 1).to_string(), n1(w[0].dist(w[1])), b.bends.get(i).map_or(String::new(), |q| format!("{}°", n1(q.angle))), b.bends.get(i).map_or(String::new(), |q| format!("{}°", n1(q.turn)))]); }
            out.push(Table { head: vec!["Piece", "Middle to middle", "Elbow", "Turned before"], wide: vec![14.0, 34.0, 20.0, 28.0], dots: vec![None; rows.len()], rows });
        } else {
            for (i, q) in b.bends.iter().enumerate() { rows.push(vec![(i + 1).to_string(), n1(q.straight), format!("{}°", n1(q.turn)), format!("{}°", n1(q.angle)), format!("R {}", n1(run.allowed))]); }
            rows.push(vec!["End".into(), n1(b.last), String::new(), String::new(), String::new()]);
            out.push(Table { head: vec!["Bend", "Feed", "Turn", "Bend by", "Middle"], wide: vec![14.0, 20.0, 20.0, 20.0, 20.0], dots: vec![None; rows.len()], rows });
        }
    }
    out
}
fn sheet(a: &Asm, l: &[Twig], product: &str, date: &str, real: bool) -> Drawing {
    let main = &a.doc.cables[&l[0].cable];
    let tab = tables(a, l);
    // tables stand side by side under the picture, as far as they fit, and then below each other
    let place = |w: f64| -> (Vec<(f64, f64)>, f64) { let (mut x, mut y, mut deep, mut all) = (0.0, 0.0, 0.0_f64, vec![]); for t in &tab { let (wide, high) = (t.wide.iter().sum::<f64>(), (t.rows.len() + 1) as f64 * ROW); if x > 0.0 && x + wide > w { y += deep + 5.0; (x, deep) = (0.0, 0.0); } all.push((x, y)); x += wide + 6.0; deep = deep.max(high); } (all, y + deep) };
    let ends: Vec<Vec2> = l.iter().flat_map(|t| [t.from, t.from + t.way * t.at[t.at.len() - 1]]).collect();
    let (lo, hi) = ends.iter().fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(a, b), p| (Vec2::new(a.x.min(p.x), a.y.min(p.y)), Vec2::new(b.x.max(p.x), b.y.max(p.y))));
    // room around it for names and sizes
    let (side, over) = (46.0, 22.0);
    const EDGE: f64 = 10.0;
    const FOOT: f64 = 22.0;
    let (mut w, mut h, mut k) = (297.0, 210.0, 1.0);
    for (pw, ph) in [(297.0, 210.0), (420.0, 297.0), (594.0, 420.0), (841.0, 594.0), (1189.0, 841.0)] {
        (w, h) = (pw, ph);
        let (rw, rh) = (w - 2.0 * EDGE - 2.0 * side, h - 2.0 * EDGE - FOOT - 12.0 - place(w - 2.0 * EDGE - 8.0).1 - 2.0 * over);
        if rh < 1.0 { continue; }
        k = SCALES.into_iter().find(|k| (hi.x - lo.x) * k <= rw && (hi.y - lo.y) * k <= rh).unwrap_or(1e-3);
        break;
    }
    if real { k = 1.0; w = w.max((hi.x - lo.x) + 2.0 * side + 2.0 * EDGE); h = h.max((hi.y - lo.y) + 2.0 * over + 2.0 * EDGE + FOOT + 12.0 + place(w - 2.0 * EDGE - 8.0).1); }
    let (at, deep) = place(w - 2.0 * EDGE - 8.0);
    let top = h - EDGE - FOOT - 4.0 - deep;
    let mut p = Pen { items: vec![] };
    p.boxed(Layer::Frame, EDGE, EDGE, w - 2.0 * EDGE, h - 2.0 * EDGE, 0.5);
    // the picture in the middle of what is left
    let mid = Vec2::new(w / 2.0, (EDGE + 12.0 + top) / 2.0);
    let put = |q: Vec2| mid + (q - (lo + hi) * 0.5) * k;
    for t in l {
        let c = &a.doc.cables[&t.cable];
        let run = &a.cables.runs[&t.cable];
        let long = t.at[t.at.len() - 1];
        let (from, to) = (put(t.from), put(t.from + t.way * long));
        let n = Vec2::new(t.way.y, -t.way.x);
        let half = (run.d * k / 2.0).clamp(0.6, 9.0);
        for s in [half, -half] { p.line(Layer::Visible, from + n * s, to + n * s, 0.35); }
        // wires in the middle of it, by their colours
        if c.sort == Sort::Bundle { for i in 1..c.wires.len().min(5) { let s = half * (2.0 * i as f64 / c.wires.len().min(5) as f64 - 1.0); p.line(Layer::Thin, from + n * s, to + n * s, 0.18); } }
        for (i, (s, name)) in t.at.iter().zip(&t.names).enumerate() {
            let q = put(t.from + t.way * *s);
            let end = i == 0 || i + 1 == t.at.len();
            if end && !name.is_empty() {
                let out = if i == 0 { -t.way } else { t.way };
                if c.sort.wired() {
                    let b = half.max(1.5) + 1.2;
                    for (x, y) in [(q + n * b, q + n * b + out * 6.0), (q + n * b + out * 6.0, q - n * b + out * 6.0), (q - n * b + out * 6.0, q - n * b), (q - n * b, q + n * b)] { p.line(Layer::Visible, x, y, 0.5); }
                } else { p.line(Layer::Visible, q + n * (half + 1.2), q - n * (half + 1.2), 0.5); }
                let wide = Text::new(Vec2::ZERO, fits(name, side - 9.0, 3.5), 3.5).width();
                let o = q + out * 8.5;
                p.text(Layer::Sizes, Vec2::new(if out.x < 0.0 { o.x - wide } else { o.x }, o.y + 1.75), &fits(name, side - 9.0, 3.5), 3.5);
            } else if !end { p.line(Layer::Visible, q + n * (half + 1.6), q - n * (half + 1.6), 0.5); }
        }
        if t.cable != l[0].cable { p.round(from, half + 1.0, 0.35); let m = from.lerp(to, 0.5) - n * (half + 4.8); p.text(Layer::Sizes, m, &c.name, 2.5); }
        // its lengths, and all of it together where there is more than one
        for q in t.at.windows(2) { p.size(put(t.from + t.way * q[0]), put(t.from + t.way * q[1]), half + 6.0, &n1(q[1] - q[0])); }
        if t.at.len() > 2 { p.size(from, to, half + 12.5, &n1(long)); }
    }
    for (t, (x, y)) in tab.iter().zip(at) {
        let (x, y, wide) = (x + EDGE + 4.0, y + top, t.wide.iter().sum::<f64>());
        p.boxed(Layer::Thin, x, y, wide, (t.rows.len() + 1) as f64 * ROW, 0.25);
        for i in 1..=t.rows.len() { let yy = y + i as f64 * ROW; p.line(Layer::Thin, Vec2::new(x, yy), Vec2::new(x + wide, yy), 0.18); }
        let mut xx = x;
        for (i, w) in t.wide.iter().enumerate() {
            if i > 0 { p.line(Layer::Thin, Vec2::new(xx, y), Vec2::new(xx, y + (t.rows.len() + 1) as f64 * ROW), 0.18); }
            p.cell(xx + 1.2, y + ROW - 1.5, w - 2.4, t.head[i], 2.5);
            for (j, r) in t.rows.iter().enumerate() {
                let yy = y + (j + 2) as f64 * ROW - 1.5;
                let dot = t.dots[j].filter(|_| i == 1);
                if let Some(c) = dot { let m = Vec2::new(xx + 3.0, yy - 1.1); p.put(Layer::Shade, Draw::Fill { edge: (0..16).map(|a| { let a = f64::from(a) / 16.0 * std::f64::consts::TAU; m + Vec2::new(a.cos(), a.sin()) * 1.4 }).collect(), color: c }); p.round(m, 1.4, 0.13); }
                p.cell(xx + 1.2 + if dot.is_some() { 4.4 } else { 0.0 }, yy, w - 2.4 - if dot.is_some() { 4.4 } else { 0.0 }, &r[i], 2.5);
            }
            xx += w;
        }
    }
    // the foot: what it is, of what, when and how large
    let y = h - EDGE - FOOT + 4.0;
    p.line(Layer::Frame, Vec2::new(EDGE, y), Vec2::new(w - EDGE, y), 0.5);
    let foot = [("Name", main.name.clone(), 0.0), ("Product", product.to_string(), 0.3), ("All lengths in mm", if main.sort == Sort::Pipe { "Along the middle" } else { "Between the plugs" }.to_string(), 0.56), ("Date", date.to_string(), 0.78), ("Scale", scale_name(k), 0.91)];
    for (i, (small, s, x)) in foot.iter().enumerate() {
        let xx = EDGE + x * (w - 2.0 * EDGE);
        let to = foot.get(i + 1).map_or(1.0, |f| f.2);
        if i > 0 { p.line(Layer::Frame, Vec2::new(xx, y), Vec2::new(xx, h - EDGE), 0.25); }
        let room = (to - x) * (w - 2.0 * EDGE) - 4.0;
        p.cell(xx + 2.0, y + 5.0, room, small, 1.8);
        p.cell(xx + 2.0, y + 13.0, room, s, 3.5);
    }
    Drawing { w, h, name: main.name.clone(), items: p.items, ..Drawing::default() }
}

/// The page over the stage with one of the sheets.
#[derive(Clone, Debug, Default)]
pub struct Page { pub at: usize, pub real: bool }

impl App {
    pub fn cable_sheets(&self, real: bool) -> Vec<Drawing> { let (Some(a), Some(w)) = (self.asm(), self.work()) else { return vec![] }; sheets(a, &w.part.name, &crate::paper::today(), real) }
    /// Shows the sheet of this cable, or closes it.
    pub fn cable_flat(&mut self, k: Option<u32>) {
        let page = k.map(|k| { let name = self.asm().and_then(|a| a.doc.cables.get(&k)).map_or(String::new(), |c| c.name.clone()); let l = self.cable_sheets(false); Page { at: l.iter().position(|s| s.name == name).or_else(|| l.iter().position(|s| s.items.iter().any(|i| matches!(&i.draw, Draw::Text(t) if t.text == name)))).unwrap_or(0), real: false } });
        if let Some(a) = self.asm_mut() { a.cables.page = page; a.list = false; }
        self.dirty = true;
    }
    pub fn cable_flat_save(&mut self, end: &'static str) {
        let Some(p) = self.asm().and_then(|a| a.cables.page.clone()) else { return };
        let l = self.cable_sheets(p.real);
        let Some(s) = l.get(p.at) else { return };
        let name = format!("{}.{end}", crate::files::safe(&if end == "pdf" && l.len() > 1 { format!("{} cables", self.work().map_or(String::new(), |w| w.part.name.clone())) } else { s.name.clone() }));
        let at = p.at;
        crate::dialog::save(self, say!("Save the cable drawing"), Said::name(name), (if end == "pdf" { Said::same("PDF") } else { say!("DXF drawing") }, end), move |a, to| a.cable_flat_write(&to, &l, at));
    }
    /// All sheets as a PDF, or one as a DXF or SVG.
    pub fn cable_flat_write(&mut self, to: &PathBuf, l: &[Drawing], at: usize) { let r = write(to, l, at); self.exported(to, r); }
}
fn write(to: &PathBuf, l: &[Drawing], at: usize) -> Result<(), Said> {
    let end = to.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
    let one = l.get(at).ok_or(say!("There is no such cable"))?;
    let bytes = match &end[..] { "dxf" => one.dxf().into_bytes(), "svg" => one.svg().into_bytes(), _ => app_paper::pdf(&l.iter().collect::<Vec<_>>()) };
    app_doc::file::replace(to, &bytes)
}

pub fn page(v: &mut V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let p = a.asm()?.cables.page.clone()?;
    let l = a.cable_sheets(p.real);
    let many = l.len();
    let s = l.into_iter().nth(p.at.min(many.saturating_sub(1)))?;
    let inks = crate::paper::inks(&s);
    let (w, h) = (s.w as f32, s.h as f32);
    let paper = draw(move |b, n| {
        let k = ((n.r.w - 8.0) / w).min((n.r.h - 8.0) / h);
        let r = rect(n.r.x + (n.r.w - w * k) / 2.0, n.r.y + (n.r.h - h * k) / 2.0, w * k, h * k);
        b.panel(r, 2.0, app_ui::geom::Color([1.0, 1.0, 1.0, 1.0]), 0.75, t.line);
        crate::view::paper::paint(b, r, k, &inks, &|_| None);
    }).id("cable-paper").grow(1.0);
    let go = |by: isize| act(move |a: &mut App| { if let Some(p) = a.asm_mut().and_then(|a| a.cables.page.as_mut()) { p.at = (p.at as isize + by).rem_euclid(many as isize) as usize; } a.dirty = true; });
    let stiff = a.asm()?.doc.cables.values().any(|c| c.name == s.name && c.sort == app_doc::cables::Sort::Pipe);
    // in a small window the buttons stand below the name
    let slim = a.stage().w < 900.0;
    let mut head = None;
    let name = row().min_h(44.0).gap(8.0).kid(icon(if stiff { "pipe" } else { "cable" }, 20.0).ink(t.ink2)).kid(col().grow(1.0).kid(line(say!("{} laid flat", s.name), size(18.0).weight(600), t.ink)).kid(para(if stiff { say!("As the bench needs it: what to cut off, how to bend or join it") } else { say!("As the bench needs it: what to cut off, which wire goes where") }, body(), t.ink2)));
    let mut top = row().min_h(44.0).gap(8.0);
    if !slim { top = top.kid(name.grow(1.0)); } else { head = Some(name); }
    if many > 1 { top = top.kid(ib(t, "left", false, go(-1)).tip(say!("The one before"), "", "")).kid(text(say!("{} of {many}", p.at + 1), body().even()).ink(t.ink2)).kid(ib(t, "right", false, go(1)).id("next-cable").tip(say!("The next one"), "", "")); }
    let real = p.real;
    top = top.kid(btn(t, None, if real { say!("On a normal sheet") } else { say!("As large as it is") }, Look::Quiet, act(move |a| { if let Some(p) = a.asm_mut().and_then(|a| a.cables.page.as_mut()) { p.real = !real; } a.dirty = true; })).id("cable-real").tip(say!("As large as it is"), "", say!("On long paper, so that the wires can be laid on it")))
        .kid(btn(t, Some("export"), "DXF", Look::Plain, act(|a| a.cable_flat_save("dxf")))).kid(btn(t, Some("export"), "PDF", Look::Plain, act(|a| a.cable_flat_save("pdf"))).id("cable-pdf")).kid(ib(t, "close", false, act(|a| a.cable_flat(None))).tip(say!("Close"), "Esc", ""));
    Some(col().id("cable-page").cover().solid().fill(t.case).pads(14.0, 24.0, 20.0, 24.0).gap(if slim { 4.0 } else { 10.0 }).maybe(head).kid(top).kid(paper))
}

/// The part of the parts list for what is cut to a length.
pub fn list(v: &V<'_>, a: &Asm) -> Option<El> {
    let t = v.t;
    if a.doc.cables.is_empty() { return None; }
    let num = |s: String, w: f32, c| row().w(w).shrink(0.0).justify(Put::End).kid(text(s, body().even()).ink(c));
    let top = |s: &str, w: f32| row().w(w).shrink(0.0).justify(Put::End).kid(line(s, small(), t.ink3));
    let mut e = col().kid(row().min_h(44.0).margin(18.0, 0.0, 0.0, 0.0).gap(8.0).kid(line(say!("Cables, hoses and pipes"), size(16.0).weight(600), t.ink).grow(1.0)).kid(btn(t, Some("export"), say!("Save as a table"), Look::Plain, act(|a| a.save_cables())).id("cable-table").tip(say!("Save as a table"), "", say!("With every wire, its colour and where it goes"))))
        .kid(row().min_h(30.0).pad(8.0, 0.0).gap(12.0).kid(line(say!("Cable"), small(), t.ink3).grow(1.0)).kid(top(word!("Length"), 76.0)).kid(top(word!("Cut to"), 76.0)));
    for (i, c) in a.cuts().into_iter().enumerate() {
        let k = c.cable;
        let what = if c.elbows > 0 { Said::join([c.what, say!("{n} elbow|{n} elbows", n = c.elbows)], ", ") } else { c.what };
        e = e.kid(row().id(("cut", i)).min_h(38.0).pad(8.0, 0.0).gap(12.0).round(R2).line_top(t.line2).hover(t.hover).cursor(app_ui::el::Cursor::Hand).click(act(move |a| { if let Some(q) = a.asm_mut() { q.list = false; } a.asm_pick(Some(super::On::Cable(k)), false); }))
            .kid(row().grow(1.0).gap(8.0).kid(icon(super::cables::icon(&a.doc.cables[&k].sort), 18.0).ink(t.ink2)).kid(col().grow(1.0).shrink(1.0).pad(0.0, 5.0).kid(para(c.name, mid(), t.ink)).kid(para(say!("{what}. {} to {}", c.from, c.to), small(), t.ink2))))
            .kid(num(format!("{} mm", n1(c.long)), 76.0, t.ink2)).kid(num(format!("{} mm", n1(c.cut)), 76.0, t.ink)).tip(say!("Click shows where it runs"), "", ""));
    }
    Some(e)
}
impl App {
    pub fn save_cables(&mut self) {
        let Some(a) = self.asm() else { return };
        let text = csv(a);
        let name = format!("{} cables.csv", crate::files::safe(&self.work().map_or(String::new(), |w| w.part.name.clone())));
        crate::dialog::save(self, say!("Save the cables as a table"), Said::name(name), (say!("Table"), "csv"), move |a, p| { let r = app_doc::file::replace(&p, text.as_bytes()); a.exported(&p, r); });
    }
}

const HELP: &str = "falkonda-cad cable product.cad [options]
Lays all cables, hoses and pipes of an assembly and tells how long they are and what is wrong with them.
  --name NAME       the assembly, where the project has several
  --table FILE.csv  lengths and every wire as a table
  --flat FILE.pdf   drawings laid flat, one sheet for each; .dxf and .svg take the first cable, or the one of --only
  --only CABLE      the sheet of this one
  --real            the drawings as large as the cables are
It ends with an error if a cable is too short, caught or finds no way.";
/// For scripts and computers without a screen.
pub fn command(words: &[String]) -> Result<(), String> {
    use crate::{front::Front, set, shot};
    if words.is_empty() || words.iter().any(|w| w == "--help" || w == "-h") { println!("{HELP}"); return Ok(()); }
    let (mut file, mut name, mut table, mut paper, mut only, mut real) = (None, None, None::<PathBuf>, None::<PathBuf>, None, false);
    let mut it = words.iter();
    while let Some(w) = it.next() {
        let mut want = |what: &str| it.next().cloned().ok_or(format!("{w} wants {what} after it"));
        match w.as_str() {
            "--name" => name = Some(want("a name")?), "--only" => only = Some(want("a cable")?),
            "--table" => table = Some(want("a file")?.into()), "--flat" => paper = Some(want("a file")?.into()), "--real" => real = true,
            _ if file.is_none() && !w.starts_with("--") => file = Some(std::path::absolute(w).unwrap_or_else(|_| w.into())),
            _ => return Err(format!("{w} is not known here.\n\n{HELP}")),
        }
    }
    let file = file.ok_or(HELP)?;
    let homes = set::Homes::find();
    let mut f = Front::new(set::Settings::find(&homes), homes, Box::new(shot::Pocket::default()))?;
    f.app.only_looks = true;
    f.app.open_path(file);
    let mut s = shot::Script::new(f, app_draw::Size { w: 1600, h: 940 }, 1.0, app_draw::Power::Thrifty);
    s.rest()?;
    if s.f.app.works.is_empty() { return Err(s.f.app.say.as_ref().map_or("It cannot be opened".into(), |s| s.text.english().to_string())); }
    let id = s.f.app.works.iter().find(|w| w.asm.as_ref().is_some_and(|a| name.as_ref().map_or(!a.doc.cables.is_empty(), |n| w.part.name == *n))).map(|w| w.id).ok_or("There is no assembly with a cable in this file")?;
    s.f.app.go(Some(id));
    s.rest()?;
    let app = &s.f.app;
    let a = app.asm().ok_or("It cannot be opened")?;
    let mut bad = vec![];
    for (k, c) in &a.doc.cables {
        let Some(r) = a.cables.runs.get(k) else { bad.push(format!("{}: it was not laid", c.name)); continue };
        let ends = |s: Option<&app_doc::cables::Stop>| s.map_or(String::new(), |s| a.stop_name(s).english().to_string());
        if r.found() { println!("{}: {} mm, cut to {} mm, {}, {} to {}", c.name, n1(r.length), n1(r.length + c.spare), made(c, r).english(), ends(c.stops.first()), ends(c.stops.last())); } else { println!("{}: {} to {}", c.name, ends(c.stops.first()), ends(c.stops.last())); }
        for w in &r.wrong { let say = super::cables::say(a, *k, w).english().to_string(); println!("  {say}"); if w.bad() { bad.push(format!("{}: {say}", c.name)); } }
    }
    if let Some(t) = table { app_doc::file::replace(&t, csv(a).as_bytes())?; }
    if let Some(to) = paper {
        let l = app.cable_sheets(real);
        let at = only.map_or(Ok(0), |n| l.iter().position(|s| s.name == n).ok_or(format!("There is no sheet for {n}")))?;
        write(&to, &l, at)?;
    }
    if bad.is_empty() { Ok(()) } else { Err(bad.join("\n")) }
}

//! DXF in the old form of release 12, which every CAD program and every laser cutter reads: lines as lines, arcs as arcs, one unit is a
//! millimetre. Ellipses and free curves become arcs that follow them.

use crate::drawing::{Dash, Draw, Drawing, Layer, Text};
use crate::letters::{has_letter, text_width};
use crate::once::Kind;
use crate::rules::{Coat, Sort, coat};
use crate::see::Flat;
use crate::trace::{Rect, Trace};
use kern_math::Vec2;
use std::f64::consts::{PI, TAU};

/// How far an arc may be off the curve it stands for.
const CLOSE: f64 = 0.002;

fn sort(l: Layer) -> Sort { match l { Layer::Visible => Sort::Visible, Layer::Hidden => Sort::Hidden, Layer::Thin | Layer::Shade => Sort::Thin, Layer::Centre => Sort::Centre, Layer::Hatch => Sort::Hatch, Layer::Sizes => Sort::Sizes, Layer::Frame => Sort::Frame } }

/// Pieces of a line, each to the next point: straight, or bent by the tangent of a quarter of its angle, to the left when above zero.
pub fn arcs(p: &[Vec2], tol: f64) -> Vec<(Vec2, f64)> {
    let mut out: Vec<(Vec2, f64)> = vec![];
    let mut i = 0;
    // the bend with which one arc follows all points between two of them
    let fits = |i: usize, j: usize| -> Option<f64> {
        let (a, b, m) = (p[i], p[j], p[(i + j) / 2]);
        let d = b - a;
        let l = d.norm();
        if l <= 0.0 { return None; }
        let off = |q: Vec2| d.cross(q - a) / l;
        let most = p[i..=j].iter().map(|q| off(*q).abs()).fold(0.0, f64::max);
        if most <= tol * 0.25 { return Some(0.0); }
        if j < i + 2 { return Some(0.0); }
        let den = 2.0 * d.cross(m - a);
        if den.abs() < 1e-12 { return None; }
        let (u, v) = (d, m - a);
        let c = a + Vec2::new(v.y * u.norm2() - u.y * v.norm2(), u.x * v.norm2() - v.x * u.norm2()) / den;
        let r = c.dist(a);
        // the ends of the pieces lie on the curve, their middles inside of it by what they are bent
        if p[i..=j].iter().any(|q| (q.dist(c) - r).abs() > tol) { return None; }
        if p[i..=j].windows(2).any(|w| { let h = 0.5 * w[0].dist(w[1]); h > r || r - (r * r - h * h).sqrt() > 40.0 * tol }) { return None; }
        let turn: f64 = p[i..=j].windows(2).map(|w| { let (x, y) = (w[0] - c, w[1] - c); x.cross(y).atan2(x.dot(y)) }).sum();
        if p[i..=j].windows(2).any(|w| (w[0] - c).cross(w[1] - c) * turn < 0.0) || turn.abs() > 0.95 * TAU { return None; }
        Some((turn / 4.0).tan())
    };
    while i + 1 < p.len() {
        let (mut j, mut best) = (i + 1, 0.0);
        let mut step = 1;
        // further and further, then back in halves
        while step > 0 {
            let k = (j + step).min(p.len() - 1);
            match fits(i, k).filter(|_| k > j) { Some(b) => { (j, best) = (k, b); step *= 2; } None => step /= 2 }
        }
        out.push((p[i], best));
        i = j;
    }
    if let Some(l) = p.last() { out.push((*l, 0.0)); }
    out
}

/// Points so close together that arcs through them are as good as the curve.
fn dense(t: &Trace) -> Vec<Vec2> { t.points(CLOSE * 0.25) }

struct Writer<'a> { out: String, h: f64, bounds: Rect, /** Layers of these names and colours beside the usual ones. */ own: Vec<(String, u32)>, /** What a company calls its layers. */ coats: &'a [Coat] }

impl Writer<'_> {
    fn new(h: f64) -> Self { Self { out: String::new(), h, bounds: Rect::EMPTY, own: vec![], coats: &[] } }
    fn code(&mut self, c: u32, v: &str) { self.out.push_str(&format!("{c:>3}\r\n{v}\r\n")); }
    fn num(&mut self, c: u32, v: f64) { let v = if v.is_finite() { v } else { 0.0 }; let v = if v.abs() < 5e-10 { 0.0 } else { v }; let s = format!("{v:.9}"); let s = s.trim_end_matches('0'); let s = if s.ends_with('.') { format!("{s}0") } else { s.to_string() }; self.code(c, &s); }
    /// Up is up in the file.
    fn flip(&self, p: Vec2) -> Vec2 { Vec2::new(p.x, self.h - p.y) }
    fn point(&mut self, c: u32, p: Vec2) { let q = self.flip(p); self.bounds = self.bounds.with(&Rect::of([q])); self.num(c, q.x); self.num(c + 10, q.y); self.num(c + 20, 0.0); }
    fn start(&mut self, what: &str, on: &str) {
        self.code(0, what);
        let Some(s) = Sort::ALL.into_iter().find(|s| s.plain() == on && !self.own.iter().any(|o| o.0 == on)) else { return self.code(8, on) };
        let c = coat(self.coats, s);
        self.code(8, &c.name);
        // where several sorts share a layer, each keeps its own line
        if let Some(f) = self.first(&c.name) && f.line != c.line { self.code(6, c.line.plain()); }
    }
    /// Who says how a layer looks when several sorts of lines lie on it.
    fn first(&self, name: &str) -> Option<Coat> { Sort::ALL.into_iter().map(|s| coat(self.coats, s)).find(|c| c.name.eq_ignore_ascii_case(name)) }
    fn bent(&mut self, on: &str, p: &[(Vec2, f64)], closed: bool) {
        self.start("POLYLINE", on);
        self.code(66, "1");
        for c in [10, 20, 30] { self.num(c, 0.0); }
        self.code(70, if closed { "1" } else { "0" });
        let n = if closed { p.len() - 1 } else { p.len() };
        for (q, b) in &p[..n] { self.start("VERTEX", on); self.point(10, *q); if *b != 0.0 { self.num(42, -b); } }
        self.start("SEQEND", on);
    }
    fn trace(&mut self, on: &str, t: &Trace) {
        if !t.is_finite() { return; }
        let b = t.bounds();
        self.bounds = self.bounds.with(&Rect::of([self.flip(b.min), self.flip(b.max)]));
        match t {
            Trace::Line { a, b } => { self.start("LINE", on); self.point(10, *a); self.point(11, *b); }
            Trace::Arc { c, r, .. } if t.is_closed() => { self.start("CIRCLE", on); self.point(10, *c); self.num(40, *r); }
            Trace::Arc { c, r, from, sweep } => {
                // always counter-clockwise; what turns one way on the paper turns the other way in the file
                let (a, b) = if *sweep < 0.0 { (-from, -(from + sweep)) } else { (-(from + sweep), -from) };
                self.start("ARC", on);
                self.point(10, *c);
                self.num(40, *r);
                for (c, w) in [(50, a), (51, b)] { let w = w.to_degrees().rem_euclid(360.0); self.num(c, if w >= 360.0 - 1e-9 { 0.0 } else { w }); }
            }
            t => { let p = arcs(&dense(t), CLOSE); if p.len() > 1 { self.bent(on, &p, t.is_closed()); } }
        }
    }
    /// A closed line of several pieces as one, so that a cutter goes around without lifting.
    fn ring(&mut self, on: &str, l: &[Trace]) {
        if let [one] = l && one.is_closed() { return self.trace(on, one); }
        let mut p: Vec<(Vec2, f64)> = vec![];
        for t in l {
            p.pop();
            match t {
                Trace::Line { a, b } => p.extend([(*a, 0.0), (*b, 0.0)]),
                Trace::Arc { sweep, .. } => { let n = (sweep.abs() / PI).ceil().max(1.0) as usize; p.extend((0..n).map(|i| (t.at(i as f64 / n as f64), (sweep / n as f64 / 4.0).tan()))); p.push((t.at(1.0), 0.0)); }
                t => p.extend(arcs(&dense(t), CLOSE)),
            }
        }
        if p.len() > 2 { self.bent(on, &p, true); }
    }
    fn text(&mut self, on: &str, t: &Text) {
        let (s, c) = t.turn.sin_cos();
        let at = |x: f64| t.at + Vec2::new(c, -s) * x;
        // what no font has is drawn with lines, everything else stays a text
        let plain = |c: char| c < '\u{7f}' || matches!(c, '⌀' | '°' | '±' | '×' | '−' | '–' | '’') || ('\u{a0}'..='\u{ff}').contains(&c);
        let letters: Vec<char> = t.text.chars().collect();
        let mut i = 0;
        while i < letters.len() {
            let mut j = i + 1;
            while j < letters.len() && plain(letters[j]) == plain(letters[i]) { j += 1; }
            let (before, part): (String, String) = (letters[..i].iter().collect(), letters[i..j].iter().collect());
            let from = if i == 0 { 0.0 } else { text_width(&before, t.h) + 0.23 * t.h };
            if plain(letters[i]) {
                let words = part.trim_end();
                let lead = words.len() - words.trim_start().len();
                let (from, words) = (from + 0.42 * t.h * lead as f64, words.trim_start());
                if !words.is_empty() {
                    // in the middle between both ends, for the letters of the reader may be wider or narrower
                    let w = text_width(words, t.h);
                    self.start("TEXT", on);
                    self.point(10, at(from));
                    self.num(40, t.h);
                    self.code(1, &coded(words));
                    if t.turn != 0.0 { self.num(50, t.turn.to_degrees().rem_euclid(360.0)); }
                    self.code(72, "1");
                    self.point(11, at(from + 0.5 * w));
                }
            } else {
                for l in (Text { at: at(from), text: part, ..t.clone() }).strokes() { if l.len() > 1 { let p: Vec<(Vec2, f64)> = arcs(&l, 0.02); self.bent(on, &p, false); } }
            }
            i = j;
        }
    }
    fn fill(&mut self, on: &str, edge: &[Vec2]) {
        for i in 1..edge.len().saturating_sub(1) {
            self.start("SOLID", on);
            for (c, p) in [(10, edge[0]), (11, edge[i]), (12, edge[i + 1]), (13, edge[i + 1])] { self.point(c, p); }
        }
    }
    fn done(self) -> String {
        let mut w = Writer::new(0.0);
        let b = if self.bounds.is_empty() { Rect::new(0.0, 0.0, 1.0, 1.0) } else { self.bounds };
        w.code(999, "Units are millimetres, scale 1:1");
        for (c, v) in [(0, "SECTION"), (2, "HEADER"), (9, "$ACADVER"), (1, "AC1009"), (9, "$INSUNITS"), (70, "4"), (9, "$MEASUREMENT"), (70, "1"), (9, "$LUNITS"), (70, "2"), (9, "$LUPREC"), (70, "3"), (9, "$DWGCODEPAGE"), (3, "ANSI_1252")] { w.code(c, v); }
        for (n, p) in [("$EXTMIN", b.min), ("$EXTMAX", b.max)] { w.code(9, n); w.num(10, p.x); w.num(20, p.y); w.num(30, 0.0); }
        w.code(9, "$LTSCALE");
        w.num(40, 1.0);
        w.code(0, "ENDSEC");
        for (c, v) in [(0, "SECTION"), (2, "TABLES"), (0, "TABLE"), (2, "LTYPE"), (70, "3")] { w.code(c, v); }
        for (n, says, bits) in [("CONTINUOUS", "Solid line", &[][..]), ("HIDDEN", "Hidden __ __ __ __", &[3.0, -1.0]), ("CENTRE", "Centre ____ _ ____ _", &[8.0, -1.0, 1.0, -1.0])] {
            for (c, v) in [(0, "LTYPE"), (2, n), (70, "64"), (3, says), (72, "65"), (73, &bits.len().to_string())] { w.code(c, v); }
            w.num(40, bits.iter().map(|b: &f64| b.abs()).sum());
            for b in bits { w.num(49, *b); }
        }
        // only layers that are used, so that nobody looks for something on an empty one
        let has = |n: &str| self.out.contains(&format!("  8\r\n{n}\r\n"));
        let mut used: Vec<(String, u32, &str)> = self.own.iter().filter(|l| has(&l.0)).map(|l| (l.0.clone(), l.1, "CONTINUOUS")).collect();
        for s in Sort::ALL { let c = coat(self.coats, s); if c.name != "0" && has(&c.name) && !used.iter().any(|u| u.0.eq_ignore_ascii_case(&c.name)) { used.push((c.name, u32::from(c.color), c.line.plain())); } }
        for (c, v) in [(0, "ENDTAB"), (0, "TABLE"), (2, "LAYER"), (70, &(used.len() + 1).to_string())] { w.code(c, v); }
        for l in std::iter::once(("0".to_string(), 7, "CONTINUOUS")).chain(used) { for (c, v) in [(0, "LAYER"), (2, &l.0[..]), (70, "0"), (62, &l.1.to_string()), (6, l.2)] { w.code(c, v); } }
        for (c, v) in [(0, "ENDTAB"), (0, "TABLE"), (2, "STYLE"), (70, "1"), (0, "STYLE"), (2, "STANDARD"), (70, "0"), (40, "0.0"), (41, "1.0"), (50, "0.0"), (71, "0"), (42, "3.5"), (3, "isocp"), (4, ""), (0, "ENDTAB"), (0, "ENDSEC"), (0, "SECTION"), (2, "BLOCKS"), (0, "ENDSEC"), (0, "SECTION"), (2, "ENTITIES")] { w.code(c, v); }
        w.out.push_str(&self.out);
        w.code(0, "ENDSEC");
        w.code(0, "EOF");
        w.out
    }
}

/// Letters of the old form: signs by their short names, everything else beyond the plain ones by its number.
fn coded(s: &str) -> String {
    s.chars().map(|c| match c {
        '⌀' => "%%c".into(), '°' => "%%d".into(), '±' => "%%p".into(), '%' => "%%%".into(), '×' => "x".into(), '−' | '–' => "-".into(), '’' => "'".into(),
        ' '..='~' => c.to_string(),
        '\u{a0}'..='\u{ff}' => format!("%%{:03}", c as u32),
        c if has_letter(c) => c.to_string(),
        _ => "?".into(),
    }).collect()
}

impl Drawing {
    /// The whole sheet as DXF, at the size of the paper.
    pub fn dxf(&self) -> String {
        let mut w = Writer { coats: &self.coats, ..Writer::new(self.h) };
        // light and shade are for the eye, not for a machine
        for i in self.items.iter().filter(|i| i.is_finite() && i.layer != Layer::Shade) {
            let sort = sort(i.layer);
            match &i.draw {
                Draw::Line { trace, dash, pen } => {
                    // this form of the file knows no thickness, so thin lines of the frame lie on a layer of their own
                    let sort = if i.layer == Layer::Frame && *pen < 0.3 { Sort::FrameThin } else { sort };
                    // the file knows two sorts of dashes by itself; on any other layer they are drawn one by one
                    let known = (*dash == Dash::None || coat(&self.coats, sort).line == sort.coat().line) && matches!((i.layer, dash), (_, Dash::None) | (Layer::Hidden, Dash::Hidden) | (Layer::Centre, Dash::Chain(_)));
                    if known { w.trace(sort.plain(), trace); } else { for p in dash.pieces(trace, 1.0) { w.trace(sort.plain(), &p); } }
                }
                Draw::Text(t) => w.text(sort.plain(), t),
                Draw::Fill { edge, .. } => w.fill(sort.plain(), edge),
            }
        }
        w.done()
    }
}

/// One view in real size, without anything around it: what is seen on the layer VISIBLE, and HIDDEN and THIN if they are asked for.
pub fn view_dxf(f: &Flat, hidden: bool, thin: bool) -> String {
    let mut w = Writer::new(0.0);
    for i in &f.lines {
        let on = match i.kind { Kind::Visible => "VISIBLE", Kind::Hidden if hidden => "HIDDEN", Kind::Thin if thin => "THIN", _ => continue };
        w.trace(on, &i.trace.moved(&crate::trace::Put { o: Vec2::ZERO, x: 1.0, y: -1.0 }));
    }
    w.done()
}

/// A flat shape to be cut out of a sheet: the line around it and the lines around its holes, in millimetres with y upwards.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline { pub outside: Vec<Vec<Trace>>, pub holes: Vec<Vec<Trace>>, /** The middles of its bends, and whether they go up. */ pub bends: Vec<(Vec2, Vec2, bool)>, /** What is pressed into it: the layer of each form and its border. */ pub forms: Vec<(String, Vec<Trace>)> }

impl Outline {
    /// Ready for a laser or a water jet: every line closed and in one piece, the outside on the layer OUTSIDE, everything else on HOLES.
    /// Holes come first, as they are cut first. Bends are no cuts, so they stand on the layers BEND_UP and BEND_DOWN,
    /// and every kind of form on a layer of its own.
    pub fn dxf(&self) -> String { self.dxf_on(&[]) }
    /// The same on the layers of a company, see [`crate::Rules::coats`].
    pub fn dxf_on(&self, coats: &[Coat]) -> String {
        let mut w = Writer { coats, ..Writer::new(0.0) };
        let up = crate::trace::Put { o: Vec2::ZERO, x: 1.0, y: -1.0 };
        for (on, all) in [("HOLES", &self.holes), ("OUTSIDE", &self.outside)] { for l in all { w.ring(on, &l.iter().map(|t| t.moved(&up)).collect::<Vec<_>>()); } }
        for (a, b, rises) in &self.bends { w.trace(if *rises { "BEND_UP" } else { "BEND_DOWN" }, &Trace::Line { a: *a, b: *b }.moved(&up)); }
        for (on, l) in &self.forms { w.ring(on, &l.iter().map(|t| t.moved(&up)).collect::<Vec<_>>()); }
        w.done()
    }
    /// How much of the sheet stays.
    pub fn area(&self) -> f64 { let a = |v: &Vec<Vec<Trace>>| v.iter().map(|l| crate::trace::area(l).abs()).sum::<f64>(); a(&self.outside) - a(&self.holes) }
}

/// A line for a machine: its layer, its places with y upwards, each with the bend to the next one (the tangent of a quarter of its angle, above
/// zero to the left), and whether it is closed.
pub struct Bent { pub on: usize, pub at: Vec<(Vec2, f64)>, pub closed: bool }
/// Lines in the order they are cut, on layers of these names and colours.
pub fn lines_dxf(layers: &[(&str, u32)], lines: &[Bent]) -> String {
    let mut w = Writer::new(0.0);
    w.own = layers.iter().map(|l| (l.0.to_string(), l.1)).collect();
    let up = |p: &[(Vec2, f64)]| -> Vec<(Vec2, f64)> { p.iter().map(|(p, k)| (Vec2::new(p.x, -p.y), -k)).collect() };
    for l in lines {
        let on = layers[l.on].0;
        let mut at = up(&l.at);
        match (&l.at[..], l.closed) {
            // a full circle, as every machine knows it
            ([a, b], true) if a.1.abs() == 1.0 && a.1 == b.1 => w.trace(on, &Trace::circle((at[0].0 + at[1].0) * 0.5, 0.5 * a.0.dist(b.0))),
            ([a, _], false) if a.1 == 0.0 => w.trace(on, &Trace::Line { a: at[0].0, b: at[1].0 }),
            (_, true) => { at.push(at[0]); w.bent(on, &at, true); }
            _ => w.bent(on, &at, false),
        }
    }
    w.done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arcs_follow_a_curve() {
        // an ellipse becomes some tens of arcs, none further off than allowed
        let e = Trace::Ellipse { c: Vec2::new(3.0, 4.0), p: Vec2::new(30.0, 10.0), q: Vec2::new(-4.0, 12.0), from: 0.4, sweep: 5.0 };
        let l = arcs(&dense(&e), CLOSE);
        assert!(l.len() < 90, "{}", l.len());
        let mut most = 0f64;
        for w in l.windows(2) {
            let (a, b, k) = (w[0].0, w[1].0, w[0].1);
            for i in 1..8 {
                // a point of the arc: from its chord by what the bend says
                let t = i as f64 / 8.0;
                let q = if k == 0.0 { a.lerp(b, t) } else { let d = b - a; let c = a + d * 0.5 + d.perp() * ((1.0 - k * k) / (4.0 * k)); let w = 4.0 * k.atan() * t; let (s, o) = w.sin_cos(); let x = a - c; c + Vec2::new(x.x * o - x.y * s, x.x * s + x.y * o) };
                most = most.max(e.nearest(q).1);
            }
        }
        assert!(most < 2.0 * CLOSE, "{most}");
        // points in one line are one line, and a circle one or two arcs
        assert_eq!(arcs(&(0..50).map(|i| Vec2::new(i as f64, 2.0 * i as f64)).collect::<Vec<_>>(), 1e-3).len(), 2);
        assert!(arcs(&Trace::circle(Vec2::ZERO, 5.0).points(1e-4), 1e-3).len() <= 3);
    }

    #[test]
    fn bends_stand_on_their_own_layers() {
        let p = [[0.0, 0.0], [50.0, 0.0], [50.0, 30.0], [0.0, 30.0]].map(|p| Vec2::new(p[0], p[1]));
        let mut o = Outline { outside: vec![(0..4).map(|i| Trace::Line { a: p[i], b: p[(i + 1) % 4] }).collect()], ..Default::default() };
        assert!(!o.dxf().contains("BEND"));
        o.bends = vec![(Vec2::new(0.0, 10.0), Vec2::new(50.0, 10.0), true), (Vec2::new(0.0, 20.0), Vec2::new(50.0, 20.0), false)];
        let t = o.dxf().replace("\r\n", "|");
        // up is up in the file
        assert!(t.contains("|LINE|  8|BEND_UP| 10|0.0| 20|10.0| 30|0.0| 11|50.0| 21|10.0|") && t.contains("|LINE|  8|BEND_DOWN| 10|0.0| 20|20.0|"), "{t}");
    }
}

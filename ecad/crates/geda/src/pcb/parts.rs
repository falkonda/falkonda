//! Parts, their pins and pads. The file has them as they lie on the board, already turned, so how far
//! is found by comparing parts of the same kind.

use ecad_say::word;
use super::flags::{self, Flags, Spokes};
use super::font::Font;
use super::tree::Item;
use ecad_geom::{Angle, Arc, Geometry, Nm, Pt, pt};
use ecad_import::board::*;
use ecad_import::{Level, Report, map_geometry};
use std::collections::HashMap;

/// A pin or a via.
#[derive(Clone, Debug)]
pub struct Pin {
    pub at: Pt,
    pub size: Nm,
    /// Between its copper and that of an area.
    pub gap: Nm,
    pub mask: Nm,
    pub hole: Nm,
    pub name: String,
    pub number: String,
    pub flags: Flags,
}

impl Pin {
    pub fn is_bare(&self) -> bool {
        self.flags.is_hole || self.size <= self.hole
    }

    pub fn copper(&self) -> Copper {
        let shape = if self.flags.is_square {
            PadShape::Rect
        } else if self.flags.is_octagon {
            PadShape::Chamfered { radius: 0.0, chamfer: 0.292_893, corners: Corners { top_left: true, top_right: true, bottom_left: true, bottom_right: true } }
        } else {
            PadShape::Circle
        };
        Copper { shape, size: pt(self.size, self.size), offset: Pt::default() }
    }
}

/// `at` is where the numbers of a pin count from.
pub fn pin(i: &Item, at: Pt) -> Pin {
    let n = i.words.len();
    let is_via = i.is("Via");
    let mut out = Pin { at: at + pt(i.length(0), i.length(1)), size: i.length(2), gap: 0, mask: 0, hole: 0, name: String::new(), number: String::new(), flags: flags::of(i, n.saturating_sub(1)) };
    // Old files say less.
    let words = if is_via { 2 } else { 3 };
    let (clear, mask, hole) = match n - words.min(n) {
        6.. => (Some(3), Some(4), Some(5)),
        5 => (Some(3), None, Some(4)),
        4 => (None, None, Some(3)),
        _ => (None, None, if is_via || n != 6 { None } else { Some(3) }),
    };
    out.gap = clear.map_or(254_000, |c| i.length(c) / 2);
    out.mask = mask.map_or(out.size + 152_400, |m| i.length(m));
    out.hole = hole.map_or(out.size / 2, |h| i.length(h));
    if is_via {
        i.text(n.saturating_sub(2)).clone_into(&mut out.name);
    } else if n >= 7 {
        i.text(n - 3).clone_into(&mut out.name);
        i.text(n - 2).clone_into(&mut out.number);
    } else {
        i.text(n.saturating_sub(2)).clone_into(&mut out.number);
    }
    out
}

/// A flat pad: a line with a width.
#[derive(Clone, Debug)]
pub struct Flat {
    pub ends: (Pt, Pt),
    pub size: Nm,
    pub gap: Nm,
    pub mask: Nm,
    pub name: String,
    pub number: String,
    pub flags: Flags,
}

fn flat(i: &Item, at: Pt) -> Flat {
    let n = i.words.len();
    let p = |k: usize| at + pt(i.length(k), i.length(k + 1));
    let size = i.length(4);
    Flat {
        ends: (p(0), p(2)),
        size,
        gap: if n >= 10 { i.length(5) / 2 } else { 254_000 },
        mask: if n >= 10 { i.length(6) } else { size + 152_400 },
        name: if n >= 8 { i.text(n - 3).to_owned() } else { String::new() },
        number: i.text(n.saturating_sub(2)).to_owned(),
        flags: flags::of(i, n.saturating_sub(1)),
    }
}

impl Flat {
    pub fn copper(&self) -> (Copper, Angle, Pt) {
        let (a, b) = self.ends;
        let long = a.distance(b).round() as Nm;
        let turn = if long == 0 { 0.0 } else { f64::from(a.y - b.y).atan2(f64::from(b.x - a.x)).to_degrees().rem_euclid(180.0) };
        let turn = if (turn - 90.0).abs() < 0.01 { 90.0 } else { (turn * 1000.0).round() / 1000.0 };
        let shape = match (self.flags.is_square, long) {
            (true, _) => PadShape::Rect,
            (_, 0) => PadShape::Circle,
            _ => PadShape::Oval,
        };
        (Copper { shape, size: pt(long + self.size, self.size), offset: Pt::default() }, Angle(turn % 180.0), pt(a.x + (b.x - a.x) / 2, a.y + (b.y - a.y) / 2))
    }
}

/// A part as the file has it, with everything where it is on the board.
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub about: String,
    pub name: String,
    pub value: String,
    pub at: Pt,
    pub flags: Flags,
    pub pins: Vec<Pin>,
    pub flats: Vec<Flat>,
    pub drawings: Vec<(Geometry, Nm)>,
    pub more: Vec<(String, String)>,
    text: Option<(Pt, f64, f64)>,
    /// How far it is turned to the left.
    pub turn: f64,
}

/// Where an arc goes. Zero degrees is on the left, and more is to the left on the screen.
pub fn arc(center: Pt, size: (Nm, Nm), start: f64, delta: f64) -> Vec<Geometry> {
    let at = |turn: f64| {
        let (y, x) = turn.to_radians().sin_cos();
        center + pt(-(f64::from(size.0) * x).round() as Nm, (f64::from(size.1) * y).round() as Nm)
    };
    if size.0 <= 0 || size.1 <= 0 || delta == 0.0 {
        return Vec::new();
    }
    let is_whole = delta.abs() >= 359.99;
    if size.0 != size.1 {
        let n = (delta.abs().min(360.0) / 5.0).ceil().max(2.0);
        let points: Vec<Pt> = (0..=n as usize).map(|i| at(start + delta.clamp(-360.0, 360.0) * i as f64 / n)).collect();
        return points.windows(2).map(|w| Geometry::Line(w[0], w[1])).collect();
    }
    if is_whole {
        return vec![Geometry::Circle { center, radius: size.0 }];
    }
    let (start, delta) = if delta < 0.0 { (start + delta, -delta) } else { (start, delta) };
    vec![Geometry::Arc(Arc { start: at(start), mid: at(start + delta / 2.0), end: at(start + delta) })]
}

pub fn read(e: &Item) -> Part {
    let n = e.words.len();
    let mark = e.all("Mark").next().map_or(Pt::default(), |m| pt(m.length(0), m.length(1)));
    let is_new = n >= 11;
    let (at, from) = if is_new { (pt(e.length(4), e.length(5)), pt(e.length(4), e.length(5))) } else { (mark, Pt::default()) };
    // The text comes after the place, and there may be no flags and no value.
    let first = match n {
        11.. => 6,
        9 | 10 => 4,
        8 => 3,
        _ => 2,
    };
    let has_flags = n >= 8;
    let words = usize::from(has_flags);
    let mut out = Part {
        about: e.text(words).trim().to_owned(),
        name: e.text(words + 1).trim().to_owned(),
        value: if n >= 9 { e.text(3).trim().to_owned() } else { String::new() },
        at,
        flags: if has_flags { flags::of(e, 0) } else { Flags::default() },
        text: Some((from + pt(e.length(first), e.length(first + 1)), e.number(first + 2), e.number(first + 3))),
        turn: e.number(first + 2) * 90.0 % 360.0,
        ..Part::default()
    };
    for i in &e.items {
        let p = |k: usize| from + pt(i.length(k), i.length(k + 1));
        if i.is("Pin") {
            out.pins.push(pin(i, from));
        } else if i.is("Pad") {
            out.flats.push(flat(i, from));
        } else if i.is("ElementLine") {
            out.drawings.push((Geometry::Line(p(0), p(2)), i.length(4)));
        } else if i.is("ElementArc") {
            out.drawings.extend(arc(p(0), (i.length(2), i.length(3)), i.number(4), i.number(5)).into_iter().map(|g| (g, i.length(6))));
        } else if i.is("Attribute") {
            out.more.push((i.text(0).to_owned(), i.text(1).to_owned()));
        }
    }
    out
}

/// Where its pads are, with their numbers.
fn spots(p: &Part) -> Vec<(&str, Pt)> {
    let pins = p.pins.iter().map(|p| (p.number.as_str(), p.at));
    pins.chain(p.flats.iter().map(|f| (f.number.as_str(), f.copper().2))).collect()
}

/// How far `b` is turned against `a`, if it is the same part.
fn between(a: &Part, b: &Part) -> Option<f64> {
    let (a, b) = (spots(a), spots(b));
    if a.len() != b.len() || a.len() < 2 || a.iter().zip(&b).any(|(a, b)| a.0 != b.0) {
        return None;
    }
    let (from, to) = (a[0].1, b[0].1);
    let far = (1..a.len()).max_by_key(|i| a[*i].1.distance(from) as i64)?;
    let turn = |p: Pt| f64::from(-p.y).atan2(f64::from(p.x)).to_degrees();
    let mut by = turn(b[far].1 - to) - turn(a[far].1 - from);
    let near = (by / 90.0).round() * 90.0;
    by = if (by - near).abs() < 0.2 { near } else { (by * 100.0).round() / 100.0 };
    let is_there = |a: Pt, b: Pt| (a - from).rotated(Angle(by)).distance(b - to) < 60_000.0;
    a.iter().zip(&b).all(|(a, b)| is_there(a.1, b.1)).then_some(by)
}

/// The direction of a text says how a part is turned, but people turn texts too. The pads of parts
/// with the same name know it better.
pub fn turn(parts: &mut [Part]) {
    let mut first: HashMap<(String, bool, usize), usize> = HashMap::new();
    for i in 0..parts.len() {
        let key = (parts[i].about.clone(), parts[i].flags.is_below, parts[i].pins.len() + parts[i].flats.len());
        let k = *first.entry(key).or_insert(i);
        if let Some(by) = between(&parts[k], &parts[i]).filter(|_| k != i) {
            parts[i].turn = (parts[k].turn + by).rem_euclid(360.0);
        }
    }
}

fn mask(size: Nm, opening: Nm) -> Option<Nm> {
    (opening > 0).then(|| (opening - size) / 2)
}

/// The pad of a pin.
pub fn hole(p: &Pin, copper: &LayerSet) -> Pad {
    let is_bare = p.is_bare();
    let mut layers: Vec<Layer> = copper.iter().collect();
    let open = mask(if is_bare { p.hole } else { p.size }, p.mask);
    layers.extend(open.iter().flat_map(|_| [Layer::F_MASK, Layer::B_MASK]));
    let size = if is_bare { p.hole } else { p.size };
    Pad {
        kind: if is_bare { PadKind::Mechanical } else { PadKind::ThroughHole },
        hole: Some(Hole { size: pt(p.hole, p.hole), slot: false }),
        copper: Stack::Same(if is_bare { Copper { shape: PadShape::Circle, size: pt(size, size), offset: Pt::default() } } else { p.copper() }),
        mask_margin: open.map(|o| o.max(0)),
        pin_name: if p.name == p.number { String::new() } else { p.name.clone() },
        connect: match p.flags.spokes.first() {
            Some((_, Spokes::Solid)) => Some(Connect::Solid),
            Some(_) => Some(Connect::Thermal),
            None => None,
        },
        ..Pad::smd(if is_bare { "" } else { &p.number }, p.at, Pt::default(), layers.into_iter().collect())
    }
}

/// Makes our part of it. The pads stay in the order: pins, then flat ones.
pub fn part(p: &Part, key: String, font: &Font, copper: &LayerSet, report: &mut Report) -> Footprint {
    let back = p.flags.is_below;
    let silk = if back { Layer::B_SILK } else { Layer::F_SILK };
    let name = if p.about.is_empty() { format!("Part-{}", p.pins.len() + p.flats.len()) } else { p.about.clone() };
    let reference = match p.text {
        Some((at, turn, scale)) if !p.name.is_empty() => Text { visible: !p.flags.is_name_hidden, ..font.text(&p.name, at, turn, scale, silk, back) },
        _ => Text::hidden(p.name.clone(), back),
    };
    let mut f = Footprint {
        key,
        name,
        position: p.at,
        angle: Angle(p.turn),
        back,
        locked: p.flags.is_locked,
        fields: vec![Field { name: "Reference".to_owned(), text: reference }, Field { name: "Value".to_owned(), text: Text::hidden(p.value.clone(), back) }],
        ..Footprint::default()
    };
    f.fields.last_mut().expect("two fields").text.position = p.at;
    for (name, value) in &p.more {
        let is_own = f.fields.iter().any(|o| o.name.eq_ignore_ascii_case(name));
        if !name.trim().is_empty() && !is_own {
            f.fields.push(Field { name: name.trim().to_owned(), text: Text { position: p.at, ..Text::hidden(value.clone(), back) } });
        }
    }
    for own in &p.pins {
        if own.flags.shape.is_some_and(|s| s > 1) {
            report.item(Level::Changed, word!("Pins of a form that only pcb-rnd has are round"), format!("{} {}", p.name, own.number));
        }
        f.pads.push(hole(own, copper));
    }
    for own in &p.flats {
        let (shape, turn, at) = own.copper();
        let below = own.flags.is_below;
        let (on, open, paste) = if below { (Layer::B_CU, Layer::B_MASK, Layer::B_PASTE) } else { (Layer::F_CU, Layer::F_MASK, Layer::F_PASTE) };
        let margin = mask(own.size, own.mask);
        let layers = [on].into_iter().chain(margin.map(|_| open)).chain((!own.flags.has_no_paste).then_some(paste));
        f.pads.push(Pad {
            copper: Stack::Same(shape),
            angle: turn,
            mask_margin: margin,
            pin_name: if own.name == own.number { String::new() } else { own.name.clone() },
            ..Pad::smd(own.number.clone(), at, Pt::default(), layers.collect())
        });
    }
    f.drawings = p.drawings.iter().map(|(g, w)| Drawing::line(g.clone(), *w, silk)).collect();
    f.mounting = Mounting::of(&f.pads);
    // From here on places count from the part.
    let (at, turn) = (f.position, f.angle);
    let local = |p: Pt| (p - at).rotated(-turn);
    for p in &mut f.pads {
        p.position = local(p.position);
        p.angle = Angle((p.angle.0 - turn.0).rem_euclid(360.0));
    }
    f.drawings.iter_mut().for_each(|d| d.geometry = map_geometry(&d.geometry, &local));
    f.fields.iter_mut().for_each(|t| t.text.position = local(t.text.position));
    f
}

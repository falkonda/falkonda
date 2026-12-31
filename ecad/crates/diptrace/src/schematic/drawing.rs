//! What a symbol looks like, whether it stands in a schematic or in a library.

use crate::binary::bytes::Row;
use crate::design::{barred, nm, point};
use ecad_geom::{HAlign, LineStyle, Nm, Pt, VAlign, Vec2, pt};
use ecad_import::letters::plain;
use ecad_import::schematic::{
    self as to, Figure, Paint, Pen, PinKind, PinShape, Shape, SymbolThing, TextStyle, Turn, Way,
};
use crate::pattern::Letters;
use std::collections::{BTreeSet, HashMap};

/// A drawing with the places as they are in the file, so that turning it is exact.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub pins: Vec<Pin>,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    /// How it is drawn.
    pub look: i64,
    /// Where it goes from the body, in quarters: left, up, right, down.
    pub way: i64,
    /// Where it leaves the body.
    pub at: Pt,
    pub length: i64,
    pub name: String,
    pub number: String,
    pub shows_name: bool,
    pub electric: i64,
    /// Of the letters of its name, in points.
    pub size: i64,
    /// Other pads that the part connects with it inside.
    pub others: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub kind: i64,
    /// Quarters that a text is turned by.
    pub turn: i64,
    pub points: Vec<Pt>,
    pub width: i64,
    pub text: String,
    pub size: i64,
}

fn raw(x: i64, y: i64) -> Pt {
    let v = |v: i64| v.clamp(-100_000_000, 100_000_000) as i32;
    pt(v(x), v(y))
}

/// The points behind a shape.
pub fn raws(rows: &[Row]) -> Vec<Pt> {
    rows.iter().map(|p| raw(p.int(0), p.int(1))).collect()
}

/// Ours for one of theirs.
pub fn here(p: Pt) -> Pt {
    let p = point(p.x.into(), p.y.into());
    pt(step(p.x), step(p.y))
}

/// Schematics have a grid of 100 nm.
pub fn step(v: Nm) -> Nm {
    (v + 50).div_euclid(100) * 100
}

impl Drawing {
    /// Of a part in a schematic.
    pub fn of_part(pins: &[Row], shapes: &[(Row, Vec<Row>, Row)]) -> Drawing {
        let pins = pins.iter().map(|p| Pin {
            look: p.int(1),
            way: p.int(2),
            at: raw(p.int(5), p.int(6)),
            length: p.int(7),
            name: p.text(8).trim().to_owned(),
            number: p.text(9).trim().to_owned(),
            shows_name: p.flag(11),
            electric: p.int(16),
            size: p.int(21),
            others: Vec::new(),
        });
        Drawing { pins: pins.collect(), lines: shapes.iter().map(Line::of).collect() }
    }

    /// Of a part in a library. What was taken away is still in the file, but switched off.
    pub fn of_library(pins: &[Row], shapes: &[(Row, Vec<Row>, Row)]) -> Drawing {
        let pins = pins.iter().filter(|p| p.flag(0)).map(|p| Pin {
            look: p.int(1),
            way: p.int(2),
            at: raw(p.int(4), p.int(5)),
            length: p.int(6),
            name: p.text(7).trim().to_owned(),
            number: p.text(8).trim().to_owned(),
            shows_name: p.flag(9),
            electric: p.int(14),
            size: p.int(17),
            others: Vec::new(),
        });
        Drawing { pins: pins.collect(), lines: shapes.iter().filter(|s| s.0.flag(0)).map(Line::of).collect() }
    }

    pub fn shift(&mut self, by: Pt) {
        self.pins.iter_mut().for_each(|p| p.at = p.at + by);
        self.lines.iter_mut().flat_map(|l| &mut l.points).for_each(|p| *p = *p + by);
    }

    /// The same turned on the page.
    pub fn turned(&self, turn: Turn) -> Drawing {
        let quarters = i64::from(turn.parts().0 / 90);
        let to = |p: Pt| turn.apply(p);
        let pins = self.pins.iter().map(|p| {
            let end = to(way(p.way).point(1));
            let way = (0..4).find(|w| way(*w).point(1) == end).unwrap_or_default();
            Pin { way, at: to(p.at), ..p.clone() }
        });
        let lines = self.lines.iter().map(|l| {
            let mut points: Vec<Pt> = l.points.iter().map(|p| to(*p)).collect();
            if let (4..=7 | 10, [a, b]) = (l.kind, &points[..]) {
                points = vec![pt(a.x.min(b.x), a.y.min(b.y)), pt(a.x.max(b.x), a.y.max(b.y))];
            }
            let turn = if l.kind == TEXT { (l.turn + quarters).rem_euclid(4) } else { 0 };
            Line { turn, points, ..l.clone() }
        });
        Drawing { pins: pins.collect(), lines: lines.collect() }
    }

    /// Whether the two look the same, but for the turn of texts, which stay readable.
    pub fn is_like(&self, other: &Drawing) -> bool {
        let near = |a: Pt, b: Pt| (a.x - b.x).abs() <= 60 && (a.y - b.y).abs() <= 60;
        let pins = |(a, b): (&Pin, &Pin)| {
            near(a.at, b.at) && Pin { at: b.at, name: b.name.clone(), ..a.clone() } == *b
        };
        let lines = |(a, b): (&Line, &Line)| {
            let is_near = |a: &[Pt], b: &[Pt]| a.iter().zip(b).all(|(a, b)| near(*a, *b));
            let back: Vec<Pt> = a.points.iter().rev().copied().collect();
            a.kind == b.kind
                && a.text == b.text
                && a.points.len() == b.points.len()
                && (a.kind == TEXT || is_near(&a.points, &b.points) || is_near(&back, &b.points))
        };
        self.pins.len() == other.pins.len()
            && self.lines.len() == other.lines.len()
            && self.pins.iter().zip(&other.pins).all(pins)
            && self.lines.iter().zip(&other.lines).all(lines)
    }

    pub fn things(&self) -> Vec<SymbolThing> {
        let figures = self.lines.iter().flat_map(Line::figures).map(SymbolThing::Figure);
        let texts = self.lines.iter().filter_map(Line::label).map(SymbolThing::Text);
        let pins = self.pins.iter().map(|p| SymbolThing::Pin(p.pin()));
        // They lie on the pin, where KiCad takes them as connected. Those of the file stay in front.
        let others = self.pins.iter().flat_map(|p| {
            let hidden = move |n: &String| to::Pin { number: n.clone(), kind: PinKind::Passive, hidden: true, ..p.pin() };
            p.others.iter().map(hidden).map(SymbolThing::Pin)
        });
        figures.chain(texts).chain(pins).chain(others).collect()
    }
}

/// Gives pins the pads without a pin that their part connects with them inside. `pads` are the
/// numbers of the pads by those in the file.
pub fn join<'a>(units: &mut [Drawing], joined: impl Iterator<Item = &'a Row>, pads: &HashMap<i64, &str>) {
    let mut groups: Vec<BTreeSet<&str>> = Vec::new();
    for pair in joined {
        let (Some(a), Some(b)) = (pads.get(&pair.int(0)), pads.get(&pair.int(1))) else { continue };
        let (own, others) = groups.into_iter().partition(|g: &BTreeSet<&str>| g.contains(a) || g.contains(b));
        groups = others;
        groups.push(own.into_iter().flatten().chain([*a, *b]).filter(|n| !n.is_empty()).collect());
    }
    let known: BTreeSet<String> = units.iter().flat_map(|u| &u.pins).map(|p| p.number.clone()).collect();
    for group in groups {
        let pin = units.iter_mut().flat_map(|u| &mut u.pins).find(|p| group.contains(p.number.as_str()));
        if let Some(pin) = pin {
            pin.others = group.into_iter().filter(|n| !known.contains(*n)).map(str::to_owned).collect();
        }
    }
}

/// Where a pin goes from the body.
fn way(quarters: i64) -> Way {
    match quarters.rem_euclid(4) {
        0 => Way::Left,
        1 => Way::Up,
        2 => Way::Right,
        _ => Way::Down,
    }
}

impl Pin {
    /// Where wires connect.
    pub fn end(&self) -> Pt {
        self.at + way(self.way).point(self.length.clamp(0, 10_000_000) as i32)
    }

    pub fn way(&self) -> Way {
        way(self.way)
    }

    fn pin(&self) -> to::Pin {
        let (at, body) = (here(self.end()), here(self.at));
        let size = Letters::new(self.size as f64).high;
        to::Pin {
            name: barred(&self.name),
            number: self.number.clone(),
            kind: kind(self.electric),
            shape: match self.look {
                1 => PinShape::Inverted,
                2 => PinShape::InputLow,
                3 => PinShape::OutputLow,
                4 => PinShape::NonLogic,
                13 => PinShape::Clock,
                _ => PinShape::Line,
            },
            at,
            way: way(self.way).back(),
            length: (at.x - body.x).abs() + (at.y - body.y).abs(),
            hidden: false,
            name_size: if self.shows_name { size } else { 0 },
            number_size: Letters::new(PINS).high,
        }
    }
}

/// Of the numbers of pins, in points.
const PINS: f64 = 5.0;

/// Signs of pins that we have. The others are only words here.
pub fn has_sign(look: i64) -> bool {
    matches!(look, 0..=4 | 13)
}

fn kind(electric: i64) -> PinKind {
    match electric {
        1 | 7 | 8 => PinKind::Passive,
        2 => PinKind::Input,
        3 => PinKind::Output,
        4 => PinKind::Bidirectional,
        5 => PinKind::OpenEmitter,
        6 => PinKind::OpenCollector,
        9 => PinKind::TriState,
        10 => PinKind::PowerIn,
        _ => PinKind::Unspecified,
    }
}

pub const TEXT: i64 = 10;

impl Line {
    fn of((row, points, _): &(Row, Vec<Row>, Row)) -> Line {
        Line {
            turn: row.int(1).rem_euclid(4),
            kind: row.int(2),
            size: row.int(3),
            text: row.text(7).to_owned(),
            width: row.int(8),
            points: raws(points),
        }
    }

    pub fn figures(&self) -> Vec<Figure> {
        let at: Vec<Pt> = self.points.iter().map(|p| here(*p)).collect();
        figures(self.kind, &at, Pen { width: step(nm(self.width.max(0))), ..Pen::default() }, Paint::Outline)
    }

    /// The text of the drawing, if it is one.
    pub fn label(&self) -> Option<to::Text> {
        let [a, b] = self.points[..] else { return None };
        if self.kind != TEXT || self.text.trim().is_empty() {
            return None;
        }
        let vertical = self.turn % 2 == 1;
        Some(Letters::new(self.size as f64).text(&self.text, here(a), here(b), vertical))
    }
}

/// The lines of a shape. `fill` is the paint of what is filled.
pub fn figures(kind: i64, at: &[Pt], pen: Pen, fill: Paint) -> Vec<Figure> {
    let one = |shape: Shape, paint: Paint| vec![Figure { shape, pen, paint }];
    let filled = |yes: bool| if yes { fill } else { Paint::None };
    match (kind, at) {
        (1, [a, b, ..]) if a != b => one(Shape::Lines(vec![*a, *b]), Paint::None),
        (2, [a, m, b, ..]) => {
            // Points on a line are no arc.
            let (v, w) = (*m - *a, *b - *a);
            let cross = f64::from(v.x) * f64::from(w.y) - f64::from(v.y) * f64::from(w.x);
            if a == b || cross.abs() < 1e4 * f64::from(w.x).hypot(f64::from(w.y)) {
                return if a == b { Vec::new() } else { one(Shape::Lines(vec![*a, *b]), Paint::None) };
            }
            one(Shape::Arc { start: *a, mid: *m, end: *b }, Paint::None)
        }
        (3, [a, b, ..]) if a != b => arrow(*a, *b, pen, fill),
        (4 | 5, [a, b, ..]) => one(Shape::Rect { a: *a, b: *b, radius: 0 }, filled(kind == 5)),
        (6 | 7, [a, b, ..]) => {
            let (w, h) = ((b.x - a.x).abs(), (b.y - a.y).abs());
            if (w - h).abs() <= 300 {
                let center = pt(step((a.x + b.x) / 2), step((a.y + b.y) / 2));
                return one(Shape::Circle { center, radius: step(w / 2) }, filled(kind == 7));
            }
            one(Shape::Rect { a: *a, b: *b, radius: w.min(h) / 2 }, filled(kind == 7))
        }
        (8, [_, _, ..]) => one(Shape::Lines(at.to_vec()), Paint::None),
        (9, [first, _, ..]) => {
            let mut all = at.to_vec();
            if all.last() != Some(first) {
                all.push(*first);
            }
            one(Shape::Lines(all), fill)
        }
        _ => Vec::new(),
    }
}

/// A line with a tip at its end.
fn arrow(a: Pt, b: Pt, pen: Pen, fill: Paint) -> Vec<Figure> {
    let d = b.vec() - a.vec();
    let long = d.length();
    let tip = (f64::from(pen.width) * 4.0).clamp(600_000.0, 3_000_000.0).min(long);
    let (u, side) = (Vec2::new(d.x / long, d.y / long), tip / 3.0);
    let base = Vec2::new(b.vec().x - u.x * tip, b.vec().y - u.y * tip);
    let at = |s: f64| {
        let p = Vec2::new(base.x - u.y * s, base.y + u.x * s).round();
        pt(step(p.x), step(p.y))
    };
    let head = vec![b, at(side), at(-side), b];
    vec![
        Figure { shape: Shape::Lines(vec![a, b]), pen, paint: Paint::None },
        Figure { shape: Shape::Lines(head), pen: Pen { width: -1, style: LineStyle::Solid, ..pen }, paint: fill },
    ]
}

impl Letters {
    /// A text in its box.
    pub fn text(self, text: &str, a: Pt, b: Pt, vertical: bool) -> to::Text {
        let (w, h) = ((b.x - a.x).abs(), (b.y - a.y).abs());
        let words = plain(text.trim_end());
        let size = self.fitted(&words, Some(if vertical { h } else { w }));
        let rise = if vertical { pt(-self.rise, 0) } else { pt(0, -self.rise) };
        let middle = pt((a.x + b.x) / 2, (a.y + b.y) / 2) + rise;
        to::Text { text: words, at: pt(step(middle.x), step(middle.y)), vertical, style: centered(size) }
    }
}

pub fn centered(size: Pt) -> TextStyle {
    TextStyle {
        size: pt(step(size.x), step(size.y)),
        h_align: HAlign::Center,
        v_align: VAlign::Center,
        ..TextStyle::default()
    }
}

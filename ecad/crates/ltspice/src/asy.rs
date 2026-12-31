//! A symbol of LTspice, and the lines that symbols and pages share.

use crate::text::{self, Stand};
use ecad_geom::{LineStyle, Pt, pt};
use ecad_import::schematic::{Figure, Paint, Pen, Shape};
use std::collections::BTreeMap;

/// Where the name of a part, its value and so on are, by LTspice's numbers for them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub at: Pt,
    pub stand: Stand,
    pub size: i32,
}

pub type Windows = BTreeMap<i32, Window>;

#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub at: Pt,
    pub name: String,
    /// Its place in the line of a netlist, from 1.
    pub order: Option<u32>,
    /// Where its name stands, and how far away.
    pub side: Stand,
    pub offset: i32,
    /// Whether nobody knows if it is there.
    pub guessed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub at: Pt,
    pub stand: Stand,
    pub size: i32,
    pub text: String,
}

/// Something drawn, with its places in LTspice's units.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub shape: Drawn,
    pub wide: bool,
    pub style: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Drawn {
    Line(Pt, Pt),
    Rect(Pt, Pt),
    /// The box around it.
    Circle(Pt, Pt),
    /// The box, the start and the end, against the clock.
    Arc(Pt, Pt, Pt, Pt),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    /// Whether it stands for a page of its own.
    pub is_block: bool,
    pub lines: Vec<Line>,
    pub notes: Vec<Note>,
    pub pins: Vec<Pin>,
    pub windows: Windows,
    pub attributes: Vec<(String, String)>,
}

/// A line of a file, word by word.
pub struct Words<'a>(pub &'a str);

impl<'a> Words<'a> {
    pub fn next(&mut self) -> &'a str {
        let text = self.0.trim_start_matches([' ', '\t']);
        let end = text.find([' ', '\t']).unwrap_or(text.len());
        self.0 = &text[end..];
        &text[..end]
    }

    pub fn int(&mut self) -> i32 {
        let word = self.next();
        word.parse().unwrap_or_else(|_| word.parse::<f64>().map_or(0, |v| v.round() as i32))
    }

    pub fn point(&mut self) -> Pt {
        pt(self.int(), self.int())
    }

    pub fn rest(&self) -> &'a str {
        self.0.strip_prefix([' ', '\t']).unwrap_or(self.0)
    }
}

pub fn window(words: &mut Words) -> (i32, Window) {
    let number = words.int();
    let (at, stand) = (words.point(), Stand::read(words.next()));
    (number, Window { at, stand, size: words.int() })
}

/// `LINE Normal 0 0 16 16 2` without its first word.
pub fn line(kind: &str, words: &mut Words) -> Option<Line> {
    let wide = words.next().eq_ignore_ascii_case("wide");
    let (a, b) = (words.point(), words.point());
    let shape = match kind {
        "LINE" => Drawn::Line(a, b),
        "RECTANGLE" => Drawn::Rect(a, b),
        "CIRCLE" => Drawn::Circle(a, b),
        "ARC" => Drawn::Arc(a, b, words.point(), words.point()),
        _ => return None,
    };
    Some(Line { shape, wide, style: words.int() })
}

pub fn attribute(words: &mut Words) -> (String, String) {
    (words.next().to_owned(), words.rest().trim_end().to_owned())
}

/// Whether this is a symbol of LTspice.
pub fn is_one(data: &[u8]) -> bool {
    let head = text::read(&data[..data.len().min(400) & !1]);
    let mut lines = head.lines().map(str::trim).filter(|l| !l.is_empty());
    lines.next().is_some_and(|l| l.to_ascii_lowercase().starts_with("version "))
        && lines.next().is_some_and(|l| l.to_ascii_lowercase().starts_with("symboltype"))
}

pub fn read(text: &str) -> Drawing {
    let mut out = Drawing::default();
    for line_text in text.lines() {
        let mut words = Words(line_text);
        let kind = words.next().to_ascii_uppercase();
        match kind.as_str() {
            "SYMBOLTYPE" => out.is_block = words.next().eq_ignore_ascii_case("block"),
            "WINDOW" => {
                let (number, w) = window(&mut words);
                out.windows.insert(number, w);
            }
            "SYMATTR" => out.attributes.push(attribute(&mut words)),
            "TEXT" => {
                let (at, stand, size) = (words.point(), Stand::read(words.next()), words.int());
                out.notes.push(Note { at, stand, size, text: text::lines(words.rest().trim_end()) });
            }
            "PIN" => {
                let (at, side, offset) = (words.point(), Stand::read(words.next()), words.int());
                out.pins.push(Pin { at, name: String::new(), order: None, side, offset, guessed: false });
            }
            "PINATTR" => {
                let (name, value) = attribute(&mut words);
                let Some(pin) = out.pins.last_mut() else { continue };
                match name.to_ascii_lowercase().as_str() {
                    "pinname" => pin.name = value,
                    "spiceorder" => pin.order = value.trim().parse().ok(),
                    _ => {}
                }
            }
            kind => out.lines.extend(line(kind, &mut words)),
        }
    }
    out
}

impl Drawing {
    pub fn attribute(&self, name: &str) -> &str {
        self.attributes.iter().rev().find(|a| a.0.eq_ignore_ascii_case(name)).map_or("", |a| &a.1)
    }

    /// The box around its body, without texts.
    pub fn bounds(&self) -> Option<(Pt, Pt)> {
        let corners = self.lines.iter().flat_map(|l| match l.shape {
            Drawn::Line(a, b) | Drawn::Rect(a, b) | Drawn::Circle(a, b) | Drawn::Arc(a, b, ..) => [a, b],
        });
        corners.map(|p| (p, p)).reduce(|(a, b), (c, d)| {
            (pt(a.x.min(c.x), a.y.min(c.y)), pt(b.x.max(d.x), b.y.max(d.y)))
        })
    }
}

impl Line {
    /// The same as one of our figures.
    pub fn figure(&self) -> Figure {
        let style = match self.style {
            1 => LineStyle::Dash,
            2 => LineStyle::Dot,
            3 => LineStyle::DashDot,
            4 => LineStyle::DashDotDot,
            _ => LineStyle::Solid,
        };
        let width = if self.wide { 304_800 } else { 152_400 };
        let place = |x: f64, y: f64| text::place(pt(x.round() as i32, y.round() as i32));
        let shape = match self.shape {
            Drawn::Line(a, b) => Shape::Lines(vec![text::place(a), text::place(b)]),
            Drawn::Rect(a, b) => Shape::Rect { a: text::place(a), b: text::place(b), radius: 0 },
            Drawn::Circle(a, b) if (b.x - a.x).abs() == (b.y - a.y).abs() => {
                let (a, b) = (text::place(a), text::place(b));
                Shape::Circle { center: pt((a.x + b.x) / 200 * 100, (a.y + b.y) / 200 * 100), radius: (b.x - a.x).abs() / 200 * 100 }
            }
            Drawn::Circle(a, b) => Oval::new(a, b).lines(0.0, std::f64::consts::TAU),
            Drawn::Arc(a, b, from, to) => {
                let oval = Oval::new(a, b);
                let (start, mut end) = (oval.angle(from), oval.angle(to));
                if end <= start + 1e-9 {
                    end += std::f64::consts::TAU;
                }
                match oval.is_round() {
                    true if end - start < 6.28 => {
                        let [start, mid, end] = [start, (start + end) / 2.0, end].map(|t| oval.at(t));
                        Shape::Arc { start: fine(start), mid: fine(mid), end: fine(end) }
                    }
                    _ => oval.lines(start, end),
                }
            }
        };
        let _ = place;
        Figure { shape, pen: Pen { width, style, color: None }, paint: Paint::None }
    }
}

/// A place between LTspice's own steps.
fn fine((x, y): (f64, f64)) -> Pt {
    let of = |v: f64| (v * 793.75).round() as i32 * 100;
    pt(of(x), of(y))
}

struct Oval {
    center: (f64, f64),
    half: (f64, f64),
}

impl Oval {
    fn new(a: Pt, b: Pt) -> Oval {
        let [ax, ay, bx, by] = [a.x, a.y, b.x, b.y].map(f64::from);
        Oval { center: ((ax + bx) / 2.0, (ay + by) / 2.0), half: ((bx - ax).abs() / 2.0, (by - ay).abs() / 2.0) }
    }

    fn is_round(&self) -> bool {
        (self.half.0 - self.half.1).abs() < 0.6
    }

    /// Against the clock, as one sees it.
    fn angle(&self, p: Pt) -> f64 {
        let (x, y) = (f64::from(p.x) - self.center.0, f64::from(p.y) - self.center.1);
        (-y * self.half.0.max(0.1)).atan2(x * self.half.1.max(0.1))
    }

    fn at(&self, angle: f64) -> (f64, f64) {
        (self.center.0 + self.half.0 * angle.cos(), self.center.1 - self.half.1 * angle.sin())
    }

    fn lines(&self, from: f64, to: f64) -> Shape {
        let steps = ((to - from) / 0.2).ceil().max(2.0) as i32;
        let mut all: Vec<Pt> = (0..=steps).map(|i| fine(self.at(from + (to - from) * f64::from(i) / f64::from(steps)))).collect();
        all.dedup();
        Shape::Lines(all)
    }
}

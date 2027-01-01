//! Lines and texts of a page or a symbol as ours.

use super::file::{Look, Note, Object, Thing};
use ecad_geom::{HAlign, LineStyle, Nm, Pt, VAlign, pt};
use ecad_import::letters;
use ecad_import::schematic::{Figure, Paint, Pen, Shape, Text, TextStyle, Turn};

pub const MIL: Nm = 25_400;

/// A length in mil.
pub fn long(v: i32) -> Nm {
    v.clamp(-80_000, 80_000) * MIL
}

pub fn unit(p: Pt) -> Pt {
    pt(long(p.x), long(p.y))
}

/// How high letters are, for a size in points.
pub fn size(points: i32) -> Nm {
    // A capital letter takes seven tenths of the size of its font. Half a grid is the least KiCad moves by.
    ((f64::from(points.clamp(1, 400)) * 300_000.0 / 12_700.0).round() as Nm * 12_700).max(254_000)
}

/// Bars are between `\_` and `\_`.
pub fn bars(text: &str) -> String {
    let mut out = String::new();
    let mut is_open = false;
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out += &rest[..at];
        rest = &rest[at + 1..];
        match rest.chars().next() {
            Some('_') => {
                out += if is_open { "}" } else { "~{" };
                is_open = !is_open;
                rest = &rest[1..];
            }
            Some('\\') => {
                out.push('\\');
                rest = &rest[1..];
            }
            _ => out.push('\\'),
        }
    }
    out += rest;
    if is_open {
        out.push('}');
    }
    out.replace("~{}", "")
}

pub fn words(text: &str) -> String {
    bars(&letters::plain(text))
}

pub fn style(n: &Note, turn: Turn) -> (bool, TextStyle) {
    let high = size(n.size);
    // Which way the words run, and which way is up from them.
    let own = Turn::new(n.angle, None).then(turn);
    let (along, up) = (own.apply(pt(1, 0)), own.apply(pt(0, -1)));
    let vertical = along.x == 0;
    // Ours always read to the right or upwards.
    let is_back = if vertical { along.y > 0 } else { along.x < 0 };
    let is_over = if vertical { up.x > 0 } else { up.y > 0 };
    let h = if is_back { 2 - n.align / 3 } else { n.align / 3 };
    let v = if is_over { 2 - n.align % 3 } else { n.align % 3 };
    let style = TextStyle {
        size: pt(high * 9 / 10, high),
        h_align: [HAlign::Left, HAlign::Center, HAlign::Right][h as usize],
        v_align: [VAlign::Bottom, VAlign::Center, VAlign::Top][v as usize],
        ..TextStyle::default()
    };
    (vertical, style)
}

/// A text of a page, whose corner is at `base`.
pub fn text(n: &Note, place: &dyn Fn(Pt) -> Pt, turn: Turn) -> Text {
    let (vertical, style) = style(n, turn);
    Text { text: words(n.shown()), at: place(n.at), vertical, style }
}

fn pen(l: &Look) -> Pen {
    let style = match l.dash {
        1 => LineStyle::Dot,
        2 => LineStyle::Dash,
        3 => LineStyle::DashDot,
        4 => LineStyle::DashDotDot,
        _ => LineStyle::default(),
    };
    Pen { width: if l.width > 0 { long(l.width) } else { 0 }, style, color: None }
}

fn paint(l: &Look) -> Paint {
    if l.fill == 1 { Paint::Outline } else { Paint::None }
}

/// The lines of something, and how many of them had a hatch.
pub fn figures(o: &Object, place: &dyn Fn(Pt) -> Pt, turn: Turn) -> Vec<Figure> {
    let one = |shape, l: &Look| vec![Figure { shape, pen: pen(l), paint: paint(l) }];
    match &o.thing {
        Thing::Line(a, b, l) if a != b => one(Shape::Lines(vec![place(*a), place(*b)]), l),
        Thing::Box(a, b, l) => one(Shape::Rect { a: place(*a), b: place(*b), radius: 0 }, l),
        Thing::Circle(c, r, l) => one(Shape::Circle { center: place(*c), radius: long(*r) }, l),
        Thing::Arc(c, r, start, sweep, l) => {
            let center = place(*c);
            if sweep.abs() >= 360 {
                return one(Shape::Circle { center, radius: long(*r) }, l);
            }
            let at = |degrees: f64| {
                let (sin, cos) = degrees.to_radians().sin_cos();
                let r = f64::from(long(*r));
                let way = pt((r * cos).round() as Nm, (-r * sin).round() as Nm);
                center + turn.apply(way)
            };
            let (a, s) = (f64::from(*start), f64::from(*sweep));
            let (start, mid, end) = (at(a), at(a + s / 2.0), at(a + s));
            if start == end { Vec::new() } else { one(Shape::Arc { start, mid, end }, l) }
        }
        Thing::Path(all, l) => all.iter().filter(|p| p.len() > 1).flat_map(|p| one(Shape::Lines(p.iter().map(|p| place(*p)).collect()), l)).collect(),
        _ => Vec::new(),
    }
}

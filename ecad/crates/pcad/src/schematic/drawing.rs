//! Lines and texts of schematics.

use crate::shape;
use crate::text::Letters;
use crate::tree::Node;
use ecad_geom::{Geometry, HAlign, LineStyle, Nm, Pt, VAlign, pt};
use ecad_import::schematic::{Figure, Paint, Pen, Shape, Text, TextStyle, Turn, Way};
use std::collections::HashMap;

/// The step of our schematics.
const STEP: Nm = 100;

pub fn step(v: Nm) -> Nm {
    (f64::from(v) / f64::from(STEP)).round() as Nm * STEP
}

pub fn round(p: Pt) -> Pt {
    pt(step(p.x), step(p.y))
}

/// How something is turned. What is flipped is turned first and then mirrored from left to right.
/// `None` for an angle that is not possible here.
pub fn turn(n: &Node) -> Option<Turn> {
    let quarters = shape::degrees(n, "rotation") / 90.0;
    let own = Turn::new((quarters.round() as i32).rem_euclid(4) * 90, None);
    let over = Turn::new(0, Some(ecad_import::schematic::Mirror::LeftRight));
    ((quarters - quarters.round()).abs() < 0.01).then(|| if n.is("isflipped") { own.then(over) } else { own })
}

/// The same for things that are turned by the nearest quarter if there is no other way.
pub fn near_turn(n: &Node) -> Turn {
    turn(n).unwrap_or_else(|| {
        let quarters = (shape::degrees(n, "rotation") / 90.0).round() as i32;
        Turn::new(quarters.rem_euclid(4) * 90, None)
    })
}

pub fn pen(n: &Node) -> Pen {
    let style = match n.word("style").to_ascii_lowercase().as_str() {
        "dashedline" => LineStyle::Dash,
        "dottedline" => LineStyle::Dot,
        _ => LineStyle::Solid,
    };
    Pen { width: step(shape::width(n)), style, color: None }
}

/// What a line, an arc or an area looks like. `None` if it is something else.
pub fn figure(n: &Node) -> Option<Figure> {
    let of = |shape| Some(Figure { shape, pen: pen(n), paint: Paint::None });
    match n.name.as_str() {
        "line" => {
            let mut all: Vec<Pt> = n.all("pt").map(|p| round(p.point())).collect();
            all.dedup();
            if all.len() > 1 { of(Shape::Lines(all)) } else { None }
        }
        "arc" | "triplepointarc" => match shape::stroke(n)? {
            Geometry::Circle { center, radius } => of(Shape::Circle { center: round(center), radius: step(radius) }),
            Geometry::Arc(a) => of(Shape::Arc { start: round(a.start), mid: round(a.mid), end: round(a.end) }),
            Geometry::Line(a, b) => of(Shape::Lines(vec![round(a), round(b)])),
            _ => None,
        },
        "poly" | "pcbpoly" => {
            let mut all: Vec<Pt> = shape::ring(n)?.into_iter().map(round).collect();
            all.extend(all.first().copied());
            Some(Figure { shape: Shape::Lines(all), pen: Pen { width: -1, ..Pen::default() }, paint: Paint::Outline })
        }
        _ => None,
    }
}

/// Signs of the norm for what a part does, which P-CAD draws by their names.
pub fn sign(n: &Node) -> (Vec<Figure>, Option<Text>) {
    let high = n.length("height").unwrap_or(2_540_000).max(100_000);
    let (at, turn) = (round(n.place()), near_turn(n));
    let lines = |all: &[(i32, i32)]| {
        let corners = all.iter().map(|(x, y)| round(at + turn.apply(pt(high / 20 * x, -high / 20 * y)))).collect();
        Figure { shape: Shape::Lines(corners), pen: Pen { width: 254_000.min(high / 6), ..Pen::default() }, paint: Paint::None }
    };
    let word = |w: &str| {
        let style = TextStyle { size: round(pt(high, high)), h_align: HAlign::Center, v_align: VAlign::Center, ..TextStyle::default() };
        Some(Text { text: w.to_owned(), at, vertical: false, style })
    };
    match n.text(0).to_ascii_lowercase().as_str() {
        "amplifier" => (vec![lines(&[(-8, -10), (8, 0), (-8, 10), (-8, -10)])], None),
        "hysteresis" => (vec![lines(&[(-10, -8), (4, -8), (4, 8)]), lines(&[(10, 8), (-4, 8), (-4, -8)])], None),
        "astable" => (vec![lines(&[(-14, -6), (-10, -6), (-10, 6), (-4, 6), (-4, -6), (2, -6), (2, 6), (8, 6), (8, -6), (12, -6)])], None),
        "adder" => (Vec::new(), word("Σ")),
        "multiplier" => (Vec::new(), word("Π")),
        "complex" => (Vec::new(), word("Φ")),
        "generator" => (Vec::new(), word("G")),
        other => (Vec::new(), word(other)),
    }
}

pub fn style(letters: &Letters) -> TextStyle {
    TextStyle { size: round(letters.size), bold: letters.bold, italic: letters.italic, ..TextStyle::default() }
}

/// A text with the place that `n` gives it, in a drawing that is turned like this.
pub fn text(words: &str, n: &Node, letters: &Letters, at: Pt, outer: Turn) -> Text {
    let turn = near_turn(n).then(outer);
    let (h, v) = shape::alignment(n);
    let (vertical, h_align, v_align) = upright(turn, h, v);
    Text { text: words.to_owned(), at: round(at), vertical, style: TextStyle { h_align, v_align, ..style(letters) } }
}

/// A text is only ever level or upright and never mirrored. One that would be upside down stands on
/// the other side of its place.
fn upright(turn: Turn, h: HAlign, v: VAlign) -> (bool, HAlign, VAlign) {
    let along = Way::of(turn.apply(pt(1, 0)));
    let up = Way::of(turn.apply(pt(0, -1)));
    let (vertical, ahead) = (along.is_vertical(), matches!(along, Way::Right | Way::Up));
    let above = up == if vertical { Way::Left } else { Way::Up };
    let h = if ahead { h } else { [HAlign::Right, HAlign::Center, HAlign::Left][h as usize] };
    let v = if above { v } else { [VAlign::Bottom, VAlign::Center, VAlign::Top][v as usize] };
    (vertical, h, v)
}

/// The way that a text goes from its place.
pub fn way(t: &Text) -> Way {
    match (t.vertical, t.style.h_align) {
        (false, HAlign::Right) => Way::Left,
        (false, _) => Way::Right,
        (true, HAlign::Right) => Way::Down,
        (true, _) => Way::Up,
    }
}

/// The letters of the style that something names.
pub fn letters(all: &HashMap<String, Letters>, n: Option<&Node>, usual: &str) -> Letters {
    let own = n.and_then(|n| all.get(n.word("textstyleref")));
    own.or_else(|| all.get(usual)).or_else(|| all.get("(Default)")).cloned().unwrap_or_default()
}

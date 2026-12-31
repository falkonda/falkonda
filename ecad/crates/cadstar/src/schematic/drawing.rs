//! Lines and texts of schematics.

use crate::attributes::bars;
use crate::path::{self, ERROR, Frame, Kind, Path, Shape, nm};
use crate::text::{self, Letters};
use crate::tree::Node;
use ecad_geom::{Angle, Geometry, HAlign, LineStyle, Nm, Pt, VAlign, pt};
use ecad_import::schematic::{self, Figure, Paint, Pen, Text, TextStyle};
use std::collections::HashMap;

/// The step of our schematics.
const STEP: Nm = 100;

pub fn step(v: Nm) -> Nm {
    (v as f64 / f64::from(STEP)).round() as Nm * STEP
}

pub fn round(p: Pt) -> Pt {
    pt(step(p.x), step(p.y))
}

/// All kinds of lines by their ids.
pub fn pens(codes: &Node) -> HashMap<&str, Pen> {
    let one = |c: &Node| {
        let style = match c.get("STYLE").map_or("", |s| s.text(0)) {
            "DASH" => LineStyle::Dash,
            "DOT" => LineStyle::Dot,
            "DASHDOT" => LineStyle::DashDot,
            "DASHDOTDOT" => LineStyle::DashDotDot,
            _ => LineStyle::Solid,
        };
        Pen { width: step(nm(c.int(2)).max(0)), style, color: None }
    };
    codes.all("LINECODE").map(|c| (c.text(0), one(c))).collect()
}

/// What is drawn with a shape.
pub fn figures(shape: &Shape, pen: Pen) -> Vec<Figure> {
    let paint = if shape.kind == Kind::Solid { Paint::Outline } else { Paint::None };
    let of = |shape| Figure { shape, pen, paint };
    if paint != Paint::None && !shape.holes.is_empty() {
        let mut area = shape.area();
        area.fracture();
        let ring = |p: &ecad_poly::Polygon| {
            let mut all: Vec<Pt> = p.outline.iter().map(|p| round(*p)).collect();
            all.extend(all.first().copied());
            of(schematic::Shape::Lines(all))
        };
        return area.polygons.iter().map(ring).collect();
    }
    shape.paths().flat_map(|p| lines(p, paint != Paint::None)).map(of).collect()
}

/// A way in as few pieces as possible.
fn lines(p: &Path, is_filled: bool) -> Vec<schematic::Shape> {
    if let Some(Geometry::Circle { center, radius }) = p.circle() {
        return vec![schematic::Shape::Circle { center: round(center), radius: step(radius) }];
    }
    let is_straight = p.parts.iter().all(|p| p.0.is_none());
    let mut corners = vec![round(p.start)];
    if is_straight {
        corners.extend(p.parts.iter().map(|p| round(p.1)));
        if let [a, b, c, d, e] = corners[..]
            && a == e
            && ((a.x == b.x && c.x == d.x && b.y == c.y && d.y == a.y)
                || (a.y == b.y && c.y == d.y && b.x == c.x && d.x == a.x))
        {
            return vec![schematic::Shape::Rect { a, b: c, radius: 0 }];
        }
        return if corners.len() > 1 { vec![schematic::Shape::Lines(corners)] } else { Vec::new() };
    }
    if is_filled {
        let mut all: Vec<Pt> = p.chain().flat(ERROR).into_iter().map(round).collect();
        all.extend(all.first().copied());
        return vec![schematic::Shape::Lines(all)];
    }
    let mut out = Vec::new();
    for (mid, end) in &p.parts {
        let end = round(*end);
        let Some(mid) = mid.map(round) else {
            corners.push(end);
            continue;
        };
        let start = corners.last().copied().unwrap_or(end);
        if corners.len() > 1 {
            out.push(schematic::Shape::Lines(std::mem::take(&mut corners)));
        }
        out.push(if start == end {
            let center = pt((start.x + mid.x) / 2, (start.y + mid.y) / 2);
            schematic::Shape::Circle { center: round(center), radius: step(ecad_poly::length(start - center) as Nm) }
        } else {
            schematic::Shape::Arc { start, mid, end }
        });
        corners = vec![end];
    }
    if corners.len() > 1 {
        out.push(schematic::Shape::Lines(corners));
    }
    out
}

/// A text is only ever level or upright. One that is upside down stands on the other side of its
/// place.
pub fn upright(angle: Angle, h: HAlign, v: VAlign) -> (bool, HAlign, VAlign) {
    let quarter = (angle.normalized().0 / 90.0).round() as i32 % 4;
    let other = [HAlign::Right, HAlign::Center, HAlign::Left][h as usize];
    let below = [VAlign::Bottom, VAlign::Center, VAlign::Top][v as usize];
    let is_vertical = quarter % 2 != 0;
    if quarter < 2 { (is_vertical, h, v) } else { (is_vertical, other, below) }
}

pub fn style(letters: &Letters, h_align: HAlign, v_align: VAlign) -> TextStyle {
    TextStyle {
        size: round(letters.size),
        bold: letters.bold,
        italic: letters.italic,
        color: None,
        h_align,
        v_align,
    }
}

/// A text with the place that `n` gives it.
pub fn text(words: &str, n: &Node, letters: &Letters, frame: Frame, version: i64) -> Text {
    let (h, v) = path::alignment(n);
    let (vertical, h, v) = upright(path::angle(n, version), h, v);
    let text = text::plain(&ecad_import::letters::plain(&bars(words)));
    Text { text, at: round(frame.of(n)), vertical, style: style(letters, h, v) }
}

/// Whether a text is turned in a way that is not possible here.
pub fn is_aslant(n: &Node, version: i64) -> bool {
    path::angle(n, version).0 % 90.0 != 0.0
}

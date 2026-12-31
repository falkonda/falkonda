//! Texts. The file has their lines too, so ours are made to fill the same box.

use crate::read::Thing;
use crate::{far, place};
use ecad_geom::{Angle, Geometry, HAlign, Nm, Pt, Rect, VAlign, Vec2, pt};
use ecad_import::board::*;
use ecad_import::letters::plain;
use ecad_import::outline;
use ecad_poly::PolySet;
use ecad_text::{Align, Style};

/// How high capitals are, for the height of a text.
const CAPITAL: f64 = 0.9;

pub fn text(t: &Thing, layer: Layer) -> Text {
    let words = plain(&t.text);
    let high = (f64::from(far(t.outer)) * CAPITAL).round().max(1_000.0) as Nm;
    let pen = t.lines.iter().map(|l| far(f64::from(l.width))).max().filter(|w| *w > 0).unwrap_or(high / 8);
    // Its mirror is upside down with the second one, which is the first one and half a turn.
    let turn = -f64::from(t.turn % 360) + if t.second { 180.0 } else { 0.0 };
    let mut out = Text {
        angle: Angle(turn.rem_euclid(360.0)),
        size: pt(high, high),
        thickness: Some(pen.clamp(1_000, (high / 4).max(1_000))),
        mirror: t.first != t.second,
        h_align: HAlign::Left,
        v_align: VAlign::Bottom,
        visible: t.is_shown,
        ..Text::new(words, place((t.x, t.y)), layer)
    };
    let theirs = Rect::of(t.lines.iter().flat_map(|l| &l.points).map(|p| level(place(*p), &out)));
    if theirs.is_empty() || out.text.trim().is_empty() {
        return out;
    }
    let ours = room(&out);
    let ((w, _), (own, _)) = (theirs.size(), ours.size());
    if own > 0 && w > 0 {
        let wide = f64::from(out.size.x) * w as f64 / own as f64;
        out.size.x = wide.clamp(f64::from(high) * 0.4, f64::from(high) * 2.0).round() as Nm;
    }
    // Letters stand a little differently in their lines, so the box is what is moved.
    let by = theirs.min - room(&out).min;
    let below = pt(by.x, theirs.max.y - room(&out).max.y);
    out.position += below.rotated(out.angle);
    out
}

/// A place as if the text were not turned.
fn level(p: Pt, t: &Text) -> Pt {
    (p - t.position).rotated(-t.angle)
}

fn style(t: &Text, angle: Angle) -> Style {
    Style {
        size: t.size,
        pen: t.thickness.unwrap_or(0),
        angle,
        mirror: t.mirror,
        italic: false,
        h_align: Align::Start,
        v_align: Align::End,
        line_spacing: 1.0,
    }
}

/// The box around the lines of a text, before it is turned.
fn room(t: &Text) -> Rect {
    let mut points = Vec::new();
    ecad_text::layout(&t.text, Pt::default(), &style(t, Angle::ZERO), |line| points.extend(line.iter().copied().map(Vec2::round)));
    Rect::of(points)
}

/// The copper of a text.
pub fn copper(t: &Text) -> PolySet {
    let mut out = PolySet::new();
    if !t.visible {
        return out;
    }
    let pen = t.thickness.unwrap_or(0);
    ecad_text::layout(&t.text, t.position, &style(t, t.angle), |line| {
        let points: Vec<Pt> = line.iter().copied().map(Vec2::round).collect();
        match points[..] {
            [center] => out.append(outline::filled(&Geometry::Circle { center, radius: pen / 2 })),
            _ => points.windows(2).for_each(|w| out.append(outline::stroke(&Geometry::Line(w[0], w[1]), pen))),
        }
    });
    out.simplify();
    out
}

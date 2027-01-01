//! Texts. The file has their lines too, so ours are made to fill the same box.

use crate::read::Thing;
use crate::{far, place};
use ecad_geom::{Angle, HAlign, Nm, Rect, VAlign, pt};
use ecad_import::board::*;
use ecad_import::letters::plain;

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
    let level = |p| (place(p) - out.position).rotated(-out.angle);
    let theirs = Rect::of(t.lines.iter().flat_map(|l| &l.points).map(|p| level(*p)));
    out.fit(theirs);
    out
}

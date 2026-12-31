//! The names beside parts and signs. Where they stand goes by the size of the part.

use super::drawing::{Drawing, centered, step};
use crate::binary::schematic::Part;
use crate::design::nm;
use crate::pattern::Letters;
use ecad_geom::{Nm, Pt, Rect, pt};
use ecad_import::schematic::Field;

/// Of the names beside parts, in points.
const SIZE: f64 = 6.0;

const TOP: i64 = 2;
const BOTTOM: i64 = 3;
const LEFT: i64 = 4;
const RIGHT: i64 = 5;

/// Which text is shown, counted from what is set for all parts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shown {
    /// The designator beside the upper edge, and nothing beside the lower one.
    First,
    Name,
    Value,
    Unknown,
}

pub struct Mark {
    pub shown: Shown,
    align: i64,
    /// It was moved or aligned by hand, and does not turn with the part.
    own: bool,
    shift: Pt,
}

/// The two marks of a part. `all` are the settings for all parts.
pub fn marks(all: &crate::binary::bytes::Row, p: &Part) -> [Mark; 2] {
    let r = &p.row;
    [(18, 0, TOP, 29), (26, 3, BOTTOM, 31)].map(|(at, common, usual, shift)| {
        let kind = if r.int(at) == 0 { all.int(common) } else { r.int(at) - 1 };
        let shown = match kind {
            0 => Shown::First,
            3 => Shown::Value,
            4 => Shown::Name,
            _ => Shown::Unknown,
        };
        let align = r.int(at + 1);
        let known = (1..=RIGHT).contains(&align);
        let shift = pt(nm(r.int(shift)), -nm(r.int(shift + 1)));
        Mark { shown, align: if known { align } else { usual }, own: known, shift }
    })
}

impl Mark {
    /// Shows a field. `drawing` is the part as it is turned and `size` that of its body.
    pub fn show(&self, field: &mut Field, at: Pt, drawing: &Drawing, size: (i64, i64)) {
        let l = Letters::new(SIZE);
        let letters = l.fitted(&field.value, None);
        let line = f64::from(l.line);
        let (w, h) = (f64::from(nm(size.0)), f64::from(nm(size.1)));
        // A part whose pins go up and down has its names on the left and on the right.
        let all = drawing.pins.iter().flat_map(|p| [p.at, p.end()]);
        let all = Rect::of(all.chain(drawing.lines.iter().flat_map(|l| l.points.iter().copied())));
        let (across, along) = all.size();
        let tall = !self.own && along > across;
        let (x, y, vertical) = match self.align {
            BOTTOM if tall => ((w + line) / 2.0, 0.0, true),
            BOTTOM => (0.0, (h + line) / 2.0, false),
            LEFT => (-(w + line) / 2.0, 0.0, true),
            RIGHT => ((w + line) / 2.0, 0.0, true),
            TOP if tall => (-(w + line) / 2.0, 0.0, true),
            TOP => (0.0, -(h + line) / 2.0, false),
            _ => (0.0, 0.0, false),
        };
        let rise = if vertical { pt(-l.rise, 0) } else { pt(0, -l.rise) };
        let own = at + pt(x.round() as Nm, y.round() as Nm) + self.shift + rise;
        field.at = pt(step(own.x), step(own.y));
        field.vertical = vertical;
        field.style = centered(letters);
        field.hidden = field.value.trim().is_empty();
    }
}

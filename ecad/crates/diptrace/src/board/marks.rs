//! The names that are printed beside parts. Where they stand goes by the size of the part.

use super::Converter;
use crate::binary::board::Part;
use crate::design::{Lettering, nm};
use ecad_geom::{Angle, Nm, Pt, pt};
use ecad_import::Level;
use ecad_import::board::{Footprint, Layer};

/// One of the two names that a part can have beside it.
#[derive(Clone, Copy)]
struct Mark {
    field: &'static str,
    align: i64,
    /// Turns with the part. Otherwise it is always horizontal.
    turns: bool,
    /// To the right and up.
    shift: (Nm, Nm),
}

const CENTER: i64 = 1;
const BOTTOM: i64 = 3;
const LEFT: i64 = 4;
const RIGHT: i64 = 5;

/// Of a part: as for all parts, or not at all. The others are those for all parts, two higher.
const COMMON: i64 = 0;
const NONE: i64 = 1;

impl Converter<'_> {
    fn mark(&mut self, p: &Part, n: usize) -> Option<Mark> {
        let all = &self.file.settings;
        let (own_kind, own_align) = (p.row.int(10 + 2 * n), p.row.int(11 + 2 * n));
        let kind = match own_kind {
            COMMON => all.int(2 * n),
            NONE => return None,
            k => k - 2,
        };
        let align = if own_align == 0 { all.int(1 + 2 * n) } else { own_align };
        let field = match kind {
            0 => "Reference",
            1 => "Name",
            2 => "Value",
            3..=5 => {
                let text = "Texts beside parts of a kind that is not known. The designators stand there instead";
                self.report.item(Level::Changed, text, p.place.text(24));
                "Reference"
            }
            _ => return None,
        };
        let shift = (nm(p.row.int(14 + 2 * n)), nm(p.row.int(15 + 2 * n)));
        (align != 0).then_some(Mark { field, align, turns: own_align == 0, shift })
    }

    /// Shows the names of a part that already lies in its place. `angle` is how it is turned on
    /// the board and `size` how large it is without that.
    pub fn marks(&mut self, f: &mut Footprint, p: &Part, size: (i64, i64), angle: Angle) {
        let layer = if f.back { Layer::B_SILK } else { Layer::F_SILK };
        let marks = [self.mark(p, 0), self.mark(p, 1)];
        for m in marks.into_iter().flatten() {
            // A part without a name of its own has it as its value.
            let is_there = |name: &str| f.fields.iter().any(|f| f.name == name && !f.text.text.is_empty());
            let name = if m.field == "Name" && !is_there("Name") { "Value" } else { m.field };
            if m.field == "Value" && p.place.text(25).trim().is_empty() {
                continue;
            }
            let Some(field) = f.fields.iter_mut().find(|f| f.name == name) else { continue };
            if field.text.text.is_empty() || field.text.visible {
                continue;
            }
            let s = &self.file.settings;
            let mut letters = Lettering { text: field.text.text.clone(), size: s.int(5) as f64, is_vector: true, ..Lettering::default() };
            letters.scale = 1.0;
            let (w, h) = (f64::from(nm(size.0)), f64::from(nm(size.1)));
            // Texts are never upside down.
            let turned = Angle((angle.0 + 89.99).rem_euclid(180.0) - 89.99);
            let (frame, w, h) = if m.turns {
                (turned, w, h)
            } else {
                let (sin, cos) = angle.0.to_radians().sin_cos();
                let (sin, cos) = (sin.abs(), cos.abs());
                (Angle::ZERO, w * cos + h * sin, w * sin + h * cos)
            };
            let size = letters.text(Pt::default(), None, layer).size;
            let wide = f64::from(ecad_text::advance(&letters.text, size));
            let line = f64::from(letters.line());
            let (x, y) = match m.align {
                CENTER => (0.0, 0.0),
                BOTTOM => (0.0, (h + line) / 2.0),
                LEFT => (-(w + wide) / 2.0, 0.0),
                RIGHT => ((w + wide) / 2.0, 0.0),
                _ => (0.0, -(h + line) / 2.0),
            };
            let shift = pt(m.shift.0, -m.shift.1).rotated(if m.turns { angle } else { Angle::ZERO });
            let at = pt(x.round() as Nm, y.round() as Nm).rotated(frame) + shift;
            letters.angle = frame;
            let mut text = letters.text(at, None, layer);
            text.position = text.position.rotated(-f.angle);
            text.angle = (text.angle - f.angle).normalized();
            field.text = text;
        }
    }
}

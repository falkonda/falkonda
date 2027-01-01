//! Texts whose lines a file has too: ours are made to fill the same box.

use crate::board::Text;
use crate::outline;
use ecad_geom::{Angle, Geometry, HAlign, Nm, Pt, Rect, VAlign, Vec2, pt};
use ecad_poly::PolySet;
use ecad_text::{Align, Style};

impl Text {
    fn style(&self, angle: Angle) -> Style {
        Style {
            size: self.size,
            pen: self.thickness.unwrap_or(0),
            angle,
            mirror: self.mirror,
            italic: self.italic,
            h_align: match self.h_align {
                HAlign::Left => Align::Start,
                HAlign::Center => Align::Center,
                HAlign::Right => Align::End,
            },
            v_align: match self.v_align {
                VAlign::Top => Align::Start,
                VAlign::Center => Align::Center,
                VAlign::Bottom => Align::End,
            },
            line_spacing: 1.0,
        }
    }

    /// The box around its lines, measured from its position and before it is turned.
    fn room(&self) -> Rect {
        let mut points = Vec::new();
        ecad_text::layout(&self.text, Pt::default(), &self.style(Angle::ZERO), |line| points.extend(line.iter().copied().map(Vec2::round)));
        Rect::of(points)
    }

    /// Makes the letters as wide as the box, and moves the text there. The box is measured from the
    /// position of the text, before it is turned.
    pub fn fit(&mut self, theirs: Rect) {
        if theirs.is_empty() || self.text.trim().is_empty() {
            return;
        }
        let ((w, _), (own, _)) = (theirs.size(), self.room().size());
        if own > 0 && w > 0 {
            let (wide, high) = (f64::from(self.size.x) * w as f64 / own as f64, f64::from(self.size.y));
            self.size.x = wide.clamp(high * 0.4, high * 2.0).round() as Nm;
        }
        // Letters stand a little differently in their lines, so the box is what is moved.
        let ours = self.room();
        let by = pt(theirs.min.x - ours.min.x, theirs.max.y - ours.max.y);
        self.position += by.rotated(self.angle);
    }

    /// The area of its lines.
    pub fn lines(&self) -> PolySet {
        let mut out = PolySet::new();
        if !self.visible {
            return out;
        }
        let pen = self.thickness.unwrap_or(0);
        ecad_text::layout(&self.text, self.position, &self.style(self.angle), |line| {
            let points: Vec<Pt> = line.iter().copied().map(Vec2::round).collect();
            match points[..] {
                [center] => out.append(outline::filled(&Geometry::Circle { center, radius: pen / 2 })),
                _ => points.windows(2).for_each(|w| out.append(outline::stroke(&Geometry::Line(w[0], w[1]), pen))),
            }
        });
        out.simplify();
        out
    }
}

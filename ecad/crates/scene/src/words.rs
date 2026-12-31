//! The texts of a board as words, so that they can be found and copied where only their lines are
//! drawn.

use crate::text::{shown, text_angle, text_style};
use crate::{BarcodeDrawing, Word, dimension};
use ecad_board::{Board, Footprint, Layer, Table, Text, TextBox};
use ecad_geom::{Angle, Rect, Vec2};

/// What stands on a layer of the board, line by line, as [`crate::build`] draws it.
pub fn board_words(board: &Board, layer: Layer) -> Vec<Word> {
    let mut out = Words { board, layer, all: Vec::new() };
    if !board.layers.iter().any(|l| l.layer == layer) {
        return out.all;
    }
    board.texts.iter().for_each(|t| out.text(t, None));
    board.text_boxes.iter().for_each(|b| out.text_box(b, None));
    board.tables.iter().for_each(|t| out.table(t, None));
    board.dimensions.iter().for_each(|d| out.dimension(d, None));
    board.barcodes.iter().for_each(|b| out.barcode(b, None));
    for fp in &board.footprints {
        let of = Some(fp);
        fp.texts.iter().filter(|t| t.visible).for_each(|t| out.text(t, of));
        fp.text_boxes.iter().for_each(|b| out.text_box(b, of));
        fp.tables.iter().for_each(|t| out.table(t, of));
        fp.barcodes.iter().for_each(|b| out.barcode(b, of));
        fp.dimensions.iter().for_each(|d| out.dimension(d, of));
    }
    out.all
}

struct Words<'a> {
    board: &'a Board,
    layer: Layer,
    all: Vec<Word>,
}

impl Words<'_> {
    fn shown(&self, text: &str, fp: Option<&Footprint>) -> String {
        shown(text, self.board, fp, &self.layer.name())
    }

    fn text(&mut self, t: &Text, fp: Option<&Footprint>) {
        if t.layer == self.layer {
            self.all.extend(of_text(t, &self.shown(&t.text, fp)));
        }
    }

    fn text_box(&mut self, b: &TextBox, fp: Option<&Footprint>) {
        if b.text.layer == self.layer {
            self.all.extend(of_text(&b.text, &crate::text::wrapped(b, &self.shown(&b.text.text, fp))));
        }
    }

    fn table(&mut self, t: &Table, fp: Option<&Footprint>) {
        t.cells.iter().for_each(|c| self.text_box(&c.content, fp));
    }

    fn dimension(&mut self, d: &ecad_board::Dimension, fp: Option<&Footprint>) {
        if d.text.layer == self.layer {
            let text = dimension::Drawing::new(d, |t| self.shown(t, fp)).text;
            self.all.extend(of_text(&text, &text.text));
        }
    }

    fn barcode(&mut self, b: &ecad_board::Barcode, fp: Option<&Footprint>) {
        if b.layer == self.layer {
            let drawing = BarcodeDrawing::new(b, &self.shown(&b.text.text, fp));
            self.all.extend(drawing.into_iter().flat_map(|d| d.words));
        }
    }
}

/// The lines of `text`, which is what `t` says once names are filled in.
pub(crate) fn of_text(t: &Text, text: &str) -> Vec<Word> {
    let style = ecad_text::Style { angle: Angle(0.0), ..text_style(t) };
    let mut lines = ecad_text::lines(text, t.position, &style);
    let angle = text_angle(t);
    if !t.drawn.is_empty() {
        // Other fonts have other widths. Only the box around all letters is known.
        let level = |p: ecad_geom::Pt| (p - t.position).rotated(-angle) + t.position;
        let all = t.drawn.iter().flatten().flat_map(|c| c.flat(crate::TOLERANCE)).map(level);
        fit(&mut lines, Rect::of(all), f64::from(t.size.y));
    }
    let about = t.position.vec();
    let word = |l: ecad_text::Run| Word {
        text: l.text,
        at: (l.start - about).rotated(angle) + about,
        angle,
        width: l.width,
        height: t.size.y,
    };
    lines.into_iter().filter(|l| !l.text.trim().is_empty()).map(word).collect()
}

/// Stretches lines so that together they are as wide as `to`, and begin at its top.
fn fit(lines: &mut [ecad_text::Run], to: Rect, height: f64) {
    let end = |l: &ecad_text::Run| l.start.x + f64::from(l.width);
    let left = lines.iter().map(|l| l.start.x).fold(f64::INFINITY, f64::min);
    let right = lines.iter().map(end).fold(f64::NEG_INFINITY, f64::max);
    let Some(top) = lines.first().map(|l| l.start.y).filter(|_| right > left && !to.is_empty()) else {
        return;
    };
    let by = to.size().0 as f64 / (right - left);
    for l in lines {
        let y = f64::from(to.min.y) + height + l.start.y - top;
        l.start = Vec2::new(f64::from(to.min.x) + (l.start.x - left) * by, y);
        l.width = ecad_geom::round(f64::from(l.width) * by);
    }
}

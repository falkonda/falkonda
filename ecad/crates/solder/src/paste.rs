//! How much solder paste each pad of a small part gets.

use crate::small::{Small, mm, paste_of};
use ecad_board::{Board, Footprint, Layer, Margins, Pad, PadShape};

impl Small {
    /// The openings for paste over its two pads, in square millimetres.
    pub fn pastes(&self, board: &Board) -> [f64; 2] {
        let f = &board.footprints[self.part as usize];
        self.ends(board).map(|p| over(board, f, p))
    }

    /// The opening of one pad as it would be with these margins.
    pub fn paste_with(&self, board: &Board, pad: usize, margins: Margins) -> f64 {
        opening(self.ends(board)[pad], board.footprints[self.part as usize].side, margins)
    }
}

/// The opening of the pad itself.
fn own(board: &Board, f: &Footprint, p: &Pad) -> f64 {
    opening(p, f.side, p.margins.or(f.margins).or(board.margins))
}

fn opening(p: &Pad, side: Layer, margins: Margins) -> f64 {
    let copper = p.stack.on(side);
    let grow = ecad_scene::paste_growth(p, &margins, copper);
    let [w, h] = [copper.size.x + 2 * grow.x, copper.size.y + 2 * grow.y].map(|v| mm(v).max(0.0));
    w * h - corners(&copper.shape, w.min(h))
}

/// What rounded corners take away.
fn corners(shape: &PadShape, least: f64) -> f64 {
    let radius = match shape {
        PadShape::Circle | PadShape::Oval => 0.5 * least,
        PadShape::RoundRect { radius_ratio } | PadShape::ChamferedRect { radius_ratio, .. } => radius_ratio * least,
        PadShape::Rect | PadShape::Trapezoid { .. } | PadShape::Custom { .. } => 0.0,
    };
    (4.0 - std::f64::consts::PI) * radius * radius
}

/// All the paste over a pad: its own opening, or those that the footprint has as pads without
/// copper.
pub(crate) fn over(board: &Board, f: &Footprint, p: &Pad) -> f64 {
    let layer = paste_of(f.side);
    if p.layers.contains(layer) {
        return own(board, f, p);
    }
    let reach = p.stack.on(f.side).size;
    let near = |o: &&Pad| o.position.distance(p.position) < f64::from(reach.x.max(reach.y)) / 2.0;
    f.pads.iter().filter(|o| o.layers.contains(layer)).filter(near).map(|o| own(board, f, o)).sum()
}

/// Whether the openings of both pads are simple enough to compare them.
pub(crate) fn is_plain(small: &Small, board: &Board) -> bool {
    small.ends(board).iter().all(|p| {
        let f = &board.footprints[small.part as usize];
        !matches!(p.stack.on(f.side).shape, PadShape::Custom { .. })
    })
}

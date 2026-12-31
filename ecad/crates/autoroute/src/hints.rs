//! What somebody knows about the nets of a board before it is routed, such as a program that has learned from many boards.
//!
//! Hints only count while all nets look for room. After that each way is made as good as it gets with the usual costs, and
//! the rules hold in any case. So bad hints cost time and copper, but never make a wrong board. Without hints nothing changes.

use crate::grid::Grid;
use ecad_geom::Vec2;

/// All by the number of a net on the board. What is empty, or too short, says nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hints {
    /// Whose turn it is first in each round: the highest one.
    pub turn: Vec<f32>,
    /// The same where nets that have no way make room, one after the other.
    pub rescue: Vec<f32>,
    /// How much dearer than for others it is to cross another net: the highest one gives way first.
    pub yields: Vec<f32>,
    /// What a via costs, as a multiple of the usual price.
    pub via: Vec<f32>,
    /// For each layer, how much dearer it is than the best one for this net.
    pub layers: Vec<Vec<f32>>,
    pub places: Option<Field>,
}

/// How much dearer places are, as a multiple of the usual price less one, in squares over the whole board.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub corner: Vec2,
    /// The side of a square, in nanometres.
    pub size: f64,
    pub columns: usize,
    pub rows: usize,
    /// Layer by layer, and vias at the end.
    pub dear: Vec<f32>,
}

impl Field {
    /// At a place, evenly between the middles of squares.
    fn at(&self, layer: usize, at: Vec2) -> f32 {
        let place = |v: f64, most: usize| {
            let v = (v / self.size - 0.5).clamp(0.0, (most - 1) as f64);
            let i = (v as usize).min(most.saturating_sub(2));
            (i, (i + 1).min(most - 1), (v - i as f64) as f32)
        };
        let (x, x1, fx) = place(at.x - self.corner.x, self.columns);
        let (y, y1, fy) = place(at.y - self.corner.y, self.rows);
        let of = |x: usize, y: usize| self.dear.get((layer * self.rows + y) * self.columns + x).copied().unwrap_or(0.0);
        (of(x, y) * (1.0 - fx) + of(x1, y) * fx) * (1.0 - fy) + (of(x, y1) * (1.0 - fx) + of(x1, y1) * fx) * fy
    }

    /// Adds it to a history that has blocks of so many points of the grid.
    pub(crate) fn add_to(&self, history: &mut [f32], grid: &Grid, block: usize) {
        let (columns, rows) = (grid.columns.div_ceil(block), grid.rows.div_ceil(block));
        for (i, h) in history.iter_mut().enumerate() {
            let (layer, i) = (i / (columns * rows), i % (columns * rows));
            let at = |i: usize| (i as f64 + 0.5) * block as f64 * grid.step;
            *h += self.at(layer, Vec2::new(grid.corner.x + at(i % columns), grid.corner.y + at(i / columns))).max(0.0);
        }
    }
}

impl Hints {
    fn of(list: &[f32], net: u32) -> f32 {
        list.get(net as usize).copied().unwrap_or(1.0)
    }

    pub(crate) fn via_of(&self, net: u32) -> f32 {
        Hints::of(&self.via, net)
    }

    /// The least that a via costs any net. The look from the end must never guess too much.
    pub(crate) fn least_via(&self) -> f32 {
        self.via.iter().copied().fold(1.0, f32::min)
    }

    pub(crate) fn yields_of(&self, net: u32) -> f32 {
        Hints::of(&self.yields, net).max(1.0)
    }

    pub(crate) fn layer_of(&self, net: u32, layer: usize) -> f32 {
        self.layers.get(net as usize).and_then(|l| l.get(layer)).copied().unwrap_or(1.0).max(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_is_even_between_its_squares() {
        let field = Field { corner: Vec2::default(), size: 10.0, columns: 2, rows: 1, dear: vec![1.0, 3.0, 0.0, 0.0] };
        assert_eq!([0.0, 5.0, 10.0, 15.0, 90.0].map(|x| field.at(0, Vec2::new(x, 3.0))), [1.0, 1.0, 2.0, 3.0, 3.0]);
        assert_eq!(field.at(1, Vec2::new(5.0, 5.0)), 0.0);
        assert_eq!(field.at(7, Vec2::new(5.0, 5.0)), 0.0);
    }
}

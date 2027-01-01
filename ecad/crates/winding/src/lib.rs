//! Coils made of tracks. Words say what is wanted ([`ask`]), [`offers`] finds coils that do it, [`Coil::values`] works
//! out what one does, and [`draw`] gives its copper.
//!
//! Lengths are millimetres, everything else is in plain units: henries, ohms, amperes, degrees.

pub mod ask;
mod draw;
mod board;
mod footprint;
mod guess;
mod measure;
mod offers;
mod pair;
mod tell;
mod transformer;
mod words;
#[cfg(test)]
mod tests;

pub use board::{Electric, Wound, asked, work_of, edge, electric, free_name, kept, middle, own_place, put, put_for};
pub use draw::{Drawing, Hole, Piece, draw};
pub use footprint::KEPT;
pub use guess::guess;
pub use measure::{Values, Work};
pub use offers::{Offer, Place, offers};
pub use pair::{Link, METALS, Metal, link, over_metal};
pub use tell::{Found, Table, answer, no_board, ohms};
pub use transformer::{Core, Does, HALVES, Half, MATERIALS, Material, Task, Transformer, transformers};

use draw::Sides;
use ecad_fields::{Ferrite, Outline, Turn, Turns};

#[derive(Clone, PartialEq, Debug)]
pub enum Form {
    /// This wide.
    Round(f64),
    /// Within an outline against the clock: a square, a rectangle, or the edge of a board.
    Sides(Vec<[f64; 2]>),
}

impl Form {
    pub fn rectangle([wide, high]: [f64; 2]) -> Form {
        let (x, y) = (0.5 * wide, 0.5 * high);
        Form::Sides(vec![[-x, -y], [x, -y], [x, y], [-x, y]])
    }

    /// Width and height of all of it.
    pub fn size(&self) -> [f64; 2] {
        match self {
            Form::Round(wide) => [*wide; 2],
            Form::Sides(points) => [0, 1].map(|d| {
                let all = points.iter().map(|p| p[d]);
                all.clone().fold(f64::MIN, f64::max) - all.fold(f64::MAX, f64::min)
            }),
        }
    }

    pub fn area(&self) -> f64 {
        match self {
            Form::Round(wide) => std::f64::consts::FRAC_PI_4 * wide * wide,
            Form::Sides(points) => draw::area(points),
        }
    }
}

/// The copper layers of a board, from the top.
#[derive(Clone, PartialEq, Debug)]
pub struct Stack {
    /// The middle of each, upwards from the lowest.
    pub heights: Vec<f64>,
    pub thickness: Vec<f64>,
    /// Of the board between them, against empty space.
    pub permittivity: f64,
}

impl Stack {
    /// A usual board of 1.6 mm. Inner layers lie 0.21 mm below the outer ones, as factories build it.
    pub fn usual(layers: usize) -> Stack {
        let layers = layers.max(1);
        let high = 1.6;
        let heights = match layers {
            1 => vec![0.0],
            2 => vec![high - 0.07, 0.0],
            _ => {
                let inner = layers - 2;
                let (top, low) = (high - 0.07, 0.0);
                let (from, to) = (top - 0.23, low + 0.23);
                let between = |i: usize| from - (from - to) * i as f64 / (inner.max(2) - 1) as f64;
                std::iter::once(top).chain((0..inner).map(between)).chain([low]).collect()
            }
        };
        let thickness = (0..layers).map(|i| if i == 0 || i + 1 == layers { 0.035 } else { 0.0152 }).collect();
        Stack { heights, thickness, permittivity: 4.3 }
    }

    pub fn layers(&self) -> usize {
        self.heights.len()
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Coil {
    pub form: Form,
    /// On each layer.
    pub turns: usize,
    pub width: f64,
    pub gap: f64,
    /// Which layers it is on, in the order of the current. Those that stand together carry it side by side.
    pub layers: Vec<Vec<usize>>,
    /// The layer on which the inner end comes back, if the number of layers is odd.
    pub bridge: Option<usize>,
    /// Both pads lie in the middle, for what stands there. Else outside.
    pub inside: bool,
    /// So much further out stand the holes outside, past what else is wound there.
    pub reach: f64,
    /// Turned by half a circle, pads and all.
    pub turned: bool,
    /// Copper around a hole, and the hole.
    pub hole: [f64; 2],
    pub stack: Stack,
    /// Behind it.
    pub sheet: Option<Ferrite>,
}

impl Coil {
    pub fn pitch(&self) -> f64 {
        self.width + self.gap
    }

    pub fn all_turns(&self) -> usize {
        self.turns * self.layers.len()
    }

    /// How wide the way from the end of a turn to a hole is.
    pub fn lead(&self) -> f64 {
        self.width.min(self.hole[0])
    }

    /// How many layers have turns on them.
    pub fn on_layers(&self) -> usize {
        self.layers.iter().map(Vec::len).sum()
    }

    /// How far holes stand from the line of the turns. With up to two layers they find room in it, else beyond it.
    pub(crate) fn beyond(&self) -> f64 {
        if self.layers.len() <= 2 { (0.5 * (self.hole[0] - self.width)).max(0.0) } else { 0.5 * (self.width + self.hole[0]) + self.gap }
    }

    /// The lines of its sides, so that the holes outside stay within the outline too.
    pub(crate) fn sides(&self) -> Option<Sides> {
        let Form::Sides(points) = &self.form else { return None };
        Some(Sides::new(points, 0.5 * self.width, self.more()))
    }

    /// How much room the holes outside take from the turns on the first side.
    pub(crate) fn more(&self) -> f64 {
        (self.beyond() + self.reach + 0.5 * (self.hole[0] - self.width)).max(0.0)
    }

    /// Does the current go from the middle outwards on the layer that it meets at this place?
    pub fn goes_out(&self, at: usize) -> bool {
        at.is_multiple_of(2) == self.inside
    }

    /// Each turn as a closed one in the order of the current, for the field solver. Layers side by side follow each other. `None` if there is no room.
    pub fn windings(&self) -> Option<Turns> {
        let pitch = self.pitch();
        // Between its two ends a turn moves in by one pitch: a round one all the way, one with sides only on its first side.
        let outline: Vec<Outline> = match &self.form {
            Form::Round(wide) => {
                let ring = |k: usize| 0.5 * (wide - self.width) - (k as f64 + 0.5) * pitch;
                (0..self.turns).map(|k| (ring(k) > 0.5 * self.width).then(|| Outline::Ring(ring(k)))).collect::<Option<_>>()?
            }
            Form::Sides(_) => {
                let sides = self.sides()?;
                let share = sides.share();
                (0..self.turns).map(|k| sides.turn((k as f64 + share) * pitch).map(Outline::Sides)).collect::<Option<_>>()?
            }
        };
        let mut turns = Vec::new();
        for (i, layers) in self.layers.iter().enumerate() {
            for &layer in layers {
            let (height, thickness) = (*self.stack.heights.get(layer)?, *self.stack.thickness.get(layer)?);
            let on = |o: &Outline| Turn { outline: o.clone(), height, width: self.width, thickness, part: 1.0 };
            if self.goes_out(i) { turns.extend(outline.iter().rev().map(on)) } else { turns.extend(outline.iter().map(on)) }
            }
        }
        Some(Turns { turns, sheet: self.sheet, ..Turns::default() })
    }

    /// The open middle, width and height. Zero if there is none.
    pub fn middle(&self) -> [f64; 2] {
        let far = self.turns as f64 * self.pitch() - self.gap;
        match &self.form {
            Form::Round(wide) => [(wide - 2.0 * far).max(0.0); 2],
            Form::Sides(_) => self.sides().and_then(|s| s.turn(far - 0.5 * self.width)).map_or([0.0; 2], |p| Form::Sides(p).size()),
        }
    }
}

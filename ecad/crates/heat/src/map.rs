//! How warm one side of a board is, kept without the board, to be shown and asked.

use crate::dots::{Dots, Field};
use crate::picture::{Picture, color};
use crate::{Body, Warmth};
use ecad_board::Layer;
use ecad_geom::{MM, Nm, Pt, Rect};
use rayon::prelude::*;

/// The temperatures of the cells of one side.
#[derive(Clone, Debug)]
pub(crate) struct Cells {
    across: usize,
    down: usize,
    /// In millimetres.
    side: f64,
    celsius: Vec<Option<f64>>,
}

impl Cells {
    pub fn of(warmth: &Warmth, body: &Body, layer: Layer) -> Cells {
        let (across, down, side) = (body.across, body.down, body.cell);
        Cells { across, down, side, celsius: warmth.cells(body, layer) }
    }

    /// The temperature at a place in millimetres from the corner of the first cell. It goes evenly
    /// from the middle of one cell to that of the next, counting only those on the board.
    pub fn at(&self, x: f64, y: f64) -> Option<f64> {
        let cell = |x: i64, y: i64| -> Option<f64> {
            let is_on = x >= 0 && y >= 0 && x < self.across as i64 && y < self.down as i64;
            is_on.then(|| self.celsius[y as usize * self.across + x as usize]).flatten()
        };
        let (x, y) = (x / self.side - 0.5, y / self.side - 0.5);
        let (cx, cy) = (x.floor(), y.floor());
        let (fx, fy) = (x - cx, y - cy);
        let (mut sum, mut all) = (0.0, 0.0);
        for (dx, dy, share) in [
            (0, 0, (1.0 - fx) * (1.0 - fy)),
            (1, 0, fx * (1.0 - fy)),
            (0, 1, (1.0 - fx) * fy),
            (1, 1, fx * fy),
        ] {
            if let Some(c) = cell(cx as i64 + dx, cy as i64 + dy) {
                sum += (share + 1e-6) * c;
                all += share + 1e-6;
            }
        }
        (all > 0.0).then(|| sum / all)
    }
}

/// One side of a board.
#[derive(Clone, Debug)]
pub struct Map {
    /// The place of the picture on the board.
    pub area: Rect,
    /// As seen from the front, also for the back. Outside of the board it is clear.
    pub picture: Picture,
    pub warmest: Option<(Pt, f64)>,
    cells: Cells,
}

/// So many dots lie along the longer side of the picture, unless they would be finer than this, in
/// nanometres.
const DOTS: f64 = 1600.0;
const FINEST: f64 = 0.05 * MM as f64;
/// So many finer dots lie along the side of each dot, which makes the edge smooth.
const FINER: usize = 3;

fn millimetres(from: Nm, to: Nm) -> f64 {
    (f64::from(to) - f64::from(from)) / f64::from(MM)
}

impl Map {
    /// The temperature at a place.
    pub fn at(&self, p: Pt) -> Option<f64> {
        let corner = self.area.min;
        self.cells.at(millimetres(corner.x, p.x), millimetres(corner.y, p.y))
    }

    /// The whole place of the map in colours from `low` to `high`, with so many dots along its longer side.
    /// Nothing of it is clear: what lies beside the board takes the colour of the edge next to it.
    pub fn colors(&self, dots: usize, low: f64, high: f64) -> Picture {
        let Rect { min, max } = self.area;
        let (wide, tall) = (millimetres(min.x, max.x), millimetres(min.y, max.y));
        let side = (wide.max(tall) / dots.max(1) as f64).max(1e-6);
        let [across, down] = [wide, tall].map(|l| ((l / side).round() as usize).max(1));
        let middle = |i: usize, n: usize, length: f64| (i as f64 + 0.5) * length / n as f64;
        let row = |y: usize| -> Vec<Option<f64>> {
            (0..across).map(|x| self.cells.at(middle(x, across, wide), middle(y, down, tall))).collect()
        };
        let mut all: Vec<Option<f64>> = (0..down).into_par_iter().map(row).collect::<Vec<_>>().concat();
        // Forth and back, so that each gap finds what is next to it on either side.
        let spread = |line: &mut dyn Iterator<Item = usize>, all: &mut Vec<Option<f64>>| {
            let mut last = None;
            for i in line {
                last = all[i].or(last);
                all[i] = last;
            }
        };
        for y in 0..down {
            let line = y * across..(y + 1) * across;
            spread(&mut line.clone(), &mut all);
            spread(&mut line.rev(), &mut all);
        }
        for x in 0..across {
            let line = (0..down).map(|y| y * across + x);
            spread(&mut line.clone(), &mut all);
            spread(&mut line.rev(), &mut all);
        }
        let paint = |celsius: &Option<f64>| {
            let part = (celsius.unwrap_or(low) - low) / (high - low).max(1e-9);
            let [r, g, b] = color(part).map(|v| (v * 255.0).round() as u8);
            [r, g, b, 255]
        };
        Picture { width: across, height: down, dots: all.iter().flat_map(paint).collect() }
    }
}

impl Warmth {
    /// The front and the back of the board. The colours go from the first of the two temperatures
    /// to the second.
    pub fn maps(&self, body: &Body, low: f64, high: f64) -> [Map; 2] {
        let Rect { min, max } = body.area.bounds();
        let (wide, tall) =
            (f64::from(max.x) - f64::from(min.x), f64::from(max.y) - f64::from(min.y));
        let fine = ((wide.max(tall) / DOTS).max(FINEST) / FINER as f64).ceil();
        let count = |length: f64| ((length / fine) as usize / FINER + 1) * FINER;
        let field = Field { from: min, dot: fine as Nm, across: count(wide), down: count(tall) };
        let mut inside = Dots::new(field);
        body.area.polygons.iter().for_each(|p| inside.cover(p));
        let (across, down) = (field.across / FINER, field.down / FINER);
        let side = fine * FINER as f64;
        let area = {
            let far = |from: Nm, n: usize| (f64::from(from) + n as f64 * side) as Nm;
            Rect { min, max: Pt { x: far(min.x, across), y: far(min.y, down) } }
        };
        // How much of each dot lies on the board.
        let cover = |x: usize, y: usize| {
            let fine = (0..FINER * FINER).filter(|i| {
                let (dx, dy) = (i % FINER, i / FINER);
                inside.on[(y * FINER + dy) * field.across + x * FINER + dx]
            });
            fine.count() as f64 / (FINER * FINER) as f64
        };
        let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [Layer::F_CU, Layer::B_CU].map(|layer| {
            let cells = Cells::of(self, body, layer);
            let row = |y: usize| {
                let middle = |n: usize| (n as f64 + 0.5) * side / f64::from(MM);
                let dot = |x: usize| {
                    let celsius = cells.at(middle(x), middle(y)).unwrap_or(low);
                    let [r, g, b] = color((celsius - low) / (high - low).max(1e-9));
                    [byte(r), byte(g), byte(b), byte(cover(x, y))]
                };
                (0..across).flat_map(dot).collect::<Vec<u8>>()
            };
            let rows: Vec<Vec<u8>> = (0..down).into_par_iter().map(row).collect();
            let picture = Picture { width: across, height: down, dots: rows.concat() };
            Map { area, picture, warmest: self.warmest(body, layer), cells }
        })
    }
}

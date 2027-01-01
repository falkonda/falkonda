//! How evenly the copper lies on a board, and dots of copper where it is missing.
//!
//! In the bath that makes copper thicker, lonely tracks get too much and crowded ones too little. And a board whose
//! layers don't pull alike bends when it gets hot. Dots that touch nothing help against both.

mod dots;
mod raster;
mod room;

pub use dots::{Added, LABEL, NAME, Plan, Way, Wish, clear, plan, put};

use ecad_say::{Said, say};
use ecad_board::{Board, Layer};
use ecad_geom::{Nm, Pt, Rect};
use ecad_poly::Fit;
use ecad_rules::Item;
use ecad_shape::closed::board_area;
use ecad_shape::item::{Outlines, poured};
use raster::{Bits, Field};
use rayon::prelude::*;

pub(crate) const ERROR: Nm = 5_000;
/// Points in a tile, and how many tiles around one count for it: 1 mm, and squares of 11 mm.
pub(crate) const TILE: usize = 10;
const AROUND: usize = 5;
const MARGIN: Nm = 1_000_000;

/// Less copper than this on a layer is little.
pub const LITTLE: f64 = 0.3;
/// Two layers that lie opposite each other may differ by so much of the board.
pub const UNLIKE: f64 = 0.2;
/// Where less than this is covered, there is hardly anything.
pub const BARE: f64 = 0.1;
/// So much of the board may be bare on a layer that has copper elsewhere.
pub const MUCH: f64 = 0.15;
/// What is aimed at.
pub const GOAL: f64 = 0.4;
/// More than this is a lot. Dots don't help there.
pub const LOTS: f64 = 0.7;

/// Why a layer needs more copper.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Need {
    Little,
    /// Less than on this layer on the other side of the middle.
    Unlike(Layer),
    /// So much of the board has hardly any copper on it.
    Bare(f64),
}

/// The copper of one layer.
#[derive(Clone, PartialEq, Debug)]
pub struct Sheet {
    pub layer: Layer,
    /// What part of the board it covers.
    pub share: f64,
    /// The same for the surroundings of each tile, row by row. Less than 0 where no board is.
    pub tiles: Vec<f32>,
    /// What part of the board has hardly any.
    pub bare: f64,
    /// The layer as far from the middle on the other side.
    pub other: Option<Layer>,
    pub need: Option<Need>,
}

impl Sheet {
    /// What is wrong with it, to go on with after its share. `name` says what a layer is called.
    pub fn says(&self, name: impl Fn(Layer) -> Said) -> Option<Said> {
        match self.need {
            Some(Need::Little) => Some(say!("which is little")),
            Some(Need::Unlike(o)) => Some(say!("much less than {} on the other side", name(o))),
            Some(Need::Bare(part)) => Some(say!("but {:.0} % of the board has hardly any", 100.0 * part)),
            None => (self.share > LOTS).then(|| say!("which is a lot")),
        }
    }
}

/// What a layer is called on this board.
pub fn title(board: &Board, layer: Layer) -> String {
    let own = board.layers.iter().find(|l| l.layer == layer).and_then(|l| l.user_name.clone());
    own.unwrap_or_else(|| layer.name())
}

/// The copper of a board.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Look {
    pub sheets: Vec<Sheet>,
    /// Where the tiles are.
    pub origin: Pt,
    pub tile: Nm,
    pub across: usize,
}

impl Look {
    pub fn sheet(&self, layer: Layer) -> Option<&Sheet> {
        self.sheets.iter().find(|s| s.layer == layer)
    }

    /// The place of a tile.
    pub fn place(&self, tile: usize) -> Rect {
        let at = |x: usize, y: usize| self.origin + ecad_geom::pt(x as Nm * self.tile, y as Nm * self.tile);
        let (x, y) = (tile % self.across, tile / self.across);
        Rect { min: at(x, y), max: at(x + 1, y + 1) }
    }

    /// The middle of the place with the least copper on a layer.
    pub fn emptiest(&self, sheet: &Sheet) -> Option<Pt> {
        let all = sheet.tiles.iter().enumerate().filter(|t| *t.1 >= 0.0);
        let r = self.place(all.min_by(|a, b| a.1.total_cmp(b.1))?.0);
        Some(ecad_geom::pt(r.min.x.midpoint(r.max.x), r.min.y.midpoint(r.max.y)))
    }
}

/// The board as pictures.
pub(crate) struct Pictures {
    pub field: Field,
    pub board: Bits,
    pub layers: Vec<Layer>,
    /// The copper of each layer.
    pub copper: Vec<Bits>,
    /// The same with pads that a via has only on other layers.
    pub taken: Vec<Bits>,
}

impl Pictures {
    /// Nothing if the board has no outline.
    pub fn new(board: &Board) -> Option<Pictures> {
        let area = board_area(board, ERROR).area;
        if area.is_empty() {
            return None;
        }
        // Something beside the board, from which the distance to its edge is kept.
        let field = Field::new(area.bounds().grown(MARGIN), TILE);
        let mut inside = Bits::new(field);
        inside.draw(&area);
        let layers: Vec<Layer> = board.layers.iter().map(|l| l.layer).filter(|l| l.is_copper()).collect();
        let outlines = Outlines::without_rules(board, ERROR);
        let copper = layers.par_iter().map(|&layer| {
            let (mut bits, mut rings) = (Bits::new(field), Bits::new(field));
            for i in outlines.on(layer).filter(|i| !matches!(i, Item::Zone(..))) {
                // Pads and vias may have only their hole on a layer. The next one to draw a track may bring the
                // copper back.
                let has_copper = !matches!(i, Item::Pad(..) | Item::Via(_)) || outlines.has_copper(i, layer);
                let to = if has_copper { &mut bits } else { &mut rings };
                to.draw(&outlines.polygons(i, layer, 0, Fit::Inside));
            }
            for z in board.zones.iter().filter(|z| z.keepout.is_none()) {
                bits.draw(&poured(z, layer));
            }
            bits.only(&inside);
            rings.add(&bits);
            (bits, rings)
        });
        let (copper, taken) = copper.unzip();
        Some(Pictures { field, board: inside, layers, copper, taken })
    }

    pub fn look(&self) -> Look {
        let across = self.field.w / TILE;
        let all = f64::from(u32::try_from(self.board.total()).unwrap_or(u32::MAX)).max(1.0);
        let on = self.board.count(TILE);
        let room = sums(&on, across);
        let mut sheets: Vec<Sheet> = (0..self.layers.len())
            .into_par_iter()
            .map(|i| {
                let count = sums(&self.copper[i].count(TILE), across);
                let share = |t: usize| if on[t] > 0 { count[t] as f32 / room[t].max(1) as f32 } else { -1.0 };
                let tiles: Vec<f32> = (0..on.len()).map(share).collect();
                let bare = tiles.iter().zip(&on).filter(|t| (0.0..BARE as f32).contains(t.0)).map(|t| f64::from(*t.1));
                Sheet {
                    layer: self.layers[i],
                    share: self.copper[i].total() as f64 / all,
                    bare: bare.sum::<f64>() / all,
                    tiles,
                    other: self.other(i),
                    need: None,
                }
            })
            .collect();
        let shares: Vec<(Layer, f64)> = sheets.iter().map(|s| (s.layer, s.share)).collect();
        for s in &mut sheets {
            let other = s.other.and_then(|o| shares.iter().find(|x| x.0 == o));
            s.need = match other {
                _ if s.share < LITTLE => Some(Need::Little),
                Some(o) if o.1 - s.share > UNLIKE => Some(Need::Unlike(o.0)),
                _ if s.bare > MUCH => Some(Need::Bare(s.bare)),
                _ => None,
            };
        }
        let tile = self.field.step * TILE as Nm;
        Look { sheets, origin: self.field.origin, tile, across }
    }

    fn other(&self, i: usize) -> Option<Layer> {
        let o = self.layers.len() - 1 - i;
        (o != i).then(|| self.layers[o])
    }
}

/// For each tile the sum of those around it.
pub(crate) fn sums(tiles: &[u32], across: usize) -> Vec<u32> {
    let w = across.max(1);
    let h = tiles.len() / w;
    // All above and to the left.
    let mut all = vec![0u64; (w + 1) * (h + 1)];
    for y in 0..h {
        for x in 0..w {
            let i = (y + 1) * (w + 1) + x + 1;
            all[i] = u64::from(tiles[y * w + x]) + all[i - 1] + all[i - w - 1] - all[i - w - 2];
        }
    }
    let sum = |t: usize| {
        let (x, y) = (t % w, t / w);
        let (a, b) = (x.saturating_sub(AROUND), (x + AROUND + 1).min(w));
        let (c, d) = (y.saturating_sub(AROUND), (y + AROUND + 1).min(h));
        let at = |x: usize, y: usize| all[y * (w + 1) + x];
        (at(b, d) + at(a, c) - at(a, d) - at(b, c)) as u32
    };
    (0..tiles.len()).map(sum).collect()
}

/// How the copper lies now. Areas count as they were poured last.
pub fn look(board: &Board) -> Look {
    Pictures::new(board).map_or_else(Look::default, |p| p.look())
}

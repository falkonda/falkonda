//! The copper of a board as small dots, one picture for each layer.

use ecad_board::{Board, Layer};
use ecad_geom::{Nm, Pt, Rect};
use ecad_heat::dots::Field;
use ecad_poly::{Fit, Polygon};
use ecad_rules::Item;
use ecad_shape::closed::board_area_or;
use ecad_shape::item::Outlines;
use ecad_signal::Stack;
use rayon::prelude::*;

/// The side of a dot.
pub const DOT: Nm = 50_000;
/// The same in millimetres.
pub const DOT_MM: f64 = 0.05;
/// How far a curve may be off.
pub const ERROR: Nm = 5_000;

/// One bit for each dot.
#[derive(Clone, Debug)]
pub struct Bits {
    field: Field,
    /// Words in a row.
    wide: usize,
    words: Vec<u64>,
}

impl Bits {
    pub fn new(field: Field) -> Bits {
        let wide = field.across.div_ceil(64);
        Bits { field, wide, words: vec![0; wide * field.down] }
    }

    pub fn cover(&mut self, p: &Polygon) {
        let (wide, words) = (self.wide, &mut self.words);
        self.field.rows(p, |row, from, to| {
            let row = &mut words[row * wide..(row + 1) * wide];
            let (first, last) = (from / 64, (to - 1) / 64);
            let start = !0_u64 << (from % 64);
            let end = !0_u64 >> (63 - (to - 1) % 64);
            if first == last {
                row[first] |= start & end;
            } else {
                row[first] |= start;
                row[first + 1..last].fill(!0);
                row[last] |= end;
            }
        });
    }

    pub fn is_on(&self, x: usize, y: usize) -> bool {
        self.words[y * self.wide + x / 64] >> (x % 64) & 1 == 1
    }

    /// Hashes the words that hold a rectangle, from one corner to the other.
    pub fn mark(&self, [left, top]: [usize; 2], [right, bottom]: [usize; 2], to: &mut impl std::hash::Hasher) {
        for y in top..bottom {
            for word in &self.words[y * self.wide + left / 64..y * self.wide + right.div_ceil(64)] {
                to.write_u64(*word);
            }
        }
    }

    /// How many dots of a row are covered between two places.
    pub fn run(&self, row: usize, from: usize, to: usize) -> u32 {
        if from >= to {
            return 0;
        }
        let row = &self.words[row * self.wide..(row + 1) * self.wide];
        let (first, last) = (from / 64, (to - 1) / 64);
        let start = !0_u64 << (from % 64);
        let end = !0_u64 >> (63 - (to - 1) % 64);
        if first == last {
            return (row[first] & start & end).count_ones();
        }
        let between: u32 = row[first + 1..last].iter().map(|w| w.count_ones()).sum();
        (row[first] & start).count_ones() + between + (row[last] & end).count_ones()
    }

    /// The same with rows and columns swapped.
    fn turned(&self) -> Bits {
        let field = Field { across: self.field.down, down: self.field.across, ..self.field };
        let mut out = Bits::new(field);
        for y in 0..self.field.down {
            for (i, &word) in self.words[y * self.wide..(y + 1) * self.wide].iter().enumerate() {
                let mut left = word;
                while left != 0 {
                    let x = i * 64 + left.trailing_zeros() as usize;
                    out.words[x * out.wide + y / 64] |= 1 << (y % 64);
                    left &= left - 1;
                }
            }
        }
        out
    }

    /// How many dots are covered.
    pub fn count(&self) -> u64 {
        self.words.iter().map(|w| u64::from(w.count_ones())).sum()
    }

    /// Whether the dot at a place is covered. Nothing is outside of the picture.
    pub fn at(&self, p: Pt) -> bool {
        self.field_place(p).is_some_and(|(x, y)| self.is_on(x, y))
    }

    fn field_place(&self, p: Pt) -> Option<(usize, usize)> {
        place(&self.field, p)
    }
}

pub fn place(field: &Field, p: Pt) -> Option<(usize, usize)> {
    let dot = i64::from(field.dot);
    let x = (i64::from(p.x) - i64::from(field.from.x)).div_euclid(dot);
    let y = (i64::from(p.y) - i64::from(field.from.y)).div_euclid(dot);
    let is_in = x >= 0 && y >= 0 && x < field.across as i64 && y < field.down as i64;
    is_in.then_some((x as usize, y as usize))
}

/// The part of a board that lies in a rectangle.
pub struct Picture {
    pub field: Field,
    /// Where there is board at all.
    pub board: Bits,
    pub copper: Vec<(Layer, Bits)>,
    /// Both with rows and columns swapped, to count along columns as fast as along rows.
    pub turned: (Bits, Vec<Bits>),
}

impl Picture {
    /// `None` for a board without any size. Without a rectangle it is all of the board.
    pub fn new(outlines: &Outlines, stack: &Stack, only: Option<Rect>) -> Option<Picture> {
        let board = outlines.board;
        let area = board_area_or(board, ERROR, || around(board)).area;
        let mut all = area.bounds();
        if let Some(only) = only {
            let (a, b) = (all, only);
            all.min = Pt { x: a.min.x.max(b.min.x), y: a.min.y.max(b.min.y) };
            all.max = Pt { x: a.max.x.min(b.max.x), y: a.max.y.min(b.max.y) };
        }
        if area.is_empty() || all.min.x >= all.max.x || all.min.y >= all.max.y {
            return None;
        }
        // The dots stay where they are, whatever part of the board is asked for.
        let from = Pt { x: all.min.x.div_euclid(DOT) * DOT, y: all.min.y.div_euclid(DOT) * DOT };
        let count = |a: Nm, b: Nm| ((i64::from(b) - i64::from(a)) as usize).div_ceil(DOT as usize);
        let field =
            Field { from, dot: DOT, across: count(from.x, all.max.x), down: count(from.y, all.max.y) };
        let mut inside = Bits::new(field);
        area.polygons.iter().for_each(|p| inside.cover(p));
        let copper = stack
            .copper
            .par_iter()
            .map(|c| {
                let mut bits = Bits::new(field);
                for item in Item::all(board).filter(|i| i.layers(board).contains(c.layer)) {
                    let can_lack = matches!(item, Item::Pad(..) | Item::Via(_));
                    let is_text = matches!(item, Item::Text(..) | Item::TextBox(..));
                    let is_far = || extent(item).is_some_and(|e| !e.touches(&all));
                    if is_text || is_far() || can_lack && !outlines.has_copper(item, c.layer) {
                        continue;
                    }
                    let shape = outlines.polygons(item, c.layer, 0, Fit::Inside);
                    shape.polygons.iter().for_each(|p| bits.cover(p));
                }
                // What hangs over the edge is cut off.
                bits.words.iter_mut().zip(&inside.words).for_each(|(w, i)| *w &= i);
                (c.layer, bits)
            })
            .collect::<Vec<_>>();
        let turned = (inside.turned(), copper.par_iter().map(|c| c.1.turned()).collect());
        Some(Picture { field, board: inside, copper, turned })
    }

    pub fn on(&self, layer: Layer) -> Option<&Bits> {
        self.copper.iter().find(|c| c.0 == layer).map(|c| &c.1)
    }
}

/// Where the parts and tracks are, for boards without an outline.
fn around(board: &Board) -> Rect {
    let pads = board.footprints.iter().flat_map(|f| &f.pads).map(|p| p.position);
    let tracks = board.tracks.iter().flat_map(|t| [t.start, t.end]);
    Rect::of(pads.chain(tracks)).grown(1_000_000)
}

/// A rectangle around tracks, vias and pads, which are many.
fn extent(item: Item) -> Option<Rect> {
    match item {
        Item::Track(t) if t.mid.is_none() => Some(Rect::of([t.start, t.end]).grown(t.width)),
        Item::Via(v) => Some(Rect::of([v.position]).grown(v.largest_size())),
        _ => None,
    }
}

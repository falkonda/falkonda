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

/// The dots of a row from one place to before another: the words that they are in, and which bits of the first and the last.
pub struct Span {
    first: usize,
    end: usize,
    from: u64,
    to: u64,
}

impl Span {
    pub fn new(from: usize, to: usize) -> Span {
        if from >= to {
            return Span { first: 0, end: 0, from: 0, to: 0 };
        }
        Span { first: from / 64, end: (to - 1) / 64 + 1, from: !0 << (from % 64), to: !0 >> (63 - (to - 1) % 64) }
    }
}

/// One bit for each dot.
#[derive(Clone, Debug)]
pub struct Bits {
    field: Field,
    /// Words in a row.
    wide: usize,
    /// The first row that there are words for. Nothing is covered before it and after the last.
    top: usize,
    words: Vec<u64>,
}

impl Bits {
    pub fn new(field: Field) -> Bits {
        Bits::between(field, 0, field.down)
    }

    /// With room for some rows only, which is all that it can be asked about.
    pub fn between(field: Field, top: usize, end: usize) -> Bits {
        let wide = field.across.div_ceil(64);
        Bits { field, wide, top, words: vec![0; wide * end.saturating_sub(top)] }
    }

    pub fn cover(&mut self, p: &Polygon) {
        let (wide, top, words) = (self.wide, self.top, &mut self.words);
        self.field.rows(p, |row, from, to| {
            let Some(row) = row.checked_sub(top).and_then(|r| words.get_mut(r * wide..(r + 1) * wide)) else { return };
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
        self.words[(y - self.top) * self.wide + x / 64] >> (x % 64) & 1 == 1
    }

    /// Hashes the words that hold a rectangle, from one corner to the other.
    pub fn mark(&self, [left, top]: [usize; 2], [right, bottom]: [usize; 2], to: &mut impl std::hash::Hasher) {
        for y in top..bottom {
            let row = &self.words[(y - self.top) * self.wide..];
            for word in &row[left / 64..right.div_ceil(64)] {
                to.write_u64(*word);
            }
        }
    }

    /// How many dots of a row are covered between two places.
    #[inline(always)]
    pub fn run(&self, row: usize, from: usize, to: usize) -> u32 {
        self.count_in(row, &Span::new(from, to))
    }

    /// The same for many rows, as the span is the same for all.
    #[inline(always)]
    pub fn count_in(&self, row: usize, span: &Span) -> u32 {
        let start = (row - self.top) * self.wide;
        // At most a few words.
        let words = &self.words[start + span.first..start + span.end];
        match *words {
            [] => 0,
            [one] => (one & span.from & span.to).count_ones(),
            [one, other] => (one & span.from).count_ones() + (other & span.to).count_ones(),
            [one, ref more @ .., other] => {
                let mut all = (one & span.from).count_ones() + (other & span.to).count_ones();
                for word in more {
                    all += word.count_ones();
                }
                all
            }
        }
    }

    /// The same with rows and columns swapped.
    fn turned(&self) -> Bits {
        let field = Field { across: self.field.down, down: self.field.across, ..self.field };
        let mut out = Bits::new(field);
        for (y, row) in (self.top..).zip(self.words.chunks_exact(self.wide.max(1))) {
            for (i, &word) in row.iter().enumerate() {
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

/// A board as dots.
pub struct Picture {
    pub field: Field,
    /// Where there is board at all.
    pub board: Bits,
    pub copper: Vec<(Layer, Bits)>,
    /// Both with rows and columns swapped, to count along columns as fast as along rows.
    pub turned: (Bits, Vec<Bits>),
}

impl Picture {
    /// `None` for a board without any size.
    pub fn new(outlines: &Outlines, stack: &Stack) -> Option<Picture> {
        let board = outlines.board;
        let area = board_area_or(board, ERROR, || around(board)).area;
        let all = area.bounds();
        if area.is_empty() || all.min.x >= all.max.x || all.min.y >= all.max.y {
            return None;
        }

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

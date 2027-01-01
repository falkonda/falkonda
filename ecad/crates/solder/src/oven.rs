//! How far the pads of a small part lag behind each other while the board heats up in the oven.
//!
//! The board around a part is cut into cells, small ones at the part and larger ones further away,
//! on each copper layer and between them. Hot air brings heat to both sides and to the parts on
//! them, copper and vias spread it. A place with much copper that is well joined to it stays behind
//! the board around it.

use crate::dots::{Bits, DOT, DOT_MM, Picture, Span, place};
use crate::small::{Bulk, Made, Small, mm};
use ecad_board::{Board, Layer, LayerSet, Pad};
use ecad_copper::solve::{Solver, Web};
use ecad_geom::{Pt, Rect};
use ecad_heat::{Paths, Sheet, insulation};
use ecad_poly::{Fit, Polygon};
use ecad_rules::Item;
use ecad_shape::item::Outlines;
use ecad_signal::Stack;
use ecad_signal::current::PLATING;
use std::cell::OnceCell;
use std::sync::OnceLock;

/// Watts for each millimetre and degree.
const COPPER: f64 = 0.39;
/// Paste before it melts: grains in flux.
const PASTE: f64 = 3e-3;
/// Joules for each cubic millimetre and degree, at about 200 °C.
const COPPER_HOLDS: f64 = 3.5e-3;
const BOARD_HOLDS: f64 = 2.3e-3;
const PASTE_HOLDS: f64 = 1.7e-3;
/// Paste as it is printed, in millimetres.
const PRINTED: f64 = 0.12;
/// Insulation is cut into floors no higher than this, in millimetres.
const PIECE: f64 = 0.25;
/// The board is looked at so far around a part, in millimetres.
pub const REACH: f64 = 10.0;
/// How finely a part is looked at.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Grain {
    /// The smallest cells are so many dots wide, and half of that for tiny pads.
    pub step: usize,
    /// Cells grow by this much from one to the next.
    pub grows: f64,
    /// The part of all heat that may be missing.
    pub good: f64,
}

impl Grain {
    pub const FINE: Grain = Grain { step: 2, grows: 1.35, good: 1e-4 };
    pub const COARSE: Grain = Grain { step: 4, grows: 1.7, good: 1e-3 };
}
/// The way up is done in so many steps.
const STEPS: usize = 1;

/// The oven, as far as it matters here.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Oven {
    /// How fast the board warms up on the way to where solder melts, in degrees a second.
    pub ramp: f64,
    /// Where that way begins: the board has soaked and is evenly warm.
    pub soak: f64,
    /// Where solder begins to melt.
    pub melts: f64,
    /// What the hot air gives to each side, in watts for each square metre and degree.
    pub gives: f64,
    /// How fast that air goes over the parts, in metres a second.
    pub wind: f64,
}

impl Oven {
    /// What the air gives to a part with so many square millimetres of surface. Small things take
    /// far more than flat places do, as the air is still in a thinner layer around them. (Ranz and
    /// Marshall's formula for balls, for one with the same surface.)
    fn gives_to(&self, surface: f64) -> f64 {
        // Air at 220 °C: watts for each metre and degree, and square metres a second.
        const PASSES: f64 = 0.039;
        const FLOWS: f64 = 3.7e-5;
        const PRANDTL: f64 = 0.7;
        let wide = (surface / std::f64::consts::PI).sqrt() * 1e-3;
        let reynolds = self.wind * wide / FLOWS;
        let nusselt = 2.0 + 0.6 * reynolds.sqrt() * PRANDTL.cbrt();
        (nusselt * PASSES / wide).max(self.gives)
    }
}

impl Default for Oven {
    /// Solder of tin, silver and copper. Factories use 1 to 3 °C a second, so this is the worst that
    /// a board has to expect.
    fn default() -> Oven {
        Oven { ramp: 3.0, soak: 175.0, melts: 217.0, gives: 50.0, wind: 2.0 }
    }
}

/// A level of the board.
#[derive(Clone, Copy, Debug)]
struct Floor {
    /// The place of its copper layer, if it has one.
    copper: Option<usize>,
    /// The thickness of that.
    thick: f64,
    /// How well a square of its insulation passes heat along the board.
    along: f64,
    /// What a square millimetre of its insulation holds.
    holds: f64,
    /// Degrees for each watt through a square millimetre, down to the next floor.
    down: f64,
    /// Millimetres to the next floor.
    high: f64,
}

/// What all parts of a board have in common.
pub struct Bed<'a> {
    pub board: &'a Board,
    pub outlines: Outlines<'a>,
    pub stack: Stack,
    pub picture: Picture,
    floors: Vec<Floor>,
    bulks: Vec<Option<Bulk>>,
    /// The holes with copper in them, from left to right.
    holes: Vec<Hole>,
    whole: Whole,
}

/// A hole with copper on its wall, which joins the layers of the board.
#[derive(Clone, Copy, Debug)]
struct Hole {
    at: Pt,
    /// How far its copper goes around it, in millimetres.
    reach: f64,
    layers: LayerSet,
    /// Watts for each degree over a millimetre.
    passes: f64,
    /// Where it stands among all holes.
    place: u32,
}

/// All of a board together, which says how hot the air has to be for it.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Whole {
    /// Square millimetres on both sides without parts on them.
    open: f64,
    /// Joules for each degree.
    holds: f64,
}

/// How warm the two ends of a part are, compared with the board around it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ends {
    /// Degrees above or below, at the moment when the board gets to where solder melts.
    pub lead: [f64; 2],
}

impl Ends {
    pub fn apart(&self) -> f64 {
        (self.lead[0] - self.lead[1]).abs()
    }

    /// Which of the two stays behind.
    pub fn late(&self) -> usize {
        usize::from(self.lead[1] < self.lead[0])
    }
}
fn floors(board: &Board, stack: &Stack) -> Vec<Floor> {
    let between = insulation(board, stack);
    let mut out: Vec<Floor> = Vec::new();
    // What the last piece of insulation gives to the copper below it.
    let (mut along, mut holds) = (0.0, 0.0);
    for (i, c) in stack.copper.iter().enumerate() {
        out.push(Floor { copper: Some(i), thick: c.thickness, along, holds, down: 0.0, high: 0.0 });
        (along, holds) = (0.0, 0.0);
        let cut = |s: &Sheet| {
            let count = (s.height / PIECE).ceil().max(1.0);
            vec![Sheet { height: s.height / count, ..*s }; count as usize]
        };
        let pieces: Vec<Sheet> = between.get(i).into_iter().flatten().flat_map(cut).collect();
        for (n, Sheet { height, passes }) in pieces.iter().enumerate() {
            (along, holds) = (passes.along * height / 2.0, BOARD_HOLDS * height / 2.0);
            let above = out.last_mut().expect("copper comes first");
            above.down = height / passes.through;
            above.high = *height;
            above.along += along;
            above.holds += holds;
            if n + 1 < pieces.len() {
                out.push(Floor { copper: None, thick: 0.0, along, holds, down: 0.0, high: 0.0 });
            }
        }
    }
    out
}

/// All holes that join layers, from left to right.
fn holes(board: &Board) -> Vec<Hole> {
    let vias = board.vias.iter().map(|v| {
        let around = std::f64::consts::PI * (mm(v.drill) - PLATING).max(0.05) * PLATING;
        (v.position, mm(v.largest_size()) / 2.0, v.layers(), COPPER * around)
    });
    let pads = board.footprints.iter().flat_map(|f| &f.pads).filter_map(|p| {
        let drill = p.drill.as_ref().filter(|_| p.layers.iter().any(|l| l.is_copper()))?;
        let (long, wide) = (mm(drill.size.x.max(drill.size.y)), mm(drill.size.x.min(drill.size.y)));
        let round = std::f64::consts::PI * wide + 2.0 * (long - wide);
        let size = p.stack.on(Layer::F_CU).size;
        Some((p.position, mm(size.x.max(size.y)) / 2.0, LayerSet::ALL_COPPER, COPPER * round * PLATING))
    });
    let all = vias.chain(pads).zip(0..);
    let mut all: Vec<Hole> = all.map(|((at, reach, layers, passes), place)| Hole { at, reach, layers, passes, place }).collect();
    all.sort_unstable_by_key(|h| (h.at.x, h.place));
    all
}

impl<'a> Bed<'a> {
    /// `None` for a board without any size.
    pub fn new(board: &'a Board) -> Option<Bed<'a>> {
        let stack = Stack::of(board);
        let outlines = Outlines::without_rules(board, crate::dots::ERROR);

        let picture = Picture::new(&outlines, &stack)?;
        let floors = floors(board, &stack);
        let bulks: Vec<Option<Bulk>> = board.footprints.iter().map(Bulk::of).collect();
        let whole = Whole::of(&picture, &stack, &floors, &bulks);
        let holes = holes(board);
        Some(Bed { board, outlines, stack, picture, floors, bulks, holes, whole })
    }

    /// How thick the board is, in millimetres.
    pub fn high(&self) -> f64 {
        self.floors.iter().map(|f| f.thick + f.high).sum()
    }

    /// How much hotter than the board the air is, in watts for what takes one watt for each degree.
    fn each(&self, oven: &Oven) -> f64 {
        let parts = self.bulks.iter().flatten();
        let parts: f64 = parts.map(|b| b.open * oven.gives_to(b.open + b.area)).sum();
        oven.ramp * self.whole.holds / ((self.whole.open * oven.gives + parts) * 1e-6)
    }

    /// Where the cells begin and end along one side, in dots: small ones from `near` to `far`.
    fn cuts([near, far]: [f64; 2], step: usize, grows: f64, all: usize) -> Vec<usize> {
        let clamp = |v: f64| v.clamp(0.0, all as f64) as usize;
        let count = ((far - near) / step as f64).ceil() as usize;
        let mut out: Vec<usize> = (0..=count).map(|i| clamp(near + (i * step) as f64)).collect();
        let reach = REACH / DOT_MM;
        let (mut side, mut away) = (step as f64, 0.0);
        while away < reach {
            side *= grows;
            away += side;
            out.push(clamp(near - away));
            out.push(clamp(near + (count * step) as f64 + away));
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The pads of a part as they come out of the soaking and get to where solder melts.
    pub fn ends(&self, small: &Small, oven: &Oven, grain: Grain) -> Ends {
        Window::new(self, small, grain).ends(oven)
    }

    /// A number that stays the same as long as nothing around a part changes that matters to it.
    pub fn mark(&self, small: &Small, oven: &Oven) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut out = DefaultHasher::new();
        let near = self.around(small);
        // The whole board hardly changes with one track.
        let whole = (self.each(oven).ln() * 100.0).round() as i64;
        let oven = [oven.ramp, oven.soak, oven.melts, oven.gives, oven.wind].map(f64::to_bits);
        (small.size, small.made as u8, whole, oven).hash(&mut out);
        for p in small.ends(self.board) {
            let copper = p.stack.on(self.board.footprints[small.part as usize].side);
            (p.position, p.angle.0.to_bits(), copper.size).hash(&mut out);
        }
        let field = self.picture.field;
        let [a, b] = [near.min, near.max].map(|p| {
            let dots = |v: i32, from: i32, all: usize| ((v - from) / DOT).clamp(0, all as i32) as usize;
            [dots(p.x, field.from.x, field.across), dots(p.y, field.from.y, field.down)]
        });
        self.picture.board.mark(a, b, &mut out);
        for (_, copper) in &self.picture.copper {
            copper.mark(a, b, &mut out);
        }
        for v in self.board.vias.iter().filter(|v| near.contains(v.position)) {
            (v.position, v.drill, v.largest_size(), v.top, v.bottom).hash(&mut out);
        }
        for (f, bulk) in self.board.footprints.iter().zip(&self.bulks) {
            for p in f.pads.iter().filter(|p| p.drill.is_some() && near.contains(p.position)) {
                p.position.hash(&mut out);
            }
            if let Some(bulk) = bulk.as_ref().filter(|b| Rect::of(b.corners).touches(&near)) {
                (bulk.corners, bulk.capacity.to_bits(), f.side).hash(&mut out);
            }
        }
        out.finish()
    }

    /// What is looked at around a part.
    fn around(&self, small: &Small) -> Rect {
        Rect::of(small.ends(self.board).map(|p| p.position)).grown(((REACH + 2.0) * 1e6) as i32)
    }
}

impl Whole {
    fn of(picture: &Picture, stack: &Stack, floors: &[Floor], bulks: &[Option<Bulk>]) -> Whole {
        let square = DOT_MM * DOT_MM;
        let area = picture.board.count() as f64 * square;
        let insulation = area * floors.iter().map(|f| f.holds).sum::<f64>();
        let copper = picture.copper.iter().zip(&stack.copper);
        let copper = copper.map(|(bits, c)| bits.1.count() as f64 * square * c.thickness * COPPER_HOLDS);
        let covered: f64 = bulks.iter().flatten().map(|b| b.area).sum();
        let parts: f64 = bulks.iter().flatten().map(|b| b.capacity).sum();
        Whole { open: (2.0 * area - covered).max(area), holds: insulation + copper.sum::<f64>() + parts }
    }
}

/// Rows or columns of dots: those with board, and those with copper.
type Lines<'a> = (&'a Bits, Option<&'a Bits>);

/// What two cells pass on to each other: from the middle of one to that of the next, in halves of dots, and over the width
/// of both. `lanes` go that way, `steps` across.
#[inline(always)]
fn between(way: &[usize], side: &[usize], lanes: Lines, steps: Lines, covered: f64, along: f64) -> f64 {
    let (from, to) = (way[0] + way[1], way[1] + way[2]);
    let (first, last) = (from / 2, to.div_ceil(2));
    let mut apart = 0.0;
    let span = Span::new(first, last);
    // Most rows are like the one before.
    let (mut was, mut one) = (f64::NAN, 0.0);
    for s in side[0]..side[1] {
        // No heat goes over a gap in the board.
        if lanes.0.count_in(s, &span) as usize != last - first {
            continue;
        }
        let mut copper = 0.0;
        if let Some(bits) = lanes.1 {
            let ends = u8::from(from % 2 == 1 && bits.is_on(first, s)) + u8::from(to % 2 == 1 && bits.is_on(last - 1, s));
            copper = f64::from(bits.count_in(s, &span)) - f64::from(ends) / 2.0;
        }
        if copper != was {
            let bare = (to - from) as f64 / 2.0 - copper;
            (was, one) = (copper, 1.0 / (copper / covered + bare / along));
        }
        apart += one;
    }
    let mut way = 0.0;
    let span = Span::new(side[0], side[1]);
    let (mut was, mut one) = ((0, 0, 0), 0.0);
    for d in first..last {
        // In halves of dots.
        let long = (2 * d + 2).min(to) - (2 * d).max(from);
        let board = steps.0.count_in(d, &span);
        let copper = if let Some(bits) = steps.1 { bits.count_in(d, &span) } else { 0 };
        if (long, board, copper) != was {
            was = (long, board, copper);
            let (board, copper) = (f64::from(board), f64::from(copper));
            one = long as f64 / 2.0 / (copper * covered + (board - copper) * along);
        }
        way += one;
    }
    (apart + 1.0 / way) / 2.0
}

/// The surroundings of one part.
pub(crate) struct Window<'a, 'b> {
    bed: &'b Bed<'a>,
    cuts: [Vec<usize>; 2],
    /// The number of each cell, row by row. Those outside of the board have none.
    places: Vec<Option<u32>>,
    links: Vec<(u32, u32, f64)>,
    /// The same, ready for any ways to the air.
    web: OnceCell<Web>,
    /// Square millimetres that the air reaches, of each node, as if it were a flat place on the board.
    open: Vec<f64>,
    /// The parts, with all of their surface.
    stands: Vec<(u32, f64)>,
    /// Joules for each degree.
    holds: Vec<f64>,
    /// The cells of each pad with their share of it, and the end of the part on it.
    pads: [(Vec<(u32, f64)>, u32); 2],
    side: Layer,
    grain: Grain,
}

impl<'a, 'b> Window<'a, 'b> {
    pub fn new(bed: &'b Bed<'a>, small: &Small, grain: Grain) -> Window<'a, 'b> {
        let f = &bed.board.footprints[small.part as usize];
        let field = bed.picture.field;
        let ends = small.ends(bed.board);
        let shapes = ends.map(|p| bed.outlines.polygons(Item::Pad(f, p), f.side, 0, Fit::Inside));
        let room = shapes.iter().map(|s| s.bounds()).fold(Rect::EMPTY, Rect::union).grown(500_000);
        let least = ends.iter().map(|p| p.stack.on(f.side).size).map(|s| s.x.min(s.y)).min();
        let step = if least.unwrap_or(0) < 400_000 { grain.step / 2 } else { grain.step };
        let dots = |v: i32, from: i32| (f64::from(v) - f64::from(from)) / f64::from(DOT);
        let across = [dots(room.min.x, field.from.x), dots(room.max.x, field.from.x)].map(f64::round);
        let down = [dots(room.min.y, field.from.y), dots(room.max.y, field.from.y)].map(f64::round);
        let cuts = [Bed::cuts(across, step, grain.grows, field.across), Bed::cuts(down, step, grain.grows, field.down)];
        let mut out = Window {
            bed,
            cuts,
            places: Vec::new(),
            links: Vec::new(),
            web: OnceCell::new(),
            open: Vec::new(),
            stands: Vec::new(),
            holds: Vec::new(),
            pads: Default::default(),
            side: f.side,
            grain,
        };
        // Counts dots as fast as the processor can.
        static LEVEL: OnceLock<fearless_simd::Level> = OnceLock::new();
        let level = *LEVEL.get_or_init(fearless_simd::Level::new);
        fearless_simd::dispatch!(level, _simd => out.count_dots());
        out.barrels(room);
        out.bulks(small.part);
        out.part(small, shapes.map(|s| s.polygons));
        out
    }

    #[inline(always)]
    fn count_dots(&mut self) {
        self.cells();
        // Loops and no iterators with closures: those would be functions of their own, which count as any processor can.
        for floor in 0..self.bed.floors.len() {
            self.along(floor);
        }
    }

    fn width(&self) -> usize {
        self.cuts[0].len().saturating_sub(1)
    }

    fn node(&self, place: u32, floor: usize) -> u32 {
        place * self.bed.floors.len() as u32 + floor as u32
    }

    /// The floor of the outer copper on a side.
    fn outer(&self, side: Layer) -> usize {
        if side == Layer::B_CU { self.bed.floors.len() - 1 } else { 0 }
    }

    fn cell_of(&self, x: usize, y: usize) -> Option<u32> {
        let at = |cuts: &[usize], v: usize| {
            let i = cuts.partition_point(|&c| c <= v);
            (i > 0 && i < cuts.len()).then(|| i - 1)
        };
        self.places[at(&self.cuts[1], y)? * self.width() + at(&self.cuts[0], x)?]
    }

    fn cell_at(&self, p: Pt) -> Option<u32> {
        let (x, y) = place(&self.bed.picture.field, p)?;
        self.cell_of(x, y)
    }

    /// The cells under a shape with the share of each, and how many dots there are.
    fn under(&self, shape: &[Polygon]) -> Vec<(u32, f64)> {
        let mut out: Vec<(u32, f64)> = Vec::new();
        let mut all = 0.0;
        for p in shape {
            self.bed.picture.field.rows(p, |y, from, to| {
                for x in from..to {
                    let Some(cell) = self.cell_of(x, y) else { continue };
                    all += 1.0;
                    match out.iter_mut().rev().take(64).find(|o| o.0 == cell) {
                        Some(o) => o.1 += 1.0,
                        None => out.push((cell, 1.0)),
                    }
                }
            });
        }
        out.iter_mut().for_each(|o| o.1 /= all);
        out
    }

    /// Numbers the cells, and finds what each holds and passes through to the floor below.
    #[inline(always)]
    fn cells(&mut self) {
        let picture = &self.bed.picture;
        let floors = &self.bed.floors;
        let shades = [Layer::F_CU, Layer::B_CU].map(|side| self.shade(side));
        let square = DOT_MM * DOT_MM;
        let mut next = 0;
        for y in self.cuts[1].windows(2) {
            for x in self.cuts[0].windows(2) {
                let count = |bits: &Bits| {
                    let (span, mut all) = (Span::new(x[0], x[1]), 0);
                    for y in y[0]..y[1] {
                        all += bits.count_in(y, &span);
                    }
                    f64::from(all) * square
                };
                let area = count(&picture.board);
                if area == 0.0 {
                    self.places.push(None);
                    continue;
                }
                self.places.push(Some(next));
                let own = next * floors.len() as u32;
                for (i, f) in floors.iter().enumerate() {
                    let copper = f.copper.map_or(0.0, |c| count(&picture.copper[c].1).min(area));
                    self.holds.push(area * f.holds + copper * f.thick * COPPER_HOLDS);
                    let open = |shade: &Bits| (area - count(shade)).max(0.0);
                    let front = if i == 0 { open(&shades[0]) } else { 0.0 };
                    let back = if i + 1 == floors.len() { open(&shades[1]) } else { 0.0 };
                    self.open.push(front + back);
                    if i + 1 < floors.len() {
                        self.links.push((own + i as u32, own + i as u32 + 1, area / f.down));
                    }
                }
                next += 1;
            }
        }
    }

    /// What the parts on a side keep the air from.
    fn shade(&self, side: Layer) -> Bits {
        let field = self.bed.picture.field;
        let room = |i: usize, v: usize| -> i32 {
            [field.from.x, field.from.y][i] + (v as i64 * i64::from(DOT)) as i32
        };
        let first = |i: usize| self.cuts[i].first().copied().unwrap_or(0);
        let last = |i: usize| self.cuts[i].last().copied().unwrap_or(0);
        let own = Rect {
            min: Pt { x: room(0, first(0)), y: room(1, first(1)) },
            max: Pt { x: room(0, last(0)), y: room(1, last(1)) },
        };
        let mut out = Bits::between(field, first(1), last(1));
        for (f, bulk) in self.bed.board.footprints.iter().zip(&self.bed.bulks) {
            let Some(bulk) = bulk.as_ref().filter(|_| f.side == side) else { continue };
            if Rect::of(bulk.corners).touches(&own) {
                out.cover(&Polygon::new(bulk.corners.to_vec()));
            }
        }
        out
    }

    /// Links between neighbours on a floor.
    ///
    /// Copper that runs along helps, copper that ends before the next cell doesn't. Taking all rows
    /// of dots apart gives too little, taking each column of dots as equally warm too much. As in
    /// `ecad-heat` it is the mean of both.
    #[inline(always)]
    fn along(&mut self, floor: usize) {
        let picture = &self.bed.picture;
        let f = self.bed.floors[floor];
        let covered = f.along + COPPER * f.thick;
        let rows = (&picture.board, f.copper.map(|c| &picture.copper[c].1));
        let columns = (&picture.turned.0, f.copper.map(|c| &picture.turned.1[c]));
        let between = |way: &[usize], side: &[usize], lanes: Lines, steps: Lines| between(way, side, lanes, steps, covered, f.along);
        let wide = self.width();
        let mut links = Vec::new();
        for (row, y) in self.cuts[1].windows(2).enumerate() {
            for (column, x) in self.cuts[0].windows(3).enumerate() {
                let at = row * wide + column;
                if let (Some(a), Some(b)) = (self.places[at], self.places[at + 1]) {
                    links.push((self.node(a, floor), self.node(b, floor), between(x, y, rows, columns)));
                }
            }
        }
        for (row, y) in self.cuts[1].windows(3).enumerate() {
            for (column, x) in self.cuts[0].windows(2).enumerate() {
                let at = row * wide + column;
                if let (Some(a), Some(b)) = (self.places[at], self.places[at + wide]) {
                    links.push((self.node(a, floor), self.node(b, floor), between(y, x, columns, rows)));
                }
            }
        }
        self.links.extend(links);
    }

    /// The copper in holes. It joins the layers on which more copper hangs on to it.
    fn barrels(&mut self, near: Rect) {
        let bed = self.bed;
        let copper = &bed.stack.copper;
        let mut links = Vec::new();
        // Only those below the window, in the order that the board has them in.
        let field = bed.picture.field;
        let side = |cut: Option<&usize>| i64::from(field.from.x) + cut.map_or(0, |c| *c as i64) * i64::from(DOT);
        let (from, to) = (side(self.cuts[0].first()), side(self.cuts[0].last()));
        let first = bed.holes.partition_point(|h| i64::from(h.at.x) < from);
        let end = bed.holes.partition_point(|h| i64::from(h.at.x) < to);
        let mut holes: Vec<(u32, u32)> = (first..end.max(first)).filter_map(|i| Some((i as u32, self.cell_at(bed.holes[i].at)?))).collect();
        holes.sort_unstable_by_key(|h| bed.holes[h.0 as usize].place);
        for (i, cell) in holes {
            let Hole { at, reach, layers, passes, .. } = bed.holes[i as usize];
            let is_near = near.contains(at);
            let mut last: Option<usize> = None;
            for (floor, f) in bed.floors.iter().enumerate() {
                let Some(c) = f.copper.filter(|c| layers.contains(copper[*c].layer)) else { continue };
                if !is_near && !hangs_on(&bed.picture.copper[c].1, at, reach) {
                    continue;
                }
                if let Some(last) = last {
                    let length: f64 = bed.floors[last..floor].iter().map(|f| f.high).sum();
                    links.push((self.node(cell, last), self.node(cell, floor), passes / length));
                }
                last = Some(floor);
            }
        }
        self.links.extend(links);
    }

    /// The other parts, which warm up more slowly than the board if they are heavy.
    fn bulks(&mut self, own: u32) {
        let bed = self.bed;
        for (i, (f, bulk)) in bed.board.footprints.iter().zip(&bed.bulks).enumerate() {
            let Some(bulk) = bulk.as_ref().filter(|_| i as u32 != own) else { continue };
            let middle = Rect::of(bulk.corners);
            let middle = Pt { x: middle.min.x.midpoint(middle.max.x), y: middle.min.y.midpoint(middle.max.y) };
            if self.cell_at(middle).is_none() {
                continue;
            }
            let paths = Paths::of(f);
            let node = self.add(bulk.open, bulk.area, bulk.capacity);
            let is_bed = |i: usize| paths.bed.as_ref().is_some_and(|b| b.1.contains(&i));
            let on: Vec<(usize, &Pad)> =
                f.pads.iter().enumerate().filter(|(_, p)| p.layers.contains(f.side)).collect();
            let leads = on.iter().filter(|p| !is_bed(p.0)).count() as f64;
            for (i, p) in on {
                let ways = match &paths.bed {
                    Some((way, pads)) if is_bed(i) => way * pads.len() as f64,
                    _ => paths.leads * leads,
                };
                // Large pads lie on many cells.
                let size = p.stack.on(f.side).size;
                for (x, y) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
                    let at = Pt { x: size.x / 3 * x, y: size.y / 3 * y }.rotated(p.angle) + p.position;
                    if let Some(cell) = self.cell_at(at) {
                        let to = self.node(cell, self.outer(f.side));
                        self.links.push((node, to, 1.0 / ways / 9.0));
                    }
                }
            }
        }
    }

    /// A part that stands out into the air by so much, over so much of the board.
    fn add(&mut self, open: f64, over: f64, holds: f64) -> u32 {
        self.stands.push((self.open.len() as u32, open + over));
        self.open.push(open);
        self.holds.push(holds);
        self.open.len() as u32 - 1
    }

    /// The part itself: an end on each pad, and the body between them.
    fn part(&mut self, small: &Small, shapes: [Vec<Polygon>; 2]) {
        let board = self.bed.board;
        let f = &board.footprints[small.part as usize];
        let [long, wide, metal] = small.size.sides();
        let high = small.size.height(small.made);
        let (passes, holds) = match small.made {
            Made::Alumina => (18e-3, 3.8e-3),
            Made::Ceramic => (4e-3, 3.0e-3),
            Made::Plastic => (0.6e-3, 2.0e-3),
        };
        let open = long * wide + 2.0 * high * (long + wide);
        let ends = small.ends(board);
        let floor = self.outer(f.side);
        let [a, b] = ends.map(|p| p.position.vec());
        let (middle, way) = ((a + b).scaled(0.5), b - a);
        let way = way.scaled(1.0 / way.length());
        let nodes = [0, 1].map(|i| {
            let node = self.add(open / 2.0, long * wide / 2.0, holds * long * wide * high / 2.0);
            let out = way.scaled(if i == 0 { -1e6 } else { 1e6 });
            let aside = ecad_geom::Vec2::new(-way.y, way.x).scaled(wide / 2.0 * 1e6);
            let corner = |far: f64, side: f64| (middle + out.scaled(far) + aside.scaled(side)).round();
            let (inner, outer) = (long / 2.0 - metal, long / 2.0);
            let end = [corner(inner, -1.0), corner(outer, -1.0), corner(outer, 1.0), corner(inner, 1.0)];
            let mut under = self.under(&[Polygon::new(end.to_vec())]);
            if under.is_empty() {
                under = self.under(&shapes[i]);
            }
            for (cell, share) in under {
                let to = self.node(cell, floor);
                self.links.push((node, to, PASTE * wide * metal / PRINTED * share));
            }
            let paste = crate::paste::over(board, f, ends[i]);
            let own = self.under(&shapes[i]);
            for &(cell, share) in &own {
                let at = self.node(cell, floor) as usize;
                self.holds[at] += paste * PRINTED * PASTE_HOLDS * share;
            }
            self.pads[i] = (own, node);
            node
        });
        self.links.push((nodes[0], nodes[1], passes * wide * high / (long - metal)));
    }

    pub fn ends(&self, oven: &Oven) -> Ends {
        // The air is as hot as it has to be for the board here to follow the ramp as a whole. So
        // only what differs from that is left to be found. One step takes all of the way from the
        // soaking on: it is right for what follows at once and for what is much too slow, and at
        // most a fifth off between these.
        let mut gives: Vec<f64> = self.open.iter().map(|o| o * oven.gives * 1e-6).collect();
        for &(node, surface) in &self.stands {
            gives[node as usize] = self.open[node as usize] * oven.gives_to(surface) * 1e-6;
        }
        let seconds = (oven.melts - oven.soak) / oven.ramp / STEPS as f64;
        let each = self.bed.each(oven);
        let both = || gives.iter().zip(&self.holds);
        let watts: Vec<f64> = both().map(|(gives, holds)| gives * each - holds * oven.ramp).collect();
        let ground = both().map(|(gives, holds)| gives + holds / seconds).collect();
        let web = self.web.get_or_init(|| Web::new(watts.len(), &self.links, vec![0.0; watts.len()]));
        let solver = Solver::new(web.with_ground(ground));
        let mut lead = vec![0.0; watts.len()];
        for _ in 0..STEPS {
            let kept = lead.iter().zip(&self.holds).map(|(l, holds)| l * holds / seconds);
            let now: Vec<f64> = watts.iter().zip(kept).map(|(w, k)| w + k).collect();
            lead = solver.solve_until(lead, &now, self.grain.good);
        }
        let side = |i: usize| -> f64 {
            let (cells, end) = &self.pads[i];
            let outer = self.outer(self.side);
            let pad: f64 = cells.iter().map(|(c, share)| lead[self.node(*c, outer) as usize] * share).sum();
            (pad + lead[*end as usize]) / 2.0
        };
        Ends { lead: [side(0), side(1)] }
    }
}

/// Whether other copper goes on from a round piece of copper: a track, spokes or an area.
fn hangs_on(copper: &Bits, at: Pt, radius: f64) -> bool {
    let reach = (radius + 1.6 * DOT_MM) * 1e6;
    let ways = (0..24).map(|i| (f64::from(i) * std::f64::consts::TAU / 24.0).sin_cos());
    ways.filter(|(s, c)| copper.at(at + Pt { x: (reach * c) as i32, y: (reach * s) as i32 })).count() > 0
}

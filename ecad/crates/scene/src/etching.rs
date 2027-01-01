//! One side of a board as it is printed for etching at home.

use crate::page::put_text;
use crate::sink::{Memory, Sink};
use crate::{Bar, Item, MARKS, Scene, Sheet, Source, Surface, TABLE};
use ecad_board::{HAlign, Layer, LayerSet, NetId, VAlign};
use ecad_geom::{Nm, Pt, Rect, Vec2};

const fn mm(v: f64) -> Nm {
    (v * 1e6) as Nm
}

/// How far what is beside the board stays away from it, how high letters are, and how long the line for measuring.
const AWAY: Nm = mm(4.0);
const LETTER: Nm = mm(2.5);
const MEASURE: Nm = mm(50.0);
/// How far the dark ground of a negative goes beyond the board.
const GROUND: Nm = mm(9.0);

/// The copper of one outer side with everything beside the board that helps at home: crosses at the corners, where two
/// prints lie on each other, a line to measure if the printer kept the size, and which side it is. That stands so that
/// it can be read on the copper. `mark` is how wide the white point in each hole is, for the tip of the drill; without
/// it holes have their size. [`TABLE`] is a dark ground below all of it, [`MARKS`] is what is drawn beside.
pub fn build_etching(board: &Scene, side: Layer, mark: Option<Nm>) -> Scene {
    let edge = board.sheet(Surface::Layer(Layer::EDGE));
    let all = edge.map_or(board.bounds, |e| e.vertices.iter().fold(e.bars.iter().fold(Rect::EMPTY, |r, b| r.union(b.bounds())), |mut r, v| {
        r.add(Pt { x: v.at[0], y: v.at[1] });
        r
    }));
    let mut sink = Sink::new();
    sink.begin(Source::Frame(0), NetId(0));
    let Rect { min, max } = all;
    let (low, high) = (Pt { x: min.x - GROUND, y: min.y - GROUND }, Pt { x: max.x.max(min.x + MEASURE) + GROUND, y: max.y + GROUND + mm(4.0) });
    sink.polygon(TABLE, vec![low, Pt { x: high.x, y: low.y }, high, Pt { x: low.x, y: high.y }]);
    let pen = f64::from(mm(0.15));
    for c in [min, max, Pt { x: min.x, y: max.y }, Pt { x: max.x, y: min.y }] {
        let out = |v: Nm, low: Nm| if v == low { v - AWAY } else { v + AWAY };
        let (x, y) = (f64::from(out(c.x, min.x)), f64::from(out(c.y, min.y)));
        let half = f64::from(mm(2.0));
        sink.line(MARKS, Vec2::new(x - half, y), Vec2::new(x + half, y), pen);
        sink.line(MARKS, Vec2::new(x, y - half), Vec2::new(x, y + half), pen);
    }
    // Below the crosses, as it is longer than some boards.
    let (y, start) = (f64::from(max.y + AWAY + mm(3.5)), f64::from(min.x));
    let end = start + f64::from(MEASURE);
    sink.line(MARKS, Vec2::new(start, y), Vec2::new(end, y), pen);
    for x in [start, end] {
        let half = f64::from(mm(1.0));
        sink.line(MARKS, Vec2::new(x, y - half), Vec2::new(x, y + half), pen);
    }
    // A hole without copper around it has to be seen too.
    let bare = board.sheet(Surface::BareHoles).into_iter().flat_map(|s| &s.bars).filter(|_| mark.is_some());
    for b in bare {
        let (a, c) = ends(b);
        let wide = f64::from(mm(0.4)) + 2.0 * f64::from(mark.unwrap_or(0));
        sink.line(MARKS, a, c, wide.min(2.0 * f64::from(b.radius)));
    }
    let word = if side == Layer::F_CU { "Front" } else { "Back" };
    let size = Pt { x: LETTER, y: LETTER };
    let line = |text, at, h_align| crate::page::Line {
        text,
        at,
        angle: 0.0,
        h_align,
        v_align: VAlign::Center,
        size,
        pen: ecad_text::pen_width(size, None, false),
        italic: false,
        spacing: 1.0,
    };
    let middle = |a: Nm, b: Nm| ((i64::from(a) + i64::from(b)) / 2) as Nm;
    let (name_at, size_at) = (Pt { x: middle(min.x, max.x), y: min.y - AWAY }, Pt { x: min.x + MEASURE / 2, y: max.y + AWAY + mm(6.1) });
    let put = |text, at: Pt| -> Vec<Bar> {
        let mut sink = Sink::new();
        sink.begin(Source::Frame(1), NetId(0));
        put_text(&mut sink, None, MARKS, &line(text, at, HAlign::Center), 0);
        let drawn = Sink::finish(vec![sink], LayerSet::EMPTY, &mut Memory::default());
        let bars = drawn.sheets.into_iter().flat_map(|s| s.bars);
        // The front is printed mirrored and comes out right. The back is printed as seen from the front.
        let turn = |b: Bar| if side == Layer::F_CU { b } else { Bar { center: [2 * at.x - b.center[0], b.center[1]], along: [-b.along[0], b.along[1]], ..b } };
        bars.map(turn).collect()
    };
    let names: Vec<Bar> = [put(word, name_at), put("50 mm", size_at)].concat();

    let mut scene = Sink::finish(vec![sink], LayerSet::EMPTY, &mut Memory::default());
    let item = scene.items.len() as u32;
    scene.items.push(Item { source: Source::Frame(item), net: NetId(0) });
    let own = |b: &Bar| Bar { item, ..*b };
    if let Some(s) = scene.sheets.iter_mut().find(|s| s.surface == MARKS) {
        s.bars.extend(names.iter().map(own));
    }
    let taken = [Surface::Layer(side), Surface::PlatedHoles, Surface::BareHoles, Surface::Layer(Layer::EDGE)];
    for from in taken.into_iter().filter_map(|s| board.sheet(s)) {
        let is_hole = matches!(from.surface, Surface::PlatedHoles | Surface::BareHoles);
        let small = |b: &Bar| match mark {
            Some(mark) if is_hole => smaller(b, mark),
            _ => *b,
        };
        scene.sheets.push(Sheet {
            surface: from.surface,
            bars: from.bars.iter().map(|b| own(&small(b))).collect(),
            vertices: from.vertices.iter().map(|v| crate::Vertex { item, ..*v }).collect(),
            indices: from.indices.clone(),
        });
    }
    scene
}

/// The middles of the two round ends of a hole.
fn ends(b: &Bar) -> (Vec2, Vec2) {
    let along = Vec2::new(f64::from(b.along[0]), f64::from(b.along[1]));
    let (long, c) = (along.length(), Vec2::new(f64::from(b.center[0]), f64::from(b.center[1])));
    let part = if long > 0.0 { (long - f64::from(b.across)).max(0.0) / long } else { 1.0 };
    let way = Vec2::new(along.x * part, along.y * part);
    (c - way, c + way)
}

/// The same hole or slot, only `wide`.
fn smaller(b: &Bar, wide: Nm) -> Bar {
    let half = (wide as f32 / 2.0).min(b.across);
    let long = b.along[0].hypot(b.along[1]);
    let to = (long - b.across).max(0.0) + half;
    let along = if long > 0.0 { b.along.map(|v| v / long * to) } else { [half, 0.0] };
    Bar { along, across: half, radius: half, ..*b }
}

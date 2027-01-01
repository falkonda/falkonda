//! All sheets beside each other as one room, so that a part can go from one to another. What lies between them is an obstacle. A hole of a
//! part that is large enough for others is a small sheet of its own, which costs nothing.
use crate::ring::{Ring, turned};
use jagua_rs::collision_detection::CDEConfig;
use jagua_rs::entities::{Container, InferiorQualityZone, Item};
use jagua_rs::geometry::fail_fast::SPSurrogateConfig;
use jagua_rs::geometry::geo_enums::RotationRange;
use jagua_rs::geometry::geo_traits::{DistanceTo, Transformable as _};
use jagua_rs::geometry::primitives::{Point, Rect, SPolygon};
use jagua_rs::geometry::shape_modification::{ShapeModifyConfig, ShapeModifyMode};
use jagua_rs::geometry::{AllowedOrientations, DTransformation, OriginalShape};
use kern_math::Vec2;
use std::sync::Arc;

pub const SURE: SPSurrogateConfig = SPSurrogateConfig { n_pole_limits: [(64, 0.0), (16, 0.8), (8, 0.9)], ff_pole_area_ratio: 0.5 };

pub fn poly(l: &[Vec2]) -> Option<SPolygon> { SPolygon::new(l.iter().map(|p| Point(p.x as f32, p.y as f32)).collect()).ok() }

/// A part for the search: a little larger than it is, with its middle at 0, 0.
pub struct Thing { pub item: Arc<Item>, pub mid: Vec2, /** Turned by so much before the search turns it. */ pub lean: f64 }
/// `ring` is the line around it with half of the gap already.
pub fn thing(idx: usize, ring: &Ring, tol: f64, turns: RotationRange, over: bool, lean: f64) -> Option<Thing> {
    let l: Vec<Vec2> = ring.points(tol, 1).into_iter().map(|p| turned(p, lean)).collect();
    let mid = crate::ring::Box2::of(l.iter().copied()).mid();
    let shape = poly(&l.iter().map(|p| *p - mid).collect::<Vec<_>>())?;
    let how = ShapeModifyConfig { offset: None, simplify_tolerance: Some(0.001), narrow_concavity_cutoff: Some((0.01, 0.01)) };
    let own = OriginalShape { shape, pre_transform: DTransformation::empty(), modify_mode: ShapeModifyMode::Inflate, modify_config: how };
    let ways = AllowedOrientations::new(turns, if over { vec![0.0] } else { vec![] }).ok()?;
    Some(Thing { item: Arc::new(Item::new(idx, idx as u64, own, ways, None, SURE).ok()?), mid, lean })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind { /** Which of the sheets. */ Sheet(usize), /** The part, its hole, and which copy of the part. */ Hole { part: usize, hole: usize, nth: usize } }
/// A room for parts. `rim` is the line around it, seen from its corner, if it is no rectangle.
#[derive(Clone, Debug)]
pub struct Room { pub kind: Kind, pub w: f32, pub h: f32, pub rim: Option<Arc<SPolygon>> }
/// The same with its place among all.
#[derive(Clone)]
pub struct Cell { pub room: Room, pub at: (f32, f32) }
impl Cell { pub fn rect(&self) -> Rect { Rect { x_min: self.at.0, y_min: self.at.1, x_max: self.at.0 + self.room.w, y_max: self.at.1 + self.room.h } } }

pub struct World { pub cells: Vec<Cell>, pub container: Container, block: Option<Arc<Block>> }

/// What lies in a rectangle around a hole, as one line: around the rectangle, in along a narrow slit, around the hole and out again.
fn frame(rim: &[Vec2], w: f64, h: f64) -> Vec<Vec2> {
    // the hole from its rightmost place on, clockwise
    let mut l = rim.to_vec();
    if Ring::corners(&l).area() > 0.0 { l.reverse(); }
    let k = (0..l.len()).max_by(|a, b| l[*a].x.total_cmp(&l[*b].x)).unwrap_or(0);
    l.rotate_left(k);
    let m = 0.02 * w.max(h);
    let slit = 0.002 * w.max(h);
    let p = l[0];
    let mut out = vec![Vec2::new(w + m, p.y + slit), Vec2::new(w + m, h + m), Vec2::new(-m, h + m), Vec2::new(-m, -m), Vec2::new(w + m, -m), Vec2::new(w + m, p.y - slit)];
    // the slit is cut into the first corner of the hole
    let (n, q) = (l[1 % l.len()], l[l.len() - 1]);
    let cut = |to: Vec2| { let d = to - p; p + d * (slit / d.norm().max(1e-9)).min(0.45) };
    out.push(cut(n));
    out.extend(&l[1..]);
    out.push(cut(q));
    out
}

/// Rooms beside each other in rows, and the rectangles between them.
struct Rows { cells: Vec<Cell>, w: f32, h: f32, between: Vec<Rect> }
fn rows(rooms: &[Room]) -> Rows {
    // about as wide as all are deep; the last one stays the last
    let all: f32 = rooms.iter().map(|r| r.w * r.h).sum();
    let widest = rooms.iter().map(|r| r.w).fold(0.0, f32::max);
    let gap = 0.03 * rooms.iter().map(|r| r.w.min(r.h)).fold(0.0, f32::max);
    let wide = if rooms.len() == 1 { widest } else { widest.max(all.sqrt() * 1.1) };
    // the rim of a hole reaches a little beyond its box
    let rim = |r: &Room| if r.rim.is_some() { 0.04 * r.w.max(r.h) } else { 0.0 };
    let (mut cells, mut rows): (Vec<Cell>, Vec<(f32, f32, usize)>) = (vec![], vec![]);
    let (mut x, mut y, mut deep, mut from) = (0.0f32, 0.0f32, 0.0f32, 0);
    for room in rooms {
        let own = rim(room);
        if x > 0.0 && x + room.w + own > wide { rows.push((y, deep, from)); y += deep + gap; (x, deep, from) = (0.0, 0.0, cells.len()); }
        let at = (x + own, y + own);
        x += room.w + 2.0 * own + gap;
        deep = deep.max(room.h + 2.0 * own);
        cells.push(Cell { room: room.clone(), at });
    }
    rows.push((y, deep, from));
    let w = cells.iter().map(|c| c.at.0 + c.room.w + rim(&c.room)).fold(0.0, f32::max);
    let mut between = vec![];
    let mut put = |x0: f32, y0: f32, x1: f32, y1: f32| if x1 - x0 > 1e-3 && y1 - y0 > 1e-3 && let Ok(r) = Rect::try_new(x0, y0, x1, y1) { between.push(r); };
    for (i, (y, deep, from)) in rows.iter().enumerate() {
        let to = rows.get(i + 1).map_or(cells.len(), |r| r.2);
        for k in *from..to {
            let r = cells[k].rect();
            put(r.x_max, *y, if k + 1 < to { cells[k + 1].at.0 } else { w }, y + deep);
            put(if k == *from { 0.0 } else { r.x_min }, r.y_max, r.x_max, y + deep);
            put(if k == *from { 0.0 } else { r.x_min }, *y, r.x_max, r.y_min);
        }
        if i + 1 < rows.len() { put(0.0, y + deep, w, rows[i + 1].0); }
    }
    Rows { cells, w, h: y + deep, between }
}
/// All holes as one block, which stays the same while the sheets become shorter: their lines take a while to prepare.
pub struct Block { rows: Rows, zone: InferiorQualityZone, rims: Vec<SPolygon> }
fn own(shape: SPolygon, m: ShapeModifyMode) -> OriginalShape { OriginalShape { shape, pre_transform: DTransformation::empty(), modify_mode: m, modify_config: ShapeModifyConfig::default() } }
fn zone(quality: usize, l: Vec<SPolygon>) -> Option<InferiorQualityZone> { InferiorQualityZone::new(quality, l.into_iter().map(|s| own(s, ShapeModifyMode::Inflate)).collect(), SPSurrogateConfig { n_pole_limits: [(1, 0.0); 3], ff_pole_area_ratio: 0.5 }).ok() }
/// The line of a hole as an obstacle around it, seen from the corner of its box.
pub fn rim(l: &[Vec2], w: f64, h: f64) -> Option<SPolygon> {
    let mut p = poly(&frame(l, w, h))?;
    p.generate_surrogate(SPSurrogateConfig { n_pole_limits: [(24, 0.0), (12, 0.8), (6, 0.9)], ff_pole_area_ratio: 0.5 }).ok()?;
    Some(p)
}
impl Block {
    pub fn new(rooms: &[Room]) -> Option<Self> {
        let rows = rows(rooms);
        let rims: Vec<SPolygon> = rows.cells.iter().filter_map(|c| Some(c.room.rim.as_ref()?.transform_clone(&DTransformation::new(0.0, c.at).compose()))).collect();
        // the lines first, so that their numbers are those of `rims`
        let all = rims.iter().cloned().chain(rows.between.iter().filter_map(|r| SPolygon::try_from(*r).ok())).collect();
        Some(Self { zone: zone(1, all)?, rows, rims })
    }
}

impl World {
    /// `rooms` are the holes of the block first, then the sheets.
    pub fn new(rooms: &[Room], block: Option<Arc<Block>>) -> Option<Self> {
        let n = block.as_ref().map_or(0, |b| b.rows.cells.len());
        let (mut cells, mut rects): (Vec<Cell>, Vec<Rect>) = block.as_ref().map_or((vec![], vec![]), |b| (b.rows.cells.clone(), vec![]));
        let (mut w, mut h) = block.as_ref().map_or((0.0, 0.0), |b| (b.rows.w, b.rows.h));
        if rooms.len() > n {
            let r = rows(&rooms[n..]);
            let up = if n > 0 { h + 0.03 * r.h } else { 0.0 };
            let wide = w.max(r.w);
            let mut put = |x0: f32, y0: f32, x1: f32, y1: f32| if x1 - x0 > 1e-3 && y1 - y0 > 1e-3 && let Ok(r) = Rect::try_new(x0, y0, x1, y1) { rects.push(r); };
            if n > 0 { put(w, 0.0, wide, h); put(0.0, h, wide, up); }
            put(r.w, up, wide, up + r.h);
            rects.extend(r.between.iter().map(|r| Rect { y_min: r.y_min + up, y_max: r.y_max + up, ..*r }));
            cells.extend(r.cells.into_iter().map(|c| Cell { at: (c.at.0, c.at.1 + up), ..c }));
            (w, h) = (wide, up + r.h);
        }
        let mut zones = vec![];
        if !rects.is_empty() { zones.push(zone(0, rects.into_iter().filter_map(|r| SPolygon::try_from(r).ok()).collect())?); }
        if let Some(b) = &block { zones.push(b.zone.clone()); }
        let outer = SPolygon::try_from(Rect::try_new(0.0, 0.0, w, h).ok()?).ok()?;
        let container = Container::new(own(outer, ShapeModifyMode::Deflate), zones, CDEConfig { item_surrogate_config: SURE }).ok()?;
        Some(Self { cells, container, block })
    }
    /// The room a shape is in, or nearest to.
    pub fn cell_of(&self, b: Rect) -> usize { (0..self.cells.len()).min_by(|a, c| out_of(b, self.cells[*a].rect()).total_cmp(&out_of(b, self.cells[*c].rect()))).unwrap_or(0) }
    /// How bad it is that a shape lies on the border of a room.
    pub fn outside(&self, b: Rect) -> f32 { self.cells.iter().map(|c| out_of(b, c.rect())).fold(f32::INFINITY, f32::min) + 1e-4 * b.area() }
    pub fn rim(&self, idx: usize) -> Option<&SPolygon> { self.block.as_ref()?.rims.get(idx) }
}
/// How much of a box lies outside of another; if all of it, more with the distance.
fn out_of(b: Rect, c: Rect) -> f32 { match Rect::intersection(b, c) { Some(r) => b.area() - r.area(), None => b.area() + b.centroid().distance_to(&c.centroid()) } }

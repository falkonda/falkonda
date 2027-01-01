//! What a file for the factory shows: shapes in the order in which they are drawn.
//!
//! Lengths are nanometres and y goes down, as on our boards. The files have it the other way round.

use ecad_say::{Said, say};
use ecad_geom::{Angle, Arc as Curve, Chain, Geometry, Nm, Pt, Rect, Vec2, pt, round};
use ecad_import::board::{Copper, Layer, PadShape};
use ecad_import::outline::{solid, stroke};
use ecad_poly::{PolySet, Polygon, Ring};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

/// How far curves may be off once they are straight lines.
pub const ERROR: f64 = 1_000.0;

/// One picture: a layer of a board.
#[derive(Clone, Debug, Default)]
pub struct Plot {
    pub objects: Vec<Object>,
    /// What the file says it is for, such as `Copper,L1,Top`.
    pub function: Option<String>,
    /// It shows what is missing instead of what is there.
    pub negative: bool,
    /// The first remarks in it.
    pub remarks: Vec<String>,
    /// The program that wrote it.
    pub program: Option<String>,
    pub parts: BTreeMap<Arc<str>, Part>,
    /// What was not understood, in words.
    pub faults: Vec<Said>,
}

/// What the files know about a part.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Part {
    pub value: String,
    pub package: String,
    pub order_number: String,
    pub maker: String,
    pub at: Option<Pt>,
    pub turn: Option<f64>,
    pub back: Option<bool>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Object {
    pub what: What,
    /// Otherwise it takes away what lies under it.
    pub dark: bool,
    pub tag: Tag,
}

/// What an object is for and whom it belongs to.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Tag {
    /// Such as `ViaPad`.
    pub function: Option<Arc<str>>,
    /// Empty if it is on none, `None` if the file does not say.
    pub net: Option<Arc<str>>,
    /// The part and the number of the pad.
    pub pad: Option<(Arc<str>, Arc<str>)>,
    /// The name of the pin.
    pub pin: Option<Arc<str>>,
    pub part: Option<Arc<str>>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum What {
    Flash(Pt, Arc<Stamp>),
    /// Drawn with a round pen.
    Line(Nm, Path),
    /// Filled.
    Area(Path),
    /// Filled, and with holes in it.
    Shape(Arc<PolySet>),
}

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Path {
    pub start: Pt,
    pub steps: Vec<Step>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Step {
    pub to: Pt,
    /// The middle of the circle, and whether it goes clockwise as one sees it.
    pub arc: Option<(Vec2, bool)>,
}

/// A shape that is printed as a whole.
#[derive(Debug)]
pub struct Stamp {
    pub shape: Shape,
    area: OnceLock<PolySet>,
}

/// Around 0, 0. Turns go counter-clockwise in degrees.
#[derive(Clone, PartialEq, Debug)]
pub enum Shape {
    Circle(Nm),
    Rect(Pt, f64),
    Oval(Pt, f64),
    RoundRect(Pt, Nm, f64),
    Free(PolySet),
}

impl PartialEq for Stamp {
    fn eq(&self, other: &Stamp) -> bool {
        self.shape == other.shape
    }
}

impl Stamp {
    pub fn new(shape: Shape) -> Arc<Stamp> {
        Arc::new(Stamp { shape, area: OnceLock::new() })
    }

    pub fn area(&self) -> &PolySet {
        self.area.get_or_init(|| self.shape.area())
    }
}

/// How something is turned, mirrored and scaled before it is drawn. Mirroring comes first.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Motion {
    pub mirror_x: bool,
    pub mirror_y: bool,
    pub turn: f64,
    pub scale: f64,
}

impl Default for Motion {
    fn default() -> Motion {
        Motion { mirror_x: false, mirror_y: false, turn: 0.0, scale: 1.0 }
    }
}

impl Motion {
    pub fn is_none(&self) -> bool {
        *self == Motion::default()
    }

    pub fn is_mirrored(&self) -> bool {
        self.mirror_x != self.mirror_y
    }

    pub fn apply(&self, v: Vec2) -> Vec2 {
        let v = Vec2::new(if self.mirror_x { -v.x } else { v.x }, if self.mirror_y { -v.y } else { v.y });
        v.scaled(self.scale).rotated(Angle(self.turn))
    }

    pub fn point(&self, p: Pt) -> Pt {
        if self.is_none() { p } else { self.apply(p.vec()).round() }
    }

    fn length(&self, v: Nm) -> Nm {
        if self.scale == 1.0 { v } else { round(f64::from(v) * self.scale) }
    }

    fn size(&self, p: Pt) -> Pt {
        pt(self.length(p.x), self.length(p.y))
    }

    fn turned(&self, turn: f64) -> f64 {
        let own = if self.is_mirrored() { -turn } else { turn };
        (own + self.turn).rem_euclid(360.0)
    }
}

impl Shape {
    pub fn moved(&self, m: &Motion) -> Shape {
        match self {
            Shape::Circle(d) => Shape::Circle(m.length(*d)),
            Shape::Rect(p, t) => Shape::Rect(m.size(*p), m.turned(*t)),
            Shape::Oval(p, t) => Shape::Oval(m.size(*p), m.turned(*t)),
            Shape::RoundRect(p, r, t) => Shape::RoundRect(m.size(*p), m.length(*r), m.turned(*t)),
            Shape::Free(set) => {
                let mut set = set.clone();
                set.map(|p| m.point(p));
                Shape::Free(set)
            }
        }
    }

    /// As the copper of a pad, with the turn it needs. A free shape is a drawing on this layer.
    pub fn copper(&self, layer: Layer) -> (Copper, f64) {
        let own = |shape, size, turn| (Copper { shape, size, offset: Pt::default() }, turn);
        match self {
            Shape::Circle(d) => own(PadShape::Circle, pt(*d, *d), 0.0),
            Shape::Rect(p, t) => own(PadShape::Rect, *p, *t),
            Shape::Oval(p, t) => own(PadShape::Oval, *p, *t),
            Shape::RoundRect(p, r, t) => {
                let radius = (f64::from(*r) / f64::from(p.x.min(p.y).max(1))).min(0.5);
                own(PadShape::RoundRect { radius }, *p, *t)
            }
            Shape::Free(set) => {
                let shapes = set.polygons.iter().flat_map(|p| solid(p, layer)).collect();
                own(PadShape::Custom { round_anchor: true, shapes }, pt(1_000, 1_000), 0.0)
            }
        }
    }

    fn area(&self) -> PolySet {
        match self {
            Shape::Free(set) => set.clone(),
            Shape::Circle(d) if *d <= 0 => PolySet::new(),
            Shape::Rect(p, _) | Shape::Oval(p, _) | Shape::RoundRect(p, ..) if p.x <= 0 || p.y <= 0 => PolySet::new(),
            _ => {
                let (copper, turn) = self.copper(Layer::F_CU);
                copper.area(Pt::default(), Angle(turn))
            }
        }
    }

    /// The largest size across.
    pub fn width(&self) -> Nm {
        match self {
            Shape::Circle(d) => *d,
            Shape::Rect(p, _) | Shape::Oval(p, _) | Shape::RoundRect(p, ..) => p.x.max(p.y),
            Shape::Free(set) => {
                let b = set.bounds();
                (b.max.x.saturating_sub(b.min.x)).max(b.max.y.saturating_sub(b.min.y))
            }
        }
    }
}

/// The middle of an arc's way.
pub fn halfway(from: Pt, to: Pt, center: Vec2, clockwise: bool) -> Pt {
    let (a, b) = (from.vec() - center, to.vec() - center);
    // Angles as one sees them, counter-clockwise.
    let angle = |v: Vec2| (-v.y).atan2(v.x);
    let turn = std::f64::consts::TAU;
    let way = if clockwise { angle(a) - angle(b) } else { angle(b) - angle(a) }.rem_euclid(turn);
    let way = if from == to { turn } else { way } / 2.0;
    let middle = angle(a) + if clockwise { -way } else { way };
    let r = (a.length() + b.length()) / 2.0;
    (center + Vec2::new(r * middle.cos(), -r * middle.sin())).round()
}

impl Path {
    /// Each piece of it: a line, or an arc through its middle.
    pub fn pieces(&self) -> impl Iterator<Item = (Pt, Option<Pt>, Pt)> + '_ {
        let mut from = self.start;
        self.steps.iter().map(move |s| {
            let start = std::mem::replace(&mut from, s.to);
            let mid = s.arc.map(|(c, clockwise)| halfway(start, s.to, c, clockwise));
            (start, mid.filter(|m| *m != start && *m != s.to), s.to)
        })
    }

    pub fn end(&self) -> Pt {
        self.steps.last().map_or(self.start, |s| s.to)
    }

    /// With all corners, the first one again at the end.
    pub fn chain(&self) -> Chain {
        let mut out = Chain::from_points(vec![self.start]);
        for (start, mid, end) in self.pieces() {
            match mid {
                Some(mid) => out.push_arc(Curve { start, mid, end }),
                None if start != end => out.push(end),
                None => {}
            }
        }
        if out.points().last() != Some(&self.start) {
            out.push(self.start);
        }
        out
    }

    pub fn ring(&self) -> Ring {
        let mut out = self.chain().flat(ERROR);
        while out.len() > 1 && out.first() == out.last() {
            out.pop();
        }
        out.dedup();
        out
    }

    /// The other way round.
    pub fn reversed(&self) -> Path {
        let mut from = self.start;
        let mut steps: Vec<Step> = Vec::with_capacity(self.steps.len());
        for s in &self.steps {
            steps.push(Step { to: from, arc: s.arc.map(|(c, clockwise)| (c, !clockwise)) });
            from = s.to;
        }
        steps.reverse();
        Path { start: from, steps }
    }

    pub fn moved(&self, m: &Motion, by: Pt) -> Path {
        let at = |p: Pt| m.point(p) + by;
        let step = |s: &Step| Step {
            to: at(s.to),
            arc: s.arc.map(|(c, clockwise)| (m.apply(c) + by.vec(), clockwise != m.is_mirrored())),
        };
        Path { start: at(self.start), steps: self.steps.iter().map(step).collect() }
    }

    pub fn bounds(&self) -> Rect {
        self.chain().bounds()
    }
}

/// What a piece of a path looks like as a drawing.
pub fn geometry(start: Pt, mid: Option<Pt>, end: Pt) -> Geometry {
    match mid {
        Some(mid) if start == end => {
            let center = pt(((i64::from(start.x) + i64::from(mid.x)) / 2) as Nm, ((i64::from(start.y) + i64::from(mid.y)) / 2) as Nm);
            Geometry::Circle { center, radius: round(center.distance(start)) }
        }
        Some(mid) => Geometry::Arc(Curve { start, mid, end }),
        None => Geometry::Line(start, end),
    }
}

impl What {
    pub fn area(&self) -> PolySet {
        match self {
            What::Flash(at, stamp) => {
                let mut area = stamp.area().clone();
                area.shift(*at);
                area
            }
            What::Line(width, _) if *width <= 0 => PolySet::new(),
            What::Line(width, path) => {
                let mut out = PolySet::new();
                if path.steps.is_empty() {
                    return stroke(&Geometry::Line(path.start, path.start), *width);
                }
                for (a, mid, b) in path.pieces() {
                    out.append(stroke(&geometry(a, mid, b), *width));
                }
                out
            }
            What::Area(path) => {
                let ring = path.ring();
                if ring.len() < 3 { PolySet::new() } else { PolySet::from(Polygon::new(ring)) }
            }
            What::Shape(set) => (**set).clone(),
        }
    }

    /// Around it, without looking at it closely.
    pub fn bounds(&self) -> Rect {
        let grown = |r: Rect, by: Nm| {
            let by = pt(by, by);
            Rect { min: r.min - by, max: r.max + by }
        };
        match self {
            What::Flash(at, stamp) => match &stamp.shape {
                Shape::Free(set) => {
                    let b = set.bounds();
                    Rect { min: b.min + *at, max: b.max + *at }
                }
                s => grown(Rect::of([*at]), round(f64::from(s.width()) * 0.7072)),
            },
            What::Line(width, path) => grown(path.bounds(), width / 2 + 1),
            What::Area(path) => path.bounds(),
            What::Shape(set) => set.bounds(),
        }
    }

    pub fn moved(&self, m: &Motion, by: Pt) -> What {
        match self {
            What::Flash(at, stamp) => {
                let stamp = if m.is_none() { stamp.clone() } else { Stamp::new(stamp.shape.moved(m)) };
                What::Flash(m.point(*at) + by, stamp)
            }
            What::Line(width, path) => What::Line(m.length(*width), path.moved(m, by)),
            What::Area(path) => What::Area(path.moved(m, by)),
            What::Shape(set) => {
                let mut set = (**set).clone();
                set.map(|p| m.point(p) + by);
                What::Shape(Arc::new(set))
            }
        }
    }
}

pub fn overlap(a: &Rect, b: &Rect) -> bool {
    a.min.x <= b.max.x && b.min.x <= a.max.x && a.min.y <= b.max.y && b.min.y <= a.max.y
}

impl Plot {
    pub fn bounds(&self) -> Option<Rect> {
        self.objects.iter().filter(|o| o.dark).map(|o| o.what.bounds()).reduce(|a, b| a.union(b))
    }

    /// The same picture without anything that takes away: what is cut is an area then.
    pub fn flattened(self) -> Plot {
        if self.objects.iter().all(|o| o.dark) {
            return self;
        }
        let mut objects: Vec<Object> = Vec::with_capacity(self.objects.len());
        let mut all = self.objects.into_iter().peekable();
        while let Some(o) = all.next() {
            if o.dark {
                objects.push(o);
                continue;
            }
            let mut holes = vec![o];
            while let Some(o) = all.next_if(|o| !o.dark) {
                holes.push(o);
            }
            cut(&mut objects, &holes);
        }
        Plot { objects, ..self }
    }

    /// What is dark in the end, as polygons that do not touch each other.
    pub fn picture(&self) -> PolySet {
        let mut out = PolySet::new();
        let mut now = PolySet::new();
        let mut dark = true;
        for o in &self.objects {
            if o.dark != dark {
                merge(&mut out, std::mem::take(&mut now), dark);
                dark = o.dark;
            }
            now.append(o.what.area());
        }
        merge(&mut out, now, dark);
        out
    }
}

fn merge(all: &mut PolySet, new: PolySet, dark: bool) {
    if new.is_empty() {
        return;
    }
    let mut new = new;
    new.simplify();
    match (dark, all.is_empty()) {
        (true, true) => *all = new,
        (true, false) => all.union(&new),
        (false, true) => {}
        (false, false) => all.subtract(&new),
    }
}

/// Takes holes out of what they really touch, and leaves all else as it is.
fn cut(objects: &mut Vec<Object>, holes: &[Object]) {
    use rayon::prelude::*;
    let mut boxes: Vec<(Rect, usize)> = holes.iter().enumerate().map(|(i, h)| (h.what.bounds(), i)).collect();
    boxes.sort_by_key(|(b, _)| b.min.x);
    // Where each box can begin so that it still reaches somewhere.
    let widest = boxes.iter().map(|(b, _)| i64::from(b.max.x) - i64::from(b.min.x)).max().unwrap_or(0);
    let areas: Vec<PolySet> = holes.par_iter().map(|h| h.what.area()).collect();
    let done: Vec<Option<Object>> = std::mem::take(objects)
        .into_par_iter()
        .map(|o| {
            let own = o.what.bounds();
            let from = boxes.partition_point(|(b, _)| i64::from(b.min.x) < i64::from(own.min.x) - widest);
            let near = boxes[from..].iter().take_while(|(b, _)| b.min.x <= own.max.x).filter(|(b, _)| overlap(b, &own));
            let mut hole = PolySet::new();
            near.for_each(|(_, i)| hole.append(areas[*i].clone()));
            if hole.is_empty() {
                return Some(o);
            }
            hole.simplify();
            let mut area = o.what.area();
            area.simplify();
            let mut common = area.clone();
            common.intersect(&hole);
            // Rounding leaves slivers where two edges only touch.
            if common.area() < 1e6 {
                return Some(o);
            }
            area.subtract(&hole);
            (!area.is_empty()).then(|| Object { what: What::Shape(Arc::new(area)), ..o })
        })
        .collect();
    objects.extend(done.into_iter().flatten());
}

/// No board or panel lies further away from the zero of its files. Beyond twice of it numbers have no room.
const FAR: i64 = 900_000_000;

fn is_near(p: Pt, size: i64) -> bool {
    i64::from(p.x).abs() + size < FAR && i64::from(p.y).abs() + size < FAR
}

impl Path {
    pub(crate) fn is_near(&self, width: Nm) -> bool {
        let far = FAR as f64;
        let mut from = self.start;
        is_near(from, width.into())
            && self.steps.iter().all(|s| {
                // An arc can go to where none of its ends is.
                let round = s.arc.is_none_or(|(c, _)| {
                    let r = (Vec2::new(from.x.into(), from.y.into()) - c).length();
                    c.x.abs() + r < far && c.y.abs() + r < far
                });
                from = s.to;
                round && is_near(s.to, width.into())
            })
    }
}

impl What {
    fn is_near(&self) -> bool {
        let is_small = |s: &PolySet| s.polygons.iter().flat_map(|p| &p.outline).all(|p| is_near(*p, 0));
        match self {
            What::Flash(at, stamp) => match &stamp.shape {
                Shape::Free(set) => {
                    let size = |p: &Pt| i64::from(p.x).abs().max(i64::from(p.y).abs());
                    is_near(*at, set.polygons.iter().flat_map(|p| p.outline.iter().map(size)).max().unwrap_or(0))
                }
                s => is_near(*at, s.width().into()),
            },
            What::Line(w, path) => path.is_near(*w),
            What::Area(path) => path.is_near(0),
            What::Shape(set) => is_small(set),
        }
    }
}

/// What to say when things were left out for being too far away.
pub(crate) fn far_away(n: usize) -> Said {
    say!("{n} things lie almost a metre away or more, which no board does, so they are left out")
}

impl Plot {
    /// Leaves out what a damaged number put far away.
    pub(crate) fn keep_near(&mut self) {
        let before = self.objects.len();
        self.objects.retain(|o| o.what.is_near());
        if self.objects.len() < before {
            self.faults.push(far_away(before - self.objects.len()));
        }
    }
}

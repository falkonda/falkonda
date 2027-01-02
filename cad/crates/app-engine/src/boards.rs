//! What is cut, drilled and milled for the boards of a part, read from their finished shapes, and the list of it.
use crate::Built;
use crate::cutout::{Line, turned_over};
use crate::cuts::mm;
use crate::metal::{Bit, area, border, points, rims, within};
use app_doc::Part;
use app_doc::materials::{Group, material};
use app_doc::names::Body as Name;
use app_doc::sums::number;
use app_doc::wood::Grain;
use app_sketch::{Piece, Point2};
use app_wood::{Board, Fit};
use ecad_say::{Said, say};
use kern_math::{Frame, Vec2, Vec3};
use kern_occt::show::{Sits, lies};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use rayon::prelude::*;
use std::collections::BTreeMap;

/// Where something is done to a board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side { Top, Under, /** At the beginning and the end of its length, then of its width. */ Edge(u8) }
impl Side {
    pub fn say(self) -> Said { match self { Side::Top => say!("top"), Side::Under => say!("underside"), Side::Edge(0) => say!("left end"), Side::Edge(1) => say!("right end"), Side::Edge(2) => say!("lower edge"), Side::Edge(_) => say!("upper edge") } }
}
/// A round hole.
#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub side: Side,
    /// From the left lower corner of the finished board, seen from above. In an edge: along that edge, and how high over the underside.
    pub at: Point2,
    pub d: f64,
    /// `None` goes through.
    pub deep: Option<f64>,
    /// How wide a cone at its mouth is.
    pub sink: Option<f64>,
    pub what: Option<app_wood::Use>,
}
/// A groove or anything else that is milled to a depth.
#[derive(Clone, Debug)]
pub struct Pocket { pub side: Side, pub line: Line, pub deep: f64 }
impl Pocket { /** From where to where it goes. */ pub fn reach(&self) -> (Vec2, Vec2) { reach(&points(&self.line, TOL)) } }
/// One board as it is made. It lies with the side up on which most is done, its grain from left to right.
#[derive(Clone, Debug)]
pub struct Panel {
    pub name: Said,
    pub short: Said,
    /// Finished, with its tongues and its bands.
    pub l: f64,
    pub w: f64,
    pub t: f64,
    /// The bands at the beginning and the end of its length, then of its width.
    pub band: [f64; 4],
    pub outline: Line,
    pub openings: Vec<Line>,
    pub holes: Vec<Hole>,
    pub pockets: Vec<Pocket>,
    /// Some of its sides lean. No straight cut makes them.
    pub leans: bool,
}

const TOL: f64 = 0.01;
fn seen(b: &Body, f: &Frame, top: bool, t: f64) -> Vec<Line> {
    // from below it is seen mirrored, so that it is turned back
    let here = Frame::new(f.to_world(Vec3::new(0.0, 0.0, if top { t } else { 0.0 })), if top { f.z() } else { -f.z() }, f.x()).unwrap_or(*f);
    let l = border(b, &here).unwrap_or_default();
    if top { l } else { l.iter().map(|r| turned_over(r, |p| Vec2::new(p.x, -p.y))).collect() }
}
fn open_at(rings: &[Vec<Point2>], p: Point2) -> bool { rings.iter().filter(|r| within(r, p)).count().is_multiple_of(2) }
fn circle(l: &[Bit]) -> Option<(Point2, f64)> {
    let p = points(l, TOL);
    let n = p.len() as f64;
    let (lo, hi) = reach(&p);
    let (c, r) = ((lo + hi) * 0.5, (hi.x - lo.x) * 0.5);
    (n > 6.0 && p.iter().all(|q| (q.dist(c) - r).abs() < 2.0 * TOL)).then_some((c, r))
}
fn reach(p: &[Point2]) -> (Vec2, Vec2) { p.iter().fold((Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY)), |a, q| (a.0.min(*q), a.1.max(*q))) }

/// Reads a board from its shape. `b` says how it lies, its grain and its bands.
pub fn read(body: &Body, b: &Board) -> Option<Panel> {
    let f = &b.frame;
    let all = lies(body).ok()?;
    let local = |p: Vec3| f.to_local(p);
    let way = |d: Vec3| f.dir_to_local(d);
    let (top, under) = (seen(body, f, true, b.t), seen(body, f, false, b.t));
    let (tp, up): (Vec<_>, Vec<_>) = (top.iter().map(|r| points(r, TOL)).collect(), under.iter().map(|r| points(r, TOL)).collect());
    let large = |l: &[Vec<Point2>]| (0..l.len()).max_by(|a, b| area(&l[*a]).abs().total_cmp(&area(&l[*b]).abs()));
    let size = |l: &[Vec<Point2>], i: Option<usize>| i.map_or(0.0, |i| area(&l[i]).abs());
    let (ti, ui) = (large(&tp), large(&up));
    let (outline, rings, which, first) = if size(&tp, ti) >= size(&up, ui) { (top.get(ti?)?.clone(), &top, &tp, ti?) } else { (under.get(ui?)?.clone(), &under, &up, ui?) };
    let other = if std::ptr::eq(which, &tp) { &up } else { &tp };

    // ---- round holes ----
    // faces of one hole: the same axis and the same width
    struct Tube { o: Vec3, n: Vec3, r: f64, rim: Vec<Vec3> }
    let mut tubes: Vec<Tube> = vec![];
    let mut cones: Vec<(Vec3, Vec3, f64)> = vec![];
    let mut leans = false;
    for (l, rim) in all.iter().zip(rims(body)) {
        let rim: Vec<Vec3> = rim.into_iter().map(local).collect();
        match l.sits {
            // a round corner of the board itself is no hole
            Sits::Cylinder { .. } if !l.hollow => {}
            Sits::Cylinder { o, axis, r } => {
                let (o, n) = (local(o), way(axis));
                match tubes.iter_mut().find(|t| (t.r - r).abs() < 1e-4 && t.n.cross(n).norm() < 1e-6 && { let d = o - t.o; (d - t.n * d.dot(t.n)).norm() < 1e-4 } && { let (a, b) = (ends(&t.rim, t.n), ends(&rim, t.n)); a.0 < b.1 + 1e-4 && b.0 < a.1 + 1e-4 }) {
                    Some(t) => t.rim.extend(rim),
                    None => tubes.push(Tube { o, n, r, rim }),
                }
            }
            Sits::Cone { tip, axis, .. } => { let (o, n) = (local(tip), way(axis)); let r = rim.iter().map(|p| { let d = *p - o; (d - n * d.dot(n)).norm() }).fold(0.0, f64::max); if n.z.abs() > 1.0 - 1e-6 { cones.push((o, n, r)); } }
            Sits::Plane { n, .. } => { let n = way(n); if n.z.abs() > 1e-6 && n.z.abs() < 1.0 - 1e-6 { leans = true; } }
            _ => leans = true,
        }
    }
    fn ends(p: &[Vec3], n: Vec3) -> (f64, f64) { p.iter().map(|q| q.dot(n)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, v| (a.0.min(v), a.1.max(v))) }
    // all around, not only the corner that a mill leaves
    let whole = |t: &Tube| {
        let Some(x) = t.n.any_perp() else { return false };
        let y = t.n.cross(x);
        let mut a: Vec<f64> = t.rim.iter().map(|p| { let d = *p - t.o; d.dot(y).atan2(d.dot(x)) }).collect();
        a.sort_by(f64::total_cmp);
        a.len() > 4 && (0..a.len()).all(|i| { let g = if i + 1 < a.len() { a[i + 1] - a[i] } else { a[0] + std::f64::consts::TAU - a[i] }; g < 1.6 })
    };
    let (_, span) = { let p = points(&outline, TOL); reach(&p) };
    let low = { let p = points(&outline, TOL); reach(&p).0 };
    let mut holes: Vec<Hole> = vec![];
    for t in tubes.iter().filter(|t| whole(t)) {
        let (a, z) = ends(&t.rim, t.n);
        if t.n.z.abs() > 1.0 - 1e-6 {
            let c = Vec2::new(t.o.x, t.o.y);
            let (lo, hi) = if t.n.z > 0.0 { (a, z) } else { (-z, -a) };
            let (up_open, down_open) = (open_at(&tp, c), open_at(&up, c));
            if !up_open && !down_open { continue; }
            let sink = cones.iter().find(|k| Vec2::new(k.0.x, k.0.y).dist(c) < 1e-3).map(|k| (k.2 * 2.0, k.1.z > 0.0));
            // a wider step of a hole goes from its own side only
            let through = up_open && down_open && !tubes.iter().any(|o| o.n.z.abs() > 0.9 && o.r < t.r - 1e-6 && Vec2::new(o.o.x, o.o.y).dist(c) < 1e-3);
            let from_top = if up_open && down_open { sink.map_or(through || b.t - hi < lo, |s| s.1) } else { up_open };
            holes.push(Hole { side: if from_top { Side::Top } else { Side::Under }, at: c, d: 2.0 * t.r, deep: (!through).then(|| if from_top { b.t - lo } else { hi }), sink: sink.map(|s| s.0), what: None });
        } else if t.n.z.abs() < 1e-6 && (t.n.x.abs() > 1.0 - 1e-6 || t.n.y.abs() > 1.0 - 1e-6) {
            let i = usize::from(t.n.x.abs() < 0.5);
            let s = if i == 0 { t.n.x } else { t.n.y };
            let (lo, hi) = if s > 0.0 { (a, z) } else { (-z, -a) };
            let (begin, end) = if i == 0 { (low.x, span.x) } else { (low.y, span.y) };
            let first = lo - begin < end - hi;
            holes.push(Hole { side: Side::Edge((2 * i + usize::from(!first)) as u8), at: Vec2::new(if i == 0 { t.o.y } else { t.o.x }, t.o.z), d: 2.0 * t.r, deep: Some(if first { hi - begin } else { end - lo }), sink: None, what: None });
        } else { leans = true; }
    }
    for h in &mut holes {
        let m = match h.side { Side::Top => Vec3::new(h.at.x, h.at.y, b.t), Side::Under => Vec3::new(h.at.x, h.at.y, 0.0), Side::Edge(e) => { let q = [0.0, b.l, 0.0, b.w][e as usize]; if e < 2 { Vec3::new(q, h.at.x, h.at.y) } else { Vec3::new(h.at.x, q, h.at.y) } } };
        // one that goes through may have been drilled from the other side
        h.what = b.marks.iter().find(|k| k.0.dist(m) < 0.05 || h.deep.is_none() && Vec2::new(k.0.x, k.0.y).dist(h.at) < 0.05).map(|k| k.1);
    }
    let round = |c: Point2, r: f64| holes.iter().any(|h| matches!(h.side, Side::Top | Side::Under) && h.at.dist(c) < 0.02 && (h.d.max(h.sink.unwrap_or(0.0)) / 2.0 > r - 0.02));

    // ---- openings and grooves ----
    let openings: Vec<Line> = rings.iter().zip(which).enumerate().filter(|(i, (_, p))| *i != first && { let (lo, hi) = reach(p); other.iter().any(|q| { let (a, b) = reach(q); a.dist(lo) < 0.05 && b.dist(hi) < 0.05 }) }).map(|(_, (l, _))| l.clone()).filter(|l| circle(l).is_none_or(|c| !round(c.0, c.1))).collect();
    let mut levels: Vec<(f64, bool)> = all.iter().filter_map(|l| if let Sits::Plane { o, n } = l.sits { let (o, n) = (local(o), way(n)); (n.z.abs() > 1.0 - 1e-9).then_some((o.z, n.z > 0.0)) } else { None }).filter(|l| l.0 > 1e-4 && l.0 < b.t - 1e-4).collect();
    levels.sort_by(|a, b| (a.1, a.0).partial_cmp(&(b.1, b.0)).unwrap_or(std::cmp::Ordering::Equal));
    levels.dedup_by(|a, b| a.1 == b.1 && (a.0 - b.0).abs() < 1e-5);
    let mut pockets = vec![];
    for (z, above) in levels {
        let g = f.with_origin(f.to_world(Vec3::new(0.0, 0.0, if above { z - b.t } else { z })));
        for l in seen(body, &g, above, b.t) { if circle(&l).is_some_and(|c| round(c.0, c.1)) { continue; } pockets.push(Pocket { side: if above { Side::Top } else { Side::Under }, line: l, deep: if above { b.t - z } else { z } }); }
    }

    // its corner in the beginning, tongues included
    let by = low;
    let mv = |l: &Line| -> Line { l.iter().map(|b| b.moved(&|p: Point2| p - by)).collect() };
    for h in &mut holes { match h.side { Side::Top | Side::Under => h.at = h.at - by, Side::Edge(0 | 1) => h.at.x -= by.y, Side::Edge(_) => h.at.x -= by.x } }
    let mut p = Panel { name: b.name.clone(), short: b.short.clone(), l: span.x - low.x, w: span.y - low.y, t: b.t, band: b.band, outline: mv(&outline), openings: openings.iter().map(mv).collect(), holes, pockets: pockets.into_iter().map(|q| Pocket { line: mv(&q.line), ..q }).collect(), leans };
    // the side with more work lies up
    let work = |s: Side| p.holes.iter().filter(|h| h.side == s && h.deep.is_some()).count() + p.pockets.iter().filter(|q| q.side == s).count();
    if work(Side::Under) > work(Side::Top) { p = p.turned(Turn::Over); }
    // its front, which has the band, lies below
    if p.band[3] > 0.0 && p.band[2] == 0.0 || p.band[2] == p.band[3] && p.band[1] > 0.0 && p.band[0] == 0.0 { p = p.turned(Turn::Half); }
    p.sort();
    Some(p)
}

/// Ways to lay a board down again so that its grain still runs from left to right.
#[derive(Clone, Copy, PartialEq)]
enum Turn { None, /** Half around, the same side up. */ Half, /** Over its long edge. */ Over, /** Over its end. */ End }

impl Panel {
    fn turned(&self, t: Turn) -> Self {
        let (l, w, h) = (self.l, self.w, self.t);
        if t == Turn::None { return self.clone(); }
        let (fx, fy, fz) = match t { Turn::None => (false, false, false), Turn::Half => (true, true, false), Turn::Over => (false, true, true), Turn::End => (true, false, true) };
        let f = move |p: Point2| Vec2::new(if fx { l - p.x } else { p.x }, if fy { w - p.y } else { p.y });
        let mv = |q: &Line| -> Line { if fx == fy { q.iter().map(|b| b.moved(&f)).collect() } else { turned_over(q, f) } };
        let side = |s: Side| match s { Side::Top if fz => Side::Under, Side::Under if fz => Side::Top, Side::Edge(e) if e < 2 && fx || e > 1 && fy => Side::Edge(e ^ 1), s => s };
        let swap = |b: [f64; 4]| [b[usize::from(fx)], b[usize::from(!fx)], b[2 + usize::from(fy)], b[2 + usize::from(!fy)]];
        let hole = |q: &Hole| {
            let at = match q.side { Side::Top | Side::Under => f(q.at), Side::Edge(e) => Vec2::new(if e < 2 { if fy { w - q.at.x } else { q.at.x } } else if fx { l - q.at.x } else { q.at.x }, if fz { h - q.at.y } else { q.at.y }) };
            // without a cone one that goes through has no side
            Hole { side: if q.deep.is_none() && q.sink.is_none() { Side::Top } else { side(q.side) }, at, ..q.clone() }
        };
        let mut p = Self { band: swap(self.band), outline: mv(&self.outline), openings: self.openings.iter().map(mv).collect(), holes: self.holes.iter().map(hole).collect(), pockets: self.pockets.iter().map(|q| Pocket { side: side(q.side), line: mv(&q.line), deep: q.deep }).collect(), ..self.clone() };
        p.sort();
        p
    }
    /// Laid over its long edge, as it lies for what is done to its underside.
    #[must_use]
    pub fn under(&self) -> Self { self.turned(Turn::Over) }
    /// Whether something is done to this side of it.
    pub fn worked(&self, s: Side) -> bool { self.pockets.iter().any(|p| p.side == s) || self.holes.iter().any(|h| h.side == s && (h.deep.is_some() || h.sink.is_some() || s == Side::Top)) }
    fn sort(&mut self) { self.holes.sort_by(|a, b| (a.side, r(a.d), r(a.deep.unwrap_or(0.0)), r(a.at.x), r(a.at.y)).cmp(&(b.side, r(b.d), r(b.deep.unwrap_or(0.0)), r(b.at.x), r(b.at.y)))); }
    /// What has to be equal for two boards to be one line of the list.
    fn sign(&self) -> String {
        let ring = |l: &Line| { let p = points(l, TOL); let (a, b) = reach(&p); let c = p.iter().fold(Vec2::ZERO, |a, q| a + *q) * (1.0 / p.len().max(1) as f64); format!("{} {} {} {} {} {} {}", r(a.x), r(a.y), r(b.x), r(b.y), (area(&p).abs() / 2.0).round(), (c.x * 2.0).round(), (c.y * 2.0).round()) };
        let mut open: Vec<String> = self.openings.iter().map(ring).collect();
        open.sort();
        let mut pockets: Vec<String> = self.pockets.iter().map(|p| format!("{:?} {} {}", p.side, r(p.deep), ring(&p.line))).collect();
        pockets.sort();
        let holes: Vec<String> = self.holes.iter().map(|h| format!("{:?} {} {} {} {} {}", h.side, r(h.at.x), r(h.at.y), r(h.d), r(h.deep.unwrap_or(0.0)), r(h.sink.unwrap_or(0.0)))).collect();
        format!("{} {} {} {:?} {} {open:?} {pockets:?} {holes:?}", r(self.l), r(self.w), r(self.t), self.band.map(r), ring(&self.outline))
    }
    /// What is cut from the sheet: smaller by its bands, if `grain` along or across.
    pub fn raw(&self) -> (f64, f64) { (self.l - self.band[0] - self.band[1], self.w - self.band[2] - self.band[3]) }
    /// A place measured from the corner of the board before its bands are on.
    pub fn from_raw(&self, p: Point2) -> Point2 { p - Vec2::new(self.band[0], self.band[2]) }
    /// A line of it as it is cut out of the sheet, before its bands are on.
    pub fn cut(&self, l: &Line) -> Line {
        let (lo, hi) = (Vec2::new(self.band[0], self.band[2]), Vec2::new(self.l - self.band[1], self.w - self.band[3]));
        // only a side with a band moves, what is milled past it goes on
        let on = |p: Point2| Vec2::new(if self.band[0] > 0.0 && p.x < lo.x { lo.x } else if self.band[1] > 0.0 && p.x > hi.x { hi.x } else { p.x }, if self.band[2] > 0.0 && p.y < lo.y { lo.y } else if self.band[3] > 0.0 && p.y > hi.y { hi.y } else { p.y }) - lo;
        l.iter().map(|b| match b { Bit::One(Piece::Line { a, b }) => Bit::One(Piece::Line { a: on(*a), b: on(*b) }), b => b.moved(&|p: Point2| p - lo) }).filter(|b| !matches!(b, Bit::One(Piece::Line { a, b }) if a.dist(*b) < 1e-6)).collect()
    }
    /// Metres of band it takes, for each thickness of it.
    pub fn bands(&self) -> Vec<(f64, f64)> { let long = [self.w, self.w, self.l, self.l]; (0..4).filter(|i| self.band[*i] > 0.0).map(|i| (self.band[i], long[i])).collect() }
    /// In words: `front` and `2 long, 1 short`.
    pub fn bands_told(&self) -> Said {
        let n = |a: usize, b: usize| usize::from(self.band[a] > 0.0) + usize::from(self.band[b] > 0.0);
        let (long, short) = (n(2, 3), n(0, 1));
        match (long, short) { (0, 0) => Said::default(), (2, 2) => say!("all around"), (l, 0) => say!("{l} long"), (0, s) => say!("{s} short"), (l, s) => say!("{l} long, {s} short") }
    }
}
fn r(v: f64) -> i64 { (v * 20.0).round() as i64 }

/// Boards that are made alike.
#[derive(Clone, Debug)]
pub struct Row { pub panel: Panel, pub material: String, pub bodies: Vec<Name>, /** As short as it goes. */ pub names: Vec<Said>, /** Its grain counts when it is laid on a sheet. */ pub grain: bool, /** Of one. */ pub grams: Option<f64> }
impl Row {
    pub fn count(&self) -> usize { self.bodies.len() }
    /// `Left side, Right side`, short enough for a line.
    pub fn name(&self) -> Said {
        if self.count() == 1 { return self.panel.name.clone(); }
        let mut l: Vec<Said> = vec![];
        for n in &self.names { if !l.contains(n) { l.push(n.clone()); } }
        Said::join(l, ", ")
    }
}
/// All the boards of one material and thickness together.
#[derive(Clone, Debug)]
pub struct Sheet { pub material: String, pub t: f64, pub count: usize, /** As they are cut, in square metres. */ pub area: f64 }
#[derive(Clone, Debug, Default)]
pub struct Boards { pub rows: Vec<Row>, pub fits: Vec<Fit>, /** Bodies of wood that are no flat boards. */ pub odd: usize }

/// How a body lies as a board: what is known of it, or what its shape says.
pub fn board(part: &Part, built: &Built, n: Name) -> Option<Board> {
    let s = built.bodies.iter().find(|b| b.id == n)?;
    let look = part.bodies.get(&n);
    let mut b = match built.boards.get(&n) { Some(b) => (**b).clone(), None => crate::run::wood::board_of(&s.body, Said::default())? };
    if let Some(l) = look.filter(|l| !l.name.is_empty()) { b.short = Said::name(l.name.clone()); b.name = b.short.clone(); } else if b.name.is_empty() { b.short = part.step(n.step).map_or(say!("Board"), |s| Said::name(s.name.clone())); b.name = b.short.clone(); }
    // somebody turned the grain
    if look.is_some_and(|l| l.grain == Grain::Wide) != (built.boards.contains_key(&n) && look.is_some_and(|l| l.grain == Grain::Long) && b.w > b.l + 1e-6) { b = across(b)?; }
    Some(b)
}
/// How the other hand of a part lies, from how its board lies.
pub fn mirrored(b: &Board) -> Option<Board> { crate::run::wood::moved(b, &app_doc::many::flipped()) }
/// The same board with its grain the other way.
fn across(b: Board) -> Option<Board> {
    // x becomes y, and y becomes -x
    let f = Frame::new(b.frame.to_world(Vec3::new(b.l, 0.0, 0.0)), b.frame.z(), b.frame.y())?;
    Some(Board { frame: f, l: b.w, w: b.l, band: [b.band[2], b.band[3], b.band[1], b.band[0]], marks: b.marks.iter().map(|(p, w)| (Vec3::new(p.y, b.l - p.x, p.z), *w)).collect(), ..b })
}

/// All boards of a part, those that are made alike together.
pub fn list(part: &Part, built: &Built) -> Boards {
    let wood = |n: Name| built.boards.contains_key(&n) || material(part.material_of(n)).group == Group::Wood;
    let of: Vec<Name> = built.bodies.iter().map(|b| b.id).filter(|n| wood(*n)).collect();
    let read: Vec<Option<(Name, Panel, f64)>> = of.par_iter().map(|n| { let s = built.bodies.iter().find(|b| b.id == *n)?; let b = board(part, built, *n)?; Some((*n, read(&s.body, &b)?, Occt.mass(&s.body).map_or(0.0, |m| m.volume))) }).collect();
    let mut out = Boards { odd: read.iter().filter(|r| r.is_none()).count(), ..Default::default() };
    let mut signs: Vec<String> = vec![];
    for (n, p, v) in read.into_iter().flatten() {
        let m = material(part.material_of(n));
        let id = part.material_of(n).to_string();
        let grain = part.bodies.get(&n).is_none_or(|l| l.grain != Grain::None) && m.care == app_doc::materials::Care::Grain;
        let same = [Turn::None, Turn::Half, Turn::Over, Turn::End].map(|t| p.turned(t).sign());
        match (0..signs.len()).find(|i| out.rows[*i].material == id && out.rows[*i].grain == grain && same.contains(&signs[*i])) {
            Some(i) => { out.rows[i].bodies.push(n); out.rows[i].names.push(p.short); }
            None => { signs.push(same[0].clone()); out.rows.push(Row { material: id, bodies: vec![n], names: vec![p.short.clone()], grain, grams: m.known().then(|| m.grams(v)), panel: p }); }
        }
    }
    for (of, l) in built.fits.values() {
        // a copy of a cabinet needs its own screws
        let n = built.boards.values().filter(|b| b.of == *of).count().max(1);
        for f in l { match out.fits.iter_mut().find(|g| g.name == f.name) { Some(g) => g.n += f.n * n, None => out.fits.push(Fit { name: f.name.clone(), n: f.n * n }) } }
    }
    out
}

impl Boards {
    pub fn is_empty(&self) -> bool { self.rows.is_empty() }
    pub fn count(&self) -> usize { self.rows.iter().map(Row::count).sum() }
    pub fn grams(&self) -> f64 { self.rows.iter().map(|r| r.grams.unwrap_or(0.0) * r.count() as f64).sum() }
    pub fn sheets(&self) -> Vec<Sheet> {
        let mut out: Vec<Sheet> = vec![];
        for q in &self.rows {
            let (l, w) = q.panel.raw();
            let a = l * w / 1e6 * q.count() as f64;
            match out.iter_mut().find(|s| s.material == q.material && (s.t - q.panel.t).abs() < 1e-3) { Some(s) => { s.area += a; s.count += q.count(); } None => out.push(Sheet { material: q.material.clone(), t: q.panel.t, count: q.count(), area: a }) }
        }
        out.sort_by(|a, b| b.area.total_cmp(&a.area));
        out
    }
    /// Metres of edge band, for each thickness of it.
    pub fn bands(&self) -> Vec<(f64, f64)> {
        let mut out: BTreeMap<i64, (f64, f64)> = BTreeMap::new();
        for q in &self.rows { for (t, l) in q.panel.bands() { let e = out.entry((t * 1000.0).round() as i64).or_insert((t, 0.0)); e.1 += l * q.count() as f64 / 1000.0; } }
        out.into_values().collect()
    }
    /// As tables for a spreadsheet: the boards, the sheets, the band, what is bought, and every hole. `first` is the number of the first row.
    pub fn csv(&self, first: usize) -> String {
        let q = |s: &str| if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
        let m2 = |v: f64| number((v * 1000.0).round() / 1000.0);
        let mut out = String::from("No,Count,Board,Material,Along the grain (mm),Across (mm),Thick (mm),Cut along (mm),Cut across (mm),Band left end (mm),Band right end (mm),Band lower edge (mm),Band upper edge (mm),Grain,One (kg),All (kg)\n");
        for (i, l) in self.rows.iter().enumerate() {
            let p = &l.panel;
            let (a, b) = p.raw();
            let kg = |n: usize| l.grams.map_or(String::new(), |g| format!("{:.3}", g * n as f64 / 1000.0));
            out += &format!("{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n", first + i, l.count(), q(l.name().english()), q(material(&l.material).name), mm(p.l), mm(p.w), mm(p.t), mm(a), mm(b), mm(p.band[0]), mm(p.band[1]), mm(p.band[2]), mm(p.band[3]), if l.grain { "along" } else { "any" }, kg(1), kg(l.count()));
        }
        out += "\nSheet,Thick (mm),Boards,Area (m²)\n";
        for s in self.sheets() { out += &format!("{},{},{},{}\n", q(material(&s.material).name), mm(s.t), s.count, m2(s.area)); }
        if !self.bands().is_empty() { out += "\nEdge band (mm),Length (m)\n"; for (t, l) in self.bands() { out += &format!("{},{}\n", mm(t), m2(l)); } }
        if !self.fits.is_empty() { out += "\nTo buy,Count\n"; for f in &self.fits { out += &format!("{},{}\n", q(f.name.english()), f.n); } }
        out += "\nNo,Board,Side,Along (mm),Across or height (mm),Diameter (mm),Depth (mm),Sink (mm),For\n";
        for (i, l) in self.rows.iter().enumerate() { for h in &l.panel.holes { out += &format!("{},{},{},{},{},{},{},{},{}\n", first + i, q(l.name().english()), h.side.say().english(), mm(h.at.x), mm(h.at.y), mm(h.d), h.deep.map_or("through".into(), mm), h.sink.map_or(String::new(), mm), h.what.map_or(Said::default(), app_wood::Use::say).english()); } }
        if self.rows.iter().any(|l| !l.panel.pockets.is_empty()) {
            out += "\nNo,Board,Side,Groove begins along (mm),across (mm),Long (mm),Wide (mm),Deep (mm)\n";
            for (i, l) in self.rows.iter().enumerate() { for p in &l.panel.pockets { let (a, b) = p.reach(); out += &format!("{},{},{},{},{},{},{},{}\n", first + i, q(l.name().english()), p.side.say().english(), mm(a.x), mm(a.y), mm(b.x - a.x), mm(b.y - a.y), mm(p.deep)); } }
        }
        out
    }
}

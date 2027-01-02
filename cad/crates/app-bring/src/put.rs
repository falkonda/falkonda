//! Brings a drawing into a sketch.
use ecad_say::{Said, say};
use crate::Drawing;
use crate::shape::{Place, Shape};
use app_sketch::{ConKind, Entity, EntityId, FAR, PointId, Point2, Sketch, Span};
use kern_math::Vec2;
use std::collections::{HashMap, HashSet};

/// What of the drawing comes to the origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner { Middle, /** The lower left corner. */ Low, /** Nothing: it lies as in the file. */ File }

/// How a drawing comes into a sketch.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// How many mm one unit of the drawing becomes.
    pub scale: f64,
    /// Which layers come along.
    pub on: Vec<bool>,
    pub at: Corner,
    /// From there it is moved this far, in mm.
    pub off: Vec2,
    /// In degrees, to the left.
    pub turn: f64,
    /// Left and right change places.
    pub flip: bool,
    /// Ends that are not further apart than this become one point.
    pub gap: f64,
    /// Lines that lie level or upright, and those that run into arcs smoothly, stay so.
    pub rules: bool,
    /// Dashed and centre lines become helper lines.
    pub help: bool,
    /// Rows of short lines that stand for a curve become that curve.
    pub smooth: bool,
}
impl Way {
    /// As the file has it: its unit or `unit`, the layers that it shows, and its middle at the origin.
    pub fn new(d: &Drawing) -> Self { Self { scale: d.unit.unwrap_or(if d.inches { 25.4 } else { 1.0 }), on: d.layers.iter().map(|l| l.shown).collect(), at: Corner::Middle, off: Vec2::ZERO, turn: 0.0, flip: false, gap: 0.01, rules: true, help: true, smooth: d.has_rows() } }
}

/// What came of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Put {
    pub ents: Vec<EntityId>,
    /// Lines that lay there twice, and those that were shorter than the gap.
    pub doubles: usize, pub tiny: usize,
    /// Lines a sketch refused.
    pub lost: usize,
    pub rules: usize,
}

/// More things than this get no rules: working them out at every change would make drawing slow.
const RULED: usize = 400;

/// Points by where they are, to find one that is near.
struct Near { cell: f64, all: HashMap<(i64, i64), Vec<(Point2, PointId)>> }
impl Near {
    fn new(cell: f64) -> Self { Self { cell, all: HashMap::new() } }
    fn key(&self, p: Point2) -> (i64, i64) { ((p.x / self.cell).floor() as i64, (p.y / self.cell).floor() as i64) }
    fn find(&self, p: Point2) -> Option<(Point2, PointId)> {
        let (x, y) = self.key(p);
        (-1..=1).flat_map(|i| (-1..=1).map(move |j| (x + i, y + j))).filter_map(|k| self.all.get(&k)).flatten().filter(|q| q.0.dist(p) <= self.cell).min_by(|a, b| a.0.dist(p).total_cmp(&b.0.dist(p))).copied()
    }
    fn at(&mut self, sk: &mut Sketch, p: Point2) -> Option<(Point2, PointId)> {
        if let Some(q) = self.find(p) { return Some(q); }
        let id = sk.add_point(p).ok()?;
        let k = self.key(p);
        self.all.entry(k).or_default().push((p, id));
        Some((p, id))
    }
}

/// A row of lines as the few shapes that they stand for, if there are.
fn curved(row: &[(Shape, bool)]) -> Option<Vec<(Shape, bool)>> {
    let p: Vec<Point2> = row.iter().filter_map(|l| if let Shape::Line { a, b } = l.0 { Some([a, b]) } else { None }).enumerate().flat_map(|(i, [a, b])| if i == 0 { vec![a, b] } else { vec![b] }).collect();
    if p.len() < 5 { return None; }
    let closed = p[0].dist(p[p.len() - 1]) < 1e-6;
    let l = crate::fit(&p, closed, 0.02);
    (l.len() * 3 <= row.len()).then(|| l.into_iter().map(|s| (s, row[0].1)).collect())
}

impl Drawing {
    /// Rows of at least eight lines, each beginning where the one before ends and most of them turning only a little.
    fn rows(&self) -> Vec<std::ops::Range<usize>> {
        let line = |i: usize| if let Shape::Line { a, b } = self.lines[i].shape { Some((a, b)) } else { None };
        let (mut out, mut i) = (vec![], 0);
        while i < self.lines.len() {
            let from = i;
            let mut bends = 0;
            while i + 1 < self.lines.len() && let (Some((a, b)), Some((c, d))) = (line(i), line(i + 1)) && b == c && self.lines[i].layer == self.lines[i + 1].layer && self.lines[i].help == self.lines[i + 1].help { let (u, v) = (b - a, d - c); let t = u.cross(v).atan2(u.dot(v)).abs(); bends += usize::from(t > 1e-4 && t < 0.5); i += 1; }
            i += 1;
            if i - from >= 8 && bends * 2 >= i - from { out.push(from..i); }
        }
        out
    }
    /// Whether [`Way::smooth`] can do anything.
    pub fn has_rows(&self) -> bool { !self.rows().is_empty() }

    /// Where things of the drawing come to in the sketch.
    pub fn place(&self, w: &Way) -> Place {
        let from = match (w.at, self.bounds(&w.on)) { (Corner::Low, Some((a, b))) => if w.flip { Vec2::new(b.x, a.y) } else { a }, (Corner::Middle, Some((a, b))) => (a + b) * 0.5, _ => Vec2::ZERO };
        let (s, c) = w.turn.to_radians().sin_cos();
        // a quarter turn is exactly one
        let near = |v: f64| if v.abs() < 1e-15 { 0.0 } else { v };
        let (x, y) = (Vec2::new(near(c), near(s)) * if w.flip { -w.scale } else { w.scale }, Vec2::new(near(-s), near(c)) * w.scale);
        Place { x, y, o: w.off - x * from.x - y * from.y }
    }

    /// Draws it into a sketch. Nothing that is there already changes; ends join only among themselves.
    pub fn put(&self, sk: &mut Sketch, w: &Way) -> Result<Put, Said> {
        let place = self.place(w);
        let gap = w.gap.clamp(1e-6, 1.0);
        let mut out = Put::default();
        let mut t = sk.clone();
        let (mut ends, mut mids) = (Near::new(gap), Near::new(1e-6));
        let mut seen: HashSet<Vec<i64>> = HashSet::new();
        let mut lines: Vec<(Shape, bool)> = vec![];
        let all = |l: &[crate::Line]| l.iter().filter(|l| w.on.get(l.layer).copied().unwrap_or(true)).filter_map(|l| Some((l.shape.moved(&place)?, l.help && w.help))).collect::<Vec<_>>();
        let mut at = 0;
        if w.smooth { for r in self.rows() {
            lines.extend(all(&self.lines[at..r.start]));
            at = r.end;
            let row = all(&self.lines[r]);
            lines.extend(curved(&row).unwrap_or(row));
        } }
        lines.extend(all(&self.lines[at..]));
        let far = lines.iter().map(|l| l.0.bounds()).fold(0.0, |m: f64, (a, b)| [a.x, a.y, b.x, b.y].iter().fold(m, |m, v| m.max(v.abs())));
        if far > FAR { return Err(if w.at == Corner::File { say!("It lies too far from the origin. Put its middle there instead") } else { say!("It is too large. Choose another unit") }); }
        for (s, help) in lines {
            // solid lines and helper lines may lie on each other
            let mut key = same(&s, gap);
            key.push(i64::from(help));
            if !seen.insert(key) { out.doubles += 1; continue; }
            let n = t.entities().len();
            let made = match &s {
                Shape::Line { a, b } => {
                    let (Some(a), Some(b)) = (ends.at(&mut t, *a), ends.at(&mut t, *b)) else { out.lost += 1; continue };
                    if a.1 == b.1 { out.tiny += 1; continue; }
                    t.line(a.1, b.1).is_ok()
                }
                Shape::Circle { c, r } => { let Some(c) = mids.at(&mut t, *c) else { out.lost += 1; continue }; if *r < gap { out.tiny += 1; continue; } t.circle(c.1, *r).is_ok() }
                Shape::Arc { c, r, a, b } => {
                    let (Some(p), Some(q)) = (ends.at(&mut t, *a), ends.at(&mut t, *b)) else { out.lost += 1; continue };
                    if p.1 == q.1 {
                        if (*a - *c).dot(*b - *c) > 0.0 && (*a - *c).cross(*b - *c) >= 0.0 || a.dist(*b) >= *r { out.tiny += 1; continue; }
                        let Some(c) = mids.at(&mut t, *c) else { out.lost += 1; continue };
                        t.circle(c.1, *r).is_ok()
                    } else {
                        // the centre goes along a little if an end was moved onto another one
                        let d = q.0 - p.0;
                        let m = (p.0 + q.0) * 0.5;
                        let c = m + d.perp() * ((*c - m).dot(d.perp()) / d.norm2());
                        let Some(c) = mids.at(&mut t, c) else { out.lost += 1; continue };
                        t.arc(c.1, p.1, q.1).is_ok()
                    }
                }
                Shape::Ellipse { c, u, v, .. } => match s.ends() {
                    None => t.ellipse(*c, *c + *u, v.norm()).is_ok(),
                    Some([a, b]) => { let (Some(p), Some(q)) = (ends.at(&mut t, a), ends.at(&mut t, b)) else { out.lost += 1; continue }; if p.1 == q.1 { out.tiny += 1; continue; } t.ellipse_arc(*c, *c + *u, v.norm(), p.1, q.1).is_ok() }
                },
                Shape::Spline { degree, knots, poles, weights } => {
                    let l = poles.len() - 1;
                    let (Some(p), Some(q)) = (ends.at(&mut t, poles[0]), ends.at(&mut t, poles[l])) else { out.lost += 1; continue };
                    if p.1 == q.1 && poles.iter().all(|x| x.dist(p.0) < 2.0 * gap) { out.tiny += 1; continue; }
                    let all: Vec<app_sketch::Place> = poles.iter().enumerate().map(|(i, x)| if i == 0 { p.1.into() } else if i == l { q.1.into() } else { (*x).into() }).collect();
                    t.nurbs(&all, *degree, knots, weights).is_ok()
                }
                Shape::Through { pts, closed } => {
                    let l = pts.len() - 1;
                    let mut all: Vec<app_sketch::Place> = pts.iter().map(|p| (*p).into()).collect();
                    if !closed { let (Some(p), Some(q)) = (ends.at(&mut t, pts[0]), ends.at(&mut t, pts[l])) else { out.lost += 1; continue }; if p.1 == q.1 { out.tiny += 1; continue; } (all[0], all[l]) = (p.1.into(), q.1.into()); }
                    t.spline(&all, *closed).is_ok()
                }
            };
            if !made { out.lost += 1; continue; }
            let new: Vec<EntityId> = t.entities()[n..].iter().filter(|e| !e.help).map(|e| e.id).collect();
            if help { for e in &new { t.set_help(*e, true); } }
            out.ents.extend(new);
        }
        if out.ents.is_empty() { return Err(if w.on.iter().all(|o| !o) { say!("Switch on a layer") } else { say!("It is too small to be drawn. Choose another unit") }); }
        if w.rules && out.ents.len() <= RULED {
            let mut q = t.clone();
            out.rules = hold(&mut q, &out.ents);
            // rules only say what is so already: if anything has to move for them, they are wrong
            if out.rules > 0 && q.solve().ok && t.points().iter().zip(q.points()).all(|(a, b)| a.dist(*b) < 2.0 * gap) { t = q; } else { out.rules = 0; }
        }
        *sk = t;
        Ok(out)
    }
}

/// The same for two shapes that lie on each other, whichever way they run.
fn same(s: &Shape, gap: f64) -> Vec<i64> {
    let k = |v: f64| (v / gap).round() as i64;
    let p = |p: Point2| [k(p.x), k(p.y)];
    let two = |a: Point2, b: Point2| { let mut l = [p(a), p(b)]; l.sort_unstable(); l.concat() };
    let row = |l: &[Point2]| { let (a, b): (Vec<_>, Vec<_>) = (l.iter().map(|q| p(*q)).collect(), l.iter().rev().map(|q| p(*q)).collect()); a.min(b).concat() };
    let mut v = match s {
        Shape::Line { a, b } => two(*a, *b),
        Shape::Circle { c, r } => [&p(*c)[..], &[k(*r)]].concat(),
        Shape::Arc { c, r, a, b } => { let m = *c + ((*a + *b) * 0.5 - *c).normalized().unwrap_or((*b - *a).normalized().unwrap_or(Vec2::new(1.0, 0.0)).perp() * -1.0) * *r * if (*a - *c).cross(*b - *c) >= 0.0 { 1.0 } else { -1.0 }; [two(*a, *b), p(m).to_vec()].concat() }
        Shape::Ellipse { c, u, v, .. } => [p(*c).to_vec(), vec![k(u.norm()), k(v.norm()), k((u.x * u.y).abs() / u.norm())], s.ends().map_or(vec![], |[a, b]| [p(a), p(b)].concat())].concat(),
        Shape::Spline { poles, .. } => row(poles),
        Shape::Through { pts, .. } => row(pts),
    };
    v.push(match s { Shape::Line { .. } => 0, Shape::Circle { .. } => 1, Shape::Arc { .. } => 2, Shape::Ellipse { .. } => 3, Shape::Spline { .. } => 4, Shape::Through { .. } => 5 });
    v
}

/// The rules that these plainly follow. Gives how many there are.
fn hold(t: &mut Sketch, ents: &[EntityId]) -> usize {
    let mut ask = vec![];
    let mut at: HashMap<PointId, Vec<EntityId>> = HashMap::new();
    for &e in ents {
        let Some(w) = t.entity(e) else { continue };
        for p in w.ends().into_iter().flatten() { at.entry(p).or_default().push(e); }
        let Entity::Line { a, b } = w else { continue };
        let (Some(a), Some(b)) = (t.point(a), t.point(b)) else { continue };
        let (d, long) = (b - a, a.dist(b));
        if d.y.abs() < 1e-6 * long { ask.push(ConKind::Level(Span::Line(e))); } else if d.x.abs() < 1e-6 * long { ask.push(ConKind::Upright(Span::Line(e))); }
    }
    let mut corners: Vec<(PointId, Vec<EntityId>)> = at.into_iter().filter(|c| c.1.len() == 2 && c.1[0] != c.1[1]).collect();
    corners.sort_unstable();
    for (p, l) in corners {
        let (Some(a), Some(b)) = (t.entity(l[0]), t.entity(l[1])) else { continue };
        if !(a.is_round() || b.is_round()) || !(a.is_round() || a.is_line()) || !(b.is_round() || b.is_line()) { continue; }
        let Some(o) = t.point(p) else { continue };
        // the way along at that point: for something round it is square to the way to the centre
        let way = |e: &Entity| match e { Entity::Line { a, b } => Some(t.point(*b)? - t.point(*a)?), e => Some((o - t.point(e.centre()?)?).perp()) };
        let (Some(u), Some(v)) = (way(&a), way(&b)) else { continue };
        if u.cross(v).abs() < 2e-4 * u.norm() * v.norm() { ask.push(ConKind::Tangent(l[0], l[1])); }
    }
    ask.into_iter().filter(|k| t.tie(*k).is_ok()).count()
}

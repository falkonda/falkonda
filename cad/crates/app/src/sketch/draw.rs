//! Tools that draw: one place after the other, by click and click or by press and pull. Numbers stand at the line while it
//! is drawn. What is typed stays as a size, what was only pointed at does not.
//!
//! A tool only works things out. What it has made is given back, and the sketch takes it over.
use ecad_say::{Said, say};
use super::flat::{Flat, Inks, ahead, curve, mid, spin};
use super::rules::{low, slot_end};
use super::sizes::{self, Corner, Item, Span};
use crate::kit::fmt;
use crate::theme::*;
use app_doc::app_sketch::{Axis, ConId, ConKind, Draw, Entity, EntityId, Hold, Names, Pen, Piece, Place, Point2, PointId, Ref, Refusal, Sketch, Snap, Span as Of};
use app_doc::steps::Put;
use app_ui::geom::{Pt, pt};
use kern_math::Vec2;
use std::f64::consts::{FRAC_PI_2, PI};

mod free;
pub use free::{FULL, FULL_FROM, FULL_TO};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What { Line, Arc, Circle, Rect, Slot, Polygon, Ellipse, Spline, Conic }
impl What {
    pub const ALL: [What; 9] = [What::Line, What::Arc, What::Circle, What::Rect, What::Slot, What::Polygon, What::Ellipse, What::Spline, What::Conic];
    pub fn id(self) -> &'static str { match self { Self::Line => "line", Self::Arc => "arc", Self::Circle => "circle", Self::Rect => "rect", Self::Slot => "slot", Self::Polygon => "polygon", Self::Ellipse => "ellipse", Self::Spline => "spline", Self::Conic => "conic" } }
    /// Its first place can be given by the distances to the nearest edges.
    fn edges(self) -> bool { !matches!(self, Self::Line | Self::Arc | Self::Spline | Self::Conic) }
    fn is_free(self) -> bool { matches!(self, Self::Ellipse | Self::Spline | Self::Conic) }
}

/// What was chosen the last time and is the same again.
#[derive(Clone, Debug)]
pub struct Habits { pub middle: bool, pub flats: bool, pub sides: u32, pub radius: f64, pub apart: f64, /** A click on an edge of the part takes the whole outline. */ pub whole: bool, /** Project takes what the sketch cuts through, not what is seen from above. */ pub cut: bool, /** Points pull a spline, and it does not run through them. */ pub pulled: bool, /** Only a part of an ellipse. */ pub part: bool, pub slant: super::reach::Slant }
impl Default for Habits { fn default() -> Self { Self { middle: false, flats: true, sides: 6, radius: 5.0, apart: 5.0, whole: true, cut: false, pulled: false, part: false, slant: Default::default() } } }

/// What a tool may look at.
pub struct Ctx<'a> { pub sk: &'a Sketch, pub names: &'a Names, pub f: &'a Flat, pub h: &'a Habits, /** What is drawn becomes helper lines. */ pub help: bool, /** The number that is being typed. */ pub typing: Option<usize> }

/// A number that stands at the line while it is drawn. Typing locks it, the pointer keeps the rest.
#[derive(Clone, Debug, Default)]
pub struct Field { pub name: Said, pub sign: &'static str, pub angle: bool, pub lock: Option<Lock>, /** Asked for with Tab, so it shows even where it says little. */ pub open: bool }
/// A number that was typed, and the sum if it was one.
pub type Lock = (f64, Option<String>);

/// A place that was taken.
#[derive(Clone, Debug)]
struct Post { s: Snap, p: Point2, /** The point of the drawing that is there already. */ n: Option<PointId>, /** The one line that ends there. */ prev: Option<EntityId>, lock: Option<Lock>, sizes: Vec<(EntityId, Lock)> }

/// An arc that is being pulled: its centre, whether it turns left from its first end, and its highest place.
#[derive(Clone, Debug)]
pub struct Bulge { c: Point2, r: f64, left: bool, top: Point2, g: Piece }

/// Where the next place would be, and what comes of it.
#[derive(Clone, Debug)]
pub struct Cur { pub s: Snap, /** How big it gets, from the middle. */ r: f64, arc: Option<Bulge>, /** It runs on smoothly from this one. */ rule: Option<EntityId>, /** The arc ends level or upright, so its end lies that way from its centre. */ end: Option<Axis>, half: bool, again: bool, sizes: Vec<(EntityId, Lock)> }
impl From<Snap> for Cur { fn from(s: Snap) -> Self { Self { r: s.r.unwrap_or(0.0), s, arc: None, rule: None, end: None, half: false, again: false, sizes: vec![] } } }

/// What came of a click.
pub enum Taken { /** It goes on. */ On, /** The drawing becomes this. */ Made { sk: Sketch, fresh: Vec<ConId>, say: Option<Said> }, No(Said) }

pub struct Drawer {
    pub what: What, pub fields: Vec<Field>, /** Whose turn it is when something is typed. */ pub turn: usize, pub cur: Option<Cur>,
    pts: Vec<Post>, last: Option<(Pt, bool)>,
    /// The press that took the first place goes on.
    first: bool,
    /// Lines: the next one is an arc; the pointer was away from the last place; where it came from and where it went back.
    pub bend: bool, out: bool, trail: Vec<Post>, ahead: Vec<Post>,
    /// Circles: the last one, for the same size again.
    same: Option<EntityId>, away: bool, p0: Pt,
    /// The edges that are measured to, and the place where these numbers rest after something was finished.
    refs: Option<[(EntityId, f64); 2]>, rest: Option<Pt>,
    /// A part of an ellipse: where the hand was last, and how far round it has gone since the beginning.
    turned: (f64, f64),
}

// ---- where the pointer means to be ----
/// The finest step that the hand can place at this size.
pub fn fine(u: f64) -> f64 { [0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0].into_iter().find(|s| s / u >= 5.5).unwrap_or(100.0) }
pub fn evenly(v: f64, step: f64) -> f64 { let v = (v / step).round() * step; (v * 1e6).round() / 1e6 }
fn bare(p: Point2) -> Snap { Snap { weak: true, ..Snap::from(p) } }

#[derive(Clone, Copy)]
enum Aim { Point, Line(Point2, Option<EntityId>), Rect(Point2), Circle(Point2), Arc(Point2) }
impl Ctx<'_> {
    pub fn step(&self) -> f64 { fine(self.f.u) }
    /// Where a typed size goes while the hand has not moved since the click: to the right, and up.
    fn led(&self, p: Pt, from: Point2, by: Pt) -> Pt { let q = self.f.px(from); if (p - q).len() < 6.0 { q + by } else { p } }
    /// Where the pointer means to be. Alt places it exactly where it is.
    fn aim(&self, p: Pt, alt: bool, how: Aim) -> Snap {
        let at = self.f.mm(p);
        if alt { return bare(at); }
        let (draw, from, chain) = match how { Aim::Point => (Draw::Line, None, None), Aim::Line(f, c) => (Draw::Line, Some(f), c), Aim::Rect(f) | Aim::Arc(f) => (Draw::Rect, Some(f), None), Aim::Circle(f) => (Draw::Circle, Some(f), None) };
        let Some(mut s) = self.sk.snap(at, 9.0 * self.f.u, &Pen { draw, from, chain, ..Default::default() }) else { return bare(if from.is_some() { at } else { Point2::new(evenly(at.x, self.step()), evenly(at.y, self.step())) }) };
        // to the end of an arc a round distance says more than round steps to the side
        if let Aim::Arc(f) = how && s.weak { let l = evenly(at.dist(f), self.step()); if l > 0.0 { s.p = f + ahead(f, at) * l; } }
        self.spoken(s)
    }
    /// A snap in the words of this window: without numbers, which stand at the line already, and with what it is in line with.
    fn spoken(&self, mut s: Snap) -> Snap {
        if s.sized { (s.then, s.sized) = (Said::default(), false); }
        else if s.say == "Tangent" && s.then.is_empty() { s.say = say!("Touches the circle"); }
        else if s.in_line {
            let with = s.cons.iter().find_map(|c| match c { ConKind::Level(Of::Points(a, b)) | ConKind::Upright(Of::Points(a, b)) => [a, b].into_iter().find_map(|r| if let Ref::There(p) = r { Some(*p) } else { None }), _ => None });
            if let Some(q) = with {
                let of_slot = self.sk.entities().iter().any(|e| matches!(e.what, Entity::Arc { c, a, b } if c == q || a == q || b == q) && slot_end(self.sk, e.id).is_some());
                let w = if of_slot { say!("the slot") } else { say!("the {}", self.names.brief(q)) };
                if w.english().chars().count() < 34 { if s.then.is_empty() { s.say = say!("In line with {w}"); } else { s.then = say!("in line with {w}"); } }
            }
        }
        s
    }
    fn round(&self, v: f64) -> f64 { evenly(v, self.step()) }
}
/// A rule about the direction of the new line.
fn dir_rule(k: &Hold) -> bool {
    use ConKind as K;
    let new = |e: &Ref<EntityId>| *e == Ref::New;
    match k { K::Level(Of::Line(e)) | K::Upright(Of::Line(e)) => new(e), K::Parallel(a, b) | K::Square(a, b) | K::Inline(a, b) | K::Tangent(a, b) | K::Curvature(a, b) | K::Equal(a, b) | K::Concentric(a, b) => new(a) || new(b), _ => false }
}
/// The way a line goes on beyond its end at `p`.
pub fn leave(sk: &Sketch, id: EntityId, p: PointId) -> Option<Vec2> {
    let e = sk.entity(id)?;
    let [a, _] = e.ends()?;
    let g = curve(sk, id)?;
    Some(if a == p { -g.at(0.0).1 } else { g.at(1.0).1 })
}
/// The line that ends at a point, if it is just one.
fn goes_on(sk: &Sketch, n: PointId) -> Option<EntityId> {
    let mut l = sk.entities().iter().filter(|e| !e.help && e.what.ends().is_some_and(|x| x.contains(&n)) && !matches!(e.what, Entity::Dot { .. }));
    let one = l.next()?.id;
    l.next().is_none().then_some(one)
}
/// The nearest upright edge and the nearest level one. An edge that does not reach as far counts as further away. Without any, the axes.
fn near_edges(sk: &Sketch, at: Point2) -> [(EntityId, f64); 2] {
    let mut out = [(f64::MAX, EntityId::Y, 0.0), (f64::MAX, EntityId::X, 0.0)];
    for e in sk.entities().iter().filter(|e| !e.help) {
        let Some(Piece::Line { a, b }) = sk.piece(e.id) else { continue };
        let d = ahead(a, b);
        let (i, v, lo, hi, w, p) = if d.x.abs() < 1e-5 { (0, a.x, a.y.min(b.y), a.y.max(b.y), at.y, at.x) } else if d.y.abs() < 1e-5 { (1, a.y, a.x.min(b.x), a.x.max(b.x), at.x, at.y) } else { continue };
        let l = (p - v).abs() + 3.0 * (lo - w).max(w - hi).max(0.0);
        if l < out[i].0 { out[i] = (l, e.id, v); }
    }
    [(out[0].1, out[0].2), (out[1].1, out[1].2)]
}
/// An arc that leaves a place in direction `d` and ends at `p`.
fn smooth(a: Point2, d: Vec2, p: Point2) -> Option<Bulge> {
    let (n, w) = (d.perp(), p - a);
    let (h, l2) = (w.dot(n), w.norm2());
    if l2 < 1e-12 || h.abs() < 1e-6 * l2.sqrt() { return None; }
    let r = l2 / (2.0 * h);
    Some(bulge(a, p, a + n * r, r.abs(), r > 0.0))
}
fn bulge(a: Point2, b: Point2, c: Point2, r: f64, left: bool) -> Bulge { let g = Piece::Arc { a, b, c, r, left, full: false }; Bulge { c, r, left, top: g.at(0.5).0, g } }
/// An arc through two places that is `h` high in the middle, to the left of the line between them if that is more than 0.
fn high(a: Point2, b: Point2, h: f64) -> Option<Bulge> {
    let (d, m, n, k) = (a.dist(b), mid(a, b), ahead(a, b).perp(), h.abs());
    if k < 1e-6 { return None; }
    let r = (d * d / 4.0 + k * k) / (2.0 * k);
    let s = h.signum();
    Some(Bulge { top: m + n * h, ..bulge(a, b, m + n * (s * (k - r)), r, s < 0.0) })
}
/// The number beside a line that is being drawn: above it, or to its left.
fn beside(a: Point2, b: Point2, u: f64) -> Span {
    let d = ahead(a, b);
    let o = (24.0 + 12.0 * d.y.abs()) * u;
    let mut n = d.perp();
    if n.y < -1e-6 || n.y.abs() <= 1e-6 && n.x > 0.0 { n = -n; }
    Span { a, b, a2: a + n * o, b2: b + n * o, n, ea: a, eb: b }
}
fn tie(sk: &mut Sketch, lock: &Option<Lock>, k: ConKind, name: Said, say: &mut Option<Said>) {
    let Some((v, text)) = lock else { return };
    if let Err(r) = sk.add(if let Some(t) = text { k.sum(*v, t.clone()) } else { k.value(*v) }) { *say = Some(say!("{name} {}: {}", fmt(*v, 3), r.why)); }
}
fn make_help(sk: &mut Sketch, l: &[EntityId], help: bool) { if help { for e in l { sk.set_help(*e, true); } } }

impl Drawer {
    pub fn new(what: What, h: &Habits) -> Self {
        let mut d = Self { what, fields: vec![], turn: 0, cur: None, pts: vec![], last: None, first: false, bend: false, out: false, trail: vec![], ahead: vec![], same: None, away: false, p0: pt(0.0, 0.0), refs: None, rest: None, turned: (0.0, 0.0) };
        d.stage(h);
        d
    }
    pub fn id(&self) -> &'static str { self.what.id() }
    pub fn begun(&self) -> bool { !self.pts.is_empty() }
    pub fn ready(&self) -> bool { self.begun() || self.what.edges() && self.fields.iter().any(|f| f.lock.is_some()) }
    /// A row of lines goes on: taking a step back belongs to the drawing then.
    pub fn in_a_row(&self) -> bool { self.what == What::Line && !self.trail.is_empty() }
    fn lock(&self, i: usize) -> Option<f64> { self.fields.get(i)?.lock.as_ref().map(|l| l.0) }
    fn locked(&self, i: usize) -> Option<Lock> { self.fields.get(i)?.lock.clone() }

    /// The numbers that go with the next place.
    fn stage(&mut self, h: &Habits) {
        let f = |name, sign| Field { name, sign, ..Default::default() };
        self.turn = 0;
        self.fields = match (self.what, self.pts.len()) {
            (w, 0) => if w.edges() { self.refs = None; vec![f(say!("Sideways to the edge"), ""), f(say!("Up or down to the edge"), "")] } else { vec![] },
            (What::Line, _) => if self.bend { vec![f(say!("Radius"), "R")] } else { vec![f(say!("Length"), ""), Field { angle: true, ..f(say!("Angle"), "") }] },
            (What::Circle, _) => vec![f(say!("Diameter"), "⌀")],
            (What::Rect, _) => vec![f(say!("Width"), ""), f(say!("Height"), "")],
            (What::Slot, 1) => vec![f(say!("Length"), "")], (What::Slot, _) => vec![f(say!("Width"), "")],
            (What::Polygon, _) => vec![f(if h.flats { say!("Across the flats") } else { say!("Across the corners") }, "⌀")],
            (What::Arc | What::Conic, 1) => vec![f(say!("Distance"), "")], (What::Arc, _) => vec![f(say!("Radius"), "R")],
            (What::Ellipse, 1) => vec![f(say!("Half length"), "")], (What::Ellipse, 2) => vec![f(say!("Half width"), "")], (What::Conic, 3) => vec![f(FULL, "")],
            (What::Ellipse | What::Spline | What::Conic, _) => vec![],
        };
    }

    // ---- looking ----
    pub fn look_at(&mut self, c: &Ctx<'_>, p: Pt, alt: bool) { self.last = Some((p, alt)); self.again(c); }
    pub fn again(&mut self, c: &Ctx<'_>) { if let Some((p, alt)) = self.last { self.cur = Some(self.look(c, p, alt)); } }
    pub fn away(&mut self) { if self.pts.is_empty() { self.cur = None; } }

    fn look(&mut self, c: &Ctx<'_>, p: Pt, alt: bool) -> Cur {
        let Some(a) = self.pts.first().cloned() else { return if self.what.edges() { self.look_edges(c, p, alt) } else { c.aim(p, alt, Aim::Point).into() } };
        match self.what {
            What::Line => self.look_line(c, p, alt, &a),
            What::Circle => self.look_circle(c, p, alt, a.p),
            What::Rect => self.look_rect(c, p, alt, a.p),
            What::Slot => self.look_slot(c, p, alt, a.p),
            What::Polygon => self.look_polygon(c, p, alt, a.p),
            What::Arc => self.look_arc(c, p, alt, &a),
            What::Ellipse => self.look_ellipse(c, p, alt, a.p),
            What::Spline => self.look_spline(c, p, alt),
            What::Conic => self.look_conic(c, p, alt, &a),
        }
    }
    /// After a shape is finished its numbers rest until the pointer has left, or until one is typed.
    fn resting(&mut self, c: &Ctx<'_>, p: Pt) -> bool {
        if self.rest.is_some_and(|r| (p - r).len() > 30.0) || c.typing.is_some() || self.fields.iter().any(|f| f.lock.is_some()) { self.rest = None; }
        self.rest.is_some()
    }
    /// While a centre is looked for, its distances to the nearest upright and the nearest level edge stand beside it. They can be
    /// typed, so a hole sits right without a single line in between.
    fn look_edges(&mut self, c: &Ctx<'_>, p: Pt, alt: bool) -> Cur {
        let (s, at) = (c.aim(p, alt, Aim::Point), c.f.mm(p));
        if self.resting(c, p) { return Snap { say: Said::default(), then: Said::default(), ..s }.into(); }
        let typed = [self.lock(0), self.lock(1)];
        let any = typed.iter().any(|t| t.is_some());
        if !any && c.typing.is_none() { self.refs = Some(near_edges(c.sk, s.p)); }
        if s.join.is_some() && !any { return s.into(); }
        let r = *self.refs.get_or_insert_with(|| near_edges(c.sk, at));
        let loose = s.weak || s.join.is_some();
        let mut q = [s.p.x, s.p.y];
        for (i, a) in [at.x, at.y].into_iter().enumerate() {
            let way = if a < r[i].1 { -1.0 } else { 1.0 };
            if let Some(v) = typed[i] { q[i] = r[i].1 + way * v; } else if loose && !alt { q[i] = r[i].1 + way * c.round((a - r[i].1).abs()); }
        }
        let q = Point2::new(q[0], q[1]);
        if !any { return Snap { p: if loose { q } else { s.p }, ..s }.into(); }
        // what is typed for one direction leaves only rules for the other
        let cons: Vec<Hold> = if s.join.is_some() { vec![] } else { s.cons.iter().copied().filter(|k| (typed[0].is_none() || matches!(k, ConKind::Level(_))) && (typed[1].is_none() || matches!(k, ConKind::Upright(_)))).collect() };
        let sizes = (0..2).filter_map(|i| Some((r[i].0, self.locked(i)?))).collect();
        Cur { sizes, ..Cur::from(Snap { guides: if cons.is_empty() { vec![] } else { s.guides }, cons, ..Snap::from(q) }) }
    }

    /// The direction angles are counted from: back along the last line, or level.
    fn base(&self, sk: &Sketch) -> Vec2 { self.pts.first().and_then(|f| leave(sk, f.prev?, f.n?)).map_or(Vec2::new(1.0, 0.0), |d| -d) }
    fn turn(&self, sk: &Sketch) -> Option<f64> { let (b, d) = (self.base(sk), ahead(self.pts.first()?.p, self.cur.as_ref()?.s.p)); Some(b.cross(d).atan2(b.dot(d))) }

    fn look_line(&mut self, c: &Ctx<'_>, p: Pt, alt: bool, f: &Post) -> Cur {
        let at = c.f.mm(p);
        // back over the last place and away again: the next piece is an arc
        let d = at.dist(f.p) / c.f.u;
        if d > 26.0 { self.out = true; } else if d < 7.0 && self.out && f.prev.is_some() && !self.first && self.lock(0).is_none() { self.out = false; self.bend = !self.bend; self.stage(c.h); }
        if self.bend && let (Some(prev), Some(n)) = (f.prev, f.n) { return self.look_bend(c, p, alt, f.p, leave(c.sk, prev, n)); }
        let (len, ang) = (self.lock(0), self.lock(1));
        if len.is_none() && ang.is_none() { return c.aim(p, alt, Aim::Line(f.p, f.prev)).into(); }
        let p = c.led(p, f.p, pt(40.0, 0.0));
        let (at, s) = (c.f.mm(p), c.aim(p, alt, Aim::Line(f.p, f.prev)));
        let rule: Vec<Hold> = s.cons.iter().copied().filter(dir_rule).collect();
        let d = if let Some(w) = ang {
            let (b, w, to) = (self.base(c.sk), w.to_radians(), ahead(f.p, at));
            let (x, y) = (spin(b, w), spin(b, -w));
            if x.dot(to) >= y.dot(to) { x } else { y }
        } else { ahead(f.p, if rule.is_empty() { at } else { s.p }) };
        let l = len.unwrap_or_else(|| c.round((at - f.p).dot(d).abs()).max(c.step()));
        let held = ang.is_none() && !rule.is_empty();
        Snap { say: if held { s.say.clone() } else { Said::default() }, cons: if held { rule } else { vec![] }, ..Snap::from(f.p + d * l) }.into()
    }
    fn look_bend(&mut self, c: &Ctx<'_>, p: Pt, alt: bool, from: Point2, d: Option<Vec2>) -> Cur {
        let s = c.aim(p, alt, Aim::Arc(from));
        let Some(d) = d else { return s.into() };
        let Some(a) = smooth(from, d, s.p) else { return Snap { say: say!("Pull it to a side"), then: Said::default(), ..s }.into() };
        let typed = self.lock(0);
        if typed.is_none() && (s.join.is_some() || !s.cons.is_empty()) { let say = if s.say.is_empty() { say!("Arc") } else { say!("Arc, {}", low(s.say.clone()).then(s.then.clone(), ", ")) }; return Cur { arc: Some(a), ..Cur::from(Snap { say, then: Said::default(), ..s }) }; }
        let r = typed.unwrap_or(if alt { a.r } else { c.round(a.r).max(1e-3) });
        let side = if a.left { 1.0 } else { -1.0 };
        let mut w = a.g.sweep().to_degrees();
        // it likes to end square to an axis, else after a round angle
        let w0 = d.y.atan2(d.x).to_degrees();
        let q = ((w0 + w) / 90.0).round() * 90.0;
        let mut end = None;
        if !alt { if (w0 + w - q).abs() < 5.0 && (q - w0).abs() > 5.0 { w = q - w0; end = Some(if q.rem_euclid(180.0) < 1.0 { Axis::Y } else { Axis::X }); } else { w = (w / 5.0).round() * 5.0; } }
        let n = d.perp() * side;
        let m = from + n * r;
        let b = bulge(from, m + spin(-n, w.to_radians()) * r, m, r, a.left);
        let at = bare(b.g.end());
        Cur { arc: Some(b), end, ..Cur::from(Snap { say: say!("Arc, {}°", fmt(w.abs(), 0)), ..at }) }
    }

    fn look_circle(&mut self, c: &Ctx<'_>, p: Pt, alt: bool, m: Point2) -> Cur {
        let (at, u) = (c.f.mm(p), c.f.u);
        let l = at.dist(m);
        let d = if l > 1e-9 { ahead(m, at) } else { Vec2::new(1.0, 0.0) };
        let sized = |r: f64, to: Vec2, say: Said, cons: Vec<Hold>| Cur { r, ..Cur::from(Snap { say, cons, ..Snap::from(m + to * r) }) };
        if let Some(v) = self.lock(0) { return sized(v / 2.0, d, Said::default(), vec![]); }
        if (p - self.p0).len() > 7.0 { self.away = true; }
        if !self.away && let Some(id) = self.same && let Some(r) = c.sk.radius(id) { return Cur { again: true, ..sized(r, Vec2::new(0.8, 0.6), say!("Same size again"), vec![ConKind::Equal(Ref::There(id), Ref::New)]) }; }
        if alt { return Cur { r: l, ..Cur::from(bare(at)) }; }
        let s = c.aim(p, alt, Aim::Circle(m));
        let Some(r) = s.r else { return Cur { r: l, ..Cur::from(s) } };
        if s.weak {
            // as big as another one that is there
            let best = c.sk.entities().iter().filter(|e| !e.help && matches!(e.what, Entity::Circle { .. })).filter_map(|e| Some((e.id, c.sk.radius(e.id)?))).filter(|x| (x.1 - l).abs() < 6.0 * u).min_by(|a, b| (a.1 - l).abs().total_cmp(&(b.1 - l).abs()));
            if let Some((id, r)) = best { return sized(r, d, say!("Same size"), vec![ConKind::Equal(Ref::There(id), Ref::New)]); }
        }
        Cur { r, ..Cur::from(s) }
    }

    fn corners(&self, h: &Habits) -> Option<(Point2, Point2)> { let (a, q) = (self.pts.first()?.p, self.cur.as_ref()?.s.p); Some(if h.middle { (a * 2.0 - q, q) } else { (a, q) }) }
    fn look_rect(&mut self, c: &Ctx<'_>, p: Pt, alt: bool, a: Point2) -> Cur {
        let (w, t) = (self.lock(0), self.lock(1));
        if w.is_none() && t.is_none() { return c.aim(p, alt, Aim::Rect(a)).into(); }
        let p = c.led(p, a, pt(40.0, -40.0));
        let s = c.aim(p, alt, Aim::Rect(a));
        let (at, k, near) = (c.f.mm(p), if c.h.middle { 0.5 } else { 1.0 }, 3.0 * c.f.u);
        let mut q = s.p;
        if let Some(w) = w { q.x = a.x + if at.x < a.x - near { -w } else { w } * k; }
        if let Some(t) = t { q.y = a.y + if at.y < a.y - near { -t } else { t } * k; }
        let cons = s.cons.into_iter().filter(|k| w.is_none() && matches!(k, ConKind::Upright(_)) || t.is_none() && matches!(k, ConKind::Level(_))).collect();
        Snap { cons, ..Snap::from(q) }.into()
    }

    fn look_slot(&mut self, c: &Ctx<'_>, p: Pt, alt: bool, a: Point2) -> Cur {
        let at = c.f.mm(p);
        let Some(b) = self.pts.get(1).map(|b| b.p) else {
            let Some(l) = self.lock(0) else { return c.aim(p, alt, Aim::Line(a, None)).into() };
            let p = c.led(p, a, pt(40.0, 0.0));
            let (at, s) = (c.f.mm(p), c.aim(p, alt, Aim::Line(a, None)));
            let cons: Vec<Hold> = s.cons.iter().copied().filter(dir_rule).collect();
            let d = ahead(a, if cons.is_empty() { at } else { s.p });
            return Snap { say: if cons.is_empty() { Said::default() } else { s.say.clone() }, cons, ..Snap::from(a + d * l) }.into();
        };
        let l = Piece::Line { a, b }.left_of(at).abs();
        let r = self.lock(0).map_or_else(|| if alt { l } else { c.round(2.0 * l).max(c.step()) / 2.0 }, |v| v / 2.0);
        Cur { r, ..Cur::from(bare(at)) }
    }

    fn look_polygon(&mut self, c: &Ctx<'_>, p: Pt, alt: bool, m: Point2) -> Cur {
        let p = if self.lock(0).is_some() { c.led(p, m, pt(40.0, 0.0)) } else { p };
        let (s, at) = (c.aim(p, alt, Aim::Line(m, None)), c.f.mm(p));
        let cons: Vec<Hold> = s.cons.iter().copied().filter(|k| matches!(k, ConKind::Level(Of::Line(_)) | ConKind::Upright(Of::Line(_)))).collect();
        let d = ahead(m, if !cons.is_empty() || s.weak { s.p } else { at });
        let l = s.p.dist(m);
        let r = self.lock(0).map_or_else(|| if alt { l } else { c.round(2.0 * l).max(c.step()) / 2.0 }, |v| v / 2.0);
        Cur { r, ..Cur::from(Snap { say: if cons.is_empty() { Said::default() } else { s.say.clone() }, cons, ..Snap::from(m + d * r) }) }
    }

    /// Two ends, then how far it bulges. It likes to run on smoothly, to be half a circle, or to have a round radius.
    fn look_arc(&mut self, c: &Ctx<'_>, p: Pt, alt: bool, a: &Post) -> Cur {
        let Some(b) = self.pts.get(1).cloned() else {
            let Some(l) = self.lock(0) else { return c.aim(p, alt, Aim::Arc(a.p)).into() };
            let s = c.aim(c.led(p, a.p, pt(40.0, 0.0)), alt, Aim::Arc(a.p));
            return Snap::from(a.p + ahead(a.p, s.p) * l).into();
        };
        let (at, u, d) = (c.f.mm(p), c.f.u, a.p.dist(b.p));
        let mut h = Piece::Line { a: a.p, b: b.p }.left_of(at);
        let (mut say, mut rule, mut half) = (Said::default(), None, false);
        // the height that a radius gives, on the side where the pointer is, and as more or less than half a circle
        let with = |h: f64, r: f64| { let r = r.max(d / 2.0); let q = (r * r - d * d / 4.0).max(0.0).sqrt(); (if h.abs() > d / 2.0 { r + q } else { r - q }).copysign(h) };
        if let Some(r) = self.lock(0) { h = with(h, r); }
        else if !alt {
            let mut best = 8.0 * u;
            let was = h;
            for (e, first) in [(a, true), (&b, false)] {
                let (Some(n), Some(id)) = (e.n, e.prev) else { continue };
                let Some(w) = leave(c.sk, id, n) else { continue };
                let along = if first { ahead(a.p, b.p) } else { ahead(b.p, a.p) };
                let x = along.cross(w).atan2(along.dot(w));
                let k = d / 2.0 * (x / 2.0).tan() * if first { 1.0 } else { -1.0 };
                if k.is_finite() && (k - was).abs() < best { (best, h, say, rule) = ((k - was).abs(), k, say!("Tangent"), Some(id)); }
            }
            if rule.is_none() {
                if (h.abs() - d / 2.0).abs() < 7.0 * u { h = d / 2.0 * if h < 0.0 { -1.0 } else { 1.0 }; (say, half) = (say!("Half a circle"), true); }
                else if let Some(z) = high(a.p, b.p, h).filter(|z| z.r < 1e4) { h = with(h, c.round(z.r)); }
            }
        }
        match high(a.p, b.p, h) { Some(z) => { let at = bare(z.top); Cur { arc: Some(z), rule, half, ..Cur::from(Snap { say, ..at }) } }, None => Snap { say: say!("Pull it to a side"), ..bare(at) }.into() }
    }

    // ---- taking a place ----
    pub fn down(&mut self, c: &Ctx<'_>, p: Pt, alt: bool) -> Taken {
        self.look_at(c, p, alt);
        self.first = self.pts.is_empty();
        if !self.first { return Taken::On; }
        let r = self.take(c, false);
        self.look_at(c, p, alt);
        r
    }
    pub fn up(&mut self, c: &Ctx<'_>, p: Pt, alt: bool, moved: bool) -> Taken {
        self.look_at(c, p, alt);
        if self.first && !moved { return Taken::On; }
        let pulled = self.first && moved;
        let r = self.take(c, pulled);
        self.first = false;
        r
    }
    pub fn enter(&mut self, c: &Ctx<'_>) -> Taken { self.again(c); self.first = false; if self.grows() { self.finish(c, false) } else if self.ready() { self.take(c, false) } else { Taken::On } }
    /// Too close to the last place to be meant: a click there ends it.
    fn too_near(&mut self, h: &Habits) -> Taken { if !self.first { self.clear(h); } Taken::On }

    pub fn clear(&mut self, h: &Habits) {
        self.rest = self.last.map(|l| l.0);
        (self.pts, self.cur, self.bend, self.trail) = (vec![], None, false, vec![]);
        self.stage(h);
    }
    /// One place back. False if there is none.
    pub fn back(&mut self, c: &Ctx<'_>) -> bool {
        if self.pts.is_empty() { return false; }
        if self.pts.len() > 1 { self.pts.pop(); self.stage(c.h); } else { self.clear(c.h); }
        self.again(c);
        true
    }
    /// The drawing went a step back or forth while a row of lines was being drawn.
    pub fn undone(&mut self, c: &Ctx<'_>, back: bool) {
        if self.grows() { for p in &mut self.pts { if p.n.is_some_and(|n| !c.sk.used().contains(&n)) { (p.n, p.prev) = (None, None); p.s = bare(p.p); } } self.again(c); return; }
        if self.what != What::Line || self.pts.is_empty() || if back { &self.trail } else { &self.ahead }.is_empty() { self.clear(c.h); self.again(c); return; }
        let Some(now) = self.pts.pop() else { return };
        let old = if back { self.ahead.push(now); self.trail.pop() } else { self.trail.push(now); self.ahead.pop() };
        let Some(mut f) = old else { return };
        if f.n.is_some_and(|n| !c.sk.used().contains(&n)) { (f.n, f.prev) = (None, None); f.s = bare(f.p); }
        if f.prev.is_some_and(|e| c.sk.entity(e).is_none()) { f.prev = None; }
        self.pts = vec![f];
        self.bend = false;
        self.stage(c.h);
        self.again(c);
    }
    /// The next piece of a row is an arc, or a line again. False if there is nothing it could run on from.
    pub fn flip_bend(&mut self, c: &Ctx<'_>) -> bool {
        if self.pts.first().is_none_or(|f| f.prev.is_none()) { return false; }
        self.bend = !self.bend;
        self.out = false;
        self.stage(c.h);
        self.again(c);
        true
    }
    /// A setting changed: the names of the numbers too.
    pub fn renew(&mut self, c: &Ctx<'_>) { if self.what == What::Polygon && self.begun() { self.fields[0].name = if c.h.flats { say!("Across the flats") } else { say!("Across the corners") }; } self.again(c); }

    fn post(&self, c: &Ctx<'_>, cur: &Cur) -> Post { Post { p: cur.s.p, n: cur.s.join, prev: cur.s.join.and_then(|n| goes_on(c.sk, n)), s: cur.s.clone(), lock: None, sizes: cur.sizes.clone() } }
    fn take(&mut self, c: &Ctx<'_>, pulled: bool) -> Taken {
        let Some(cur) = self.cur.clone() else { return Taken::On };
        let (u, h) = (c.f.u, c.h);
        let Some(a) = self.pts.first().cloned() else {
            self.pts = vec![self.post(c, &cur)];
            (self.out, self.away) = (false, false);
            self.trail.clear();
            self.ahead.clear();
            if let Some((p, _)) = self.last { self.p0 = p; }
            if self.what == What::Circle && self.same.is_none_or(|e| c.sk.entity(e).is_none()) { self.same = c.sk.entities().iter().rev().find(|e| !e.help && matches!(e.what, Entity::Circle { .. })).map(|e| e.id); }
            self.stage(h);
            return Taken::On;
        };
        let made = match self.what {
            What::Ellipse | What::Spline | What::Conic => return self.take_free(c, &cur),
            What::Line => { if a.p.dist(cur.s.p) < 2.5 * u { return self.too_near(h); } return self.take_line(c, &a, &cur, pulled); }
            What::Circle => { if cur.r <= 1.5 * u { return self.too_near(h); } self.take_circle(c, &a, &cur) }
            What::Rect => {
                if (cur.s.p.x - a.p.x).abs() < 2.0 * u || (cur.s.p.y - a.p.y).abs() < 2.0 * u { return if cur.s.p.dist(a.p) < 3.0 * u { self.too_near(h) } else { Taken::On }; }
                self.take_rect(c, &a, &cur)
            }
            What::Slot | What::Arc if self.pts.len() == 1 => {
                if cur.s.p.dist(a.p) < 3.0 * u { return self.too_near(h); }
                let lock = self.locked(0);
                self.pts.push(Post { lock, ..self.post(c, &cur) });
                self.stage(h);
                return Taken::On;
            }
            What::Slot => { if cur.r <= u { return Taken::On; } self.take_slot(c, &a, &cur) }
            What::Polygon => { if cur.r <= 2.0 * u { return self.too_near(h); } self.take_polygon(c, &a, &cur) }
            What::Arc => { let Some(z) = &cur.arc else { return Taken::On }; self.take_arc(c, &a, &cur, z) }
        };
        match made { Ok((sk, fresh, say)) => { self.clear(h); Taken::Made { sk, fresh, say } } Err(r) => Taken::No(r.why) }
    }
    /// The first place, with the distances that were typed for it.
    fn centre(&self, c: &Ctx<'_>, sk: &mut Sketch, a: &Post, say: &mut Option<Said>) -> Result<(PointId, Vec<ConId>), Refusal> {
        let r = sk.place(&a.s, None, c.help)?;
        for (e, l) in &a.sizes { tie(sk, &Some(l.clone()), ConKind::Gap(r.p, *e), say!("Distance"), say); }
        Ok((r.p, r.cons))
    }

    fn take_line(&mut self, c: &Ctx<'_>, f: &Post, cur: &Cur, pulled: bool) -> Taken {
        let ends_there = |p: PointId| c.sk.entities().iter().any(|e| e.what.ends().is_some_and(|l| l.contains(&p)) && !matches!(e.what, Entity::Dot { .. }));
        let busy = cur.s.join.is_some_and(ends_there);
        let mut say = None;
        let made = (|| -> Result<_, Refusal> {
            let (mut sk, mut ids) = (c.sk.clone(), vec![]);
            let a = match f.n { Some(n) => n, None => { let r = sk.place(&f.s, None, c.help)?; ids.extend(r.cons); r.p } };
            if let (true, Some(z), Some(prev)) = (self.bend, &cur.arc, f.prev) {
                let b = match cur.s.join { Some(j) => j, None => sk.add_point(cur.s.p)? };
                let m = sk.add_point(z.c)?;
                let id = if z.left { sk.arc(m, a, b)? } else { sk.arc(m, b, a)? };
                make_help(&mut sk, &[id], c.help);
                if let Ok(x) = sk.add(ConKind::Tangent(prev, id)) { ids.push(x.id()); }
                ids.extend(sk.hold(&cur.s.cons, b, Some(id)));
                if let Some(x) = cur.end && let Ok(x) = sk.add(if x == Axis::Y { ConKind::Upright(Of::Points(m, b)) } else { ConKind::Level(Of::Points(m, b)) }) { ids.push(x.id()); }
                tie(&mut sk, &self.locked(0), ConKind::Rad(id), say!("Radius"), &mut say);
                return Ok((sk, ids, id, b));
            }
            let r = sk.place(&cur.s, Some(a), c.help)?;
            let Some(id) = r.line else { return Err(Refusal { why: say!("A line needs two different ends."), ..Default::default() }) };
            ids.extend(r.cons);
            if let Some(w) = self.lock(1) {
                // a right angle or a straight one is a rule and not a number
                let w = w.rem_euclid(180.0);
                let rule = if w.min(180.0 - w) < 1e-6 { Some(f.prev.map_or(ConKind::Level(Of::Line(id)), |p| ConKind::Inline(p, id))) } else if (w - 90.0).abs() < 1e-6 { Some(f.prev.map_or(ConKind::Upright(Of::Line(id)), |p| ConKind::Square(p, id))) } else { None };
                if let Some(k) = rule { if let Ok(x) = sk.add(k) { ids.push(x.id()); } } else { tie(&mut sk, &self.locked(1), ConKind::Angle(f.prev.unwrap_or(EntityId::X), id), say!("Angle"), &mut say); }
            }
            tie(&mut sk, &self.locked(0), ConKind::Len(id), say!("Length"), &mut say);
            Ok((sk, ids, id, r.p))
        })();
        let (sk, fresh, id, b) = match made { Ok(m) => m, Err(r) => return Taken::No(r.why) };
        if busy || pulled { self.clear(c.h); } else {
            self.trail.push(f.clone());
            self.ahead.clear();
            let p = sk.point(b).unwrap_or(cur.s.p);
            self.pts = vec![Post { s: Snap { join: Some(b), ..Snap::from(p) }, p, n: Some(b), prev: Some(id), lock: None, sizes: vec![] }];
            (self.out, self.bend) = (false, false);
            self.stage(c.h);
        }
        Taken::Made { sk, fresh, say: say.map(Said::from) }
    }
    fn take_circle(&mut self, c: &Ctx<'_>, a: &Post, cur: &Cur) -> Result<(Sketch, Vec<ConId>, Option<Said>), Refusal> {
        let (mut sk, mut say) = (c.sk.clone(), None);
        let (p, mut ids) = self.centre(c, &mut sk, a, &mut say)?;
        let id = sk.circle(p, cur.r)?;
        make_help(&mut sk, &[id], c.help);
        ids.extend(sk.hold(&cur.s.cons, p, Some(id)));
        tie(&mut sk, &self.locked(0), ConKind::Dia(id), say!("Diameter"), &mut say);
        self.same = Some(id);
        Ok((sk, ids, say))
    }
    fn take_rect(&mut self, c: &Ctx<'_>, a: &Post, cur: &Cur) -> Result<(Sketch, Vec<ConId>, Option<Said>), Refusal> {
        let (mut sk, mut say) = (c.sk.clone(), None);
        let (p, mut ids) = self.centre(c, &mut sk, a, &mut say)?;
        let to: Place = cur.s.join.map_or(cur.s.p.into(), Into::into);
        let m = if c.h.middle { sk.rect_around(p, to)? } else { sk.rect(p, to)? };
        make_help(&mut sk, &m.ents, c.help);
        if let Some(q) = m.pts.get(2) { ids.extend(sk.hold(&cur.s.cons, *q, None)); }
        if let [w, t, ..] = m.ents[..] { tie(&mut sk, &self.locked(0), ConKind::Len(w), say!("Width"), &mut say); tie(&mut sk, &self.locked(1), ConKind::Len(t), say!("Height"), &mut say); }
        ids.extend(m.cons);
        Ok((sk, ids, say))
    }
    fn take_slot(&mut self, c: &Ctx<'_>, a: &Post, cur: &Cur) -> Result<(Sketch, Vec<ConId>, Option<Said>), Refusal> {
        let (mut sk, mut say) = (c.sk.clone(), None);
        let (p, mut ids) = self.centre(c, &mut sk, a, &mut say)?;
        let Some(b) = self.pts.get(1).cloned() else { return Err(Refusal::default()) };
        // the direction belongs to the whole slot and not to a line between its ends
        let (dir, rest): (Vec<Hold>, Vec<Hold>) = b.s.cons.iter().copied().partition(dir_rule);
        let r = sk.place(&Snap { cons: rest, ..b.s.clone() }, None, c.help)?;
        ids.extend(r.cons);
        let m = sk.slot(p, r.p, cur.r)?;
        make_help(&mut sk, &m.ents, c.help);
        let ([x, y, ..], [side, _, other, ..]) = (&m.pts[..], &m.ents[..]) else { return Ok((sk, ids, say)) };
        for k in dir {
            let on = |e: Ref<EntityId>| if let Ref::There(e) = e { e } else { *side };
            let k = match k { ConKind::Level(_) => ConKind::Level(Of::Points(*x, *y)), ConKind::Upright(_) => ConKind::Upright(Of::Points(*x, *y)), ConKind::Square(a, b) => ConKind::Square(on(a), on(b)), ConKind::Parallel(a, b) => ConKind::Parallel(on(a), on(b)), _ => continue };
            if let Ok(q) = sk.add(k) { ids.push(q.id()); }
        }
        tie(&mut sk, &b.lock, ConKind::Dist { p: *x, q: *y, along: None }, say!("Length"), &mut say);
        tie(&mut sk, &self.locked(0), ConKind::Apart(*side, *other), say!("Width"), &mut say);
        Ok((sk, ids, say))
    }
    fn take_polygon(&mut self, c: &Ctx<'_>, a: &Post, cur: &Cur) -> Result<(Sketch, Vec<ConId>, Option<Said>), Refusal> {
        let (mut sk, mut say) = (c.sk.clone(), None);
        let (p, mut ids) = self.centre(c, &mut sk, a, &mut say)?;
        let m = sk.polygon(p, cur.s.p, c.h.sides, c.h.flats)?;
        for k in &cur.s.cons {
            let level = matches!(k, ConKind::Level(_));
            // pointing level at a flat side means that this side is upright
            let k = if c.h.flats { m.ents.first().map(|e| if level { ConKind::Upright(Of::Line(*e)) } else { ConKind::Level(Of::Line(*e)) }) } else { m.pts.first().map(|q| if level { ConKind::Level(Of::Points(p, *q)) } else { ConKind::Upright(Of::Points(p, *q)) }) };
            if let Some(k) = k && let Ok(q) = sk.add(k) { ids.push(q.id()); }
        }
        make_help(&mut sk, &m.ents, c.help);
        if let Some(r) = m.round { tie(&mut sk, &self.locked(0), ConKind::Dia(r), say!("Size"), &mut say); }
        Ok((sk, ids, say))
    }
    fn take_arc(&mut self, c: &Ctx<'_>, a: &Post, cur: &Cur, z: &Bulge) -> Result<(Sketch, Vec<ConId>, Option<Said>), Refusal> {
        let (mut sk, mut say) = (c.sk.clone(), None);
        let Some(b) = self.pts.get(1).cloned() else { return Err(Refusal::default()) };
        let p = sk.place(&a.s, None, c.help)?;
        let q = sk.place(&b.s, None, c.help)?;
        let m = sk.arc_through(p.p, q.p, z.top)?;
        let mut ids = [p.cons, q.cons].concat();
        make_help(&mut sk, &m.ents, c.help);
        let Some(id) = m.ents.first().copied() else { return Ok((sk, ids, say)) };
        if let Some(r) = cur.rule { if let Ok(x) = sk.add(ConKind::Tangent(r, id)) { ids.push(x.id()); } }
        else if cur.half && self.lock(0).is_none() {
            // half a circle has its centre in the middle between its ends
            let mut t = sk.clone();
            if let Ok(l) = t.line(p.p, q.p) && let Some(k) = t.entity(id).and_then(|e| e.centre()) { t.set_help(l, true); if let Ok(x) = t.add(ConKind::Middle(k, l)) { ids.push(x.id()); sk = t; } }
        }
        tie(&mut sk, &b.lock, ConKind::Dist { p: p.p, q: q.p, along: None }, say!("Distance"), &mut say);
        tie(&mut sk, &self.locked(0), ConKind::Rad(id), say!("Radius"), &mut say);
        Ok((sk, ids, say))
    }

    // ---- the numbers at the line ----
    pub fn value(&self, c: &Ctx<'_>, i: usize) -> f64 {
        if let Some(v) = self.lock(i) { return v; }
        let Some(q) = &self.cur else { return 0.0 };
        let far = self.pts.first().map_or(0.0, |a| a.p.dist(q.s.p));
        let arc = q.arc.as_ref().map_or(0.0, |a| a.r);
        match (self.what, self.pts.len()) {
            (_, 0) => self.refs.map_or(0.0, |r| (if i == 0 { q.s.p.x } else { q.s.p.y } - r[i.min(1)].1).abs()),
            (What::Line, _) => if self.bend { arc } else if i == 0 { far } else { self.turn(c.sk).map_or(0.0, |w| w.abs().to_degrees()) },
            (What::Circle | What::Polygon, _) => 2.0 * q.r,
            (What::Rect, _) => self.corners(c.h).map_or(0.0, |(a, b)| if i == 0 { (b.x - a.x).abs() } else { (b.y - a.y).abs() }),
            (What::Slot, 1) | (What::Arc, 1) => far,
            (What::Slot, _) => 2.0 * q.r,
            (What::Arc, _) => arc,
            (What::Ellipse | What::Conic, 1) => far,
            (What::Ellipse | What::Spline | What::Conic, _) => q.r,
        }
    }
    /// How a number stands at what is being drawn. None where it would say nothing.
    pub fn item(&self, c: &Ctx<'_>, i: usize, wide: f32) -> Option<Item> {
        let (q, f, u) = (self.cur.as_ref()?, c.f, c.f.u);
        let p = q.s.p;
        let round = |m: Point2, r: f64| { let d = ahead(m, p); sizes::rim(m, r.max(1e-6), &Put { ang: Some(d.y.atan2(d.x).to_degrees()), out: Some(22.0), ..Default::default() }, false, wide, f) };
        let bent = |z: &Bulge| { let d = z.g.at(0.5).0 - z.c; sizes::rim(z.c, z.r, &Put { ang: Some(d.y.atan2(d.x).to_degrees()), out: Some(24.0), ..Default::default() }, true, wide, f) };
        let Some(a) = self.pts.first() else {
            if self.rest.is_some() || q.s.join.is_some() && self.lock(i).is_none() { return None; }
            let r = self.refs?;
            let from = if i == 0 { Point2::new(r[0].1, p.y) } else { Point2::new(p.x, r[1].1) };
            return sizes::straight(&Span { a: from, b: p, a2: from, b2: p, n: if i == 0 { Vec2::new(0.0, 1.0) } else { Vec2::new(1.0, 0.0) }, ea: from, eb: p }, false, wide, f);
        };
        match (self.what, self.pts.len()) {
            (What::Line, _) if self.bend => q.arc.as_ref().map(bent),
            (What::Line, _) if i == 1 => {
                let (l, w, b) = (a.p.dist(p) / u, self.turn(c.sk)?, self.base(c.sk));
                let deg = w.abs().to_degrees();
                // next to a level or an upright line the angle is only in the way
                if !self.fields[1].open && self.lock(1).is_none() && (l < 70.0 || !(1.0..=179.0).contains(&deg) || q.s.cons.iter().any(dir_rule)) { return None; }
                Some(sizes::bow(&Corner { c: a.p, from: b.y.atan2(b.x), sweep: w }, &Put { off: Some((l * 0.5).clamp(26.0, 46.0)), ..Default::default() }, wide, f))
            }
            (What::Line, _) | (What::Slot, 1) | (What::Arc, 1) => sizes::straight(&beside(a.p, p, u), false, wide, f),
            (What::Circle | What::Polygon, _) => (q.r > 0.0).then(|| round(a.p, q.r)),
            (What::Rect, _) => {
                let (x, y) = self.corners(c.h)?;
                let span = if i == 0 { let o = 22.0 * u * if y.y >= x.y { 1.0 } else { -1.0 }; let (a, b) = (Point2::new(x.x, y.y), y); Span { a, b, a2: Point2::new(a.x, a.y + o), b2: Point2::new(b.x, b.y + o), n: Vec2::new(0.0, 1.0), ea: a, eb: b } }
                    else { let o = 34.0 * u * if y.x >= x.x { 1.0 } else { -1.0 }; let (a, b) = (Point2::new(y.x, x.y), y); Span { a, b, a2: Point2::new(a.x + o, a.y), b2: Point2::new(b.x + o, b.y), n: Vec2::new(1.0, 0.0), ea: a, eb: b } };
                sizes::straight(&span, false, wide, f)
            }
            (What::Slot, _) => {
                let b = self.pts.get(1)?.p;
                let d = ahead(a.p, b);
                let (n, o) = (d.perp(), q.r + 24.0 * u);
                let (x, y) = (b - n * q.r, b + n * q.r);
                sizes::straight(&Span { a: x, b: y, a2: x + d * o, b2: y + d * o, n: d, ea: x, eb: y }, false, wide, f)
            }
            (What::Arc, _) => q.arc.as_ref().map(bent),
            (What::Ellipse | What::Spline | What::Conic, _) => { let [a, b] = self.span_free()?; sizes::straight(&beside(a, b, u), false, wide, f) }
        }
    }

    // ---- how it looks ----
    pub fn paint(&self, c: &Ctx<'_>, t: T, out: &mut Inks) {
        let (f, Some(q)) = (c.f, &self.cur) else { return };
        let guides = |s: &Snap, out: &mut Inks| for g in &s.guides { out.dash(vec![vec![f.px(g[0]), f.px(g[1])]], 1.0, [2.0, 4.0], t.teal); };
        let spot = |s: &Snap, out: &mut Inks| { let on = s.join.is_some() || !s.cons.is_empty(); out.eye(f.px(s.p), if s.join.is_some() { 5.0 } else { 3.0 }, t.halo, if on { 2.0 } else { 1.6 }, if on { t.teal } else { t.blue }); };
        let real = |l: Vec<Vec<Pt>>, help: bool, out: &mut Inks| if help { out.dash(l, 1.3, [7.0, 5.0], t.blue); } else { out.line(l, 2.0, t.blue); };
        let row = |l: &[Point2]| vec![l.iter().map(|p| f.px(*p)).collect::<Vec<Pt>>()];
        let taken = |p: Point2, out: &mut Inks| out.eye(f.px(p), 3.0, t.halo, 2.0, t.teal);
        let Some(a) = self.pts.first() else { guides(&q.s, out); spot(&q.s, out); return };
        let p = q.s.p;
        match self.what {
            What::Ellipse | What::Spline | What::Conic => self.paint_free(c, t, out),
            What::Line => {
                real(match &q.arc { Some(z) if self.bend => f.run(&z.g), _ => row(&[a.p, p]) }, c.help, out);
                taken(a.p, out);
                guides(&q.s, out);
                spot(&q.s, out);
            }
            What::Circle => {
                guides(&a.s, out);
                if q.r > 0.0 { real(f.run(&Piece::circle(a.p, q.r)), c.help, out); }
                out.plus(f.px(a.p), 5.0, 1.3, t.blue);
                guides(&q.s, out);
                if q.s.join.is_some() || !q.s.cons.is_empty() && !q.again { spot(&q.s, out); }
            }
            What::Rect => {
                if let Some((x, y)) = self.corners(c.h) { real(row(&[x, Point2::new(y.x, x.y), y, Point2::new(x.x, y.y), x]), c.help, out); }
                if c.h.middle { out.plus(f.px(a.p), 5.0, 1.3, t.blue); }
                guides(&q.s, out);
                spot(&q.s, out);
            }
            What::Slot => {
                let b = self.pts.get(1).map(|b| b.p);
                let e = b.unwrap_or(p);
                out.dash(row(&[a.p, e]), 1.3, [7.0, 5.0], t.blue);
                if b.is_some() && q.r > 0.0 {
                    let n = ahead(a.p, e).perp() * q.r;
                    let mut l = row(&[a.p - n, e - n]);
                    l.extend(f.run(&bulge(e - n, e + n, e, q.r, true).g));
                    l.extend(row(&[e + n, a.p + n]));
                    l.extend(f.run(&bulge(a.p + n, a.p - n, a.p, q.r, true).g));
                    real(join(l), c.help, out);
                }
                for m in [a.p, e] { out.plus(f.px(m), 5.0, 1.3, t.blue); }
                if b.is_none() { guides(&q.s, out); spot(&q.s, out); }
            }
            What::Polygon => {
                if q.r > 0.0 {
                    let (n, d) = (c.h.sides, p - a.p);
                    let k = PI / n as f64;
                    let (w, r) = (d.y.atan2(d.x) - if c.h.flats { k } else { 0.0 }, if c.h.flats { q.r / k.cos() } else { q.r });
                    let l: Vec<Point2> = (0..=n).map(|i| { let w = w + 2.0 * k * (i % n) as f64; a.p + Vec2::new(w.cos(), w.sin()) * r }).collect();
                    out.dash(f.run(&Piece::circle(a.p, q.r)), 1.3, [7.0, 5.0], t.blue);
                    real(row(&l), c.help, out);
                }
                out.plus(f.px(a.p), 5.0, 1.3, t.blue);
                guides(&q.s, out);
            }
            What::Arc => {
                let b = self.pts.get(1);
                match (b, &q.arc) { (None, _) => out.dash(row(&[a.p, p]), 1.3, [7.0, 5.0], t.blue), (Some(_), Some(z)) => real(f.run(&z.g), c.help, out), _ => {} }
                taken(a.p, out);
                if let Some(b) = b { taken(b.p, out); } else { guides(&q.s, out); spot(&q.s, out); }
            }
        }
    }
    /// What the first place holds on to stands along its guide while the second one is looked for, clear of the pointer.
    pub fn guide_word(&self, c: &Ctx<'_>, m: Pt, w: f32) -> Option<(Pt, Said)> {
        let [a] = &self.pts[..] else { return None };
        let (g, room) = (a.s.guides.first().filter(|_| !a.s.say.is_empty())?, c.f.room);
        let (x, y) = (c.f.px(g[0]), c.f.px(g[1]));
        let d = (y - x).unit();
        let up = d.y.abs() > d.x.abs();
        let py = if up { x.y + d.y * 16.0 - 11.0 } else if m.y >= y.y { x.y - 27.0 } else { x.y + 5.0 };
        // beside a circle that is being pulled, not in it
        let r = self.cur.as_ref().map_or(0.0, |q| if q.r > 0.0 { (q.r / c.f.u) as f32 + 5.0 } else { 0.0 });
        let k = ((py + 11.0 - y.y).abs() - 11.0).max(0.0);
        let far = if up && k < r { (r * r - k * k).sqrt().max(9.0) } else { 9.0 };
        let px = if up { if m.x >= y.x { x.x - w - far } else { x.x + far } } else { x.x + d.x * (w / 2.0 + 12.0) - w / 2.0 };
        Some((pt(px.clamp(room.x + 6.0, (room.right() - w - 6.0).max(room.x + 6.0)), py.clamp(room.y + 6.0, room.bottom() - 30.0)), a.s.words()))
    }

    // ---- words ----
    pub fn how(&self, h: &Habits) -> Said {
        match (self.what, self.pts.len()) {
            (w, _) if w.is_free() => self.how_free(h),
            (What::Line, 0) => say!("**Click** where the line begins"),
            (What::Line, _) => if self.bend { say!("**Click** where the arc ends, **type** a radius, **A** back to lines") } else { say!("**Click** the next point, **type** a length, **Tab** for the angle, **A** for an arc, **Esc** ends it") },
            (What::Arc, 0) => say!("**Click** where the arc begins"), (What::Arc, 1) => say!("**Click** where it ends"), (What::Arc, _) => say!("**Click** how far it bulges, or **type** the radius"),
            (What::Circle, 0) => say!("**Click** the centre, or **type** how far it is from the edges, **Tab**, **Enter**"),
            (What::Circle, _) => if self.same.is_some() { say!("**Click** for the size or **type** it. A click on the same spot makes the last size again") } else { say!("**Click** for the size or **type** it") },
            (What::Rect, 0) => if h.middle { say!("**Click** the middle, or **type** how far it is from the edges") } else { say!("**Click** the first corner, or **type** how far it is from the edges") },
            (What::Rect, _) => say!("**Click** the opposite corner, or **type** the width, **Tab**, the height"),
            (What::Slot, 0) => say!("**Click** the middle of one round end, or **type** how far it is from the edges"), (What::Slot, 1) => say!("**Click** the middle of the other end, or **type** how far"), (What::Slot, _) => say!("**Click** or **type** how wide it is"),
            (What::Polygon, 0) => say!("**Click** the middle, or **type** how far it is from the edges"), (What::Polygon, _) => say!("**Click** or **type** the size, **up and down** for more or fewer sides"),
            (What::Ellipse | What::Spline | What::Conic, _) => Said::default(),
        }
    }
    pub fn hints(&self) -> &'static [(Said, Said)] {
        match self.what {
            What::Ellipse | What::Spline | What::Conic => self.hints_free(),
            What::Line => const { &[(Said::same("A"), say!("The next piece is a smooth arc")), (Said::same("Tab"), say!("From the length to the angle")), (Said::same("X"), say!("Construction lines")), (Said::same("Alt"), say!("Place it freely")), (Said::same("Esc"), say!("Ends the chain"))] },
            What::Arc => const { &[(Said::same("0–9"), say!("Type the radius")), (Said::same("X"), say!("Construction lines")), (Said::same("Alt"), say!("Place it freely"))] },
            What::Circle => const { &[(Said::same("0–9"), say!("Type any number you see")), (Said::same("Tab"), say!("To the next number")), (say!("Enter"), say!("The last size again")), (Said::same("X"), say!("Construction lines")), (Said::same("Alt"), say!("Place it freely"))] },
            What::Rect | What::Slot => const { &[(Said::same("0–9"), say!("Type any number you see")), (Said::same("Tab"), say!("To the next number")), (Said::same("X"), say!("Construction lines")), (Said::same("Alt"), say!("Place it freely"))] },
            What::Polygon => const { &[(say!("Up, Down"), say!("More or fewer sides")), (Said::same("0–9"), say!("Type any number you see")), (Said::same("Tab"), say!("To the next number")), (Said::same("Alt"), say!("Place it freely"))] },
        }
    }
}
/// Runs that begin where the one before ends become one, so that corners have no gaps.
fn join(l: Vec<Vec<Pt>>) -> Vec<Vec<Pt>> {
    let mut out: Vec<Vec<Pt>> = vec![];
    for r in l { match out.last_mut() { Some(o) if o.last().zip(r.first()).is_some_and(|(a, b)| (*a - *b).len() < 0.5) => o.extend(&r[1..]), _ => out.push(r) } }
    out
}

//! Flat shapes in the words of the language: circles, blocks and slots by name, everything else by its points.
use super::{Text, Val, num, nurbs};
use crate::shape::Shape;
use app_sketch::{Axis, ConId, ConKind as K, Constraint, Entity, EntityId, Exact, Piece, Point2, PointId, Sketch};
use kern_script::kernel::Nurbs;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, PI};

/// The sizes of a sketch, for the numbers of a shape that are just one of them.
pub struct Sizes<'a> {
    pub sketch: Option<&'a Sketch>,
    pub say: &'a dyn Fn(&Constraint) -> Val,
    /// Those that a shape has used.
    pub used: RefCell<BTreeSet<ConId>>,
}

fn same(a: f64, b: f64) -> bool { (a - b).abs() < 1e-7 }
fn close(a: Point2, b: Point2) -> bool { a.dist(b) < 1e-7 }

impl Sizes<'_> {
    fn find(&self, v: f64, fits: impl Fn(&Constraint, &Sketch) -> bool) -> Option<Val> {
        let s = self.sketch?;
        let c = s.constraints().iter().find(|c| !c.driven && c.kind.is_size() && same(c.value, v) && fits(c, s))?;
        self.used.borrow_mut().insert(c.id);
        // two that are kept alike are one number
        Some((self.say)(c.leader.and_then(|l| s.constraint(l)).unwrap_or(c)))
    }
    fn id(n: u32, e: EntityId) -> bool { e.number() == n }
    /// The width of something round, else half of it.
    fn dia(&self, e: u32, r: f64) -> Result<Val, Val> {
        if let Some(v) = self.find(2.0 * r, |c, _| matches!(c.kind, K::Dia(q) if Self::id(e, q))) { return Ok(v); }
        self.rad(e, r).map_or_else(|| Ok(Val::plain(2.0 * r)), Err)
    }
    fn rad(&self, e: u32, r: f64) -> Option<Val> { self.find(r, |c, _| matches!(c.kind, K::Rad(q) if Self::id(e, q))) }
    /// How long something is that lies between these lines.
    fn long(&self, ents: &[u32], v: f64) -> Val {
        let mine = |e: EntityId| ents.contains(&e.number());
        let end = |s: &Sketch, p: PointId| s.entities().iter().any(|d| mine(d.id) && match d.what { Entity::Line { a, b } | Entity::Arc { a, b, .. } => a == p || b == p, _ => false });
        self.find(v, |c, s| match c.kind { K::Len(e) => mine(e), K::Apart(e, f) => mine(e) && mine(f), K::Dist { p, q, .. } => end(s, p) && end(s, q), K::Gap(p, e) => mine(e) && end(s, p), _ => false }).unwrap_or_else(|| Val::plain(v))
    }
    /// One coordinate of a place.
    fn way(&self, p: Point2, along: Axis) -> Val {
        let (v, other) = match along { Axis::X => (p.x, EntityId::Y), Axis::Y => (p.y, EntityId::X) };
        if v.abs() < 1e-9 { return Val::zero(); }
        let is = |s: &Sketch, q: PointId| s.point(q).is_some_and(|q| close(q, p));
        self.find(v.abs(), |c, s| match c.kind {
            K::Dist { p: a, q: b, along: k } => (k == Some(along) || k.is_none() && (p.x == 0.0 || p.y == 0.0)) && (a == PointId::ORIGIN && is(s, b) || b == PointId::ORIGIN && is(s, a)),
            K::Gap(a, e) => e == other && is(s, a),
            _ => false,
        }).map_or_else(|| Val::plain(v), |x| x.sign(v > 0.0))
    }
}

/// `.at(x,y,z)` with as little as it takes.
pub fn at(out: &mut Text, x: &Val, y: &Val, z: &Val) {
    if x.none() && y.none() && z.none() { return; }
    out.code(".at(");
    let zero = Val::zero();
    match (x.none(), y.none()) {
        (true, true) => {}
        (false, true) => { out.val(x, 0); }
        (true, false) if z.none() => { out.code("y=").val(y, 0); }
        _ => { out.val(if x.none() { &zero } else { x }, 0).code(",").val(y, 0); }
    }
    if !z.none() { if !x.none() || !y.none() { out.code(","); } if y.none() { out.code("z="); } out.val(z, 0); }
    out.code(")");
}

fn quarter(p: &Piece) -> bool { matches!(p, Piece::Arc { full: false, .. }) && same(p.sweep().abs(), FRAC_PI_2) }
fn turned(p: &Piece) -> bool { matches!(p, Piece::Arc { full: false, .. }) && same(p.sweep().abs(), PI) }
fn level(p: &Piece) -> bool { p.is_line() && same(p.start().y, p.end().y) }
fn upright(p: &Piece) -> bool { p.is_line() && same(p.start().x, p.end().x) }
fn bounds(row: &[(u32, Piece)]) -> (Point2, Point2) {
    let mut lo = Point2::new(f64::INFINITY, f64::INFINITY);
    let mut hi = -lo;
    for (_, p) in row { for q in p.trace(0.0, 1.0) { lo = lo.min(q); hi = hi.max(q); } }
    (lo, hi)
}

fn outline(z: &Sizes<'_>, row: &[(u32, Piece)]) -> Text {
    let mut t = Text::default();
    let ents: Vec<u32> = row.iter().map(|p| p.0).collect();
    let round = |t: &mut Text, e: u32, r: f64| { match z.dia(e, r) { Ok(d) => t.code("circle(d=").val(&d, 0), Err(r) => t.code("circle(").val(&r, 0) }.code(")"); };
    if let [(e, Piece::Arc { c, r, full: true, .. })] = row { round(&mut t, *e, *r); at(&mut t, &z.way(*c, Axis::X), &z.way(*c, Axis::Y), &Val::zero()); return t; }
    // half axes along the axes need no turn
    if let [(_, Piece::Free(f))] = row && f.full && let Exact::Ellipse { c, u, v, .. } = f.exact() {
        let (a, b, turn) = if same(u.y, 0.0) { (u, v, 0.0) } else if same(u.x, 0.0) { (v, u, 0.0) } else { (u, v, u.y.atan2(u.x).to_degrees()) };
        t.code(format!("ellipse({},{})", num(a.norm()), num(b.norm())));
        if turn != 0.0 { t.code(format!(".rotate(Z,{})", num(turn))); }
        at(&mut t, &z.way(c, Axis::X), &z.way(c, Axis::Y), &Val::zero());
        return t;
    }
    let lines: Vec<&(u32, Piece)> = row.iter().filter(|p| p.1.is_line()).collect();
    let arcs: Vec<&(u32, Piece)> = row.iter().filter(|p| !p.1.is_line()).collect();
    let radius = |p: &Piece| if let Piece::Arc { r, .. } = p { *r } else { 0.0 };
    // a block, with or without round corners
    let straight = lines.len() == 4 && lines.iter().all(|p| level(&p.1) || upright(&p.1)) && lines.iter().filter(|p| level(&p.1)).count() == 2;
    if straight && (arcs.is_empty() || arcs.len() == 4 && arcs.iter().all(|a| quarter(&a.1) && same(radius(&a.1), radius(&arcs[0].1)))) && row.windows(2).all(|w| arcs.is_empty() || w[0].1.is_line() != w[1].1.is_line()) {
        let (lo, hi) = bounds(&lines.iter().map(|p| (**p).clone()).collect::<Vec<_>>());
        let (w, h) = (z.long(&ents, hi.x - lo.x), z.long(&ents, hi.y - lo.y));
        let m = Point2::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
        let corner = close(lo, Point2::ZERO);
        if corner { t.code("rect([0,0],[").val(&w, 0).code(",").val(&h, 0).code("]"); } else { t.code("rect(").val(&w, 0).code(",").val(&h, 0); }
        if let Some((e, a)) = arcs.first() { let r = arcs.iter().find_map(|a| z.rad(a.0, radius(&a.1))).or_else(|| z.rad(*e, radius(a))).unwrap_or_else(|| Val::plain(radius(a))); t.code(",r=").val(&r, 0); }
        t.code(")");
        if !corner { at(&mut t, &z.way(m, Axis::X), &z.way(m, Axis::Y), &Val::zero()); }
        return t;
    }
    // a slot along one of the axes
    if let ([a, b], [p, q]) = (&lines[..], &arcs[..]) && row.len() == 4 && turned(&p.1) && turned(&q.1) && same(radius(&p.1), radius(&q.1)) && (level(&a.1) && level(&b.1) || upright(&a.1) && upright(&b.1)) {
        let r = radius(&p.1);
        let l = z.long(&[a.0, b.0], a.1.length());
        let d = match z.dia(p.0, r) { Ok(d) if !d.is_plain() => d, Err(r) => r.twice(), _ => match z.dia(q.0, r) { Ok(d) => d, Err(r) => r.twice() } };
        let (lo, hi) = bounds(&[(**a).clone(), (**b).clone()]);
        let m = Point2::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
        t.code("slot(").val(&l.plus(&d), 0).code(",").val(&d, 0).code(")");
        if upright(&a.1) { t.code(".rotate(Z,90)"); }
        at(&mut t, &z.way(m, Axis::X), &z.way(m, Axis::Y), &Val::zero());
        return t;
    }
    let p = |q: Point2| format!("[{},{}]", num(q.x), num(q.y));
    let mut l = vec![p(row[0].1.start())];
    for (i, (_, s)) in row.iter().enumerate() {
        let last = i + 1 == row.len();
        match s {
            Piece::Line { b, .. } => if !last { l.push(p(*b)); },
            Piece::Free(f) => l.push(match f.exact() {
                Exact::Ellipse { c, u, v, .. } => format!("ellipse_arc({},{},{},{})", p(c), p(u), p(v), p(if last { row[0].1.start() } else { f.b })),
                Exact::Spline { degree, knots, poles, weights } => { let mut c = Nurbs { degree, knots, poles, weights }; if last && let Some(e) = c.poles.last_mut() { *e = row[0].1.start(); } nurbs(&c, p) }
            }),
            s => l.push(format!("arc({},{})", p(s.at(0.5).0), p(if last { row[0].1.start() } else { s.end() }))),
        }
    }
    let long = l.join(",");
    t.code("poly(");
    if long.len() > 60 { t.0.push(super::Bit::Long(long)); } else { t.code(long); }
    t.code(")");
    t
}


/// A shape with its holes, and how firmly its words hold together.
fn one(z: &Sizes<'_>, s: &Shape) -> (Text, u8) {
    let mut t = outline(z, &s.outer);
    match &s.holes[..] {
        [] => return (t, 3),
        [h] => { t.code("-").add(outline(z, h)); }
        all => { t.code("-["); for (i, h) in all.iter().enumerate() { if i > 0 { t.code(","); } t.add(outline(z, h)); } t.code("]"); }
    }
    (t, 0)
}

/// All shapes of a step: one by itself, several as a list. It can take a method after it.
pub fn shapes(z: &Sizes<'_>, all: &[Shape]) -> Text {
    if let [s] = all { let (t, k) = one(z, s); return if k < 3 { t.in_brackets() } else { t }; }
    let mut t = Text::of("[");
    for (i, s) in all.iter().enumerate() { if i > 0 { t.code(","); } t.add(one(z, s).0); }
    t.code("]");
    t
}
